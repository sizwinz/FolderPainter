import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (rel) => readFileSync(new URL(`../${rel}`, import.meta.url), "utf8");

test("NSIS and WiX installer contracts preserve v0.4.1 upgrade continuity", () => {
  const conf = JSON.parse(read("src-tauri/tauri.conf.json"));
  const nsis = conf.bundle.windows.nsis;
  assert.equal(nsis.installMode, "currentUser");
  assert.equal(nsis.installerHooks, "./windows/hooks.nsh");
  assert.deepEqual(nsis.languages, ["English", "SimpChinese"]);

  const hooks = read("src-tauri/windows/hooks.nsh");
  assert.match(hooks, /"\$INSTDIR\\folderpainter\.exe"\s+--context-register-classic/);
  assert.match(hooks, /\$\{If\}\s+\$UpdateMode\s+<>\s+1/);
  assert.match(hooks, /"\$INSTDIR\\folderpainter\.exe"\s+--uninstall-cleanup/);

  const wix = conf.bundle.windows.wix;
  assert.equal(wix.upgradeCode, "dfb90a72-8879-5cf7-9972-9b28e88c46ca");
  assert.deepEqual(wix.language, ["en-US", "zh-CN"]);
  assert.equal(conf.bundle.windows.allowDowngrades, false);
});

test("MSIX sparse package manifest matches shell-ext COM CLSID and executable contract", () => {
  const manifest = read("src-tauri/msix/AppxManifest.xml");
  assert.match(manifest, /Name="FolderPainterContextMenu"/);
  assert.match(manifest, /Executable="folderpainter\.exe"/);
  assert.match(manifest, /Path="folderpainter_shell_ext\.dll"/);
  const clsid = "6C4D7F10-8A2B-4E91-9D34-3A91C0B10001";
  assert.equal((manifest.match(new RegExp(clsid, "gi")) || []).length, 3);

  const shellExt = read("src-tauri/shell-ext/src/commands.rs");
  assert.match(shellExt, /0x6C4D7F10_8A2B_4E91_9D34_3A91C0B10001/);

  const script = read("src-tauri/scripts/build-context-menu.ps1");
  assert.match(script, /folderpainter_shell_ext\.dll/);
  assert.match(script, /FolderPainterShell\.msix/);
  assert.match(script, /makeappx\.exe/);
});

test("portable packaging script honors workspace target dir and guards embedded assets", () => {
  const script = read("scripts/build-portable.ps1");
  assert.match(script, /CARGO_TARGET_DIR/);
  assert.doesNotMatch(script, /Join-Path\s+\$srcTauriDir\s+"target\\release"/);
  assert.match(script, /--features\s+[^\r\n]*tauri\/custom-protocol/);
  assert.match(script, /theme-init\.js/);
  assert.match(script, /portable\.ini/);
  assert.match(script, /FolderPainter_\$\{version\}_x64-portable\.zip/);
});

test("core updater constants match v0.4.1 tauri.conf.json updater contract", () => {
  const conf = JSON.parse(read("src-tauri/tauri.conf.json"));
  const updater = read("crates/folderpainter-core/src/updater.rs");
  assert.ok(updater.includes(conf.plugins.updater.pubkey));
  assert.ok(updater.includes(conf.plugins.updater.endpoints[0]));
  assert.match(updater, /Some\(BundleKind::Portable\)\s*=>\s*vec!\[format!\("\{os\}-\{arch\}-portable"\)\]/);
});
