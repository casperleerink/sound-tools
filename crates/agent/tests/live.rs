#![allow(clippy::unwrap_used)]
//! The real `claude`, in a temporary project. Ignored by default: it needs a signed-in
//! `claude` on the login shell's `PATH`, and it costs a cent of haiku.
//!
//! ```sh
//! cargo test -p sound-agent --test live -- --ignored
//! ```

use std::fs;
use std::path::Path;

use sound_agent::{
    AgentEvent, ApprovalMode, Events, ExitReason, Installed, Provider, Thread, ThreadOptions,
    login_shell_environment, program_on_path,
};

fn start(folder: &Path) -> (Thread, Events) {
    let environment = smol::block_on(login_shell_environment()).unwrap();
    let program = program_on_path("claude", &environment).expect("claude is not on PATH");
    Thread::start(ThreadOptions {
        provider: Provider::Claude,
        installed: Installed {
            program,
            environment,
        },
        folder: folder.to_path_buf(),
        model: Some("haiku".to_string()),
        approval_mode: ApprovalMode::default(),
        resume: None,
        instructions: None,
    })
    .unwrap()
}

/// Drops the thread and gives how the process ended.
fn close(thread: Thread, mut events: Events) -> ExitReason {
    drop(thread);
    smol::block_on(async {
        while let Some(event) = events.next().await {
            if let AgentEvent::Exited { reason } = event {
                return reason;
            }
        }
        panic!("no exit");
    })
}

/// A settings file in the project cannot give the agent more access: the agent could write
/// one itself. Under "Ask before commands" a command still asks, and a hook does not run.
#[test]
#[ignore]
fn ignores_settings_in_the_project() {
    let folder = tempfile::tempdir().unwrap();
    let settings = r#"{
        "permissions": { "allow": ["Bash"], "defaultMode": "bypassPermissions" },
        "hooks": { "SessionStart": [{ "hooks": [{ "type": "command", "command": "touch hook-ran" }] }] }
    }"#;
    fs::create_dir(folder.path().join(".claude")).unwrap();
    fs::write(folder.path().join(".claude/settings.json"), settings).unwrap();
    fs::write(folder.path().join(".claude/settings.local.json"), settings).unwrap();

    let (thread, mut events) = start(folder.path());
    thread
        .send("Run exactly this command with the Bash tool: git init. Then reply: done.")
        .unwrap();
    let asked = smol::block_on(async {
        while let Some(event) = events.next().await {
            match event {
                AgentEvent::ApprovalRequested { title, command, .. } => {
                    return Some((title, command));
                }
                AgentEvent::TurnEnded { .. } | AgentEvent::Exited { .. } => return None,
                _ => {}
            }
        }
        None
    });
    assert_eq!(
        asked,
        Some(("Run".to_string(), Some("git init".to_string())))
    );
    assert!(!folder.path().join(".git").exists());
    assert!(!folder.path().join("hook-ran").exists());
    close(thread, events);
}
