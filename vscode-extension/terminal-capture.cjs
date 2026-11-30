const { execFile } = require('node:child_process');
const path = require('node:path');
const { promisify } = require('node:util');
const { KiokuCoreClient } = require('./core-client.cjs');

const execFileAsync = promisify(execFile);
const OUTPUT_LIMIT = 8192;
const RESOLUTION_WINDOW_MS = 30 * 60 * 1000;
const SECRET_PATTERN = /(?:--?(?:password|passwd|token|secret|api[_-]?key|authorization|client[_-]?secret)(?:=|\s+)\S+|(?:https?|ssh):\/\/[^/\s:@]+:[^@\s/]+@|eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+)/i;
const SECRET_WORD_PATTERN = /\b(?:password|passwd|token|secret|api[_-]?key|authorization|client[_-]?secret)\b/i;
const ERROR_PATTERN = /\b(?:error|failed|exception|cannot|could not|not found|undefined|refused)\b|失敗|エラー|例外/i;

function stripAnsi(value) {
  return value.replace(/\x1B(?:[@-Z\\-_]|\[[0-?]*[ -/]*[@-~])/g, '');
}

function appendCapped(current, next) {
  const combined = current + next;
  return combined.length > OUTPUT_LIMIT ? combined.slice(-OUTPUT_LIMIT) : combined;
}

function commandTokens(commandLine) {
  return commandLine.trim().match(/"[^"]*"|'[^']*'|\S+/g)?.map(token => token.replace(/^["']|["']$/g, '')) ?? [];
}

function commandBase(commandLine) {
  const tokens = commandTokens(commandLine);
  if (tokens.length === 0) return '';
  const executable = tokens[0].replace(/\\/g, '/').split('/').at(-1).replace(/\.exe$/i, '').toLowerCase();
  if (['npm', 'pnpm', 'yarn', 'bun'].includes(executable)) {
    const selected = tokens.slice(0, executable === 'yarn' ? 2 : 3);
    selected[0] = executable;
    return selected.join(' ');
  }
  if (['dotnet', 'cargo', 'git', 'go', 'pytest', 'python', 'node'].includes(executable)) return `${executable} ${tokens[1]}`;
  return executable;
}

function normalizeCommand(value) {
  return value.trim().replace(/\s+/g, ' ').toLowerCase();
}

function isSensitive(value) {
  return SECRET_PATTERN.test(value) || (SECRET_WORD_PATTERN.test(value) && /(?:=|:|\s)\S+/i.test(value));
}

function shortText(value, limit = 300) {
  const normalized = value.replace(/\s+/g, ' ').trim();
  return normalized.length <= limit ? normalized : `${normalized.slice(0, limit - 1)}…`;
}

function extractErrorLine(output) {
  const lines = stripAnsi(output).split(/\r?\n/).map(line => line.trim()).filter(Boolean);
  const selected = [...lines].reverse().find(line => ERROR_PATTERN.test(line) && !isSensitive(line));
  return selected ? shortText(selected) : '';
}

function buildLesson(failure, successCommand, errorLine) {
  const failedBase = commandBase(failure.commandLine);
  const successBase = commandBase(successCommand);
  const title = `${failedBase || 'Terminal command'} recovered after failure`;
  const detail = errorLine ? ` The last error contained: ${errorLine}` : '';
  const cause = `A previous run of \`${failedBase}\` exited with code ${failure.exitCode} and the later run succeeded.${detail}`;
  const lesson = failure.commandLine === successCommand
    ? `When \`${failedBase}\` fails, inspect the reported error and verify the workspace fix before rerunning the same command.`
    : `When \`${failedBase}\` fails, use \`${successBase}\` with the resolved arguments after checking the error and workspace changes.`;
  return { title: shortText(title, 120), cause: shortText(cause, 700), lesson: shortText(lesson, 700) };
}

