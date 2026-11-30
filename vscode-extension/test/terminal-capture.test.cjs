const { test } = require('node:test');
const assert = require('node:assert/strict');
const { TerminalLessonCapture, commandBase, extractErrorLine } = require('../terminal-capture.cjs');

function fixture({ enabled = true, undo = false, matches = [], summarization = 'off', modelResponse } = {}) {
  const events = {};
  const saves = [];
  const invalidations = [];
  const warnings = [];
  const client = {
    projectDir: 'C:/workspace/demo/.kioku',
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
  return { capture, events, saves, invalidations, warnings };
}

function execution(commandLine, output, confidence = 2) {
  return {
    commandLine: { value: commandLine, confidence },
    cwd: { scheme: 'file', fsPath: 'C:/workspace/demo' },
    read: async function* () { yield output; },
  };
}

test('command bases preserve the build or test task while dropping trailing options', () => {
  assert.equal(commandBase('npm run build -- --watch'), 'npm run build');
  assert.equal(commandBase('dotnet test ./Demo.Tests --no-restore'), 'dotnet test');
  assert.equal(commandBase('C:\\Tools\\cargo.exe check --all'), 'cargo check');
});

test('error extraction uses the final useful line and never selects a secret', () => {
  assert.equal(extractErrorLine('normal\r\nerror: token=abc123\r\nError: Cannot find module typescript'), 'Error: Cannot find module typescript');
});

test('a failed command followed by the same command succeeding is saved once', async () => {
  const { capture, events, saves } = fixture();
  const failed = execution('npm run build -- --verbose', '\u001b[31mError: Cannot find module typescript\u001b[0m');
  events.start({ execution: failed });
  await capture.onEnd({ execution: failed, exitCode: 1 });

  const succeeded = execution('npm run build -- --verbose', 'Build succeeded');
  events.start({ execution: succeeded });
  await capture.onEnd({ execution: succeeded, exitCode: 0 });
  assert.equal(saves.length, 1);
  assert.equal(saves[0].scope, 'project');
  assert.equal(saves[0].outcome, 'failure');
  assert.match(saves[0].cause, /Cannot find module typescript/);
  assert.match(saves[0].evidence, /exit 1/);
  assert.match(saves[0].source, /^terminal:/);
  assert.match(saves[0].lesson, /npm run build/);
  assert.ok(saves[0].triggers.includes('npm run build'));

  await capture.onEnd({ execution: succeeded, exitCode: 0 });
  assert.equal(saves.length, 1);
  capture.dispose();
});

test('a different command argument set is not treated as the resolution', async () => {
  const { capture, saves } = fixture();
  await capture.onEnd({ execution: execution('npm test -- tests/a.test.ts', 'Error: a failed'), exitCode: 1 });
  await capture.onEnd({ execution: execution('npm test -- tests/b.test.ts', 'b passed'), exitCode: 0 });
  assert.equal(saves.length, 0);
  capture.dispose();
});

test('secret-bearing, low-confidence, and disabled executions are not saved', async () => {
  for (const sample of [
    { command: 'curl --token deadbeef https://localhost.invalid', confidence: 2 },
    { command: 'OPENAI_API_KEY=deadbeef npm test', confidence: 2 },
    { command: '$env:AWS_ACCESS_KEY_ID="deadbeef"; npm test', confidence: 2 },
    { command: 'npm run build', confidence: 0 },
  ]) {
    const { capture, saves } = fixture();
    const failed = execution(sample.command, 'Error: request failed', sample.confidence);
    await capture.onEnd({ execution: failed, exitCode: 1 });
    await capture.onEnd({ execution: failed, exitCode: 0 });
    assert.equal(saves.length, 0);
    capture.dispose();
  }

  const { capture, saves } = fixture({ enabled: false });
  const failed = execution('npm run build', 'Error: build failed');
  await capture.onEnd({ execution: failed, exitCode: 1 });
  await capture.onEnd({ execution: failed, exitCode: 0 });
  assert.equal(saves.length, 0);
  capture.dispose();
});

test('optional Copilot summarization falls back deterministically', async () => {
  const invalid = fixture({ summarization: 'copilot', modelResponse: 'not json' });
  const extracted = await invalid.capture.extractWithCopilot(
    { commandLine: 'npm run build', exitCode: 1, errorLine: 'Error: build failed', cwd: 'C:/workspace/demo' },
    'npm run build',
    { changedFiles: ['src/a.ts'], diffSnippet: '+const fixed = true;' },
    { title: 'fallback title', cause: 'fallback cause', lesson: 'fallback lesson', evidence: 'fallback evidence' },
  );
  assert.equal(extracted.title, 'fallback title');

  const valid = fixture({
    summarization: 'copilot',
    modelResponse: JSON.stringify({ title: 'short title', cause: 'root cause', lesson: 'reusable lesson', evidence: 'proof' }),
  });
  const summarized = await valid.capture.extractWithCopilot(
    { commandLine: 'npm run build', exitCode: 1, errorLine: 'Error: build failed', cwd: 'C:/workspace/demo' },
    'npm run build',
    { changedFiles: ['src/a.ts'], diffSnippet: '+const fixed = true;' },
    { title: 'fallback title', cause: 'fallback cause', lesson: 'fallback lesson', evidence: 'fallback evidence' },
  );
  assert.equal(summarized.title, 'short title');
  invalid.capture.dispose();
  valid.capture.dispose();
});

test('the same terminal lesson warning is cooled down', async () => {
  const lesson = { meta: { id: '01LESSON' }, title: 'Known fix', cause: 'cause', lesson: 'lesson', directory: 'C:/workspace/demo/.kioku', rel_path: 'known.md' };
  const { capture, warnings } = fixture({ matches: [lesson] });
  for (let attempt = 0; attempt < 2; attempt += 1) {
    await capture.onEnd({ execution: execution('npm run build', 'Error: failed'), exitCode: 1 });
  }
  assert.equal(warnings.length, 1);
  capture.dispose();
});

test('ignored routine commands are not captured', async () => {
  for (const command of ['git status', 'pwd', 'echo ready']) {
    const { capture, saves } = fixture();
    await capture.onEnd({ execution: execution(command, 'Error: routine command failed'), exitCode: 1 });
    await capture.onEnd({ execution: execution(command, 'done'), exitCode: 0 });
    assert.equal(saves.length, 0);
    capture.dispose();
  }
});

test('Undo invalidates the automatically saved memory', async () => {
  const { capture, invalidations } = fixture({ undo: true });
  const failed = execution('cargo check', 'Error: unresolved import');
  await capture.onEnd({ execution: failed, exitCode: 1 });
  await capture.onEnd({ execution: execution('cargo check', 'Finished'), exitCode: 0 });
  assert.deepEqual(invalidations, [{
    id: '01TEST',
    reason: 'Automatic terminal capture undone by the user.',
    directory: 'C:/workspace/demo/.kioku',
  }]);
  capture.dispose();
});
