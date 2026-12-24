const { test } = require('node:test');
const assert = require('node:assert/strict');
const { TerminalLessonCapture } = require('../terminal-capture.cjs');
const { notificationMessages } = require('../localization.cjs');
const { showTimedMessage } = require('../timed-notification.cjs');

function normalize(value) {
  return String(value).trim().replace(/\s+/g, ' ').toLowerCase();
}

function fixture({ enabled = true, undo = false, matches = [], summarization = 'off', modelResponse, language = 'en', interfaceLanguage = 'en', preparedLesson } = {}) {
  const events = {};
  const saves = [];
  const invalidations = [];
  const informations = [];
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
      return preparedLesson ?? {
        title: `${failure.base} recovered after failure`,
        cause: `The prior run failed because ${failure.errorLine}; the succeeding changes are in src/a.ts.`,
        lesson: `Before rerunning ${success.base}, check src/a.ts for the missing TypeScript import.`,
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
          ? language
          : key === 'terminalCaptureSummarization'
            ? summarization
            : fallback }),
    },
    env: { language: interfaceLanguage },
    window: {
      onDidStartTerminalShellExecution: listener => { events.start = listener; return { dispose() {} }; },
      onDidEndTerminalShellExecution: listener => { events.end = listener; return { dispose() {} }; },
      async showInformationMessage(message, ...actions) {
        informations.push({ message, actions });
        return undo ? actions[1] : undefined;
      },
      async showWarningMessage(message, ...actions) {
        warnings.push({ message, actions });
        return undefined;
      },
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
  return { capture, events, saves, invalidations, informations, warnings, analyzed };
}

function execution(commandLine, output, confidence = 2) {
  return {
    commandLine: { value: commandLine, confidence },
    cwd: { scheme: 'file', fsPath: 'C:/workspace/demo' },
    read: async function* () { yield output; },
  };
}

test('Fixstash notifications hide after the configured timeout', async () => {
  const hidden = [];
  let resolveMessage;
  const vscode = {
    workspace: { getConfiguration: () => ({ get: (_key, fallback) => 10 }) },
    window: { showInformationMessage: () => new Promise(resolve => { resolveMessage = resolve; }) },
    commands: { async executeCommand(command) { hidden.push(command); } },
  };

  const notification = showTimedMessage(vscode, 'showInformationMessage', 'Test');
  await new Promise(resolve => setTimeout(resolve, 30));
  assert.deepEqual(hidden, ['notifications.hideToasts']);
  resolveMessage();
  await notification;
});

test('automatic notification language follows the VS Code UI language', () => {
  const cases = [
    ['ja', 'ja'],
    ['ja-jp', 'ja'],
    ['zh-cn', 'zh'],
    ['zh-tw', 'zh'],
    ['es', 'es'],
    ['es-mx', 'es'],
    ['fr', 'en'],
  ];
  for (const [interfaceLanguage, expected] of cases) {
    const { capture } = fixture({ language: 'auto', interfaceLanguage });
    assert.equal(capture.language(), expected, interfaceLanguage);
    capture.dispose();
  }
});

test('notification text and actions are available in every supported language', () => {
  assert.equal(notificationMessages('en').open, 'Open');
  assert.match(notificationMessages('en').configurationCopied, /^Fixstash/);
  assert.match(notificationMessages('ja').configurationCopied, /コピーしました/);
  assert.equal(notificationMessages('zh').undo, '撤销');
  assert.match(notificationMessages('es').priorLesson('ejemplo'), /ejemplo/);
});

test('terminal popups and actions use the selected UI language', async () => {
  const lesson = { meta: { id: '01LESSON' }, title: 'Known fix', cause: 'cause', lesson: 'lesson', directory: 'C:/workspace/demo/.kioku', rel_path: 'known.md' };
  const warned = fixture({ language: 'auto', interfaceLanguage: 'zh-cn', matches: [lesson] });
  await warned.capture.onEnd({ execution: execution('npm run build', 'Error: failed'), exitCode: 1 });
  assert.match(warned.warnings[0].message, /既有经验/);
  assert.equal(warned.warnings[0].actions[1], '打开经验');

  const saved = fixture({ language: 'auto', interfaceLanguage: 'es-mx' });
  await saved.capture.onEnd({ execution: execution('cargo check', 'Error: unresolved import'), exitCode: 1 });
  await saved.capture.onEnd({ execution: execution('cargo check', 'Finished'), exitCode: 0 });
  assert.match(saved.informations[0].message, /recuperación del terminal/);
  assert.deepEqual(saved.informations[0].actions, ['Abrir', 'Deshacer']);
});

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

test('a generic terminal recovery without an actionable lesson is not saved', async () => {
  const { capture, saves } = fixture({
    preparedLesson: {
      title: 'npm run build recovered after failure',
      cause: 'A previous run failed and the later run succeeded.',
      lesson: 'Inspect the reported error and verify the workspace fix before rerunning the same command.',
      evidence: '- Failed command: `npm run build` (exit 1)',
      source: 'terminal:generic',
      triggers: ['npm run build'],
      files: [],
    },
  });
  await capture.onEnd({ execution: execution('npm run build', 'Error: failed'), exitCode: 1 });
  await capture.onEnd({ execution: execution('npm run build', 'Build succeeded'), exitCode: 0 });
  assert.equal(saves.length, 0);
  capture.dispose();
});

test('a recovery touching too many files is not saved', async () => {
  const { capture, saves } = fixture({
    preparedLesson: {
      title: 'build recovery',
      cause: 'A focused resolver error occurred.',
      lesson: 'Correct the resolver export before rebuilding.',
      evidence: '- Failed then succeeded',
      source: 'terminal:oversized',
      triggers: ['npm run build'],
      files: Array.from({ length: 21 }, (_, index) => `src/file-${index}.ts`),
    },
  });
  await capture.onEnd({ execution: execution('npm run build', 'Error: failed'), exitCode: 1 });
  await capture.onEnd({ execution: execution('npm run build', 'Build succeeded'), exitCode: 0 });
  assert.equal(saves.length, 0);
  capture.dispose();
});

test('expired failures are pruned during later terminal events', async () => {
  const { capture } = fixture();
  capture.failures.set('expired', { timestamp: Date.now() - (31 * 60 * 1000) });
  capture.failures.set('recent', { timestamp: Date.now() });
  await capture.onEnd({ execution: execution('pwd', ''), exitCode: 0 });
  assert.deepEqual([...capture.failures.keys()], ['recent']);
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

  const undone = fixture({ undo: true, language: 'auto', interfaceLanguage: 'ja' });
  await undone.capture.onEnd({ execution: execution('cargo check', 'Error: unresolved import'), exitCode: 1 });
  await undone.capture.onEnd({ execution: execution('cargo check', 'Finished'), exitCode: 0 });
  assert.deepEqual(undone.invalidations, [{
    id: '01TEST',
    reason: 'Automatic terminal capture undone by the user.',
    directory: 'C:/workspace/demo/.kioku',
  }]);
});
