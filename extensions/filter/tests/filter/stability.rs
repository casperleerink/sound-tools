//! Every setting is stable: no blow-up at full resonance, nothing that is not a number, the
//! filter comes to rest, and a render is the same every time.

use filter::{FilterCharacter, FilterState, FilterType, Slope};
use proptest::prelude::*;

use crate::support::{Rig, SAMPLE_RATE, Signal, noise, peak, sine};

/// The loudest the filter makes a full scale input: the peak of full resonance, +11.5 dB or
/// 3.76 times, plus a little for the ring of a step.
const BOUND: f32 = 4.0;

/// The drive curve holds what goes into the filter under 1.5.
const DRIVEN_BOUND: f32 = BOUND * 1.5;

/// A sample that is not a number, or is infinite, is silence or the limit to the filter. The
/// filter goes on as if nothing had happened.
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
    let state = FilterState {
        resonance: 1.0,
        ..FilterState::default()
    };
    let output = Rig::new(state, broken).render(SAMPLE_RATE as usize);
    for sample in output.iter().flatten() {
        assert!(sample.is_finite());
    }
    // The limit rings a resonant filter, and that ring dies away like any other.
    let [left, _] = &output;
    let tail = &left[SAMPLE_RATE as usize / 2..];
    assert!(peak(tail) < 0.5 * BOUND, "{}", peak(tail));
}

/// A quiet sound, which the drive only turns up, comes out of the filter at four times the rate
/// as it does at the sample rate, in time: so the latency the filter reports holds for both,
/// and a drive that glides across 0 makes no comb.
#[test]
fn the_oversampled_filter_is_in_time_with_the_plain_one() {
    let render = |drive_db| {
        let state = FilterState {
            resonance: 0.6,
            drive_db,
            ..FilterState::default()
        };
        // Half a cycle in the latency, where a sound out of time would be the furthest off.
        let mut rig = Rig::new(state, sine(375.0, 0.05));
        let [left, _] = rig.render(SAMPLE_RATE as usize / 2);
        left[SAMPLE_RATE as usize / 4..].to_vec()
    };
    let (plain, driven) = (render(0.0), render(1.0));
    let gain = 10_f32.powf(1.0 / 20.0);
    let loudest = peak(&plain);
    for (plain, driven) in plain.iter().zip(&driven) {
        assert!(
            (driven - gain * plain).abs() < 0.01 * loudest,
            "{plain} {driven}"
        );
    }
}

fn any_state() -> impl Strategy<Value = FilterState> {
    (
        0..4_usize,
        any::<bool>(),
        20.0_f32..=20_000.0,
        0.0_f32..=1.0,
        0.0_f32..=24.0,
        any::<bool>(),
        0.0_f32..=1.0,
        0.05_f32..=20.0,
        0.0_f32..=4.0,
    )
        .prop_map(
            |(
                kind,
                steep,
                cutoff_hz,
                resonance,
                drive_db,
                warm,
                mix,
                lfo_rate_hz,
                lfo_depth_octaves,
            )| {
                FilterState {
                    kind: FilterType::ALL[kind],
                    slope: if steep {
                        Slope::TwentyFour
                    } else {
                        Slope::Twelve
                    },
                    cutoff_hz,
                    resonance,
                    drive_db,
                    character: FilterCharacter::ALL[usize::from(warm)],
                    mix,
                    lfo_rate_hz,
                    lfo_depth_octaves,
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
                prop_assert!(sample.abs() < DRIVEN_BOUND, "{sample} after {state:?}");
            }
        }
    }
}
