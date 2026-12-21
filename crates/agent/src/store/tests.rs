use std::time::Duration;

use super::*;
use crate::conversation::Entry;
use crate::{Account, ApprovalId, StepId, StepKind, StepOutcome};

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + seconds)
}

/// A project folder in `machine`, and the store of its threads there.
fn project(machine: &Path, name: &str) -> (PathBuf, ThreadStore) {
    let folder = machine.join(name);
    fs::create_dir_all(&folder).unwrap();
    let store = ThreadStore::new(&machine.join("agent/threads"), &folder);
    (folder, store)
}

/// Sends `message`, applies `events` a second apart, and keeps it all as the sidebar does.
fn keep(
    store: &ThreadStore,
    thread: &SavedThread,
    conversation: &mut Conversation,
    message: &str,
    sent: u64,
    events: Vec<AgentEvent>,
) {
    conversation.send(message, Vec::new(), at(sent));
    let mut lines = vec![Line::Sent {
        at: at(sent),
        message: message.to_string(),
        attachments: Vec::new(),
    }];
    for (event, second) in events.into_iter().zip(sent + 1..) {
        lines.extend(Line::of(&event, at(second)));
        conversation.apply(event, at(second));
    }
    store.write(&Write::Current(Some(thread.clone()))).unwrap();
    let thread = thread.id.clone();
    store.write(&Write::Lines { thread, lines }).unwrap();
}

fn answered(text: &str) -> Vec<AgentEvent> {
    vec![
        AgentEvent::TurnStarted,
        AgentEvent::TextDone {
            text: text.to_string(),
        },
        AgentEvent::TurnEnded {
            outcome: TurnOutcome::Completed,
        },
    ]
}

/// What a replay shows, one word per entry.
fn shown(conversation: &Conversation) -> Vec<&str> {
    conversation
        .entries()
        .iter()
        .map(|entry| match entry {
            Entry::Message { text, .. } | Entry::Notice(text) => text.as_str(),
            Entry::Turn(turn) => turn.blocks.first().map_or("", String::as_str),
        })
        .collect()
}

#[test]
fn a_thread_reads_back_as_the_conversation_it_was() {
    let machine = tempfile::tempdir().unwrap();
    let (_, store) = project(machine.path(), "night");
    let thread = SavedThread {
        session_id: Some("session".to_string()),
        ..SavedThread::fresh()
    };
    let mut conversation = Conversation::default();
    let step = StepId("write".to_string());
    keep(
        &store,
        &thread,
        &mut conversation,
        "Add a bass line",
        0,
        vec![
            AgentEvent::TurnStarted,
            AgentEvent::Started {
                account: Some(Account::default()),
                models: Vec::new(),
            },
            AgentEvent::StepStarted {
                id: step.clone(),
                title: "Wrote state/song/bass/clip.json".to_string(),
                request_title: "Write state/song/bass/clip.json".to_string(),
                command: None,
                running_title: "Writing state/song/bass/clip.json".to_string(),
                kind: StepKind::Change {
                    path: "state/song/bass/clip.json".to_string(),
                },
            },
            AgentEvent::StepDone {
                id: step,
                outcome: StepOutcome::Done,
            },
            AgentEvent::TextDelta {
                text: "Added".to_string(),
            },
            AgentEvent::TextDone {
                text: "Added a bass line.".to_string(),
            },
            AgentEvent::TurnEnded {
                outcome: TurnOutcome::Completed,
            },
        ],
    );
    keep(
        &store,
        &thread,
        &mut conversation,
        "Build it",
        20,
        vec![
            AgentEvent::TurnStarted,
            AgentEvent::ApprovalRequested {
                id: ApprovalId("build".to_string()),
                title: "Run `cargo build`".to_string(),
                command: None,
            },
            AgentEvent::TurnEnded {
                outcome: TurnOutcome::Interrupted,
            },
            AgentEvent::Error {
                message: "Could not stop".to_string(),
            },
        ],
    );

    let (saved, replayed) = store.current().unwrap().unwrap();
    assert_eq!(replayed, conversation);
    assert_eq!(saved, thread);
    // "Worked for" survives: the first turn worked from the message to its end.
    let Some(Entry::Turn(turn)) = replayed.entries().get(1) else {
        panic!("{:?}", replayed.entries());
    };
    let worked = turn.end.as_ref().map(|end| end.worked);
    assert_eq!(worked, Some(Duration::from_secs(7)));
}

#[test]
fn a_damaged_line_is_left_out_with_a_notice() {
    let machine = tempfile::tempdir().unwrap();
    let (_, store) = project(machine.path(), "night");
    let thread = SavedThread::fresh();
    let mut conversation = Conversation::default();
    keep(
        &store,
        &thread,
        &mut conversation,
        "First",
        0,
        answered("One."),
    );
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(store.log(&thread.id))
        .unwrap();
    file.write_all(b"{\"sent\": {\"at\": 5\n").unwrap();
    keep(
        &store,
        &thread,
        &mut conversation,
        "Second",
        10,
        answered("Two."),
    );

    let (_, replayed) = store.current().unwrap().unwrap();
    assert_eq!(
        shown(&replayed),
        [
            "First",
            "One.",
            "Part of this thread could not be read.",
            "Second",
            "Two."
        ]
    );
}

#[test]
fn a_turn_the_app_quit_during_ends_stopped() {
    let machine = tempfile::tempdir().unwrap();
    let (_, store) = project(machine.path(), "night");
    let thread = SavedThread::fresh();
    let mut conversation = Conversation::default();
    let events = vec![
        AgentEvent::TurnStarted,
        AgentEvent::TextDone {
            text: "Half".to_string(),
        },
    ];
    keep(&store, &thread, &mut conversation, "Hello", 0, events);

    let (_, replayed) = store.current().unwrap().unwrap();
    assert!(!replayed.is_working());
    let Some(Entry::Turn(turn)) = replayed.entries().get(1) else {
        panic!("{:?}", replayed.entries());
    };
    let end = turn.end.as_ref().unwrap();
    assert_eq!(end.outcome, TurnOutcome::Interrupted);
    assert_eq!(end.worked, Duration::from_secs(2));
}

/// An index that does not read is put aside, never written over, and the store goes on.
#[test]
fn an_index_that_does_not_read_is_kept_aside() {
    let machine = tempfile::tempdir().unwrap();
    let (_, store) = project(machine.path(), "night");
    fs::create_dir_all(&store.folder).unwrap();
    fs::write(store.folder.join(INDEX), "[1, 2").unwrap();
    let error = store.current().unwrap_err();
    assert!(error.contains("index.json.bad"), "{error}");
    assert_eq!(
        fs::read_to_string(store.folder.join(BAD_INDEX)).unwrap(),
        "[1, 2"
    );

    let thread = SavedThread::fresh();
    let mut conversation = Conversation::default();
    keep(
        &store,
        &thread,
        &mut conversation,
        "Hello",
        0,
        answered("Hi."),
    );
    assert_eq!(store.current().unwrap().unwrap().0, thread);
    assert_eq!(
        fs::read_to_string(store.folder.join(BAD_INDEX)).unwrap(),
        "[1, 2"
    );
}
