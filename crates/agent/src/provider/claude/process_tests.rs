//! The I/O half of the driver, the thread and the sign-in, against
//! `tests/fixtures/fake-claude.sh` in place of `claude`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use smol::future;

use crate::provider::{
    Account, AgentEvent, ApprovalMode, Events, ExitReason, Installed, Provider, SignInChoice,
    Thread, ThreadOptions, TurnOutcome, claude_choices,
};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// The fake in the scenario `scenario`, with `FAKE_OUTPUT` in `output`.
fn start(scenario: &str, output: &Path) -> (Thread, Events) {
    let mut environment: std::collections::HashMap<_, _> = std::env::vars_os().collect();
    environment.insert("FAKE_CLAUDE".into(), scenario.into());
    environment.insert("FAKE_OUTPUT".into(), output.into());
    environment.insert(
        "FAKE_FIXTURE".into(),
        fixtures().join("claude/plain.jsonl").into(),
    );
    Thread::start(ThreadOptions {
        provider: Provider::Claude,
        installed: Installed {
            program: fixtures().join("fake-claude.sh"),
            environment,
        },
        folder: std::env::temp_dir(),
        model: None,
        approval_mode: ApprovalMode::default(),
        resume: None,
        instructions: None,
    })
    .unwrap()
}

/// How long any wait of these tests may take, so a hang fails fast and names what it waited
/// for.
const DEADLINE: Duration = Duration::from_secs(10);

/// Runs `future` to the end, or fails the test after [`DEADLINE`].
fn within<T>(what: &str, future: impl Future<Output = T>) -> T {
    let deadline = async {
        crate::jobs::sleep(DEADLINE).await;
        panic!("{what} took over {DEADLINE:?}");
    };
    smol::block_on(future::or(future, deadline))
}

fn rest(events: &mut Events) -> Vec<AgentEvent> {
    within("the end of the events", async {
        let mut rest = Vec::new();
        while let Some(event) = events.next().await {
            rest.push(event);
        }
        rest
    })
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < DEADLINE, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn dropping_the_thread_ends_the_agent() {
    let folder = tempfile::tempdir().unwrap();
    let (thread, mut events) = start("replay", &folder.path().join("output"));
    thread.send("Say hello.").unwrap();
    let turn = within("the end of the turn", async {
        loop {
            if let Some(AgentEvent::TurnEnded { outcome }) = events.next().await {
                return outcome;
            }
        }
    });
    assert_eq!(turn, TurnOutcome::Completed);
    drop(thread);
    let rest = rest(&mut events);
    assert_eq!(
        rest.last(),
        Some(&AgentEvent::Exited {
            reason: ExitReason::Finished
        })
    );
}

#[test]
fn dropping_the_events_ends_what_the_agent_started() {
    let folder = tempfile::tempdir().unwrap();
    let output = folder.path().join("output");
    let (_thread, events) = start("children", &output);
    wait_for("the fake did not start its child", || {
        fs::read_to_string(&output).is_ok_and(|pid| !pid.trim().is_empty())
    });
    let child = fs::read_to_string(&output).unwrap().trim().to_string();
    let alive = || {
        std::process::Command::new("kill")
            .args(["-0", &child])
            .status()
            .unwrap()
            .success()
    };
    assert!(alive());
    drop(events);
    wait_for("the agent's child still runs", || !alive());
}

#[test]
fn a_line_it_cannot_read_ends_the_turn_and_answers_the_request() {
    let folder = tempfile::tempdir().unwrap();
    let output = folder.path().join("output");
    let (thread, mut events) = start("malformed", &output);
    thread.send("Say hello.").unwrap();
    let mut seen = Vec::new();
    within("the end of the turn", async {
        while let Some(event) = events.next().await {
            let ended = matches!(event, AgentEvent::TurnEnded { .. });
            seen.push(event);
            if ended {
                break;
            }
        }
    });
    let errors = seen
        .iter()
        .filter(|event| matches!(event, AgentEvent::Error { .. }))
        .count();
    assert_eq!(errors, 2, "{seen:?}");
    assert!(
        matches!(
            seen.last(),
            Some(AgentEvent::TurnEnded {
                outcome: TurnOutcome::Failed { .. }
            })
        ),
        "{seen:?}"
    );
    let answer: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&output).unwrap()).unwrap();
    assert_eq!(answer["response"]["subtype"], "error");
    assert_eq!(answer["response"]["request_id"], "broken");
}

/// The fake as the program of the sign-in, in the scenario `scenario`. The file `account`
/// says signed in, and `output` is `FAKE_OUTPUT`.
fn installed(scenario: &str, account: &Path, output: &Path) -> Installed {
    let mut environment: std::collections::HashMap<_, _> = std::env::vars_os().collect();
    environment.insert("FAKE_CLAUDE".into(), scenario.into());
    environment.insert("FAKE_ACCOUNT".into(), account.into());
    environment.insert("FAKE_OUTPUT".into(), output.into());
    Installed {
        program: fixtures().join("fake-claude.sh"),
        environment,
    }
}

fn signed_in_as(provider: Provider, installed: &Installed) -> Option<Account> {
    smol::block_on(provider.status(installed)).unwrap().account
}

async fn run(choice: &SignInChoice, installed: &Installed) -> std::io::Result<()> {
    let (steps, _) = smol::channel::unbounded();
    let (_, answers) = smol::channel::unbounded();
    choice.run(installed, steps, answers).await
}

#[test]
fn signs_in_with_the_choice_then_out() {
    let folder = tempfile::tempdir().unwrap();
    let account = folder.path().join("account");
    let installed = installed("login", &account, &folder.path().join("output"));
    let provider = Provider::Claude;
    assert_eq!(signed_in_as(provider, &installed), None);

    let choices = claude_choices();
    let labels: Vec<_> = choices.iter().map(|choice| choice.label()).collect();
    assert_eq!(
        labels,
        [
            "Sign in with your Claude plan",
            "Use an Anthropic Console account"
        ]
    );
    smol::block_on(run(&choices[0], &installed)).unwrap();
    let signed_in = signed_in_as(provider, &installed);
    assert_eq!(
        signed_in,
        Some(Account {
            email: Some("composer@example.com".to_string()),
            plan: Some("Claude Pro".to_string()),
        })
    );

    smol::block_on(provider.sign_out(&installed, None)).unwrap();
    assert_eq!(signed_in_as(provider, &installed), None);
}
