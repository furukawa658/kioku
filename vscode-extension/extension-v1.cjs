const vscode = require('vscode');
const fs = require('node:fs');
const path = require('node:path');
const { randomBytes } = require('node:crypto');
const { KiokuCoreClient } = require('./core-client.cjs');
const { createMcpProvider } = require('./mcp-provider.cjs');
const { createTerminalLessonCapture } = require('./terminal-capture.cjs');
const { registerContextRecall } = require('./context-recall.cjs');
const { seedLessonsFromGit } = require('./initial-learning.cjs');
const { notificationMessages, resolveNotificationLanguage } = require('./localization.cjs');
const { showTimedMessage } = require('./timed-notification.cjs');

function activate(context) {
  const workspaceRoot = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  const client = new KiokuCoreClient(context.extensionUri.fsPath, workspaceRoot);
  client.ensureExecutable();

  const view = new MemoryView(context.extensionUri, client, workspaceRoot);
  const mcpProvider = createMcpProvider(vscode, context.extensionUri.fsPath);
  context.subscriptions.push(view, vscode.window.registerWebviewViewProvider('kioku.search', view));
  context.subscriptions.push(vscode.lm.registerMcpServerDefinitionProvider('kioku.local', mcpProvider));
  context.subscriptions.push(createTerminalLessonCapture(vscode, context.extensionUri.fsPath, { coreClient: client }));
  registerContextRecall(vscode, context, client);
  context.subscriptions.push(
    vscode.commands.registerCommand('kioku.copyMcpConfiguration', async () => {
      await vscode.env.clipboard.writeText(mcpProvider.configuration());
      const messages = notificationMessages(resolveNotificationLanguage(vscode));
      void showTimedMessage(vscode, 'showInformationMessage', messages.configurationCopied);
    }),
    vscode.commands.registerCommand('kioku.seedLessonsFromGit', async () => {
      const result = await seedLessonsFromGit(client, workspaceRoot);
      const messages = notificationMessages(resolveNotificationLanguage(vscode));
      if (result.seeded === 0 && result.skipped === 0) {
        void showTimedMessage(vscode, 'showWarningMessage', messages.seedUnavailable);
        return;
      }
      void showTimedMessage(
        vscode,
        'showInformationMessage',
        messages.seedCompleted(result.seeded, result.skipped),
      );
    }),
  );
}

class MemoryView {
  constructor(extensionUri, client, workspaceRoot) {
    this.extensionUri = extensionUri;
    this.client = client;
    this.workspaceRoot = workspaceRoot;
    this.disposables = [];
  }

  resolveWebviewView(view) {
    this.view = view;
    const nonce = randomBytes(24).toString('hex');
    view.webview.options = { enableScripts: true, localResourceRoots: [vscode.Uri.joinPath(this.extensionUri, 'media')] };
    const resource = file => view.webview.asWebviewUri(vscode.Uri.joinPath(this.extensionUri, 'media', file)).toString();
    let html = fs.readFileSync(path.join(this.extensionUri.fsPath, 'media', 'sidebar-v1.html'), 'utf8');
    for (const [key, value] of Object.entries({ nonce, csp: view.webview.cspSource, css: resource('sidebar-v1.css'), js: resource('sidebar-v1.js'), brain: resource('brain.png') })) {
      html = html.replaceAll(`{{${key}}}`, value);
    }
    view.webview.html = html;
    this.disposables.push(view.webview.onDidReceiveMessage(message => this.receive(message)));
  }

  async receive(message) {
    if (!message || !Number.isSafeInteger(message.requestId)) return;
    try {
      let data;
      if (message.type === 'list') data = await this.client.list();
      if (message.type === 'search') data = await this.client.search(String(message.query || '').trim(), 30);
      if (message.type === 'invalidate') {
        const reason = String(message.reason || '').trim();
        if (!reason) throw new Error('Enter an archive reason.');
        data = await this.client.invalidate(String(message.id), reason, message.directory);
      }
      if (message.type === 'open') await openLessonFile(path.join(message.directory, 'lessons', message.rel_path));
      await this.view?.webview.postMessage({ type: message.type, requestId: message.requestId, data });
    } catch (error) {
      await this.view?.webview.postMessage({
        type: message.type,
        requestId: message.requestId,
        error: error instanceof Error ? error.message : String(error),
      });
    }
  }

  dispose() {
    for (const disposable of this.disposables) disposable.dispose();
  }
}

async function openLessonFile(filePath) {
  const document = await vscode.workspace.openTextDocument(vscode.Uri.file(filePath));
  await vscode.window.showTextDocument(document, { preview: true });
}

module.exports = { activate, MemoryView };
