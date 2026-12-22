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

test('native GPUI Clippy, tests, and launch_contract run on main and gate release staging', () => {
  const nativeWorkflow = readFileSync(
    new URL('../.github/workflows/native-windows.yml', import.meta.url),
    'utf8',
  );
  const pushSection = nativeWorkflow.match(/push:\r?\n([\s\S]*?)pull_request:/)?.[1] ?? '';
  assert.match(pushSection, /branches:\s*\[[^\]]*['"]main['"][^\]]*\]/);
  assert.match(nativeWorkflow, /refs\/heads\/main/);

  const sign = workflow.indexOf('Sign release artifacts');
  const buildGui = workflow.indexOf('Build native GUI and CLI binaries');
  assert.ok(buildGui >= 0 && sign > buildGui);
  const preSign = workflow.slice(0, sign);
  assert.match(preSign, /cargo clippy .*--all-targets -- -D warnings/);
  assert.match(preSign, /cargo test .*--tests/);
  assert.match(preSign, /--test launch_contract[\s\S]*handoff_between_two_test_processes/);
});
