//! The rules of the sidebar, on a project in a temporary folder with no window: a turn fed as
//! events with no process, the request it makes one undo step, approvals, the thread saved and
//! opened again, attachments, instructions, problems, going back and naming. A test waits for
//! what the background hands in, never for a fixed time.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use smol::channel::Receiver;
use sound_core::{Engine, EngineConfig, GROUPING_WINDOW, Project, Registry};
use tempfile::TempDir;

use super::*;
use crate::jobs::testing;
use crate::{
    AgentSettings, ApprovalAnswer, ApprovalId, Attachment, Command, Entry, ExitReason, Image,
    ImageFormat, Message, StepId, StepKind, StepOutcome, TurnOutcome,
};

const MESSAGE: &str = "Add a bass line in bars 5 to 8 that follows the piano";
const LABEL: &str = "Add a bass line in bars 5 to 8 that…";
/// A record that loads, of the one tool of the test project.
const RECORD: &str = r#"{"tool": "test.note", "state": {}}"#;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Note {}

impl sound_core::State for Note {
    const TOOL: &'static str = "test.note";
}

fn registry() -> Registry {
    let mut registry = Registry::new();
    registry.tool::<Note>("test").unwrap();
    registry
}

fn nonexistent(name: &str) -> Installed {
    Installed {
        program: PathBuf::from(format!("/nonexistent/{name}")),
        environment: HashMap::new(),
    }
}

/// A chat on a project, with the machine's support folder. Claude Code is signed in with a
/// program that cannot start, so no test runs the real one.
struct Harness {
    chat: Chat,
    project: Project,
    _engine: Engine,
    woken: Receiver<()>,
    programs: Vec<(Provider, Installed)>,
    /// Last, so the folders outlive the project that holds their lock.
    folder: TempDir,
    machine: TempDir,
}

impl Harness {
    fn new() -> Self {
        Self::with(vec![(Provider::Claude, nonexistent("claude"))])
    }

    fn with(programs: Vec<(Provider, Installed)>) -> Self {
        let (machine, folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        Self::open(programs, machine, folder)
    }

    fn open(programs: Vec<(Provider, Installed)>, machine: TempDir, folder: TempDir) -> Self {
        let (control, engine) = Engine::new(EngineConfig::new(48_000, 1));
        let project = Project::open(folder.path(), registry(), control).unwrap();
        let (waker, woken) = testing::waker();
        let settings = AgentSettings::new(None, waker.clone());
        let agents = Agents::with_programs(programs.clone(), settings, waker.clone());
        let threads = machine.path().join("agent/threads");
        let chat = Chat::new(agents, &project, Some(threads), waker);
        let mut harness = Self {
            chat,
            project,
            _engine: engine,
            woken,
            programs,
            folder,
            machine,
        };
        harness.wait_until(|harness| harness.chat.loading.is_none());
        harness
    }

    /// The same project on the same machine, as quitting and starting the app gives, once
    /// every write is on disk.
    fn reopen(mut self) -> Self {
        self.wait_until(|harness| !harness.chat.is_saving());
        let Self {
            chat,
            project,
            programs,
            folder,
            machine,
            ..
        } = self;
        drop((chat, project));
        Self::open(programs, machine, folder)
    }

    fn poll(&mut self) {
        self.chat.poll(&mut self.project);
    }

    /// Takes what came until `done`.
    fn wait_until(&mut self, done: impl Fn(&Self) -> bool) {
        loop {
            self.poll();
            if done(self) {
                return;
            }
            testing::wait(&self.woken);
        }
    }

    fn connect(&mut self) -> (String, Receiver<Command>) {
        let (thread, commands) = Thread::without_agent(None);
        let session = thread.session_id().to_string();
        self.chat.connect(thread);
        (session, commands)
    }

    fn begin(&mut self, message: &str) {
        (self.chat).begin_at(message, Vec::new(), SystemTime::now(), &mut self.project);
    }

    fn receive(&mut self, events: impl IntoIterator<Item = AgentEvent>) {
        self.chat.receive(events, &mut self.project);
    }

    fn send(&mut self, text: &str) -> bool {
        self.chat.send(text, &mut self.project)
    }

    /// Writes a file as an agent does, and applies it as the watcher would, `after` the last
    /// end of a request. The chat hears what the project says of it.
    fn write_outside(&mut self, relative: &str, contents: &str, after: Duration) {
        let path = self.project.root().join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, contents).unwrap();
        let at = Instant::now() + after;
        (self.project)
            .apply_outside_changes_at(std::slice::from_ref(&path), at)
            .unwrap();
        for event in self.project.drain_events() {
            self.chat.heard(&event, &self.project);
        }
    }

