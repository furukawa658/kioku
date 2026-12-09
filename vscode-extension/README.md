[![VS Code Marketplace](https://vsmarketplacebadges.dev/version/ShunsukeF.kioku-search.svg)](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.kioku-search) [![Install in VS Code](https://img.shields.io/badge/Install-VS%20Code-007ACC?logo=visualstudiocode&logoColor=white)](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.kioku-search) [![License](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](https://github.com/furukawa658/kioku/blob/main/LICENSE)

![Kioku automatically captures a successful fix and recalls it on the next failure](https://raw.githubusercontent.com/furukawa658/kioku/main/vscode-extension/media/kioku-demo.gif)

*Kioku captures a successful recovery and recalls the lesson when the same error appears again.*

# Kioku: Long-Term Memory for AI in the Loop

**Give every AI agent the lessons your project has already learned.**

Kioku turns successful terminal recovery into durable Markdown lessons, then makes those lessons available to VS Code and AI agents through Quick Fix and MCP. This is AI in the loop: agents reuse verified project memory instead of rediscovering the same fix.

**Native Rust core** | **No database service** | **Local capture and search by default** | **Built-in MCP**

[VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.kioku-search) | [Repository](https://github.com/furukawa658/kioku) | [Issues](https://github.com/furukawa658/kioku/issues)

## Quick start

1. Install Kioku from VS Code Quick Open (`Ctrl+P` or `Cmd+P`):

   ```text
   ext install ShunsukeF.kioku-search
   ```

2. Open a trusted workspace, run a build or test command, fix the failure, and rerun the same command successfully within 30 minutes.
3. Review the Markdown lesson saved under `.kioku/lessons/`, then use Quick Fix, terminal hints, or the Kioku MCP server when the error appears again.

## Main features

- **Automatic terminal recovery memory**: Kioku records bounded terminal output, the failed and successful commands, changed files, and Git evidence.
- **Readable project memory**: Markdown lessons under `.kioku/lessons/` can be reviewed and committed to Git.
- **Agent integration**: Kioku registers local MCP tools for searching, matching, saving, and invalidating lessons, and can prepare Copilot Chat prompts from a recalled lesson.
- **Local search**: BM25 and CJK bigram matching support English and Japanese lesson text without an external search service.

## Commands

| Command | Title | Result |
| --- | --- | --- |
| `kioku.copyMcpConfiguration` | Kioku: Copy MCP Configuration | Copies the active workspace's local MCP server configuration to the clipboard. |
| `kioku.openLessonFile` | Kioku: Open Lesson Markdown | Opens a selected lesson file. This command is used by Quick Fix and the sidebar. |
| `kioku.applyLessonInChat` | Kioku: Apply Lesson in Chat | Opens Copilot Chat with the selected lesson and diagnostic context. This action sends the prepared context through VS Code Chat to the user's configured Copilot model. |

## Settings

| Setting | Type | Default | Scope | Behavior |
| --- | --- | --- | --- | --- |
| `kioku.language` | `"auto" \| "en" \| "ja" \| "zh" \| "es"` | `"auto"` | Application | Selects the notification language. `auto` follows the VS Code display language; Japanese, Chinese, and Spanish are supported, with English for all other languages. |
| `kioku.notificationTimeout` | `number` | `5000` | Application | Hides Kioku notifications after this many milliseconds. Set to `0` to keep notifications open until dismissed. |
| `kioku.terminalAutoCapture` | `boolean` | `true` | Application | Enables automatic capture of failed commands that later succeed. |
| `kioku.terminalCaptureSummarization` | `"off" \| "copilot"` | `"off"` | Application | `off` uses deterministic local extraction. `copilot` optionally asks an available Copilot language model to summarize sanitized terminal evidence. |

Minimal configuration for fully deterministic local extraction:

```json
{
  "kioku.terminalAutoCapture": true,
  "kioku.terminalCaptureSummarization": "off"
}
```

## Storage, privacy, and data flow

- Project lessons: `<workspace>/.kioku/`
- User lessons: `%USERPROFILE%\.kioku` on Windows or `~/.kioku/` on macOS and Linux
- Markdown is the source of truth. The local index is derived state.
- Secret-like commands are analyzed before capture, but users must not store credentials, private customer data, or other secrets in lessons.
- With the default `kioku.terminalCaptureSummarization: "off"`, lesson extraction, search, indexing, storage, and MCP execution use the local Rust core and VS Code extension.
- Setting `kioku.terminalCaptureSummarization` to `copilot` sends the failed and successful commands, the error line, changed-file names, and bounded Rust-generated evidence to the user's selected Copilot language model for summarization. If no model is available or its response is invalid, Kioku uses deterministic local extraction.
- `kioku.applyLessonInChat` and the terminal warning action `Ask Copilot` also place lesson or diagnostic context into Copilot Chat. These actions run only when the user selects them.

## Example lesson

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

## Requirements and support

- VS Code 1.102 or later
- VS Code Shell Integration for automatic terminal capture
- A trusted workspace. Kioku declares that it does not support untrusted workspaces.
- A packaged native core matching the workspace host: Windows x64, macOS x64 or arm64, or Linux x64 or arm64

The extension is a workspace extension. VS Code can run it in the workspace extension host for local desktop workspaces and supported Remote Development environments, including SSH, Dev Containers, Codespaces, and WSL, when the remote target has a compatible packaged OS and architecture. Kioku does not support VS Code Web because terminal capture and lesson storage depend on a local file system, shell integration, and a native executable.

Automatic capture observes only commands executed through supported VS Code Shell Integration events. Manual lesson operations remain available for non-captured workflows.

For questions and bug reports, use [GitHub Issues](https://github.com/furukawa658/kioku/issues).

## Build and verify

```powershell
cargo test --manifest-path rust/Cargo.toml --locked --workspace --all-targets
cargo build --manifest-path rust/Cargo.toml --release --locked --package kioku-core
npm --prefix vscode-extension run build
npm --prefix vscode-extension run check
npm --prefix vscode-extension test
```

## License and attribution

The extension package is distributed under [Apache-2.0](https://github.com/furukawa658/kioku/blob/main/LICENSE) and includes that license text. The repository [NOTICE](https://github.com/furukawa658/kioku/blob/main/NOTICE) records the retained attribution to the Apache-2.0 licensed Claude-Mem project and Alex Newman. The notice states that Kioku's runtime, configuration, packaging, and build workflows are a separate Rust-native implementation.
