import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { copyFile, mkdir, mkdtemp, readdir, readFile, realpath, rename, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { linkNative } from '../scripts/link-native.js';
import { findNativeBinary, nativeTarget } from '../scripts/native.js';

const scriptsDir = fileURLToPath(new URL('../scripts/', import.meta.url));
const target = nativeTarget();
const payload = Buffer.from('downloaded Windows binary fixture\n');

async function tempDir(t, prefix) {
  const directory = await mkdtemp(join(tmpdir(), prefix));
  t.after(() => rm(directory, { recursive: true, force: true }));
  return directory;
}

test('Windows bin shim still resolves after the install directory is renamed', { skip: process.platform !== 'win32' }, async (t) => {
  const root = await realpath(await tempDir(t, 'agent-browser-link-'));
  const staging = join(root, 'staging');
  const packageRoot = join(staging, 'node_modules', 'agent-browser');
  const launcher = join(packageRoot, 'bin', 'agent-browser.js');
  const binary = join(packageRoot, 'bin', target.binaryName);
  const shimName = 'agent-browser.cmd';
  await mkdir(dirname(launcher), { recursive: true });
  await writeFile(launcher, '');
  await writeFile(binary, payload);
  await writeFile(join(staging, shimName), '"%~dp0\\node_modules\\agent-browser\\bin\\agent-browser.js" %*\r\n');

  assert.equal(linkNative({ packageRoot, binary, target }), true);

  const installed = join(root, 'installed');
  await rename(staging, installed);
  const content = await readFile(join(installed, shimName), 'utf8');
  const executable = content.match(/"%~dp0\\([^"\r\n]+)" %\*/)?.[1];
  assert.ok(executable, content);
  assert.equal(await realpath(join(installed, executable)), join(installed, 'node_modules', 'agent-browser', 'bin', target.binaryName));
});

test('findNativeBinary skips empty executables and directories', async (t) => {
  const packageRoot = await tempDir(t, 'agent-browser-native-');
  const bin = join(packageRoot, 'bin');
  await mkdir(bin);
  const target = { packageName: '@agent-browser/missing', candidates: ['empty.exe', 'directory.exe', 'valid.exe'] };
  await writeFile(join(bin, 'empty.exe'), '');
  await mkdir(join(bin, 'directory.exe'));
  assert.equal(findNativeBinary(packageRoot, target), null);
  await writeFile(join(bin, 'valid.exe'), payload);
  assert.equal(findNativeBinary(packageRoot, target), join(bin, 'valid.exe'));
});

function testPostinstall(name, fn) {
  test(name, { timeout: 30_000 }, fn);
}

async function runPostinstall(t, respond, { emptyBinary = false } = {}) {
  const packageRoot = await tempDir(t, 'agent-browser-postinstall-');
  const server = createServer(respond);
  const listening = once(server, 'listening');
  server.listen(0, '127.0.0.1');
  await listening;
  const origin = 'http://127.0.0.1:' + server.address().port;
  t.after(async () => {
    server.closeAllConnections();
    await new Promise((resolve) => server.close(resolve));
  });

  const bin = join(packageRoot, 'bin');
  const binary = join(bin, target.binaryName);
  const scripts = join(packageRoot, 'scripts');
  await mkdir(bin);
  await mkdir(scripts);
  await writeFile(join(packageRoot, 'package.json'), '{"type":"module","version":"0.0.0"}\n');
  for (const name of ['postinstall.js', 'native.js', 'link-native.js']) {
    await copyFile(join(scriptsDir, name), join(scripts, name));
  }
  if (emptyBinary) await writeFile(binary, '');

  const bootstrap = join(packageRoot, 'bootstrap.mjs');
  await writeFile(bootstrap, [
    "import https from 'node:https';",
    "import http from 'node:http';",
    "import { syncBuiltinESMExports } from 'node:module';",
    "https.get = (url, callback) => {",
    "  if (!url.startsWith('https://github.com/')) throw new Error('Unexpected download URL');",
    "  return http.get(url.replace('https://github.com', " + JSON.stringify(origin) + "), callback);",
    "};",
    "syncBuiltinESMExports();",
    "await import('./scripts/postinstall.js');",
    "",
  ].join('\n'));

  const env = Object.fromEntries(['PATH', 'SystemRoot', 'WINDIR', 'TEMP', 'TMP']
    .filter((key) => process.env[key])
    .map((key) => [key, process.env[key]]));
  const child = spawn(process.execPath, [bootstrap], { cwd: packageRoot, env, stdio: ['ignore', 'pipe', 'pipe'] });
  t.after(() => child.kill());
  let output = '';
  child.stdout.setEncoding('utf8').on('data', (data) => (output += data));
  child.stderr.setEncoding('utf8').on('data', (data) => (output += data));
  const [status] = await once(child, 'close');
  assert.equal(status, 0, output);
  return { output, files: await readdir(bin), binary };
}

testPostinstall('a 404 download leaves no binary or staging file', async (t) => {
  const result = await runPostinstall(t, (_req, res) => res.writeHead(404).end('missing'));
  assert.match(result.output, /Failed to download: HTTP 404/);
  assert.deepEqual(result.files, []);
});

testPostinstall('an empty 200 download leaves no binary or staging file', async (t) => {
  const result = await runPostinstall(t, (_req, res) => res.writeHead(200).end());
  assert.match(result.output, /Downloaded file is empty/);
  assert.deepEqual(result.files, []);
});

testPostinstall('a truncated download leaves no binary or staging file', async (t) => {
  const result = await runPostinstall(t, (_req, res) => {
    res.writeHead(200, { 'Content-Length': 1000 });
    res.write('partial');
    setImmediate(() => res.destroy());
  });
  assert.match(result.output, /Could not download native binary/);
  assert.deepEqual(result.files, []);
});

testPostinstall('supported redirects replace an empty executable with the full download', async (t) => {
  const redirects = new Map([
    ['/hop2', [302, 'https://github.com/hop3']],
    ['/hop3', [307, '/hop4']],
    ['/hop4', [308, '/final']],
  ]);
  const result = await runPostinstall(t, (req, res) => {
    if (req.url === '/final') return res.writeHead(200).end(payload);
    const [status, location] = redirects.get(req.url) ?? [301, '/hop2'];
    res.writeHead(status, { Location: location }).end();
  }, { emptyBinary: true });
  assert.deepEqual(result.files, [target.binaryName]);
  assert.deepEqual(await readFile(result.binary), payload);
});

testPostinstall('the installer refuses a non-HTTPS redirect', async (t) => {
  const result = await runPostinstall(t, (_req, res) => res.writeHead(302, { Location: 'http://127.0.0.1:1/final' }).end());
  assert.match(result.output, /Could not download native binary/);
  assert.deepEqual(result.files, []);
});

testPostinstall('the installer stops after 20 redirects', async (t) => {
  let requests = 0;
  const result = await runPostinstall(t, (_req, res) => {
    requests++;
    res.writeHead(302, { Location: '/loop' }).end();
  });
  assert.equal(requests, 21);
  assert.match(result.output, /more than 20 redirects/);
  assert.deepEqual(result.files, []);
});
