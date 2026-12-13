use super::*;
use crate::usage::Limit;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;

const PROMPT: &str = "Replay the recorded turn";
const RESET_MS: i64 = 1_792_600_200_000;

struct Replay {
    dir: tempfile::TempDir,
    result: Result<(), String>,
    events: Vec<Event>,
}

impl Replay {
    fn run(kind: Kind, scenario: &str) -> Self {
        Self::stopping(kind, scenario, |_| false)
    }

    fn stopping(kind: Kind, scenario: &str, stop: impl Fn(&[Event]) -> bool) -> Self {
        let handshake = match kind {
            Kind::Codex => include_str!("replay/codex/handshake.jsonl"),
            _ => include_str!("replay/claude/handshake.jsonl"),
        };
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("provider");
        std::fs::write(&binary, include_str!("replay/replay.sh")).unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::write(
            dir.path().join("frames.jsonl"),
            format!("{handshake}{scenario}"),
        )
        .unwrap();
        let request = Request {
            kind,
            binary,
            cwd: dir.path().into(),
            prompt: PROMPT.into(),
            provider_id: None,
            model: None,
            settings: Default::default(),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let (_controls, controls) = mpsc::channel();
        let mut events = Vec::new();
        let result = run_with_controls(request, cancel.clone(), Some(controls), |batch| {
            events.extend(batch);
            if stop(&events) {
                cancel.store(true, Ordering::Relaxed);
            }
            Ok(())
        });
        let finished = dir.path().join("finished");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !finished.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(finished.exists(), "the replay never reached its last frame");
        Self {
            dir,
            result,
            events,
        }
    }

    fn stdin(&self) -> Vec<Value> {
        std::fs::read_to_string(self.dir.path().join("stdin.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn completions(&self) -> usize {
        self.events
            .iter()
            .filter(|event| matches!(event, Event::Done))
            .count()
    }

    fn text(&self) -> String {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    fn limits(&self) -> Vec<Limit> {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::UsageLimited(limit) => Some(limit.clone()),
                _ => None,
            })
            .collect()
    }

    fn prompts(&self) -> (Vec<String>, Vec<String>) {
        let mut approvals = Vec::new();
        let mut questions = Vec::new();
        for event in &self.events {
            match event {
                Event::Approval(approval) => approvals.push(approval.id.clone()),
                Event::Question(question) => questions.push(question.id.clone()),
                Event::ApprovalResolved(id) | Event::QuestionResolved(id) => {
                    panic!("{id} was resolved by the provider stream")
                }
                _ => {}
            }
        }
        (approvals, questions)
    }

    fn tools(&self) -> BTreeMap<String, ToolState> {
        let mut states: BTreeMap<String, ToolState> = BTreeMap::new();
        for event in &self.events {
            let Event::Tool(tool) = event else { continue };
            if let Some(state) = states.get(&tool.id) {
                assert!(
                    *state == ToolState::Running || *state == tool.state,
                    "{} left its terminal state {state:?} for {:?}",
                    tool.id,
                    tool.state
                );
            }
            states.insert(tool.id.clone(), tool.state.clone());
        }
        states
    }
}

fn tools(entries: &[(&str, ToolState)]) -> BTreeMap<String, ToolState> {
    entries
        .iter()
        .map(|(id, state)| ((*id).to_owned(), state.clone()))
        .collect()
}

fn prompts_open(events: &[Event]) -> bool {
    events.iter().any(|e| matches!(e, Event::Approval(_)))
        && events.iter().any(|e| matches!(e, Event::Question(_)))
}

#[test]
fn claude_completion_settles_its_tool_and_completes_once() {
    let replay = Replay::run(Kind::Claude, include_str!("replay/claude/completion.jsonl"));
    assert_eq!(replay.result, Ok(()));
    assert_eq!(replay.completions(), 1);
    assert_eq!(
        replay.tools(),
        tools(&[("toolu_replay_status", ToolState::Completed)])
    );
    assert_eq!(replay.text(), "Checking the tree.One file changed.");
    assert!(replay.limits().is_empty());
}

#[test]
fn codex_completion_settles_its_tool_and_completes_once() {
    let replay = Replay::run(Kind::Codex, include_str!("replay/codex/completion.jsonl"));
    assert_eq!(replay.result, Ok(()));
    assert_eq!(replay.completions(), 1);
    assert_eq!(
        replay.tools(),
        tools(&[("call_replay_status", ToolState::Completed)])
    );
    assert_eq!(replay.text(), "One file changed.");
    assert!(replay
        .events
        .contains(&Event::Status("Reconnecting... 1/5".into())));
    assert!(replay.limits().is_empty());
}

#[test]
fn claude_stop_answers_each_open_prompt_once_before_one_interrupt() {
    let replay = Replay::stopping(
        Kind::Claude,
        include_str!("replay/claude/stop.jsonl"),
        prompts_open,
    );
    assert_eq!(replay.result, Err("Stopped".into()));
    assert_eq!(replay.completions(), 0);
    assert_eq!(
        replay.prompts(),
        (
            vec!["\"replay-permission\"".into()],
            vec!["\"replay-question\"".into()]
        )
    );
    assert_eq!(
        replay.tools(),
        tools(&[
            ("toolu_replay_ask", ToolState::Running),
            ("toolu_replay_read", ToolState::Running),
            ("toolu_replay_test", ToolState::Running),
        ])
    );
    let stdin = replay.stdin();
    let replies: Vec<_> = stdin
        .iter()
        .filter(|message| message["type"] == "control_response")
        .map(|message| {
            (
                message["response"]["request_id"].as_str().unwrap(),
                message["response"]["response"]["behavior"]
                    .as_str()
                    .unwrap(),
            )
        })
        .collect();
    assert_eq!(
        replies,
        [("replay-permission", "deny"), ("replay-question", "deny")]
    );
    let interrupts: Vec<_> = stdin
        .iter()
        .enumerate()
        .filter(|(_, message)| message["request"]["subtype"] == "interrupt")
        .map(|(ix, _)| ix)
        .collect();
    assert_eq!(interrupts.len(), 1);
    assert_eq!(interrupts[0], stdin.len() - 1);
}

#[test]
fn codex_stop_interrupts_the_active_turn_once() {
    for scenario in [
        include_str!("replay/codex/stop.jsonl"),
        include_str!("replay/codex/stop_completed.jsonl"),
    ] {
        let replay = Replay::stopping(Kind::Codex, scenario, prompts_open);
        assert_eq!(replay.result, Err("Stopped".into()));
        assert_eq!(replay.completions(), 0);
        assert_eq!(replay.prompts(), (vec!["0".into()], vec!["1".into()]));
        assert_eq!(
            replay.tools(),
            tools(&[
                ("call_replay_build", ToolState::Running),
                ("call_replay_clean", ToolState::Running),
            ])
        );
        let stdin = replay.stdin();
        let interrupts: Vec<_> = stdin
            .iter()
            .enumerate()
            .filter(|(_, message)| message["method"] == "turn/interrupt")
            .collect();
        assert_eq!(interrupts.len(), 1);
        let (ix, interrupt) = interrupts[0];
        assert_eq!(ix, stdin.len() - 1);
        assert_eq!(interrupt["params"]["threadId"], "thr_replay");
        assert_eq!(interrupt["params"]["turnId"], "turn_replay");
    }
}

#[test]
fn a_crash_without_a_terminal_frame_fails_once_and_leaves_tools_to_settle() {
    for (kind, scenario, tool, text) in [
        (
            Kind::Claude,
            include_str!("replay/claude/crash.jsonl"),
            "toolu_replay_test",
            "Running the suite.",
        ),
        (
            Kind::Codex,
            include_str!("replay/codex/crash.jsonl"),
            "call_replay_build",
            "Building now.",
        ),
    ] {
        let replay = Replay::run(kind, scenario);
        let error = replay.result.clone().unwrap_err();
        assert!(
            error.starts_with("Provider exited before completing the turn."),
            "{error}"
        );
        assert_eq!(replay.completions(), 0);
        assert_eq!(replay.tools(), tools(&[(tool, ToolState::Running)]));
        assert_eq!(replay.text(), text);
        assert!(replay.limits().is_empty());
    }
}

#[test]
fn a_terminal_frame_before_a_failed_exit_completes_once() {
    for (kind, scenario, text, settled) in [
        (
            Kind::Claude,
            include_str!("replay/claude/result_then_exit.jsonl"),
            "The tree is clean.",
            &[("toolu_replay_status", ToolState::Completed)][..],
        ),
        (
            Kind::Codex,
            include_str!("replay/codex/completed_then_exit.jsonl"),
            "Nothing to do.",
            &[][..],
        ),
    ] {
        let replay = Replay::run(kind, scenario);
        assert_eq!(replay.result, Ok(()));
        assert_eq!(replay.completions(), 1);
        assert_eq!(replay.text(), text);
        assert_eq!(replay.tools(), tools(settled));
    }
}

#[test]
fn claude_usage_limit_keeps_the_reset_from_its_rate_limit_event() {
    let replay = Replay::run(
        Kind::Claude,
        include_str!("replay/claude/rate_limit_reset.jsonl"),
    );
    assert_eq!(replay.result, Err(limits::CLAUDE_USAGE_LIMIT.into()));
    assert_eq!(replay.completions(), 0);
    assert_eq!(
        replay.limits(),
        [Limit {
            resets_at: Some(RESET_MS),
            resume_at_reset: false
        }]
    );
}

#[test]
fn claude_usage_limit_without_reset_data_is_still_reported_once() {
    let replay = Replay::run(
        Kind::Claude,
        include_str!("replay/claude/rate_limit_text.jsonl"),
    );
    assert_eq!(replay.result, Err(limits::CLAUDE_USAGE_LIMIT.into()));
    assert_eq!(replay.completions(), 0);
    assert_eq!(replay.limits(), [Limit::default()]);
}

#[test]
fn claude_legacy_usage_limit_keeps_its_epoch_reset() {
    let replay = Replay::run(
        Kind::Claude,
        include_str!("replay/claude/rate_limit_legacy.jsonl"),
    );
    assert_eq!(replay.result, Err(limits::CLAUDE_USAGE_LIMIT.into()));
    assert_eq!(
        replay.limits(),
        [Limit {
            resets_at: Some(RESET_MS),
            resume_at_reset: false
        }]
    );
}

#[test]
fn codex_usage_limit_ends_the_turn_once_with_a_recognizable_error() {
    for scenario in [
        include_str!("replay/codex/rate_limit_reset.jsonl"),
        include_str!("replay/codex/rate_limit_text.jsonl"),
    ] {
        let replay = Replay::run(Kind::Codex, scenario);
        let error = replay.result.clone().unwrap_err();
        assert!(error.starts_with("Usage limit reached: "), "{error}");
        assert_eq!(replay.completions(), 0);
        assert_eq!(Limit::from_error(&error), Some(Limit::default()));
    }
}

#[test]
#[ignore = "parsing gap: Codex emits no UsageLimited and ignores account/rateLimits/updated resetsAt"]
fn codex_usage_limit_keeps_the_reset_from_its_rate_limit_update() {
    let replay = Replay::run(
        Kind::Codex,
        include_str!("replay/codex/rate_limit_reset.jsonl"),
    );
    assert_eq!(
        replay.limits(),
        [Limit {
            resets_at: Some(RESET_MS),
            resume_at_reset: false
        }]
    );
}
