const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { KiokuCoreClient } = require('../core-client.cjs');

test('Rust client sends list, search and save commands with project scope', async () => {
  const calls = [];
  const client = new KiokuCoreClient('C:/extension', 'C:/workspace/demo', {
    executable: 'C:/extension/bin/kioku-core.exe',
    execFile: async (exe, args) => {
      calls.push({ exe, args });
      const stdout = args[0] === 'list' ? '[]'
        : args[0] === 'search' ? '[[2,{"meta":{"id":"x"}}]]'
          : '{"meta":{"id":"saved"},"rel_path":"saved.md"}';
      return { stdout };
    },
  });
  await client.list();
  const search = await client.search('package');
  await client.saveLesson({ title: 'Fix package', outcome: 'failure', cause: 'cause', lesson: 'lesson', evidence: '- Command: npm run build', source: 'terminal:abc', triggers: [], files: [], scope: 'project' });
  const projectDir = path.join('C:/workspace/demo', '.kioku');
  assert.deepEqual(calls[0].args, ['list', '--dir', projectDir]);
  assert.ok(calls.some(call => call.args[0] === 'search' && call.args.includes('--query')));
  assert.equal(search[0].directory, projectDir);
  const save = calls.find(call => call.args[0] === 'save-lesson').args;
  assert.ok(save.includes('--evidence'));
  assert.ok(save.includes('--source'));
  assert.ok(save.includes('terminal:abc'));
});
