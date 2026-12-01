# Kioku - Automatic Error Memory for VS Code

**Stop fixing the same build error twice.**

Kioku watches VS Code terminal failures, remembers how they were resolved as Markdown, and recalls the fix through Quick Fix, status-bar hints, terminal warnings, and Copilot MCP.

The extension ships one native Rust core plus a small VS Code interface. It requires no Bun runtime, worker port, model download, or database server.

## Try It

1. Install `Kioku` with `ext install ShunsukeF.kioku-search` and open a trusted workspace.
2. Run a build or test command. If it fails, fix the workspace and rerun the same command successfully.
3. Kioku stores the failure, successful command, changed files, and bounded Git diff under `.kioku/lessons/`.
4. When a related error appears, Kioku offers the previous lesson through Quick Fix or a terminal warning.

## Features

- Automatic recovery capture through VS Code Shell Integration.
- Rust parsing for command families, ANSI output, sensitive values, Git evidence, and deterministic lesson generation.
- Bilingual BM25 and CJK bigram search implemented in Rust.
- Readable Markdown lessons in `.kioku/lessons/*.md` and `~/.kioku/lessons/*.md`.
- Native MCP tools: `search_lessons`, `match_context`, `save_lesson`, and `invalidate_lesson`.
- Optional Copilot summarization; deterministic local extraction is the default.

## Storage and Privacy

- Project memory: `<workspace>/.kioku/`
- User memory: `%USERPROFILE%\.kioku` or `~/.kioku/`
- No cloud sync, telemetry, conversation harvesting, or external search service.
- Commands containing likely secrets are not captured.
- Automatic capture can be disabled with `kioku.terminalAutoCapture`.

Do not store credentials, private customer data, or other secrets in lessons.

## Build

```powershell
cargo test --manifest-path rust/Cargo.toml --locked --workspace --all-targets
cargo build --manifest-path rust/Cargo.toml --release --locked --package kioku-core
npm --prefix vscode-extension run build
npm --prefix vscode-extension run check
npm --prefix vscode-extension test
```

## Supported Platforms

- Windows x64
- macOS x64 and arm64
- Linux x64 and arm64

VS Code 1.102 or later is required.

## License

Kioku is distributed under Apache-2.0. Required attribution is recorded in the repository `NOTICE`.
