//! Peaks: the highest values the audio thread saw since the interface last looked, per channel.
//!
//! This is how a level leaves the audio thread. The audio side keeps the largest value with an
//! atomic maximum and the interface takes it and puts zero back, so every peak between two
//! frames of the interface is seen once, however often either side runs. No lock, no
//! allocation and no message: two atomics shared through an `Arc`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::processor::CHANNELS;

/// The largest value per channel since the last [`Peaks::take`]. Clones share the values.
///
/// One reader per peaks: a take empties them, so two views that took from the same peaks
/// would each see only part of the level. A view that shows one level in two places, as the
/// master panel does for its meter and its display, takes once and uses the values twice.
///
/// A processor that shows a level keeps one and records every block; the interface gets the
/// same one through [`Project::peaks`](crate::Project::peaks) and takes from it once per frame.
/// The engine keeps one for the device output, [`EngineControl::output_peaks`](crate::EngineControl::output_peaks).
#[derive(Clone, Debug, Default)]
pub struct Peaks(Arc<[AtomicU32; CHANNELS]>);

impl Peaks {
    pub fn new() -> Self {
        Self::default()
    }

    /// Keeps `value` for `channel` when it is the largest since the last take. Realtime safe.
    ///
    /// For a value above 0: the bits of such floats sort as the floats do, so the maximum of
    /// the bits is the maximum of the values. Anything else, and a channel the peaks do not
    /// have, is ignored. So a sample that is not a number never shows as the loudest, and
    /// neither does -0.0, whose sign bit would sort above every positive value.
    pub fn record(&self, channel: usize, value: f32) {
        if let Some(peak) = self.0.get(channel) {
            keep_largest(peak, value);
        }
    }

    /// Keeps the largest absolute sample of each channel of one block. Realtime safe.
    pub fn record_block(&self, channels: [&[f32]; CHANNELS]) {
        for (channel, samples) in channels.into_iter().enumerate() {
            self.record(channel, loudest(samples));
        }
    }

    /// The largest value of each channel since the last take, and zero from now on.
    pub fn take(&self) -> [f32; CHANNELS] {
        self.0.each_ref().map(take)
    }

    /// Whether `other` shares the values of these.
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Nothing was recorded since the last take. Takes nothing.
    pub fn is_silent(&self) -> bool {
        self.0.iter().all(|peak| peak.load(Ordering::Relaxed) == 0)
    }
}

/// The largest absolute value of `samples`, 0 for none.
pub(crate) fn loudest<'a>(samples: impl IntoIterator<Item = &'a f32>) -> f32 {
    let samples = samples.into_iter();
    samples.fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
}

/// Keeps `value` in `peak` when it is the largest since the last take, as [`Peaks::record`]
/// does. Realtime safe.
pub(crate) fn keep_largest(peak: &AtomicU32, value: f32) {
    if value > 0.0 && value.to_bits() > peak.load(Ordering::Relaxed) {
        peak.fetch_max(value.to_bits(), Ordering::Relaxed);
    }
}

/// The value kept in `peak`, and zero from now on.
pub(crate) fn take(peak: &AtomicU32) -> f32 {
    f32::from_bits(peak.swap(0, Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::Peaks;

    #[test]
    fn a_take_gives_the_largest_since_the_last_one_and_starts_again() {
        let peaks = Peaks::new();
        let other = peaks.clone();
        peaks.record_block([&[0.1, -0.7, 0.2], &[0.0, 0.3, -0.25]]);
        peaks.record_block([&[0.5], &[0.1]]);
        assert_eq!(other.take(), [0.7, 0.3]);
        assert_eq!(other.take(), [0.0, 0.0]);
    }

    #[test]
    fn not_a_number_and_a_wrong_channel_are_ignored() {
        let peaks = Peaks::new();
        peaks.record(0, f32::NAN);
        peaks.record(0, -1.0);
        peaks.record(0, -0.0);
        peaks.record(1, -0.0);
        peaks.record(5, 1.0);
        peaks.record(1, f32::INFINITY);
        assert_eq!(peaks.take(), [0.0, f32::INFINITY]);
        // -0.0 would have sorted above every level, and hidden this one.
        peaks.record(0, -0.0);
        peaks.record(0, 0.25);
        assert_eq!(peaks.take()[0], 0.25);
    }
}
