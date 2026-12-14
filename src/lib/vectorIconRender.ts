import type { DesignOptions, OnlineCatalogIcon, SafeSvgShape } from "./types";

export type CompactOfflineShape =
  | string
  | [tag: string, attrs: Record<string, string | number>];

export type OfflineCatalogTuple = [
  id: string,
  name: string,
  categoryIdx: number,
  sourceIdx: number,
  mode: number,
  shapes: CompactOfflineShape | CompactOfflineShape[],
];

export interface OfflineCatalogSource {
  id: string;
  name: string;
  license: string;
  author: string;
  url: string;
}

export interface OfflineCatalogPayload {
  version: number;
  sources: OfflineCatalogSource[];
  categories: string[];
  icons: OfflineCatalogTuple[];
}

export interface NormalizedVectorIcon {
  id: string;
  name: string;
  category: string;
  sourceName: string;
  license: string;
  attribution: string;
  isOnline: boolean;
  width: number;
  height: number;
  mode: number;
  shapes: SafeSvgShape[];
}

export interface FolderColorSwatch {
  id: string;
  name: string;
  hex: string;
  hue: number;
  sat: number;
  lit: number;
}

export const FOLDER_SWATCHES: FolderColorSwatch[] = [
  { id: "default", name: "Default", hex: "#FFDA73", hue: 44, sat: 0.98, lit: 0.73 },
  { id: "blue", name: "Blue", hex: "#1E88E5", hue: 208, sat: 0.79, lit: 0.51 },
  { id: "azure", name: "Azure", hex: "#039BE5", hue: 200, sat: 0.97, lit: 0.45 },
  { id: "red", name: "Red", hex: "#E53935", hue: 1, sat: 0.77, lit: 0.55 },
  { id: "green", name: "Green", hex: "#43A047", hue: 123, sat: 0.41, lit: 0.45 },
  { id: "violet", name: "Violet", hex: "#8E24AA", hue: 287, sat: 0.65, lit: 0.40 },
  { id: "orange", name: "Orange", hex: "#FB8C00", hue: 33, sat: 1.0, lit: 0.49 },
  { id: "pink", name: "Pink", hex: "#D81B60", hue: 338, sat: 0.78, lit: 0.48 },
  { id: "black", name: "Charcoal", hex: "#374151", hue: 215, sat: 0.19, lit: 0.27 },
  { id: "white", name: "Silver", hex: "#E2E8F0", hue: 214, sat: 0.32, lit: 0.91 },
];

export interface LoadedOfflineCatalog {
  sources: OfflineCatalogSource[];
  categories: string[];
  icons: NormalizedVectorIcon[];
}

let cachedCatalogPromise: Promise<LoadedOfflineCatalog> | null = null;

function expandOfflineShapes(
  raw: CompactOfflineShape | CompactOfflineShape[]
): SafeSvgShape[] {
  if (typeof raw === "string") {
    return [{ tag: "path", attrs: { d: raw } }];
  }
  if (Array.isArray(raw) && raw.length === 2 && typeof raw[0] === "string" && !Array.isArray(raw[1])) {
    const [tag, attrs] = raw as [SafeSvgShape["tag"], Record<string, string | number>];
    return [{ tag, attrs }];
  }
  return (raw as CompactOfflineShape[])
    .filter((entry): entry is [string, Record<string, string | number>] => Array.isArray(entry))
    .map(([tag, attrs]) => ({
      tag: tag as SafeSvgShape["tag"],
      attrs,
    }));
}

export async function loadOfflineCatalog(): Promise<LoadedOfflineCatalog> {
  if (!cachedCatalogPromise) {
    cachedCatalogPromise = (async () => {
      const resp = await fetch("/catalog/offline-icons.json");
      if (!resp.ok) {
        throw new Error(`Could not load offline icon catalog (${resp.status})`);
      }
      const data = (await resp.json()) as OfflineCatalogPayload;
      const icons: NormalizedVectorIcon[] = data.icons.map((tuple) => {
        const [id, name, catIdx, srcIdx, mode, rawShapes] = tuple;
        const src = data.sources[srcIdx] ?? {
          id: "tabler",
          name: "Tabler Icons",
          license: "MIT",
          author: "Tabler Contributors",
          url: "",
        };
        return {
          id,
          name,
          category: data.categories[catIdx] ?? "Arrows & Shapes",
          sourceName: src.name,
          license: src.license,
          attribution: `${src.name} (${src.author}, ${src.license})`,
          isOnline: false,
          width: 24,
          height: 24,
          mode,
          shapes: expandOfflineShapes(rawShapes),
        };
      });
      return {
        sources: data.sources,
        categories: data.categories,
        icons,
      };
    })().catch((err) => {
      cachedCatalogPromise = null;
      throw err;
    });
  }
  return cachedCatalogPromise;
}

