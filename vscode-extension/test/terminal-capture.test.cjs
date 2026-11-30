const { test } = require('node:test');
const assert = require('node:assert/strict');
const { TerminalLessonCapture, commandBase, extractErrorLine } = require('../terminal-capture.cjs');

function fixture({ enabled = true, undo = false } = {}) {
  const events = {};
  const saves = [];
  const invalidations = [];
  const client = {
    projectDir: 'C:/workspace/demo/.kioku',
    async saveLesson(input) { saves.push(input); return { meta: { id: '01TEST' }, rel_path: 'lesson.md' }; },
    async invalidate(id, reason, directory) { invalidations.push({ id, reason, directory }); return { archived: true }; },
  };
  const vscode = {
    workspace: {
      workspaceFolders: [{ uri: { fsPath: 'C:/workspace/demo' } }],
      getConfiguration: () => ({ get: (key, fallback) => key === 'terminalAutoCapture' ? enabled : key === 'language' ? 'en' : fallback }),
    },
    window: {
      onDidStartTerminalShellExecution: listener => { events.start = listener; return { dispose() {} }; },
      onDidEndTerminalShellExecution: listener => { events.end = listener; return { dispose() {} }; },
      async showInformationMessage() { return undo ? 'Undo' : undefined; },
    },
  };
  const capture = new TerminalLessonCapture(vscode, 'C:/extension', { coreClient: client });
  return { capture, events, saves, invalidations };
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
  assert.match(saves[0].lesson, /npm run build/);
  assert.ok(saves[0].triggers.includes('npm run build'));

  await capture.onEnd({ execution: succeeded, exitCode: 0 });
  assert.equal(saves.length, 1);
  capture.dispose();
});

test('secret-bearing, low-confidence, and disabled executions are not saved', async () => {
  for (const sample of [
    { command: 'curl --token deadbeef https://localhost.invalid', confidence: 2 },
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
