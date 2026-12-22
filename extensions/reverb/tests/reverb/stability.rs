//! Every setting is stable: nothing grows, nothing that is not a number, the reverb comes to
//! rest, and a render is the same every time.

use proptest::prelude::*;
use reverb::ReverbState;

use crate::support::{Rig, SAMPLE_RATE, Signal, noise, peak, sine};

const SECOND: usize = SAMPLE_RATE as usize;

/// The loudest the reverb makes full scale noise, with room to spare: the tail comes out at
/// about the level of what goes in, whatever the size and the decay.
const BOUND: f32 = 8.0;

/// Freeze holds what the tail had: its level once frozen is within 2 dB of its level while it
/// played, and its peak at most 2.5 dB over its peak in as long a time. A frozen loop keeps its
/// energy exactly, yet a short decay in a large room rises by up to 1.5 dB once frozen. The
/// likely cause, not proven: the tail of a short decay is mostly the first pass, and a frozen
/// one is the sum of many, where paths through the same lines in another order arrive
/// together. A known gap.
const FREEZE_LEVEL_DB: f64 = 2.0;
const FREEZE_PEAK_DB: f64 = 2.5;

/// A sample that is not a number, or is infinite, is silence or the limit to the reverb. It
/// goes on as if nothing had happened: only the dry sound of those frames carries them.
#[test]
fn input_that_is_not_a_number_or_infinite_does_not_reach_the_tail() {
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
    let [left, right] = Rig::new(ReverbState::default(), broken).render(4 * SECOND);
    for (index, (left, right)) in left.iter().zip(&right).enumerate() {
        if !BROKEN.contains(&(index + 1)) {
            assert!(left.is_finite() && right.is_finite(), "frame {index}");
        }
    }
}

/// Mix 0 is the sound as it came in, to the bit.
#[test]
fn mix_zero_is_the_dry_sound() {
    let state = ReverbState {
        mix: 0.0,
        ..ReverbState::default()
    };
    let [left, right] = Rig::new(state, noise(0.5)).render(SECOND / 10);
    let [dry_left, dry_right] = {
        let mut dry = noise(0.5);
        let frames: Vec<[f32; 2]> = (0..SECOND / 10).map(|_| dry()).collect();
        [0, 1].map(|channel| {
            frames
                .iter()
                .map(|frame| frame[channel])
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(left, dry_left);
    assert_eq!(right, dry_right);
}

/// Many frames at once sound as one after the other, to the bit: also where the shortest delay
/// is shorter than a block, and while the pre-delay fades. Knobs that glide are left out: they
/// move once per run, so there the length of a buffer does count.
#[test]
fn a_render_is_the_same_in_buffers_of_any_length() {
    for rate in [16_000, SAMPLE_RATE] {
        let render = |buffer: usize| {
            let state = |pre_delay_ms| ReverbState {
                pre_delay_ms,
                size: 0.0,
                ..ReverbState::default()
            };
            let mut rig = Rig::at_rate(state(0.5), noise(0.5), rate);
            let mut rendered = Vec::new();
            for pre_delay_ms in [0.5, 30.0, 1.0] {
                rig.update(state(pre_delay_ms));
                rendered.extend(rig.render_in(buffer, 4_800));
            }
            rendered
        };
        let expected = render(1);
        for buffer in [7, 64, 480] {
            assert!(render(buffer) == expected, "{rate} Hz, {buffer} frames");
        }
    }
}

fn any_state() -> impl Strategy<Value = ReverbState> {
    (
        (
            0.5_f32..=250.0,
            0.2_f32..=60.0,
            0.0_f32..=1.0,
            0.0_f32..=1.0,
        ),
        (0.0_f32..=1.0, 20.0_f32..=20_000.0, 20.0_f32..=20_000.0),
        (0.0_f32..=1.0, 0.0_f32..=1.0, any::<bool>()),
    )
        .prop_map(
            |(
                (pre_delay_ms, decay_seconds, size, damping),
                (diffusion, low_cut_hz, high_cut_hz),
                (width, mix, freeze),
            )| ReverbState {
                pre_delay_ms,
                decay_seconds,
                size,
                damping,
                diffusion,
                low_cut_hz,
                high_cut_hz,
                width,
                mix,
                freeze,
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
            let output = rig.render(4_800);
            for sample in output.iter().flatten() {
                prop_assert!(sample.is_finite());
                prop_assert!(sample.abs() < BOUND, "{sample} after {state:?}");
            }
        }
    }
}

/// The level and the peak of the output over 3 s while full scale noise plays, and over 3 s
/// once freeze turns on while the noise goes on, in dB from the first. The tail of a long
/// decay grows for a while before it settles, so the noise plays for half the decay first.
fn freeze_changes(before: ReverbState) -> (f32, f64, f64) {
    let mut rig = Rig::new(before, noise(1.0));
    let settle = SECOND + (before.decay_seconds * 0.5 * SAMPLE_RATE as f32) as usize;
    rig.render(settle);
    let level = |[left, right]: &[Vec<f32>; 2]| {
        let rms = crate::support::rms(left).hypot(crate::support::rms(right));
        (rms, peak(left).max(peak(right)))
    };
    let (playing_rms, playing_peak) = level(&rig.render(3 * SECOND));
    rig.update(ReverbState {
        freeze: true,
        ..before
    });
    let (frozen_rms, frozen_peak) = level(&rig.render(3 * SECOND));
    let db = |after: f64, before: f64| 20.0 * (after / before).log10();
    (
        frozen_peak,
        db(frozen_rms, playing_rms),
        db(f64::from(frozen_peak), f64::from(playing_peak)),
    )
}

/// Freeze over a short decay in a large room with strong damping, while loud noise plays,
/// the case the milestone check found holding a tail about 80 times full scale.
#[test]
fn freeze_over_a_short_decay_while_loud_noise_plays_keeps_its_level() {
    let before = ReverbState {
        pre_delay_ms: 0.5,
        decay_seconds: 0.2,
        size: 0.88,
        damping: 0.9,
        diffusion: 0.0,
        width: 0.0,
        mix: 0.6,
        ..ReverbState::default()
    };
    let (frozen, level, peak) = freeze_changes(before);
    println!("frozen: peak {frozen:.2}, level {level:+.2} dB, peak {peak:+.2} dB");
    assert!(frozen < BOUND, "{frozen}");
    assert!(
        level.abs() < FREEZE_LEVEL_DB && peak < FREEZE_PEAK_DB,
        "{level} {peak}"
    );
}
