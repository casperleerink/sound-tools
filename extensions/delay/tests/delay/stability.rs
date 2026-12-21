//! Every setting is stable: nothing grows, also at the most feedback, nothing that is not a
//! number, the delay comes to rest, and a render is the same every time.

use delay::{DelayState, Division, FEEDBACK, Feel, HIGH_CUT, LOW_CUT, TIME};
use proptest::prelude::*;

use crate::support::{Rig, SECOND, Signal, noise, peak, sine, tempo};

/// The loudest the delay makes full scale noise at the most feedback. Each pass through the loop
/// is at most 0.95 of the one before at every frequency, so the level of the repeats of noise
/// settles at about three times the noise.
const BOUND: f32 = 12.0;

fn assert_bounded(label: &str, [left, right]: &[Vec<f32>; 2]) {
    for sample in left.iter().chain(right) {
        assert!(sample.is_finite(), "{label}: {sample}");
    }
    let loudest = peak(left).max(peak(right));
    assert!(loudest < BOUND, "{label}: peak {loudest}");
}

/// A sample that is not a number, or is infinite, is silence or the limit to the lines. It
/// goes on as if nothing had happened: only the dry sound of those frames carries them.
#[test]
fn input_that_is_not_a_number_or_infinite_does_not_reach_the_repeats() {
    const BROKEN: [usize; 3] = [1_000, 2_000, 3_000];
    let mut frame = 0_usize;
    let mut clean = sine(440.0, 0.5);
    let broken: Signal = Box::new(move || {
        frame += 1;
        match frame {
            1_000 => [f32::NAN, f32::INFINITY],
            2_000 => [f32::NEG_INFINITY, f32::NAN],
            3_000 => [f32::MAX, -f32::MAX],
            _ => clean(),
        }
    });
    let state = DelayState {
        feedback: FEEDBACK.max,
        ..DelayState::default()
    };
    let [left, right] = Rig::new(state, broken).render(4 * SECOND);
    for (index, (left, right)) in left.iter().zip(&right).enumerate() {
        if !BROKEN.contains(&(index + 1)) {
            assert!(left.is_finite() && right.is_finite(), "frame {index}");
        }
    }
}

fn any_state() -> impl Strategy<Value = DelayState> {
    (
        any::<bool>(),
        0..Division::ALL.len(),
        0..Feel::ALL.len(),
        TIME.min..=TIME.max,
        FEEDBACK.min..=FEEDBACK.max,
        any::<bool>(),
        LOW_CUT.min..=LOW_CUT.max,
        HIGH_CUT.min..=HIGH_CUT.max,
    )
        .prop_map(
            |(sync, division, feel, time_ms, feedback, ping_pong, low_cut_hz, high_cut_hz)| {
                DelayState {
                    sync,
                    division: Division::ALL[division],
                    feel: Feel::ALL[feel],
                    time_ms,
                    feedback,
                    ping_pong,
                    low_cut_hz,
                    high_cut_hz,
                    mix: 1.0,
                }
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Any state at any tempo, and then another state at another tempo while the noise plays:
    /// every sample is a number and under the bound.
    #[test]
    fn any_state_and_any_edit_stays_bounded(
        first in any_state(),
        second in any_state(),
        bpm in 10.0..=1_000.0_f64,
        other_bpm in 10.0..=1_000.0_f64,
    ) {
        let mut rig = Rig::new(first, noise(1.0));
        rig.control.set_tempo_map(tempo(bpm));
        assert_bounded("first", &rig.render(SECOND));
        rig.update(second);
        rig.control.set_tempo_map(tempo(other_bpm));
        assert_bounded("second", &rig.render(SECOND));
    }
}
