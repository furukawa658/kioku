const { test } = require('node:test');
const assert = require('node:assert/strict');
const { TerminalLessonCapture } = require('../terminal-capture.cjs');

function normalize(value) {
  return String(value).trim().replace(/\s+/g, ' ').toLowerCase();
}

function fixture({ enabled = true, undo = false, matches = [], summarization = 'off', modelResponse } = {}) {
  const events = {};
  const saves = [];
  const invalidations = [];
  const warnings = [];
  const analyzed = [];
  const client = {
    projectDir: 'C:/workspace/demo/.kioku',
    async analyzeTerminalEvent(input) {
      analyzed.push(input);
      const ignored = ['git status', 'pwd'].includes(normalize(input.commandLine));
      const sensitive = /token|api[_-]?key|secret|password/i.test(input.commandLine);
      const capture = enabled && input.confidence !== 0 && !ignored && !sensitive;
      return {
        capture,
        key: `${input.cwd}\0${normalize(input.commandLine)}`,
        commandLine: input.commandLine,
        base: normalize(input.commandLine).startsWith('npm ') ? 'npm run build' : normalize(input.commandLine),
        errorLine: input.exitCode === 0 ? '' : 'Error: Cannot find module typescript',
        exitCode: input.exitCode,
        cwd: input.cwd,
      };
    },
    async prepareTerminalLesson(failure, success) {
      return {
        title: `${failure.base} recovered after failure`,
        cause: `The prior run failed: ${failure.errorLine}`,
        lesson: `Rerun ${success.base} after fixing the workspace.`,
        evidence: '- Rust evidence',
        source: 'terminal:rust-source',
        triggers: [failure.base, failure.errorLine].filter(Boolean),
        files: ['src/a.ts'],
      };
    },
    async saveLesson(input) { saves.push(input); return { meta: { id: '01TEST' }, rel_path: 'lesson.md' }; },
    async invalidate(id, reason, directory) { invalidations.push({ id, reason, directory }); return { archived: true }; },
    async matchContext() { return matches; },
  };
  const vscode = {
    workspace: {
      workspaceFolders: [{ uri: { fsPath: 'C:/workspace/demo' } }],
      getConfiguration: () => ({ get: (key, fallback) => key === 'terminalAutoCapture'
        ? enabled
        : key === 'language'
          ? 'en'
          : key === 'terminalCaptureSummarization'
            ? summarization
            : fallback }),
    },
    window: {
      onDidStartTerminalShellExecution: listener => { events.start = listener; return { dispose() {} }; },
      onDidEndTerminalShellExecution: listener => { events.end = listener; return { dispose() {} }; },
      async showInformationMessage() { return undo ? 'Undo' : undefined; },
      async showWarningMessage(message) { warnings.push(message); return undefined; },
    },
    commands: { async executeCommand() {} },
    Uri: { file(value) { return { fsPath: value }; } },
    LanguageModelChatMessage: { User(text) { return { text }; } },
    lm: modelResponse === undefined ? undefined : {
      async selectChatModels() {
        return [{ async sendRequest() { return { text: (async function* () { yield modelResponse; })() }; } }];
      },
    },
  };
  const capture = new TerminalLessonCapture(vscode, 'C:/extension', { coreClient: client });
  return { capture, events, saves, invalidations, warnings, analyzed };
}

function execution(commandLine, output, confidence = 2) {
  return {
    commandLine: { value: commandLine, confidence },
    cwd: { scheme: 'file', fsPath: 'C:/workspace/demo' },
    read: async function* () { yield output; },
  };
}

test('a failed command followed by the same command succeeding is saved once', async () => {
  const { capture, events, saves } = fixture();
  const failed = execution('npm run build -- --verbose', 'Error: Cannot find module typescript');
  events.start({ execution: failed });
  await capture.onEnd({ execution: failed, exitCode: 1 });
  const succeeded = execution('npm run build -- --verbose', 'Build succeeded');
  events.start({ execution: succeeded });
  await capture.onEnd({ execution: succeeded, exitCode: 0 });
  assert.equal(saves.length, 1);
  assert.equal(saves[0].source, 'terminal:rust-source');
  assert.deepEqual(saves[0].files, ['src/a.ts']);
  await capture.onEnd({ execution: succeeded, exitCode: 0 });
  assert.equal(saves.length, 1);
  capture.dispose();
});

test('a different command argument set is not treated as resolution', async () => {
  const { capture, saves } = fixture();
  await capture.onEnd({ execution: execution('npm test -- tests/a.test.ts', 'Error: a failed'), exitCode: 1 });
  await capture.onEnd({ execution: execution('npm test -- tests/b.test.ts', 'b passed'), exitCode: 0 });
  assert.equal(saves.length, 0);
  capture.dispose();
});

test('disabled and secret-bearing executions do not save', async () => {
  const disabled = fixture({ enabled: false });
  await disabled.capture.onEnd({ execution: execution('npm run build', 'Error: build failed'), exitCode: 1 });
  await disabled.capture.onEnd({ execution: execution('npm run build', 'done'), exitCode: 0 });
  assert.equal(disabled.saves.length, 0);

  const secret = fixture();
  await secret.capture.onEnd({ execution: execution('curl --token deadbeef https://localhost.invalid', 'Error: failed'), exitCode: 1 });
  await secret.capture.onEnd({ execution: execution('curl --token deadbeef https://localhost.invalid', 'done'), exitCode: 0 });
  assert.equal(secret.saves.length, 0);
});

test('Copilot summarization falls back deterministically', async () => {
  const fallback = { title: 'fallback title', cause: 'fallback cause', lesson: 'fallback lesson', evidence: 'fallback evidence', files: [] };
  const invalid = fixture({ summarization: 'copilot', modelResponse: 'not json' });
  assert.equal((await invalid.capture.extractWithCopilot(
    { commandLine: 'npm run build', exitCode: 1, errorLine: 'Error: failed' },
    { commandLine: 'npm run build' },
    fallback,
  )).title, 'fallback title');

  const valid = fixture({ summarization: 'copilot', modelResponse: JSON.stringify({ title: 'short title', cause: 'root cause', lesson: 'reusable lesson', evidence: 'proof' }) });
  assert.equal((await valid.capture.extractWithCopilot(
    { commandLine: 'npm run build', exitCode: 1, errorLine: 'Error: failed' },
    { commandLine: 'npm run build' },
    fallback,
  )).title, 'short title');
});

test('the same terminal warning is cooled down and Undo invalidates the lesson', async () => {
  const lesson = { meta: { id: '01LESSON' }, title: 'Known fix', cause: 'cause', lesson: 'lesson', directory: 'C:/workspace/demo/.kioku', rel_path: 'known.md' };
  const warned = fixture({ matches: [lesson] });
  for (let attempt = 0; attempt < 2; attempt += 1) {
    await warned.capture.onEnd({ execution: execution('npm run build', 'Error: failed'), exitCode: 1 });
  }
  assert.equal(warned.warnings.length, 1);

  const undone = fixture({ undo: true });
  await undone.capture.onEnd({ execution: execution('cargo check', 'Error: unresolved import'), exitCode: 1 });
  await undone.capture.onEnd({ execution: execution('cargo check', 'Finished'), exitCode: 0 });
  assert.deepEqual(undone.invalidations, [{
    id: '01TEST',
    reason: 'Automatic terminal capture undone by the user.',
    directory: 'C:/workspace/demo/.kioku',
  }]);
});
