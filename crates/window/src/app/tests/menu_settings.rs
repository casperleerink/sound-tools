//! The project menu, the app's keys and Settings, driven by key and label.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rune::{Key, KeyEvent, Mods};
use sound_core::DeviceChoice;

use super::super::keys::Keys;
use super::super::menu::{Pick, picks};
use super::super::settings::{DeviceList, Section};
use super::*;
use crate::app::MAIN_MODIFIER;
use crate::shell::Projects;
use sound_typescript::preferences::Preferences;

fn window_of(state: State) -> rune::Runtime<State> {
    let mut window = laid_out(state);
    redraw(&mut window);
    window
}

/// The window of a new project in `scratch`, which keeps the composer's keys and the projects
/// of the machine in `scratch/support`.
fn kept(scratch: &tempfile::TempDir) -> State {
    let mut state = opened(&scratch.path().join("song"));
    let support = scratch.path().join("support");
    let here = state.project().root().to_path_buf();
    state.shell = Projects::new(Some(support.clone()), true, Some(here));
    state.keys = Keys::open(Some(runtime::app::shortcuts_file(&support))).0;
    state
}

/// `state` without the agent sidebar, so Settings opens on Audio.
fn without_agent(mut state: State) -> State {
    state.panel.agent = None;
    state
}

/// `c` with cmd, and shift when `shift`.
fn chord(window: &mut rune::Runtime<State>, c: char, shift: bool) {
    let mods = Mods {
        shift,
        ..MAIN_MODIFIER
    };
    window.key(KeyEvent {
        key: Key::Command(c),
        mods,
    });
    redraw(window);
}

fn labels(state: &State) -> Vec<String> {
    let controls = controls::collect(state).controls.into_iter();
    controls.map(|control| control.label).collect()
}

#[test]
fn the_menu_has_the_old_entries_in_their_order_and_the_keys_the_composer_gives_them() {
    let scratch = new_project();
    let mut state = kept(&scratch);
    let shown: Vec<(Pick, String)> = picks(&state)
        .into_iter()
        .map(|(pick, label, _)| (pick, label))
        .collect();
    let mut expected = vec![
        (Pick::Export, "Export audio…"),
        (Pick::ExportSelection, "Export selection…"),
        (Pick::Undo, "Undo"),
        (Pick::Redo, "Redo"),
        (Pick::NewProject, "New project…"),
        (Pick::SaveAsTemplate, "Save as template…"),
        (Pick::OpenProject, "Open project…"),
        (Pick::OpenRecent, "Open recent"),
        (
            Pick::Reveal,
            if cfg!(target_os = "macos") {
                "Reveal project folder"
            } else {
                "Show project folder"
            },
        ),
        (Pick::Terminal, "Open terminal in project folder"),
    ];
    if cfg!(unix) {
        expected.push((Pick::InstallTool, "Install command line tool"));
    }
    expected.push((Pick::Settings, "Settings…"));
    let expected: Vec<(Pick, String)> = expected
        .into_iter()
        .map(|(pick, label)| (pick, label.into()))
        .collect();
    assert_eq!(shown, expected);

    // Undo says what it takes back, with the key it has now.
    act(
        &mut state,
        json!({ "label": "Mute Track 2", "action": "toggle" }),
    );
    let undo = |state: &State| {
        picks(state)
            .into_iter()
            .find(|(pick, ..)| *pick == Pick::Undo)
            .unwrap()
    };
    let (_, label, key) = undo(&state);
    assert!(
        label.starts_with("Undo ") && label.len() > "Undo ".len(),
        "{label}"
    );
    assert_eq!(key, Some(super::super::keys::key_label("cmd-z")));
    state
        .keys
        .keymap
        .set_keys("app.undo", vec!["cmd-u".into()])
        .unwrap();
    assert_eq!(undo(&state).2, Some(super::super::keys::key_label("cmd-u")));
}