    fn entries(&self) -> String {
        format!("{:?}", self.chat.conversation().entries())
    }

    fn turn(&self, index: usize) -> TurnShown<'_> {
        (self.chat)
            .turn(index, &self.project, SystemTime::now())
            .expect("a turn")
    }
}

fn ended(outcome: TurnOutcome) -> AgentEvent {
    AgentEvent::TurnEnded { outcome }
}

fn completed() -> AgentEvent {
    ended(TurnOutcome::Completed)
}

fn failed(message: &str) -> AgentEvent {
    ended(TurnOutcome::Failed {
        message: message.to_string(),
    })
}

fn write_step(id: &str, path: &str) -> AgentEvent {
    AgentEvent::StepStarted {
        id: StepId(id.to_string()),
        title: format!("Wrote {path}"),
        request_title: format!("Write {path}"),
        command: None,
        running_title: format!("Writing {path}"),
        kind: StepKind::Change {
            path: path.to_string(),
        },
    }
}

fn sent(commands: &Receiver<Command>) -> Vec<Command> {
    std::iter::from_fn(|| commands.try_recv().ok()).collect()
}

fn sent_message(commands: &Receiver<Command>) -> Message {
    match commands.try_recv() {
        Ok(Command::Send(message)) => message,
        other => panic!("no message went: {other:?}"),
    }
}

#[test]
fn a_request_of_the_agent_is_one_undo_step_named_after_the_message() {
    let mut harness = Harness::new();
    let before = harness.project.undo_label();
    harness.begin(MESSAGE);
    harness.receive([
        AgentEvent::TurnStarted,
        write_step("write", "state/bass.json"),
    ]);
    // The writes of one request, seconds apart as an agent makes them.
    harness.write_outside("state/bass.json", "{}", Duration::ZERO);
    harness.receive([
        AgentEvent::StepDone {
            id: StepId("write".to_string()),
            outcome: StepOutcome::Done,
        },
        write_step("edit", "state/lead.json"),
    ]);
    harness.write_outside("state/lead.json", RECORD, Duration::from_secs(20));
    harness.receive([
        AgentEvent::TextDone {
            text: "Added a bass line.".to_string(),
        },
        completed(),
    ]);

    let [Entry::Message { text, .. }, Entry::Turn(turn)] = harness.chat.conversation().entries()
    else {
        panic!("{}", harness.entries());
    };
    assert_eq!(text, MESSAGE);
    assert_eq!(turn.blocks, ["Added a bass line."]);
    assert_eq!(harness.project.undo_label().as_deref(), Some(LABEL));
    harness.project.undo().unwrap();
    assert_eq!(harness.project.undo_label(), before);
    assert!(!harness.project.root().join("state/lead.json").exists());
}

#[test]
fn the_approval_row_answers_and_goes_when_the_turn_ends() {
    let mut harness = Harness::new();
    let (_, commands) = harness.connect();
    harness.begin("Build the extension");
    let question = AgentEvent::ApprovalRequested {
        id: ApprovalId("question".to_string()),
        title: "Run `cargo build`".to_string(),
        command: Some("cargo build\n--release".to_string()),
    };
    harness.receive([AgentEvent::TurnStarted, question.clone()]);
    let shown = harness.turn(1);
    // While a question waits, the question is what the agent does.
    assert_eq!(shown.working, None);
    let Some(Below::Approval { words, command }) = shown.below else {
        panic!("no question shows");
    };
    assert_eq!(words.len(), 2);
    assert_eq!(command, Some("cargo build\n--release"));

    harness.chat.answer(ApprovalAnswer::Allow);
    let answered = ApprovalId("question".to_string());
    assert_eq!(
        sent(&commands),
        [Command::Answer(answered, ApprovalAnswer::Allow)]
    );
    assert_eq!(harness.turn(1).below, None);

    // A question still open when the turn ends is void.
    harness.receive([question]);
    harness.receive([ended(TurnOutcome::Interrupted)]);
    assert_eq!(harness.chat.conversation().approval(), None);
    assert_eq!(harness.turn(1).below, None);
}

