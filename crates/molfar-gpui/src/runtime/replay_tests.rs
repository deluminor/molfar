use super::*;
use molfar_core::{
    tool::{ToolCall, ToolState},
    usage::Limit,
};
use std::{collections::BTreeMap, os::unix::fs::PermissionsExt, path::PathBuf, time::Instant};

macro_rules! fixture {
    ($path:literal) => {
        include_str!(concat!("../../../molfar-core/src/provider/replay/", $path))
    };
}

const PROMPT: &str = "Replay the recorded turn";
const RESET_MS: i64 = 1_792_600_200_000;

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Replay {
    updates: Vec<Update>,
    tools: BTreeMap<String, Vec<ToolCall>>,
}

impl Replay {
    fn run(provider: &str, scenario: &str) -> Self {
        Self::stopping(provider, scenario, |_| false)
    }

    fn stopping(provider: &str, scenario: &str, stop: impl Fn(&[Update]) -> bool) -> Self {
        let handshake = if provider == "codex" {
            fixture!("codex/handshake.jsonl")
        } else {
            fixture!("claude/handshake.jsonl")
        };
        let fixture = Fixture(
            std::env::temp_dir().join(format!("molfar-runtime-replay-{}", uuid::Uuid::new_v4())),
        );
        std::fs::create_dir_all(&fixture.0).unwrap();
        let binary = fixture.0.join("provider");
        std::fs::write(&binary, fixture!("replay.sh")).unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::write(
            fixture.0.join("frames.jsonl"),
            format!("{handshake}{scenario}"),
        )
        .unwrap();
        let store = Store::open_desktop(&fixture.0.join("sessions.db")).unwrap();
        let summary = store.create(provider, fixture.0.to_str().unwrap()).unwrap();
        let session = summary.id;
        let store = Arc::new(Mutex::new(store));
        let worker_store = store.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (updates, receive) = async_channel::bounded(64);
        let (_controls, control_rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            run_turn_using(
                TurnInput {
                    secrets: Default::default(),
                    summary,
                    prompt: PROMPT.into(),
                    settings: Settings::default(),
                },
                control_rx,
                worker_store,
                worker_cancel,
                updates,
                |_| Some(binary),
            );
        });
        let mut seen = Vec::new();
        while let Ok(update) = receive.recv_blocking() {
            seen.push(update);
            if stop(&seen) {
                cancel.store(true, Ordering::Relaxed);
            }
        }
        worker.join().unwrap();
        let finished = fixture.0.join("finished");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !finished.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(finished.exists(), "the replay never reached its last frame");
        let mut tools: BTreeMap<String, Vec<ToolCall>> = BTreeMap::new();
        for row in locked(&store).unwrap().load(session).unwrap().rows {
            if row.role == "tool" {
                let tool: ToolCall = serde_json::from_str(&row.text).unwrap();
                tools.entry(tool.id.clone()).or_default().push(tool);
            }
        }
        Self {
            updates: seen,
            tools,
        }
    }

    fn finished(&self) -> &Update {
        let finished: Vec<_> = self
            .updates
            .iter()
            .enumerate()
            .filter(|(_, update)| update.finished)
            .map(|(ix, _)| ix)
            .collect();
        assert_eq!(finished, [self.updates.len() - 1]);
        self.updates.last().unwrap()
    }

    fn settled(&self) -> BTreeMap<&str, ToolState> {
        self.tools
            .iter()
            .map(|(id, rows)| {
                assert_eq!(rows.len(), 1, "{id} was saved more than once");
                (id.as_str(), rows[0].state.clone())
            })
            .collect()
    }
}

fn prompts_open(updates: &[Update]) -> bool {
    updates.iter().any(|update| !update.approvals.is_empty())
        && updates.iter().any(|update| !update.questions.is_empty())
}

#[test]
fn replayed_completions_finish_once_with_settled_tools() {
    for (provider, scenario, tool) in [
        (
            "claude",
            fixture!("claude/completion.jsonl"),
            "toolu_replay_status",
        ),
        (
            "codex",
            fixture!("codex/completion.jsonl"),
            "call_replay_status",
        ),
    ] {
        let replay = Replay::run(provider, scenario);
        let finished = replay.finished();
        assert_eq!(finished.status, "Ready");
        assert_eq!(finished.usage_limit, None);
        assert_eq!(
            replay.settled(),
            BTreeMap::from([(tool, ToolState::Completed)])
        );
    }
}

#[test]
fn a_replayed_stop_cancels_every_open_tool_once_and_clears_prompts() {
    for (provider, scenario, open) in [
        (
            "claude",
            fixture!("claude/stop.jsonl"),
            &["toolu_replay_ask", "toolu_replay_read", "toolu_replay_test"][..],
        ),
        (
            "codex",
            fixture!("codex/stop.jsonl"),
            &["call_replay_build", "call_replay_clean"][..],
        ),
    ] {
        let replay = Replay::stopping(provider, scenario, prompts_open);
        let finished = replay.finished();
        assert_eq!(finished.status, "Ready");
        assert_eq!(finished.usage_limit, None);
        assert!(finished.approvals.is_empty() && finished.questions.is_empty());
        assert_eq!(
            replay.settled(),
            open.iter()
                .map(|id| (*id, ToolState::Cancelled))
                .collect::<BTreeMap<_, _>>()
        );
    }
}

#[test]
fn a_replayed_crash_fails_every_open_tool_once() {
    for (provider, scenario, tool) in [
        (
            "claude",
            fixture!("claude/crash.jsonl"),
            "toolu_replay_test",
        ),
        ("codex", fixture!("codex/crash.jsonl"), "call_replay_build"),
    ] {
        let replay = Replay::run(provider, scenario);
        let finished = replay.finished();
        assert!(
            finished
                .status
                .starts_with("Provider exited before completing the turn."),
            "{}",
            finished.status
        );
        assert_eq!(finished.usage_limit, None);
        assert_eq!(
            replay.settled(),
            BTreeMap::from([(tool, ToolState::Failed)])
        );
        assert!(
            replay.tools[tool][0]
                .output
                .starts_with("Provider exited before completing the turn.")
        );
    }
}

#[test]
fn a_replayed_usage_limit_keeps_its_reset_through_the_final_update() {
    let replay = Replay::run("claude", fixture!("claude/rate_limit_reset.jsonl"));
    let finished = replay.finished();
    assert!(
        finished.status.contains("usage limit"),
        "{}",
        finished.status
    );
    assert_eq!(
        finished.usage_limit,
        Some(Limit {
            resets_at: Some(RESET_MS),
            resume_at_reset: false
        })
    );
}
