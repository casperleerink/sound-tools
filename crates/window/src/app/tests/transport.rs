//! The transport of the title row and the notices, driven by key and label.

use rune::{Key, KeyEvent, Mods};
use sound_core::Ticks;

use super::*;
use crate::app::MAIN_MODIFIER;

fn window() -> (tempfile::TempDir, rune::Runtime<State>) {
    let scratch = new_project();
    let mut window = laid_out(opened(&scratch.path().join("song")));
    redraw(&mut window);
    (scratch, window)
}

fn tempo(state: &State) -> f64 {
    let map = &state.project().project_file().tempo_map;
    map.change_at(Ticks(0)).bpm.bpm()
}

fn undo_label(state: &State) -> Option<String> {
    state.project().undo_label()
}

fn chord(window: &mut rune::Runtime<State>, key: Key, shift: bool) {
    let mods = Mods {
        shift,
        ..MAIN_MODIFIER
    };
    window.key(KeyEvent { key, mods });
    redraw(window);
}

fn frames(window: &mut rune::Runtime<State>, seconds: f64) {
    for _ in 0..(seconds * 60.0) as usize {
        redraw(window);
    }
}

#[test]
fn play_pauses_where_it_is_and_stop_goes_back_to_the_start() {
    let (_scratch, mut window) = window();
    act(
        &mut window.state,
        json!({ "label": "Play", "action": "press" }),
    );
    frames(&mut window, 0.5);
    assert!(window.state.playing);
    act(
        &mut window.state,
        json!({ "label": "Pause", "action": "press" }),
    );
    frames(&mut window, 0.1);
    let paused = window.state.playhead;
    assert!(!window.state.playing && paused.0 > 0, "{paused:?}");
    frames(&mut window, 0.1);
    assert_eq!(window.state.playhead, paused);
    act(
        &mut window.state,
        json!({ "label": "Stop", "action": "press" }),
    );
    frames(&mut window, 0.1);
    assert_eq!(window.state.playhead, Ticks(0));

    // Space plays and pauses wherever the keys are.
    key(&mut window, Key::Text(" ".into()));
    frames(&mut window, 0.1);
    assert!(window.state.playing);
}

#[test]
fn a_drag_on_the_tempo_is_one_undo_step() {
    let (_scratch, mut window) = window();
    let (x, y) = window.find("tempo").unwrap();
    window.pointer_down(x, y);
    window.frame(1.0 / 60.0);
    window.pointer_move(x, y - 10.0);
    redraw(&mut window);
    // Twenty points up: ten beats a minute faster.
    window.pointer_move(x, y - 20.0);
    redraw(&mut window);
    assert_eq!(tempo(&window.state), 130.0);
    assert_eq!(undo_label(&window.state), None);
    window.pointer_up(x, y - 20.0);
    redraw(&mut window);
    assert_eq!(
        undo_label(&window.state).as_deref(),
        Some("Change the tempo")
    );
    chord(&mut window, Key::Command('z'), false);
    assert_eq!(tempo(&window.state), 120.0);
}

#[test]
fn undo_waits_for_the_drag_on_the_tempo_and_says_why() {
    let (_scratch, mut window) = window();
    act(
        &mut window.state,
        json!({ "label": "Tempo", "action": "set", "value": 100 }),
    );
    let (x, y) = window.find("tempo").unwrap();
    window.pointer_down(x, y);
    window.frame(1.0 / 60.0);
    window.pointer_move(x, y - 20.0);
    redraw(&mut window);
    chord(&mut window, Key::Command('z'), false);
    assert_eq!(tempo(&window.state), 110.0);
    assert_eq!(
        window.state.session.notice(),
        Some("Let go of the drag first.")
    );
    // The drag ends as a step that works, which clears the notice.
    window.pointer_up(x, y - 20.0);
    redraw(&mut window);
    assert_eq!(window.state.session.notice(), None);
    chord(&mut window, Key::Command('z'), false);
    assert_eq!(tempo(&window.state), 100.0);

    // Nothing left to redo is no error.
    chord(&mut window, Key::Command('z'), true);
    chord(&mut window, Key::Command('z'), true);
    assert_eq!(tempo(&window.state), 110.0);
    assert_eq!(window.state.session.notice(), None);
}

/// Behind every dialog the window's keys do nothing: Space does not play, Cmd-Z does not undo,
/// Cmd-K does not turn on the computer keys.
#[test]
fn a_dialog_keeps_the_keys() {
    let scratch = new_project();
    std::fs::write(scratch.path().join("song/state/song/quiet.json"), "{").unwrap();
    let mut window = laid_out(opened(&scratch.path().join("song")));
    redraw(&mut window);
    act(
        &mut window.state,
        json!({ "label": "Mute Track 2", "action": "toggle" }),
    );
    let opens: [fn(&mut State); 3] = [
        |state| act(state, json!({ "action": "app.export" })),
        |state| state.problems_open = true,
        |state| state.project_menu.installed = Some(("Installed".into(), "Done.".into())),
    ];
    for open in opens {
        open(&mut window.state);
        redraw(&mut window);
        chord(&mut window, Key::Command('z'), false);
        chord(&mut window, Key::Command('k'), false);
        redraw(&mut window);
        assert!(!crate::app::chrome::dialogs(&window.state).is_empty());
        assert!(undo_label(&window.state).is_some());
        assert!(!window.state.incoming.live.computer_keys());
        // Space presses the dialog's button that has the keys, if any.
        key(&mut window, Key::Text(" ".into()));
        frames(&mut window, 0.1);
        assert!(!window.state.playing);
        key(&mut window, Key::Escape);
        window.state.problems_open = false;
        window.state.project_menu.installed = None;
        redraw(&mut window);
    }
}
