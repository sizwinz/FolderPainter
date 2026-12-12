import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const repoRoot = path.resolve(import.meta.dirname, "..");

test("README embeds the hero video above the main screenshot", () => {
  const readme = fs.readFileSync(path.join(repoRoot, "README.md"), "utf8");
  const video = readme.indexOf("\nhttps://github.com/user-attachments/assets/18f31f7d-226a-4987-b7fc-198c3ee6c53d\n");
  assert.ok(video >= 0 && video < readme.indexOf('src="docs/screenshot.png"'));
});

test("README presents installation before developer setup", () => {
  const readme = fs.readFileSync(path.join(repoRoot, "README.md"), "utf8");
  const download = readme.indexOf("https://github.com/sizwinz/FolderPainter/releases/latest");
  const development = readme.indexOf("## Development");
  assert.ok(download >= 0 && development > download, "Download instructions should precede developer setup");
});

test("README showcases all five current application screens", () => {
  const readme = fs.readFileSync(path.join(repoRoot, "README.md"), "utf8");
  for (const image of ["docs/screenshot.png", "docs/screenshots/designer.png", "docs/screenshots/gallery.png", "docs/screenshots/offline-icons.png", "docs/screenshots/my-icons.png"]) {
    assert.ok(readme.includes(image) && fs.existsSync(path.join(repoRoot, image)), `Missing README screenshot: ${image}`);
  }
});

function parseZhDictionary() {
  const raw = fs.readFileSync(path.join(repoRoot, "src/lib/zh.ts"), "utf8");
  const entries = [];
  const lineRegex = /^\s*"((?:[^"\\]|\\.)+)":\s*"((?:[^"\\]|\\.)*)",?\s*$/gm;
  let match;
  while ((match = lineRegex.exec(raw)) !== null) {
    const key = JSON.parse(`"${match[1]}"`);
    const val = JSON.parse(`"${match[2]}"`);
    entries.push([key, val]);
  }
  return entries;
}

test("zh-CN translations preserve interpolation placeholders and exclude empty strings", () => {
  const entries = parseZhDictionary();
  assert.ok(entries.length >= 100, `Expected >= 100 translations, got ${entries.length}`);

  for (const [key, val] of entries) {
    assert.ok(val.trim().length > 0, `Empty translation for "${key}"`);
    const keyVars = [...key.matchAll(/\{([a-zA-Z0-9_]+)\}/g)].map((m) => m[1]);
    for (const v of keyVars) {
      assert.ok(
        val.includes(`{${v}}`),
        `Translation for "${key}" is missing placeholder {${v}} in "${val}"`
      );
    }
    assert.ok(!val.includes("SF Symbol"), `Unverified SF Symbol string in translation: ${val}`);
  }
});

test("repository avoids proprietary SF Symbol references and restrictive CSP stays intact", () => {
  const conf = JSON.parse(
    fs.readFileSync(path.join(repoRoot, "src-tauri/tauri.conf.json"), "utf8")
  );
  const csp = conf?.app?.security?.csp ?? "";
  assert.match(csp, /default-src 'self'/);
  assert.match(csp, /script-src 'self'/);
  assert.doesNotMatch(csp, /unsafe-eval/);

  const walkSrc = (dir) => {
    for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, ent.name);
      if (ent.isDirectory()) {
        if (ent.name === "target" || ent.name === "node_modules" || ent.name === "dist") continue;
        walkSrc(full);
      } else if (/\.(ts|tsx|rs|js|mjs|md)$/.test(ent.name) && ent.name !== "frontend-regression.test.mjs") {
        const text = fs.readFileSync(full, "utf8");
        assert.ok(
          !full.toLowerCase().includes("sfsymbol"),
          `Proprietary filename reference not allowed: ${full}`
        );
        if (full.includes(`${path.sep}src${path.sep}`)) {
          assert.ok(
            !/\bsfSymbols\b/i.test(text),
            `Unverified SF Symbols reference found in ${full}`
          );
        }
      }
    }
  };
  walkSrc(path.join(repoRoot, "src"));
});

