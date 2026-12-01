async function seedLessonsFromGit(client, workspaceRoot) {
  if (!workspaceRoot) return { seeded: 0, skipped: 0 };
  try {
    return await client.seedGitHistory();
  } catch {
    return { seeded: 0, skipped: 0 };
  }
}

module.exports = { seedLessonsFromGit };