#[test]
fn the_menu_opens_by_key_moves_by_arrows_and_letters_and_a_pick_closes_it() {
    let scratch = new_project();
    let mut window = window_of(kept(&scratch));
    tab_to(&mut window, "project-menu");
    key(&mut window, Key::Text(" ".into()));
    assert!(window.state.project_menu.open);
    assert!(labels(&window.state).contains(&"Settings…".to_string()));

    // Escape closes it and gives the keys back to the name.
    key(&mut window, Key::Escape);
    assert!(!window.state.project_menu.open);
    assert_eq!(focused(&window).as_deref(), Some("project-menu"));

    key(&mut window, Key::Text(" ".into()));
    assert!(window.state.project_menu.open);
    key(&mut window, Key::Down);
    // A letter goes to the entry it starts.
    key(&mut window, Key::Text("s".into()));
    let at = focused(&window).unwrap();
    let entry = controls::collect(&window.state)
        .controls
        .into_iter()
        .find(|control| control.key == at);
    assert_eq!(
        entry.map(|entry| entry.label).as_deref(),
        Some("Save as template…")
    );
    key(&mut window, Key::Enter);
    assert!(!window.state.project_menu.open);
    assert!(
        window.state.shell.dialog.is_some(),
        "the pick saves as a template"
    );
}

#[test]
fn open_recent_shows_the_recent_projects_beside_it_and_a_pick_opens_one() {
    let scratch = new_project();
    let support = scratch.path().join("support");
    let sketch = scratch.path().join("sketch");
    runtime::templates::write(&sketch, daw()).unwrap();
    let sketch = dunce::canonicalize(sketch).unwrap();
    runtime::app::remember_project_in(&support, &sketch).unwrap();
    let mut window = window_of(kept(&scratch));
    tab_to(&mut window, "project-menu");
    key(&mut window, Key::Text(" ".into()));
    while !focused(&window).is_some_and(|at| {
        controls::collect(&window.state)
            .controls
            .iter()
            .any(|control| control.key == at && control.label == "Open recent")
    }) {
        key(&mut window, Key::Down);
    }
    key(&mut window, Key::Right);
    let sub = focused(&window).unwrap();
    assert!(sub.ends_with("-sub-item0"), "{sub}");
    assert!(labels(&window.state).contains(&"sketch".to_string()));
    key(&mut window, Key::Left);
    assert!(!labels(&window.state).contains(&"sketch".to_string()));
    assert!(window.state.project_menu.open);

    act(
        &mut window.state,
        json!({ "label": "Open recent", "action": "press" }),
    );
    act(
        &mut window.state,
        json!({ "label": "sketch", "action": "press" }),
    );
    assert_eq!(window.state.shell.opened.as_deref(), Some(sketch.as_path()));
    assert!(!window.state.project_menu.open);
}

#[test]
fn an_agent_opens_the_menu_and_picks_by_label_and_an_entry_that_is_off_does_nothing() {
    let scratch = new_project();
    let mut state = kept(&scratch);
    act(
        &mut state,
        json!({ "key": "project-menu", "action": "press" }),
    );
    let off = try_act(&mut state, json!({ "label": "Undo", "action": "press" }));
    assert!(off.is_err(), "nothing to undo yet");
    act(
        &mut state,
        json!({ "label": "Settings…", "action": "press" }),
    );
    assert!(!state.project_menu.open);
    // With an agent sidebar the page opens on Agents.
    assert_eq!(
        state.settings.page.as_ref().map(|page| page.section),
        Some(Section::Agents)
    );
}

fn device(id: &str, name: &str) -> DeviceChoice {
    DeviceChoice {
        id: id.into(),
        name: name.into(),
    }
}

/// Settings lists the devices of the machine each time it opens, so an interface plugged in
/// since is offered. Never on a timer: listing can take a while, and on Linux it opens each
/// device.
#[test]
fn settings_lists_the_devices_each_time_it_opens_and_escape_gives_the_keys_back() {
    let scratch = new_project();
    let outputs = Arc::new(Mutex::new(vec![device("speakers", "Speakers")]));
    let listed = Arc::new(AtomicUsize::new(0));
    let mut state = without_agent(kept(&scratch));
    state.settings.list = Arc::new({
        let (outputs, listed) = (outputs.clone(), listed.clone());
        move || {
            listed.fetch_add(1, Ordering::Relaxed);
            DeviceList {
                outputs: outputs.lock().unwrap().clone(),
                inputs: Vec::new(),
            }
        }
    });
    let mut window = window_of(state);
    tab_to(&mut window, "track-t00");
    assert_eq!(listed.load(Ordering::Relaxed), 0);

    chord(&mut window, ',', false);
    assert_eq!(listed.load(Ordering::Relaxed), 1);
    assert_eq!(focused(&window).as_deref(), Some("settings-back"));
    assert!(labels(&window.state).contains(&"Output: Speakers".to_string()));
    // The project under it is not there to act on.
    assert!(!labels(&window.state).contains(&"Mute Track 2".to_string()));

    key(&mut window, Key::Escape);
    assert!(window.state.settings.page.is_none());
    assert_eq!(focused(&window).as_deref(), Some("track-t00"));
    outputs
        .lock()
        .unwrap()
        .push(device("interface", "Interface"));
    for _ in 0..60 {
        redraw(&mut window);
    }
    assert_eq!(listed.load(Ordering::Relaxed), 1);

    chord(&mut window, ',', false);
    assert_eq!(listed.load(Ordering::Relaxed), 2);
    assert!(labels(&window.state).contains(&"Output: Interface".to_string()));
}