test("dist/assets production build contains optimized logo and code-split lazy chunks when built", () => {
  const distAssets = path.join(repoRoot, "dist/assets");
  if (!fs.existsSync(distAssets)) {
    return;
  }
  const files = fs.readdirSync(distAssets);
  const logoFiles = files.filter((f) => f.startsWith("logo-128-") && f.endsWith(".png"));
  assert.equal(logoFiles.length, 1, "Expected optimized logo-128 bundle asset");
  const logoBytes = fs.statSync(path.join(distAssets, logoFiles[0])).size;
  assert.ok(logoBytes < 30 * 1024, `Optimized logo should stay < 30 KB, got ${logoBytes}`);

  for (const prefix of ["SettingsModal-", "IconDesignerTab-", "IconLibraryTab-", "ContextMenuModal-"]) {
    assert.ok(
      files.some((f) => f.startsWith(prefix) && f.endsWith(".js")),
      `Expected lazy code-split chunk starting with ${prefix}`
    );
  }
});

test("minimal UX defaults start on Colors tab, avoid technical jargon, and cover zh-CN keys", () => {
  const appSrc = fs.readFileSync(path.join(repoRoot, "src/App.tsx"), "utf8");
  const colorWheelSrc = fs.readFileSync(path.join(repoRoot, "src/components/ColorWheel.tsx"), "utf8");
  const iconGridSrc = fs.readFileSync(path.join(repoRoot, "src/components/IconGrid.tsx"), "utf8");
  const designerSrc = fs.readFileSync(path.join(repoRoot, "src/components/IconDesignerTab.tsx"), "utf8");

  assert.match(
    appSrc,
    /useState<MainTabType>\(\s*"presets"\s*\)/,
    "Default initial tab should land directly on Colors ('presets') for immediate first-use clarity"
  );

  for (const [label, src] of [
    ["App.tsx", appSrc],
    ["ColorWheel.tsx", colorWheelSrc],
    ["IconDesignerTab.tsx", designerSrc],
  ]) {
    for (const jargon of [
      "Custom HSL Color Engine",
      "Stage Custom Design",
      "Apply & Stage Design",
      "Portable (.folderpainter.ico)",
      "256 x 256 Multi-ICO",
    ]) {
      assert.ok(!src.includes(jargon), `Avoid technical jargon "${jargon}" in ${label}`);
    }
  }

  const zhKeys = new Set(parseZhDictionary().map(([k]) => k));
  const walkSources = (dir, ext, prefix) => {
    const entries = [];
    if (!fs.existsSync(dir)) return entries;
    for (const item of fs.readdirSync(dir, { withFileTypes: true })) {
      const fullPath = path.join(dir, item.name);
      if (item.isDirectory()) {
        entries.push(...walkSources(fullPath, ext, `${prefix}/${item.name}`));
      } else if (item.isFile() && item.name.endsWith(ext)) {
        entries.push([`${prefix}/${item.name}`, fs.readFileSync(fullPath, "utf8")]);
      }
    }
    return entries;
  };
  const sourceFiles = [
    ["src/App.tsx", appSrc],
    ...walkSources(path.join(repoRoot, "src/components"), ".tsx", "src/components"),
    ...walkSources(path.join(repoRoot, "src/hooks"), ".ts", "src/hooks"),
  ];

  for (const [label, src] of sourceFiles) {
    for (const match of src.matchAll(/\bt\(\s*"((?:[^"\\]|\\.)+)"/g)) {
      const key = JSON.parse(`"${match[1]}"`);
      assert.ok(zhKeys.has(key), `Missing zh-CN translation for "${key}" used in ${label}`);
    }
    for (const match of src.matchAll(/\bt\(\s*'((?:[^'\\]|\\.)+)'/g)) {
      const key = match[1].replace(/\\'/g, "'").replace(/\\\\/g, "\\");
      assert.ok(zhKeys.has(key), `Missing zh-CN translation for '${key}' used in ${label}`);
    }
  }
});

