//! The warm character: a voice is a full scale saw into the filter, so warm bends its peak at
//! moderate resonance, and its sound comes as late as the oversampling.

use instrument::{FilterCharacter, SynthState, Waveform};

use crate::support::{Harness, SAMPLE_RATE, level_at, note};

const SECOND: usize = SAMPLE_RATE as usize;

/// A3 held, its fourth harmonic on the cutoff at resonance 0.5: half a second once it has
/// settled.
fn held(character: FilterCharacter) -> Vec<f32> {
    let state = SynthState {
        waveform: Waveform::Saw,
        cutoff_hz: 880.0,
        resonance: 0.5,
        character,
        sustain: 1.0,
        gain: 0.25,
        ..SynthState::default()
    };
    let output = Harness::with_track(vec![note(0, 3_840, 57, 127)], state).play(2 * SECOND);
    output[SECOND / 2..SECOND].to_vec()
}

/// The harmonic on the peak comes out quieter when warm; the fundamental, far under the cutoff,
/// keeps its level.
#[test]
fn at_moderate_resonance_a_warm_voice_bends_its_peak() {
    let (clean, warm) = (held(FilterCharacter::Clean), held(FilterCharacter::Warm));
    let db = |samples: &[f32], hz: f32| 20.0 * level_at(samples, hz).log10();
    let peak = db(&warm, 880.0) - db(&clean, 880.0);
    let fundamental = db(&warm, 220.0) - db(&clean, 220.0);
    println!("warm against clean: peak {peak:.2} dB, fundamental {fundamental:.2} dB");
    assert!(peak < -3.0, "{peak}");
    assert!(fundamental.abs() < 1.0, "{fundamental}");
}
