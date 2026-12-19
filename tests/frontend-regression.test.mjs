import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";

const repoRoot = path.resolve(import.meta.dirname, "..");

test("README embeds the hero video in its opening section", () => {
  const readme = fs.readFileSync(path.join(repoRoot, "README.md"), "utf8");
  const video = /^https:\/\/github\.com\/user-attachments\/assets\/[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}\r?$/im.exec(readme);
  assert.ok(video && video.index < readme.indexOf("</div>"), "Expected a standalone GitHub asset URL in the README hero");
});

test("README presents installation before developer setup", () => {
  const readme = fs.readFileSync(path.join(repoRoot, "README.md"), "utf8");
  const download = readme.indexOf("https://github.com/sizwinz/FolderPainter/releases/latest");
  const development = readme.indexOf("## Development");
  assert.ok(download >= 0 && development > download, "Download instructions should precede developer setup");
});

test("README showcases the current application screens", () => {
  const readme = fs.readFileSync(path.join(repoRoot, "README.md"), "utf8");
  for (const image of [
    "docs/screenshots/colors-light.jpg",
    "docs/screenshots/colors-dark.jpg",
    "docs/screenshots/designer-light.jpg",
    "docs/screenshots/designer-dark.jpg",
    "docs/screenshots/my-icons-light.jpg",
    "docs/screenshots/my-icons-dark.jpg",
    "docs/screenshots/community-sameera-light.jpg",
    "docs/screenshots/community-sameera-dark.jpg",
    "docs/screenshots/community-folder11-light.jpg",
    "docs/screenshots/community-folder11-dark.jpg",
    "docs/screenshots/community-minecraft11-light.jpg",
    "docs/screenshots/community-minecraft11-dark.jpg",
    "docs/screenshots/offline-icons-light.png",
    "docs/screenshots/offline-icons-dark.png",
  ]) {
    assert.ok(readme.includes(image) && fs.existsSync(path.join(repoRoot, image)), `Missing README screenshot: ${image}`);
  }
});

const LOCALE_FILES = [
  ["zh-CN", "src/lib/zh.ts"],
  ["zh-TW", "src/lib/locales/zh-TW.ts"],
  ["ja", "src/lib/locales/ja.ts"],
  ["ko", "src/lib/locales/ko.ts"],
  ["es", "src/lib/locales/es.ts"],
  ["fr", "src/lib/locales/fr.ts"],
  ["de", "src/lib/locales/de.ts"],
  ["pt-BR", "src/lib/locales/pt-BR.ts"],
  ["ru", "src/lib/locales/ru.ts"],
];

