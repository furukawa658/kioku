# kioku - Your Codebase's Automatic Error Memory

**Stop fixing the same build error twice.**

kioku watches VS Code terminal failures, remembers how they were resolved as Markdown, and brings the past fix back through Quick Fix, status bar hints, and Copilot MCP. You do not ask an AI to save the lesson; a failed command followed by a successful rerun is the capture signal.

No Bun runtime. No worker port. No ONNX model download. The extension ships one native Rust core plus a small VS Code interface.

## Try It

1. Install `kioku` (`ext install ShunsukeF.kioku-search`) and open a trusted workspace.
2. Work in the terminal as usual. If a build or test fails, fix the code and rerun the same command until it succeeds.
3. kioku writes a lesson under `.kioku/lessons/` with the failed command, successful rerun, changed files, and a bounded Git diff. The notification provides `Open` and `Undo`.
4. Repeat the same failure later. kioku appears in the terminal warning or editor Quick Fix with the previous lesson.
5. Recent `fix`, `bug`, and `revert` commits can seed initial project lessons without an empty-state setup step.

## What You Get

- **Automatic recovery capture.** Terminal Shell Integration correlates a failed command with a later successful command in the same workspace and command family.
- **Proactive recall.** Related file patterns, error text, and command triggers surface the lesson through Quick Fix, the status bar, and terminal warnings.
- **Readable memory.** Project lessons live in `.kioku/lessons/*.md`; user-wide lessons live in `~/.kioku/lessons/*.md`. The `.cache/` directory is ignored.
- **No model dependency for search.** A Rust engine uses bilingual BM25, CJK bigrams, exact triggers, and file globs. It works offline and consumes no AI credits.
- **Team ownership.** Commit `.kioku/lessons/` when you want every teammate and CI checkout to inherit the same hard-won fixes.
- **A compact MCP surface.** Copilot receives `search_lessons`, `match_context`, `save_lesson`, and `invalidate_lesson`. Run **kioku: Copy MCP Configuration** to reuse the bundled binary from Cursor or Claude Code without changing existing files automatically.

## Capture and Recall

- Automatic terminal capture ignores routine commands, low-confidence shell events, and commands or diffs that contain likely secrets.
- Stable capture sources prevent the same resolution event from creating duplicate Markdown files.
- Repeated terminal warnings are shown at most once per lesson in a three-minute window.
- `kioku.terminalCaptureSummarization` defaults to `off`. Select `copilot` only when you want sanitized evidence summarized by Copilot; malformed or unavailable model output falls back to local deterministic extraction.

## Lesson Format

```markdown
---
id: "01JDXA9K2M4P5Q6R7S8T9U0V1W"
scope: "project"
status: "active"
outcome: "failure"
concepts: ["lesson"]
triggers: ["vsce package", "Cannot find module"]
files: ["package.json"]
created_at: "2026-11-29T12:30:00Z"
updated_at: "2026-11-29T12:30:00Z"
superseded_by: null
---

# Always pass --no-dependencies to vsce package

## Cause (原因)
`devDependencies` were bundled because the package command omitted the flag.

## Lesson (教訓)
Run `vsce package --no-dependencies` for bundled extensions.
```

Edit the file directly when needed. kioku detects `mtime`, size, and BLAKE3 changes before rebuilding the local cache. Invalid lessons are moved to `.kioku/archive/`; active search stops seeing them, but Git history remains intact.

## Storage and Privacy

- Project memory: `<workspace>/.kioku/`
- User memory: `%USERPROFILE%\.kioku` or `~/.kioku/`
- Search cache: `.kioku/.cache/index.json`
- No cloud sync, telemetry, conversation harvesting, or external search service
- Commands containing likely secrets are not captured
- Automatic capture can be disabled with `kioku.terminalAutoCapture`

Do not store credentials, private customer data, or secrets in lessons. Markdown is visible and may be committed to Git.

## Migrating from 0.8.x

kioku 1.0 does not read `claude-mem.db` as its runtime database. Run **kioku: Import Legacy SQLite Database** from the Command Palette to convert active observations into Markdown under `~/.kioku/lessons/`.

The original database is read-only and is not deleted. Imports preserve source IDs and original timestamps, skip invalidated observations, and are idempotent even after an imported lesson is archived. v1.0 does not reuse old SQLite search indexes, work state, or model vectors.

## Supported Platforms

- Windows x64
- macOS Intel and Apple Silicon
- Linux x64 and arm64
- WSL, Remote SSH, and Dev Containers through `extensionKind: workspace`

VS Code 1.102 or later is required. The core runs locally and needs no Node.js, Bun, Python, database server, or model runtime on the user's machine.

## Build and Package

```powershell
cargo test --manifest-path rust/Cargo.toml --bin kioku-core
cargo build --manifest-path rust/Cargo.toml --release --bin kioku-core
npm --prefix vscode-extension ci
npm --prefix vscode-extension run build
npm --prefix vscode-extension run check
npm --prefix vscode-extension test
```

Package with `vsce package --target <target> --no-dependencies` and validate with `node test/package-content-v1.mjs <vsix>`. GitHub Actions builds all five targets and publishes only after the package gate succeeds.

## Related Tools

| Need | Tool | Role |
| --- | --- | --- |
| Reusable rules from repeated corrections | [Ne](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.ne-memory) | Turns corrections into Copilot rules |
| Concise build and test diagnostics | [Zuma MCP](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.inazuma-pwsh) | Extracts focused failure evidence |
| A reusable workflow from completed work | [Waza](https://marketplace.visualstudio.com/items?itemName=ShunsukeF.waza) | Creates an Agent Skill |

## License

kioku 1.0 is distributed under Apache-2.0. It is not affiliated with claude-mem or cmem.ai.
