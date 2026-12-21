//! Every setting is stable: nothing grows, nothing that is not a number, the wet sound keeps
//! about the level of what goes in, the effect comes to rest, and a render is the same every
//! time.

use modulation::{DEPTH, FEEDBACK, MIX, Mode, ModulationState, RATE, SPREAD};
use proptest::prelude::*;

use crate::support::{Rig, SECOND, Signal, noise, sine};

/// The loudest full scale noise comes out at any setting, with room to spare. The peaks between
/// the notches at full feedback are 13 dB over the level of the noise.
const BOUND: f32 = 8.0;

/// A sample that is not a number, or is infinite, is silence or the limit to the effect. Only
/// the dry sound of those frames carries them; the loop comes back to the sound it had.
#[test]
fn input_that_is_not_a_number_or_infinite_does_not_break_the_loop() {
    const BROKEN: [usize; 3] = [1_000, 2_000, 3_000];
    let with_broken_frames = || -> Signal {
        let mut frame = 0_usize;
        let mut clean = sine(440.0, 0.5);
        Box::new(move || {
            frame += 1;
            let sound = clean();
            match frame {
                1_000 => [f32::NAN, f32::INFINITY],
                2_000 => [f32::NEG_INFINITY, f32::NAN],
                3_000 => [f32::MAX, -f32::MAX],
                _ => sound,
            }
        })
    };
    for mode in Mode::ALL {
        let state = ModulationState {
            mode,
            feedback: 1.0,
            ..ModulationState::default()
        };
        let [left, right] = Rig::new(state, with_broken_frames()).render(3 * SECOND);
        for (index, (left, right)) in left.iter().zip(&right).enumerate() {
            if !BROKEN.contains(&(index + 1)) {
                assert!(left.is_finite() && right.is_finite(), "{mode:?} at {index}");
            }
        }
        let [clean, _] = Rig::new(state, sine(440.0, 0.5)).render(3 * SECOND);
        let late = 2 * SECOND..3 * SECOND;
        let apart = left[late.clone()]
            .iter()
            .zip(&clean[late])
            .fold(0.0_f32, |apart, (heard, clean)| {
                apart.max((heard - clean).abs())
            });
        assert!(apart < 1e-3, "{mode:?}: {apart}");
    }
}

fn any_state() -> impl Strategy<Value = ModulationState> {
    let range = |parameter: &modulation::Parameter| parameter.min..=parameter.max;
    (
        prop_oneof![Just(Mode::Chorus), Just(Mode::Flanger), Just(Mode::Phaser)],
        range(&RATE),
        range(&DEPTH),
        range(&FEEDBACK),
        range(&SPREAD),
        range(&MIX),
    )
        .prop_map(
            |(mode, rate_hz, depth, feedback, spread, mix)| ModulationState {
                mode,
                rate_hz,
                depth,
                feedback,
                spread,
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
            let output = rig.render(2_400);
            for sample in output.iter().flatten() {
                prop_assert!(sample.is_finite());
                prop_assert!(sample.abs() < BOUND, "{sample} after {state:?}");
            }
        }
    }
}
