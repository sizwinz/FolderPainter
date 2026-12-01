import { execFile, spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, readFile, rm, symlink, writeFile } from "node:fs/promises";
import net from "node:net";
import { tmpdir } from "node:os";
import path from "node:path";
import { promisify } from "node:util";
import { chromium, expect, test as base } from "@playwright/test";
import axe from "axe-core";

const EXE = path.resolve(process.env.FOLDERPAINTER_BIN ?? "src-tauri/target/debug/folderpainter.exe");
const LOCALHOST = "127.0.0.1";
const MIN_WINDOW_WIDTH = 784;
const runFile = promisify(execFile);

async function listen(server) {
  await new Promise((resolve, reject) => server.once("error", reject).listen(0, LOCALHOST, resolve));
  return server.address().port;
}

async function startApp(root, extraEnv = {}, args = []) {
  const portReservation = net.createServer();
  const port = await listen(portReservation);
  await new Promise((resolve) => portReservation.close(resolve));
  const launch = (args) => spawn(EXE, args, {
    windowsHide: true,
    env: {
      ...process.env,
      WEBVIEW2_USER_DATA_FOLDER: path.join(root, "profile"),
      FOLDERPAINTER_E2E_PORT: String(port),
      FOLDERPAINTER_DEV_DATA_DIR: path.join(root, "data"),
      ...extraEnv,
    },
  });
  const child = launch(args);
  let errors = "";
  let spawnFailed = false;
  child.on("error", (error) => { spawnFailed = true; errors += error.message; });
  child.stderr.on("data", (data) => { errors += data.toString(); });
  const stopped = new Promise((resolve) => child.once("close", resolve));
  let browser;
  const close = async () => {
    await browser?.close();
    child.kill();
    await stopped;
  };
  try {
    const url = "http://" + LOCALHOST + ":" + port;
    await expect.poll(async () => {
      if (child.exitCode !== null || spawnFailed) throw new Error("FolderPainter failed to start: " + errors);
      return fetch(url + "/json/version").then((response) => response.ok).catch(() => false);
    }, { message: "WebView2 should expose the local test port", timeout: 15_000 }).toBe(true);
    browser = await chromium.connectOverCDP(url);
    const context = browser.contexts()[0];
    await expect.poll(() => context.pages().length).toBeGreaterThan(0);
    const page = context.pages()[0];
    await page.getByRole("button", { name: /^(Settings|设置)$/ }).waitFor({ state: "visible" });
    return { page, close, launch };
  } catch (error) {
    await close();
    throw error;
  }
}

const test = base.extend({
  scratch: async ({}, use) => {
    const prefix = path.resolve(tmpdir()) + path.sep + "folderpainter-e2e-";
    const root = await mkdtemp(prefix);
    try {
      await use(root);
    } finally {
      if (path.resolve(root).startsWith(prefix)) {
        await rm(root, { recursive: true, force: true, maxRetries: 5, retryDelay: 120 });
      }
    }
  },
});

async function chooseOption(control, name) {
  await control.click();
  await control.page().getByRole("listbox").getByRole("option", { name, exact: true }).click();
}

async function openSettings(page) {
  await page.getByRole("button", { name: /^(Settings|设置)$/ }).click();
  return page.getByRole("dialog", { name: /^(Settings|设置)$/ });
}

async function closeSettings(settings) {
  await settings.getByRole("button", { name: /^(Close|关闭)$/ }).click();
  await expect(settings).toBeHidden();
}

async function setAppearance(page, label) {
  const settings = await openSettings(page);
  await settings.getByRole("button", { name: label, exact: true }).click();
  await closeSettings(settings);
}

async function setEnglish(page) {
  const settings = await openSettings(page);
  await chooseOption(settings.getByRole("combobox", { name: /^(Language|语言)$/ }), "English");
  await closeSettings(settings);
}

async function setChinese(page) {
  const settings = await openSettings(page);
  await chooseOption(settings.getByRole("combobox", { name: /^(Language|语言)$/ }), "简体中文");
  await closeSettings(settings);
}

async function openStickerStudio(page) {
  await page.getByRole("button", { name: "Icon Designer", exact: true }).click();
  await page.getByRole("button", { name: "Stickers", exact: true }).click();
}

async function openTextSticker(page) {
  await page.getByRole("button", { name: "Text", exact: true }).click();
}

async function selectStickerColor(page, color = "Sky Blue") {
  const panel = page.getByRole("region", { name: "Sticker color", exact: true });
  const swatch = panel.getByRole("button", { name: color, exact: true });
  await swatch.click();
  return swatch.evaluate((element) => getComputedStyle(element).backgroundColor.match(/\d+/g).map(Number));
}

test("startup reveals the main window and loads the designer on demand", async ({ scratch }) => {
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await expect.poll(() => page.evaluate(() =>
      window.__TAURI_INTERNALS__.invoke("plugin:window|is_visible", { label: "main" }),
    ), { timeout: 3000 }).toBe(true);
    await expect(page.getByRole("searchbox", { name: /^(Search icons|搜索图标)$/ })).toBeVisible();
    await expect(page.locator("#startup")).toBeHidden();
    expect(await page.evaluate(() => performance.getEntriesByType("resource")
      .some(({ name }) => /\/IconDesignerTab[.-]/.test(new URL(name).pathname)),
    )).toBe(false);

    await page.getByRole("button", { name: /^(Icon Designer|图标设计)$/ }).click();
    await expect(page.getByRole("img", { name: /^(Design preview|设计预览)$/ })).toBeVisible();
  } finally {
    await app.close();
  }
});

test("a folder edit request opens the designer and reuses the running window", async ({ scratch }) => {
  const first = path.join(scratch, "Folder with spaces & 中文");
  const second = path.join(scratch, "另一个 folder");
  await Promise.all([mkdir(first), mkdir(second)]);
  const app = await startApp(scratch, {}, ["--edit-folder", first]);
  try {
    const { page } = app;
    await setEnglish(page);
    const target = page.getByTestId("folder-drop-zone");
    await expect(target.getByText(first, { exact: true })).toBeVisible();
    const designer = page.getByRole("button", { name: "Icon Designer", exact: true });
    await expect(designer).toHaveAttribute("aria-pressed", "true");

    await page.getByRole("button", { name: "Icon Library", exact: true }).click();
    const forwarded = app.launch(["--edit-folder", second]);
    const closed = new Promise((resolve) => forwarded.once("close", resolve));
    try {
      await expect(target.getByText(second, { exact: true })).toBeVisible();
      await expect(designer).toHaveAttribute("aria-pressed", "true");
      await expect.poll(() => forwarded.exitCode).toBe(0);
    } finally {
      if (forwarded.exitCode === null) forwarded.kill();
      await closed;
    }
  } finally {
    await app.close();
  }
});

async function emitNativeDrag(page, event, paths, inside = true, zoneId = "folder-drop-zone") {
  await page.getByTestId(zoneId).evaluate(async (zone, options) => {
    const box = zone.getBoundingClientRect();
    const position = options.inside ? {
      x: Math.round((box.left + box.width / 2) * window.devicePixelRatio),
      y: Math.round((box.top + box.height / 2) * window.devicePixelRatio),
    } : { x: 0, y: 0 };
    await window.__TAURI_INTERNALS__.invoke("plugin:event|emit", {
      event: "tauri://drag-" + options.event,
      payload: { paths: options.paths, position },
    });
  }, { event, paths, inside });
}

async function dropTestFolder(page, directory) {
  const zone = page.getByTestId("folder-drop-zone");
  await expect.poll(async () => {
    await emitNativeDrag(page, "enter", [directory]);
    return zone.getAttribute("data-drag-over");
  }).toBe("true");
  await emitNativeDrag(page, "drop", [directory]);
  await expect(zone.getByText(directory, { exact: true })).toBeVisible();
  await expect(zone).toHaveAttribute("data-drag-over", "false");
}

async function readDesktopIni(directory) {
  const data = await readFile(path.join(directory, "desktop.ini"));
  return data[0] === 0xff && data[1] === 0xfe ? data.toString("utf16le", 2) : data.toString("utf8");
}

async function shellIcon(folder, expectedIcon) {
  const script = `
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
public static class FolderIconProbe {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct FileInfo {
        public IntPtr icon;
        public int index;
        public uint attributes;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string displayName;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 80)] public string typeName;
    }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr SHGetFileInfo(string path, uint attributes, out FileInfo info, uint length, uint flags);
    [DllImport("user32.dll")]
    private static extern bool DestroyIcon(IntPtr icon);
    private static FileInfo GetInfo(string path, uint flags) {
        FileInfo info;
        if (SHGetFileInfo(path, 0, out info, (uint)Marshal.SizeOf(typeof(FileInfo)), flags) == IntPtr.Zero)
            throw new InvalidOperationException("Could not resolve the Windows Shell icon");
        return info;
    }
    public static string GetLocation(string path) { return GetInfo(path, 0x1000).displayName; }
    public static string GetBitmap(string path) {
        var info = GetInfo(path, 0x100);
        try {
            using (var icon = Icon.FromHandle(info.icon))
            using (var bitmap = icon.ToBitmap())
            using (var stream = new MemoryStream()) {
                bitmap.Save(stream, ImageFormat.Png);
                return Convert.ToBase64String(stream.ToArray());
            }
        } finally { DestroyIcon(info.icon); }
    }
}
'@
$folder = $env:FOLDERPAINTER_TEST_FOLDER
$expected = $env:FOLDERPAINTER_TEST_EXPECTED_ICON
@{
  location = [FolderIconProbe]::GetLocation($folder).ToLowerInvariant()
  matches = ([FolderIconProbe]::GetBitmap($folder) -ceq [FolderIconProbe]::GetBitmap($expected))
} | ConvertTo-Json -Compress`;
  const { stdout } = await runFile("powershell.exe", [
    "-NoProfile", "-NonInteractive", "-EncodedCommand", Buffer.from(script, "utf16le").toString("base64"),
  ], { env: { ...process.env, FOLDERPAINTER_TEST_FOLDER: folder, FOLDERPAINTER_TEST_EXPECTED_ICON: expectedIcon }, windowsHide: true });
  return JSON.parse(stdout);
}

function canvasPng(page, name = "Design preview") {
  return page.getByRole("img", { name }).evaluate((canvas) => canvas.toDataURL());
}

function solidVisualFixture(color, asIcon) {
  const size = 48;
  const prefix = asIcon ? 22 : 14;
  const pixels = size * size * 4;
  const mask = asIcon ? Math.ceil(size / 32) * 4 * size : 0;
  const file = Buffer.alloc(prefix + 40 + pixels + mask);
  if (asIcon) {
    file.writeUInt16LE(1, 2);
    file.writeUInt16LE(1, 4);
    file[6] = file[7] = size;
    file.writeUInt16LE(1, 10);
    file.writeUInt16LE(32, 12);
    file.writeUInt32LE(file.length - prefix, 14);
    file.writeUInt32LE(prefix, 18);
  } else {
    file.write("BM");
    file.writeUInt32LE(file.length, 2);
    file.writeUInt32LE(prefix + 40, 10);
  }
  file.writeUInt32LE(40, prefix);
  file.writeInt32LE(size, prefix + 4);
  file.writeInt32LE(asIcon ? size * 2 : size, prefix + 8);
  file.writeUInt16LE(1, prefix + 12);
  file.writeUInt16LE(32, prefix + 14);
  file.fill(Buffer.from([color & 255, (color >> 8) & 255, color >> 16, 255]), prefix + 40, prefix + 40 + pixels);
  return file;
}

