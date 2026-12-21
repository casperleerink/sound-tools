//! What this host holds and what the engine plays must not drift apart. Every sequence here
//! ends with the plugin playing and nothing reported.

use plugin_host::PluginFormat;
use sound_core::Changes;

use crate::support::{FORMATS, Harness, Picky, Played, id, record};

/// Engine time never goes back, so each render plays a later part of the same list.
fn played() -> Vec<Played> {
    (0..400)
        .flat_map(|index| {
            let frame = 100 + index * 512;
            [
                Played::On {
                    frame,
                    pitch: 60,
                    velocity: 100,
                },
                Played::Off {
                    frame: frame + 200,
                    pitch: 60,
                },
            ]
        })
        .collect()
}

/// In the last part of a render, so a test hears the state after its edits and not a note that
/// was already ringing.
fn plays(harness: &mut Harness) -> bool {
    let render = harness.play(8192);
    let left = render.left();
    left[left.len() / 2..].iter().any(|sample| *sample != 0.0)
}

/// The host must not have let go of the plugin that is playing, nor kept the one it loaded for
/// the edit that never was.
#[test]
fn an_edit_group_that_the_project_rejects_leaves_the_plugin_playing() {
    for format in FORMATS {
        a_rejected_group_leaves_it_playing(format);
    }
}

fn a_rejected_group_leaves_it_playing(format: PluginFormat) {
    let mut harness = Harness::new();
    harness.add_track(record(format, "piano"), played());
    assert!(plays(&mut harness), "{format:?}");

    let mut changes = Changes::new();
    changes.create(id("track/instrument"), record(format, "other"));
    changes.create(id("picky"), Picky { refuses: true });
    let error = harness
        .project
        .commit("Change the plugin", changes)
        .expect_err("the group is refused");
    assert!(error.to_string().contains("refuses"), "{error}");

    assert_eq!(harness.problems(), Vec::<String>::new(), "{format:?}");
    assert!(plays(&mut harness), "{format:?}");
    harness.plugins.poll(&harness.project);
    assert_eq!(harness.problems(), Vec::<String>::new(), "{format:?}");
    assert!(plays(&mut harness), "{format:?}");

    let mut changes = Changes::new();
    changes.create(id("track/instrument"), record(format, "other"));
    harness
        .project
        .commit("Change the plugin", changes)
        .expect("the group applies");
    assert_eq!(harness.problems(), Vec::<String>::new(), "{format:?}");
    assert!(plays(&mut harness), "{format:?}");
}

/// The host still holds the plugin of the deleted record while the project has made a new node
/// for it.
#[test]
fn a_delete_and_an_undo_before_a_poll_leave_the_plugin_playing() {
    for format in FORMATS {
        a_delete_and_an_undo_before_a_poll(format);
    }
}

fn a_delete_and_an_undo_before_a_poll(format: PluginFormat) {
    let mut harness = Harness::new();
    harness.add_track(record(format, "piano"), played());
    assert!(plays(&mut harness), "{format:?}");

    let mut changes = Changes::new();
    changes.delete(&id("track/instrument"));
    harness
        .project
        .commit("Delete the instrument", changes)
        .expect("the delete applies");
    assert!(harness.project.undo().expect("undo").is_some());

    assert_eq!(harness.problems(), Vec::<String>::new(), "{format:?}");
    assert!(plays(&mut harness), "{format:?}");
    harness.plugins.poll(&harness.project);
    assert_eq!(harness.problems(), Vec::<String>::new(), "{format:?}");
    assert!(plays(&mut harness), "{format:?}");
}

#[test]
fn undo_and_redo_of_the_record_leave_the_plugin_playing() {
    for format in FORMATS {
        undo_and_redo_of_the_record(format);
    }
}

fn undo_and_redo_of_the_record(format: PluginFormat) {
    let mut harness = Harness::new();
    harness.add_track(record(format, "piano"), played());

    let mut changes = Changes::new();
    changes.create(id("track/instrument"), record(format, "other"));
    harness
        .project
        .commit("Change the asset", changes)
        .expect("the change applies");

    for _ in 0..3 {
        assert!(harness.project.undo().expect("undo").is_some());
        harness.plugins.poll(&harness.project);
        assert!(plays(&mut harness), "{format:?}");
        assert!(harness.project.redo().expect("redo").is_some());
        harness.plugins.poll(&harness.project);
        assert!(plays(&mut harness), "{format:?}");
    }
    assert_eq!(harness.problems(), Vec::<String>::new(), "{format:?}");
}
