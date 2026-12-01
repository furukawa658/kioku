<p align="center"><img src="vscode-extension/media/brain.png" alt="Kioku icon" width="128"></p>

# Kioku - Zero-Setup Error Memory for VS Code and AI Agents

**Stop fixing the same build error twice.**

Kioku watches VS Code terminal failures, captures how a failing command was fixed, and recalls that lesson the next time a related error appears. Lessons are readable local Markdown, so developers can review, edit, and commit them to share the team's hard-won fixes.

**Native Rust core** | **No worker setup** | **No database** | **100% local** | **Built-in MCP**

[Install from VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.kioku-search) | [Report an issue](https://github.com/furukawa658/kioku/issues)

![Kioku automatically captures a successful fix and recalls it on the next failure](vscode-extension/media/kioku-demo.gif)

## Install in 30 seconds

Open VS Code Quick Open (`Ctrl+P` or `Cmd+P`), paste the command below, and press Enter:

```text
ext install ShunsukeF.kioku-search
```

Open a trusted workspace, then let Kioku observe a normal failure-to-success cycle:

1. Run a build or test command and fix the failure.
2. Rerun the same command until it succeeds.
3. Kioku saves the failure, successful command, changed files, and bounded Git evidence as Markdown under `.kioku/lessons/`.
4. The next matching error can surface the lesson through Quick Fix, terminal hints, or Copilot MCP.

## Why Kioku

- **Prevents repeated debugging loops.** A previous successful fix is available when the same error signature returns.
- **Zero runtime ceremony.** One native Rust core replaces separate workers, ports, model downloads, and database services.
- **Memory your team can read.** Lessons remain plain Markdown in `.kioku/lessons/` and can be committed to Git.
- **Built for coding agents.** Native MCP tools expose `search_lessons`, `match_context`, `save_lesson`, and `invalidate_lesson`.
- **English and Japanese search.** Local BM25 and CJK bigram matching work without an external search service.
- **Private by default.** Kioku has no cloud sync or telemetry, and likely secret-bearing commands are excluded from capture.

## What a lesson looks like

```markdown
---
command: cargo test --workspace
error_signature: "error[E0382]: borrow of moved value: `config`"
resolved_at: 2026-12-01T12:30:00Z
---

# Fix: Borrow of moved value `config`

## Root Cause
`config` was moved into the worker closure before the metrics logger read it.

## Resolution
- Clone `config.endpoint` before moving `config` into the closure.
- Git evidence: `src/main.rs`
```

## Storage and privacy

```text
<workspace>/.kioku/   # team-shareable project lessons
~/.kioku/             # personal lessons
```

Markdown is the source of truth; the local cache is derived state. Automatic capture can be disabled with `kioku.terminalAutoCapture`. Do not store credentials, private customer data, or other secrets in lessons.

## Native architecture

The VS Code extension handles Shell Integration events, notifications, Quick Fix, the sidebar, and MCP registration. Rust handles command analysis, secret detection, Git evidence, lesson generation, bilingual search, indexing, storage, invalidation, and MCP stdio.

## Build and verify

```powershell
cargo test --manifest-path rust/Cargo.toml --locked --workspace --all-targets
cargo build --manifest-path rust/Cargo.toml --release --locked --package kioku-core
npm --prefix vscode-extension run build
npm --prefix vscode-extension run check
npm --prefix vscode-extension test
```

## Requirements

- VS Code 1.102 or later
- Windows x64, macOS x64 or arm64, or Linux x64 or arm64
- A trusted workspace for terminal capture

## License

Kioku is licensed under Apache-2.0. Required attribution is recorded in `NOTICE`.
