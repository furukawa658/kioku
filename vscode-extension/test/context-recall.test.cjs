const test = require('node:test');
const assert = require('node:assert/strict');
const { KiokuQuickFixProvider, lessonFilePath } = require('../context-recall.cjs');

test('diagnostic quick fixes use matching Markdown lessons', async () => {
  const lesson = {
    meta: { id: '01TEST' }, title: 'Fix package', cause: 'Missing flag', lesson: 'Use --no-dependencies',
    directory: 'C:/workspace/.kioku', rel_path: 'lesson.md',
  };
  const vscode = {
    CodeActionKind: { QuickFix: 'quickfix' },
    DiagnosticSeverity: { Error: 0, Warning: 1 },
    CodeAction: class { constructor(title, kind) { this.title = title; this.kind = kind; } },
    workspace: { asRelativePath: () => 'package.json' },
  };
  const client = { matchContext: async () => [lesson] };
  const provider = new KiokuQuickFixProvider(vscode, client);
  const actions = await provider.provideCodeActions({ uri: 'uri' }, {}, {
    diagnostics: [{ severity: 0, source: 'npm', message: 'Cannot find package', range: { start: { line: 0 } } }],
  });
  assert.equal(actions.length, 2);
  assert.match(actions[0].title, /^Fixstash:/);
  assert.match(actions[1].title, /^Fixstash:/);
  assert.equal(actions[0].command.command, 'kioku.openLessonFile');
  assert.equal(actions[1].command.command, 'kioku.applyLessonInChat');
  assert.match(lessonFilePath(lesson), /lesson\.md$/);
});