class TerminalLessonCapture {
  constructor(vscode, extensionPath, dependencies = {}) {
    this.vscode = vscode;
    this.extensionPath = extensionPath;
    this.coreClient = dependencies.coreClient ?? new KiokuCoreClient(extensionPath, vscode.workspace.workspaceFolders?.[0]?.uri.fsPath);
    this.failures = new Map();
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
    return this.vscode.workspace.getConfiguration('kioku').get('language', 'en');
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
    if (!this.enabled() || event.exitCode === undefined) return;
    const execution = event.execution;
    const commandLine = shortText(execution.commandLine?.value ?? '', 500);
    if (!commandLine || execution.commandLine?.confidence === 0 || isSensitive(commandLine)) return;
    const cwdUri = execution.cwd;
    if (!cwdUri || cwdUri.scheme !== 'file' || !cwdUri.fsPath) return;
    const base = commandBase(commandLine);
    if (!base) return;
    const key = `${cwdUri.fsPath}\0${normalizeCommand(base)}`;
    const outputTask = this.outputTasks.get(execution);
    const output = outputTask
      ? await Promise.race([outputTask, new Promise(resolve => setTimeout(() => resolve(''), 2000))])
      : '';

    if (event.exitCode !== 0) {
      this.failures.set(key, {
        commandLine,
        exitCode: event.exitCode,
        errorLine: extractErrorLine(output),
        cwd: cwdUri.fsPath,
        timestamp: Date.now(),
      });
      await this.adviseOnFailure(commandLine, extractErrorLine(output));
      return;
    }

    const failure = this.failures.get(key);
    this.failures.delete(key);
    if (!failure || Date.now() - failure.timestamp > RESOLUTION_WINDOW_MS) return;
    const lesson = buildLesson(failure, commandLine, failure.errorLine);
    const changedFiles = await this.tryGitChangedFiles(failure.cwd);
    const saved = await this.coreClient.saveLesson({
      title: lesson.title,
      outcome: 'failure',
      cause: lesson.cause,
      lesson: lesson.lesson,
      triggers: [base, failure.errorLine].filter(Boolean),
      files: changedFiles,
      scope: 'project',
    });
    if (!saved?.meta?.id) return;
    const savedPath = path.join(this.coreClient.projectDir || failure.cwd, 'lessons', saved.rel_path);
    const message = this.language() === 'ja'
      ? `kioku: 「${lesson.title}」を自動記憶しました。`
      : `kioku saved the terminal recovery lesson: ${lesson.title}`;
    const action = await this.vscode.window.showInformationMessage(message, 'Open', 'Undo');
    if (action === 'Open') {
      const document = await this.vscode.workspace.openTextDocument(this.vscode.Uri.file(savedPath));
      await this.vscode.window.showTextDocument(document, { preview: true });
    } else if (action === 'Undo') {
      await this.coreClient.invalidate(saved.meta.id, 'Automatic terminal capture undone by the user.', this.coreClient.projectDir);
    }
  }

  async adviseOnFailure(commandLine, errorSnippet) {
    if (!this.coreClient.matchContext || isSensitive(commandLine) || isSensitive(errorSnippet)) return;
    const matches = await this.coreClient.matchContext({ failedCommand: commandLine, errorSnippet }).catch(() => []);
    const lesson = matches[0];
    if (!lesson) return;
    const action = await this.vscode.window.showWarningMessage?.(
      `kioku has a prior lesson for this failure: ${lesson.title}`,
      'Open lesson',
    );
    if (action === 'Open lesson') {
      const filePath = path.join(lesson.directory, 'lessons', lesson.rel_path);
      const document = await this.vscode.workspace.openTextDocument?.(this.vscode.Uri.file(filePath));
      if (document) await this.vscode.window.showTextDocument(document, { preview: true });
    }
  }

  async tryGitChangedFiles(cwd) {
    try {
      const { stdout } = await execFileAsync('git', ['status', '--porcelain'], {
        cwd,
        timeout: 3000,
        windowsHide: true,
        maxBuffer: 1024 * 1024,
      });
      return stdout.split(/\r?\n/)
        .filter(line => line.trim().length > 3)
        .map(line => line.slice(3).trim().replace(/^"|"$/g, '').replace(/\\/g, '/'))
        .filter(file => !file.startsWith('.kioku/'))
        .slice(0, 100);
    } catch {
      return [];
    }
  }

  dispose() {
    this.failures.clear();
    for (const disposable of this.disposables) disposable.dispose();
    this.disposables.length = 0;
  }
}

function createTerminalLessonCapture(vscode, extensionPath, dependencies) {
  return new TerminalLessonCapture(vscode, extensionPath, dependencies);
}

module.exports = {
  TerminalLessonCapture,
  buildLesson,
  commandBase,
  createTerminalLessonCapture,
  extractErrorLine,
};