async function cachePage(root, catalog, offset, limit, key, total, items) {
  const dir = path.join(root, "data", "cache");
  await mkdir(dir, { recursive: true });
  let hash = 0xcbf29ce484222325n;
  for (const byte of Buffer.from(key)) hash = BigInt.asUintN(64, hash * 0x100000001b3n) ^ BigInt(byte);
  const file = catalog + "_o" + offset + "_l" + limit + "_q" + hash.toString(16) + ".json";
  await writeFile(path.join(dir, file), JSON.stringify({ offset, limit, total, items }));
}

function catalogEntry(id, name, collectionId) {
  return { id, name, collectionId, assets: [{ size: 128, url: "https://static.folderico.com/emojis/v1/grinning/128.png" }] };
}

test("edits keyboard text and emoji, then writes the exact preview to a Windows folder", async ({ scratch }, info) => {
  const target = path.join(scratch, "target");
  await mkdir(target);
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await setEnglish(page);
    await openStickerStudio(page);
    await expect(page.getByRole("button", { name: "Stage design" })).toBeEnabled();
    await openTextSticker(page);
    const input = page.getByRole("textbox", { name: "Text & emoji" });
    await input.pressSequentially("Plan ");
    await page.keyboard.insertText("项目 👩‍💻");
    await expect(input).toHaveValue("Plan 项目 👩‍💻");

    const fontPreviews = page.getByRole("group", { name: "Font previews" });
    await page.getByRole("searchbox", { name: "Search fonts" }).fill("Arial");
    const arial = fontPreviews.getByRole("button", { name: "Arial", exact: true });
    const plain = await canvasPng(page);
    await arial.click();
    await expect(arial).toHaveAttribute("aria-pressed", "true");
    await page.getByRole("button", { name: "Bold", exact: true }).click();
    await page.getByRole("button", { name: "Italic", exact: true }).click();
    await expect(page.getByRole("button", { name: "Bold" })).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByRole("button", { name: "Italic" })).toHaveAttribute("aria-pressed", "true");
    await selectStickerColor(page, "Indigo");
    const styled = await canvasPng(page);
    expect(styled).not.toBe(plain);

    const rect = await page.getByTestId("layer-move").boundingBox();
    expect(rect).toBeTruthy();
    await page.mouse.move(rect.x + rect.width / 2, rect.y + rect.height / 2);
    await page.mouse.down();
    await page.mouse.move(rect.x + rect.width / 2 + 22, rect.y + rect.height / 2 - 16, { steps: 8 });
    await page.mouse.up();
    const horizontal = page.getByRole("group", { name: "Horizontal alignment", exact: true });
    await expect(horizontal.locator("button[aria-pressed=true]")).toHaveCount(0);
    const left = horizontal.getByRole("button", { name: "Align left", exact: true });
    const center = horizontal.getByRole("button", { name: "Align horizontally centered" });
    await left.click();
    await expect(left).toHaveAttribute("aria-pressed", "true");
    await center.click();
    await expect(center).toHaveAttribute("aria-pressed", "true");
    await center.press("ArrowRight");
    await expect(horizontal.locator("button[aria-pressed=true]")).toHaveCount(0);
    const top = page.getByRole("button", { name: "Align top", exact: true });
    await top.click();
    await expect(top).toHaveAttribute("aria-pressed", "true");
    await page.getByRole("slider", { name: /^Size/ }).focus();
    await page.keyboard.press("ArrowRight");
    await page.getByRole("slider", { name: /^Opacity/ }).press("ArrowLeft");
    const designed = await canvasPng(page);
    expect(designed).not.toBe(styled);

    await page.getByRole("button", { name: "Stage design" }).click();
    await expect(page.getByText("New Icon Ready to Apply")).toBeVisible();
    await expect(page.getByRole("img", { name: "Selected folder preview" })).toHaveAttribute("src", designed);
    await dropTestFolder(page, target);
    await page.screenshot({ path: info.outputPath("desktop-staged.png"), animations: "disabled" });
    await page.getByRole("button", { name: "Apply to Folder" }).click();
    await expect(page.getByText("Custom icon applied successfully to folder.")).toBeVisible();

    const ini = await readDesktopIni(target);
    const icon = ini.match(/IconResource=(.+),0/)?.[1];
    expect(icon).toBeTruthy();
    const ico = await readFile(icon);
    expect(ico.readUInt16LE(2)).toBe(1);
    const count = ico.readUInt16LE(4);
    expect(count).toBeGreaterThan(1);
    const sizes = new Set();
    let png;
    for (let index = 0; index < count; index++) {
      const entry = 6 + index * 16;
      sizes.add(ico[entry] || 256);
      if (ico[entry] === 0) {
        const offset = ico.readUInt32LE(entry + 12);
        png = ico.subarray(offset, offset + ico.readUInt32LE(entry + 8)).toString("base64");
      }
    }
    expect([...sizes]).toEqual(expect.arrayContaining([16, 32, 48, 256]));
    expect(png).toBeTruthy();
    const pixelsMatch = await page.getByRole("img", { name: "Design preview" }).evaluate(async (canvas, data) => {
      const image = new Image();
      image.src = "data:image/png;base64," + data;
      await image.decode();
      const other = document.createElement("canvas");
      other.width = other.height = 256;
      const context = other.getContext("2d");
      context.drawImage(image, 0, 0);
      const expected = canvas.getContext("2d").getImageData(0, 0, 256, 256).data;
      return context.getImageData(0, 0, 256, 256).data.every((value, index) => value === expected[index]);
    }, png);
    expect(pixelsMatch).toBe(true);

    await page.getByRole("button", { name: "Restore Default Icon" }).click();
    await expect(page.getByText("Default folder icon restored successfully.")).toBeVisible();
    const restored = await readDesktopIni(target).catch(() => "");
    expect(restored).not.toContain("IconResource");
  } finally {
    await app.close();
  }
});

test("one staged icon applies to three different folders dropped into the target zone", async ({ scratch }) => {
  const first = path.join(scratch, "First folder");
  const second = path.join(scratch, "第二个文件夹");
  const backing = path.join(scratch, "Junction backing");
  const third = path.join(scratch, "Third folder");
  await Promise.all([first, second, backing].map((folder) => mkdir(folder)));
  await symlink(backing, third, "junction");
  await writeFile(path.join(second, "desktop.ini"),
    "\uFEFF[.ShellClassInfo]\r\nLocalizedResourceName=保留名称\r\nIconResource=previous.ico,0\r\n", "utf16le");
  const ordinaryFile = path.join(scratch, "not a folder.txt");
  await writeFile(ordinaryFile, "fixture");
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await setEnglish(page);
    await openStickerStudio(page);
    await openTextSticker(page);
    await page.getByRole("textbox", { name: "Text & emoji" }).fill("档案");
    await page.getByRole("button", { name: "Stage design" }).click();
    await expect(page.getByText("New Icon Ready to Apply")).toBeVisible();

    await emitNativeDrag(page, "drop", [first], false);
    await expect(page.getByText("Choose folder or drop here")).toBeVisible();
    await emitNativeDrag(page, "drop", [ordinaryFile]);
    await expect(page.getByRole("alert")).toContainText("Could not open the target folder.");

    const apply = page.getByRole("button", { name: "Apply to Folder" });
    let appliedIcon;
    for (const directory of [first, second, third]) {
      await dropTestFolder(page, directory);
      await expect(apply).toBeEnabled();
      await apply.click();
      await expect(page.getByText("Custom icon applied successfully to folder.")).toBeVisible();
      const ini = await readDesktopIni(directory);
      const icon = ini.match(/IconResource=(.+),0/)?.[1];
      expect(icon).toBeTruthy();
      appliedIcon ??= icon;
      expect(icon).toBe(appliedIcon);
      await expect(page.getByRole("button", { name: "Applied to this folder" })).toBeDisabled();
    }
    expect(await readDesktopIni(second)).toContain("LocalizedResourceName=保留名称");
    expect(await readDesktopIni(backing)).toContain("IconResource=" + appliedIcon);
  } finally {
    await app.close();
  }
});

test("Windows picks up successive icons and repair restores missing folder customization attributes", async ({ scratch }) => {
  const target = path.join(scratch, "图标修复 & 更新");
  await mkdir(target);
  const ini = path.join(target, "desktop.ini");
  await writeFile(ini, "\uFEFF[.ShellClassInfo]\r\nInfoTip=Keep this setting\r\n", "utf16le");
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await setEnglish(page);
    await dropTestFolder(page, target);
    await page.getByRole("button", { name: "Icon Designer", exact: true }).click();
    const stage = page.getByRole("button", { name: "Stage design" });
    const apply = page.getByRole("button", { name: "Apply to Folder" });
    let previous;
    for (const color of ["Sky Blue", "Ruby Red", "Emerald"]) {
      await page.getByRole("button", { name: color, exact: true }).click();
      if (color === "Ruby Red") {
        let releaseSave;
        const saving = new Promise((resolve) => { releaseSave = resolve; });
        await page.route("**/save_designed_icon", async (route) => {
          await saving;
          await route.continue();
        }, { times: 1 });
        try {
          await stage.click();
          await expect(page.getByRole("button", { name: "Preparing design…" })).toBeVisible();
          await expect(page.getByRole("button", { name: "Applied to this folder" })).toBeDisabled();
        } finally {
          releaseSave();
        }
      } else {
        await stage.click();
      }
      await expect(page.getByRole("button", { name: "Design staged" })).toBeVisible();
      await apply.click();
      await expect(page.getByText("Custom icon applied successfully to folder.")).toBeVisible();
      const icon = (await readDesktopIni(target)).match(/IconResource=(.+),0/)?.[1];
      expect(icon).toBeTruthy();
      expect(icon).not.toBe(previous);
      expect(await shellIcon(target, icon)).toEqual({ location: icon.toLowerCase(), matches: true });
      previous = icon;
    }

    await runFile("attrib.exe", ["-r", "-s", target], { windowsHide: true });
    await runFile("attrib.exe", ["-h", "-s", ini], { windowsHide: true });
    expect((await shellIcon(target, previous)).matches).toBe(false);
    const settings = await openSettings(page);
    const repair = settings.getByRole("button", { name: "Repair Icons" });
    await repair.click();
    await expect(page.getByText("Windows recognized the saved folder icon.", { exact: true })).toBeVisible();
    expect(await shellIcon(target, previous)).toEqual({ location: previous.toLowerCase(), matches: true });
    expect(await readDesktopIni(target)).toContain("InfoTip=Keep this setting");

    await rm(previous);
    await repair.click();
    await expect(page.getByRole("alert")).toContainText("Could not repair the folder icon.");
    await expect(page.getByText(/Saved icon file is missing:/)).toBeAttached();
  } finally {
    await app.close();
  }
});

