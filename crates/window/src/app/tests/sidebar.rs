//! The agent sidebar, driven by key and label on a chat with no agent: what it is asked goes
//! out as the commands of a thread nobody runs, and what the agent says is fed as events.

use std::time::{Duration, Instant, SystemTime};

use rune::{ClipboardContent, ClipboardImage, Key, KeyEvent, Mods};
use smol::channel::Receiver;
use sound_agent::{AgentEvent, ApprovalAnswer, ApprovalId, Command, Thread, TurnOutcome};

use super::*;
use crate::app::MAIN_MODIFIER;
use crate::sidebar;

/// A window on a new project with the sidebar in `scene`, open.
fn window(scene: &str) -> (tempfile::TempDir, rune::Runtime<State>) {
    let scratch = new_project();
    let mut state = opened(&scratch.path().join("song"));
    sidebar::scene(&mut state, scene);
    (scratch, keyed(state))
}

fn keyed(state: State) -> rune::Runtime<State> {
    let mut window = laid_out(state);
    redraw(&mut window);
    window
}

/// The chat talks to a thread whose commands come out here.
fn connect(window: &mut rune::Runtime<State>) -> Receiver<Command> {
    let (thread, commands) = Thread::without_agent(None);
    sidebar::chat(&mut window.state, |chat, _| chat.connect(thread));
    commands
}

fn feed(window: &mut rune::Runtime<State>, events: impl IntoIterator<Item = AgentEvent>) {
    let events: Vec<AgentEvent> = events.into_iter().collect();
    sidebar::chat(&mut window.state, |chat, project| {
        chat.receive(events, project)
    });
    redraw(window);
}

/// A turn that began `seconds` ago, the agent working on it.
fn begin(window: &mut rune::Runtime<State>, message: &str, seconds: u64) {
    let started = SystemTime::now() - Duration::from_secs(seconds);
    sidebar::chat(&mut window.state, |chat, project| {
        chat.begin_at(message, Vec::new(), started, project);
    });
    feed(window, [AgentEvent::TurnStarted]);
}

fn sent(commands: &Receiver<Command>) -> Vec<Command> {
    std::iter::from_fn(|| commands.try_recv().ok()).collect()
}

fn chord(window: &mut rune::Runtime<State>, c: char) {
    let mods = MAIN_MODIFIER;
    window.key(KeyEvent {
        key: Key::Command(c),
        mods,
    });
    redraw(window);
}

fn typed(window: &mut rune::Runtime<State>, words: &str) {
    key(window, Key::Text(words.into()));
}

