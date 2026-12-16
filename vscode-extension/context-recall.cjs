const path = require('node:path');

class KiokuQuickFixProvider {
  static providedCodeActionKinds = undefined;

  constructor(vscode, client) {
    this.vscode = vscode;
    this.client = client;
    this.cache = new Map();
    KiokuQuickFixProvider.providedCodeActionKinds = [vscode.CodeActionKind.QuickFix];
  }

  async provideCodeActions(document, range, context) {
    const diagnostics = context.diagnostics.filter(diagnostic =>
      diagnostic.severity === this.vscode.DiagnosticSeverity.Error ||
      diagnostic.severity === this.vscode.DiagnosticSeverity.Warning);
    if (!diagnostics.length) return [];
    const relativePath = this.vscode.workspace.asRelativePath(document.uri, false).replace(/\\/g, '/');
    const actions = [];
    const seen = new Set();
    for (const diagnostic of diagnostics) {
      const errorSnippet = `${diagnostic.source || ''} ${diagnostic.message}`.trim();
      const key = `${relativePath}\0${errorSnippet}`;
      const now = Date.now();
      let lessons = this.cache.get(key);
      if (!lessons || now - lessons.time > 5000) {
        lessons = { time: now, items: await this.client.matchContext({ activeFiles: [relativePath], errorSnippet }) };
        this.cache.set(key, lessons);
      }
      for (const lesson of lessons.items) {
        if (seen.has(lesson.meta.id)) continue;
        seen.add(lesson.meta.id);
        const open = new this.vscode.CodeAction(`Fixstash: Open "${lesson.title}"`, this.vscode.CodeActionKind.QuickFix);
        open.diagnostics = [diagnostic];
        open.command = { command: 'kioku.openLessonFile', title: 'Open Fixstash lesson', arguments: [lessonFilePath(lesson)] };
        actions.push(open);

        const apply = new this.vscode.CodeAction(`Fixstash: Ask Copilot to apply "${lesson.title}"`, this.vscode.CodeActionKind.QuickFix);
        apply.diagnostics = [diagnostic];
        apply.isPreferred = true;
        apply.command = {
          command: 'kioku.applyLessonInChat', title: 'Apply Fixstash lesson',
          arguments: [lesson, document.uri, diagnostic],
        };
        actions.push(apply);
      }
    }
    return actions;
  }

  dispose() {
    this.cache.clear();
  }
}

function lessonFilePath(lesson) {
  return path.join(lesson.directory, 'lessons', lesson.rel_path);
}

function registerContextRecall(vscode, context, client) {
  const quickFix = new KiokuQuickFixProvider(vscode, client);
  context.subscriptions.push(
    quickFix,
    vscode.languages.registerCodeActionsProvider({ scheme: 'file' }, quickFix, {
      providedCodeActionKinds: KiokuQuickFixProvider.providedCodeActionKinds,
    }),
    vscode.commands.registerCommand('kioku.openLessonFile', async filePath => {
      const document = await vscode.workspace.openTextDocument(filePath);
      await vscode.window.showTextDocument(document, { preview: true });
    }),
    vscode.commands.registerCommand('kioku.applyLessonInChat', async (lesson, uri, diagnostic) => {
      const file = vscode.workspace.asRelativePath(uri, false);
      await vscode.commands.executeCommand('workbench.action.chat.open', {
        query: [
          `Fix ${file}:${diagnostic.range.start.line + 1} using this Fixstash lesson.`,
          `Error: ${diagnostic.message}`,
          `Cause: ${lesson.cause}`,
          `Lesson: ${lesson.lesson}`,
        ].join('\n'),
      });
    }),
  );

  const status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 95);
  context.subscriptions.push(status);
  const refresh = async editor => {
    status.hide();
    if (!editor || editor.document.uri.scheme !== 'file') return;
    const relativePath = vscode.workspace.asRelativePath(editor.document.uri, false).replace(/\\/g, '/');
    const lessons = await client.matchContext({ activeFiles: [relativePath] }).catch(() => []);
    if (!lessons.length) return;
    status.text = `$(warning) Fixstash ${lessons.length}`;
    status.tooltip = lessons.map(lesson => lesson.title).join('\n');
    status.command = { command: 'kioku.openLessonFile', arguments: [lessonFilePath(lessons[0])] };
    status.show();
  };
  context.subscriptions.push(vscode.window.onDidChangeActiveTextEditor(editor => { void refresh(editor); }));
  void refresh(vscode.window.activeTextEditor);
}

module.exports = { KiokuQuickFixProvider, registerContextRecall, lessonFilePath };
