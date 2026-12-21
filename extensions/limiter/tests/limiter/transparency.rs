//! Under the ceiling the limiter does nothing: every sample comes out as it went in, one
//! lookahead later, and after a peak the gain comes back to exactly 1.

use limiter::{LimiterState, Lookahead};

use crate::support::{Rig, SAMPLE_RATE, noise, sine, take};

/// Every sample to the bit, only later, for every lookahead and at the ceiling itself.
#[test]
fn under_the_ceiling_the_sound_is_only_delayed() {
    for lookahead in Lookahead::ALL {
        let state = LimiterState {
            lookahead,
            ..LimiterState::default()
        };
        let delay = lookahead.frames(SAMPLE_RATE as f32);
        let frames = SAMPLE_RATE as usize / 10;
        for signal in [|| sine(440.0, 0.89), || noise(0.5, 3)] {
            let [output, _] = Rig::new(state, signal()).render(frames);
            let input = take(signal(), frames);
            assert!(output[..delay].iter().all(|sample| *sample == 0.0));
            assert_eq!(&output[delay..], &input[..frames - delay], "{lookahead:?}");
        }
    }
}
