//! Playing: a message reaches the instrument at the start of the next audio block, whether the
//! project plays or not, and nothing is lost on the way.

use midi::INPUT_CAPACITY;
use sound_notes::{NoteEvent, Pedal, Velocity};

use crate::support::{Harness, bend, off, on, pedal, pitch};

#[test]
fn a_key_sounds_at_the_start_of_the_next_block() {
    let mut harness = Harness::new();
    // The engine has run for a while, so the frame is not zero by accident.
    harness.run(512, 512);
    assert_eq!(harness.heard(), []);

    harness.input.send(on(60, 88));
    harness.run(512, 512);
    let heard = harness.heard();
    assert_eq!(heard.len(), 1, "{heard:?}");
    // The first frame of the block that came after the message.
    assert_eq!(heard[0].0, 512);
    assert!(matches!(heard[0].1, NoteEvent::On { .. }));
}

/// The engine splits a device buffer into sub-blocks of 64 frames and takes what arrived at
/// the start of each of them, so the wait never grows with the device buffer size beyond one
/// buffer: a message that arrives during a callback sounds at the start of the next one.
#[test]
fn every_message_of_a_burst_arrives_in_order_on_one_block() {
    let mut harness = Harness::new();
    let notes = [60, 64, 67, 72];
    for pitch in notes {
        harness.input.send(on(pitch, 100));
    }
    harness.input.send(pedal(127));
    harness.run(512, 512);
    let heard = harness.heard();
    assert_eq!(heard.len(), 5, "{heard:?}");
    assert!(heard.iter().all(|(frame, _)| *frame == 0));
    let pitches: Vec<u8> = heard
        .iter()
        .filter_map(|(_, event)| match event {
            NoteEvent::On { pitch, .. } => Some(pitch.number()),
            _ => None,
        })
        .collect();
    assert_eq!(pitches, notes);
    assert!(matches!(heard[4].1, NoteEvent::Pedal(_)));
}

/// The event buffer of a port holds a fixed number of events per block. What does not fit
/// stays in the ring and goes out in the next block, so a key press is never lost.
#[test]
fn a_burst_larger_than_one_event_buffer_sounds_over_several_blocks() {
    let mut harness = Harness::new();
    let capacity = harness.control.config().event_capacity;
    let count = capacity + 40;
    for index in 0..count {
        let key = 36 + (index % 60) as u8;
        harness.input.send(if index % 120 < 60 {
            on(key, 100)
        } else {
            off(key)
        });
    }
    harness.run(64, 64);
    assert_eq!(harness.heard().len(), capacity);
    harness.run(64, 64);
    assert_eq!(harness.heard().len(), 40);
    assert_eq!(harness.keyboard.lost(), midi::Lost::default());
}

/// Switching the track releases what the keyboard holds into the instrument it plays into
/// now. Without this the offs would go to the instrument that comes next, or nowhere, and the
/// notes and the pedal of the old one would sound for ever.
#[test]
fn switching_the_port_releases_what_is_held_into_the_port_it_plays_into() {
    let mut harness = Harness::new();
    harness.input.send(pedal(127));
    harness.input.send(on(60, 88));
    harness.input.send(on(64, 88));
    harness.run(64, 64);
    assert_eq!(harness.heard().len(), 3);

    // The other instrument of the same engine: another track's synth, as the window wires it.
    let other = harness.add_ears();
    harness.wire(Some(other));

    // The offs went to the instrument that held the notes, not to the new one.
    let released = harness.heard();
    assert_eq!(
        released,
        [
            (64, NoteEvent::Pedal(Pedal::UP)),
            (64, NoteEvent::Off { pitch: pitch(60) }),
            (64, NoteEvent::Off { pitch: pitch(64) }),
        ]
    );
    assert_eq!(harness.heard_by(other), []);

    // From here on it plays into the new one.
    harness.input.send(on(67, 88));
    harness.run(64, 64);
    assert_eq!(harness.heard(), []);
    assert_eq!(harness.heard_by(other).len(), 1);
}

/// A key pressed after the track was switched, but before the poll that moves the keyboard,
/// sounds in the old instrument. It is released there before the keyboard moves on.
#[test]
fn a_key_pressed_while_the_port_switches_is_released_where_it_sounded() {
    let mut harness = Harness::new();
    let other = harness.add_ears();
    harness
        .keyboard
        .play_into(&mut harness.control, &[other])
        .unwrap();
    harness.input.send(on(60, 88));
    for _ in 0..4 {
        harness.run(64, 64);
    }
    assert_eq!(harness.keyboard.destinations(), [other]);
    assert_eq!(
        harness.heard(),
        [
            (
                0,
                NoteEvent::On {
                    pitch: pitch(60),
                    velocity: Velocity::new(88).unwrap()
                }
            ),
            (64, NoteEvent::Off { pitch: pitch(60) }),
        ]
    );
    assert_eq!(harness.heard_by(other), []);
}

/// A keyboard that is unplugged while it holds keys sends no note off, ever. The device layer
/// says so through the one release path, which is what this test sends.
#[test]
fn a_keyboard_that_goes_away_releases_what_it_held() {
    let mut harness = Harness::new();
    harness.input.send(pedal(127));
    harness.input.send(on(60, 88));
    harness.run(64, 64);
    assert_eq!(harness.heard().len(), 2);

    // What `Ports::refresh` calls when a port is gone from the machine.
    harness.input.release_held();
    harness.run(64, 64);
    assert_eq!(
        harness.heard(),
        [
            (64, NoteEvent::Pedal(Pedal::UP)),
            (64, NoteEvent::Off { pitch: pitch(60) }),
        ]
    );
}

/// A message that did not fit in the input ring may be a note off, and then its note would
/// sound for ever. Everything held goes instead.
#[test]
fn a_message_that_is_lost_releases_what_is_held() {
    let mut harness = Harness::new();
    harness.input.send(on(60, 88));
    harness.run(64, 64);
    assert_eq!(harness.heard().len(), 1);

    // Fill the ring, then one more, which is the one that is lost.
    for _ in 1..INPUT_CAPACITY {
        assert!(harness.input.send(bend(0)));
    }
    assert!(harness.input.send(on(72, 100)));
    assert!(!harness.input.send(off(72)));
    assert_eq!(harness.keyboard.lost().input, 1);

    // The ring takes several blocks to empty. The release goes out after it, so it also lets
    // go of pitch 72, whose on was still in the ring when its off was lost.
    harness.run(64 * 8, 64);
    let heard = harness.heard();
    assert_eq!(heard.len(), INPUT_CAPACITY + 2);
    let last = heard.len() - 2;
    assert_eq!(
        heard[last..]
            .iter()
            .map(|(_, event)| *event)
            .collect::<Vec<_>>(),
        [
            NoteEvent::Off { pitch: pitch(60) },
            NoteEvent::Off { pitch: pitch(72) },
        ]
    );
}
