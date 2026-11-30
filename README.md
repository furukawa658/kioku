# kioku

**Your codebase remembers how you fixed failures.**

kioku is a VS Code extension that automatically captures the moment a failed terminal command becomes a successful rerun, stores the reusable cause and lesson as Markdown, and surfaces that lesson on the next error.

The 1.0 runtime is a native Rust core plus a small VS Code extension. It does not require Bun, a background HTTP worker, ONNX, Chroma, SQLite search, or model downloads. Legacy SQLite remains available only through an explicit read-only import command.

## Core Experience

- Failed terminal command is observed through VS Code Shell Integration.
- A later successful command with the same command family completes the capture.
- kioku writes `.kioku/lessons/YYYYMMDD-ULID-slug.md`.
- File patterns and error text match through `match_context` for Quick Fix, status-bar hints, and terminal warnings.
- Search uses Rust BM25, CJK bigrams, exact triggers, and file globs.
- Invalid lessons move to `archive/` and disappear from active search.
- Copilot MCP exposes four focused tools: `search_lessons`, `match_context`, `save_lesson`, and `invalidate_lesson`.

## Storage

```text
<workspace>/.kioku/
  lessons/       # project lessons, suitable for Git
  archive/       # invalidated lessons
  .cache/        # local BLAKE3 manifest and parsed index
~/.kioku/
  lessons/       # user-wide lessons
  archive/
  .cache/
```

The Markdown file is the source of truth. The cache is derived state and ignored by Git.

## Verify

```powershell
cargo test --manifest-path rust/Cargo.toml --bin kioku-core
cargo build --manifest-path rust/Cargo.toml --release --bin kioku-core
npm --prefix vscode-extension ci
npm --prefix vscode-extension run build
npm --prefix vscode-extension run check
npm --prefix vscode-extension test
```

The release workflow builds native VSIX packages for Windows x64, macOS x64/arm64, and Linux x64/arm64.

## Marketplace

Install with:

```text
ext install ShunsukeF.kioku-search
```

The extension README contains the user-facing guide and migration steps from 0.8.x.

## License

Apache-2.0. kioku is not affiliated with claude-mem or cmem.ai.
