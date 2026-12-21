//! Every change glides: an edit of any field while a tone plays, or a new tempo, makes no step
//! in the sound larger than the delay makes by itself before and after it. A read that jumped
//! to another place in a line would step by up to twice the tone.

use delay::{DelayState, Division, Feel};

use crate::support::{Rig, SECOND, largest_step, sine, tempo, wet};

const HZ: f64 = 440.0;
/// The glide and a little after it.
const AROUND: usize = SECOND * 3 / 100;

/// The largest step of the output in the 30 ms after a change, against the largest step of the
/// output before it and in the half second after those 30 ms. After a change the repeats are
/// others, and the tone swells and beats while they settle; a click is a step many times
/// larger than any of that.
fn step_ratio(before: DelayState, change: impl FnOnce(&mut Rig)) -> f32 {
    let mut rig = Rig::new(before, sine(HZ, 0.5));
    let [settled, _] = rig.render(2 * SECOND);
    let steady = largest_step(&settled[settled.len() - SECOND / 10..]);
    change(&mut rig);
    let [around, _] = rig.render(SECOND / 2 + AROUND);
    let mut edit = settled[settled.len() - 1..].to_vec();
    edit.extend(&around[..AROUND]);
    let later = largest_step(&around[AROUND..]);
    largest_step(&edit) / steady.max(later)
}

#[test]
fn no_edit_and_no_new_tempo_steps_the_sound() {
    // Only the repeats, so no dry tone hides a step of them.
    let base = DelayState {
        feedback: 0.5,
        ..wet()
    };
    let edits = [
        (
            "division",
            DelayState {
                division: Division::Quarter,
                ..base
            },
        ),
        (
            "dotted",
            DelayState {
                feel: Feel::Dotted,
                ..base
            },
        ),
        (
            "triplet",
            DelayState {
                feel: Feel::Triplet,
                ..base
            },
        ),
        (
            "sync off",
            DelayState {
                sync: false,
                time_ms: 90.0,
                ..base
            },
        ),
        (
            "feedback up",
            DelayState {
                feedback: 0.95,
                ..base
            },
        ),
        (
            "feedback down",
            DelayState {
                feedback: 0.0,
                ..base
            },
        ),
        (
            "ping-pong",
            DelayState {
                ping_pong: true,
                ..base
            },
        ),
        (
            "low cut",
            DelayState {
                low_cut_hz: 2_000.0,
                ..base
            },
        ),
        (
            "high cut",
            DelayState {
                high_cut_hz: 200.0,
                ..base
            },
        ),
        ("mix", DelayState { mix: 0.0, ..base }),
    ];
    for (name, after) in edits {
        let ratio = step_ratio(base, |rig| rig.update(after));
        println!("{name}: largest step {ratio:.2} times the steady one");
        assert!(ratio < 1.5, "{name}: {ratio}");
    }
    for bpm in [60.0, 173.0] {
        let ratio = step_ratio(base, |rig| rig.control.set_tempo_map(tempo(bpm)));
        println!("{bpm} bpm: largest step {ratio:.2} times the steady one");
        assert!(ratio < 1.5, "{bpm} bpm: {ratio}");
    }
}
