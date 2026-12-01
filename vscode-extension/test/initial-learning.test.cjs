const test = require('node:test');
const assert = require('node:assert/strict');
const { seedLessonsFromGit } = require('../initial-learning.cjs');

test('initial learning delegates Git history seeding to the Rust core', async () => {
  let calls = 0;
  const result = await seedLessonsFromGit({
    async seedGitHistory() {
      calls += 1;
      return { seeded: 3, skipped: 1 };
    },
  }, 'C:/workspace/demo');
  assert.deepEqual(result, { seeded: 3, skipped: 1 });
  assert.equal(calls, 1);
});

test('initial learning is unavailable when there is no workspace or core failure', async () => {
  assert.deepEqual(await seedLessonsFromGit({}, undefined), { seeded: 0, skipped: 0 });
  assert.deepEqual(await seedLessonsFromGit({
    async seedGitHistory() { throw new Error('git unavailable'); },
  }, 'C:/workspace/demo'), { seeded: 0, skipped: 0 });
});
