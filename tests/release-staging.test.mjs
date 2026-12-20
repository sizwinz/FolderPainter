import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { test } from 'node:test';

const workflow = readFileSync(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');

test('release staging has no GitHub Release publishing path', () => {
  assert.match(workflow, /workflow_dispatch:/);
  assert.match(workflow, /contents: read/);
  assert.doesNotMatch(workflow, /contents: write|action-gh-release|\bgh release\b/);
  assert.match(workflow, /actions\/upload-artifact@v4/);
});

test('staging requires signing and verifies the candidate before upload', () => {
  const sign = workflow.indexOf('Sign release artifacts');
  const verify = workflow.indexOf('--example verify_staged_release');
  const upload = workflow.indexOf('actions/upload-artifact@v4');
  assert.ok(sign >= 0 && sign < verify && verify < upload);
  const signing = workflow.slice(sign, verify);
  assert.match(signing, /throw "Missing updater signing secret/);
  assert.doesNotMatch(signing, /\bexit 0\b/);
  assert.match(signing, /--app-version \$version/);
  for (const route of ['windows-x86_64', 'windows-x86_64-msi', 'windows-x86_64-portable']) {
    assert.ok(signing.includes(`"${route}"`), `missing ${route}`);
  }
});

test('staged GUI keeps the opt-in Folder11 and Minecraft11 providers', () => {
  const config = readFileSync(new URL('../.github/release-config.yml', import.meta.url), 'utf8');
  const features = config.match(/^\s+gui_features: "([^"]+)"$/m)?.[1]?.split(',');
  assert.ok(features?.includes('installed-shell'));
  assert.ok(features?.includes('personal-community-testing'));
});
