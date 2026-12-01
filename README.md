# Kioku

**Your codebase remembers how you fixed failures.**

Kioku captures the moment a failed terminal command becomes a successful rerun, stores the reusable cause and lesson as Markdown, and recalls it on the next related failure.

Kioku 1.0 is a native Rust core with a small VS Code extension. It has no Bun runtime, background HTTP worker, ONNX model, Chroma service, SQLite runtime, or model download.

## Runtime

The VS Code extension handles Shell Integration events, notifications, Quick Fix, the sidebar, and MCP registration. Rust handles command analysis, secret detection, Git evidence, lesson generation, search, indexing, Markdown storage, invalidation, and MCP stdio.

```text
rust/kioku-core/
  src/markdown.rs   # Markdown source of truth
  src/store.rs      # index, BM25, file locking, invalidation
  src/mcp_v1.rs     # MCP stdio server
  src/terminal.rs   # terminal analysis and Git evidence
vscode-extension/
  extension-v1.cjs  # VS Code lifecycle and UI integration
```

## Storage

```text
<workspace>/.kioku/
  lessons/
  archive/
  .cache/
~/.kioku/
  lessons/
  archive/
  .cache/
```

Markdown is the source of truth. The local cache is derived state.

## Verify

```powershell
npm test
npm run check
npm run build
```

## Package

```powershell
cd vscode-extension
npx @vscode/vsce package --target win32-x64 --no-dependencies
node test/package-content-v1.mjs ./*.vsix
```

## Marketplace

```text
ext install ShunsukeF.kioku-search
```

## License

Kioku is licensed under Apache-2.0. Required attribution is recorded in `NOTICE`.