export function normalizeOnlineIcon(
  item: OnlineCatalogIcon,
  isOfflineSaved = false
): NormalizedVectorIcon {
  return {
    id: item.id,
    name: item.name,
    category: item.category || item.set_name,
    sourceName: item.set_name,
    license: item.license,
    attribution: item.attribution,
    isOnline: !isOfflineSaved,
    width: item.width || 24,
    height: item.height || 24,
    mode: item.mode ?? 1,
    shapes: item.shapes,
  };
}

function escapeXmlAttr(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/"/g, "&quot;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
}

const SAFE_XML_TAGS = new Set([
  "path",
  "circle",
  "rect",
  "ellipse",
  "line",
  "polyline",
  "polygon",
]);

function buildSvgMarkup(icon: NormalizedVectorIcon, inkHex: string): string {
  const isOutline = icon.mode === 0;
  const elements = icon.shapes
    .filter((s) => SAFE_XML_TAGS.has(s.tag))
    .map((shape) => {
      const attrs: Record<string, string> = {};
      for (const [k, v] of Object.entries(shape.attrs)) {
        if (k === "sw") {
          attrs["stroke-width"] = String(v);
        } else if (k === "fillRule") {
          attrs["fill-rule"] = String(v);
        } else if (k === "clipRule") {
          attrs["clip-rule"] = String(v);
        } else {
          attrs[k] = String(v);
        }
      }
      if (attrs.fill === "currentColor") attrs.fill = inkHex;
      if (attrs.stroke === "currentColor") attrs.stroke = inkHex;
      const serialized = Object.entries(attrs)
        .map(([k, v]) => `${k}="${escapeXmlAttr(v)}"`)
        .join(" ");
      return `<${shape.tag} ${serialized}/>`;
    })
    .join("");

  const rootAttrs = isOutline
    ? `fill="none" stroke="${inkHex}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"`
    : `fill="${inkHex}" stroke="none"`;

  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${icon.width} ${icon.height}" width="256" height="256" ${rootAttrs}>${elements}</svg>`;
}

function utf8ToBase64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let binary = "";
  for (let i = 0; i < bytes.length; i++) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

export async function renderVectorOverlayPngDataUrl(
  icon: NormalizedVectorIcon,
  inkHex: string
): Promise<string> {
  const svg = buildSvgMarkup(icon, inkHex);
  const svgBase64 = utf8ToBase64(svg);
  const dataUrl = `data:image/svg+xml;base64,${svgBase64}`;

  const canvas = document.createElement("canvas");
  canvas.width = 256;
  canvas.height = 256;
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    throw new Error("Canvas 2D context is unavailable");
  }

  await new Promise<void>((resolve, reject) => {
    const img = new Image();
    img.onload = () => {
      ctx.clearRect(0, 0, 256, 256);
      ctx.drawImage(img, 0, 0, 256, 256);
      resolve();
    };
    img.onerror = () => reject(new Error("Could not rasterize icon SVG"));
    img.src = dataUrl;
  });

  return canvas.toDataURL("image/png");
}

export function buildCatalogFolderDesignOptions(
  stickerDataUrl: string,
  swatch: FolderColorSwatch,
  inkHex: string
): DesignOptions {
  return {
    hue: swatch.hue,
    saturation: swatch.sat,
    lightness: swatch.lit,
    sticker_path: null,
    sticker_data_url: stickerDataUrl,
    sticker_scale: 0.42,
    sticker_offset_x: 0,
    sticker_offset_y: 0,
    sticker_opacity: 0.94,
    sticker_tint_hex: inkHex,
    custom_cover_path: null,
    custom_cover_data_url: null,
    cover_fit_mode: null,
    cover_scale: null,
    cover_offset_x: null,
    cover_offset_y: null,
    text_overlay_data_url: null,
    show_base: true,
    show_cover: false,
    show_sticker: true,
    show_text: false,
  };
}
