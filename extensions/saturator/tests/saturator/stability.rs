//! Every setting is stable: nothing that is not a number, a bounded output at the loudest
//! settings, the saturator comes to rest, and a render is the same every time.

use proptest::prelude::*;
use saturator::{Curve, SaturatorState};

use crate::support::{Rig, SAMPLE_RATE, Signal, noise, peak, sine};

/// The loudest the saturator makes a full scale input. The curves hold what comes out of them
/// under 1.5 after the automatic gain, which is largest at drive 0; the tone and the output
/// can add up to 18 dB; the edges of a square ring the DC blocker and the tone a little over.
const BOUND: f32 = 16.0;

/// A sample that is not a number, or is infinite, is silence or the limit to the saturator. It
/// goes on as if nothing had happened.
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
            _ => clean(),
        }
    });
    let state = SaturatorState {
        mix: 0.5,
        ..SaturatorState::default()
    };
    let output = Rig::new(state, broken).render(SAMPLE_RATE as usize);
    for sample in output.iter().flatten() {
        assert!(sample.is_finite());
    }
    let [left, _] = &output;
    assert!(peak(&left[SAMPLE_RATE as usize / 2..]) < 0.5);
}

fn any_state() -> impl Strategy<Value = SaturatorState> {
    (
        0..4_usize,
        0.0_f32..=36.0,
        -12.0_f32..=12.0,
        -12.0_f32..=12.0,
        0.0_f32..=1.0,
    )
        .prop_map(
            |(curve, drive_db, tone_db, output_db, mix)| SaturatorState {
                curve: Curve::ALL[curve],
                drive_db,
                tone_db,
                output_db,
                mix,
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
