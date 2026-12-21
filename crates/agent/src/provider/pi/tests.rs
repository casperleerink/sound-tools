//! Recorded runs of `pi --mode rpc` with our extension, replayed through the mapper.
//!
//! The fixtures are in `tests/fixtures/pi/`, one run each, and `record-pi.py` next to them
//! records them again. Each line is what we wrote, what Pi wrote, or how it exited.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::mapper::Mapper;
use super::protocol::Outgoing;
use crate::provider::{AgentEvent, ApprovalAnswer, ApprovalId, Message};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Entry {
    Sent(Value),
    Received(Value),
    Exited { code: Option<i32>, stderr: String },
}

fn entries(name: &str) -> Vec<Entry> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/pi")
        .join(format!("{name}.jsonl"));
    let text = fs::read_to_string(&path).unwrap();
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// What we wrote, as the driver writes it. An answer goes through the mapper, which must
/// write the line that was recorded.
fn sent(mapper: &mut Mapper, line: &Value) -> Outgoing {
    let text = |key: &str| line[key].as_str().unwrap_or_default().to_string();
    match line["type"].as_str() {
        Some("prompt") if text("id").starts_with("message") => {
            Outgoing::message(text("id"), Message::from(text("message")))
        }
        Some("prompt") => Outgoing::command(text("id"), text("message")),
        Some("abort") => Outgoing::Abort { id: text("id") },
        Some("extension_ui_response") => {
            let answer = match line["value"].as_str() {
                Some("allow") => ApprovalAnswer::Allow,
                Some("allow_for_thread") => ApprovalAnswer::AllowForThread,
                _ => ApprovalAnswer::Deny,
            };
            let outgoing = mapper.answer(&ApprovalId(text("id")), answer).unwrap();
            assert_eq!(&serde_json::to_value(&outgoing).unwrap(), line);
            outgoing
        }
        other => panic!("not a line we write: {other:?}"),
    }
}

/// The events of a recorded run, each run of text deltas joined into one, so the snapshot
/// reads as the text.
fn replay(name: &str) -> Vec<AgentEvent> {
    let mut mapper = Mapper::new(PathBuf::from("/tmp/project"));
    let mut events: Vec<AgentEvent> = Vec::new();
    for entry in entries(name) {
        let new = match entry {
            Entry::Sent(line) => {
                let outgoing = sent(&mut mapper, &line);
                mapper.sent(&outgoing)
            }
            Entry::Received(line) => {
                let (answers, events) = mapper.received(&line.to_string());
                assert!(answers.is_empty(), "answered {line}");
                events
            }
            Entry::Exited { code, stderr } => {
                let said = stderr.lines().map(str::trim).find(|line| !line.is_empty());
                mapper.exited(code, said)
            }
        };
        for event in new {
            if let (Some(AgentEvent::TextDelta { text }), AgentEvent::TextDelta { text: more }) =
                (events.last_mut(), &event)
            {
                text.push_str(more);
            } else {
                events.push(event);
            }
        }
    }
    events
}

#[test]
fn plain_answer() {
    insta::assert_debug_snapshot!(replay("plain"));
}

#[test]
fn approval_allowed() {
    insta::assert_debug_snapshot!(replay("approval_allowed"));
}

#[test]
fn approval_denied() {
    insta::assert_debug_snapshot!(replay("approval_denied"));
}

/// A stop while it asks: the step fails and the turn ends stopped.
#[test]
fn interrupt_while_asking() {
    insta::assert_debug_snapshot!(replay("interrupt"));
}

/// A refused message ends its turn with Pi's reason; a refused command of ours says what
/// failed, and the thread goes on.
#[test]
fn a_refusal_ends_only_a_turn() {
    let mut mapper = Mapper::new(PathBuf::from("/tmp/project"));
    let message = Outgoing::message("message-1".to_string(), "Hi".into());
    assert_eq!(mapper.sent(&message), [AgentEvent::TurnStarted]);
    let refused = r#"{"id":"message-1","type":"response","command":"prompt","success":false,"error":"No model selected"}"#;
    let (_, events) = mapper.received(refused);
    assert_eq!(
        events,
        [AgentEvent::TurnEnded {
            outcome: crate::TurnOutcome::Failed {
                message: "No model selected".to_string()
            }
        }]
    );
    let refused = r#"{"id":"model-2","type":"response","command":"set_model","success":false,"error":"Model not found: x/y"}"#;
    let (_, events) = mapper.received(refused);
    assert_eq!(
        events,
        [AgentEvent::Error {
            message: "Pi could not change the model: Model not found: x/y".to_string()
        }]
    );
}
