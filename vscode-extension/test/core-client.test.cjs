const test = require('node:test');
const assert = require('node:assert/strict');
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
  await client.saveLesson({ title: 'Fix package', outcome: 'failure', cause: 'cause', lesson: 'lesson', triggers: [], files: [], scope: 'project' });
  assert.deepEqual(calls[0].args, ['list', '--dir', 'C:\\workspace\\demo\\.kioku']);
  assert.ok(calls.some(call => call.args[0] === 'search' && call.args.includes('--query')));
  assert.equal(search[0].directory, 'C:\\workspace\\demo\\.kioku');
  assert.ok(calls.some(call => call.args[0] === 'save-lesson'));
});