function parseLocaleDictionary(relPath) {
  const raw = fs.readFileSync(path.join(repoRoot, relPath), "utf8");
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

function parseZhDictionary() {
  return parseLocaleDictionary("src/lib/zh.ts");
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

test("all supported non-English locales maintain full key parity, placeholders, and formatting rules", () => {
  const baseEntries = parseZhDictionary();
  const baseKeys = new Set(baseEntries.map(([k]) => k));

  for (const [code, relPath] of LOCALE_FILES) {
    if (code === "zh-CN") continue;
    const fullPath = path.join(repoRoot, relPath);
    assert.ok(fs.existsSync(fullPath), `Missing locale file for ${code}: ${relPath}`);
    const entries = parseLocaleDictionary(relPath);
    const seen = new Set();
    const duplicates = [];
    for (const [key, val] of entries) {
      if (seen.has(key)) duplicates.push(key);
      seen.add(key);
      assert.ok(val.trim().length > 0, `[${code}] Empty translation for "${key}"`);
      const keyVars = [...key.matchAll(/\{([a-zA-Z0-9_]+)\}/g)].map((m) => m[1]);
      for (const v of keyVars) {
        assert.ok(
          val.includes(`{${v}}`),
          `[${code}] Translation for "${key}" is missing placeholder {${v}} in "${val}"`
        );
      }
      assert.ok(!val.includes("SF Symbol"), `[${code}] Unverified SF Symbol string in "${val}"`);
      assert.ok(
        !val.includes("\u2014") && !val.includes("&mdash;"),
        `[${code}] Em dash not allowed in "${val}"`
      );
    }
    assert.equal(duplicates.length, 0, `[${code}] Duplicate keys: ${duplicates.slice(0, 5).join(", ")}`);
    const missing = [...baseKeys].filter((k) => !seen.has(k));
    const extra = [...seen].filter((k) => !baseKeys.has(k));
    assert.equal(
      missing.length,
      0,
      `[${code}] Missing ${missing.length} keys (first: ${missing.slice(0, 5).join(" | ")})`
    );
    assert.equal(
      extra.length,
      0,
      `[${code}] Unexpected ${extra.length} extra keys (first: ${extra.slice(0, 5).join(" | ")})`
    );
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
  assert.match(gridSrc, /repeat\(auto-fill,\s*minmax\(/);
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

test("pre-paint theme bootstrap stays CSP-safe and normalizes stored themes", () => {
  const indexHtml = fs.readFileSync(path.join(repoRoot, "index.html"), "utf8");
  const scriptSrc = fs.readFileSync(path.join(repoRoot, "public/theme-init.js"), "utf8");
  assert.match(indexHtml, /<meta\s+name="color-scheme"\s+content="light"\s*\/>/);
  assert.match(indexHtml, /<script\s+src="\/theme-init\.js"><\/script>/);
  assert.ok(fs.existsSync(path.join(repoRoot, "dist/theme-init.js")), "Expected dist/theme-init.js after build");

  const runBootstrap = (storedValue, osDark) => {
    const classSet = new Set();
    let metaContent = "light";
    const root = {
      classList: {
        toggle(name, force) {
          if (force) classSet.add(name);
          else classSet.delete(name);
        },
      },
      dataset: {},
      style: {},
    };
    const sandbox = {
      window: {
        localStorage: {
          getItem: () => storedValue,
        },
        matchMedia: () => ({ matches: osDark }),
      },
      document: {
        documentElement: root,
        querySelector: (selector) =>
          selector === 'meta[name="color-scheme"]'
            ? { setAttribute: (_name, val) => { metaContent = val; } }
            : null,
      },
    };
    vm.runInNewContext(scriptSrc, sandbox);
    return {
      isDark: classSet.has("dark"),
      dataTheme: root.dataset.theme,
      colorScheme: root.style.colorScheme,
      metaContent,
    };
  };

  assert.deepEqual(runBootstrap("  DARK ", false), {
    isDark: true,
    dataTheme: "dark",
    colorScheme: "dark",
    metaContent: "dark",
  });
  assert.deepEqual(runBootstrap("system", false), {
    isDark: false,
    dataTheme: "light",
    colorScheme: "light",
    metaContent: "light",
  });
  assert.deepEqual(runBootstrap("system", true), {
    isDark: true,
    dataTheme: "dark",
    colorScheme: "dark",
    metaContent: "dark",
  });
  assert.deepEqual(runBootstrap("invalid", true), {
    isDark: false,
    dataTheme: "light",
    colorScheme: "light",
    metaContent: "light",
  });
});

test("dropdown menus sit inside elevated stacking contexts above tab content", () => {
  const appSrc = fs.readFileSync(path.join(repoRoot, "src/App.tsx"), "utf8");
  const librarySrc = fs.readFileSync(path.join(repoRoot, "src/components/MyLibraryTab.tsx"), "utf8");

  const headerTag = appSrc.match(/<header\s+className="([^"]+)"/);
  assert.ok(headerTag, "Expected <header> element in src/App.tsx");
  assert.match(
    headerTag[1],
    /\brelative\b.*\bz-30\b|\bz-30\b.*\brelative\b/,
    "Header must establish relative z-30 stacking context above @container tab content"
  );

  const sectionTag = appSrc.match(/<section\s+className="([^"]*@container[^"]*)"/);
  assert.ok(sectionTag, "Expected @container <section> element in src/App.tsx");
  assert.match(
    sectionTag[1],
    /\brelative\b.*\bz-0\b|\bz-0\b.*\brelative\b/,
    "Main tab <section> must establish relative z-0 stacking context below header"
  );

  const toolbarMatch = librarySrc.match(
    /\{\/\* Streamlined Top Toolbar \*\/\}\s*<div\s+className="([^"]+)"/
  );
  assert.ok(toolbarMatch, "Expected MyLibraryTab top toolbar element");
  assert.match(
    toolbarMatch[1],
    /\brelative\b.*\bz-20\b|\bz-20\b.*\brelative\b/,
    "MyLibraryTab toolbar must establish relative z-20 stacking context above sibling bars"
  );
});

test("live app and CSP exclude FolderIco APIs and allow upstream GitHub raw imagery", () => {
  const conf = JSON.parse(
    fs.readFileSync(path.join(repoRoot, "src-tauri/tauri.conf.json"), "utf8")
  );
  const csp = conf?.app?.security?.csp ?? "";
  assert.doesNotMatch(csp, /folderico\.com/i, "CSP must not allow folderico.com domains");
  assert.match(csp, /img-src[^;]*https:\/\/raw\.githubusercontent\.com/);
  assert.match(csp, /connect-src[^;]*https:\/\/raw\.githubusercontent\.com/);

  const gallerySrc = fs.readFileSync(path.join(repoRoot, "src/components/FolderGalleryView.tsx"), "utf8");
  assert.doesNotMatch(gallerySrc, /\bfolderico\b|folderico\.com/i, "FolderGalleryView must not reference FolderIco");
  assert.match(gallerySrc, /collection-credits-/);

  const iconLibraryRs = fs.readFileSync(
    path.join(repoRoot, "crates/folderpainter-core/src/commands/icon_library.rs"),
    "utf8"
  );
  const prodPart = iconLibraryRs.split("#[cfg(test)]")[0];
  assert.doesNotMatch(prodPart, /api\.folderico\.com|static\.folderico\.com/i);
  assert.match(prodPart, /raw\.githubusercontent\.com/);
  assert.match(prodPart, /api\.github\.com/);
});

test("portable packaging script, npm script, and WebView2 window config are configured", () => {
  const pkg = JSON.parse(fs.readFileSync(path.join(repoRoot, "package.json"), "utf8"));
  assert.ok(pkg.scripts?.["build:portable"], "package.json must expose build:portable script");

  const tauriConf = JSON.parse(
    fs.readFileSync(path.join(repoRoot, "src-tauri/tauri.conf.json"), "utf8")
  );
  assert.equal(
    tauriConf?.app?.windows?.[0]?.create,
    false,
    "Main window must set create: false so portable WebView2 data_directory can be attached in setup()"
  );

  const scriptPath = path.join(repoRoot, "scripts/build-portable.ps1");
  assert.ok(fs.existsSync(scriptPath), "Expected scripts/build-portable.ps1");
  const scriptText = fs.readFileSync(scriptPath, "utf8");
  assert.match(scriptText, /portable\.ini/);
  assert.match(scriptText, /FolderPainter_.*portable\.zip/i);
  assert.match(
    scriptText,
    /--features\s+[^\r\n]*tauri\/custom-protocol/,
    "Portable build must enable tauri/custom-protocol so frontend dist assets are embedded instead of connecting to localhost:1420"
  );
  assert.match(
    scriptText,
    /theme-init\.js/,
    "Portable build script must verify embedded frontend assets exist inside FolderPainter.exe"
  );
  assert.doesNotMatch(
    scriptText,
    /Join-Path\s+\$srcTauriDir\s+"target\\release"/,
    "Workspace Cargo builds output to repoRoot/target/release (or CARGO_TARGET_DIR), not src-tauri/target/release"
  );
  assert.match(
    scriptText,
    /CARGO_TARGET_DIR/,
    "Portable build script should honor CARGO_TARGET_DIR when overridden"
  );
});

// Enforce translated labels before shipping a locale-enabled native workspace.
const NATIVE_WORKSPACE_KEYS = ["Colors", "Create", "My Icons", "Icons & Packs", "History", "Settings",
  "Before", "Preview", "Review & paint", "Folders to review: {count}", "Choose Folder",
  "Back to My Icons", "Back to Packs", "Back to preview", "Back to Colors", "Preview only",
  "Community", "Starter & Pack Artwork", "Symbols", "Sample folder", "Try on sample", "Undo sample", "Selected only", "Just this folder",
  "Include subfolders", "Copy icon into folder", "Hue", "Saturation", "Lightness",
  "Zoom", "Size", "Rotation", "Horizontal", "Vertical", "Opacity", "Enter exact {control} ({unit})"];
for (const [locale, file] of LOCALE_FILES) {
  test(`native navigation, paint scope and designer controls: ${locale}`, () => {
    const dict = Object.fromEntries(parseLocaleDictionary(file));
    for (const key of NATIVE_WORKSPACE_KEYS) {
      assert.ok(dict[key]?.trim(), `${locale} missing ${key}`);
      const tokens = s => [...s.matchAll(/\{\w+\}/g)].map(m => m[0]).sort();
      assert.deepEqual(tokens(dict[key]), tokens(key), `${locale}: ${key}`);
    }
  });
}
