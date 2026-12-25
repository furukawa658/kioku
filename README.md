<p align="center"><img src="vscode-extension/media/brain.png" alt="Fixstash icon" width="128"></p>

# Fixstash: AI Error Memory & Quick Fix

**For AI agents and developers who do not want to solve the same terminal failure twice.**

Fixstash turns successful terminal recovery into Markdown lessons. VS Code users can inspect each lesson, while Quick Fix and the bundled MCP server make the same evidence available to AI agents.

The Marketplace extension ID remains `ShunsukeF.kioku-search` so existing installations receive updates in place. Commands, settings, MCP registration, and the `.kioku/` storage directory keep their existing identifiers.

**Native Rust core** | **Local Markdown storage** | **Quick Fix recall** | **Bundled MCP server**

[Install from VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.kioku-search) | [Repository](https://github.com/furukawa658/kioku) | [Issues](https://github.com/furukawa658/kioku/issues)

![Fixstash captures a successful fix and recalls it on the next failure](vscode-extension/media/kioku-demo.gif)

## Quick start

```text
ext install ShunsukeF.kioku-search
```

1. Open a trusted workspace and run a command through VS Code Shell Integration.
2. Fix the failure, then run the same command successfully within 30 minutes.
3. Review the generated Markdown in `.kioku/lessons/`.
4. On a matching failure, use Quick Fix, terminal hints, or the MCP tools to recall the lesson.

Git history is not imported during activation. Use `Fixstash: Seed Lessons from Git History` to import recent documented fix commits explicitly. Fixstash excludes `.kioku/`, editor settings, generated output, and commits whose changed-file set is too large to produce a focused lesson.

## Main features

- **Actionable recovery memory**: captures the failed command, successful retry, bounded evidence, and changed files, then skips generic "inspect and retry" lessons.
- **Human-reviewable Markdown**: stores lessons under `.kioku/lessons/` for review, editing, archiving, and Git commit.
- **Agent recall**: exposes `search_lessons`, `match_context`, `save_lesson`, and `invalidate_lesson` through MCP. The server instructs agents to match context before editing or retrying and to save only verified, specific fixes. Agents should provide a stable `source`; repeated saves with that source are idempotent across project and user stores and return the existing scope.
- **Noise control**: suppresses legacy boilerplate from recall results, deduplicates recurring terminal failures by command and error, and excludes low-signal Git changes during seeding.
- **Local ranking**: uses BM25 and CJK bigram matching for English and Japanese lesson text.

## Commands and settings

| Item | Purpose |
| --- | --- |
| `kioku.copyMcpConfiguration` | Copy the active local MCP server configuration. |
| `kioku.openLessonFile` | Open a selected lesson. |
| `kioku.applyLessonInChat` | Send the selected lesson and diagnostic context to Copilot Chat. |
| `kioku.seedLessonsFromGit` | Import recent fix commits only when explicitly invoked. |
| `kioku.language` | Select `auto`, `en`, `ja`, `zh`, or `es` notification language. |
| `kioku.notificationTimeout` | Set notification timeout; `5000` by default and `0` to keep it open. |
| `kioku.terminalAutoCapture` | Enable automatic terminal recovery capture; `true` by default. |
| `kioku.terminalCaptureSummarization` | Use `off` for deterministic local extraction or `copilot` for optional Copilot summarization. |

## Storage and privacy

- Project lessons: `<workspace>/.kioku/lessons/`
- User lessons: `%USERPROFILE%\.kioku\lessons` on Windows or `~/.kioku/lessons` on macOS and Linux
- Markdown is the source of truth; `.kioku/.cache/` is derived and ignored from Git.
- With `kioku.terminalCaptureSummarization: "off"`, extraction, search, storage, indexing, and MCP execution remain in the local extension and Rust core.
- `copilot` summarization sends the failed and successful commands, one safe error line, changed file names, and bounded Rust-generated evidence to the selected model.
- Secret detection is best effort. Do not place credentials, private customer data, or other secrets in commands or manually written lessons.

## Example lesson

```markdown
---
id: 01JEXAMPLE123
scope: project
status: active
outcome: failure
concepts:
  - lesson
triggers:
  - cargo test
files:
  - src/main.rs
created_at: 2026-12-01T12:30:00Z
updated_at: 2026-12-01T12:30:00Z
superseded_by: null
invalidation_reason: null
source: terminal:example
---

# cargo test recovered after failure

## Cause (原因)
`cargo test` failed because `src/main.rs` called a renamed module after the resolver update.

## Lesson (教訓)
Update the module path in `src/main.rs` before rerunning `cargo test`; changing only the dependency version does not resolve the renamed export.

## Evidence (根拠)
- Failed command: `cargo test` (exit 101)
- Resolved command: `cargo test` (exit 0)
- Modified file: `src/main.rs`
```

## Requirements

- VS Code 1.102 or later
- VS Code Shell Integration for automatic terminal capture
- A trusted workspace
- A packaged native core for Windows x64, macOS x64 or arm64, or Linux x64 or arm64

Fixstash is a workspace extension and does not support VS Code Web. Automatic capture only observes supported VS Code Shell Integration events; manual MCP operations remain available for other workflows.

## Build and verify

```powershell
cargo test --manifest-path rust/Cargo.toml --locked --workspace --all-targets
cargo build --manifest-path rust/Cargo.toml --release --locked --package kioku-core
npm --prefix vscode-extension run build
npm --prefix vscode-extension run check
npm --prefix vscode-extension test
```

## License and attribution

Fixstash is distributed under [Apache-2.0](LICENSE). [NOTICE](NOTICE) records retained attribution to the Apache-2.0 Claude-Mem project and Alex Newman. The runtime, configuration, packaging, and build workflows are a separate Rust-native implementation.

For questions and bug reports, use [GitHub Issues](https://github.com/furukawa658/kioku/issues).

## Feedback and support

- [Rate or review Fixstash](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.kioku-search&ssr=false#review-details)
- [Report a problem](https://github.com/furukawa658/kioku/issues)
- [Star the repository](https://github.com/furukawa658/kioku)