/// What the composer says now.
fn composer(window: &rune::Runtime<State>) -> String {
    let controls = chrome_controls(&window.state);
    let field = controls
        .iter()
        .find(|control| control.key == "agent-composer");
    let value = field.and_then(|field| field.value.clone());
    value
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Frames until `done`: the chat's background work hands in what it read.
fn until(
    window: &mut rune::Runtime<State>,
    mut done: impl FnMut(&mut rune::Runtime<State>) -> bool,
) {
    let start = Instant::now();
    while !done(window) {
        assert!(start.elapsed() < Duration::from_secs(10), "it never came");
        std::thread::sleep(Duration::from_millis(2));
        redraw(window);
    }
}

/// The thread's entries, as words a test can read.
fn entries(window: &mut rune::Runtime<State>) -> Vec<String> {
    sidebar::chat(&mut window.state, |chat, _| {
        let entries = chat.conversation().entries().iter();
        entries.map(|entry| format!("{entry:?}")).collect()
    })
}

#[test]
fn return_sends_what_was_typed_and_the_composer_keeps_the_keys() {
    let (_scratch, mut window) = window("agent-empty");
    let commands = connect(&mut window);
    chord(&mut window, 'l');
    assert_eq!(focused(&window).as_deref(), Some("agent-composer"));
    typed(&mut window, "Add a bass line");
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    window.key(KeyEvent {
        key: Key::Enter,
        mods: shift,
    });
    typed(&mut window, "that follows the piano");
    assert_eq!(composer(&window), "Add a bass line\nthat follows the piano");

    key(&mut window, Key::Enter);
    let [Command::Send(message)] = &sent(&commands)[..] else {
        panic!("no message went");
    };
    assert_eq!(message.text, "Add a bass line\nthat follows the piano");
    assert_eq!(composer(&window), "");
    assert_eq!(focused(&window).as_deref(), Some("agent-composer"));
    // While it works, the button stops it.
    let controls = chrome_controls(&window.state);
    let send = controls.iter().find(|control| control.key == "agent-send");
    assert_eq!(send.map(|send| send.label.as_str()), Some("Stop the agent"));
}

#[test]
fn cmd_period_and_the_stop_button_stop_the_agent() {
    let (_scratch, mut window) = window("agent-empty");
    let commands = connect(&mut window);
    begin(&mut window, "Make the drums swing", 3);
    assert!(window.state.panel.busy());
    chord(&mut window, 'l');
    chord(&mut window, '.');
    assert_eq!(sent(&commands), [Command::Interrupt]);
    click(&mut window, "agent-send");
    assert_eq!(sent(&commands), [Command::Interrupt]);
}

/// One undo step per message: every file the agent changes from the send to the end of its
/// turn goes back with one undo, through the window's session.
#[test]
fn a_turn_that_changes_two_files_is_one_undo_step() {
    let (_scratch, mut window) = window("agent-empty");
    let _commands = connect(&mut window);
    chord(&mut window, 'l');
    typed(&mut window, "Add a bass and a lead");
    key(&mut window, Key::Enter);
    feed(&mut window, [AgentEvent::TurnStarted]);
    let root = window.state.project().root().to_path_buf();
    for (path, after) in [("state/bass.json", 0), ("state/lead.json", 20)] {
        let path = root.join(path);
        std::fs::write(&path, "{}").unwrap();
        let at = Instant::now() + Duration::from_secs(after);
        (window.state.session)
            .background(|project| project.apply_outside_changes_at(&[path], at))
            .unwrap();
        redraw(&mut window);
    }
    feed(
        &mut window,
        [AgentEvent::TurnEnded {
            outcome: TurnOutcome::Completed,
        }],
    );
    assert_eq!(
        window.state.project().undo_label().as_deref(),
        Some("Add a bass and a lead")
    );
    assert!(window.state.session.undo());
    assert!(!root.join("state/bass.json").exists() && !root.join("state/lead.json").exists());
}

#[test]
fn the_question_of_the_agent_is_answered_by_label_and_goes() {
    let (_scratch, mut window) = window("agent-empty");
    let commands = connect(&mut window);
    begin(&mut window, "Check that the project still builds", 2);
    feed(
        &mut window,
        [AgentEvent::ApprovalRequested {
            id: ApprovalId("build".into()),
            title: "Run `cargo build`".into(),
            command: Some("cargo build".into()),
        }],
    );
    assert!(window.find("agent-approval").is_some());
    act(
        &mut window.state,
        json!({ "label": "Allow for this thread", "action": "press" }),
    );
    assert_eq!(
        sent(&commands),
        [Command::Answer(
            ApprovalId("build".into()),
            ApprovalAnswer::AllowForThread
        )]
    );
    redraw(&mut window);
    assert!(window.find("agent-approval").is_none());
}

#[test]
fn a_pasted_picture_is_a_chip_text_pastes_as_text_and_the_x_gives_the_keys_back() {
    let (_scratch, mut window) = window("agent-empty");
    let commands = connect(&mut window);
    chord(&mut window, 'l');
    let png = include_bytes!("../../../../../tooling/icon/sound-tools-512.png");
    let picture = ClipboardImage::from_png(png.to_vec()).unwrap();
    window.paste_content(ClipboardContent::new("").with_image(picture));
    redraw(&mut window);
    window.paste("a groove");
    redraw(&mut window);
    assert_eq!(composer(&window), "a groove");
    assert!(window.find("agent-chip-0").is_some());

    // Dropped files come after it, once read.
    let outside = tempfile::tempdir().unwrap();
    let take = outside.path().join("Vocal take 3.wav");
    std::fs::write(&take, "").unwrap();
    let (x, y) = window.find("agent-composer-box").unwrap();
    window.drop_files(vec![take], Some((x, y)));
    until(&mut window, |window| window.find("agent-chip-1").is_some());

    click(&mut window, "agent-remove-0");
    assert_eq!(focused(&window).as_deref(), Some("agent-composer"));
    key(&mut window, Key::Enter);
    let [Command::Send(message)] = &sent(&commands)[..] else {
        panic!("no message went");
    };
    assert_eq!(message.attachments.len(), 1);
    let first = entries(&mut window).remove(0);
    assert!(
        first.contains(r#"attachments: ["Vocal take 3.wav"]"#),
        "{first}"
    );
}

#[test]
fn the_keys_pick_a_model_in_the_picker_and_escape_goes_back_to_the_pill() {
    let (_scratch, mut window) = window("agent-empty");
    feed(&mut window, [sidebar::started()]);
    click(&mut window, "agent-model");
    until(&mut window, |window| {
        focused(window).as_deref() == Some("agent-model-search")
    });
    typed(&mut window, "ha");
    key(&mut window, Key::Enter);
    assert_eq!(
        control(&chrome_controls(&window.state), "Haiku 4.5").key,
        "agent-model"
    );
    assert_eq!(focused(&window).as_deref(), Some("agent-model"));

    click(&mut window, "agent-model");
    key(&mut window, Key::Down);
    key(&mut window, Key::Escape);
    assert!(window.find("agent-model-picker").is_none());
    assert_eq!(focused(&window).as_deref(), Some("agent-model"));
}

#[test]
fn every_control_the_sidebar_lists_is_in_the_window() {
    for (scene, _) in sidebar::SCENES {
        let (_scratch, window) = window(scene);
        for control in chrome_controls(&window.state) {
            // A menu keys its own rows: an agent finds them by label.
            let menu = matches!(
                control.role.as_deref(),
                Some("menuitem" | "menuitemcheckbox")
            );
            assert!(
                menu || window.find(&control.key).is_some(),
                "{scene}: {} is listed but not drawn",
                control.key
            );
        }
    }
}

#[test]
fn new_while_the_last_thread_loads_wins_over_it() {
    let (scratch, machine) = (new_project(), tempfile::tempdir().unwrap());
    let threads = machine.path().join("threads");
    let mut state = opened(&scratch.path().join("song"));
    sidebar::signed_in_saving(&mut state, Some(threads.clone()));
    let mut window = keyed(state);
    let _commands = connect(&mut window);
    begin(&mut window, "Make the drums swing", 2);
    feed(
        &mut window,
        [AgentEvent::TurnEnded {
            outcome: TurnOutcome::Completed,
        }],
    );
    until(&mut window, |window| {
        !sidebar::chat(&mut window.state, |chat, _| chat.is_saving())
    });
    drop(window);

    let mut state = opened(&scratch.path().join("song"));
    sidebar::signed_in_saving(&mut state, Some(threads));
    // Before any frame, so before the last thread is in.
    act(&mut state, json!({ "label": "New", "action": "press" }));
    let mut window = keyed(state);
    until(&mut window, |window| {
        !sidebar::chat(&mut window.state, |chat, _| chat.is_loading())
    });
    assert!(
        entries(&mut window).is_empty(),
        "the thread that loaded came back"
    );
}
