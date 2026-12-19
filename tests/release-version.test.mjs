import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

test('release manifests agree on the requested version', () => {
  const readJson = (path) => JSON.parse(readFileSync(path, 'utf8'));
  const expected = process.env.RELEASE_VERSION || readJson('package.json').version;
  const lock = readJson('package-lock.json');
  const cargo = readFileSync('src-tauri/Cargo.toml', 'utf8');
  const coreCargo = readFileSync('crates/folderpainter-core/Cargo.toml', 'utf8');
  const nativeCargo = readFileSync('native/Cargo.toml', 'utf8');
  const versions = [readJson('package.json').version, lock.version,
    lock.packages[''].version, readJson('src-tauri/tauri.conf.json').version,
    cargo.match(/^version\s*=\s*"([^"]+)"/m)?.[1],
    coreCargo.match(/^version\s*=\s*"([^"]+)"/m)?.[1],
    nativeCargo.match(/^version\s*=\s*"([^"]+)"/m)?.[1]];
  assert.deepEqual(versions, Array(versions.length).fill(expected));
});
