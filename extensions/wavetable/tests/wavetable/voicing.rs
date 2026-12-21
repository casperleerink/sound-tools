//! Poly and mono, legato, glide, the pedal, the polyphony, and that nothing is ever stuck.

use wavetable::WavetableState;
use wavetable::state::{Oscillator, VoiceMode, Voicing};

use crate::sound::plain;
use crate::support::{Harness, Track, frames, level_at, loudest_hz, note, peak, pedal, rms, ticks};

fn hz(pitch: u8) -> f32 {
    440.0 * ((f32::from(pitch) - 69.0) / 12.0).exp2()
}

fn with_voicing(voicing: Voicing) -> WavetableState {
    WavetableState {
        voicing,
        ..plain(Oscillator::default())
    }
}

const MONO: Voicing = Voicing {
    mode: VoiceMode::Mono,
    polyphony: 8,
    glide_seconds: 0.0,
};

/// The level of the fundamental of each of `pitches` in `samples`.
fn fundamentals(samples: &[f32], pitches: &[u8]) -> Vec<f32> {
    pitches
        .iter()
        .map(|pitch| level_at(samples, hz(*pitch)))
        .collect()
}

#[test]
fn a_chord_plays_every_note_in_poly_and_one_in_mono() {
    let chord: Vec<_> = [60, 64, 67]
        .map(|pitch| note(0, ticks(1.0), pitch, 127))
        .to_vec();
    let mut poly = Harness::with_notes(chord.clone(), plain(Oscillator::default()));
    let steady = poly.play_left(frames(0.8))[frames(0.5)..].to_vec();
    assert!(
        fundamentals(&steady, &[60, 64, 67])
            .iter()
            .all(|level| *level > 0.02)
    );

    let mut mono = Harness::with_notes(chord, with_voicing(MONO));
    let steady = mono.play_left(frames(0.8))[frames(0.5)..].to_vec();
    let levels = fundamentals(&steady, &[60, 64, 67]);
    assert_eq!(
        levels.iter().filter(|level| **level > 0.02).count(),
        1,
        "{levels:?}"
    );
}

/// Mono: a key pressed while another is held moves the note there without starting its
/// envelope again, and letting go of it goes back to the key still held.
#[test]
fn mono_moves_a_held_note_without_starting_it_again() {
    let notes = vec![
        note(0, ticks(1.5), 60, 127),
        note(ticks(0.5), ticks(0.5), 67, 127),
    ];
    let mut harness = Harness::with_notes(notes, with_voicing(MONO));
    let left = harness.play_left(frames(1.4));
    let level = |from: f32| rms(&left[frames(from)..frames(from + 0.05)]);
    // At its sustain before and after the second key: no new attack.
    assert!((level(0.4) / level(0.55) - 1.0).abs() < 0.05);
    let pitch = |from: f32| loudest_hz(&left[frames(from)..frames(from) + 8_192], 200.0, 450.0);
    assert!(
        (pitch(0.55) / hz(67) - 1.0).abs() < 0.003,
        "{}",
        pitch(0.55)
    );
    assert!((pitch(1.1) / hz(60) - 1.0).abs() < 0.003, "{}", pitch(1.1));
}

/// A stop sends `AllOff`: every voice, held or under the pedal, ends within its release, and
/// then the synth makes exact silence.
#[test]
fn a_stop_silences_every_voice_within_its_release() {
    let track = Track {
        notes: [60, 64, 67, 71]
            .map(|pitch| note(0, ticks(10.0), pitch, 127))
            .to_vec(),
        pedal: vec![pedal(0, 127)],
        ..Track::default()
    };
    let mut harness = Harness::with(track, WavetableState::default());
    harness.play(frames(0.5));
    harness.project.engine().stop();
    let [left, right] = harness.render(frames(1.0));
    assert!(peak(&left[..frames(0.1)]) > 0.0);
    // The release takes 0.3 s.
    assert_eq!(peak(&left[frames(0.35)..]), 0.0);
    assert_eq!(peak(&right[frames(0.35)..]), 0.0);
}
