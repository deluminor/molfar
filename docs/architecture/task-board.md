# Task Board

A global Kanban board whose agent stages run in hidden, Board-owned sessions. Spec and plan live in
`docs/specs/task-board/` (local, git-ignored); later changes in `docs/specs/board-*`.

## Split of responsibilities

| Layer | Location | Owns |
| --- | --- | --- |
| Persistence | `crates/molfar-core/src/store/task_board/` | `task_board_cards`, `task_board_stage_runs`, `task_board_artifacts`, `task_board_settings` in the session-store DB; artifact files under `<appData>/task-board/<cardId>/<kind>-<version>.md`; compare-and-swap on the card revision; session reuse |
| Domain | `crates/molfar-core/src/task_board/` | Card reads and creation, the stage state machine (`stage/transitions/`), prompt templates, artifact markers and parsers, checkout checks, delivery |
| App access | `crates/molfar-core/src/app_access/board/` | `board.*` actions for Companion and the phone over the same owner actions |
| Runtime | `crates/molfar-gpui/src/shell/board_runtime/` | Claim → prepare (worktree, snapshot, prompt) → launch → settle (parse, verify checkout, persist, advance); CI polling and delivery |
| UI | `crates/molfar-gpui/src/task_board/` | Kanban, card detail with artifacts, questions, review checklist, diff and gate actions, creation dialog, Board settings |

Card creation writes idle Backlog cards with their initial versioned task
snapshot. Existing IDs make retries safe after a partial card/file save.
Artifact publication never replaces conflicting files; registered snapshots
remain immutable. Database and artifact IO run in the background, and the
dialogs reuse native fields, modal controls and reduced-motion-aware transitions.

`task_board/stage/` owns the Start, Retry and Cancel transitions, claims, the
retained card worktree, the read-only checkout fingerprint, ignored input
handoff, the template prompt and the output parser. The shell coordinator
(`shell/board_runtime/`) installs one visible, Board-owned session through the
normal Conversation path. It settles only from the durable turn receipt, never
auto-replays a prompt after restart, and keeps running when the Board is closed.
Board sessions stay in project history but are hidden from Familiars and phone
access. Every Board action goes through `task_board/stage/transitions/` under
the card revision check. `stage/choice/` resolves model, access and skills per
stage and saves Board settings as field-level patches. Runs record the model in
the shared `provider:model` form.

The card Overview ends with a **Usage** block (`detail/usage.rs`): the card's
token total and estimated cost, then one row per stage attempt. The total counts
each stage-run session once (Grill and Build share a session per section); a run
owns the session's ledger records that started inside its run window, and the
rest show as "Other". Data comes from `Store::card_consumption` in the
background; see `docs/specs/session-consumption/implementation-status.md`.

## Stage contract

- The engine copies the stage's input artifacts from app data into the worktree's git-ignored
  `.molfar/board/<kind>-v<version>.md` (`stage/checkout/`) and the prompt lists them as a
  manifest; bodies are never inlined. The folder holds a `.gitignore` of `*`, so checkout guards ignore it.
- The stage returns its artifacts between
  `<<<MOLFAR:kind>>>` / `<<<END:kind>>>` markers in its final message. The runtime captures the full
  turn text at settlement (the settlement outcome alone is capped at 20 000 characters).
- Grill and Code review run in `auto` mode; HEAD and `git status --porcelain` must match before and after.
- Implement and Rework must finish with a clean tree and at least one new commit, and their
  `impl_report` must carry one `Status: complete | partial | blocked` line (`contracts/status.rs`).
- Code review starts its review block with an acceptance-criteria checklist and reports every finding in
  one pass; follow-up reviews read `git diff <last reviewed head>..HEAD` plus the previous review.
- A run is recorded before each side effect (`accepted → session_prepared → turn_submitted → settled`);
  reconcile turns runs whose session vanished into `interrupted`.

## State machine

