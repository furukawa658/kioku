[![VS Code Marketplace](https://img.shields.io/badge/Fixstash-VS%20Code%20Marketplace-007ACC.png?logo=visualstudiocode&logoColor=white)](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.kioku-search) [![Install in VS Code](https://img.shields.io/badge/Install-VS%20Code-007ACC.png?logo=visualstudiocode&logoColor=white)](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.kioku-search) [![License](https://img.shields.io/badge/License-Apache%202.0-blue.png)](https://github.com/furukawa658/kioku/blob/main/LICENSE)

![Fixstash automatically captures a successful fix and recalls it on the next failure](https://raw.githubusercontent.com/furukawa658/kioku/main/vscode-extension/media/kioku-demo.gif)

*Fixstash captures a successful recovery and recalls the lesson when the same error appears again.*

# Fixstash: AI Error Memory & Quick Fix

**For AI agents and developers who do not want to solve the same terminal failure twice.**

Fixstash turns successful terminal recovery into Markdown lessons. VS Code users can inspect each lesson, while Quick Fix and the bundled MCP server make the same evidence available to AI agents.

**Native Rust core** | **Local Markdown storage** | **Quick Fix recall** | **Bundled MCP server**

The Marketplace extension ID remains `ShunsukeF.kioku-search` so existing installations receive updates in place. Settings, commands, MCP registration, and the `.kioku/` storage directory also keep their existing identifiers.

[VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.kioku-search) | [Repository](https://github.com/furukawa658/kioku) | [Issues](https://github.com/furukawa658/kioku/issues)

## Quick start

1. Install Fixstash from VS Code Quick Open (`Ctrl+P` or `Cmd+P`):

   ```text
   ext install ShunsukeF.kioku-search
   ```

2. Open a trusted workspace and run a command through VS Code Shell Integration.
3. Fix the failure, then run the same command successfully within 30 minutes.
4. Review the generated Markdown in `.kioku/lessons/`. On a later matching failure, use Quick Fix, terminal hints, or the MCP tools to recall it.

Git history is not imported during activation. Run `Fixstash: Seed Lessons from Git History` when you explicitly want documented recent fixes. The seeder excludes `.kioku/`, editor settings, generated output, and oversized changed-file sets.

## Main features

- **Actionable recovery memory**: captures the failed command, successful retry, bounded evidence, and changed files, then skips generic "inspect and retry" lessons.
- **Human-reviewable Markdown**: stores each lesson under `.kioku/lessons/` so it can be reviewed, edited, archived, and committed.
- **Agent recall**: exposes `search_lessons`, `match_context`, `save_lesson`, and `invalidate_lesson` through the bundled MCP server. Agents are instructed to match context before editing or retrying and to save only verified, specific fixes. Stable `source` values make repeated saves idempotent across project and user stores and return the existing scope.
- **Noise control**: suppresses legacy boilerplate from recall, deduplicates recurring terminal failures by command and error, and filters low-signal Git seed input.
- **Local ranking**: uses BM25 and CJK bigram matching for English and Japanese lesson text without an external search service.

## Commands

| Command | Title | Result |
| --- | --- | --- |
| `kioku.copyMcpConfiguration` | Fixstash: Copy MCP Configuration | Copies the active local MCP server configuration to the clipboard. |
| `kioku.openLessonFile` | Fixstash: Open Lesson Markdown | Opens a selected lesson from Quick Fix or the sidebar. |
| `kioku.applyLessonInChat` | Fixstash: Apply Lesson in Chat | Opens Copilot Chat with the selected lesson and diagnostic context. |
| `kioku.seedLessonsFromGit` | Fixstash: Seed Lessons from Git History | Creates lessons from recent fix commits only when invoked. |

## Settings

| Setting | Type | Default | Scope | Behavior |
| --- | --- | --- | --- | --- |
| `kioku.language` | `"auto" \| "en" \| "ja" \| "zh" \| "es"` | `"auto"` | Application | Selects the notification language. `auto` follows the VS Code display language. |
| `kioku.notificationTimeout` | `number` | `5000` | Application | Hides Fixstash notifications after this many milliseconds. Use `0` to keep them open. |
| `kioku.terminalAutoCapture` | `boolean` | `true` | Application | Captures a failed terminal command and a successful retry of the same command. |
| `kioku.terminalCaptureSummarization` | `"off" \| "copilot"` | `"off"` | Application | Uses deterministic local extraction by default, or optionally requests Copilot summarization. |

Minimal configuration for deterministic local extraction:

```json
{
  "kioku.terminalAutoCapture": true,
  "kioku.terminalCaptureSummarization": "off"
}
```

## Storage and privacy

- Project lessons: `<workspace>/.kioku/lessons/`
- User lessons: `%USERPROFILE%\.kioku\lessons` on Windows or `~/.kioku/lessons` on macOS and Linux
- Markdown is the source of truth. `.kioku/.cache/` is derived and ignored from Git.
- With `kioku.terminalCaptureSummarization: "off"`, extraction, search, indexing, storage, and MCP execution stay in the local extension and Rust core.
- `copilot` summarization sends the failed and successful commands, one safe error line, changed file names, and bounded Rust-generated evidence to the selected Copilot model.
- `Apply Lesson in Chat` and `Ask Copilot` send the selected lesson or diagnostic context only after the user invokes that action.
- Secret detection is best effort. Do not put credentials, private customer data, or other secrets in commands or manually written lessons.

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

## Requirements and limits

- VS Code 1.102 or later
- VS Code Shell Integration for automatic terminal capture
- A trusted workspace. Fixstash declares that it does not support untrusted workspaces.
- A packaged native core for Windows x64, macOS x64 or arm64, or Linux x64 or arm64

Fixstash is a workspace extension and does not support VS Code Web. Automatic capture observes only commands emitted through supported VS Code Shell Integration events. Manual MCP operations remain available outside captured terminal workflows.

## Build and verify

```powershell
cargo test --manifest-path rust/Cargo.toml --locked --workspace --all-targets
cargo build --manifest-path rust/Cargo.toml --release --locked --package kioku-core
npm --prefix vscode-extension run build
npm --prefix vscode-extension run check
npm --prefix vscode-extension test
```

## License and attribution

The extension package is distributed under [Apache-2.0](https://github.com/furukawa658/kioku/blob/main/LICENSE). [NOTICE](https://github.com/furukawa658/kioku/blob/main/NOTICE) records retained attribution to the Apache-2.0 Claude-Mem project and Alex Newman. Fixstash's runtime, configuration, packaging, and build workflows are a separate Rust-native implementation.

For questions and bug reports, use [GitHub Issues](https://github.com/furukawa658/kioku/issues).

## Feedback and support

- [Rate or review Fixstash](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.kioku-search&ssr=false#review-details)
- [Report a problem](https://github.com/furukawa658/kioku/issues)
- [Star the repository](https://github.com/furukawa658/kioku)
