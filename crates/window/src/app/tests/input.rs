//! What comes in, in the DAW of a new project on the offline engine with Bun: the computer keys
//! play the chosen track, R and the Record button record them and a simulated input into the
//! tracks as one step each, the click sounds, and the notice of an update.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::Key;
use runtime::input::{Devices, Input, OpenedInput};
use sound_core::{CaptureWriter, LiveWriter};

use super::host::event;
use super::*;

/// How long a test waits for Bun and the threads of the input, at most.
const PATIENCE: Duration = Duration::from_secs(30);

pub(super) fn window_of(folder: &Path) -> rune::Runtime<State> {
    let mut window = laid_out(opened(folder));
    redraw(&mut window);
    window
}

/// A key goes down, and the frame after the one that hears it, which polls what it did.
pub(super) fn press(window: &mut rune::Runtime<State>, chord: &str) {
    window.key(event(chord));
    redraw(window);
    redraw(window);
}

fn release(window: &mut rune::Runtime<State>, chord: &str) {
    window.key_up(event(chord));
    redraw(window);
    redraw(window);
}

/// Frames until `done` holds. Bun and the threads of the input answer in real time.
pub(super) fn until(window: &mut rune::Runtime<State>, what: &str, done: impl Fn(&State) -> bool) {
    let start = Instant::now();
    while !done(&window.state) {
        assert!(
            start.elapsed() < PATIENCE,
            "{what} did not come; notice: {:?}; problems: {:?}",
            window.state.session.notice(),
            window.state.project().problems()
        );
        redraw(window);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The children of `track` of `tool`, by name.
pub(super) fn children_of(state: &State, track: &str, tool: &str) -> Vec<String> {
    let track = InstanceId::new(track).unwrap();
    (state.project().instances())
        .filter(|(id, each)| id.parent().as_ref() == Some(&track) && *each == tool)
        .map(|(id, _)| id.name().to_string())
        .collect()
}

/// What the recorder `recorder` shows of the take that runs, read as the views read it: the
/// level of its input, the numbers of its `take` and `notes` feeds, and where it began.
pub(super) fn shown_of_take(state: &State, recorder: &str) -> (f32, usize, usize, Value) {
    use sound_core::feeds::{Feed, FeedRequest, Readings, read};
    let (id, sources) = (InstanceId::new(recorder).unwrap(), state.sources());
    let feed = |name: &str| {
        let request = FeedRequest {
            tick: state.playhead,
            points: 0,
            range: None,
        };
        read(
            state.project(),
            &Readings::new(),
            &sources,
            &id,
            name,
            request,
        )
    };
    let length = |name: &str| match feed(name) {
        Some(Feed::List(list)) => list.len(),
        other => panic!("{name}: {other:?}"),
    };
    let Some(Feed::Number(input)) = feed("input") else {
        panic!("no input level");
    };
    let facts = sound_core::facts::of(state.project(), &sources, &id, None).unwrap();
    (
        input,
        length("take"),
        length("notes"),
        facts.to_value()["taking"].clone(),
    )
}

fn record_button(state: &State) -> Option<controls::Control> {
    let controls = controls::collect(state).controls;
    controls
        .into_iter()
        .find(|control| control.label == "Record")
}

#[test]
fn r_records_the_computer_keys_on_the_first_track_as_one_step_and_undo_waits_for_it() {
    let scratch = new_project();
    let mut window = window_of(&scratch.path().join("song"));
    // The song records: its Record button shows, off.
    assert_eq!(record_button(&window.state).unwrap().checked, Some(false));
    let clips = children_of(&window.state, "song/t00", "timeline");

    press(&mut window, "cmd-k");
    assert!(window.state.incoming.live.computer_keys());
    // `r` is the song's: the computer keys leave a key an action has.
    press(&mut window, "r");
    release(&mut window, "r");
    until(&mut window, "the take", |state| state.session.recording());
    assert_eq!(record_button(&window.state).unwrap().checked, Some(true));
    // `a` plays middle C into the take while it is held. What the take shows as it records
    // runs no view.
    for _ in 0..3 {
        redraw(&mut window);
    }
    let runs = window.state.tools.as_ref().unwrap().view_runs();
    press(&mut window, "a");
    for _ in 0..12 {
        redraw(&mut window);
    }
    assert_eq!(window.state.tools.as_ref().unwrap().view_runs(), runs);
    // Its recorder shows the note held, and where the take began; no sound, as none comes in.
    let (input, take, notes, taking) = shown_of_take(&window.state, "song/t00/rec");
    assert_eq!((input, take, notes), (0.0, 0, 4));
    assert!(taking["from"].is_u64(), "{taking}");
    release(&mut window, "a");
    press(&mut window, "cmd-z");
    assert_eq!(window.state.session.notice(), Some("Stop recording first."));

    act(
        &mut window.state,
        json!({ "label": "Record", "action": "press" }),
    );
    until(&mut window, "the clip of the take", |state| {
        children_of(state, "song/t00", "timeline").len() > clips.len()
    });
    assert!(!window.state.session.recording());
    let take = (children_of(&window.state, "song/t00", "timeline").into_iter())
        .find(|clip| !clips.contains(clip))
        .unwrap();
    until(&mut window, "the step of the take", |state| {
        state.project().undo_label().as_deref() == Some("Record")
    });
    let clip = InstanceId::new(&format!("song/t00/{take}")).unwrap();
    let clip: Value =
        serde_json::from_str(&window.state.project().state_json(&clip).unwrap()).unwrap();
    assert_eq!(clip["notes"][0]["pitch"], 60, "{clip}");
    assert_eq!(window.state.project().problems(), []);
    // One step: undo takes the take back and nothing else.
    press(&mut window, "cmd-z");
    assert_eq!(children_of(&window.state, "song/t00", "timeline"), clips);
}

/// With the computer keys on, Space is no note: it ends a take as it pauses, and the take is a
/// clip. A clip clicked before keeps the keys and takes no Space.
#[test]
fn with_the_computer_keys_on_space_ends_a_take() {
    let scratch = new_project();
    let mut window = window_of(&scratch.path().join("song"));
    let clips = children_of(&window.state, "song/t00", "timeline");
    let (x, y) = window.find("clip-t00/bass").unwrap();
    window.pointer_down(x, y);
    window.frame(1.0 / 60.0);
    window.pointer_up(x, y);
    redraw(&mut window);
    assert_eq!(focused(&window).as_deref(), Some("clip-t00/bass"));
    press(&mut window, "cmd-k");
    assert!(window.state.incoming.live.computer_keys());
    press(&mut window, "r");
    release(&mut window, "r");
    until(&mut window, "the take", |state| state.session.recording());
    press(&mut window, "a");
    release(&mut window, "a");
    press(&mut window, "space");
    until(&mut window, "the clip of the take", |state| {
        children_of(state, "song/t00", "timeline").len() > clips.len()
    });
    assert!(!window.state.session.recording());
    assert!(!window.state.playing);
}

/// An audio input with no device, into which the test writes a steady tone.
#[derive(Clone, Default)]
pub(super) struct Microphone {
    writers: Arc<Mutex<Option<(CaptureWriter, LiveWriter)>>>,
    written: Arc<AtomicU64>,
    openings: Arc<AtomicU64>,
}

impl Microphone {
    pub(super) fn devices(&self) -> Devices {
        let microphone = self.clone();
        Devices {
            open_input: Some(Arc::new(move || {
                let (capture, reader) = sound_core::capture(48_000, 2);
                let (live_writer, live) = sound_core::live_input(48_000, 2);
                *microphone.writers.lock().unwrap() = Some((capture, live_writer));
                microphone.written.store(0, Ordering::Relaxed);
                microphone.openings.fetch_add(1, Ordering::Relaxed);
                Ok(OpenedInput {
                    stream: None,
                    reader,
                    live,
                    notice: None,
                })
            })),
            ..Devices::default()
        }
    }

    /// Writes the input up to engine frame `until`, captured as that frame sounds.
    pub(super) fn write_until(&self, until: u64) {
        let mut writers = self.writers.lock().unwrap();
        let Some((capture, live)) = writers.as_mut() else {
            return;
        };
        let first = self.written.load(Ordering::Relaxed);
        if until <= first {
            return;
        }
        let samples: Vec<f32> = (first..until).flat_map(|_| [0.5, 0.25]).collect();
        capture.write(&samples, first * 1_000_000_000 / 48_000, 0);
        live.write(&samples);
        self.written.store(until, Ordering::Relaxed);
    }
}

pub(super) const AUDIO_TRACK: [(&str, &str); 4] = [
    (
        "audio-1/instance.json",
        r#"{"tool": "tape", "state": {"colour": "green", "title": "Audio 1"}}"#,
    ),
    (
        "audio-1/rec.json",
        r#"{"tool": "recorder", "state": {"channels": [0]}}"#,
    ),
    (
        "audio-1/chain/instance.json",
        r#"{"tool": "chain", "state": {}}"#,
    ),
    ("audio-1/mix.json", r#"{"tool": "fader", "state": {}}"#),
];

#[test]
fn a_locked_keyboard_records_notes_on_the_vocal_track_while_editing_another_clip() {
    let scratch = new_project();
    let mut window = window_of(&scratch.path().join("song"));
    for (key, action) in [
        ("add-track-kind", "open"),
        ("add-track-kind-Audio track", "press"),
        ("input-audio-1", "open"),
        ("input-audio-1-3", "press"),
        ("keyboard-audio-1", "toggle"),
        ("clip-t00/bass", "press"),
    ] {
        act(&mut window.state, json!({ "key": key, "action": action }));
        redraw(&mut window);
    }
    assert_eq!(
        window.state.session.selected().unwrap().as_str(),
        "song/t00/bass"
    );
    assert!(window.state.session.selected_span().is_some());
    let existing = children_of(&window.state, "song/t00", "timeline");
    press(&mut window, "cmd-k");
    press(&mut window, "r");
    release(&mut window, "r");
    until(&mut window, "the take", |state| state.session.recording());
    press(&mut window, "a");
    redraw(&mut window);
    assert_eq!(shown_of_take(&window.state, "song/audio-1/rec").2, 4);
    release(&mut window, "a");
    press(&mut window, "r");
    until(&mut window, "the notes", |state| {
        !children_of(state, "song/audio-1", "timeline").is_empty()
    });
    assert!(window.state.incoming.live.armed().is_empty());
    assert_eq!(children_of(&window.state, "song/t00", "timeline"), existing);
    assert!(children_of(&window.state, "song/audio-1", "region").is_empty());
    let clip = children_of(&window.state, "song/audio-1", "timeline").remove(0);
    let key = format!("clip-audio-1/{clip}");
    act(
        &mut window.state,
        json!({"key":key,"action":"press","value":{"clicks":2}}),
    );
    redraw(&mut window);
    assert!(window.find("note-0").is_some());
    assert_eq!(window.state.project().problems(), []);
}

#[test]
fn an_armed_audio_track_opens_the_input_and_records_a_region_as_one_step() {
    let scratch = new_project();
    let folder = scratch.path().join("song");
    for (path, contents) in AUDIO_TRACK {
        let path = folder.join("state/song").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    let mut window = window_of(&folder);
    let microphone = Microphone::default();
    let waker = Arc::new(|| {});
    window.state.incoming.live = (window.state.session)
        .background(|project| Input::new(project, microphone.devices(), waker));

    // Armed from the song's view: the input opens before anything plays.
    act(
        &mut window.state,
        json!({ "label": "Arm Audio 1", "action": "toggle" }),
    );
    until(&mut window, "the input", |_| {
        microphone.openings.load(Ordering::Relaxed) == 1
    });
    press(&mut window, "r");
    until(&mut window, "the take", |state| state.session.recording());
    // The engine plays half a second while the input brings what it heard.
    let start = Instant::now();
    while start.elapsed() < PATIENCE && window.state.session.status().frames < 24_000 {
        microphone.write_until(window.state.session.status().frames + 2_048);
        redraw(&mut window);
    }
    // Its recorder shows the level of the channel it records, the sound so far, no notes, and
    // where the take began.
    let (input, take, notes, taking) = shown_of_take(&window.state, "song/audio-1/rec");
    // 96 columns of the band, four numbers each.
    assert_eq!((input, take, notes), (0.5, 4 * 96, 0));
    assert!(taking["from"].is_u64(), "{taking}");
    // Space pauses, which ends the take.
    press(&mut window, "space");
    until(&mut window, "the region of the take", |state| {
        microphone.write_until(state.session.status().frames + 2_048);
        !children_of(state, "song/audio-1", "region").is_empty()
    });
    until(&mut window, "the step of the take", |state| {
        state.project().undo_label().as_deref() == Some("Record")
    });
    assert_eq!(window.state.project().problems(), []);
    press(&mut window, "cmd-z");
    assert!(children_of(&window.state, "song/audio-1", "region").is_empty());
}

#[test]
fn the_computer_keys_play_the_plain_keys_no_one_takes_and_let_go_on_cmd() {
    let scratch = new_project();
    let mut window = window_of(&scratch.path().join("song"));
    let held = |state: &mut State, key: &str| state.computer_key(key, false, true, false);
    // Off, a plain key plays nothing.
    press(&mut window, "a");
    assert!(!held(&mut window.state, "a"));
    release(&mut window, "a");

    // Code turns them on as cmd-K does.
    window.state.session.set_computer_keys(true);
    redraw(&mut window);
    assert!(window.state.incoming.live.computer_keys());
    press(&mut window, "a");
    assert!(held(&mut window.state, "a"));
    // Every key up comes, and lets go of its note.
    release(&mut window, "a");
    assert!(!held(&mut window.state, "a"));
    // `t` is the song's action: the computer keys leave it.
    press(&mut window, "t");
    assert!(!held(&mut window.state, "t"));
    release(&mut window, "t");
    // Cmd going down lets go on macOS, which sends no key up under it; elsewhere the up comes.
    press(&mut window, "s");
    assert!(held(&mut window.state, "s"));
    window.update(|state, tx| on_modifiers(state, event("cmd-c").mods, tx));
    assert_eq!(held(&mut window.state, "s"), !cfg!(target_os = "macos"));
    release(&mut window, "s");
    assert!(!held(&mut window.state, "s"));
    // So does losing the window.
    press(&mut window, "d");
    window.update(|state, tx| on_focus(state, false, tx));
    assert!(!held(&mut window.state, "d"));
    // Not while a text field has the keys.
    tab_to(&mut window, "tempo");
    key(&mut window, Key::Enter);
    assert!(window.state.typing_now());
    press(&mut window, "f");
    assert!(!held(&mut window.state, "f"));
}

/// The click is the session's, attached at open: a switch that turns on proves it is there,
/// as an unattached one stays off. It plays no part of the project.
#[test]
fn the_click_starts_off_and_turns_on_as_no_edit() {
    let scratch = new_project();
    let mut window = window_of(&scratch.path().join("song"));
    assert!(!window.state.session.transport().click);
    let undo = window.state.project().undo_label();
    act(
        &mut window.state,
        json!({ "label": "Click", "action": "toggle" }),
    );
    assert!(window.state.session.transport().click);
    assert_eq!(window.state.project().undo_label(), undo);
}

#[test]
fn an_update_that_did_not_install_says_why_and_offers_its_page() {
    let scratch = new_project();
    let mut window = window_of(&scratch.path().join("song"));
    window.state.incoming.ready = Some(runtime::update::Ready {
        version: runtime::update::Version::parse("9.0.0").unwrap(),
        action: runtime::update::Action::Failed {
            reason: "the disk is full".to_string(),
            page: "https://example.com/release".to_string(),
        },
    });
    redraw(&mut window);
    assert!(window.find("notice-update").is_some());
    let controls = controls::collect(&window.state).controls;
    control(&controls, "Download");
    click(&mut window, "notice-update-button");
    assert_eq!(window.take_url_requests(), ["https://example.com/release"]);
}

/// Pictures to look at: the transport while an armed audio track records, with a notice of
/// the input device, and the notice of an update. `SNAPS=<folder> cargo nextest run -p
/// sound-window --run-ignored only recording_pictures`.
#[test]
#[ignore = "writes pictures to look at"]
fn recording_pictures() {
    let Ok(folder) = std::env::var("SNAPS") else {
        return;
    };
    let scratch = new_project();
    let song = scratch.path().join("song");
    for (path, contents) in AUDIO_TRACK {
        let path = song.join("state/song").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    let mut window = window_of(&song);
    let microphone = Microphone::default();
    window.state.incoming.live = (window.state.session)
        .background(|project| Input::new(project, microphone.devices(), Arc::new(|| {})));
    window.state.session.dismiss_notice();
    act(
        &mut window.state,
        json!({ "label": "Arm Audio 1", "action": "toggle" }),
    );
    press(&mut window, "r");
    until(&mut window, "the take", |state| state.session.recording());
    while window.state.session.status().frames < 48_000 {
        microphone.write_until(window.state.session.status().frames + 2_048);
        redraw(&mut window);
    }
    window.state.session.report(
        "The chosen audio input is not there or did not open, so MacBook Pro Microphone is used.",
    );
    window.state.incoming.ready = Some(runtime::update::Ready {
        version: runtime::update::Version::parse("0.9.0").unwrap(),
        action: runtime::update::Action::Restart,
    });
    let png = PathBuf::from(folder).join("recording.png");
    let state = window.state;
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

/// A take of sound on a track of notes is a problem that says where sound records.
#[test]
fn a_take_of_sound_on_a_track_of_notes_is_a_problem() {
    let scratch = new_project();
    let folder = scratch.path().join("song");
    let rec = folder.join("state/song/t00/rec.json");
    std::fs::write(&rec, r#"{"tool": "recorder", "state": {"channels": [0]}}"#).unwrap();
    let mut window = window_of(&folder);
    let microphone = Microphone::default();
    let waker = Arc::new(|| {});
    window.state.incoming.live = (window.state.session)
        .background(|project| Input::new(project, microphone.devices(), waker));
    press(&mut window, "r");
    until(&mut window, "the take", |state| state.session.recording());
    let start = Instant::now();
    while start.elapsed() < PATIENCE && window.state.session.status().frames < 24_000 {
        microphone.write_until(window.state.session.status().frames + 2_048);
        redraw(&mut window);
    }
    press(&mut window, "space");
    until(&mut window, "the take refused", |state| {
        microphone.write_until(state.session.status().frames + 2_048);
        let problems = state.project().problems();
        problems
            .iter()
            .any(|problem| problem.message.contains("record sound on an audio track"))
    });
}

/// Quits as the app does, before any window goes.
fn quit(window: &mut rune::Runtime<State>) {
    window.update(|state: &mut State, tx: &mut rune::Tx| {
        crate::app::frame::quitting(state, tx);
    });
    assert!(!window.state.session.recording());
}

/// Quitting while a take of notes records keeps it: it is in the song before the app goes.
#[test]
fn quitting_while_notes_record_keeps_the_take() {
    let scratch = new_project();
    let mut window = window_of(&scratch.path().join("song"));
    let clips = children_of(&window.state, "song/t00", "timeline");
    press(&mut window, "cmd-k");
    press(&mut window, "r");
    release(&mut window, "r");
    until(&mut window, "the take", |state| state.session.recording());
    press(&mut window, "a");
    for _ in 0..12 {
        redraw(&mut window);
    }
    release(&mut window, "a");
    quit(&mut window);
    assert!(children_of(&window.state, "song/t00", "timeline").len() > clips.len());
}

/// Quitting while a take of sound records keeps it, as a region in the song.
#[test]
fn quitting_while_sound_records_keeps_the_take() {
    let scratch = new_project();
    let folder = scratch.path().join("song");
    for (path, contents) in AUDIO_TRACK {
        let path = folder.join("state/song").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    let mut window = window_of(&folder);
    let microphone = Microphone::default();
    let waker = Arc::new(|| {});
    window.state.incoming.live = (window.state.session)
        .background(|project| Input::new(project, microphone.devices(), waker));
    act(
        &mut window.state,
        json!({ "label": "Arm Audio 1", "action": "toggle" }),
    );
    until(&mut window, "the input", |_| {
        microphone.openings.load(Ordering::Relaxed) == 1
    });
    press(&mut window, "r");
    until(&mut window, "the take", |state| state.session.recording());
    let start = Instant::now();
    while start.elapsed() < PATIENCE && window.state.session.status().frames < 24_000 {
        microphone.write_until(window.state.session.status().frames + 2_048);
        redraw(&mut window);
    }
    // A device goes on bringing what it hears while the app quits.
    microphone.write_until(window.state.session.status().frames + 48_000);
    quit(&mut window);
    assert!(!children_of(&window.state, "song/audio-1", "region").is_empty());
}
