# Architecture overview

MOLFAR is one native desktop process built from two crates in the
`crates/molfar-gpui/` workspace. `molfar-core` owns the domain, storage and
provider adapters and has no UI dependency. `molfar-gpui` owns windows, panes and
rendering. Crate boundaries and renderer patches: [architecture](../migration.md).
The Task Board has its own [layer map](task-board.md).

## System

```mermaid
flowchart LR
  user([User])
  phone([Phone / iPad<br/>BitChain Molfar])

  subgraph app[MOLFAR desktop process]
    gpui["molfar-gpui<br/>shell · panes · composer · Board"]
    companion["Companion gateway<br/>pairing · RPC"]
    core["molfar-core<br/>sessions · Familiars · Board · Inbox"]
    harness["Provider adapters<br/>molfar-core/src/provider"]
    access["App access<br/>/operator · external MCP"]
    store[("Session store<br/>com.molfar.desktop/molfar.db")]
  end

  providers([Provider CLIs<br/>Claude · Codex · Cursor…])
  atlassian([Atlassian Cloud<br/>Jira · Confluence])
  host([Remote host<br/>host/ over SSH])

  user --> gpui
  phone -- Tailscale --> companion
  companion --> core
  gpui --> core
  core --> harness --> providers
  core --> access
  core --> store
  core -- credentials --> atlassian
  core -- remote sessions --> host
```

The Companion gateway listens on loopback behind `tailscale serve` by default, or
on the tailnet address, and runs the same owner actions as the desktop UI.
Provider credentials stay with each CLI. Atlassian credentials live in the
platform keychain or secret store; other connector tokens are files in the app's
data folder.

## Confluence read path

```mermaid
sequenceDiagram
  actor User
  participant Docs as Inbox Docs<br/>molfar-gpui/src/confluence
  participant Core as molfar-core<br/>confluence
  participant API as Confluence API

  User->>Docs: open Docs
  Docs->>Core: list spaces (background)
  Core->>API: GET spaces
  API-->>Core: space list
  Core-->>Docs: spaces
  User->>Docs: expand folder or page
  Docs->>Core: children
  Core->>API: direct children
  API-->>Core: nodes
  Core-->>Docs: tree nodes
  User->>Docs: open page
  Docs->>Core: read page
  Core->>API: GET page body
  API-->>Core: ADF or storage format
  Core-->>Docs: page document, with a notice for unsupported macros
```

These diagrams are hand-maintained Mermaid sources. The interactive diagrams of
the legacy desktop app were removed with it.
