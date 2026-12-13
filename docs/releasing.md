# Releasing MOLFAR

MOLFAR ships stable releases and prereleases of the GPUI app from the `main` branch of `deluminor/molfar` through the **MOLFAR Native Packages** workflow. Upstream MonoCode releases are not used for anything.

## Versions

Stable releases use `X.Y.Z` versions and `vX.Y.Z` tags. The version must equal the `[workspace.package]` version in `crates/molfar-gpui/Cargo.toml` and the `package.json` version; the workflow refuses a stable run when they differ. Stable releases become Latest.

Previews use `X.Y.Z-preview.N` versions and `native-vX.Y.Z-preview.N` tags. The preview version enters the binary through `MOLFAR_NATIVE_VERSION`; it does not change `package.json` or the Cargo manifests. Previews are GitHub prereleases and never become Latest.

Windows file versions are `X.Y.Z.N` for previews and `X.Y.Z.0` for stable releases, so a preview sorts above the stable release of the same `X.Y.Z`; nothing compares them.

Every run builds the six remote host packages. Stable runs check each archive against its `.sha256` file and attach the archives and checksum files; SSH setup downloads `molfar-host-<os>-<arch>` from the `vX.Y.Z` release that matches the crate version and checks that the host reports the same version. Previews neither require nor attach the host packages, so a failing host build does not block one.

## Cut a preview

1. Merge reviewed work into `main` after the app, repository and package CI pass.
2. Update `docs/preview-release-notes.md` for the intended preview, review
   [known limitations](parity.md) and choose a new preview version. User-facing
   changes also go under `## [Unreleased]` in `CHANGELOG.md`.
3. Run **MOLFAR Native Packages** from `main` with that version and `publish=false`.
   Relevant PRs also build a validation version. The matrix produces macOS ARM64
   and Intel app archives/DMGs, Windows x64 NSIS, and Linux x64 deb/AppImage/RPM.
   Validation packages carry validation provenance; macOS uses ad-hoc signing.
4. Inspect the eight packages and `SHA256SUMS.txt` in the verified CI artifact.
   Actual installation, launch and upgrades need separate platform acceptance.
5. Before the first public run, configure the `native-release` environment's
   reviewers and main-only branch policy in GitHub. YAML naming an environment does
   not install protections; GitHub creates it unprotected on first use.
6. A later manual run from `main` with `publish=true` rebuilds public packages. The
   publish job waits for the configured environment and all package jobs, then
   creates a draft, uploads the verified package set/checksums and publishes a
   prerelease with `latest=false` and `docs/preview-release-notes.md` as its body. The
   workflow creates its own tag at the run's SHA.

An existing release causes creation to fail; the workflow does not overwrite it.
An existing tag pointing elsewhere also blocks publication. Upload failures
leave a draft for human inspection; do not delete/repoint tags or overwrite a
published release to retry. Checksums verify file integrity, not publisher
identity.

The workflow must reach the default branch before GitHub accepts manual dispatch.
It does not configure repository secrets or install environment protections.

## Stable releases

1. Set the release version in `crates/molfar-gpui/Cargo.toml` (`[workspace.package]`),
   `package.json` and their lock files. Move the `[Unreleased]` notes in
   `CHANGELOG.md` under that version and update `docs/release-notes.md`.
2. Before the first stable run, add in **Settings → Secrets and variables → Actions**:
   - the repository variable `MOLFAR_NATIVE_UPDATER_PUBKEY`, the minisign public key
     that stable builds embed (the base64 text the signer writes to its `.pub` file);
   - the matching private key and its password as repository secrets, under the
     names the workflow's `feed` job reads. They must be repository secrets, not
     `native-release` environment secrets, because dry runs sign the feed too.

   A stable run stops in `prepare` when it does not run from `main` or the variable
   is empty, and in `feed` when the private key is missing.
3. Run **MOLFAR Native Packages** from `main` with `channel=stable`, the version and
   `publish=false`. This dry run builds every package with the stable update
   endpoint and key. The `feed` job signs the six updater packages and writes
   `molfar-native-stable.json`; it runs only first-party actions and the locked
   npm signer, so no unpinned third-party step runs alongside the private key. The
   `feed-verify` job then checks the feed offline with the app's own verifier
   (`crates/molfar-core/examples/verify_native_update.rs`). Inspect the
   `verified-native-packages` and `native-feed` artifacts.
