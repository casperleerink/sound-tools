//! A delay line that is written and read many frames at a time.

use sound_core::MAX_BLOCK;

/// A delay line of just the length it needs. Were all of them a power of two long, they would
/// write to addresses that share one set of the CPU cache, and nearly every write would miss it.
///
/// Its first block is there again after its end, so any block in it is in one piece.
///
/// A block is written whole, also when only its first `count` frames count: what the rest
/// overwrites is older than the longest delay.
pub(crate) struct Ring {
    samples: Vec<f32>,
    length: usize,
    /// Where the next block goes.
    at: usize,
}

impl Ring {
    /// Allocates, for delays of up to `longest` frames.
    pub(crate) fn new(longest: usize) -> Self {
        let length = longest.max(MAX_BLOCK) + MAX_BLOCK;
        Self {
            samples: vec![0.0; length + MAX_BLOCK],
            length,
            at: 0,
        }
    }

    /// Where what was written `delay` frames ago starts.
    #[inline(always)]
    fn start(&self, delay: usize) -> usize {
        if delay <= self.at {
            self.at - delay
        } else {
            self.at + self.length - delay
        }
    }

    /// The `N` frames that were written from `delay` frames ago on.
    #[inline(always)]
    pub(crate) fn read<const N: usize>(&self, delay: usize) -> &[f32] {
        let start = self.start(delay);
        &self.samples[start..start + N]
    }

    /// The next block, to write.
    #[inline(always)]
    pub(crate) fn next<const N: usize>(&mut self) -> &mut [f32] {
        &mut self.samples[self.at..self.at + N]
    }

    /// Goes past the `count` frames that were written.
    #[inline(always)]
    pub(crate) fn advance(&mut self, count: usize) {
        if self.at < MAX_BLOCK {
            self.samples.copy_within(..MAX_BLOCK, self.length);
        } else if self.at + MAX_BLOCK > self.length {
            self.samples.copy_within(self.length.., 0);
        }
        self.at += count;
        if self.at >= self.length {
            self.at -= self.length;
        }
    }

    /// The last `count` frames that were written.
    pub(crate) fn last(&self, count: usize) -> &[f32] {
        let start = self.start(count);
        &self.samples[start..start + count]
    }
}
