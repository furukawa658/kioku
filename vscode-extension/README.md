<p align="center"><img src="media/brain.png" alt="Kioku icon" width="128"></p>

# Kioku - Zero-Setup Error Memory for VS Code and AI Agents

**Stop fixing the same build error twice.**

Kioku watches VS Code terminal failures, captures how a failing command was fixed, and recalls that lesson the next time a related error appears. Lessons are readable local Markdown, so developers can review, edit, and commit them to share the team's hard-won fixes.

**Native Rust core** | **No worker setup** | **No database** | **100% local** | **Built-in MCP**

[VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.kioku-search) | [GitHub repository](https://github.com/furukawa658/kioku)

![Kioku automatically captures a successful fix and recalls it on the next failure](media/kioku-demo.gif)

## Install in 30 seconds

```text
ext install ShunsukeF.kioku-search
```

1. Open a trusted workspace and run a build or test command.
2. Fix the failure and rerun the command successfully.
3. Kioku saves a Markdown lesson under `.kioku/lessons/`.
4. The next matching error surfaces the lesson through Quick Fix, terminal hints, or Copilot MCP.

## Why Kioku

- **Prevents repeated debugging loops.** Recall a previous successful fix from the same failure signature.
- **Zero runtime ceremony.** One native Rust core replaces separate workers, ports, model downloads, and databases.
- **Memory your team can read.** Commit `.kioku/lessons/` to Git instead of locking lessons in a proprietary database.
- **Built for coding agents.** Native MCP tools expose `search_lessons`, `match_context`, `save_lesson`, and `invalidate_lesson`.
- **English and Japanese search.** Local BM25 and CJK bigram matching work without an external search service.
- **Private by default.** No cloud sync or telemetry; likely secret-bearing commands are excluded from capture.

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

- Project memory: `<workspace>/.kioku/`
- User memory: `%USERPROFILE%\.kioku` or `~/.kioku/`
- Markdown is the source of truth; the local cache is derived state.
- Automatic capture can be disabled with `kioku.terminalAutoCapture`.
- Do not store credentials, private customer data, or other secrets in lessons.

## Build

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

Kioku is distributed under Apache-2.0. Required attribution is recorded in the repository `NOTICE`.