4. Publish only with the owner's go-ahead: run again from `main` with
   `publish=true`. The publish job waits for the `native-release` environment,
   creates a draft `vX.Y.Z` release at the run's SHA, uploads the eight packages,
   the six host archives and their checksum files, `molfar-native-stable.json`
   and `SHA256SUMS.txt` (which also covers the feed), and then publishes it as Latest with
   `docs/release-notes.md` as its body.

Stable builds check
`https://github.com/deluminor/molfar/releases/latest/download/molfar-native-stable.json`,
so the newest stable release serves the feed. Its package URLs point at
`https://github.com/deluminor/molfar/releases/download/vX.Y.Z/`. The feed is never
named `latest.json`: the previous desktop app's updater reads that name from the
latest release, so collection and publication refuse any file called
`latest.json`. Previews are built without an update endpoint or key and don't
update themselves; their users install a stable release by hand.

Stable Mac packages are ad-hoc signed and not notarized, like previews. Windows
and Linux packages carry only the updater's minisign signatures.

## Signing

| What | Key | Where it lives |
| --- | --- | --- |
| macOS app | Apple Developer ID (optional) | Secrets `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_API_KEY`, `APPLE_API_KEY_P8`, `APPLE_API_ISSUER` |
| Stable update feed and packages | minisign updater key | Repository variable `MOLFAR_NATIVE_UPDATER_PUBKEY` (public key); private key and password in the repository secrets that the `feed` job reads |

MOLFAR has no Apple Developer ID. With no `APPLE_*` secret set, public Mac packages
are ad-hoc signed and not notarized, so the first launch needs **Open Anyway**
(see README → Download). Setting all six secrets switches to Developer ID signing
and notarization with no workflow change. Setting only some of them fails the run.
Windows and Linux packages currently have no platform code signature.

**Keep a backup of the minisign updater private key and its password outside GitHub** (a password manager). A stable build only trusts updates signed by the key it was built with, so losing the key strands every installed stable release.

## Syncing from upstream

MOLFAR is a standalone repository, not a GitHub fork, so GitHub's **Sync fork** is unavailable and PRs cannot target MonoCode from here. Syncing is plain git against the `upstream` remote (`hardbeat920/monocode`), which works as long as MonoCode stays public. MonoCode is not mirrored as a branch on this repository — that would inflate the GitHub contributors list with every MonoCode author.

| Ref | Role |
| --- | --- |
| `upstream/main` | Sole MonoCode source; fetch and apply patches only |
| `sync/upstream-YYYYMMDD` | Sync branch and head of the single open pull request |
| `main` | Product and release history; receives upstream changes only through a merged sync PR |