test("real desktop pixels show successive custom icons in folders with thumbnails", async ({ scratch }, info) => {
  const probe = process.env.FOLDERPAINTER_DESKTOP_PIXEL_PROBE;
  test.skip(!probe, "Set FOLDERPAINTER_DESKTOP_PIXEL_PROBE to the compiled Windows desktop pixel probe.");
  test.setTimeout(60_000);
  const { stdout } = await runFile("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command",
    "[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Environment]::GetFolderPath('DesktopDirectory')"], { windowsHide: true });
  const desktop = stdout.trim();
  expect(path.isAbsolute(desktop)).toBe(true);
  const fixturePrefix = path.join(desktop, "FolderPainter visual test ");
  const folders = [];
  let app;
  const photoColor = 0x04e3ff;
  const colors = [0xf22a80, 0x08b82d, 0x802eea];
  const capture = async (folder, label, color) => {
    const { stdout } = await runFile(probe, [folder, info.outputPath(`${label}.bmp`), color.toString(16)], { windowsHide: true });
    return Number(stdout.trim());
  };
  const expectPaint = async (folder, label, color) => {
    await expect.poll(() => capture(folder, label, color).catch(() => 0), {
      message: `The desktop screenshot should contain the expected color at test item ${label}`, timeout: 9000,
    }).toBeGreaterThan(45);
  };

  try {
    for (let index = 0; index < colors.length; index++) {
      const folder = await mkdtemp(fixturePrefix);
      folders.push(folder);
      await writeFile(path.join(folder, "photo.bmp"), solidVisualFixture(photoColor, false));
    }
    await runFile(probe, ["--refresh"], { windowsHide: true });
    for (const [index, folder] of folders.entries()) await expectPaint(folder, `before-${index + 1}`, photoColor);
    app = await startApp(scratch);
    const { page } = app;
    await setEnglish(page);
    for (const [index, folder] of folders.entries()) {
      const iconPath = path.join(scratch, `fixture-${index}.ico`);
      await writeFile(iconPath, solidVisualFixture(colors[index], true));
      const count = await page.evaluate((options) => window.__TAURI_INTERNALS__.invoke("apply_icon_tracked", options),
        { folderPath: folder, iconPath });
      expect(count).toBe(1);
      await expectPaint(folder, `applied-${index + 1}`, colors[index]);
    }
    for (const [index, folder] of folders.entries()) await expectPaint(folder, `final-${index + 1}`, colors[index]);

    // Simulate a previously saved desktop.ini that was written without the Shell API.
    const target = folders[1];
    const ini = path.join(target, "desktop.ini");
    const repairedColor = 0x1b57e8;
    const repairIcon = path.join(scratch, "repair.ico");
    await writeFile(repairIcon, solidVisualFixture(repairedColor, true));
    await runFile("attrib.exe", ["-h", "-s", ini], { windowsHide: true });
    await writeFile(ini, `\uFEFF[.ShellClassInfo]\r\nIconResource=${repairIcon},0\r\n`, "utf16le");
    await dropTestFolder(page, target);
    const settings = await openSettings(page);
    await settings.getByRole("button", { name: "Repair Icons" }).click();
    await expect(page.getByText("Windows recognized the saved folder icon.", { exact: true })).toBeVisible();
    await expectPaint(target, "repaired", repairedColor);
  } finally {
    await app?.close();
    for (const folder of folders) {
      if (path.dirname(folder) === desktop && path.resolve(folder).startsWith(fixturePrefix)) {
        await rm(folder, { recursive: true, force: true, maxRetries: 5, retryDelay: 120 });
      }
    }
  }
});