/// The process dies in the middle of a turn: the turn says so, the request ends there, and a
/// write after it is a step of its own.
#[test]
fn an_exit_mid_turn_ends_the_turn_and_its_request() {
    let mut harness = Harness::new();
    harness.begin(MESSAGE);
    harness.receive([AgentEvent::TurnStarted]);
    harness.write_outside("state/bass.json", RECORD, Duration::ZERO);
    let message = "Claude Code stopped: Killed".to_string();
    harness.receive([AgentEvent::Exited {
        reason: ExitReason::Failed {
            message: message.clone(),
        },
    }]);
    assert!(!harness.chat.is_working());
    assert_eq!(harness.turn(1).meta.map(|meta| meta.line), Some(message));
    assert_eq!(harness.project.undo_label().as_deref(), Some(LABEL));

    harness.write_outside("state/later.json", RECORD, GROUPING_WINDOW * 2);
    assert_eq!(harness.project.undo_label().as_deref(), Some("File change"));
}

/// The window closes and the project opens again on the same machine: the thread shows as it
/// was, and the next message resumes the agent's session.
#[test]
fn a_thread_opens_again_as_it_was_and_resumes_its_session() {
    let mut harness = Harness::new();
    assert_eq!(harness.chat.resume(), None);
    // The agent's session is known as it starts, before it says anything.
    let (session, _commands) = harness.connect();
    harness.begin(MESSAGE);
    harness.receive([
        AgentEvent::TurnStarted,
        write_step("write", "state/bass.json"),
        AgentEvent::TextDone {
            text: "Added a bass line.".to_string(),
        },
        completed(),
    ]);
    let shown = harness.entries();
    assert_eq!(harness.chat.resume().as_ref(), Some(&session));

    let mut harness = harness.reopen();
    assert_eq!(harness.entries(), shown);
    assert_eq!(harness.chat.resume().as_ref(), Some(&session));
    // A thread keeps its provider, also opened again.
    assert_eq!(harness.chat.thread_provider(), Some(Provider::Claude));

    let (thread, commands) = Thread::without_agent(harness.chat.resume());
    harness.chat.connect(thread);
    assert!(harness.send("Which file was it?"));
    assert_eq!(sent_message(&commands).text, "Which file was it?");
    let [
        Entry::Message { .. },
        Entry::Turn(_),
        Entry::Message { text, .. },
        Entry::Turn(_),
    ] = harness.chat.conversation().entries()
    else {
        panic!("{}", harness.entries());
    };
    assert_eq!(text, "Which file was it?");
}

/// One red pixel.
const PNG: [u8; 69] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1,
    1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// A picture pasted and files dropped on the composer go with the next message: a picture as
/// itself, any other file as its path. One taken out stays behind. The message shows their
/// names, also when the thread opens again.
#[test]
fn pasted_and_dropped_files_go_with_the_next_message() {
    let mut harness = Harness::new();
    let (_, commands) = harness.connect();
    let outside = tempfile::tempdir().unwrap();
    let [score, take, notes] = ["Score.PNG", "Take 3.wav", "notes.pdf"].map(|name| {
        let path = outside.path().join(name);
        std::fs::write(&path, PNG).unwrap();
        path
    });
    harness.chat.attach_picture(PNG.to_vec());
    harness.chat.attach_files(vec![score, take.clone(), notes]);
    harness.wait_until(|harness| !harness.chat.is_reading_attachments());
    let chips: Vec<_> = (harness.chat.attachments().iter())
        .map(|attached| (attached.name.as_str(), attached.picture().is_some()))
        .collect();
    assert_eq!(
        chips,
        [
            ("Pasted image", true),
            ("Score.PNG", true),
            ("Take 3.wav", false),
            ("notes.pdf", false)
        ]
    );
    harness.chat.remove_attachment(3);
    assert!(harness.send("Make the bass follow this"));

    let message = sent_message(&commands);
    assert_eq!(message.text, "Make the bass follow this");
    let picture = Attachment::Image(Image {
        format: ImageFormat::Png,
        bytes: PNG.to_vec(),
    });
    assert_eq!(
        message.attachments,
        [picture.clone(), picture, Attachment::File(take)]
    );
    assert!(harness.chat.attachments().is_empty());
    let [Entry::Message { attachments, .. }, Entry::Turn(_)] =
        harness.chat.conversation().entries()
    else {
        panic!("{}", harness.entries());
    };
    assert_eq!(attachments, &["Pasted image", "Score.PNG", "Take 3.wav"]);
    harness.receive([AgentEvent::TurnStarted, completed()]);
    let shown = harness.entries();
    assert_eq!(harness.reopen().entries(), shown);
}

