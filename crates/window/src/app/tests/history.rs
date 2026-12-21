//! The History tab, driven by key, pointer and label on a new project with real edits: a press
//! or the keys write a point's files back, the menu renames, keeps, merges and folds away, and
//! going elsewhere waits for a drag or a take.

use rune::{Key, KeyEvent, Mods};
use runtime::session::Drag;
use sound_core::{InstanceId, Line, PointId};

use super::super::panel::LeftPanel;
use super::*;

const SYNTH: &str = "song/t00/synth";

/// The window of a new project without the agent, its History tab open.
fn history(scratch: &tempfile::TempDir) -> rune::Runtime<State> {
    let mut state = opened(&scratch.path().join("song"));
    state.panel = LeftPanel::new(None, None);
    state.set_panel_open(true);
    let mut window = laid_out(state);
    redraw(&mut window);
    window
}

/// One point: the synth's cutoff, under `label`.
fn edit(window: &mut rune::Runtime<State>, label: &str, cutoff: f64) -> PointId {
    let synth = InstanceId::new(SYNTH).unwrap();
    let session = &mut window.state.session;
    session
        .set(label, &synth, &[("cutoff_hz", cutoff)])
        .unwrap();
    redraw(window);
    current(window)
}

fn current(window: &rune::Runtime<State>) -> PointId {
    window.state.project().history().unwrap().current()
}

fn cutoff(window: &rune::Runtime<State>) -> Option<f64> {
    record(&window.state, "song/t00/synth.json")["state"]["cutoff_hz"].as_f64()
}

fn points(window: &rune::Runtime<State>) -> usize {
    let history = window.state.project().history().unwrap();
    history.points(1000).unwrap().len()
}

fn line(window: &rune::Runtime<State>, point: PointId) -> Line {
    let history = window.state.project().history().unwrap();
    history.line_of(point).unwrap().unwrap().clone()
}

fn go_to(window: &mut rune::Runtime<State>, point: PointId) {
    assert!(window.state.session.go_to(point));
    redraw(window);
}

fn row(point: PointId) -> String {
    format!("history-row-{}", point.short())
}

fn card(start: PointId) -> String {
    format!("history-card-{}", start.short())
}

fn shows(window: &rune::Runtime<State>, key: &str) -> bool {
    window.find(key).is_some()
}

/// Rows glide to where they go: a pointer finds them once they are there.
fn settle(window: &mut rune::Runtime<State>) {
    for _ in 0..30 {
        window.frame(0.1);
    }
}

fn press(window: &mut rune::Runtime<State>, key: &str) {
    settle(window);
    click(window, key);
}

fn right_click(window: &mut rune::Runtime<State>, key: &str) {
    settle(window);
    let (x, y) = window.find(key).unwrap_or_else(|| panic!("no {key}"));
    window.secondary_down(x, y);
    window.secondary_up(x, y);
    redraw(window);
}

fn type_text(window: &mut rune::Runtime<State>, words: &str) {
    window.key(KeyEvent {
        key: Key::Text(words.into()),
        mods: Mods::default(),
    });
    redraw(window);
}

/// Picks the item of the open menu that says `label`.
fn pick(window: &mut rune::Runtime<State>, label: &str) {
    let controls = chrome_controls(&window.state);
    let key = control(&controls, label).key.clone();
    press(window, &key);
}

/// Version 1 to `first`, and version 2 from the start to `second`, back on `first`.
fn two_versions(window: &mut rune::Runtime<State>) -> (PointId, PointId, PointId) {
    let start = current(window);
    let first = edit(window, "Change the cutoff", 600.0);
    go_to(window, start);
    let second = edit(window, "Change the cutoff", 900.0);
    go_to(window, first);
    (start, first, second)
}

#[test]
fn a_press_on_a_row_writes_its_files_back_and_makes_no_point() {
    let scratch = new_project();
    let mut window = history(&scratch);
    let start = current(&window);
    let before = cutoff(&window);
    let changed = edit(&mut window, "Change the cutoff", 600.0);
    let made = points(&window);

    press(&mut window, &row(start));
    assert_eq!(current(&window), start);
    assert_eq!(cutoff(&window), before);

    press(&mut window, &row(changed));
    assert_eq!(current(&window), changed);
    assert_eq!(cutoff(&window), Some(600.0));
    assert_eq!(points(&window), made);
}