`main` shares **no commits** with MonoCode. Its history starts from a single commit containing the MonoCode-derived codebase as of the reset, so the repository's contributors are MOLFAR's own. MonoCode's authors and full history live in the MonoCode repository; MOLFAR's history before the reset is kept in the private [`molfar-archive`](https://github.com/deluminor/molfar-archive) repository (not mirrored here — a branch with that history would inflate GitHub's contributors list). Because the histories are unrelated, upstream changes are applied as **patches**, never merged: `git merge upstream/main` (with or without `--allow-unrelated-histories`) would bring every MonoCode author back into `main`. CI rejects any change whose history reaches MonoCode's `main`.

`.github/upstream-sync.json` records the last MonoCode commit whose changes are in that branch. `node scripts/upstream/apply.mjs` applies the diff from that commit to `upstream/main` to the working tree and index one path at a time, as three-way patches, and advances the recorded commit. It does not commit, and exits with `2` if conflicts are left in the working tree, `3` if MonoCode rewrote its history, or `4` if some changes became pending ports (below).

Before applying, the changes are translated through MOLFAR's renames (`scripts/upstream/rename-map.mjs`, currently Monos → Familiars): upstream paths follow MOLFAR's renamed files and directories, relative imports are rewritten to match, and each identifier or word containing a renamed term takes the spelling MOLFAR uses — first in the target file, then across the tree — so names MOLFAR deliberately kept (persisted keys such as `mono_id`, `font-mono`) stay as they are. Identifiers MOLFAR has never seen take the renamed spelling. MOLFAR-owned and license files apply verbatim. `apply.mjs` lists every remapped path under `remapped`. When MOLFAR renames another upstream concept, add a rule to `RENAMES`.

MOLFAR restructures code that came from MonoCode (split modules, kebab-case file names, a workspace store), so the same file often lives elsewhere in MOLFAR. `.github/upstream-moves.json` records every move relative to `refactorBase`, the commit before the restructuring:

| Section | Meaning | What `apply.mjs` does with an upstream change to the path |
| --- | --- | --- |
| `renames` | old path → new path | applies it to the new path |
| `splits` | old path → `targets` + `notes` | writes a pending port |
| `extractions` | old path (still present) → declarations moved elsewhere | applies it; lists the moves under `extracted` so the agent checks them |
| `removed` | old path → reason | writes a pending port |
| (no entry, path missing) | | writes a pending port |

Pending ports land in `.upstream-pending/<from>..<to>/` (ignored by git) with a `manifest.json`; the sync agent ports each into the new modules, or lists it under **Needs human** in the sync PR. Any change that moves or removes a MonoCode-derived path updates the map in the same commit: run `node scripts/upstream/moves.mjs` to add detected renames, describe splits and removals by hand, and `node scripts/upstream/moves.mjs --check` verifies that the map covers the tree.

The canonical [upstream sync instructions](automations/upstream-sync.md) govern
this job. All app, host and mobile patches flow through one open sync pull
request into `main`. The human reviews and merges it.

Every sync, including one that applies cleanly, also:

- renames MonoCode identifiers that upstream code brings in to MOLFAR's: `monocode.*` storage keys and `monocode:*` events become `molfar.*` / `molfar:*`, and the same goes for component names and user-facing text. Upstream issue links keep their MonoCode names;
- adds the incoming user-visible changes under `## [Unreleased]` in `CHANGELOG.md`, citing upstream PRs as `MonoCode #NNN`. These notes are the only place the release sees upstream changes;
- runs `npm run check` and `npm run check:repo` (plus the host tests when the sync touches them), and lists user-visible default changes under **Breaking / attention** in the notes.

By hand:

```bash
git remote add upstream https://github.com/hardbeat920/monocode.git   # once per clone
gh repo set-default deluminor/molfar                                    # once per clone
git fetch upstream main
git fetch origin main
git switch -c sync/upstream-$(date +%Y%m%d) origin/main
node scripts/upstream/apply.mjs                                        # applies the patch, updates .github/upstream-sync.json
# follow the canonical sync instructions, then open a pull request into main
```

These parts are MOLFAR-owned; keep ours when porting upstream changes:

- `.github/workflows/native-release.yml`, `scripts/native-release.mjs`, `scripts/native-release/`
- the release download base in `crates/molfar-core/src/remote/ssh.rs`, `crates/molfar-core/src/remote/remote_bootstrap.{sh,ps1}`
- host names in `host/` (`~/.molfar-host`, `molfar-host`, `com.molfar.host`, `MOLFAR Host-<SID>`)
- version numbers and `CHANGELOG.md`
- `mobile/assets/` artwork (rendered from `docs/brand/` by `mobile/scripts/generate-brand-assets.mjs`) and the Expo account fields in `mobile/app.json` (`owner`, `extra.eas`, `updates`): never take MonoCode's
- phone pairing maps router ports only when the user turns it on (`crates/molfar-core/src/mobile/router.rs`, off by default); upstream's UPnP/NAT-PMP code and its `igd-next`/`natpmp`/`attohttpc` crates stay out (see [`companion.md`](companion.md#phone-pairing-vs-companion))

License notices are the exception. Keep MOLFAR's additions, but always port upstream changes to them: a new or changed copyright line in `LICENSE`, `NOTICE` content, `LICENSE*`/`NOTICE*` files under `vendor/` or anywhere else, and copyright or SPDX headers in source files. MIT requires every copy to carry these notices, so dropping an upstream change here is a license violation, not just a style choice.

Every build ships the notices: app packages include `LICENSE`, `NOTICE`, `docs/LICENSE-GPUI-APACHE`, `docs/LICENSE-MERMAID-MIT` and the icon, theme and editor asset licenses (`scripts/package-native-support.mjs`, `scripts/bundle-native-macos.sh`); the host packages include `MOLFAR-LICENSE`, `MOLFAR-NOTICE`, Node's `LICENSE`, and `THIRD-PARTY-NOTICES.md` for the npm packages bundled into `host.mjs` (written by `host/build.mjs` from the esbuild metafile). Code copied into MOLFAR's own source keeps its full notice in `NOTICE` too. Crates and packages that ship no license file of their own borrow one from a sibling in the same repository (for example `alloc-stdlib` from `alloc-no-stdlib`). App packages do not yet carry a generated notice file for every linked Rust crate.
