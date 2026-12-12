import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");

const CATEGORIES = [
  "Files & Folders",
  "Developer & Code",
  "Media & Fun",
  "Work & Study",
  "Web & Social",
  "Tools & Devices",
  "Security",
  "Nature & Weather",
  "Arrows & Shapes",
];

const CATEGORY_RULES = [
  {
    idx: 1, // Developer & Code
    tokens: [
      "code", "git", "terminal", "database", "sql", "api", "bug", "braces", "brackets",
      "cpu", "binary", "regex", "webhook", "sdk", "server", "container", "docker", "command",
      "variable", "function", "debug", "compile", "branch", "commit", "merge", "pull",
      "markdown", "json", "xml", "html", "css", "php", "python", "rust", "script",
    ],
  },
  {
    idx: 6, // Security
    tokens: [
      "shield", "lock", "unlock", "key", "password", "fingerprint", "face-id", "auth",
      "firewall", "scan", "spy", "incognito", "certificate", "verified", "alert-triangle",
      "vault", "mask", "ban", "security", "access",
    ],
  },
  {
    idx: 2, // Media & Fun
    tokens: [
      "music", "video", "camera", "photo", "image", "picture", "film", "movie", "clapperboard",
      "game", "gamepad", "joystick", "dice", "trophy", "medal", "headphones", "headset",
      "speaker", "volume", "mic", "microphone", "radio", "tv", "play", "pause", "playlist",
      "disc", "vinyl", "guitar", "piano", "drum", "palette", "brush", "paint", "ticket",
      "sparkles", "wand", "gift", "balloon", "party", "puzzle", "chess", "cards",
    ],
  },
  {
    idx: 0, // Files & Folders
    tokens: [
      "file", "folder", "archive", "zip", "pdf", "csv", "txt", "doc", "document",
      "clipboard", "notebook", "note", "notes", "page", "pages", "inbox", "tray",
      "box", "package", "packages", "stack", "layers", "copy", "duplicate", "download",
      "upload", "export", "import", "save", "trash", "bin", "recycle", "paperclip",
    ],
  },
  {
    idx: 3, // Work & Study
    tokens: [
      "briefcase", "calendar", "clock", "alarm", "timer", "chart", "graph", "analytics",
      "report", "coin", "coins", "cash", "currency", "dollar", "euro", "wallet", "credit-card",
      "bank", "receipt", "invoice", "calculator", "school", "book", "books", "bookmark",
      "library", "graduation", "certificate", "pencil", "pen", "ruler", "presentation",
      "building", "office", "desk", "badge", "id-badge", "award", "target", "checklist",
    ],
  },
  {
    idx: 4, // Web & Social
    tokens: [
      "cloud", "wifi", "bluetooth", "signal", "antenna", "globe", "world", "earth",
      "mail", "email", "message", "messages", "chat", "send", "share", "link", "unlink",
      "rss", "bell", "notification", "phone", "call", "contact", "user", "users", "group",
      "team", "friends", "heart", "thumb", "star", "bookmark", "flag", "map", "pin",
      "compass", "navigation", "rss", "browser", "search",
    ],
  },
  {
    idx: 7, // Nature & Weather
    tokens: [
      "sun", "moon", "sunrise", "sunset", "rain", "snow", "snowflake", "wind", "storm",
      "bolt", "lightning", "rainbow", "droplet", "water", "wave", "flame", "fire",
      "leaf", "leaves", "tree", "trees", "flower", "plant", "seed", "sprout", "cactus",
      "mountain", "paw", "cat", "dog", "bird", "fish", "feather", "butterfly", "bee",
      "apple", "cherry", "lemon", "coffee", "cup", "pizza", "cake", "cookie", "carrot",
    ],
  },
  {
    idx: 5, // Tools & Devices
    tokens: [
      "tool", "tools", "wrench", "spanner", "hammer", "screwdriver", "nut", "settings",
      "cog", "gear", "sliders", "adjustments", "filter", "scissors", "plug", "battery",
      "power", "usb", "cable", "printer", "scanner", "keyboard", "mouse", "monitor",
      "screen", "display", "laptop", "desktop", "tablet", "device", "watch", "router",
      "hard-drive", "disc", "sd-card", "cpu", "chip", "bulb", "lamp", "flashlight",
      "magnet", "telescope", "microscope", "car", "bike", "plane", "rocket", "ship",
      "home", "house", "door", "bed", "sofa",
    ],
  },
];

