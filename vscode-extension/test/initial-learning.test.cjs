const test = require('node:test');
const assert = require('node:assert/strict');
const { parseCommits, seedLessonsFromGit } = require('../initial-learning.cjs');

const SHA1 = '1111111111111111111111111111111111111111';
const SHA2 = '2222222222222222222222222222222222222222';
const SHA3 = '3333333333333333333333333333333333333333';

test('git history parser keeps only relevant commits and caps the seed at ten', () => {
  const records = [
    `${SHA1}\x1ffeat: unrelated\x1e`,
    `${SHA2}\x1ffix(core): preserve source id\x1e`,
    `${SHA3}\x1frevert: restore package gate\x1e`,
  ].join('');
  assert.deepEqual(parseCommits(records), [
    { sha: SHA2, subject: 'fix(core): preserve source id' },
    { sha: SHA3, subject: 'revert: restore package gate' },
  ]);
});

test('initial learning seeds fix commits with stable source keys', async () => {
  const saves = [];
  const run = async (_exe, args) => ({
    stdout: args[0] === 'log'
      ? `${SHA2}\x1ffix(core): preserve source id\x1e`
      : 'src/store.rs\nsrc/main.rs\n',
  });
  const result = await seedLessonsFromGit({
    async saveLesson(input) {
      saves.push(input);
      return { meta: { id: '01SEED' }, rel_path: 'seed.md' };
    },
  }, 'C:/workspace/demo', { execFile: run });
  assert.deepEqual(result, { seeded: 1, skipped: 0 });
  assert.equal(saves.length, 1);
  assert.equal(saves[0].source, `git-commit:${SHA2}`);
  assert.match(saves[0].evidence, /src\/store\.rs/);
  assert.deepEqual(saves[0].files, ['src/store.rs', 'src/main.rs']);
});
