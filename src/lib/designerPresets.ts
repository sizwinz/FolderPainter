import type { DesignerDocumentState } from "./types";

export const DEFAULT_DESIGN_DOCUMENT: DesignerDocumentState = {
  version: 1,
  hue: 44,
  saturation: 0.98,
  lightness: 0.725,
  coverDataUrl: null,
  customCoverPath: null,
  coverFitMode: "cover",
  coverScale: 1.0,
  coverOffsetX: 0,
  coverOffsetY: 0,
  selectedVectorId: null,
  selectedEmoji: null,
  customStickerPath: null,
  customStickerDataUrl: null,
  stickerScale: 0.5,
  stickerOffsetX: 0,
  stickerOffsetY: 10,
  stickerOpacity: 1.0,
  stickerTintHex: "#FFFFFF",
  badgeText: "",
  badgeFont: "",
  badgeBold: true,
  badgeItalic: false,
  badgeColor: "#FFFFFF",
  badgeScale: 34,
  badgeOffsetX: 0,
  badgeOffsetY: 0,
  showBase: true,
  showCover: true,
  showSticker: true,
  showText: true,
};

export interface DesignPresetItem {
  id: string;
  name: string;
  isBuiltin?: boolean;
  doc: DesignerDocumentState;
}

export const BUILTIN_DESIGN_PRESETS: DesignPresetItem[] = [
  {
    id: "preset-code-repo",
    name: "Code Repository",
    isBuiltin: true,
    doc: {
      ...DEFAULT_DESIGN_DOCUMENT,
      hue: 215,
      saturation: 0.85,
      lightness: 0.48,
      selectedVectorId: "code",
      stickerScale: 0.42,
      stickerOffsetX: 0,
      stickerOffsetY: 0,
      stickerTintHex: "#FFFFFF",
    },
  },
  {
    id: "preset-urgent-star",
    name: "Priority / Starred",
    isBuiltin: true,
    doc: {
      ...DEFAULT_DESIGN_DOCUMENT,
      hue: 28,
      saturation: 0.96,
      lightness: 0.52,
      selectedEmoji: "⭐",
      stickerScale: 0.46,
      stickerOffsetX: 0,
      stickerOffsetY: 0,
    },
  },
  {
    id: "preset-media-studio",
    name: "Creative Media",
    isBuiltin: true,
    doc: {
      ...DEFAULT_DESIGN_DOCUMENT,
      hue: 282,
      saturation: 0.78,
      lightness: 0.46,
      selectedVectorId: "music",
      stickerScale: 0.42,
      stickerOffsetX: 0,
      stickerOffsetY: -6,
      badgeText: "MEDIA",
      badgeScale: 24,
      badgeOffsetX: 0,
      badgeOffsetY: 34,
      badgeColor: "#FFFFFF",
    },
  },
  {
    id: "preset-release-tag",
    name: "Release / Archive",
    isBuiltin: true,
    doc: {
      ...DEFAULT_DESIGN_DOCUMENT,
      hue: 158,
      saturation: 0.72,
      lightness: 0.36,
      badgeText: "v1.0",
      badgeScale: 38,
      badgeBold: true,
      badgeColor: "#FFFFFF",
      badgeOffsetX: 0,
      badgeOffsetY: 0,
    },
  },
];

const CUSTOM_PRESETS_KEY = "folderpainter_custom_design_presets";

export function loadCustomDesignPresets(): DesignPresetItem[] {
  try {
    const raw = localStorage.getItem(CUSTOM_PRESETS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (item): item is DesignPresetItem =>
        Boolean(item && typeof item.id === "string" && typeof item.name === "string" && item.doc)
    );
  } catch {
    return [];
  }
}

export function saveCustomDesignPresets(presets: DesignPresetItem[]): void {
  try {
    localStorage.setItem(CUSTOM_PRESETS_KEY, JSON.stringify(presets.slice(0, 24)));
  } catch {
    // Ignore storage quota issues cleanly
  }
}

export function parseDesignDocument(rawJson: string): DesignerDocumentState | null {
  try {
    const parsed = JSON.parse(rawJson);
    if (!parsed || typeof parsed !== "object") return null;

    if ("base" in parsed && parsed.base && typeof parsed.base === "object") {
      const baseObj = parsed.base as Record<string, unknown>;
      const stickerObj =
        "sticker" in parsed && parsed.sticker && typeof parsed.sticker === "object"
          ? (parsed.sticker as Record<string, unknown>)
          : {};
      return {
        ...DEFAULT_DESIGN_DOCUMENT,
        version: 1,
        hue: typeof baseObj.hue === "number" ? baseObj.hue : DEFAULT_DESIGN_DOCUMENT.hue,
        saturation:
          typeof baseObj.sat === "number"
            ? baseObj.sat
            : typeof baseObj.saturation === "number"
              ? baseObj.saturation
              : DEFAULT_DESIGN_DOCUMENT.saturation,
        lightness:
          typeof baseObj.lit === "number"
            ? baseObj.lit
            : typeof baseObj.lightness === "number"
              ? baseObj.lightness
              : DEFAULT_DESIGN_DOCUMENT.lightness,
        showBase: baseObj.showBase !== false,
        customStickerDataUrl:
          typeof stickerObj.dataUrl === "string" ? stickerObj.dataUrl : null,
        stickerScale: typeof stickerObj.scale === "number" ? stickerObj.scale : 0.42,
        stickerOffsetX: typeof stickerObj.offsetX === "number" ? stickerObj.offsetX : 0,
        stickerOffsetY: typeof stickerObj.offsetY === "number" ? stickerObj.offsetY : 0,
        stickerOpacity: typeof stickerObj.opacity === "number" ? stickerObj.opacity : 0.94,
        stickerTintHex:
          typeof stickerObj.tintHex === "string" || stickerObj.tintHex === null
            ? (stickerObj.tintHex as string | null)
            : "#FFFFFF",
        showSticker: stickerObj.enabled !== false,
      };
    }

    return {
      ...DEFAULT_DESIGN_DOCUMENT,
      ...parsed,
      version: 1,
      showBase: parsed.showBase !== false,
      showCover: parsed.showCover !== false,
      showSticker: parsed.showSticker !== false,
      showText: parsed.showText !== false,
    };
  } catch {
    return null;
  }
}

