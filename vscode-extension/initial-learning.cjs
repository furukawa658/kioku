const { execFile } = require('node:child_process');
const { promisify } = require('node:util');

const execFileAsync = promisify(execFile);
const FIX_PATTERN = /\b(?:fix|fixed|bug|revert|hotfix)\b|修正|不具合|障害/i;

function parseCommits(stdout) {
  return String(stdout)
    .split('\u001e')
    .map(record => record.trim())
    .filter(Boolean)
    .map(record => {
      const [sha = '', subject = ''] = record.split('\u001f');
      return { sha, subject: subject.trim() };
    })
    .filter(commit => /^[0-9a-f]{40}$/i.test(commit.sha) && FIX_PATTERN.test(commit.subject))
    .slice(0, 10);
}

async function seedLessonsFromGit(client, workspaceRoot, dependencies = {}) {
  if (!workspaceRoot) return { seeded: 0, skipped: 0 };
  const run = dependencies.execFile || execFileAsync;
  let commits;
  try {
    const { stdout } = await run('git', [
      'log', '--no-merges', '-n', '80', '--format=%H%x1f%s%x1e',
    ], { cwd: workspaceRoot, timeout: 3000, windowsHide: true, maxBuffer: 1024 * 1024 });
    commits = parseCommits(stdout);
  } catch {
    return { seeded: 0, skipped: 0 };
  }

  let seeded = 0;
  let skipped = 0;
  for (const commit of commits) {
    let files = [];
    try {
      const { stdout } = await run('git', ['show', '--format=', '--name-only', commit.sha], {
        cwd: workspaceRoot, timeout: 3000, windowsHide: true, maxBuffer: 512 * 1024,
      });
      files = String(stdout).split(/\r?\n/).map(line => line.trim().replace(/\\/g, '/')).filter(Boolean).slice(0, 50);
    } catch {
      skipped += 1;
      continue;
    }
    const saved = await client.saveLesson({
      title: commit.subject,
      outcome: 'success',
      cause: `Commit ${commit.sha} addressed a previously failing behavior in this repository.`,
      lesson: `When changing ${files.length ? files.map(file => `\`${file}\``).join(', ') : 'similar repository files'}, review this fix before repeating the same approach.`,
      evidence: [`- Commit: ${commit.sha}`, ...(files.length ? [`- Modified files: ${files.join(', ')}`] : [])].join('\n'),
      source: `git-commit:${commit.sha}`,
      triggers: [commit.subject, ...files],
      files,
      scope: 'project',
    });
    if (saved?.meta?.id) seeded += 1;
  }
  return { seeded, skipped };
}

module.exports = { FIX_PATTERN, parseCommits, seedLessonsFromGit };
