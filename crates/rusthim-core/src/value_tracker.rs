//! Thread-safe lock-free numeric tracker equivalent to Manim's `ValueTracker`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// A shareable reactive `f64` value used with updaters and animations (`animate_value`).
#[derive(Debug, Clone)]
pub struct ValueTracker {
    bits: Arc<AtomicU64>,
}

impl Default for ValueTracker {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl ValueTracker {
    pub fn new(initial: f64) -> Self {
        Self {
            bits: Arc::new(AtomicU64::new(initial.to_bits())),
        }
    }

    pub fn get(&self) -> f64 {
        f64::from_bits(self.bits.load(Ordering::Acquire))
    }

    pub fn set(&self, value: f64) {
        self.bits.store(value.to_bits(), Ordering::Release);
    }

    pub fn increment(&self, delta: f64) {
        let _ = self.bits.fetch_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
            Some((f64::from_bits(cur) + delta).to_bits())
        });
    }
}