#[test]
fn the_menu_renames_and_folds_away_and_folded_away_versions_show_again() {
    let scratch = new_project();
    let mut window = history(&scratch);
    let (_, first, second) = two_versions(&mut window);

    right_click(&mut window, &row(first));
    pick(&mut window, "Rename");
    type_text(&mut window, "Longer tail");
    key(&mut window, Key::Enter);
    assert_eq!(line(&window, first).name.as_deref(), Some("Longer tail"));
    assert!(line(&window, first).named_by_hand);

    let second_card = card(line(&window, second).start);
    right_click(&mut window, &second_card);
    pick(&mut window, "Fold away");
    assert!(line(&window, second).set_aside);
    assert!(!shows(&window, &second_card));
    press(&mut window, "history-folded-away");
    assert!(shows(&window, &second_card));
    right_click(&mut window, &second_card);
    pick(&mut window, "Bring back");
    assert!(!line(&window, second).set_aside);
}

#[test]
fn merge_brings_another_version_into_this_one_as_one_new_point() {
    let scratch = new_project();
    let mut window = history(&scratch);
    let (_, first, second) = two_versions(&mut window);
    let into = line(&window, first).title();

    let second_card = card(line(&window, second).start);
    right_click(&mut window, &second_card);
    let controls = chrome_controls(&window.state);
    control(
        &controls,
        &format!("Merge into \u{201c}{into}\u{201d}, keep mine"),
    );
    pick(&mut window, &format!("Merge into \u{201c}{into}\u{201d}"));
    let history = window.state.project().history().unwrap();
    let merged = history.parents(history.current()).unwrap();
    assert_eq!(merged, [first, second]);
    assert_eq!(cutoff(&window), Some(900.0));
}

#[test]
fn going_elsewhere_waits_for_a_drag_and_a_take_and_says_why() {
    let scratch = new_project();
    let mut window = history(&scratch);
    let (start, first, second) = two_versions(&mut window);

    let mut drag = Drag::new("Change the cutoff");
    let synth = InstanceId::new(SYNTH).unwrap();
    (window.state.session)
        .play(&mut drag, &synth, &[("cutoff_hz", 700.0)])
        .unwrap();
    press(&mut window, &row(start));
    assert_eq!(
        window.state.session.notice(),
        Some("Let go of the drag first.")
    );
    assert!(shows(&window, "notices"), "the notice shows");
    window.state.session.finish(drag);
    let here = current(&window);

    // A take of the computer keys, by the transport's Record.
    window.key(super::host::event("cmd-k"));
    redraw(&mut window);
    act(
        &mut window.state,
        json!({ "label": "Record", "action": "press" }),
    );
    let start = std::time::Instant::now();
    while !window.state.session.recording() {
        assert!(start.elapsed().as_secs() < 30, "the take did not start");
        redraw(&mut window);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let (second_card, into) = (
        card(line(&window, second).start),
        line(&window, first).title(),
    );
    right_click(&mut window, &second_card);
    pick(&mut window, &format!("Merge into \u{201c}{into}\u{201d}"));
    assert_eq!(window.state.session.notice(), Some("Stop recording first."));
    assert_eq!(current(&window), here);
}

#[test]
fn work_taken_back_shows_between_changes_and_a_press_goes_there() {
    let scratch = new_project();
    let mut window = history(&scratch);
    edit(&mut window, "Change the cutoff", 600.0);
    edit(&mut window, "Change the cutoff", 700.0);
    let undone_tip = edit(&mut window, "Change the cutoff", 800.0);
    window.state.session.undo();
    window.state.session.undo();
    edit(&mut window, "Change the resonance", 900.0);

    let controls = chrome_controls(&window.state);
    let taken_back = control(&controls, "2 changes taken back").key.clone();
    let help = window
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(&taken_back));
    let help = format!("{:?}", help.unwrap());
    assert!(help.contains("This undo keeps work as a version"), "{help}");
    // Its key as this system draws it.
    let caps = match cfg!(target_os = "macos") {
        true => "version: ⌥ ⌘ Z",
        false => "version: Ctrl Alt Z",
    };
    assert!(help.contains(caps), "{help}");
    press(&mut window, &taken_back);
    assert_eq!(current(&window), undone_tip);
}

#[test]
fn a_project_whose_history_does_not_open_says_it_keeps_none() {
    let scratch = new_project();
    let folder = scratch.path().join("song");
    let kept = folder.join(sound_core::HISTORY_FOLDER);
    if kept.exists() {
        std::fs::remove_dir_all(&kept).unwrap();
    }
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, "").unwrap();
    // In place: a run without a window would open a copy, whose history is new.
    let mut state = State::open(Options {
        folder,
        headless: true,
        play: None,
        main: None,
        act: Some(Vec::new()),
    })
    .unwrap();
    state.panel = LeftPanel::new(None, None);
    state.set_panel_open(true);
    let mut window = laid_out(state);
    redraw(&mut window);
    assert!(window.state.project().history().is_none());
    let texts: Vec<String> = (window.elements().into_iter())
        .filter_map(|element| element.text)
        .collect();
    assert!(
        texts
            .iter()
            .any(|text| text == "This project keeps no history."),
        "{texts:?}"
    );
}