test("offline Emoji search and category filters support Chinese and keep keyboard focus", async ({ scratch }, info) => {
  let app = await startApp(scratch);
  try {
    let { page } = app;
    const language = await page.evaluate(() => /^zh(?:-|$)/i.test(navigator.language) ? "zh-CN" : "en");
    await expect(page.locator("html")).toHaveAttribute("lang", language);
    await setChinese(page);
    await app.close();
    app = await startApp(scratch);
    ({ page } = app);
    const settings = await openSettings(page);
    await expect(settings.getByRole("combobox", { name: "语言" })).toHaveText("简体中文");
    await closeSettings(settings);
    await expect(page.locator("html")).toHaveAttribute("lang", "zh-CN");
    await page.route(/^https?:\/\/(?!(?:localhost|127\.0\.0\.1|tauri\.localhost|ipc\.localhost)(?::|\/))/, (route) => route.abort());
    await page.getByRole("button", { name: "图标设计", exact: true }).click();
    await page.getByRole("button", { name: "贴纸", exact: true }).click();
    const search = page.getByRole("searchbox", { name: "搜索 Emoji" });
    await search.fill("猫");
    const results = page.getByLabel("贴纸结果");
    const cat = results.getByRole("button", { name: "猫", exact: true });
    await expect(cat).toBeVisible();
    const category = page.getByRole("radiogroup", { name: "贴纸类别" });
    const searchBox = await search.boundingBox();
    const categoryBox = await category.boundingBox();
    expect(categoryBox.y).toBeGreaterThanOrEqual(searchBox.y + searchBox.height);
    const selected = category.getByRole("radio", { name: "所有类别" });
    await search.press("Tab");
    await expect(selected).toBeFocused();
    const food = category.getByRole("radio", { name: "食物与饮品" });
    await food.click();
    await expect(food).toBeChecked();
    await expect(cat).toHaveCount(0);
    await expect(page.getByText("没有符合筛选条件的贴纸。")).toBeVisible();
    await food.press("ArrowLeft");
    const animals = category.getByRole("radio", { name: "动物与自然" });
    await expect(animals).toBeFocused();
    await expect(animals).toBeChecked();
    await expect(cat).toBeVisible();
    const textTab = page.getByRole("button", { name: "文字", exact: true });
    const emojiTab = page.getByRole("button", { name: "Emoji", exact: true });
    await textTab.click();
    const input = page.getByRole("textbox", { name: "文字与 Emoji" });
    await input.fill("甲乙");
    await emojiTab.click();
    await cat.click();
    await expect(cat).toBeFocused();
    await expect(cat).toHaveAttribute("aria-pressed", "true");
    const catCanvas = await canvasPng(page, "设计预览");
    await search.fill("狗");
    const dog = results.getByRole("button", { name: "狗", exact: true });
    await dog.click();
    await expect(dog).toHaveAttribute("aria-pressed", "true");
    expect(await canvasPng(page, "设计预览")).not.toBe(catCanvas);
    await search.fill("猫");
    await expect(cat).toHaveAttribute("aria-pressed", "false");

    await textTab.click();
    await expect(input).toHaveValue("甲乙");
    await input.fill("甲🐈乙");
    await expect(page.getByRole("region", { name: "贴纸颜色", exact: true })).toBeVisible();
    await emojiTab.click();
    await expect(cat).toHaveAttribute("aria-pressed", "false");
    await expect(page.getByRole("searchbox", { name: "搜索 Emoji" })).toHaveValue("猫");

    await page.setViewportSize({ width: MIN_WINDOW_WIDTH, height: 520 });
    await expect(page.getByRole("img", { name: "设计预览" })).toBeVisible();
    await expect(page.getByRole("button", { name: "暂存设计" })).toBeVisible();
    await category.evaluate((element) => element.scrollIntoView({ block: "center" }));
    await page.screenshot({ path: info.outputPath("studio-zh-narrow.png"), animations: "disabled" });
    const audit = await page.evaluate(async (source) => {
      window.eval(source);
      return window.axe.run("main", { runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"] } });
    }, axe.source);
    expect(audit.violations.map((item) => ({ id: item.id, nodes: item.nodes.map((node) => node.target) }))).toEqual([]);

    await page.setViewportSize({ width: 920, height: 640 });
    await setAppearance(page, "深色");
    await expect(page.locator("html")).toHaveClass(/dark/);
    await page.screenshot({ path: info.outputPath("studio-zh-dark.png"), animations: "disabled" });

    await page.getByRole("button", { name: "图标库", exact: true }).click();
    await page.getByRole("button", { name: "图标设计", exact: true }).click();
    await textTab.click();
    await expect(input).toHaveValue("甲🐈乙");
  } finally {
    await app.close();
  }
});

test("folder colors render continuously and custom swatches survive restarts", async ({ scratch }, info) => {
  let app = await startApp(scratch);
  try {
    const showColors = async (page) => {
      await setEnglish(page);
      await page.getByRole("button", { name: "Icon Designer", exact: true }).click();
      await expect(page.getByRole("button", { name: "Stage design", exact: true })).toBeEnabled();
    };
    let { page } = app;
    await showColors(page);
    const defaultColors = page.getByRole("group", { name: "Default colors" });
    const customColors = page.getByRole("group", { name: "Custom colors" });
    const defaultColor = defaultColors.getByRole("button", { name: "Default", exact: true });
    await expect(defaultColors.getByRole("button")).toHaveCount(12);
    await expect(defaultColors.getByRole("button").first()).toHaveAttribute("aria-label", "Default");
    await expect(defaultColor).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByRole("button", { name: "Reset color" })).toHaveCount(0);

    const hue = page.getByRole("slider", { name: "Hue", exact: true });
    const saturation = page.getByRole("slider", { name: "Saturation", exact: true });
    const lightness = page.getByRole("slider", { name: "Lightness", exact: true });
    const readPixels = () => page.getByRole("img", { name: "Design preview" }).evaluate((canvas) => {
      const context = canvas.getContext("2d");
      return [[128, 125], [40, 88], [187, 189], [65, 52], [0, 0]].map(([x, y]) =>
        Array.from(context.getImageData(x, y, 1, 1).data),
      );
    });

    const initialPixels = await readPixels();
    for (const name of ["Amber", "Emerald", "Sky Blue", "Graphite", "White/Silver"]) {
      const swatch = defaultColors.getByRole("button", { name, exact: true });
      await swatch.click();
      const swatchRgb = await swatch.evaluate((element) =>
        getComputedStyle(element).backgroundColor.match(/\d+/g).map(Number));
      const before = await readPixels();
      expect(Math.max(...swatchRgb.map((channel, index) => Math.abs(channel - before[0][index])))).toBeLessThanOrEqual(2);

      for (const slider of [hue, saturation, lightness]) {
        await slider.press("ArrowRight");
        const after = await readPixels();
        expect(after).not.toEqual(before);
        const largestStep = Math.max(...after.slice(0, 4).flatMap((pixel, index) =>
          pixel.slice(0, 3).map((channel, component) => Math.abs(channel - before[index][component])),
        ));
        expect(largestStep).toBeLessThanOrEqual(8);
        expect(after.map((pixel) => pixel[3])).toEqual(initialPixels.map((pixel) => pixel[3]));
        await swatch.click();
      }
    }
    await defaultColors.getByRole("button", { name: "Amber", exact: true }).click();
    await expect(lightness).toHaveValue("52");
    const amber = await readPixels();
    expect(amber[0][0] - amber[0][2]).toBeGreaterThan(160);
    await lightness.press("ArrowRight");
    const amberNext = await readPixels();
    expect(amberNext[0][0] - amberNext[0][2]).toBeGreaterThan(160);

    await defaultColors.getByRole("button", { name: "Teal Mint", exact: true }).click();
    await saturation.press("End");
    await lightness.press("End");
    const bright = await readPixels();
    expect(Math.min(...bright[0].slice(0, 3))).toBeLessThan(235);
    expect(bright[1]).not.toEqual(bright[2]);
    expect(bright[3][0]).toBeLessThan(bright[0][0] - 25);
    await lightness.press("Home");
    const dark = await readPixels();
    expect(dark[0].slice(0, 3).some((channel) => channel > 0)).toBe(true);
    expect(dark[1]).not.toEqual(dark[2]);
    await saturation.press("Home");
    const gray = await readPixels();
    expect(new Set(gray[0].slice(0, 3)).size).toBe(1);

    await defaultColors.getByRole("button", { name: "Amber", exact: true }).click();
    await saturation.press("Home");
    const neutral = (await readPixels())[0];
    await saturation.press("End");
    const pigment = (await readPixels())[0];
    await saturation.press("Home");
    for (let step = 0; step < 5; step++) await saturation.press("PageUp");
    await expect(saturation).toHaveValue("50");
    const halfPigment = (await readPixels())[0];
    await page.screenshot({ path: info.outputPath("subtractive-saturation.png"), animations: "disabled" });
    const toLinear = (channel) => channel <= 10.31475 ? channel / 3294.6 : ((channel / 255 + 0.055) / 1.055) ** 2.4;
    const toSrgb = (linear) => 255 * (linear <= 0.0031308 ? 12.92 * linear : 1.055 * linear ** (1 / 2.4) - 0.055);
    for (let channel = 0; channel < 3; channel++) {
      const halfDensity = toSrgb(Math.sqrt(toLinear(neutral[channel]) * toLinear(pigment[channel])));
      expect(Math.abs(halfPigment[channel] - halfDensity)).toBeLessThan(2);
    }
    expect(halfPigment[2]).toBeLessThan((neutral[2] + pigment[2]) / 2 - 5);

    await defaultColor.click();
    await expect.poll(readPixels).toEqual(initialPixels);
    await defaultColors.getByRole("button", { name: "Amber", exact: true }).click();
    await lightness.press("ArrowRight");
    const firstCustomPixels = await readPixels();
    const save = customColors.getByRole("button", { name: "Save current color" });
    await save.click();
    await expect(save).toBeDisabled();
    await expect(customColors.getByRole("button", { name: /^Select custom color / })).toHaveCount(1);
    await defaultColors.getByRole("button", { name: "Teal Mint", exact: true }).click();
    await lightness.press("ArrowRight");
    await save.press("Enter");
    const savedSwatches = customColors.getByRole("button", { name: /^Select custom color / });
    await expect(savedSwatches).toHaveCount(2);
    const tracks = await Promise.all([hue, saturation, lightness].map((slider) => slider.evaluate((element) =>
      element.style.getPropertyValue("--folder-color-track"))));
    expect(new Set(tracks).size).toBe(3);
    expect(tracks.every((track) => track.startsWith("linear-gradient("))).toBe(true);

    await page.setViewportSize({ width: MIN_WINDOW_WIDTH, height: 500 });
    await expect(save).toBeInViewport({ ratio: 0.95 });
    await expect(lightness).toBeInViewport({ ratio: 0.95 });
    await page.screenshot({ path: info.outputPath("base-colors-min-width-light.png"), animations: "disabled" });
    await page.setViewportSize({ width: 1060, height: 680 });
    await setAppearance(page, "Dark");
    await setChinese(page);
    await page.getByRole("button", { name: /^选择自定义色 / }).first().hover();
    await expect(page.getByRole("button", { name: /^删除自定义色 / }).first()).toHaveCSS("opacity", "1");
    await page.screenshot({ path: info.outputPath("base-colors-zh-dark.png"), animations: "disabled" });

    await app.close();
    app = await startApp(scratch);
    ({ page } = app);
    await showColors(page);
    const savedAfterRestart = page.getByRole("button", { name: /^Select custom color / });
    const remove = page.getByRole("button", { name: /^Remove custom color / });
    await expect(savedAfterRestart).toHaveCount(2);
    await expect(remove.first()).toHaveCSS("opacity", "0");
    await savedAfterRestart.first().click();
    await expect(savedAfterRestart.first()).toHaveAttribute("aria-pressed", "true");
    await expect.poll(readPixels).toEqual(firstCustomPixels);
    await savedAfterRestart.first().press("Tab");
    await expect(remove.first()).toBeFocused();
    await remove.first().press("Enter");
    await expect(savedAfterRestart).toHaveCount(1);
    await expect.poll(readPixels).toEqual(firstCustomPixels);

    await app.close();
    app = await startApp(scratch);
    await showColors(app.page);
    await expect(app.page.getByRole("button", { name: /^Select custom color / })).toHaveCount(1);
    await expect(app.page.getByRole("group", { name: "Default colors" }).getByRole("button")).toHaveCount(12);
  } finally {
    await app.close();
  }
});

test("extreme folder colors retain a smooth gradient across the whole front face", async ({ scratch }, info) => {
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await setChinese(page);
    await page.getByRole("button", { name: "图标设计", exact: true }).click();
    await setAppearance(page, "深色");
    await page.setViewportSize({ width: 1160, height: 650 });
    await expect(page.getByRole("button", { name: "暂存设计" })).toBeEnabled();

    const saturation = page.getByRole("slider", { name: "饱和度", exact: true });
    const lightness = page.getByRole("slider", { name: "亮度", exact: true });
    const cases = [
      { preset: "石墨灰", hue: 218, saturation: 100, lightness: 0, key: "Home", name: "dark-blue" },
      { preset: "翡翠绿", hue: 143, saturation: 100, lightness: 100, key: "End", name: "light-green" },
      { preset: "银白色", hue: 218, saturation: 0, lightness: 100, key: "End", name: "near-white" },
    ];
    for (const sample of cases) {
      await page.getByRole("button", { name: sample.preset, exact: true }).click();
      await saturation.press(sample.saturation ? "End" : "Home");
      await lightness.press(sample.key);
      await expect(page.getByRole("slider", { name: "色相", exact: true })).toHaveValue(String(sample.hue));
      await expect(saturation).toHaveValue(String(sample.saturation));
      await expect(lightness).toHaveValue(String(sample.lightness));
      if (!sample.saturation) await expect(page.getByText("#F7F7F7", { exact: true })).toBeVisible();
      sample.stats = await page.getByRole("img", { name: "设计预览" }).evaluate((canvas) => {
        const context = canvas.getContext("2d");
        const { data, width } = context.getImageData(0, 0, canvas.width, canvas.height);
        let min = 255;
        let max = 0;
        for (let y = 94; y <= 194; y++) {
          for (let x = 39; x <= 217; x++) {
            const offset = (y * width + x) * 4;
            for (let channel = 0; channel < 3; channel++) {
              const tone = data[offset + channel];
              min = Math.min(min, tone);
              max = Math.max(max, tone);
            }
          }
        }

        const diagonal = Array.from({ length: 9 }, (_, index) => {
          const x = Math.round(42 + 172 * index / 8);
          const y = Math.round(98 + 90 * index / 8);
          let brightness = 0;
          for (let dy = -3; dy <= 3; dy++) {
            for (let dx = -3; dx <= 3; dx++) {
              const offset = ((y + dy) * width + x + dx) * 4;
              brightness += data[offset] * 0.2126 + data[offset + 1] * 0.7152 + data[offset + 2] * 0.0722;
            }
          }
          return brightness / 49;
        });
        return { min, max, diagonal };
      });
      await page.mouse.move(1, 1);
      await page.screenshot({ path: info.outputPath(sample.name + ".png"), animations: "disabled" });
    }
    for (const { name, stats } of cases.slice(0, 2)) {
      const { diagonal, min, max } = stats;
      const steps = diagonal.slice(1).map((value, index) => diagonal[index] - value);
      expect(Math.min(...steps), name + " minimum tonal change").toBeGreaterThan(1.5);
      expect(Math.max(...steps) / Math.min(...steps), name + " contrast between neighboring areas").toBeLessThan(2.1);
      expect(diagonal[0] - diagonal.at(-1), name + " total visible gradient").toBeGreaterThan(17);
      expect(min, name + " shadow channel headroom").toBeGreaterThan(1);
      expect(max, name + " highlight channel headroom").toBeLessThan(254);
    }
    expect(cases[0].stats.diagonal.at(-1)).toBeGreaterThan(24);
    expect(cases[1].stats.diagonal[0]).toBeLessThan(242);
    const white = cases[2].stats;
    expect(white.diagonal[0]).toBeGreaterThan(248);
    expect(white.diagonal.at(-1)).toBeGreaterThan(230);
    expect(white.diagonal[0] - white.diagonal.at(-1)).toBeGreaterThan(8);
    expect(white.max).toBeLessThan(254);
  } finally {
    await app.close();
  }
});

test("shared menus keep selection, dismiss outside and respect reduced motion", async ({ scratch }, info) => {
  const collections = [{ id: "test", title: "Sample collection" }];
  await cachePage(scratch, "catalog", 0, 100, "", 1, [catalogEntry("home", "Source folder", "test")]);
  await writeFile(path.join(scratch, "data", "cache", "collections_cache.json"), JSON.stringify({ total: 1, collections }));
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await page.evaluate(() => {
      const updater = window.__TAURI_INTERNALS__.convertFileSrc("plugin:updater|check", "ipc");
      const original = window.fetch;
      window.fetch = (input, options) => input === updater
        ? Promise.resolve(Response.json(null, { headers: { "Tauri-Response": "ok" } }))
        : original(input, options);
    });
    await setEnglish(page);
    await page.setViewportSize({ width: 960, height: 650 });
    const collection = page.getByRole("combobox", { name: "Icon collection" });
    const catalogMenu = page.getByRole("listbox", { name: "Icon collection" });
    await collection.click();
    await expect(catalogMenu.getByRole("option", { name: "All collections" })).toHaveAttribute("aria-selected", "true");
    await expect(catalogMenu).toHaveCSS("transition-duration", "0.15s, 0.15s, 0.15s, 0.15s");
    await page.screenshot({ path: info.outputPath("icon-collection-menu.png"), animations: "disabled" });
    await collection.click();
    await expect(catalogMenu).toHaveCount(0);
    await chooseOption(collection, "Sample collection");
    await expect(collection).toHaveText("Sample collection");
    await collection.click();
    const search = page.getByRole("searchbox", { name: "Search icons" });
    await search.click();
    await expect(catalogMenu).toHaveCount(0);
    await expect(search).toBeFocused();

    await page.setViewportSize({ width: MIN_WINDOW_WIDTH, height: 500 });
    const settings = await openSettings(page);
    await expect(settings.getByText(/^v\d+\.\d+\.\d+$/)).toBeVisible();
    await expect(settings.getByRole("button", { name: "Repair Icons" })).toBeInViewport({ ratio: 0.95 });
    await expect(settings.getByRole("button", { name: "Check for updates" })).toBeVisible();
    await settings.getByRole("button", { name: "Check for updates" }).click();
    await expect(settings.getByText("FolderPainter is up to date.")).toBeVisible();
    await expect(settings.getByRole("checkbox", { name: "Show in folder context menu" })).toBeVisible();
    await settings.getByRole("button", { name: "Follow system", exact: true }).click();
    await page.emulateMedia({ colorScheme: "dark", reducedMotion: "reduce" });
    await expect(page.locator("html")).toHaveClass(/dark/);
    const language = settings.getByRole("combobox", { name: "Language" });
    await language.press("ArrowDown");
    const languageMenu = settings.getByRole("listbox", { name: "Language" });
    await expect(languageMenu).toHaveCSS("transition-duration", "0s");
    await language.press("End");
    await language.press("Enter");
    await expect(settings.getByRole("combobox", { name: "语言" })).toHaveText("简体中文");
    await expect(settings.getByRole("listbox")).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("settings-zh-dark.png"), animations: "disabled" });
    await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" });
    await expect(page.locator("html")).not.toHaveClass(/dark/);
    await page.screenshot({ path: info.outputPath("settings-zh-light.png"), animations: "disabled" });
    await page.keyboard.press("Escape");
    await expect(settings).toBeHidden();
    await expect(page.getByRole("button", { name: "设置", exact: true })).toBeFocused();
  } finally {
    await app.close();
  }
});

