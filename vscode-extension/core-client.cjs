const { execFile, spawn } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { promisify } = require('node:util');

const execFileAsync = promisify(execFile);

function resolveCoreExecutable(extensionPath, platform = process.platform) {
  const override = process.env.KIOKU_RUST_MCP_EXE?.trim();
  if (override) return override;
  return path.join(extensionPath, 'bin', platform === 'win32' ? 'kioku-core.exe' : 'kioku-core');
}

class KiokuCoreClient {
  constructor(extensionPath, workspaceRoot, dependencies = {}) {
    this.extensionPath = extensionPath;
    this.workspaceRoot = workspaceRoot;
    this.projectDir = workspaceRoot ? path.join(workspaceRoot, '.kioku') : undefined;
    this.userDir = path.join(os.homedir(), '.kioku');
    this.executable = dependencies.executable || resolveCoreExecutable(extensionPath);
    this.execFile = dependencies.execFile || execFileAsync;
    this.runJson = dependencies.runJson;
  }

  async run(args, cwd = this.workspaceRoot || os.homedir()) {
    const { stdout } = await this.execFile(this.executable, args, {
      cwd,
      windowsHide: true,
      timeout: 10000,
      maxBuffer: 2 * 1024 * 1024,
    });
    const text = String(stdout).trim();
    return text ? JSON.parse(text) : null;
  }

  async input(args, input, cwd = this.workspaceRoot || os.homedir()) {
    if (this.runJson) return this.runJson(args, input, cwd);
    return new Promise((resolve, reject) => {
      const child = spawn(this.executable, args, { cwd, windowsHide: true, stdio: ['pipe', 'pipe', 'pipe'] });
      let stdout = '';
      let stderr = '';
      child.stdout.setEncoding('utf8');
      child.stderr.setEncoding('utf8');
      child.stdout.on('data', chunk => { stdout += chunk; });
      child.stderr.on('data', chunk => { stderr += chunk; });
      child.on('error', reject);
      child.on('close', code => {
        if (code !== 0) return reject(new Error(stderr.trim() || `kioku-core exited with code ${code}`));
        try {
          const text = stdout.trim();
          resolve(text ? JSON.parse(text) : null);
        } catch (error) {
          reject(error);
        }
      });
      child.stdin.end(JSON.stringify(input));
    });
  }

  async analyzeTerminalEvent(input) {
    return this.input(['terminal-event'], input);
  }

  async prepareTerminalLesson(failure, success) {
    return this.input(['prepare-terminal-lesson'], { failure, success });
  }

  async seedGitHistory() {
    if (!this.workspaceRoot || !this.projectDir) return { seeded: 0, skipped: 0 };
    return this.run(['seed-git', '--workspace-dir', this.workspaceRoot, '--target-dir', this.projectDir]);
  }

  async list() {
    const scopes = [this.projectDir, this.userDir].filter(Boolean);
    const rows = await Promise.all(scopes.map(async directory => {
      const lessons = await this.run(['list', '--dir', directory]);
      return (lessons || []).map(lesson => ({ ...lesson, directory }));
    }));
    return rows.flat();
  }

  async search(query, limit = 20) {
    const scopes = [this.projectDir, this.userDir].filter(Boolean);
    const results = await Promise.all(scopes.map(async directory => {
      const hits = await this.run(['search', '--dir', directory, '--query', query, '--limit', String(limit)]);
      return (hits || []).map(([score, lesson]) => [score, { ...lesson, directory }]);
    }));
    return results.flatMap(value => value || []).sort((left, right) => right[0] - left[0]).slice(0, limit).map(([, lesson]) => lesson);
  }

  async matchContext({ activeFiles = [], failedCommand = '', errorSnippet = '' } = {}) {
    const scopes = [this.projectDir, this.userDir].filter(Boolean);
    const results = await Promise.all(scopes.map(async directory => {
      const args = ['match-context', '--dir', directory, '--json'];
      if (activeFiles.length) args.push('--files', activeFiles.join(','));
      if (failedCommand) args.push('--command', failedCommand);
      if (errorSnippet) args.push('--error', errorSnippet.slice(0, 2000));
      const lessons = await this.run(args);
      return (lessons || []).map(lesson => ({ ...lesson, directory }));
    }));
    const seen = new Set();
    return results.flatMap(value => value || []).filter(lesson => {
      if (seen.has(lesson.meta.id)) return false;
      seen.add(lesson.meta.id);
      return true;
    });
  }

  async saveLesson(input) {
    const directory = input.scope === 'user' || !this.projectDir ? this.userDir : this.projectDir;
    const args = [
      'save-lesson', '--dir', directory,
      '--title', input.title,
      '--outcome', input.outcome || 'failure',
      '--cause', input.cause,
      '--lesson', input.lesson,
      '--evidence', input.evidence || '',
      '--scope', input.scope || (this.projectDir ? 'project' : 'user'),
    ];
    if (input.source) args.push('--source', input.source);
    for (const trigger of input.triggers || []) args.push('--trigger', trigger);
    for (const file of input.files || []) args.push('--file', file);
    return this.run(args);
  }

  async invalidate(id, reason, directory) {
    return this.run(['invalidate', '--dir', directory || this.projectDir || this.userDir, '--id', id, '--reason', reason]);
  }

  ensureExecutable() {
    if (!fs.existsSync(this.executable)) throw new Error(`kioku core binary is missing: ${this.executable}`);
    if (process.platform !== 'win32') fs.chmodSync(this.executable, 0o755);
  }
}

module.exports = { KiokuCoreClient, resolveCoreExecutable };
