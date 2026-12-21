//! Every setting is stable: nothing that is not a number, the output is bounded by the makeup
//! gain, the compressor lets go completely and comes to rest, and a render is the same every
//! time.

use compressor::{CompressorState, Lookahead};
use proptest::prelude::*;

use crate::support::{Rig, SAMPLE_RATE, Signal, noise, peak, sine};

/// The loudest the compressor makes a full scale input: the makeup gain at its top, +24 dB.
const BOUND: f32 = 15.9;

/// A sample that is not a number, or is infinite, is silence or the limit to the compressor.
/// It goes on as if nothing had happened.
#[test]
fn input_that_is_not_a_number_or_infinite_does_not_reach_the_output() {
    let mut frame = 0_usize;
    let mut clean = sine(440.0, 0.5);
    let broken: Signal = Box::new(move || {
        frame += 1;
        match frame {
            1_000 => [f32::NAN, f32::INFINITY],
            2_000 => [f32::NEG_INFINITY, f32::NAN],
            3_000 => [f32::MAX, -f32::MAX],
            4_000 => [f32::MIN_POSITIVE / 4.0, -f32::MIN_POSITIVE / 8.0],
            _ => clean(),
        }
    });
    let state = CompressorState {
        lookahead: Lookahead::Ten,
        ..CompressorState::default()
    };
    let output = Rig::new(state, broken).render(SAMPLE_RATE as usize);
    for sample in output.iter().flatten() {
        assert!(sample.is_finite());
    }
    // The limit is turned down hard, and after the release the sine is as loud as it is with
    // clean input all along.
    let [left, _] = &output;
    assert!(peak(left) < 64.0);
    let [clean, _] = Rig::new(state, sine(440.0, 0.5)).render(SAMPLE_RATE as usize);
    let tail = 9 * SAMPLE_RATE as usize / 10;
    let (heard, expected) = (peak(&left[tail..]), peak(&clean[tail..]));
    assert!((heard / expected - 1.0).abs() < 0.01, "{heard} {expected}");
}

fn any_state() -> impl Strategy<Value = CompressorState> {
    (
        -60.0_f32..=0.0,
        1.0_f32..=100.0,
        0.1_f32..=300.0,
        1.0_f32..=3_000.0,
        0.0_f32..=18.0,
        0.0_f32..=24.0,
        0.0_f32..=1.0,
        0..3_usize,
    )
        .prop_map(
            |(threshold_db, ratio, attack_ms, release_ms, knee_db, makeup_db, mix, lookahead)| {
                CompressorState {
                    threshold_db,
                    ratio,
                    attack_ms,
                    release_ms,
                    knee_db,
                    makeup_db,
                    mix,
                    lookahead: Lookahead::ALL[lookahead],
                }
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Any valid records, one after the other every few milliseconds while full scale noise
    /// plays: the output is always a number and bounded.
    #[test]
    fn any_edits_while_it_plays_keep_the_output_bounded(
        states in proptest::collection::vec(any_state(), 2..12),
    ) {
        let mut rig = Rig::new(states[0], noise(1.0));
        for state in &states {
            rig.update(*state);
            let output = rig.render(480);
            for sample in output.iter().flatten() {
                prop_assert!(sample.is_finite());
                prop_assert!(sample.abs() < BOUND, "{sample} after {state:?}");
            }
        }
    }
}