const ALLOWED_TAGS = new Set([
  "path",
  "circle",
  "rect",
  "ellipse",
  "line",
  "polyline",
  "polygon",
]);

const ALLOWED_ATTRS = new Set([
  "d",
  "cx",
  "cy",
  "r",
  "rx",
  "ry",
  "x",
  "y",
  "x1",
  "y1",
  "x2",
  "y2",
  "width",
  "height",
  "points",
  "fill",
  "stroke",
  "stroke-width",
  "fill-rule",
  "clip-rule",
  "opacity",
]);

function humanizeSlug(slug) {
  return slug
    .replace(/-filled$/, "")
    .split("-")
    .filter(Boolean)
    .map((part) => {
      if (/^\d+$/.test(part)) return part;
      return part.charAt(0).toUpperCase() + part.slice(1);
    })
    .join(" ");
}

function categorizeSlug(slug) {
  const clean = slug.replace(/-filled$/, "");
  const parts = clean.split("-");
  for (const rule of CATEGORY_RULES) {
    for (const token of rule.tokens) {
      if (token.includes("-")) {
        if (clean.includes(token)) return rule.idx;
      } else if (parts.includes(token)) {
        return rule.idx;
      }
    }
  }
  return 8; // Arrows & Shapes / General
}

function parseAttributes(attrString) {
  const out = {};
  for (const m of attrString.matchAll(/([a-zA-Z0-9_-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g)) {
    const key = m[1];
    const val = m[2] ?? m[3] ?? "";
    if (!ALLOWED_ATTRS.has(key)) continue;
    if (/javascript:|url\s*\(|<|>/i.test(val)) continue;
    if (/^(cx|cy|r|rx|ry|x|y|x1|y1|x2|y2|width|height|stroke-width|opacity)$/.test(key)) {
      const n = Number(val);
      if (Number.isFinite(n)) out[key] = n;
    } else {
      out[key] = val;
    }
  }
  return out;
}

function parseSafeSvgBody(body, isFilledByName) {
  // Resolve inline <defs> when present (e.g., 1 non-brand Tabler file-isr icon)
  let expanded = body;
  if (expanded.includes("<defs") || expanded.includes("<use")) {
    const defMap = new Map();
    expanded = expanded.replace(/<defs>([\s\S]*?)<\/defs>/g, (_, inner) => {
      for (const m of inner.matchAll(/<(path|circle|rect|ellipse)\b([^>]*?)\s*\/>/g)) {
        const attrs = parseAttributes(m[2]);
        const idMatch = m[2].match(/\bid="([^"]+)"/);
        if (idMatch) {
          defMap.set(`#${idMatch[1]}`, { tag: m[1], attrs });
        }
      }
      return "";
    });
    expanded = expanded.replace(/<use\b([^>]*?)\s*\/>/g, (_, rawAttrs) => {
      const hrefMatch = rawAttrs.match(/\bhref="([^"]+)"/);
      if (hrefMatch && defMap.has(hrefMatch[1])) {
        const ref = defMap.get(hrefMatch[1]);
        const attrPairs = Object.entries(ref.attrs)
          .map(([k, v]) => `${k}="${v}"`)
          .join(" ");
        return `<${ref.tag} ${attrPairs}/>`;
      }
      return "";
    });
  }

  let defaultMode = isFilledByName ? 1 : 0;
  const gMatch = expanded.match(/<g\b([^>]*)>/);
  let groupFill = undefined;
  let groupStroke = undefined;
  if (gMatch) {
    const gAttrs = parseAttributes(gMatch[1]);
    groupFill = gAttrs.fill;
    groupStroke = gAttrs.stroke;
    if (groupFill === "currentColor" && (!groupStroke || groupStroke === "none")) {
      defaultMode = 1;
    }
  }

  const shapes = [];
  for (const m of expanded.matchAll(/<([a-zA-Z0-9_-]+)\b([^>]*?)(?:\/>|><\/\1>)/g)) {
    const tag = m[1];
    if (!ALLOWED_TAGS.has(tag)) continue;
    const raw = parseAttributes(m[2]);
    // Remove redundant Tabler/Lucide defaults that the renderer applies cleanly via mode
    const cleaned = { ...raw };
    const effectiveFill = cleaned.fill ?? groupFill;
    const effectiveStroke = cleaned.stroke ?? groupStroke;

    if (defaultMode === 0) {
      if (cleaned.fill === "none") delete cleaned.fill;
      if (cleaned.stroke === "currentColor") delete cleaned.stroke;
      if (cleaned["stroke-linecap"] === "round") delete cleaned["stroke-linecap"];
      if (cleaned["stroke-linejoin"] === "round") delete cleaned["stroke-linejoin"];
      if (cleaned["stroke-width"] === 2) delete cleaned["stroke-width"];
      if (effectiveFill === "currentColor" && !cleaned.fill) {
        cleaned.fill = "currentColor";
      }
    } else if (defaultMode === 1) {
      if (cleaned.fill === "currentColor") delete cleaned.fill;
      if (cleaned.stroke === "none") delete cleaned.stroke;
      if (effectiveStroke === "currentColor" && !cleaned.stroke) {
        cleaned.stroke = "currentColor";
      }
    }
    delete cleaned["stroke-linecap"];
    delete cleaned["stroke-linejoin"];

    shapes.push([tag, cleaned]);
  }

  if (shapes.length === 0) return null;

  // Shorthand for the vast majority: single geometric <path d="..." /> with no extra overrides
  if (
    shapes.length === 1 &&
    shapes[0][0] === "path" &&
    typeof shapes[0][1].d === "string" &&
    Object.keys(shapes[0][1]).length === 1
  ) {
    return { mode: defaultMode, shapes: shapes[0][1].d };
  }

  // Convert stroke-width -> sw to keep attributes clean and minimal
  const compactShapes = shapes.map(([tag, attrs]) => {
    const next = {};
    for (const [k, v] of Object.entries(attrs)) {
      if (k === "stroke-width") next.sw = v;
      else if (k === "fill-rule") next.fillRule = v;
      else if (k === "clip-rule") next.clipRule = v;
      else next[k] = v;
    }
    return [tag, next];
  });

  return { mode: defaultMode, shapes: compactShapes };
}

function buildCatalog() {
  const tablerJson = JSON.parse(
    fs.readFileSync(path.join(repoRoot, "node_modules/@iconify-json/tabler/icons.json"), "utf8")
  );
  const lucideJson = JSON.parse(
    fs.readFileSync(path.join(repoRoot, "node_modules/@iconify-json/lucide/icons.json"), "utf8")
  );

  const entries = [];
  const seenSlugs = new Set();

  for (const [slug, icon] of Object.entries(tablerJson.icons || {})) {
    if (slug.startsWith("brand-")) continue; // Exclude corporate trademark marks
    const parsed = parseSafeSvgBody(icon.body || "", slug.endsWith("-filled"));
    if (!parsed) continue;
    const baseSlug = slug.replace(/-filled$/, "");
    seenSlugs.add(slug);
    seenSlugs.add(baseSlug);
    const label = slug.endsWith("-filled")
      ? `${humanizeSlug(slug)} (Filled)`
      : humanizeSlug(slug);
    entries.push([
      `tabler:${slug}`,
      label,
      categorizeSlug(slug),
      0,
      parsed.mode,
      parsed.shapes,
    ]);
  }

  for (const [slug, icon] of Object.entries(lucideJson.icons || {})) {
    if (seenSlugs.has(slug)) continue; // Deduplicate matching slugs against Tabler
    const parsed = parseSafeSvgBody(icon.body || "", false);
    if (!parsed) continue;
    seenSlugs.add(slug);
    entries.push([
      `lucide:${slug}`,
      humanizeSlug(slug),
      categorizeSlug(slug),
      1,
      parsed.mode,
      parsed.shapes,
    ]);
  }

  const outDir = path.join(repoRoot, "public/catalog");
  fs.mkdirSync(outDir, { recursive: true });
  const outPath = path.join(outDir, "offline-icons.json");
  const payload = {
    version: 1,
    sources: [
      {
        id: "tabler",
        name: "Tabler Icons",
        license: "MIT",
        author: "Pawel Kuna & Tabler Contributors",
        url: "https://github.com/tabler/tabler-icons",
      },
      {
        id: "lucide",
        name: "Lucide Icons",
        license: "ISC",
        author: "Lucide Contributors",
        url: "https://github.com/lucide-icons/lucide",
      },
    ],
    categories: CATEGORIES,
    icons: entries,
  };
  fs.writeFileSync(outPath, JSON.stringify(payload));
  const stats = fs.statSync(outPath);
  const perSource = [0, 0];
  for (const e of entries) perSource[e[3]]++;
  console.log(
    `Built ${entries.length} offline icons (Tabler: ${perSource[0]}, Lucide: ${perSource[1]}) -> ${outPath} (${(
      stats.size /
      1024 /
      1024
    ).toFixed(2)} MB)`
  );
}

buildCatalog();
