//! Every change glides: an edit of any field while a tone plays makes no step in the sound
//! larger than the tone itself takes, where a switch would jump by a large part of its level.

use filter::{FilterState, FilterType, Slope};

use crate::support::{Rig, SAMPLE_RATE, largest_step, sine};

const HZ: f64 = 440.0;
const AMPLITUDE: f32 = 0.5;

/// The largest step of the output around an edit from `before` to `after`, against the largest
/// step of the steady output before and after it. A sine's step is its amplitude times
/// `2π f / sample rate`; a click is many times that.
fn step_ratio(before: FilterState, after: FilterState) -> f32 {
    let mut rig = Rig::new(before, sine(HZ, AMPLITUDE));
    let [settled, _] = rig.render(SAMPLE_RATE as usize / 2);
    let steady_before = largest_step(&settled[settled.len() - 4_800..]);
    rig.update(after);
    let [around, _] = rig.render(SAMPLE_RATE as usize / 2);
    let steady_after = largest_step(&around[around.len() - 4_800..]);
    let mut edit = settled[settled.len() - 1..].to_vec();
    edit.extend(&around[..4_800]);
    largest_step(&edit) / steady_before.max(steady_after)
}

#[test]
fn no_edit_steps_the_sound() {
    let base = FilterState {
        cutoff_hz: 440.0,
        resonance: 0.3,
        ..FilterState::default()
    };
    let edits = [
        (
            "cutoff",
            FilterState {
                cutoff_hz: 5_000.0,
                ..base
            },
        ),
        (
            "cutoff down",
            FilterState {
                cutoff_hz: 60.0,
                ..base
            },
        ),
        (
            "resonance",
            FilterState {
                resonance: 1.0,
                ..base
            },
        ),
        (
            "type",
            FilterState {
                kind: FilterType::HighPass,
                ..base
            },
        ),
        (
            "notch",
            FilterState {
                kind: FilterType::Notch,
                ..base
            },
        ),
        (
            "slope",
            FilterState {
                slope: Slope::TwentyFour,
                ..base
            },
        ),
        (
            "drive",
            FilterState {
                drive_db: 24.0,
                ..base
            },
        ),
        ("mix", FilterState { mix: 0.0, ..base }),
        (
            "lfo",
            FilterState {
                lfo_depth_octaves: 3.0,
                lfo_rate_hz: 8.0,
                ..base
            },
        ),
    ];
    for (name, after) in edits {
        let ratio = step_ratio(base, after);
        println!("{name}: largest step {ratio:.2} times the steady one");
        // Without the glides the cutoff edit alone steps by 7.8 times; measured by hand.
        assert!(ratio < 1.5, "{name}: {ratio}");
    }
}
