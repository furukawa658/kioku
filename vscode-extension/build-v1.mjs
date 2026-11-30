import { chmod, copyFile, mkdir, readFile, stat } from 'node:fs/promises';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const extensionDir = path.dirname(fileURLToPath(import.meta.url));
const executableName = process.platform === 'win32' ? 'kioku-core.exe' : 'kioku-core';
const source = process.env.KIOKU_CORE_SOURCE
  ? path.resolve(process.env.KIOKU_CORE_SOURCE)
  : path.resolve(extensionDir, '..', 'rust', 'target', 'release', executableName);
const sourceStat = await stat(source).catch(() => null);
if (!sourceStat?.isFile()) {
  throw new Error(`kioku-core release binary not found at ${source}. Build the Rust workspace first or set KIOKU_CORE_SOURCE.`);
}
const binDir = path.join(extensionDir, 'bin');
await mkdir(binDir, { recursive: true });
const destination = path.join(binDir, executableName);
await copyFile(source, destination);
if (process.platform !== 'win32') await chmod(destination, 0o755);
const magic = (await readFile(destination)).subarray(0, 4).toString('hex');
const valid = process.platform === 'win32'
  ? magic.startsWith('4d5a')
  : process.platform === 'darwin'
    ? ['cffaedfe', 'cafebabe', 'bebafeca'].some(prefix => magic.startsWith(prefix))
    : magic.startsWith('7f454c46');
if (!valid) throw new Error(`Unexpected executable header for ${destination}: ${magic}`);
console.log(`Staged ${destination} (${sourceStat.size} bytes)`);
