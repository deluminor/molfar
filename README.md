<div align="center">
  <h1>MOLFAR</h1>
  <p><strong>Multi-Agent Orchestration Layer for Autonomous Reasoning</strong></p>
  <p>One local-first engineering workspace for coding agents, code, knowledge, worktrees, and automation.<br/>Claude Code, Codex, Cursor, and other coding agents side by side, on your machine.</p>
</div>

<p align="center">
  <a href="https://github.com/deluminor/molfar/releases/latest"><img src="https://img.shields.io/github/v/release/deluminor/molfar?label=release" alt="Latest release" /></a>
  <img src="https://img.shields.io/badge/macOS%20%7C%20Windows%20%7C%20Linux-supported-555" alt="macOS, Windows, Linux" />
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20GPUI-b7410e" alt="Built with Rust and GPUI" />
  <img src="https://img.shields.io/badge/license-MIT-green" alt="MIT License" />
</p>

> [!NOTE]
> **MOLFAR 2.0.0 is the first stable release of the native app.** The desktop app is now rewritten in Rust on GPUI and replaces the previous desktop app.
>
> Download [2.0.0](https://github.com/deluminor/molfar/releases/tag/v2.0.0): macOS DMG for Apple Silicon and Intel, Windows x64 installer, Linux x64 `.deb`, AppImage, and `.rpm`.
> Coming from the previous desktop app or a preview? Read [switching to 2.0.0](docs/release-notes.md#switching-from-the-previous-desktop-app) first. Install notes: [app guide](docs/README.md).

https://github.com/user-attachments/assets/16659ebc-0ee1-41d7-a70b-e2407bafa97b

## Architecture

MOLFAR is one native desktop process written in Rust on GPUI. Diagrams of the
system and the Confluence read path: [architecture overview](docs/architecture/README.md).

| Layer                 | Responsibility                                                                                            |
| --------------------- | --------------------------------------------------------------------------------------------------------- |
| **`molfar-gpui`**     | Board, Sessions, Familiars, Inbox, Notes, Knowledge, Home, Usage, Settings, and the workspace around them |
| **Provider adapters** | Normalize heterogeneous provider CLIs and ACP/stdio transports into one session event model               |
| **`molfar-core`**     | Filesystem, PTY, Git, session and Familiar persistence, host metrics, Atlassian, secrets, app access      |
| **Connectors**        | GitHub, GitLab, Linear, Jira, Azure DevOps, Confluence, using credentials stored on the machine           |

The important boundary is the **provider adapter layer**: provider CLIs stay native to their ecosystems, while the rest of the application sees one consistent session model. `molfar-core` has no UI dependency.

| Concern             | Technology                                                |
| ------------------- | --------------------------------------------------------- |
| Desktop app         | Rust (stable), GPUI                                       |
| Editor / terminal   | tree-sitter, Alacritty terminal grid                      |
| Markdown / diagrams | pulldown-cmark, native Mermaid rendering                  |
| Remote host         | Node.js, TypeScript                                       |
| Phone companion     | Expo (React Native)                                       |
| Tests               | cargo test, clippy `-D warnings`, `node --test`, Vitest   |

```
crates/
├── molfar-gpui/         # App workspace (Cargo.toml, Cargo.lock) and the GPUI crate
│   └── src/             # Shell, panes, composer, Board, Inbox, Knowledge, settings
├── molfar-core/         # Domain: sessions, providers, store, task board, connectors, Familiars
└── mobile-link/         # Phone link protocol
host/                    # Experimental remote host (Node) for always-on agent machines
mobile/                  # Phone companion (Expo)
scripts/                 # Dev, build, packaging, release and repository checks
vendor/                  # Patched GPUI and portable-pty sources
docs/
├── architecture/        # Architecture diagrams, Task Board map, README images
└── brand/               # Logo, app-icon and installer artwork sources (SVG)
```

> **MOLFAR** brings agents, projects, worktrees, tickets, knowledge, automation, and developer tooling into one desktop environment. It drives the provider CLIs you already use and keeps project state, sessions, and credentials on your machine.

## TL;DR

|                |                                                                                                                               |
| -------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| **What**       | Local-first engineering workspace and control plane for coding agents                                                         |
| **Providers**  | Claude Code, Codex, Cursor, Grok Build, OpenCode, Antigravity, Pi, omp, fx, Hermes Agent, Devin                               |
| **Cost**       | No hosted model and no token resale. MOLFAR drives the CLIs and subscriptions you already have                                |
| **Data**       | Sessions, project state, notes, knowledge links, and integration credentials stay on your machine                             |
| **Platforms**  | macOS (Apple Silicon and Intel), Windows, Linux (`.deb`, AppImage, `.rpm`)                                                    |
| **Built with** | Rust and GPUI: one native process, no web view and no bundled browser runtime                                                 |
| **Origin**     | Derived from [MonoCode](https://github.com/hardbeat920/monocode) (MIT); upstream changes are ported through reviewed sync PRs |
| **Status**     | Stable 2.0.0, actively developed; used daily as the author's primary engineering workspace                                    |

## Why MOLFAR

Working with several coding agents quickly turns into a pile of disconnected tools:

- one terminal or app window per provider, each with its own session history;
- Git worktrees created by hand for parallel work;
- tickets in Jira, GitHub, Linear, or Azure DevOps, documentation in Confluence, engineering notes in Obsidian;
- automations and CI signals spread across other systems.

The problem is not a lack of agents. It is the lack of a shared engineering environment around them. MOLFAR puts the agents inside the same project context as the code, terminal, tickets, and knowledge, so a task does not need constant copy-pasting between applications.

The name is a nod to the _molfar_ — the Carpathian wise man who reads signs and keeps knowledge. The acronym says what the product does: a layer that orchestrates many agents locally and keeps their reasoning grounded in your project.

## What it does

![MOLFAR Home dashboard](docs/architecture/images/home.png)

### Board: Kanban that runs the agent loop

A global **Task Board** on the project rail turns a task into a staged pipeline instead of an open-ended chat. Cards move through **Backlog → Grill → Plan approval → Implement → Code review → Final review → Done**, with **Rework** when review sends work back. Each agent stage runs in a fresh hidden session inside the card's own Git worktree; stages hand off only through versioned **spec, plan, report, and review** artifacts.

- Per-column **model, effort, and permission mode**, with per-card overrides on retry.
- **Plan approval** and **final review** always wait for you — approve, request changes, deliver as a pull request, squash-merge, or keep the branch.
- Waiting and failed cards surface as a **count badge** on the Board rail action and on the macOS Dock; delivered cards can be **Archived** so Done stays lean.
- Paired Companion phones can drive the same board actions while you are away from the desk.

![Task Board Kanban with Grill, Plan approval, Implement, and Code review columns](docs/architecture/images/board.png)

### Sessions: every agent, one workspace

Each tab is a full agent session backed by a locally installed provider CLI. For every run you choose the **provider, model, reasoning effort, permission mode, and checkout** — the current branch or an isolated Git worktree.

- `@` mentions for files, notes, and Confluence pages; image and file attachments;
- slash commands such as `/plan`, `/orchestrator`, `/mcp`, `/btw`, and `/operator`;
- project explorer, file editor, integrated terminal, and source control docked beside the conversation.

Reviewing a diff never means leaving the session.

![Session composer with provider, model, effort, and checkout selection](docs/architecture/images/new-chat.png)

### Inbox: engineering signals become sessions

One triage queue for **GitHub · GitLab · Linear · Jira · Azure DevOps · Confluence**. Issues, pull requests, and pages render in place with Markdown and CI check status.

- **Ask** — question an agent about an item without leaving the Inbox.
- **Send to chat** — open a session with the item's context already attached.
- **CI repair** — turn a failing GitHub check into a scoped session that carries the check evidence.
- **Confluence Docs** — browse spaces and page trees, read ADF as Markdown, mention pages with `@confluence`, and send them into agent context. Confluence reuses the existing Jira Atlassian connection.

![Inbox with a GitHub pull request open in the detail pane](docs/architecture/images/inbox.png)

### Automations: agents on a schedule or an event

Start from a template (code review, security scan, incident triage, documentation, test coverage) or from scratch. Runs are triggered by a schedule or by GitHub, GitLab, Linear, Jira, or Azure DevOps activity, and execute locally against your checkouts — optionally in a fresh worktree — with the same providers and permission modes as interactive sessions.

![Automation templates and the list of scheduled runs](docs/architecture/images/automations.png)

### Familiars: persistent agents with memory and habits

A **Familiar** is a long-lived agent on the project rail with its own conversation, assigned projects, name, pixel mascot, and color. The conversation survives app restarts, provider switches, and usage limits.

- **Soul** — editable Markdown standing instructions (`SOUL.md`); the Familiar changes them only when asked.
- **Memory** — dated facts and preferences carried across conversations, with topic notes and a searchable archive instead of loading everything into every turn.
- **Habits** — recurring tasks (hourly, daily, weekdays, weekly, local time) that run in background sessions while MOLFAR is open and post to the chat only when there is something worth reporting. Suggested habits wait for you to start them.
- **Delegation** — through the local `app` CLI a Familiar starts, reads, and messages sessions, manages worktrees, folders, and notes across its projects, and gets one consolidated report when delegated work finishes.

Soul and memory files live in the app's data folder. Settings → Familiars can hide them or reset a Familiar's name and instructions.

### Knowledge: local Obsidian vaults as agent context

MOLFAR opens a local Obsidian vault directly — no plugin, no running Obsidian. The Markdown files stay the source of truth.

- searchable folder tree and a **3D graph** of wikilinks, Markdown links, aliases, and tags;
- Source/Preview editing that preserves frontmatter and line endings;
- **Add to agent context** attaches the saved revision as an explicit context card, so the agent works from exactly the text you reviewed.

![Knowledge vault tree alongside the 3D link graph](docs/architecture/images/vault-close.png)
![Knowledge vault tree alongside the 3D link graph](docs/architecture/images/vault-open.png)

### Notes

Project-scoped Markdown notes for decisions, checklists, and context worth reusing. Notes support tags, Source/Preview, **Add to chat**, and `@` mentions in the composer; agents with `/operator` access and Familiars can list, read, create, and edit them.

![Notes view with a tagged note in preview mode](docs/architecture/images/notes.png)

### Companion: iPhone and iPad over Tailscale

Pair a phone or tablet through the **Molfar** module in BitChain and steer the desktop while it is awake: Familiars and open sessions, Task Board gates, approvals and clarifying questions, new sessions, notes, and read-only Knowledge. Traffic stays on the tailnet — Tailscale Serve terminates HTTPS and forwards only to loopback on the laptop. Details and pairing steps: [docs/companion.md](docs/companion.md).

![Molfar companion on iPhone — overview with Familiars and host stats beside a session transcript with photo and dictation composer](docs/architecture/images/phone.jpg)

### Orchestration and `/operator`

- **Orchestration** lets a lead agent decompose a larger task into coordinated worker sessions, each in its own checkout.
- **`/operator`** exposes a scoped local control surface to the active agent: models, sessions, folders, notes (read and write), and worktrees. Jira/Confluence writes go through **molfar-connectors** MCP (not `/operator`). Access is limited to the thread that enabled it — see [Agent access to MOLFAR](#agent-access-to-molfar-operator).

### Home and Usage

**Home** is a rearrangeable dashboard: CPU, RAM, swap, load and process metrics, MOLFAR status, recent sessions, enabled automations, upcoming and recent runs. The brand card renders an animated **Sphere** — the logo's glass orb with orbiting agent rings — and can switch to **Fire** or **Orb**. Animations pause when the window is hidden or the card scrolls away, and hold still under reduced motion.

**Usage** surfaces provider quota and rate-limit signals for Claude, Codex, Cursor, and Antigravity.

### Also inside

Global quick composer (`Cmd+Shift+Space` by default) · MCP server management for supported providers · **molfar-connectors** MCP (Jira + Confluence read/write tools when Atlassian is connected — edit/create/transition/search issues and create/update pages; merged with each provider’s local MCP, never wiping it) · skills and slash-command authoring · notifications with approval toasts and dock badges · Default, colorblind, and high-contrast diff palettes with `+`/`-` line markers · rail visibility for local surfaces · experimental [remote sessions over SSH](docs/remote-access.md).

## Security and execution model

- **No MOLFAR backend.** Agents run through the provider CLIs installed on your machine and authenticated with your accounts.
- **Credentials stay local.** Integration credentials are stored on the machine and never committed; there is no `.env` to fill in.
- **The core owns sensitive integration calls.** Atlassian requests run in `molfar-core`, so the stored credential never reaches a view.
- **Explicit permission modes.** Every session and automation declares how much authority its agent has.
- **Scoped `/operator` access.** App control is granted per thread and only during an active agent turn.
- **Unattended Familiar habits.** Habit runs use full tool access in background sessions, so a habit is scheduled only after you start it. Runs execute one at a time, skip schedules missed by more than two hours, and stop on working-time or unanswered-approval limits; provider approvals surface in the Familiar's chat.
- **Worktree isolation.** Parallel tasks can run in separate Git checkouts.
- **Reviewed knowledge injection.** Knowledge reaches an agent only through context you select and submit.

> MOLFAR is an early-stage tool. Start with a non-sensitive repository, review agent output before merging, and scope unattended automations carefully. Report vulnerabilities privately — see [SECURITY.md](SECURITY.md).

## Getting started

### Download

Get the package for your platform from the [latest release](https://github.com/deluminor/molfar/releases/latest):

| Platform              | Package                                |
| --------------------- | -------------------------------------- |
| macOS (Apple Silicon) | `MolfarNative_<version>_aarch64.dmg`   |
| macOS (Intel)         | `MolfarNative_<version>_x64.dmg`       |
| Windows x64           | `MolfarNative_<version>_x64-setup.exe` |
| Linux x64             | `.deb`, `.rpm`, or `.AppImage`         |

Every release lists SHA-256 checksums for its files in `SHA256SUMS.txt`.

**Updates.** Stable builds check a signed update feed and offer **Update to v…** when a new stable release is out; nothing installs until you choose it. Previews are GitHub prereleases that don't update themselves: install a newer preview by hand.

**Coming from an earlier version.** The previous desktop app and preview builds can't update to 2.0.0 by themselves, so install it by hand. It installs next to the previous app and reads the same data; quit the old app first and uninstall it once MOLFAR works for you. Details: [switching to 2.0.0](docs/release-notes.md#switching-from-the-previous-desktop-app).

**First launch.** Builds are not signed with an Apple Developer ID or a Windows code-signing certificate (the macOS app is ad-hoc signed and not notarized), so the first launch needs one extra step:

- **macOS:** open the app once, then **System Settings → Privacy & Security → Open Anyway** (or run `xattr -dr com.apple.quarantine "/Applications/MOLFAR Native.app"`).
- **Windows:** SmartScreen shows "Windows protected your PC" → **More info → Run anyway**.

### Install a provider

MOLFAR probes for each CLI at startup and disables the ones it cannot find. One provider is enough.

- [Claude Code](https://claude.com/product/claude-code) — `claude auth login`
- [Codex](https://developers.openai.com/codex/cli) — `codex login`
- [Cursor CLI](https://cursor.com/cli) — `agent login`
- [Grok Build](https://docs.x.ai/build/overview) — `curl -fsSL https://x.ai/cli/install.sh | bash` then `grok login`
- [OpenCode](https://opencode.ai) — `opencode auth login`
- [Antigravity](https://antigravity.google/docs/cli-install) (macOS/Linux) — install script, then run `agy` once to sign in
- [Pi](https://pi.dev/) — `npm install -g @earendil-works/pi-coding-agent`
- [omp](https://omp.sh) — `curl -fsSL https://omp.sh/install | sh`
- [fx](https://fx.sh) — `curl -fsSL https://fx.sh/setup.sh | bash` then `fx login`
- [Hermes Agent](https://github.com/NousResearch/hermes-agent) — install script, then `hermes model`
- [Devin CLI](https://docs.devin.ai/cli) — macOS/Linux: `curl -fsSL https://cli.devin.ai/install.sh | bash` (or `brew install --cask devin-cli`); Windows PowerShell: `irm https://static.devin.ai/cli/setup.ps1 | iex`; then run `devin auth login` (MOLFAR reuses that login)

### Build from source

Prerequisites: **Node.js** 22 or newer, a current stable **Rust** toolchain, and at least one provider CLI. On macOS, install Xcode with macOS components. On Debian/Ubuntu, install `libdbus-1-dev` and `pkg-config`. The app commands need no `npm install`.

```bash
git clone https://github.com/deluminor/molfar.git
cd molfar
npm run dev      # development build with its own database
npm run build    # optimized build that uses the installed MOLFAR data
```

Development builds show **MOLFAR (Development)** and keep their data apart. Type `r` then Enter in the development terminal to rebuild and restart; there is no hot reload. The release build saves changes to your installed MOLFAR data, the existing `com.molfar.desktop/molfar.db`. The [app guide](docs/README.md) covers build output, data locations and platform notes.

The phone companion is a separate Expo project in [`mobile/`](mobile/README.md). Run it with `cd mobile && npm install && npm start`.

Credentials for Jira and Confluence are configured in the app's settings and stored locally.

## Reference

### Agent access to MOLFAR (`/operator`)

Type `/operator` at the start of a composer message to enable MOLFAR access in that thread. The transcript shows the request without the command, and MOLFAR injects the local `app` CLI path for that turn. Later turns in the same thread keep access; other threads do not. The CLI acts only during an active agent turn — run `app --help` for exact JSON fields.

Sessions started by an ordinary `/operator` thread stay visible in project history. Familiars use the same actions, and their **Show sessions in sidebar** setting decides whether their launches appear there. This is independent of navigation: `reveal` defaults to `false`, so a background launch can appear in history without switching the current conversation.

- `models.list` shows available providers, models, settings, and permission modes.
- `sessions.start` creates a session in the current project with a prompt. `reveal: true` opens its tab; `placement: "right"` or `"down"` splits the calling session's pane; `besideSessionId` targets another visible pane, and the returned session ID can be reused to build nested layouts. `draft: true` saves the prompt unsent. It accepts a provider, model, effort and other model settings, permission mode, and a checkout: the current one, a new worktree, or an existing `worktreeCwd` from `worktrees.list`. Omit `runtimeMode` to inherit the caller's permission mode.
- `sessions.list` shows project sessions. `sessions.read` returns up to three recent user/assistant exchanges, with a cursor for older ones and a per-message character cap. `sessions.send` submits a follow-up to an idle session; `sessions.draft` saves an unsent message for review.
- `folders.list` / `folders.move` organize sessions in sidebar folders, including a new folder.
- `notes.list` returns titles and short previews and accepts `limit` and `offset`; `notes.read` returns one full note by ID. `notes.write` creates a note linked to the calling session or edits an existing one's title, body, and tags; reuse `--request-id` on retries to avoid duplicates.
- `worktrees.list` / `worktrees.create` list project worktrees and create a checkout on a new or existing local branch.
- `confluence.search` / `confluence.list` / `confluence.read` read Confluence through the connected Atlassian account.
- `board.list` shows the project's Task Board cards; `board.create` adds a Backlog card with a title, Markdown description and acceptance criteria. A session files cards only in its own project, a Familiar only in its projects. Reuse `--request-id` on retries; it returns the same card instead of a second one.

Retry an uncertain mutation with the same request ID and identical input. Unknown fields and invalid options return errors instead of being ignored.

Asking an agent with app access to "add this to the board" is enough: the app-access instructions and the Familiar rules tell it to write the card from the conversation and follow the template in the `board.create` entry of `app --help` (Overview, Goals, Scope, Out of scope, Technical notes, `AC-n` criteria, all in English). It creates the card at once when the user says to create it now, and otherwise confirms the title and scope first; that rule lives in the instructions, not in the CLI. The built-in `/create-board-task` skill does the same on demand and skips the confirmation. Providers with their own command catalog (Pi, omp, Devin) do not list the skill, but still get the instructions and the help.

Familiars always have this CLI in their own conversation, plus Familiar-only actions: `soul.read` / `soul.update`, `memory.read` / `memory.search` / `memory.add` / `memory.replace` / `memory.remove`, `habits.list` / `habits.add` / `habits.update` / `habits.run` / `habits.remove`, and `chat.card` for PR, session, choice, and habit-suggestion cards. Habit runs and other sessions cannot change a Familiar's soul.

Orchestration workers keep their scoped `control` workflow and do not receive this app access.

### Knowledge limits

Open **Knowledge**, below Notes in the project navigation, and choose a vault folder or enter its path. One vault is active at a time and its connection is remembered.

- The graph shows at most 1,500 notes and 12,000 edges; displayed counts identify bounded views. **Neighborhood** focuses on one note's links.
- Save explicitly with the button or `Cmd/Ctrl+S`. Unsaved drafts stay in memory across navigation; save before quitting.
- External changes are reconciled on refresh, on window focus, and every 30 seconds while Knowledge is visible. Dirty drafts are kept and conflicts block saving until the current revision is loaded. Revision checks reduce concurrent-write risk but cannot lock out another application.
- **Add to agent context** re-reads the saved note and attaches vault name, relative path, and revision. Nothing is submitted automatically. Context is capped at 128 KiB of UTF-8 per note — a payload bound, not a guarantee that every provider's token budget fits it.
- Indexing covers wikilinks, relative Markdown links, aliases, tags, and heading/block references (which currently open the containing note). Canvas editing, Dataview, plugin execution, and autonomous agent vault search/write are out of scope.
- Hidden files and symlinks are excluded. Scans stop at 50,000 entries, 128 MiB of Markdown, or 30 seconds and report incomplete results. Notes are limited to 2 MiB and image previews to 20 MiB. Disconnecting removes connection and image-cache data and can discard drafts after confirmation; it never deletes vault files.

### Remote sessions (experimental)

Run agents on an always-on Windows, Linux, or macOS machine through MOLFAR Host and connect from the desktop over SSH. Each stable release carries Host archives for macOS, Linux, and Windows (x64 and arm64) with checksums, and SSH setup installs the one from the stable release that matches your app version. Setup, management commands, and current limitations: [docs/remote-access.md](docs/remote-access.md).

## Development

| Script               | Description                                                                                             |
| -------------------- | ------------------------------------------------------------------------------------------------------- |
| `npm run dev`        | Development build with a separate database                                                              |
| `npm run build`      | Optimized app build                                                                                     |
| `npm test`           | `molfar-core` and `molfar-gpui` tests                                                                   |
| `npm run test:dev`   | Node tests for the dev, build, packaging and release scripts                                            |
| `npm run check`      | App gate: script tests, fmt, clippy `-D warnings`, cargo tests                                          |
| `npm run check:repo` | Repository gate: lint, branding and stack guards, Vitest, host build, root Rust checks (needs `npm ci`) |
| `npm run host:build` | Build the experimental remote host                                                                      |
| `npm run test:host`  | Vitest for the remote host                                                                              |

The former `native:*` script names still work as aliases. A versioned pre-push hook runs the Node part of the repository checks; enable it once per clone with `git config core.hooksPath .githooks`.

Small, focused pull requests are welcome; larger changes are worth an issue first — see [CONTRIBUTING.md](CONTRIBUTING.md) and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md). Use Conventional Commits and run `npm run check` before opening a PR against `main`. Changes that belong in MonoCode itself should go to [MonoCode](https://github.com/hardbeat920/monocode). Releases and the upstream sync are described in [docs/releasing.md](docs/releasing.md).

## Direction

The direction is to tighten the feedback loop between **agents, code, knowledge, tickets, and operational signals** while continuously hardening the runtime.

> **One engineering workspace instead of a collection of disconnected CLIs, agent windows, dashboards, and tabs.**

## License and attribution

MOLFAR is released under the [MIT License](LICENSE).

- MOLFAR: © 2026 Erik K. (deluminor)
- Derived from [MonoCode](https://github.com/hardbeat920/monocode) (MIT); the original copyright and permission notice are kept in [LICENSE](LICENSE)
- Third-party code and dependencies keep their own licenses; see [NOTICE](NOTICE). App packages ship `LICENSE`, `NOTICE` and the license texts of the bundled GPUI, Mermaid, icon and editor sources; host packages ship the notices of their bundled npm packages

MOLFAR is not affiliated with or endorsed by the MonoCode project. Provider names and logos are trademarks of their owners — see [NOTICE](NOTICE). MOLFAR is not affiliated with, endorsed by, or sponsored by those providers.
