# Contributing

MOLFAR is early and I’m the only maintainer, so small and focused lands much faster than large and ambitious. Past that, the door is open - bug reports and fixes are genuinely welcome.

Please don’t open PRs that add a new provider right now. The existing harnesses still need to agree on a few patterns, and a new adapter would copy whatever is there today. See [New providers](#new-providers).

## Get it running

You need Node.js 22+, a current stable Rust toolchain, and at least one provider CLI installed and logged in. See [Install a provider](README.md#install-a-provider) for installation and login instructions.

macOS, Linux, and Windows are supported targets; macOS gets the most testing. See [Build from source](README.md#build-from-source) for platform prerequisites.

```bash
npm run dev
```

The app needs no `npm install`. One provider is enough. MOLFAR probes for each CLI at startup and disables the ones it can’t find, so a missing Codex doesn’t stop you from working on anything else.

## Where things live

- `crates/molfar-core/` - the domain: sessions, provider adapters, the session store, task board, connectors, Familiars, secrets and app access. It has no UI dependency.
- `crates/molfar-gpui/` - the GPUI app and the Cargo workspace (`Cargo.toml`, `Cargo.lock`) for both crates: shell, panes, composer, Board, Inbox, Knowledge and settings
- `host/` - the experimental remote host (Node) for always-on agent machines
- `mobile/` - the phone companion (Expo)
- `scripts/` - development, build, packaging and release scripts, and the repository checks under `scripts/checks/`
- `vendor/` - patched GPUI and portable-pty sources

`crates/molfar-core/src/provider.rs` and `crates/molfar-core/src/provider/` are the most useful place to start if you want to fix something real. They turn each CLI’s output into MOLFAR’s own session events, and most of that translation has unit tests beside it, so you can fix a Codex parsing bug with only Claude Code installed. That’s for the providers we already ship - please don’t add a new one yet.

The [app guide](docs/README.md) and [architecture](docs/migration.md) describe the crate boundaries and renderer patches.

## Before you push

```bash
npm run check
```

That runs the app checks: the script tests, `cargo fmt`, `cargo clippy -D warnings` and the `molfar-core` and `molfar-gpui` tests.

`npm run check:repo` covers the rest of what CI runs: lint, the branding and desktop-stack guards, Vitest, the host build and the root Rust workspace. It needs `npm ci` first. With both green locally, CI should be green on GitHub.

## New providers

I’m pausing new harnesses until the current ones share the same patterns - session lifecycle, catalog probes, usage, approvals, and how slash commands and skills are wired. A PR that adds another provider will be closed for now, even if the work is good. Fixes, tests, and protocol bugs on Claude, Codex, Cursor, Grok, OpenCode, Antigravity, Pi, omp, fx, Hermes Agent, and Devin are still the best kind of contribution.

When the pause lifts, this section goes away.

## Pull requests

Keep a PR to one thing, and say what changed and why. The [PR template](.github/pull_request_template.md) covers the rest. If it changes the UI, a before/after screenshot helps a lot.

For anything that moves product direction - a new surface, new provider behavior, a refactor that changes the shape of the app - open an issue first. That’s not gatekeeping, I’d just rather you hear “I’m already halfway through that” before you write it than after. New providers are the exception: don’t send the adapter, even from an issue, until the pause above is gone.

I might close a PR, ask you to shrink it, or end up implementing the idea differently. That’s a call about scope and timing, not about you or the quality of your work.

Be kind: [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md). Security reports: [SECURITY.md](SECURITY.md).