#[test]
fn a_picked_device_is_kept_for_the_machine_and_a_missing_one_says_what_plays() {
    let scratch = new_project();
    let file = scratch.path().join("support/audio-devices.json");
    let mut state = without_agent(kept(&scratch));
    state.settings = super::super::settings::Settings::new(
        Arc::new(|| DeviceList {
            outputs: vec![
                device("speakers", "Speakers"),
                device("interface", "Interface"),
            ],
            inputs: vec![device("mic", "Microphone")],
        }),
        Some(file.clone()),
        "Speakers".into(),
    );
    act(&mut state, json!({ "action": "app.settings" }));
    let note = |state: &State, label: &str| {
        control(&controls::collect(state).controls, label)
            .value
            .clone()
    };
    assert_eq!(
        note(&state, "Output: System default"),
        Some(json!("Speakers"))
    );

    act(
        &mut state,
        json!({ "label": "Output: Interface", "action": "press" }),
    );
    act(
        &mut state,
        json!({ "label": "Input: Microphone", "action": "press" }),
    );
    let kept = runtime::app::ChosenDevices::read(&file);
    assert_eq!(
        (kept.output.as_deref(), kept.input.as_deref()),
        (Some("interface"), Some("mic"))
    );
    assert_eq!(
        control(&controls::collect(&state).controls, "Output: Interface").checked,
        Some(true)
    );
    // The interface is gone, so the speakers play.
    assert_eq!(
        note(&state, "Output: Interface"),
        Some(json!("Not available. Playing on Speakers"))
    );
}

/// The line between two rows has a point of its own, so a chosen or hovered row's fill never
/// covers it.
#[test]
fn a_chosen_row_leaves_the_line_under_it_uncovered() {
    let scratch = new_project();
    let mut window = window_of(without_agent(kept(&scratch)));
    chord(&mut window, ',', false);
    act(
        &mut window.state,
        json!({ "label": "Shortcuts", "action": "press" }),
    );
    act(
        &mut window.state,
        json!({ "key": "shortcut-app.undo", "action": "press" }),
    );
    redraw(&mut window);
    let rect = |key: &str| window.presented(key).unwrap().0;
    let (chosen, next) = (rect("shortcut-app.undo"), rect("shortcut-app.redo"));
    assert_eq!(next[1] - (chosen[1] + chosen[3]), 1.0);
}

#[test]
fn a_key_pressed_on_an_action_becomes_its_key_and_the_file_keeps_it() {
    let scratch = new_project();
    let file = runtime::app::shortcuts_file(&scratch.path().join("support"));
    let mut window = window_of(kept(&scratch));
    chord(&mut window, ',', false);
    act(
        &mut window.state,
        json!({ "label": "Shortcuts", "action": "press" }),
    );
    redraw(&mut window);
    tab_to(&mut window, "shortcut-app.new_project");

    // Escape leaves it as it was, Tab moves on.
    key(&mut window, Key::Enter);
    assert_eq!(
        window
            .state
            .settings
            .page
            .as_ref()
            .unwrap()
            .waiting
            .as_deref(),
        Some("app.new_project")
    );
    key(&mut window, Key::Escape);
    assert!(
        window.state.settings.page.is_some(),
        "Escape ended the wait, not the page"
    );
    assert_eq!(window.state.keys.keymap.keys("app.new_project"), ["cmd-n"]);
    key(&mut window, Key::Enter);
    key(&mut window, Key::Tab);
    assert_eq!(window.state.settings.page.as_ref().unwrap().waiting, None);
    assert_ne!(
        focused(&window).as_deref(),
        Some("shortcut-app.new_project")
    );

    // Shift-Tab back to the row.
    for _ in 0..2 {
        window.key(KeyEvent {
            key: Key::Tab,
            mods: Mods {
                shift: true,
                ..Mods::default()
            },
        });
        redraw(&mut window);
    }
    assert_eq!(
        focused(&window).as_deref(),
        Some("shortcut-app.new_project")
    );
    key(&mut window, Key::Text(" ".into()));
    chord(&mut window, 'p', true);
    assert_eq!(
        window.state.keys.keymap.keys("app.new_project"),
        ["cmd-shift-p"]
    );
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(written, json!({ "app.new_project": ["cmd-shift-p"] }));

    // The new key does it, and the menu shows it.
    key(&mut window, Key::Escape);
    chord(&mut window, 'p', true);
    assert!(window.state.shell.dialog.is_some());
    let shown = picks(&window.state)
        .into_iter()
        .find(|(pick, ..)| *pick == Pick::NewProject);
    assert_eq!(
        shown.unwrap().2,
        Some(super::super::keys::key_label("cmd-shift-p"))
    );
}