test("cover modes preserve the folder contour and texture without clipping highlights", async ({ scratch }, info) => {
  const white = path.join(scratch, "White.bmp");
  const striped = path.join(scratch, "Cover.bmp");
  const pattern = solidVisualFixture(0, false);
  for (let y = 0; y < 48; y++) {
    for (let x = 0; x < 48; x++) {
      const pixel = 54 + (y * 48 + x) * 4;
      pattern[pixel] = 180 + x;
      pattern[pixel + 1] = 70 + y * 3;
      pattern[pixel + 2] = 225 - x * 3;
      if (x === 10 || x === 11) {
        pattern[pixel] = 30;
        pattern[pixel + 1] = 245;
        pattern[pixel + 2] = 35;
      }
      if (x >= 22 && x <= 34) {
        pattern[pixel] = 35;
        pattern[pixel + 1] = 102;
        pattern[pixel + 2] = 226;
      }
    }
  }
  await Promise.all([writeFile(white, solidVisualFixture(0xffffff, false)), writeFile(striped, pattern)]);
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await page.evaluate((paths) => {
      const dialog = window.__TAURI_INTERNALS__.convertFileSrc("plugin:dialog|open", "ipc");
      const original = window.fetch;
      window.fetch = (input, options) => input === dialog
        ? Promise.resolve(Response.json(paths.shift(), { headers: { "Tauri-Response": "ok" } }))
        : original(input, options);
    }, [white, striped]);
    await setEnglish(page);
    await setAppearance(page, "Dark");
    await page.setViewportSize({ width: 1100, height: 700 });
    await page.getByRole("button", { name: "Icon Designer", exact: true }).click();
    await page.getByRole("button", { name: "Cover image", exact: true }).click();
    const stage = page.getByRole("button", { name: "Stage design" });
    await expect(stage).toBeEnabled();
    const base = await canvasPng(page);
    const compare = () => page.getByRole("img", { name: "Design preview" }).evaluate(async (canvas, base) => {
      const original = new Image();
      original.src = base;
      await original.decode();
      const reference = document.createElement("canvas");
      reference.width = reference.height = canvas.width;
      const context = reference.getContext("2d");
      context.drawImage(original, 0, 0);
      const former = context.getImageData(0, 0, canvas.width, canvas.height).data;
      const next = canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height).data;
      const read = (data, x, y) => [...data.slice((y * canvas.width + x) * 4, (y * canvas.width + x) * 4 + 3)];
      const stripeCenter = (y) => {
        const stripe = [];
        for (let x = 40; x < 86; x++) {
          const [red, green, blue] = read(next, x, y);
          if (green - Math.max(red, blue) > 55) stripe.push(x);
        }
        return stripe.length ? (stripe[0] + stripe.at(-1)) / 2 : null;
      };
      return {
        sameSilhouette: next.every((value, index) => index % 4 !== 3 || former[index] === value),
        sameOpaquePixels: next.every((value, index) => next[index - index % 4 + 3] !== 255 || former[index] === value),
        originalTab: read(former, 50, 50),
        tab: read(next, 50, 50),
        belowTab: read(next, 50, 80),
        shoulder: read(next, 165, 64),
        lowerLeft: read(next, 23, 202),
        lowerRight: read(next, 232, 201),
        bottom: read(next, 180, 202),
        brightest: Math.max(...Array.from({ length: 110 }, (_, y) => read(next, 180, y + 65)[0])),
        orange: read(next, 128, 125),
        litOrange: read(next, 128, 67),
        rearStripe: stripeCenter(50),
        frontStripe: stripeCenter(95),
      };
    }, base);
    await page.getByRole("button", { name: "Choose image" }).click();
    await expect.poll(() => canvasPng(page)).not.toBe(base);
    const saturation = page.getByRole("slider", { name: "Saturation", exact: true });
    expect(await page.getByRole("slider").evaluateAll((sliders) => sliders.map((slider) => slider.getAttribute("aria-label"))))
      .toEqual(["Image size", "Saturation", "Opacity"]);
    await expect(saturation).toHaveValue("100");
    await expect(saturation).toHaveAttribute("max", "100");
    const fill = page.getByRole("group", { name: "Fill area" });
    await expect(fill.getByRole("button", { name: "Front", exact: true })).toHaveAttribute("aria-pressed", "true");
    const front = await compare();
    expect(front.sameSilhouette).toBe(true);
    expect(front.tab).toEqual(front.originalTab);
    for (const sample of [front.belowTab, front.shoulder, front.lowerLeft, front.lowerRight, front.bottom]) {
      expect(new Set(sample).size).toBe(1);
    }
    expect(front.brightest).toBeGreaterThan(248);
    expect(front.brightest).toBeLessThan(254);
    expect(front.bottom[0]).toBeGreaterThan(220);
    expect(front.shoulder[0] - front.bottom[0]).toBeGreaterThan(22);
    await page.screenshot({ path: info.outputPath("cover-front.png"), animations: "disabled" });

    await fill.getByRole("button", { name: "Whole folder" }).click();
    const whole = await compare();
    expect(whole.sameSilhouette).toBe(true);
    expect(new Set(whole.tab).size).toBe(1);
    expect(whole.tab).not.toEqual(front.tab);
    const opacity = page.getByRole("slider", { name: "Opacity", exact: true });
    await opacity.press("Home");
    await expect(opacity).toHaveValue("0");
    await expect.poll(async () => (await compare()).sameOpaquePixels).toBe(true);
    await opacity.press("End");

    await page.getByRole("button", { name: "Replace image" }).click();
    await expect.poll(async () => (await compare()).frontStripe).not.toBeNull();
    const { rearStripe, frontStripe, orange, litOrange } = await compare();
    expect(rearStripe).not.toBeNull();
    expect(Math.abs(frontStripe - rearStripe - 8)).toBeLessThanOrEqual(1);
    for (const [channel, source] of [226, 102, 35].entries()) {
      expect(Math.abs(orange[channel] - source)).toBeLessThanOrEqual(2);
    }
    expect(litOrange[0]).toBeGreaterThan(orange[0]);
    expect(Math.abs(litOrange[2] / litOrange[0] - orange[2] / orange[0])).toBeLessThan(0.01);
    const align = page.getByRole("group", { name: "Cover alignment" });
    const top = align.getByRole("button", { name: "Align top", exact: true });
    await top.click();
    const topPreview = await canvasPng(page);
    await align.getByRole("button", { name: "Align bottom", exact: true }).click();
    expect(await canvasPng(page)).not.toBe(topPreview);
    await expect(page.getByRole("spinbutton")).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("cover-whole.png"), animations: "disabled" });

    const fullColor = await canvasPng(page);
    const chroma = (sample) => Math.max(...sample) - Math.min(...sample);
    const fullChroma = chroma((await compare()).orange);
    expect(fullChroma).toBeGreaterThan(100);
    await saturation.fill("50");
    expect(Math.abs(chroma((await compare()).orange) - fullChroma / 2)).toBeLessThanOrEqual(1);
    await saturation.press("End");
    expect(await canvasPng(page)).toBe(fullColor);
    await saturation.press("Home");
    await expect(saturation).toHaveValue("0");
    const grayscale = await compare();
    expect(grayscale.sameSilhouette).toBe(true);
    for (const sample of [grayscale.tab, grayscale.orange, grayscale.litOrange]) {
      expect(chroma(sample)).toBe(0);
    }
    expect(grayscale.litOrange[0]).toBeGreaterThan(grayscale.orange[0]);
    await page.screenshot({ path: info.outputPath("cover-grayscale.png"), animations: "disabled" });
    const preview = await canvasPng(page);
    await stage.click();
    await expect(page.getByRole("img", { name: "Selected folder preview" })).toHaveAttribute("src", preview);
    await saturation.press("End");
    await expect(stage).toBeEnabled();
  } finally {
    await app.close();
  }
});

