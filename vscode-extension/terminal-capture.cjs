const path = require('node:path');
const { KiokuCoreClient } = require('./core-client.cjs');
const { notificationMessages, resolveNotificationLanguage } = require('./localization.cjs');
const { showTimedMessage } = require('./timed-notification.cjs');

const OUTPUT_LIMIT = 8192;
const RESOLUTION_WINDOW_MS = 30 * 60 * 1000;
const ADVISORY_COOLDOWN_MS = 3 * 60 * 1000;

function appendCapped(current, next) {
  const combined = current + next;
  return combined.length > OUTPUT_LIMIT ? combined.slice(-OUTPUT_LIMIT) : combined;
}

function shortText(value, limit = 300) {
  const characters = Array.from(String(value).replace(/\s+/g, ' ').trim());
  return characters.length <= limit ? characters.join('') : `${characters.slice(0, limit - 1).join('')}…`;
}

function isActionableLesson(lesson) {
  const cause = shortText(lesson?.cause, 700);
  const action = shortText(lesson?.lesson, 700);
  const combined = `${cause} ${action}`.toLowerCase();
  const files = Array.isArray(lesson?.files) ? lesson.files : [];
  if (!cause || !action || files.length > 20) return false;
  return !/inspect the reported error|verify the workspace fix|before rerunning the same command/i.test(combined);
}

class TerminalLessonCapture {
  constructor(vscode, extensionPath, dependencies = {}) {
    this.vscode = vscode;
    this.extensionPath = extensionPath;
    this.coreClient = dependencies.coreClient ?? new KiokuCoreClient(extensionPath, vscode.workspace.workspaceFolders?.[0]?.uri.fsPath);
    this.failures = new Map();
    this.notifiedLessons = new Map();
    this.outputTasks = new WeakMap();
    this.disposables = [];
    this.disposables.push(vscode.window.onDidStartTerminalShellExecution(event => this.onStart(event)));
    this.disposables.push(vscode.window.onDidEndTerminalShellExecution(event => {
      void this.onEnd(event).catch(() => undefined);
    }));
  }

  enabled() {
    return this.vscode.workspace.getConfiguration('kioku').get('terminalAutoCapture', true) === true;
  }

  language() {
    return resolveNotificationLanguage(this.vscode);
  }

  summarizationEnabled() {
    return this.vscode.workspace.getConfiguration('kioku').get('terminalCaptureSummarization', 'off') === 'copilot';
  }

  onStart(event) {
    if (!this.enabled() || !event.execution?.read) return;
    let output = '';
    const task = (async () => {
      try {
        for await (const chunk of event.execution.read()) output = appendCapped(output, String(chunk));
      } catch {
        return output;
      }
      return output;
    })();
    this.outputTasks.set(event.execution, task);
  }

  async onEnd(event) {
    const now = Date.now();
    for (const [key, failure] of this.failures) {
      if (now - failure.timestamp > RESOLUTION_WINDOW_MS) this.failures.delete(key);
    }
    if (!this.enabled() || event.exitCode === undefined) return;
    const execution = event.execution;
    const cwdUri = execution.cwd;
    if (!cwdUri || cwdUri.scheme !== 'file' || !cwdUri.fsPath) return;
    const outputTask = this.outputTasks.get(execution);
    const output = outputTask
      ? await Promise.race([outputTask, new Promise(resolve => setTimeout(() => resolve(''), 2000))])
      : '';
    const analyzed = await this.coreClient.analyzeTerminalEvent({
      commandLine: execution.commandLine?.value ?? '',
      exitCode: event.exitCode,
      output,
      confidence: execution.commandLine?.confidence ?? 2,
      cwd: cwdUri.fsPath,
    }).catch(() => null);
    if (!analyzed?.capture) return;

    if (event.exitCode !== 0) {
      analyzed.timestamp = now;
      this.failures.set(analyzed.key, analyzed);
      await this.adviseOnFailure(analyzed.commandLine, analyzed.errorLine);
      return;
    }

    const failure = this.failures.get(analyzed.key);
    this.failures.delete(analyzed.key);
    if (!failure || Date.now() - failure.timestamp > RESOLUTION_WINDOW_MS) return;
    const deterministic = await this.coreClient.prepareTerminalLesson(failure, analyzed);
    const lesson = await this.extractWithCopilot(failure, analyzed, deterministic);
    if (!isActionableLesson(lesson)) return;
    const saved = await this.coreClient.saveLesson({
      title: lesson.title,
      outcome: 'failure',
      cause: lesson.cause,
      lesson: lesson.lesson,
      evidence: lesson.evidence || deterministic.evidence,
      source: deterministic.source,
      triggers: deterministic.triggers,
      files: deterministic.files,
      scope: 'project',
    });
    if (!saved?.meta?.id) return;
    const savedPath = path.join(this.coreClient.projectDir || failure.cwd, 'lessons', saved.rel_path);
    const messages = notificationMessages(this.language());
    const action = await showTimedMessage(
      this.vscode,
      'showInformationMessage',
      messages.savedLesson(lesson.title),
      messages.open,
      messages.undo,
    );
    if (action === messages.open) {
      const document = await this.vscode.workspace.openTextDocument(this.vscode.Uri.file(savedPath));
      await this.vscode.window.showTextDocument(document, { preview: true });
    } else if (action === messages.undo) {
      await this.coreClient.invalidate(saved.meta.id, 'Automatic terminal capture undone by the user.', this.coreClient.projectDir);
    }
  }