#[test]
fn a_key_file_of_the_gpui_app_works_and_a_key_two_actions_share_is_said_in_plain_words() {
    let scratch = new_project();
    let file = runtime::app::shortcuts_file(&scratch.path().join("support"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        &file,
        r#"{ "app.settings": ["cmd-shift-s"], "app.export": ["cmd-n"] }"#,
    )
    .unwrap();
    let mut window = window_of(kept(&scratch));
    chord(&mut window, 's', true);
    assert!(
        window.state.settings.page.is_some(),
        "the old name of Settings keeps its key"
    );

    act(
        &mut window.state,
        json!({ "label": "Shortcuts", "action": "press" }),
    );
    redraw(&mut window);
    let shared = window.find("shortcut-hint-app.export");
    assert!(shared.is_some(), "the export says it shares cmd-n");

    // A tool's action on undo's key does nothing, and says so.
    let tool = window
        .state
        .keys
        .keymap
        .groups()
        .find(|group| group.name != "app")
        .cloned();
    if let Some(tool) = tool {
        let id = sound_typescript::shortcuts::id(&tool.name, &tool.actions[0].name);
        act(
            &mut window.state,
            json!({ "key": format!("shortcut-{id}"), "action": "set", "value": "cmd-z" }),
        );
        redraw(&mut window);
        assert!(window.find(&format!("shortcut-hint-{id}")).is_some());
    }

    // Back to the usual keys, one, then all.
    act(
        &mut window.state,
        json!({ "label": "Settings…: back to its usual key", "action": "press" }),
    );
    assert_eq!(window.state.keys.keymap.keys("app.settings"), ["cmd-,"]);
    act(
        &mut window.state,
        json!({ "label": "Back to the usual keys", "action": "press" }),
    );
    assert_eq!(
        window.state.keys.keymap.keys("app.export"),
        Vec::<String>::new()
    );
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(written, json!({}));
}

#[test]
fn the_search_finds_actions_by_their_words_or_their_key() {
    let scratch = new_project();
    let mut state = kept(&scratch);
    act(&mut state, json!({ "action": "app.settings" }));
    act(
        &mut state,
        json!({ "label": "Shortcuts", "action": "press" }),
    );
    act(
        &mut state,
        json!({ "label": "Find", "action": "commit", "value": "agent" }),
    );
    let rows: Vec<String> = (controls::collect(&state).controls.into_iter())
        .filter(|control| control.key.starts_with("shortcut-app."))
        .map(|control| control.label)
        .collect();
    assert_eq!(rows, ["Go to the agent", "Stop the agent"]);
}

/// Audio with simulated devices, the chosen output gone, for an agent to look at:
/// `SNAPS=<folder> cargo nextest run -p sound-window audio_picture`.
#[test]
fn audio_picture() {
    let Ok(folder) = std::env::var("SNAPS") else {
        return;
    };
    let scratch = new_project();
    let mut state = without_agent(kept(&scratch));
    let file = scratch.path().join("support/audio-devices.json");
    let chosen = runtime::app::ChosenDevices {
        output: Some("interface".into()),
        output_name: Some("Studio Interface".into()),
        ..Default::default()
    };
    chosen.remember(&file).unwrap();
    state.settings = super::super::settings::Settings::new(
        Arc::new(|| DeviceList {
            outputs: vec![
                device("speakers", "MacBook Pro Speakers"),
                device("blackhole", "BlackHole 2ch"),
            ],
            inputs: vec![device("mic", "MacBook Pro Microphone")],
        }),
        Some(file),
        "MacBook Pro Speakers".into(),
    );
    act(&mut state, json!({ "action": "app.settings" }));
    let png = std::path::PathBuf::from(folder).join("settings-audio.png");
    let spec = rune::AppSpec {
        min_size: Some(MIN_SIZE),
        poll: Some(poll),
        setup: Some(setup),
        on_key: Some(on_key),
        fonts: &crate::FONTS,
        families: ("Inter Display", "ui-monospace"),
        ..rune::AppSpec::new("song", (1470.0, 920.0), || unreachable!(), view)
    };
    rune::App::new(spec)
        .args(["--snap".to_string(), png.display().to_string()])
        .init(move || state)
        .run();
    assert!(png.exists());
}

#[test]
fn the_search_passes_on_the_apps_keys_that_never_type_and_escape_leaves_it_then_the_page() {
    let scratch = new_project();
    let mut window = window_of(without_agent(kept(&scratch)));
    chord(&mut window, ',', false);
    click(&mut window, "settings-shortcuts");
    redraw(&mut window);
    click(&mut window, "shortcuts-search");
    window.key(KeyEvent {
        key: Key::Text("k".into()),
        mods: Mods::default(),
    });
    chord(&mut window, 'k', false);
    assert!(window.state.session.transport().keys);
    assert_eq!(window.state.settings.search.text, "k");
    chord(&mut window, 'z', false);
    assert_eq!(window.state.settings.search.text, "");
    for _ in 0..2 {
        window.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        redraw(&mut window);
        assert!(!window.state.typing_now());
    }
    assert!(window.state.settings.page.is_none());
}

/// A tool's preferences are a section of Settings, built from its fields, and its view reads
/// and changes the same ones, which the support folder keeps for every project. Only the
/// composer's press changes them.
#[test]
fn a_tools_preferences_show_in_settings_and_its_view_reads_and_changes_them() {
    const SCORE: &str = r#"import { choice, h, input, number, tool } from "./sdk";
export const score = tool({
  name: "score", title: "Score", when: "Never", doc: "Notes.", state: {},
  preferences: {
    view: choice({ options: ["staff", "piano roll"], default: "staff" }),
    bars: number({ min: 1, max: 16, integer: true, default: 4 }),
  },
  sound: () => input,
  tick: ({ prefer }) => prefer("bars", 2),
  view: (_, { preferences, prefer }) => (
    <box key="shows" label={`Shows ${preferences.view} of ${preferences.bars}`} onPress={() => prefer("view", "staff")} />
  ),
});
"#;
    let (scratch, folder) = with_tools(&[("score", SCORE)]);
    let mut state = opened(&folder);
    let file = runtime::app::preferences_file(&scratch.path().join("support"));
    let tools = state.tools.as_mut().unwrap();
    tools.keep_preferences(Preferences::open(file.clone()).0);
    act(&mut state, json!({ "action": "app.settings" }));
    act(
        &mut state,
        json!({ "key": "settings-tool-score", "action": "press" }),
    );
    let controls = controls::collect(&state).controls;
    assert_eq!(control(&controls, "View: staff").checked, Some(true));
    act(
        &mut state,
        json!({ "key": "preference-score-view-1", "action": "press" }),
    );
    let bars = json!({ "key": "preference-score-bars", "action": "commit" });
    let mut too_many = bars.clone();
    too_many["value"] = json!("17");
    assert!(try_act(&mut state, too_many).is_err());
    let mut eight = bars;
    eight["value"] = json!("8");
    act(&mut state, eight);
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(
        kept,
        json!({ "score": { "view": "piano roll", "bars": 8 } })
    );

    act(
        &mut state,
        json!({ "key": "settings-back", "action": "press" }),
    );
    assert!(labels(&state).contains(&"Shows piano roll of 8".to_string()));
    act(
        &mut state,
        json!({ "label": "Shows piano roll of 8", "action": "press" }),
    );
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(kept, json!({ "score": { "bars": 8 } }));
    assert!(labels(&state).contains(&"Shows staff of 8".to_string()));
    // Its control loop runs with no press of the composer, so it changes nothing.
    play(&mut state, 0.0, 0.5);
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(kept, json!({ "score": { "bars": 8 } }));
    let problems = state.project().problems();
    let refused = |problem: &&sound_core::Problem| problem.message.contains("only their press");
    assert!(
        problems.iter().any(|problem| refused(&problem)),
        "{problems:?}"
    );
}
