import test from 'node:test';
import assert from 'node:assert/strict';
import path from 'node:path';
import { createRequire } from 'node:module';
const { createMcpProvider } = createRequire(import.meta.url)('../mcp-provider.cjs');

test('MCP registration launches only the bundled Rust stdio core', async () => {
  const previous = process.env.KIOKU_RUST_MCP_EXE;
  process.env.KIOKU_RUST_MCP_EXE = 'C:/tools/kioku-core.exe';
  try {
    const workspaceRoot = 'C:/workspace/demo';
    const api = {
      workspace: { workspaceFolders: [{ uri: { fsPath: workspaceRoot } }] },
      Uri: { file: value => value },
      McpStdioServerDefinition: class { constructor(label, command, args, env, version) { Object.assign(this, { label, command, args, env, version }); } },
    };
    const provider = createMcpProvider(api, 'C:/extension');
    const [server] = provider.provideMcpServerDefinitions();
    assert.equal(server.label, 'Fixstash (local)');
    assert.equal(server.command, 'C:/tools/kioku-core.exe');
    assert.deepEqual(server.args, ['mcp', '--project-dir', path.join(workspaceRoot, '.kioku')]);
    assert.deepEqual(server.env, {});
    assert.equal(server.version, '1.2.0');
    assert.equal(await provider.resolveMcpServerDefinition(server, { isCancellationRequested: true }), undefined);
    assert.equal(await provider.resolveMcpServerDefinition(server, { isCancellationRequested: false }), server);
    assert.equal(server.version, '1.2.0');
    assert.equal(server.cwd, workspaceRoot);
    const copied = JSON.parse(provider.configuration());
    assert.equal(copied.mcpServers.kioku.command, 'C:/tools/kioku-core.exe');
    assert.deepEqual(copied.mcpServers.kioku.args, ['mcp', '--project-dir', path.join(workspaceRoot, '.kioku')]);
  } finally {
    if (previous === undefined) delete process.env.KIOKU_RUST_MCP_EXE;
    else process.env.KIOKU_RUST_MCP_EXE = previous;
  }
});
