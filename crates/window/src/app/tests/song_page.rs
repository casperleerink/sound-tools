//! The song page as the composer sees it: what it lays out, and its menus reached with the keys
//! alone, where the menu key or Shift-F10 on what has the keys opens what a right press opens.

use serde_json::json;

use super::{act, controls, key, laid_out, new_project, opened, redraw};
use crate::app::State;

fn song() -> (tempfile::TempDir, rune::Runtime<State>) {
    let scratch = new_project();
    let window = laid_out(opened(&scratch.path().join("song")));
    (scratch, window)
}

/// Gives `key` the keys, as Tab would, and presses Shift-F10: the labels of the controls then.
fn menu_of(window: &mut rune::Runtime<State>, element: &str) -> Vec<String> {
    window.update(|_, tx| tx.focus(element, true));
    redraw(window);
    window.key(rune::KeyEvent {
        key: rune::Key::Function(10),
        mods: rune::Mods {
            shift: true,
            ..rune::Mods::default()
        },
    });
    redraw(window);
    let labels = controls::collect(&window.state).controls.into_iter();
    let labels = labels.map(|control| control.label).collect();
    key(window, rune::Key::Escape);
    labels
}

#[test]
fn shift_f10_opens_the_menu_of_a_clip_a_head_a_note_and_a_device() {
    let (_scratch, mut window) = song();
    let has = |labels: &[String], label: &str| labels.iter().any(|each| each == label);

    assert!(has(&menu_of(&mut window, "clip-t00/bass"), "Export notes…"));
    assert!(has(&menu_of(&mut window, "track-t01"), "Show automation"));
    assert!(has(
        &menu_of(&mut window, "slot-instrument-header"),
        "Sampler"
    ));

    act(
        &mut window.state,
        json!({ "key": "clip-t00/bass", "action": "press", "value": { "clicks": 2 } }),
    );
    redraw(&mut window);
    assert!(has(&menu_of(&mut window, "note-0"), "Humanize"));
}