test("sticker results fill the panel and scroll independently at narrow and wide widths", async ({ scratch }, info) => {
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await setEnglish(page);
    await page.setViewportSize({ width: MIN_WINDOW_WIDTH, height: 500 });
    for (const name of ["Icon Library", "Icon Designer", "Import Image"]) {
      await expect(page.getByRole("button", { name, exact: true })).toBeInViewport({ ratio: 1 });
    }
    const undo = page.getByRole("button", { name: /^Undo/ });
    const redo = page.getByRole("button", { name: "Redo", exact: true });
    expect((await undo.boundingBox()).height).toBe((await redo.boundingBox()).height);
    await expect(undo.locator("span")).toBeHidden();
    await openStickerStudio(page);
    const list = page.getByTestId("sticker-scroll");
    const search = page.getByRole("searchbox", { name: "Search emoji" });
    const results = page.getByRole("group", { name: "Sticker results" });
    const first = results.getByRole("button").first();
    await expect(first).toBeInViewport({ ratio: 0.85, timeout: 15_000 });
    await expect(first).toHaveCSS("font-size", "26px");
    expect((await first.boundingBox()).width).toBeGreaterThanOrEqual(42);
    const emojiTags = page.getByRole("radiogroup", { name: "Sticker category" });
    await expect(emojiTags.getByRole("radio")).toHaveCount(10);
    await expect(page.getByRole("button", { name: /\d+ more categories/ })).toHaveCount(0);
    const firstName = await first.getAttribute("aria-label");
    const searchBox = await search.boundingBox();
    await list.evaluate((element) => { element.scrollTop = 480; });
    await expect(first).not.toHaveAttribute("aria-label", firstName);
    expect((await search.boundingBox()).y).toBe(searchBox.y);
    await expect(page.getByRole("button", { name: "Next page" })).toHaveCount(0);
    await search.fill("cat");
    await expect.poll(() => list.evaluate((element) => element.scrollTop)).toBe(0);
    await search.fill("");
    await page.screenshot({ path: info.outputPath("emoji-compact-light.png"), animations: "disabled" });

    await page.getByRole("button", { name: "Badges", exact: true }).click();
    await expect(first).toBeInViewport({ ratio: 0.85 });
    await expect(first.locator("svg")).toHaveCSS("width", "24px");

    if (existsSync("public/sf-symbols.local/index.json")) {
      const library = page.getByRole("combobox", { name: "Badge library" });
      await chooseOption(library, "SF Symbols");
      const sfResults = page.getByRole("group", { name: "SF Symbols results" });
      const sfSearch = page.getByRole("searchbox", { name: "Search SF Symbols" });
      const libraryBox = await library.boundingBox();
      const searchField = await sfSearch.boundingBox();
      expect(Math.abs(libraryBox.y + libraryBox.height / 2 - searchField.y - searchField.height / 2)).toBeLessThan(2);
      const expand = page.getByRole("button", { name: /\d+ more categories/ });
      await expect(expand).toBeVisible();
      await expect(expand).toHaveText("");
      const tags = page.getByRole("radiogroup", { name: "SF Symbols category" });
      const countShownRows = () => tags.getByRole("radio").evaluateAll((buttons) =>
        new Set(buttons.map((button) => button.getBoundingClientRect().top)).size);
      const peekHeight = () => tags.locator("button:disabled").first().evaluate((button) =>
        button.parentElement.parentElement.getBoundingClientRect().bottom - button.getBoundingClientRect().top);
      await expect.poll(countShownRows).toBe(1);
      await expect.poll(peekHeight).toBeCloseTo(12);
      await expect(sfResults.getByRole("button").first()).toBeInViewport({ ratio: 0.8 });
      await expand.click();
      const lastCategory = tags.getByRole("radio").last();
      await expect(lastCategory).toBeInViewport({ ratio: 0.99 });
      await expect(tags.locator("..")).toHaveCSS("overflow-y", "clip");
      const collapse = page.getByRole("button", { name: "Fewer categories" });
      await expect(collapse).toBeInViewport({ ratio: 0.99 });
      await expect(collapse).toHaveText("");
      await page.screenshot({ path: info.outputPath("sticker-categories-expanded.png"), animations: "disabled" });
      const arrows = page.getByRole("radio", { name: "Arrows", exact: true });
      await arrows.click();
      await collapse.click();
      await expect(arrows).toBeChecked();
      await expect(arrows).toBeInViewport({ ratio: 0.9 });
      await page.getByRole("radio", { name: "All categories", exact: true }).click();
      await page.setViewportSize({ width: 1120, height: 700 });
      await expect(expand).toBeVisible();
      await expect.poll(countShownRows).toBe(2);
      await expect.poll(peekHeight).toBeCloseTo(12);
      await page.screenshot({ path: info.outputPath("categories-two-rows-peek.png"), animations: "disabled" });
      await page.setViewportSize({ width: 1260, height: 800 });
      await expect(expand).toHaveCount(0);
      const wideLibrary = await library.boundingBox();
      const wideSearch = await sfSearch.boundingBox();
      expect(Math.abs(wideLibrary.y + wideLibrary.height / 2 - wideSearch.y - wideSearch.height / 2)).toBeLessThan(2);
      await setAppearance(page, "Dark");
      const symbol = sfResults.getByRole("button").first();
      await expect(symbol).toBeEnabled();
      await expect(symbol.locator("svg")).toHaveCSS("width", "32px");
      await symbol.click();
      const wide = await list.boundingBox();
      await expect.poll(() => sfResults.getByRole("button").count()).toBeGreaterThan(36);
      expect(wide.height).toBeGreaterThan(300);
      await page.screenshot({ path: info.outputPath("sf-symbols-wide-dark.png"), animations: "disabled" });
      await page.setViewportSize({ width: 800, height: 500 });
      const controls = page.getByRole("region", { name: "Sticker controls" });
      const horizontal = controls.getByRole("group", { name: "Horizontal alignment" });
      const vertical = controls.getByRole("group", { name: "Vertical alignment" });
      const weight = controls.getByRole("combobox", { name: "Badge weight" });
      const remove = controls.getByRole("button", { name: "Remove sticker" });
      await expect.poll(async () => {
        const [selector, alignment] = await Promise.all([weight.boundingBox(), horizontal.boundingBox()]);
        return alignment.y - selector.y - selector.height;
      }).toBeGreaterThan(0);
      await expect(remove).toBeInViewport({ ratio: 0.99 });
      const [left, right, deleteButton] = await Promise.all(
        [horizontal, vertical, remove].map((control) => control.boundingBox()));
      expect(right.y).toBe(left.y);
      expect(Math.abs(deleteButton.y + deleteButton.height / 2 - left.y - left.height / 2)).toBeLessThan(1);
      await expect(symbol.locator("svg")).toHaveCSS("width", "28px");
      await page.screenshot({ path: info.outputPath("sf-symbols-compact-dark.png"), animations: "disabled" });
      await weight.press("Enter");
      const menu = page.getByRole("listbox", { name: "Badge weight" });
      await expect(menu.getByRole("option", { name: "Regular" })).toHaveAttribute("aria-selected", "true");
      await expect(menu).toHaveAttribute("data-side", "top");
      await page.screenshot({ path: info.outputPath("badge-weight-menu-dark.png"), animations: "disabled" });
      await weight.press("Home");
      await weight.press("Enter");
      await expect(weight).toHaveText("Thin");
      await expect(weight).toBeFocused();
      await weight.press("ArrowDown");
      await weight.press("End");
      await weight.press("Escape");
      await expect(weight).toHaveText("Thin");
      await expect(menu).toHaveCount(0);

      await page.setViewportSize({ width: MIN_WINDOW_WIDTH, height: 500 });
      await expect(page.getByRole("complementary")).toHaveCSS("width", "208px");
      const canvas = page.getByRole("img", { name: "Design preview" });
      const canvasCard = page.getByRole("region", { name: "Icon canvas" });
      expect((await canvasCard.boundingBox()).width).toBeGreaterThanOrEqual(282);
      const browser = page.getByRole("region", { name: "Browse stickers" });
      await expect.poll(async () => {
        const [preview, picker] = await Promise.all([canvasCard.boundingBox(), browser.boundingBox()]);
        return Math.abs(picker.y - preview.y);
      }).toBeLessThan(1);
      const [canvasCardBox, browserBox] = await Promise.all([canvasCard.boundingBox(), browser.boundingBox()]);
      expect(browserBox.x).toBeGreaterThan(canvasCardBox.x + canvasCardBox.width);
      expect((await browser.boundingBox()).width).toBeGreaterThanOrEqual(240);
      await expect(browser).toBeInViewport({ ratio: 0.99 });
      await controls.scrollIntoViewIfNeeded();
      const canvasBox = await canvas.boundingBox();
      await controls.evaluate((element) => { element.scrollTop = element.scrollHeight; });
      await expect.poll(() => controls.evaluate((element) => element.scrollTop)).toBeGreaterThan(0);
      expect(await canvas.boundingBox()).toEqual(canvasBox);
      await expect(horizontal.getByRole("button")).toHaveCount(3);
      await expect(vertical.getByRole("button")).toHaveCount(3);
      await page.mouse.move(1, 1);
      await page.screenshot({ path: info.outputPath("sf-symbols-narrow-dark.png"), animations: "disabled" });

      await page.setViewportSize({ width: 1060, height: 700 });
      const badgeColor = await selectStickerColor(page, "Indigo");
      await openTextSticker(page);
      const input = page.getByRole("textbox", { name: "Text & emoji" });
      await input.fill("Aa 123");
      const colorPanel = page.getByRole("region", { name: "Sticker color", exact: true });
      const readColor = () => colorPanel.getByText(/^#[\da-f]{6}$/i).locator("span")
        .evaluate((element) => getComputedStyle(element).backgroundColor.match(/\d+/g).map(Number));
      expect(await readColor()).toEqual(badgeColor);
      await expect(page.getByRole("button", { name: "Bold", exact: true })).toBeVisible();
      const fontPreviews = page.getByRole("group", { name: "Font previews" });
      await expect(fontPreviews.getByRole("button").first()).toContainText("Aa 123");
      await expect(canvasCard.getByRole("textbox")).toHaveCount(0);
      await page.screenshot({ path: info.outputPath("text-font-previews.png"), animations: "disabled" });
      const textColor = await selectStickerColor(page, "Amber");
      await page.getByRole("button", { name: "Badges", exact: true }).click();
      await sfResults.getByRole("button").first().click();
      expect(await readColor()).toEqual(textColor);

      await page.setViewportSize({ width: 1640, height: 960 });
      await expect.poll(async () => {
        const boxes = await Promise.all([weight, horizontal, vertical, remove].map((control) => control.boundingBox({ timeout: 1000 })));
        const centers = boxes.map((box) => box.y + box.height / 2);
        return Math.max(...centers) - Math.min(...centers);
      }).toBeLessThan(2);
      await expect(page.getByRole("button", { name: "Sticker color", exact: true })).toHaveCount(0);
      await expect(colorPanel.getByRole("button", { name: "Close", exact: true })).toHaveCount(0);
      await expect(colorPanel.getByRole("group", { name: "Default colors" })).toBeVisible();
      await expect(colorPanel.getByRole("slider", { name: "Lightness" })).toBeInViewport({ ratio: 1 });
      const previewBox = await canvas.boundingBox();
      const panelBox = await colorPanel.boundingBox();
      expect(panelBox.y).toBeGreaterThan(previewBox.y + previewBox.height);
      expect(panelBox.x + panelBox.width).toBeLessThan((await canvasCard.boundingBox()).x + (await canvasCard.boundingBox()).width);
      await page.screenshot({ path: info.outputPath("sticker-color.png"), animations: "disabled" });
    }
  } finally {
    await app.close();
  }
});

test("draft edits preserve the staged icon until restaging, and import accepts a native drop", async ({ scratch }, info) => {
  const target = path.join(scratch, "Icon workflow");
  const fixture = path.join(scratch, "Import test.bmp");
  await mkdir(target);
  await writeFile(fixture, solidVisualFixture(0x05ae81, false));
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await setEnglish(page);
    await page.setViewportSize({ width: MIN_WINDOW_WIDTH, height: 500 });
    await page.getByRole("button", { name: "Icon Designer", exact: true }).click();
    const mint = page.getByRole("button", { name: "Teal Mint" });
    await mint.click();
    await expect(mint).toHaveAttribute("aria-pressed", "true");
    const mintPreview = await canvasPng(page);
    await page.getByRole("slider", { name: "Lightness" }).press("ArrowRight");
    await expect.poll(() => canvasPng(page)).not.toBe(mintPreview);
    const stage = page.getByRole("button", { name: "Stage design" });
    const stageIcon = async () => {
      const saved = page.waitForResponse("**/save_designed_icon");
      await stage.click();
      return (await saved).json();
    };
    const stagedPreview = await canvasPng(page);
    const firstIcon = await stageIcon();
    await dropTestFolder(page, target);
    const apply = page.getByRole("button", { name: "Apply to Folder", exact: true });
    const applied = page.getByRole("button", { name: "Applied to this folder" });
    const selectedPreview = page.getByRole("img", { name: "Selected folder preview" });
    await expect(apply).toBeEnabled();

    await page.getByRole("button", { name: "Stickers", exact: true }).click();
    await openTextSticker(page);
    const input = page.getByRole("textbox", { name: "Text & emoji" });
    await input.fill("Latest");
    expect(await canvasPng(page)).not.toBe(stagedPreview);
    await expect(page.getByText("Staged icon ready to apply")).toBeInViewport();
    await expect(selectedPreview).toHaveAttribute("src", stagedPreview);
    await expect(stage).toBeEnabled();
    await expect(apply).toBeEnabled();
    await page.screenshot({ path: info.outputPath("staged-icon-with-draft-edits.png"), animations: "disabled" });
    await apply.click();
    await expect(applied).toBeDisabled();
    expect(await readDesktopIni(target)).toContain(`IconResource=${firstIcon},0`);
    await page.getByRole("button", { name: "Badges", exact: true }).click();
    await page.getByRole("searchbox", { name: "Search badges" }).fill("warning");
    await page.getByRole("button", { name: "Warning", exact: true }).click();
    await expect(stage).toBeEnabled();
    const badge = await canvasPng(page);
    await openTextSticker(page);
    await input.focus();
    expect(await canvasPng(page)).toBe(badge);
    await expect(applied).toBeDisabled();
    const updatedIcon = await stageIcon();
    expect(updatedIcon).not.toBe(firstIcon);
    await expect(selectedPreview).toHaveAttribute("src", badge);
    await apply.click();
    await expect(applied).toBeDisabled();
    await expect(applied).toBeInViewport();
    expect(await readDesktopIni(target)).toContain(`IconResource=${updatedIcon},0`);

    const history = page.getByRole("button", { name: "View recent update history" });
    await history.press("Enter");
    const historyDialog = page.getByRole("dialog", { name: "Recent Icon Updates" });
    await expect(historyDialog).toBeVisible();
    await expect(historyDialog.getByRole("button", { name: "Close", exact: true }).first()).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(history).toBeFocused();

    await page.getByRole("button", { name: "Reset preview to default Windows folder" }).click();
    await expect(stage).toBeEnabled();
    await page.getByRole("button", { name: "Import Image", exact: true }).click();
    const importButton = page.getByRole("button", { name: /Drop image here or click to browse/ });
    await importButton.focus();
    await expect(importButton).toBeFocused();
    await expect.poll(async () => {
      await emitNativeDrag(page, "enter", [fixture], true, "image-drop-zone");
      return importButton.getAttribute("data-drag-over");
    }).toBe("true");
    await emitNativeDrag(page, "drop", [fixture], true, "image-drop-zone");
    await expect(page.getByText("New Icon Ready to Apply")).toBeVisible();
  } finally {
    await app.close();
  }
});