  async adviseOnFailure(commandLine, errorSnippet) {
    if (!this.coreClient.matchContext) return;
    const matches = await this.coreClient.matchContext({ failedCommand: commandLine, errorSnippet }).catch(() => []);
    const lesson = matches.find(item => Date.now() - (this.notifiedLessons.get(item.meta.id) || 0) > ADVISORY_COOLDOWN_MS);
    if (!lesson) return;
    this.notifiedLessons.set(lesson.meta.id, Date.now());
    const messages = notificationMessages(this.language());
    const action = await showTimedMessage(
      this.vscode,
      'showWarningMessage',
      messages.priorLesson(lesson.title),
      messages.askCopilot,
      messages.openLesson,
    );
    if (action === messages.askCopilot) {
      await this.vscode.commands?.executeCommand('workbench.action.chat.open', {
        query: [
          `Resolve this terminal failure using the Fixstash lesson "${lesson.title}".`,
          `Failed command: ${commandLine}`,
          `Error: ${errorSnippet}`,
          `Root cause: ${lesson.cause}`,
          `Lesson: ${lesson.lesson}`,
        ].join('\n'),
      });
    } else if (action === messages.openLesson) {
      const filePath = path.join(lesson.directory, 'lessons', lesson.rel_path);
      const document = await this.vscode.workspace.openTextDocument?.(this.vscode.Uri.file(filePath));
      if (document) await this.vscode.window.showTextDocument(document, { preview: true });
    }
  }

  async extractWithCopilot(failure, success, fallback) {
    if (!this.summarizationEnabled() || !this.vscode.lm?.selectChatModels) return fallback;
    try {
      const [model] = await this.vscode.lm.selectChatModels({ vendor: 'copilot' });
      if (!model) return fallback;
      const prompt = [
        'Extract one reusable debugging lesson. Return only JSON with title, cause, lesson, and evidence string fields.',
        `Failed command: ${failure.commandLine} (exit ${failure.exitCode})`,
        `Successful command: ${success.commandLine}`,
        `Error: ${failure.errorLine}`,
        `Changed files: ${fallback.files.join(', ') || 'none'}`,
        `Rust evidence:\n${fallback.evidence}`,
      ].join('\n');
      const response = await model.sendRequest([this.vscode.LanguageModelChatMessage.User(prompt)], {});
      let text = '';
      for await (const chunk of response.text) text += String(chunk);
      const parsed = JSON.parse(text.replace(/^```json\s*|\s*```$/g, '').trim());
      if (!parsed.title || !parsed.cause || !parsed.lesson) return fallback;
      return {
        title: shortText(parsed.title, 120),
        cause: shortText(parsed.cause, 700),
        lesson: shortText(parsed.lesson, 700),
        evidence: shortText(parsed.evidence || fallback.evidence, 4000),
      };
    } catch {
      return fallback;
    }
  }

  dispose() {
    this.failures.clear();
    this.notifiedLessons.clear();
    for (const disposable of this.disposables) disposable.dispose();
    this.disposables.length = 0;
  }
}

function createTerminalLessonCapture(vscode, extensionPath, dependencies) {
  return new TerminalLessonCapture(vscode, extensionPath, dependencies);
}

module.exports = { TerminalLessonCapture, createTerminalLessonCapture };