/// The thread the chat shows, by its id in the index of the project's threads.
fn current_thread(machine: &Path) -> String {
    let projects = std::fs::read_dir(machine.join("agent/threads")).unwrap();
    let [project] = projects.collect::<Vec<_>>().try_into().unwrap();
    let index = std::fs::read_to_string(project.unwrap().path().join("index.json")).unwrap();
    let index: serde_json::Value = serde_json::from_str(&index).unwrap();
    index["current"].as_str().unwrap().to_string()
}

/// A thread left with **New** is in **Open recent**, and opens again from there.
#[test]
fn a_thread_left_with_new_opens_again_from_open_recent() {
    let mut harness = Harness::new();
    harness.begin(MESSAGE);
    let answer = AgentEvent::TextDone {
        text: "Added a bass line.".to_string(),
    };
    harness.receive([AgentEvent::TurnStarted, answer, completed()]);
    let shown = harness.entries();
    harness.wait_until(|harness| !harness.chat.is_saving());
    let thread = current_thread(harness.machine.path());
    harness.chat.new_thread(&mut harness.project);
    assert_eq!(harness.entries(), "[]");

    let recent = harness.chat.recent_threads();
    assert_eq!(
        (recent[0].id.as_str(), recent[0].title.as_str()),
        (thread.as_str(), LABEL)
    );
    harness.chat.open_thread(&thread, &mut harness.project);
    harness.wait_until(|harness| harness.chat.opening.is_none() && !harness.chat.is_saving());
    assert_eq!(harness.entries(), shown);
    assert_eq!(current_thread(harness.machine.path()), thread);
    assert!(harness.chat.recent_threads().is_empty());
}

/// The project's instructions are typed in the sidebar and saved in the project folder, where
/// every agent reads them. An empty text removes the file.
#[test]
fn instructions_typed_in_the_sidebar_are_saved_in_the_project() {
    let mut harness = Harness::new();
    let file = harness.project.root().join("instructions.md");
    let open = |harness: &mut Harness| {
        harness.chat.open_instructions(Scope::Project);
        assert_eq!(harness.chat.shows(), Shows::Instructions);
        harness.wait_until(|harness| {
            (harness.chat.instructions()).is_some_and(|instructions| instructions.text().is_some())
        });
    };

    open(&mut harness);
    // Nothing to save until the composer types.
    assert!(!harness.chat.is_saving());
    harness
        .chat
        .edit_instructions("Never automate the volume directly.");
    harness
        .chat
        .edit_instructions("Never automate the volume directly.\nUse a utility.\n");
    harness.chat.close_instructions();
    assert!(harness.chat.has_composer());
    harness.wait_until(|harness| !harness.chat.is_saving());
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "Never automate the volume directly.\nUse a utility.\n"
    );

    open(&mut harness);
    let text = harness.chat.instructions().and_then(Instructions::text);
    assert_eq!(
        text,
        Some("Never automate the volume directly.\nUse a utility.")
    );
    harness.chat.edit_instructions("");
    harness.chat.close_instructions();
    harness.wait_until(|harness| !harness.chat.is_saving());
    assert!(!file.exists());
    // With no support folder, there are no instructions for every project.
    assert!(!harness.chat.can_open_instructions(Scope::AllProjects));
}

/// The agent no longer has the session: the thread stays to read, also when the project opens
/// again, and only **New** goes on.
#[test]
fn a_lost_session_ends_the_thread_until_new() {
    let mut harness = Harness::new();
    harness.begin("Hello");
    harness.receive([
        AgentEvent::TurnStarted,
        failed("No conversation found with session ID: gone"),
        AgentEvent::Exited {
            reason: ExitReason::SessionNotFound,
        },
    ]);
    // The turn says it already.
    let lost = Shows::Thread(Footer::CannotContinue { say: None });
    assert_eq!(harness.chat.shows(), lost);
    assert!(!harness.chat.has_composer());
    // No "Try again" for a thread that can't go on.
    assert_eq!(harness.turn(1).below, None);

    let mut harness = harness.reopen();
    assert_eq!(harness.chat.shows(), lost);
    harness.chat.new_thread(&mut harness.project);
    assert!(harness.chat.has_composer());
    assert_eq!(harness.entries(), "[]");
    assert_eq!(harness.chat.resume(), None);

    // Opened again before a message: the new, empty thread, not the old one.
    let harness = harness.reopen();
    assert!(harness.chat.has_composer());
    assert_eq!(harness.entries(), "[]");
}