test("catalog requests stalled at the network keep Windows font IPC and navigation responsive", async ({ scratch }, info) => {
  await cachePage(scratch, "catalog", 0, 100, "", 1, [catalogEntry("home", "Source folder", "test")]);
  await cachePage(scratch, "catalog", 0, 100, "paper", 1, [catalogEntry("paper", "Paper folder", "test")]);
  const pending = new Set();
  let requests = 0;
  const proxy = net.createServer((socket) => {
    pending.add(socket);
    socket.once("close", () => pending.delete(socket));
    socket.on("error", () => {});
    socket.once("data", () => {
      requests++;
      const timer = setTimeout(() => socket.end("HTTP/1.1 502 Test proxy\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"), 3500);
      socket.once("close", () => clearTimeout(timer));
    });
  });
  const port = await listen(proxy);
  const proxyUrl = "http://" + LOCALHOST + ":" + port;
  let app;
  try {
    app = await startApp(scratch, { HTTPS_PROXY: proxyUrl, HTTP_PROXY: proxyUrl, ALL_PROXY: proxyUrl, NO_PROXY: "127.0.0.1,localhost" });
    const { page } = app;
    await setEnglish(page);
    const search = page.getByRole("searchbox", { name: "Search icons" });
    await search.pressSequentially("folder");
    await expect(search).toHaveValue("folder");
    const before = requests;
    await search.fill("cat");
    await expect.poll(() => requests, { timeout: 3000 }).toBeGreaterThan(before);
    const start = performance.now();
    const cache = page.getByRole("button", { name: "Cache", exact: true });
    await cache.click();
    await expect(page.getByRole("dialog", { name: "Clear icon cache?" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(cache).toBeFocused();
    await openStickerStudio(page);
    await openTextSticker(page);
    await page.getByRole("textbox", { name: "Text & emoji" }).pressSequentially("responsive");
    await page.getByRole("searchbox", { name: "Search fonts" }).fill("Arial");
    await expect(page.getByRole("button", { name: "Arial", exact: true })).toBeVisible({ timeout: 2000 });
    const duration = Math.round(performance.now() - start);
    expect(duration).toBeLessThan(2200);
    await info.attach("responsive-window", {
      body: JSON.stringify({ blockedNetworkMs: 3500, controlsAndFontsMs: duration }),
      contentType: "application/json",
    });
    expect(pending.size).toBeGreaterThan(0);
    await expect(page.getByRole("textbox", { name: "Text & emoji" })).toHaveValue("responsive");

    await page.getByRole("button", { name: "Icon Library", exact: true }).click();
    const previousRequests = requests;
    await search.fill("slow");
    await expect.poll(() => requests).toBeGreaterThan(previousRequests);
    await search.fill("paper");
    await expect(page.getByRole("button", { name: "Paper folder" })).toBeVisible({ timeout: 1500 });
    await expect.poll(() => pending.size).toBe(0);
    await expect(page.getByRole("button", { name: "Paper folder" })).toBeVisible();
    await expect(page.getByText("Could not load online icons.")).toHaveCount(0);
  } finally {
    await app?.close();
    for (const socket of pending) socket.destroy();
    await new Promise((resolve) => proxy.close(resolve));
  }
});

test("online stickers scroll and filter collections across catalog pages", async ({ scratch }) => {
  await cachePage(scratch, "stickers", 0, 500, ":", 38,
    Array.from({ length: 36 }, (_, index) => catalogEntry("face-" + index, "Face " + index, "smileys-emotion")));
  await cachePage(scratch, "stickers", 36, 36, ":", 38, [
    catalogEntry("cat", "Cat face", "animals-nature"),
    catalogEntry("apple", "Green apple", "food-drink"),
  ]);
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await setEnglish(page);
    await openStickerStudio(page);
    await page.getByRole("button", { name: "Online stickers" }).click();
    const items = page.getByLabel("Sticker results");
    await expect(items.getByRole("button").first()).toBeVisible();
    await page.getByTestId("sticker-scroll").evaluate((element) => { element.scrollTop = element.scrollHeight; });
    await expect(items.getByRole("button", { name: "Cat face" })).toBeInViewport();
    const category = page.getByRole("radiogroup", { name: "Sticker category" });
    await category.getByRole("radio", { name: "Animals & Nature" }).click();
    await expect(items.getByRole("button")).toHaveCount(1);
    await expect(items.getByRole("button", { name: "Cat face" })).toBeVisible();
    await category.getByRole("radio", { name: "Food & Drink" }).click();
    await expect(items.getByRole("button")).toHaveCount(1);
    await expect(items.getByRole("button", { name: "Green apple" })).toBeVisible();
    await page.getByRole("searchbox", { name: "Search stickers" }).fill("cat");
    await expect(page.getByText("No stickers match these filters.")).toBeVisible();
  } finally {
    await app.close();
  }
});

test("badges support category, bilingual search and weights that match the staged preview", async ({ scratch }) => {
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await setEnglish(page);
    await openStickerStudio(page);
    const stage = page.getByRole("button", { name: "Stage design" });
    await expect(stage).toBeEnabled();
    const base = await canvasPng(page);
    await page.getByRole("button", { name: "Badges", exact: true }).click();
    const category = page.getByRole("radiogroup", { name: "Badge category" });
    const search = page.getByRole("searchbox", { name: "Search badges" });
    const results = page.getByLabel("Sticker results");
    await category.getByRole("radio", { name: "Files & Work" }).click();
    await expect(results.getByRole("button", { name: "Document", exact: true })).toBeVisible();
    await expect(results.getByRole("button", { name: "Code", exact: true })).toHaveCount(0);
    await search.fill("代码");
    await expect(page.getByText("No stickers match these filters.")).toBeVisible();
    await category.getByRole("radio", { name: "Development" }).click();
    await expect(results.getByRole("button", { name: "Code", exact: true })).toBeVisible();
    await search.fill("git.branch");
    await expect(results.getByRole("button")).toHaveCount(1);
    await expect(results.getByRole("button", { name: "Git Branch", exact: true })).toBeVisible();
    await search.fill("code");
    await page.getByRole("button", { name: "Code", exact: true }).click();
    await expect(page.getByRole("group", { name: "Vertical alignment", exact: true })).toBeVisible();
    await expect(stage).toBeEnabled();
    const untinted = await canvasPng(page);
    expect(untinted).not.toBe(base);
    await selectStickerColor(page, "Indigo");
    await expect.poll(() => canvasPng(page)).not.toBe(untinted);
    const regular = await canvasPng(page);
    const weight = page.getByRole("combobox", { name: "Badge weight" });
    await expect(weight).toHaveText("Regular");
    await chooseOption(weight, "Thin");
    await expect(stage).toBeEnabled();
    const thinCanvas = await canvasPng(page);
    expect(thinCanvas).not.toBe(regular);
    await chooseOption(weight, "Thick");
    await expect(stage).toBeEnabled();
    const thickCanvas = await canvasPng(page);
    expect(thickCanvas).not.toBe(thinCanvas);
    expect(thickCanvas).not.toBe(regular);
    await page.getByRole("button", { name: "Align top", exact: true }).press("ArrowUp");
    const canvas = await canvasPng(page);
    await stage.click();
    await expect(page.getByRole("img", { name: "Selected folder preview" })).toHaveAttribute("src", canvas);
  } finally {
    await app.close();
  }
});

test("optical alignment preserves the visible margins when the sticker changes", async ({ scratch }, info) => {
  test.skip(!existsSync("public/sf-symbols.local/index.json"), "The local SF Symbols pack supplies the two reported badges.");
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await setEnglish(page);
    await page.setViewportSize({ width: 1240, height: 725 });
    await setAppearance(page, "Dark");
    await openStickerStudio(page);
    const stage = page.getByRole("button", { name: "Stage design" });
    await expect(stage).toBeEnabled();
    const background = await canvasPng(page);
    const readVisibleMargins = () => page.getByRole("img", { name: "Design preview" }).evaluate(async (canvas, base) => {
      const image = new Image();
      image.src = base;
      await image.decode();
      const context = canvas.getContext("2d");
      const backgroundCanvas = new OffscreenCanvas(canvas.width, canvas.height);
      const backgroundContext = backgroundCanvas.getContext("2d");
      backgroundContext.drawImage(image, 0, 0);
      const { data: original } = backgroundContext.getImageData(0, 0, canvas.width, canvas.height);
      const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
      let left = canvas.width;
      let right = 0;
      let top = canvas.height;
      let bottom = 0;
      let mass = 0;
      let weightedX = 0;
      for (let y = 0; y < canvas.height; y++) {
        for (let x = 0; x < canvas.width; x++) {
          const index = (y * canvas.width + x) * 4;
          const difference = Math.max(
            Math.abs(data[index] - original[index]),
            Math.abs(data[index + 1] - original[index + 1]),
            Math.abs(data[index + 2] - original[index + 2]),
          );
          if (difference < 25) continue;
          left = Math.min(left, x);
          right = Math.max(right, x + 1);
          top = Math.min(top, y);
          bottom = Math.max(bottom, y + 1);
          mass += difference;
          weightedX += (x + 0.5) * difference;
        }
      }
      return { left, top, right: 240 - right, bottom: 210 - bottom, boxCenterX: (left + right) / 2, massX: weightedX / mass };
    }, background);
    const checkMargins = async () => {
      const { right, bottom } = await readVisibleMargins();
      expect(Math.abs(right - 10)).toBeLessThanOrEqual(2);
      expect(Math.abs(bottom - 10)).toBeLessThanOrEqual(2);
    };

    await openTextSticker(page);
    await page.getByRole("textbox", { name: "Text & emoji" }).fill("A");
    const size = page.getByRole("slider", { name: "Size", exact: true });
    await size.press("ArrowRight");
    const opacity = page.getByRole("slider", { name: "Opacity", exact: true });
    for (let step = 0; step < 4; step++) await opacity.press("PageDown");
    for (let step = 0; step < 4; step++) await opacity.press("ArrowLeft");
    await expect(opacity).toHaveValue("56");
    const align = (name) => page.getByRole("button", { name, exact: true });
    await align("Align right").click();
    await align("Align bottom").click();
    await expect(align("Align right")).toHaveAttribute("aria-pressed", "true");
    await expect(align("Align bottom")).toHaveAttribute("aria-pressed", "true");
    await checkMargins();
    await page.screenshot({ path: info.outputPath("optical-text.png"), animations: "disabled" });

    await page.getByRole("button", { name: "Badges", exact: true }).click();
    await chooseOption(page.getByRole("combobox", { name: "Badge library" }), "SF Symbols");
    const search = page.getByRole("searchbox", { name: "Search SF Symbols" });
    for (const [name, filename] of [
      ["camera.macro.circle.fill", "optical-flower.png"],
      ["car.top.lane.dashed.arrowtriangle.inward.fill", "optical-car.png"],
    ]) {
      await search.fill(name);
      await page.getByRole("button", { name, exact: true }).click();
      await expect(stage).toBeEnabled();
      if (name === "camera.macro.circle.fill") await selectStickerColor(page, "Graphite");
      await expect(align("Align right")).toHaveAttribute("aria-pressed", "true");
      await expect(align("Align bottom")).toHaveAttribute("aria-pressed", "true");
      await checkMargins();
      await page.screenshot({ path: info.outputPath(filename), animations: "disabled" });
    }

    await size.press("PageUp");
    await checkMargins();

    await openTextSticker(page);
    await page.getByRole("textbox", { name: "Text & emoji" }).fill("L");
    await align("Align horizontally centered").click();
    await expect(align("Align horizontally centered")).toHaveAttribute("aria-pressed", "true");
    const { boxCenterX, massX } = await readVisibleMargins();
    expect(boxCenterX).toBeGreaterThan(129);
    expect(Math.abs(massX - 128)).toBeLessThan(Math.abs(massX - boxCenterX));

    await align("Align bottom").press("ArrowUp");
    await expect(page.getByRole("group", { name: "Vertical alignment", exact: true }).locator("button[aria-pressed=true]")).toHaveCount(0);
    await expect(align("Align horizontally centered")).toHaveAttribute("aria-pressed", "true");
    const preview = await canvasPng(page);
    await stage.click();
    await expect(page.getByRole("img", { name: "Selected folder preview" })).toHaveAttribute("src", preview);

    await page.getByRole("button", { name: "Badges", exact: true }).click();
    await search.fill("arrow.up.left.circle.fill");
    await page.getByRole("button", { name: "arrow.up.left.circle.fill", exact: true }).click();
    await expect(stage).toBeEnabled();
    await selectStickerColor(page, "Amber");
    await opacity.press("End");
    const fromSize = Number(await size.inputValue());
    for (let step = 0; step < Math.abs(fromSize - 40); step++) {
      await size.press(fromSize > 40 ? "ArrowLeft" : "ArrowRight");
    }
    await expect(size).toHaveValue("40");
    await align("Align left").click();
    await align("Align top").click();
    await expect(align("Align left")).toHaveAttribute("aria-pressed", "true");
    await expect(align("Align top")).toHaveAttribute("aria-pressed", "true");
    const leftTop = await readVisibleMargins();
    expect(Math.abs(leftTop.left - 26)).toBeLessThanOrEqual(2);
    expect(Math.abs(leftTop.top - 84)).toBeLessThanOrEqual(2);
    await page.screenshot({ path: info.outputPath("contour-left.png"), animations: "disabled" });

    await search.fill("arrow.uturn.up.square.fill");
    await page.getByRole("button", { name: "arrow.uturn.up.square.fill", exact: true }).click();
    await expect(stage).toBeEnabled();
    await align("Align horizontally centered").click();
    await expect(align("Align horizontally centered")).toHaveAttribute("aria-pressed", "true");
    await expect(align("Align top")).toHaveAttribute("aria-pressed", "true");
    expect(Math.abs((await readVisibleMargins()).top - 84)).toBeLessThanOrEqual(2);
    await page.screenshot({ path: info.outputPath("contour-center.png"), animations: "disabled" });

    await align("Align right").click();
    await expect(align("Align right")).toHaveAttribute("aria-pressed", "true");
    const rightTop = await readVisibleMargins();
    expect(Math.abs(rightTop.top - 72)).toBeLessThanOrEqual(2);
    expect(Math.abs(rightTop.right - 10)).toBeLessThanOrEqual(2);
    await page.screenshot({ path: info.outputPath("contour-right.png"), animations: "disabled" });

    await size.press("End");
    await expect(align("Align top")).toHaveAttribute("aria-pressed", "true");
    expect(Math.abs((await readVisibleMargins()).top - 84)).toBeLessThanOrEqual(2);
  } finally {
    await app.close();
  }
});