function readComponentSources(mainFile, subDir) {
  const parts = [];
  const mainPath = path.join(repoRoot, mainFile);
  if (fs.existsSync(mainPath)) {
    parts.push(fs.readFileSync(mainPath, "utf8"));
  }
  const fullSubDir = path.join(repoRoot, subDir);
  if (fs.existsSync(fullSubDir)) {
    for (const entry of fs.readdirSync(fullSubDir, { withFileTypes: true })) {
      if (entry.isFile() && /\.(ts|tsx)$/.test(entry.name)) {
        parts.push(fs.readFileSync(path.join(fullSubDir, entry.name), "utf8"));
      }
    }
  }
  return parts.join("\n");
}

test("main workspace uses container queries and auto-fill grids so narrow panes never squish cards", () => {
  const appSrc = fs.readFileSync(path.join(repoRoot, "src/App.tsx"), "utf8");
  const librarySrc = readComponentSources("src/components/MyLibraryTab.tsx", "src/components/library");
  const designerSrc = readComponentSources("src/components/IconDesignerTab.tsx", "src/components/designer");
  const gridSrc = fs.readFileSync(path.join(repoRoot, "src/components/IconGrid.tsx"), "utf8");
  const packsSrc = fs.readFileSync(path.join(repoRoot, "src/components/IconLibraryTab.tsx"), "utf8");

  assert.match(appSrc, /<section[^>]*@container/, "Main tab section should establish a CSS container query scope");
  assert.match(librarySrc, /grid-cols-\[repeat\(auto-fill,minmax\(112px,1fr\)\)\]/, "My Icons grid must enforce minimum card width via auto-fill");
  assert.ok(!librarySrc.includes("md:w-60"), "My Icons inspector must not force a permanent md:w-60 column alongside collections rail");
  assert.match(librarySrc, /setFocusedIconId\(\(prev\) =>\s*prev && groupFiltered\.some\(\(i\) => i\.id === prev\) \? prev : null/s);
  assert.match(designerSrc, /@xl:flex-row/, "Designer studio must switch layout by container width rather than full viewport lg:");
  assert.match(gridSrc, /grid-cols-\[repeat\(auto-fill,minmax\(98px,1fr\)\)\]/);
  assert.match(packsSrc, /grid-cols-\[repeat\(auto-fill,minmax\(210px,1fr\)\)\]/);
});

test("offline built-in icon catalog contains 5000+ sanitized MIT/ISC icons without trademarks", () => {
  const catalogPath = path.join(repoRoot, "public/catalog/offline-icons.json");
  assert.ok(fs.existsSync(catalogPath), "Expected generated public/catalog/offline-icons.json");
  const raw = fs.readFileSync(catalogPath, "utf8");
  assert.doesNotMatch(raw, /<script|javascript:|foreignObject/i);
  const catalog = JSON.parse(raw);
  assert.equal(catalog.version, 1);
  assert.ok(Array.isArray(catalog.categories) && catalog.categories.length >= 8);
  assert.ok(Array.isArray(catalog.sources) && catalog.sources.length >= 2);
  assert.ok(
    Array.isArray(catalog.icons) && catalog.icons.length >= 5000,
    `Expected at least 5000 offline icons, found ${catalog.icons?.length ?? 0}`
  );
  for (const row of catalog.icons.slice(0, 200)) {
    const [id] = row;
    assert.ok(!String(id).startsWith("brand-"), `Unexpected trademark prefix in ${id}`);
  }
});

test("legacy icon discovery supports persistent Never show ignore and thumbnail previews", () => {
  const librarySrc = readComponentSources("src/components/MyLibraryTab.tsx", "src/components/library");
  const settingsSrc = fs.readFileSync(path.join(repoRoot, "src/components/SettingsModal.tsx"), "utf8");

  assert.match(librarySrc, /hide_legacy_discovery_banner/);
  assert.match(librarySrc, /Never show/);
  assert.match(librarySrc, /item\.preview_data_url/);
  assert.match(settingsSrc, /hide_legacy_discovery_banner/);
});