`backlog → grill → plan_approval → implement → code_review → final_review → (rework → code_review)* → done`.
Plan approval and final review are manual gates; `implement`/`rework` success advances to `code_review`
automatically. PR and squash-merge deliveries wait in `final_review` with run state `ci` until the pull
request's checks decide. Drag-and-drop, the Move-to menu, the detail buttons and `board.move` all go through
the transition table.

## Automation

`lifecycle/storage/outcome.rs` decides what a verified run leads to; every loop has a durable budget.

| Trigger | Engine action | Budget |
| --- | --- | --- |
| `Status: partial` | Turn status `partial`, same stage queued first with a short continue prompt into the same session | Never on its own; see stop signals below |
| `Status: blocked` | Card fails with `Stopped — blocked: …` | — |
| Review with blocking/major findings | Rework brief (source `engine`, findings except nits), card to Rework | 2 since the user's last brief |
| Project verify command red before Code review (`stage/verify/`) | Run status `redirected`, brief (source `checks`) with the output tail, card to Rework | 2 shared with CI |
| PR checks red (`delivery/ci/`, polled each minute) | Brief (source `checks`) with failed checks and log tails, card to Rework; a clean review then redelivers to the same PR | 2 shared with checks |
| Any of the above | Stop at Final review or failed | 20 Implement/Rework/Code review turns since the last user decision or user-needed stop |

The verify command is a per-project Board setting (`verifyCommands`), run with the GUI PATH, `CI=1` and a
30-minute timeout in the card checkout.

Sessions (`store/task_board/reuse.rs`): Grill rounds share one session and Implement, continuations and
Rework share another while the agent, model settings, plan and session state are unchanged and the
previous run ended well; Code review always starts fresh. A reused session at 75% context is compacted
before the next prompt, which is queued as the session's next message so its turn id still matches the run.
Settings are compared as JSON values, so rows that store the same settings in a different key order
still reuse the session.

### Stage runs, turns and stop signals

A stage run is a streak of turn rows in `task_board_stage_runs`: every turn but the last reported
`partial`, and they share one session. Each turn keeps its own row, snapshot, durable app turn and stall
timer; the card's Stages history folds the streak into one entry ("Implement · 4 turns · 2 compactions")
with the last turn's status and stop reason. A Retry, a failure or another stage ends the streak.

The agent's own `partial` never ends a stage run. The engine stops only on signals it observes itself, and
writes the reason as a label into the run's `error` and the card's `last_error`
(`stage/lifecycle/stop.rs`, `Stopped — <label>: <original text>`):

| Signal | Label |
| --- | --- |
| Context at or above 75% again after 3 compactions in this stage run | `context compaction limit` |
| Failed turn whose error names a usage, rate or quota limit | `provider usage limit` |
| Failed turn whose error names a context window or length limit | `provider context limit` |
| Any other failed turn, harness crash or engine check | `run failed` |
| No durable completion after a restart or crash | `interrupted` |
| The user cancelled the turn | `cancelled` |
| `Status: blocked` | `blocked` |
| 20 automatic turns since the user's last decision | `automatic turn budget` |

The stall detector (45 minutes by default, `stallMinutes`) only notifies and names the running stage.

Compactions are counted per turn with the marker `board-run-compacted:<run>` in the settings store
(`native_settings`), written when the session plan asks for one.
Only compactions MOLFAR triggers between turns count; a harness's own in-turn compaction is not reported on
every harness and is ignored.

| Harness (`provider::Kind`) | Compaction between turns | Fallback at 75% context |
| --- | --- | --- |
| Claude, Codex, Pi, OMP, Grok, Devin, OpenCode | Native compaction, then the continue prompt in the same session | — |
| Cursor, Antigravity, Fx, Hermes | Not supported | `SessionPlan::Reset`: a fresh session with the full prompt; counts as a compaction |
| Any harness that never reports a context window | Never triggered (share unknown) | Stops only on a provider context-limit error, the turn budget or the user |