test("the local SF Symbols pack supports search and Apple weights that stage offline", async ({ scratch }) => {
  const pack = "public/sf-symbols.local";
  test.skip(!existsSync(`${pack}/index.json`), "The local SF Symbols vector pack is required.");
  const index = JSON.parse(await readFile(`${pack}/index.json`, "utf8"));
  const app = await startApp(scratch);
  try {
    const { page } = app;
    await setEnglish(page);
    await page.route(/^https?:\/\/(?!(?:localhost|127\.0\.0\.1|tauri\.localhost|ipc\.localhost)(?::|\/))/, (route) => route.abort());
    await page.setViewportSize({ width: 1260, height: 800 });
    await openStickerStudio(page);
    await page.getByRole("button", { name: "Badges", exact: true }).click();
    await chooseOption(page.getByRole("combobox", { name: "Badge library" }), "SF Symbols");
    const results = page.getByLabel("SF Symbols results");
    const category = page.getByRole("radiogroup", { name: "SF Symbols category" });
    const search = page.getByRole("searchbox", { name: "Search SF Symbols" });
    const first = results.getByRole("button").first();
    await expect(first).toBeEnabled();
    const firstName = await first.getAttribute("aria-label");
    await page.getByTestId("sticker-scroll").evaluate((element) => { element.scrollTop = 700; });
    await expect(first).not.toHaveAttribute("aria-label", firstName);

    await search.fill("folder.fill");
    const folder = results.getByRole("button", { name: "folder.fill", exact: true });
    await expect(folder).toBeEnabled();
    await category.getByRole("radio", { name: "Arrows" }).click();
    await expect(folder).toHaveCount(0);
    await category.getByRole("radio", { name: "Objects & Tools" }).click();
    await expect(folder).toBeEnabled();
    await search.fill("文件夹 fill");
    await expect(folder).toBeEnabled();

    await search.fill("folder");
    const outline = results.getByRole("button", { name: "folder", exact: true });
    const before = await canvasPng(page);
    await outline.click();
    await expect(outline).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByRole("group", { name: "Vertical alignment", exact: true })).toBeVisible();
    const stage = page.getByRole("button", { name: "Stage design" });
    await expect(stage).toBeEnabled();
    const symbol = await canvasPng(page);
    expect(symbol).not.toBe(before);
    const badgeRgb = await selectStickerColor(page);
    await expect.poll(() => canvasPng(page)).not.toBe(symbol);
    const regularCanvas = await canvasPng(page);
    const weight = page.getByRole("combobox", { name: "Badge weight" });
    const stagedPreview = page.getByRole("img", { name: "Selected folder preview" });
    if (!index.hasWeights) {
      await expect(weight).toHaveCount(0);
      await stage.click();
      await expect(stagedPreview).toHaveAttribute("src", regularCanvas);
      return;
    }

    const indexInPack = index.symbols.findIndex(([name]) => name === "folder");
    const block = Math.floor(indexInPack / index.blockSize);
    const variants = JSON.parse(await readFile(`${pack}/weights-${block}.json`, "utf8"));
    const [thinPath, boldPath] = variants[indexInPack % index.blockSize];
    const renderedPath = page.locator("span[hidden] > svg[width='192'] > path");
    const badgePixels = () => page.getByRole("img", { name: "Design preview" }).evaluate((canvas, rgb) => {
      const pixels = canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height).data;
      let matching = 0;
      for (let i = 0; i < pixels.length; i += 4) {
        if (pixels[i] === rgb[0] && pixels[i + 1] === rgb[1] && pixels[i + 2] === rgb[2] && pixels[i + 3] === 255) matching++;
      }
      return matching;
    }, badgeRgb);
    await expect(weight).toHaveText("Regular");
    const regularPixels = await badgePixels();

    await chooseOption(weight, "Thin");
    await expect(renderedPath).toHaveAttribute("d", thinPath);
    await expect(stage).toBeEnabled();
    const thinPixels = await badgePixels();
    expect(thinPixels).toBeGreaterThan(0);
    expect(thinPixels).toBeLessThan(regularPixels);

    await chooseOption(weight, "Bold");
    await expect(renderedPath).toHaveAttribute("d", boldPath);
    await expect(stage).toBeEnabled();
    expect(await badgePixels()).toBeGreaterThan(regularPixels);
    const boldCanvas = await canvasPng(page);
    await stage.click();
    await expect(stagedPreview).toHaveAttribute("src", boldCanvas);

    await chooseOption(weight, "Regular");
    await expect(stage).toBeEnabled();
    expect(await canvasPng(page)).toBe(regularCanvas);

    const readPath = async (name) => {
      const id = index.symbols.findIndex(([symbol]) => symbol === name);
      const block = JSON.parse(await readFile(`${pack}/paths-${Math.floor(id / index.blockSize)}.json`, "utf8"));
      return block[id % index.blockSize];
    };
    const center = page.getByRole("button", { name: "Align horizontally centered" });
    const top = page.getByRole("button", { name: "Align top", exact: true });
    await expect(center).toHaveAttribute("aria-pressed", "true");
    await expect(center.locator("path")).toHaveAttribute("d", await readPath("align.horizontal.center.fill"));
    await expect(top.locator("path")).toHaveAttribute("d", await readPath("align.vertical.top"));
    await top.click();
    await expect(top.locator("path")).toHaveAttribute("d", await readPath("align.vertical.top.fill"));

    await search.fill("arrow");
    const arrows = category.getByRole("radio", { name: "Arrows", exact: true });
    await arrows.click();
    await expect(first).toBeEnabled();
    await first.click();
    const selectedName = await first.getAttribute("aria-label");
    await page.getByRole("button", { name: "Base color", exact: true }).click();
    await page.getByRole("button", { name: "Indigo", exact: true }).click();
    const stickers = page.getByRole("button", { name: "Stickers", exact: true });
    await stickers.click();
    await expect(page.getByRole("combobox", { name: "Badge library" })).toHaveText("SF Symbols");
    await expect(arrows).toBeChecked();
    await expect(search).toHaveValue("arrow");
    await expect(results.getByRole("button", { name: selectedName, exact: true })).toHaveAttribute("aria-pressed", "true");

    const list = page.getByTestId("sticker-scroll");
    await list.evaluate((element) => { element.scrollTop = 660; });
    const scroll = await list.evaluate((element) => element.scrollTop);
    expect(scroll).toBeGreaterThan(0);
    await page.getByRole("button", { name: "Cover image", exact: true }).click();
    await stickers.click();
    await expect.poll(() => list.evaluate((element) => element.scrollTop)).toBe(scroll);
  } finally {
    await app.close();
  }
});