/// A stand-in for `claude` that answers every question with "Name N", N counting up from 1, and
/// keeps question N in `<program>.asked-N`.
#[cfg(unix)]
fn naming_claude(machine: &Path) -> Installed {
    use std::os::unix::fs::PermissionsExt;
    let program = machine.join("claude");
    let script = r#"#!/bin/sh
count=$(($(cat "$0.count" 2>/dev/null || echo 0) + 1))
echo $count >"$0.count"
cat >"$0.asked-$count"
echo "\"Name $count.\""
"#;
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    Installed {
        program,
        environment: HashMap::from([("PATH".into(), "/usr/bin:/bin".into())]),
    }
}

#[cfg(unix)]
impl Harness {
    fn current_point(&self) -> sound_core::PointId {
        self.project.history().unwrap().current()
    }

    fn go_to(&mut self, point: sound_core::PointId) {
        self.project.go_to(point).unwrap();
        for event in self.project.drain_events() {
            self.chat.heard(&event, &self.project);
        }
    }

    /// The name of every version, in the order of the history's lines.
    fn version_names(&self) -> Vec<Option<String>> {
        let lines = self.project.history().unwrap().lines();
        (lines.iter().filter(|line| line.is_version()))
            .map(|line| line.name.clone())
            .collect()
    }

    fn wait_for_names(&mut self, names: &[Option<&str>]) {
        let names: Vec<Option<String>> = names.iter().map(|name| name.map(String::from)).collect();
        self.wait_until(|harness| harness.version_names() == names);
    }
}

/// The small model names the versions one at a time once the history is still: the current
/// one first, then the newest. A version is named again when it grows, but never over a name
/// given by hand.
#[cfg(unix)]
#[test]
fn the_small_model_names_versions_once_they_are_still() {
    let machine = tempfile::tempdir().unwrap();
    let installed = naming_claude(machine.path());
    let asked = |count: usize| {
        let file = format!("{}.asked-{count}", installed.program.display());
        std::fs::read_to_string(file).ok()
    };
    let programs = vec![(Provider::Claude, installed.clone())];
    let mut harness = Harness::open(programs, machine, tempfile::tempdir().unwrap());
    // Nothing is asked while the history changes.
    harness.chat.namer.quiet_for = Duration::from_secs(3600);
    let start = harness.current_point();
    harness.write_outside("state/bass.json", RECORD, Duration::from_secs(20));
    harness.go_to(start);
    harness.write_outside("state/lead.json", RECORD, Duration::from_secs(40));
    harness.poll();
    assert!(harness.chat.namer.asking.is_none());
    assert_eq!(harness.version_names(), [None, None]);

    harness.chat.namer.quiet_for = Duration::ZERO;
    harness.chat.wait_for_quiet(&harness.project);
    harness.wait_for_names(&[None, Some("Name 1")]);
    assert!(asked(1).unwrap().contains("state/lead.json (new)"));
    harness.wait_for_names(&[Some("Name 2"), Some("Name 1")]);

    harness.write_outside("state/lead.json", "{}", Duration::from_secs(60));
    harness.wait_for_names(&[Some("Name 2"), Some("Name 3")]);
    assert!(asked(3).unwrap().contains("state/lead.json"));

    let history = harness.project.history().unwrap();
    let current = history.line_of(history.current()).unwrap().unwrap().start;
    harness.project.rename_version(current, "My take").unwrap();
    harness.write_outside("state/lead.json", RECORD, Duration::from_secs(80));
    // Once the quiet wait of this change ended, nothing is asked.
    harness.poll();
    harness.wait_until(|harness| harness.chat.namer.quiet.is_none());
    assert!(harness.chat.namer.asking.is_none());
    assert!(asked(4).is_none(), "asked about a version named by hand");
    assert_eq!(
        harness.version_names(),
        [Some("Name 2".to_string()), Some("My take".to_string())]
    );
}
