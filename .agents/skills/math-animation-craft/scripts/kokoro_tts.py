#!/usr/bin/env python3
"""Lightweight Kokoro-82M ONNX TTS synthesizer and audio-video sync utility for Manim/Rusthim.

Dependencies (no PyTorch required):
    pip install kokoro-onnx soundfile

Usage:
    # 1) Synthesize beat-by-beat narration WAV + exact timings.json + subtitles.srt
    python kokoro_tts.py synth --beats beats.json --out-dir ./tts_out --voice am_michael

    # 2) Dry-run beat timing layout without downloading weights
    python kokoro_tts.py synth --beats beats.json --out-dir ./tts_out --dry-run

    # 3) Mux narration WAV onto rendered MP4
    python kokoro_tts.py mux --video scene.mp4 --audio ./tts_out/narration_full.wav --out final.mp4
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import urllib.request
from pathlib import Path
from typing import Any

MODEL_URL = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/kokoro-v1.0.onnx"
VOICES_URL = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/voices-v1.0.bin"
DEFAULT_CACHE_DIR = Path.home() / ".cache" / "kokoro_tts"


def ensure_model_files(model_dir: Path) -> tuple[Path, Path]:
    model_dir.mkdir(parents=True, exist_ok=True)
    model_path = model_dir / "kokoro-v1.0.onnx"
    voices_path = model_dir / "voices-v1.0.bin"

    for path, url in [(model_path, MODEL_URL), (voices_path, VOICES_URL)]:
        if not path.exists():
            print(f"[kokoro_tts] Downloading {path.name} -> {path} ...", file=sys.stderr)
            tmp = path.with_suffix(path.suffix + ".part")
            urllib.request.urlretrieve(url, tmp)
            tmp.replace(path)
    return model_path, voices_path


def format_srt_time(seconds: float) -> str:
    ms_total = max(0, int(round(seconds * 1000.0)))
    hrs, rem = divmod(ms_total, 3_600_000)
    mins, rem = divmod(rem, 60_000)
    secs, ms = divmod(rem, 1000)
    return f"{hrs:02d}:{mins:02d}:{secs:02d},{ms:03d}"


def estimate_speech_seconds(text: str, speed: float) -> float:
    words = max(1, len(text.split()))
    return (words / 2.55) / max(0.5, speed) + 0.25


def cmd_synth(args: argparse.Namespace) -> int:
    beats_path = Path(args.beats)
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    beats: list[dict[str, Any]] = json.loads(beats_path.read_text(encoding="utf-8"))
    if not isinstance(beats, list) or not beats:
        raise SystemExit("beats JSON must be a non-empty list of {id, text, pause_after?} objects")

    timings: list[dict[str, Any]] = []
    srt_lines: list[str] = []
    cursor_s = 0.0

    if args.dry_run:
        for idx, beat in enumerate(beats, 1):
            bid = str(beat.get("id", f"beat_{idx:02d}"))
            text = str(beat["text"]).strip()
            pause_after = float(beat.get("pause_after", args.default_pause))
            speed = float(beat.get("speed", args.speed))
            dur = estimate_speech_seconds(text, speed)
            total = dur + pause_after
            timings.append(
                {
                    "id": bid,
                    "start_s": round(cursor_s, 3),
                    "speech_duration_s": round(dur, 3),
                    "pause_after_s": round(pause_after, 3),
                    "total_beat_s": round(total, 3),
                    "end_s": round(cursor_s + total, 3),
                    "text": text,
                }
            )
            srt_lines.append(
                f"{idx}\n{format_srt_time(cursor_s)} --> {format_srt_time(cursor_s + dur)}\n{text}\n"
            )
            cursor_s += total

        (out_dir / "timings.json").write_text(json.dumps(timings, indent=2), encoding="utf-8")
        (out_dir / "subtitles.srt").write_text("\n".join(srt_lines), encoding="utf-8")
        print(f"[kokoro_tts] Dry-run wrote {len(timings)} beats (est. {cursor_s:.2f}s) to {out_dir}")
        return 0

    try:
        import numpy as np
        import soundfile as sf
        from kokoro_onnx import Kokoro
    except ImportError as exc:
        raise SystemExit(
            f"Missing TTS dependency ({exc}). Install with:\n    pip install kokoro-onnx soundfile"
        ) from exc

    model_path, voices_path = ensure_model_files(Path(args.model_dir))
    kokoro = Kokoro(str(model_path), str(voices_path))

    chunks: list[np.ndarray] = []
    sample_rate = 24_000

    for idx, beat in enumerate(beats, 1):
        bid = str(beat.get("id", f"beat_{idx:02d}"))
        text = str(beat["text"]).strip()
        voice = str(beat.get("voice", args.voice))
        speed = float(beat.get("speed", args.speed))
        pause_after = float(beat.get("pause_after", args.default_pause))

        samples, sr = kokoro.create(text, voice=voice, speed=speed, lang=args.lang)
        sample_rate = int(sr)
        samples = np.asarray(samples, dtype=np.float32)

        beat_wav = out_dir / f"{idx:02d}_{bid}.wav"
        sf.write(str(beat_wav), samples, sample_rate)

        speech_dur = len(samples) / float(sample_rate)
        pad_samples = max(0, int(round(pause_after * sample_rate)))
        if pad_samples > 0:
            silence = np.zeros(pad_samples, dtype=np.float32)
            chunks.extend([samples, silence])
        else:
            chunks.append(samples)

        total_beat = speech_dur + pause_after
        timings.append(
            {
                "id": bid,
                "wav": str(beat_wav),
                "start_s": round(cursor_s, 3),
                "speech_duration_s": round(speech_dur, 3),
                "pause_after_s": round(pause_after, 3),
                "total_beat_s": round(total_beat, 3),
                "end_s": round(cursor_s + total_beat, 3),
                "text": text,
            }
        )
        srt_lines.append(
            f"{idx}\n{format_srt_time(cursor_s)} --> {format_srt_time(cursor_s + speech_dur)}\n{text}\n"
        )
        cursor_s += total_beat

    full_audio = np.concatenate(chunks) if chunks else np.zeros(1, dtype=np.float32)
    full_wav = out_dir / "narration_full.wav"
    sf.write(str(full_wav), full_audio, sample_rate)
    (out_dir / "timings.json").write_text(json.dumps(timings, indent=2), encoding="utf-8")
    (out_dir / "subtitles.srt").write_text("\n".join(srt_lines), encoding="utf-8")
    print(f"[kokoro_tts] Synthesized {len(timings)} beats ({cursor_s:.2f}s) -> {full_wav}")
    return 0


def cmd_mux(args: argparse.Namespace) -> int:
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise SystemExit("ffmpeg not found in PATH")
    cmd = [
        ffmpeg,
        "-y",
        "-i",
        args.video,
        "-i",
        args.audio,
        "-c:v",
        "copy",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-shortest",
        args.out,
    ]
    res = subprocess.run(cmd, check=False)
    return res.returncode


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="Kokoro-82M ONNX TTS synthesizer and MP4 audio muxer")
    sub = p.add_subparsers(dest="cmd", required=True)

    s = sub.add_parser("synth", help="Synthesize beat narration WAVs, timings.json, and subtitles.srt")
    s.add_argument("--beats", required=True, help="Path to JSON array of narration beats")
    s.add_argument("--out-dir", default="./tts_out", help="Output directory")
    s.add_argument("--voice", default="am_michael", help="Kokoro voice (e.g. am_michael, bm_george, af_heart)")
    s.add_argument("--speed", type=float, default=1.0, help="Speech rate multiplier")
    s.add_argument("--lang", default="en-us", help="Language code (e.g. en-us, en-gb)")
    s.add_argument("--default-pause", type=float, default=0.45, help="Default pause after each beat in seconds")
    s.add_argument("--model-dir", default=str(DEFAULT_CACHE_DIR), help="Directory caching Kokoro ONNX files")
    s.add_argument("--dry-run", action="store_true", help="Estimate timings and write SRT/JSON without model download")

    m = sub.add_parser("mux", help="Mux WAV narration audio onto a rendered MP4")
    m.add_argument("--video", required=True, help="Input MP4 video")
    m.add_argument("--audio", required=True, help="Input WAV audio")
    m.add_argument("--out", required=True, help="Output narrated MP4 path")
    return p


def main() -> int:
    args = build_parser().parse_args()
    if args.cmd == "synth":
        return cmd_synth(args)
    if args.cmd == "mux":
        return cmd_mux(args)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