export function serializeSolidColorDesignDoc(
  hue: number,
  saturation: number,
  lightness: number
): string {
  return JSON.stringify({
    version: 1,
    hue,
    saturation,
    lightness,
    showBase: true,
    showCover: false,
    showSticker: false,
    showText: false,
    stickerTintHex: null,
  });
}

export function buildFlattenedFallbackDesignJson(previewDataUrl: string): string {
  return JSON.stringify({
    ...DEFAULT_DESIGN_DOCUMENT,
    version: 1,
    customStickerPath: null,
    customStickerDataUrl: previewDataUrl,
    stickerScale: 1.0,
    stickerOffsetX: 0,
    stickerOffsetY: -26,
    stickerOpacity: 1.0,
    stickerTintHex: null,
    showBase: false,
    showCover: false,
    showSticker: true,
    showText: false,
  });
}

export function buildFontFamilyCss(fontFamily: string): string {
  const clean = fontFamily.trim();
  const baseStack = '"Segoe UI", "Segoe UI Emoji", "Segoe UI Symbol", sans-serif';
  if (!clean) return baseStack;
  return `${JSON.stringify(clean)}, ${baseStack}`;
}

export function renderTextOverlayDataUrl(params: {
  text: string;
  font: string;
  bold: boolean;
  italic: boolean;
  color: string;
  scale: number;
  offsetX: number;
  offsetY: number;
}): string | null {
  const trimmed = params.text.trim();
  if (!trimmed) return null;

  const canvas = document.createElement("canvas");
  canvas.width = 256;
  canvas.height = 256;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;

  const fontSize = Math.max(12, Math.min(96, params.scale));
  const stylePrefix = `${params.italic ? "italic " : ""}${params.bold ? "700 " : "500 "}`;
  ctx.font = `${stylePrefix}${fontSize}px ${buildFontFamilyCss(params.font)}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";

  // Subtle drop shadow improves legibility over light or dark folder shades
  ctx.shadowColor = "rgba(0, 0, 0, 0.35)";
  ctx.shadowBlur = 4;
  ctx.shadowOffsetY = 1.5;
  ctx.fillStyle = params.color || "#FFFFFF";

  const x = 128 + params.offsetX;
  const y = 154 + params.offsetY;
  const lines = trimmed.split(/\r?\n/).slice(0, 3);
  const lineHeight = fontSize * 1.12;
  const startY = y - ((lines.length - 1) * lineHeight) / 2;

  lines.forEach((line, idx) => {
    ctx.fillText(line, x, startY + idx * lineHeight);
  });

  return canvas.toDataURL("image/png");
}

// Offline keyword lookup for fast emoji discovery without external network datasets
export const EMOJI_KEYWORDS: Record<string, string> = {
  "😀": "smile happy grin",
  "😎": "cool sunglasses",
  "🤩": "star eyes excited",
  "🔥": "fire hot flame",
  "⭐": "star favorite",
  "🌟": "sparkle star glow",
  "❤️": "heart love red favorite",
  "💜": "heart purple",
  "💙": "heart blue",
  "💚": "heart green",
  "👍": "thumbs up like ok approve",
  "👌": "ok perfect hand",
  "🚀": "rocket launch space ship fast",
  "💼": "briefcase work office business",
  "📁": "folder directory files",
  "📂": "open folder files",
  "📄": "document page file",
  "📝": "note write edit draft",
  "🔒": "lock security private",
  "🔓": "unlock open",
  "🔑": "key password auth",
  "⚙️": "settings gear config",
  "🛠️": "tools wrench build repair",
  "💻": "laptop computer code dev",
  "🖥️": "desktop monitor pc",
  "🎮": "game controller play",
  "🎵": "music audio note",
  "🎬": "movie video cinema",
  "📷": "camera photo picture",
  "🎨": "art palette paint design",
  "📚": "books study docs library",
  "🎓": "school university graduation study",
  "🌍": "earth globe world web",
  "☁️": "cloud sync backup",
  "⚡": "lightning fast power bolt",
  "🎉": "party celebrate",
  "✅": "check done verified approved",
  "⚠️": "warning alert caution",
  "🚫": "blocked stop ban",
  "🐱": "cat kitty pet",
  "🐶": "dog puppy pet",
  "🦊": "fox",
  "🦋": "butterfly",
  "🌱": "plant sprout grow",
  "🏠": "home house",
  "📌": "pin bookmark",
  "🏷️": "tag label",
  "📦": "package box archive build",
};
