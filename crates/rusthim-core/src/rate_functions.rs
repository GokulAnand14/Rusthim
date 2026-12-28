//! Manim-compatible animation easing / rate functions.

use std::f64::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RateFunc {
    Linear,
    Smooth,
    DoubleSmooth,
    RushInto,
    RushFrom,
    ThereAndBack,
    ThereAndBackWithPause(f64),
    RunningStart(f64),
    Wiggle(f64),
    Lingering,
    ExponentialDecay(f64),
    EaseOutBack,
}

impl Default for RateFunc {
    fn default() -> Self {
        Self::Smooth
    }
}

impl RateFunc {
    pub fn eval(&self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match *self {
            Self::Linear => t,
            Self::Smooth => smooth(t),
            Self::DoubleSmooth => double_smooth(t),
            Self::RushInto => rush_into(t),
            Self::RushFrom => rush_from(t),
            Self::ThereAndBack => there_and_back(t),
            Self::ThereAndBackWithPause(p) => there_and_back_with_pause(t, p),
            Self::RunningStart(pull) => running_start(t, pull),
            Self::Wiggle(wiggles) => wiggle(t, wiggles),
            Self::Lingering => (4.0 * t).min(1.0),
            Self::ExponentialDecay(half_life) => exponential_decay(t, half_life),
            Self::EaseOutBack => ease_out_back(t),
        }
    }
}

fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

/// Manim's signature sigmoid-normalized smooth curve (`inflection = 10.0`).
pub fn smooth(t: f64) -> f64 {
    let inflection = 10.0;
    let error = sigmoid(-inflection / 2.0);
    ((sigmoid(inflection * (t - 0.5)) - error) / (1.0 - 2.0 * error)).clamp(0.0, 1.0)
}

pub fn double_smooth(t: f64) -> f64 {
    if t < 0.5 {
        0.5 * smooth(2.0 * t)
    } else {
        0.5 * (1.0 + smooth(2.0 * t - 1.0))
    }
}

pub fn rush_into(t: f64) -> f64 {
    2.0 * smooth(0.5 * t)
}

pub fn rush_from(t: f64) -> f64 {
    2.0 * smooth(0.5 * (t + 1.0)) - 1.0
}

pub fn there_and_back(t: f64) -> f64 {
    let new_t = if t < 0.5 { 2.0 * t } else { 2.0 * (1.0 - t) };
    smooth(new_t)
}

pub fn there_and_back_with_pause(t: f64, pause_ratio: f64) -> f64 {
    let a = (1.0 - pause_ratio.clamp(0.0, 0.99)) * 0.5;
    if t < a {
        smooth(t / a)
    } else if t < 1.0 - a {
        1.0
    } else {
        smooth((1.0 - t) / a)
    }
}

pub fn running_start(t: f64, pull_factor: f64) -> f64 {
    let u = 1.0 - t;
    // Cubic Bezier through [0, 0, pull_factor, 1] evaluated at t with slight overshoot
    3.0 * u * u * t * pull_factor + 3.0 * u * t * t + t * t * t
}

pub fn wiggle(t: f64, wiggles: f64) -> f64 {
    there_and_back(t) * (wiggles * PI * t).sin()
}

pub fn exponential_decay(t: f64, half_life: f64) -> f64 {
    let hl = half_life.max(1e-4);
    (1.0 - (-t / hl).exp()) / (1.0 - (-1.0 / hl).exp())
}

pub fn ease_out_back(t: f64) -> f64 {
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    let x = t - 1.0;
    1.0 + c3 * x * x * x + c1 * x * x
}

pub fn smooth_pulse(t: f64) -> f64 {
    (TAU * (t - 0.25)).sin() * 0.5 + 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_endpoints() {
        assert!(smooth(0.0).abs() < 1e-6);
        assert!((smooth(0.5) - 0.5).abs() < 1e-6);
        assert!((smooth(1.0) - 1.0).abs() < 1e-6);
    }
}
