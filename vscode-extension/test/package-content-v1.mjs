import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { stat } from 'node:fs/promises';

const require = createRequire(import.meta.url);
const yauzl = require('yauzl');
const archive = process.argv[2];
if (!archive) throw new Error('Pass the VSIX path.');
const archiveBytes = (await stat(archive)).size;
const entries = new Map();
await new Promise((resolve, reject) => {
  yauzl.open(archive, { lazyEntries: true }, (error, zip) => {
    if (error) return reject(error);
    zip.on('error', reject);
    zip.on('end', resolve);
    zip.on('entry', entry => {
      if (entry.fileName.endsWith('/')) return zip.readEntry();
      zip.openReadStream(entry, (streamError, stream) => {
        if (streamError) return reject(streamError);
        const chunks = [];
        stream.on('error', reject);
        stream.on('data', chunk => chunks.push(chunk));
        stream.on('end', () => { entries.set(entry.fileName, Buffer.concat(chunks)); zip.readEntry(); });
      });
    });
    zip.readEntry();
  });
});

const required = [
  'extension/extension-v1.cjs', 'extension/core-client.cjs', 'extension/mcp-provider.cjs',
  'extension/terminal-capture.cjs', 'extension/context-recall.cjs', 'extension/initial-learning.cjs',
  'extension/media/sidebar-v1.html', 'extension/media/sidebar-v1.css', 'extension/media/sidebar-v1.js',
];
for (const name of required) assert.ok(entries.has(name), `Missing ${name}`);
const legacyName = ['claude', 'mem'].join('-');
for (const forbidden of ['runtime/', '/node_modules/', '/test/', '.db', legacyName, 'worker-service', 'onnxruntime']) {
  assert.ok(![...entries.keys()].some(name => name.includes(forbidden)), `Forbidden package entry: ${forbidden}`);
}
const pkg = JSON.parse(entries.get('extension/package.json'));
assert.equal(pkg.version, '1.2.2');
assert.equal(pkg.name, 'kioku-search');
assert.equal(pkg.publisher, 'ShunsukeF');
assert.equal(pkg.displayName, 'Fixstash: AI Error Memory & Quick Fix');
assert.match(pkg.description, /error fixes|terminal fixes/i);
assert.equal(pkg.main, './extension-v1.cjs');
assert.equal(pkg.extensionKind[0], 'workspace');
assert.equal(pkg.contributes.configuration.properties['kioku.terminalAutoCapture'].default, true);
assert.equal(pkg.contributes.mcpServerDefinitionProviders[0].id, 'kioku.local');
assert.equal(pkg.contributes.commands.find(command => command.command === 'kioku.seedLessonsFromGit').title, 'Fixstash: Seed Lessons from Git History');
const readmeEntry = [...entries.keys()].find(name => name.toLowerCase() === 'extension/readme.md');
assert.ok(readmeEntry, 'Missing extension/README.md');
const readme = entries.get(readmeEntry).toString();
assert.match(readme, /^# Fixstash: Error-Fix Memory for AI Agents$/m);
assert.match(readme, /ShunsukeF\.kioku-search/);
assert.ok(archiveBytes <= 50 * 1024 * 1024, `VSIX too large: ${archiveBytes}`);
const manifest = entries.get('extension.vsixmanifest').toString();
const target = manifest.match(/TargetPlatform="([a-z0-9-]+)"/)?.[1];
assert.ok(['win32-x64', 'darwin-x64', 'darwin-arm64', 'linux-x64', 'linux-arm64'].includes(target), `Unexpected target ${target}`);
const os = target.split('-')[0];
const binary = os === 'win32' ? 'extension/bin/kioku-core.exe' : 'extension/bin/kioku-core';
const content = entries.get(binary);
assert.ok(content, `Missing ${binary}`);
const magic = content.subarray(0, 4).toString('hex');
const valid = os === 'win32' ? magic.startsWith('4d5a') : os === 'darwin'
  ? ['cffaedfe', 'cafebabe', 'bebafeca'].some(prefix => magic.startsWith(prefix))
  : magic.startsWith('7f454c46');
assert.ok(valid, `Unexpected binary header for ${target}: ${magic}`);
if (os === 'darwin') {
  assert.equal(magic, 'cffaedfe', `Expected a 64-bit thin Mach-O for ${target}`);
  const cpuType = content.readUInt32LE(4);
  const expectedCpuType = target === 'darwin-arm64' ? 0x0100000c : 0x01000007;
  assert.equal(cpuType, expectedCpuType, `Unexpected Mach-O CPU type for ${target}: 0x${cpuType.toString(16)}`);
}
console.log(`PACKAGE_CONTENT_OK files=${entries.size} bytes=${archiveBytes} target=${target}`);
