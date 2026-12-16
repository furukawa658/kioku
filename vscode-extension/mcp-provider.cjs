const path = require('node:path');
const { resolveCoreExecutable } = require('./core-client.cjs');
const { version } = require('./package.json');

function createMcpProvider(vscode, extensionPath) {
  const executable = resolveCoreExecutable(extensionPath);
  const definition = () => {
    const root = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
    return {
      command: executable,
      args: root ? ['mcp', '--project-dir', path.join(root, '.kioku')] : ['mcp'],
      cwd: root || extensionPath,
    };
  };
  const configuration = () => {
    const selected = definition();
    return JSON.stringify({ mcpServers: { kioku: { command: selected.command, args: selected.args } } }, null, 2);
  };
  return {
    provideMcpServerDefinitions() {
      const selected = definition();
      return [new vscode.McpStdioServerDefinition('Fixstash (local)', selected.command, selected.args, {}, version)];
    },
    async resolveMcpServerDefinition(server, token) {
      if (token.isCancellationRequested) return undefined;
      const selected = definition();
      server.command = selected.command;
      server.args = selected.args;
      server.env = {};
      server.version = version;
      server.cwd = vscode.Uri.file(selected.cwd);
      return server;
    },
    configuration,
  };
}

module.exports = { createMcpProvider };