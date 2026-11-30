const path = require('node:path');
const { resolveCoreExecutable } = require('./core-client.cjs');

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
  return {
    provideMcpServerDefinitions() {
      const selected = definition();
      return [new vscode.McpStdioServerDefinition('kioku (local)', selected.command, selected.args, {}, '1.0.0')];
    },
    async resolveMcpServerDefinition(server, token) {
      if (token.isCancellationRequested) return undefined;
      const selected = definition();
      server.command = selected.command;
      server.args = selected.args;
      server.env = {};
      server.version = '1.0.0';
      server.cwd = vscode.Uri.file(selected.cwd);
      return server;
    }
  };
}

module.exports = { createMcpProvider };