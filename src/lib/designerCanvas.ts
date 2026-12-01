import { colorKey, createFolderColorSampler, type FolderColor } from "./folderColors";

export const CANVAS_SIZE = 256;
export const FLAP = { x: 16, y: 62, width: 224, height: 148, radius: 16 };
export const STICKER_INSET = 10;

// Trace the front lip of windows_default_folder.png in 256px canvas coordinates.
// The section below the tab is lower than the shoulder on the right.
const FLAP_TOP = [
  [16, 86], [20, 77], [26, 74], [94, 74], [100, 72],
  [106, 69], [112, 65], [118, 62], [230, 62], [236, 66], [240, 74],
] as const;

export type Box = { x: number; y: number; width: number; height: number };
export type TextStyle = { font: string; color: string; bold: boolean; italic: boolean };
export type Alignment = 0 | 1 | 2;
export type LayerAlignment = { x: Alignment | null; y: Alignment | null };
export type CoverFill = "front" | "whole";
export const COVER_FRAMES: Record<CoverFill, Box> = {
  front: FLAP,
  whole: { x: 16, y: 34, width: 224, height: 176 },
};
export type Sticker =
  | { kind: "text"; value: string; style: TextStyle }
  | { kind: "image"; image: HTMLImageElement; tint?: string };
type StickerOptics = { bounds: Box; centerX: number; centerY: number };

const tintedBadges = new WeakMap<HTMLImageElement, { color: string; bitmap: HTMLCanvasElement }>();

type FolderTexture = {
  pixels: ImageData;
  tones: Uint16Array;
  front: Uint8Array;
  color: string;
};
const folderTextures = new WeakMap<HTMLImageElement, FolderTexture>();
// The original front face is centered near .73. Keep the same slope on both sides
// of that tone and ease only the deepest shadows and the brightest highlights.
const FOLDER_SHADING = Array.from({ length: 511 }, (_, tone) =>
  0.12 * Math.tanh((tone / 510 - 0.73) / 0.15),
);
// Apply the same sub-code-value offset to all channels before 8-bit quantization.
const FOLDER_DITHER = [
  0, 8, 2, 10,
  12, 4, 14, 6,
  3, 11, 1, 9,
  15, 7, 13, 5,
].map((rank) => (rank + 0.5) / 16 - 0.5);

function frontFaceMask({ data, width, height }: ImageData) {
  const mask = new Uint8Array(width * height);
  // The source artwork's raised lip separates the golden tab from the lighter
  // front. Recover its subpixel coverage from the blue channel along the lip.
  const blue = (x: number, y: number) => data[(y * width + x) * 4 + 2];
  for (let x = FLAP.x; x < FLAP.x + FLAP.width; x++) {
    const estimate = Math.round(flapTopAt(x + 0.5));
    let edge = estimate;
    let strongestRise = 0;
    for (let y = estimate - 7; y <= estimate + 7; y++) {
      const offset = (y * width + x) * 4;
      if (data[offset + 3] < 32 || data[offset + 3 - width * 4] < 32) continue;
      const rise = blue(x, y) - blue(x, y - 1);
      if (rise > strongestRise) {
        edge = y;
        strongestRise = rise;
      }
    }
    const tab = Math.min(blue(x, edge - 2), blue(x, edge - 1));
    const face = Math.max(blue(x, edge), blue(x, edge + 1), blue(x, edge + 2));
    for (let y = edge - 1; y < height; y++) {
      mask[y * width + x] = y > edge + 1 || face <= tab
        ? 255
        : Math.round(255 * Math.max(0, Math.min(1, (blue(x, y) - tab) / (face - tab))));
    }
  }
  return mask;
}

function shadeFolder(image: HTMLImageElement, color: FolderColor) {
  let texture = folderTextures.get(image);
  if (!texture) {
    const source = document.createElement("canvas");
    source.width = source.height = CANVAS_SIZE;
    const context = source.getContext("2d");
    if (!context) return undefined;
    context.drawImage(image, 0, 0, CANVAS_SIZE, CANVAS_SIZE);
    const pixels = context.getImageData(0, 0, CANVAS_SIZE, CANVAS_SIZE);
    const tones = new Uint16Array(pixels.width * pixels.height);
    for (let pixel = 0; pixel < tones.length; pixel++) {
      const offset = pixel * 4;
      const [r, g, b] = [pixels.data[offset], pixels.data[offset + 1], pixels.data[offset + 2]];
      tones[pixel] = Math.min(r, g, b) + Math.max(r, g, b);
    }
    texture = { pixels, tones, front: frontFaceMask(pixels), color: "" };
    folderTextures.set(image, texture);
  }

  const key = colorKey(color);
  if (texture.color === key) return texture;
  const palette = FOLDER_SHADING.map(createFolderColorSampler(color));
  const { pixels, tones } = texture;
  for (let y = 0; y < pixels.height; y++) {
    for (let x = 0; x < pixels.width; x++) {
      const pixel = y * pixels.width + x;
      const offset = pixel * 4;
      if (pixels.data[offset + 3] === 0) continue;
      const [r, g, b] = palette[tones[pixel]];
      const dither = FOLDER_DITHER[(y % 4) * 4 + x % 4];
      pixels.data[offset] = r + dither;
      pixels.data[offset + 1] = g + dither;
      pixels.data[offset + 2] = b + dither;
    }
  }
  texture.color = key;
  return texture;
}

export function loadBitmap(url: string): Promise<HTMLImageElement> {
  const bitmap = new Image();
  bitmap.src = url;
  return bitmap.decode().then(() => bitmap);
}

export function fittedBox(
  image: HTMLImageElement,
  frame: Box,
  fit: "cover" | "contain",
  scale = 1,
): Box {
  const fitScale = fit === "cover" ? Math.max : Math.min;
  const factor = scale * fitScale(frame.width / image.naturalWidth, frame.height / image.naturalHeight);
  const width = image.naturalWidth * factor;
  const height = image.naturalHeight * factor;
  return {
    x: frame.x + (frame.width - width) / 2,
    y: frame.y + (frame.height - height) / 2,
    width,
    height,
  };
}

export function coverPosition(span: number, imageSpan: number, offset: number, alignment: Alignment | null) {
  const limit = Math.max(0, (imageSpan - span) / 2);
  return alignment === null ? Math.max(-limit, Math.min(limit, offset)) : (1 - alignment) * limit;
}

function drawImage(context: CanvasRenderingContext2D, image: CanvasImageSource, box: Box) {
  context.drawImage(image, box.x, box.y, box.width, box.height);
}

function tintBadge(image: HTMLImageElement, color: string) {
  const previous = tintedBadges.get(image);
  if (previous?.color === color) return previous.bitmap;
  const bitmap = previous?.bitmap ?? document.createElement("canvas");
  bitmap.width = image.naturalWidth;
  bitmap.height = image.naturalHeight;
  const context = bitmap.getContext("2d");
  if (!context) return image;
  context.drawImage(image, 0, 0);
  context.globalCompositeOperation = "source-in";
  context.fillStyle = color;
  context.fillRect(0, 0, bitmap.width, bitmap.height);
  tintedBadges.set(image, { color, bitmap });
  return bitmap;
}

function drawText(context: CanvasRenderingContext2D, value: string, style: TextStyle, box: Box) {
  const lines = value.replace(/\r\n?/g, "\n").split("\n");
  const family = style.font ? `${JSON.stringify(style.font)}, ` : "";
  const font = (size: number) =>
    `${style.italic ? "italic" : "normal"} ${style.bold ? "700" : "400"} ${size}px ${family}"Segoe UI", "Segoe UI Emoji", sans-serif`;
  context.font = font(64);
  context.textAlign = "center";
  context.textBaseline = "alphabetic";
  const metrics = lines.map((line) => context.measureText(line));
  const width = Math.max(1, ...metrics.map((line) =>
    2 * Math.max(line.width / 2, line.actualBoundingBoxLeft, line.actualBoundingBoxRight),
  ));
  const ascent = Math.max(1, ...metrics.map((line) => line.actualBoundingBoxAscent));
  const descent = Math.max(0, ...metrics.map((line) => line.actualBoundingBoxDescent));
  const lineHeight = Math.max(72, ascent + descent);
  const height = ascent + descent + (lines.length - 1) * lineHeight;
  const fit = 0.91 * Math.min(box.width / width, box.height / height);
  context.font = font(64 * fit);
  context.fillStyle = style.color;
  const firstBaseline = box.y + (box.height - height * fit) / 2 + ascent * fit;
  for (const [index, line] of lines.entries()) {
    context.fillText(line, box.x + box.width / 2, firstBaseline + index * lineHeight * fit);
  }
}

function drawSticker(context: CanvasRenderingContext2D, sticker: Sticker, box: Box) {
  if (sticker.kind === "text") {
    drawText(context, sticker.value, sticker.style, box);
  } else {
    const { image, tint } = sticker;
    drawImage(context, tint ? tintBadge(image, tint) : image, fittedBox(image, box, "contain"));
  }
}

let measurementContext: CanvasRenderingContext2D | null | undefined;

export function measureSticker(sticker: Sticker, size: number, direction: "ltr" | "rtl"): StickerOptics | undefined {
  measurementContext ??= document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const context = measurementContext;
  if (!context) return;

  const padding = 8;
  const side = Math.ceil(size + 2 * padding);
  if (context.canvas.width !== side || context.canvas.height !== side) {
    context.canvas.width = context.canvas.height = side;
  }
  context.clearRect(0, 0, side, side);
  context.direction = direction;
  drawSticker(context, sticker, { x: padding, y: padding, width: size, height: size });

  const { data } = context.getImageData(0, 0, side, side);
  let peakAlpha = 0;
  for (let i = 3; i < data.length; i += 4) peakAlpha = Math.max(peakAlpha, data[i]);
  if (!peakAlpha) return;

  // Scale the threshold relative to the artwork so faint pixels do not pull the edges outward.
  const cutoff = peakAlpha * 0.18;
  let left = side, top = side, right = 0, bottom = 0;
  let mass = 0, weightedX = 0, weightedY = 0;
  for (let y = 0; y < side; y++) {
    for (let x = 0; x < side; x++) {
      const alpha = data[(y * side + x) * 4 + 3];
      if (alpha < cutoff) continue;
      left = Math.min(left, x);
      top = Math.min(top, y);
      right = Math.max(right, x + 1);
      bottom = Math.max(bottom, y + 1);
      mass += alpha;
      weightedX += (x + 0.5) * alpha;
      weightedY += (y + 0.5) * alpha;
    }
  }

  const center = (start: number, end: number, weighted: number) => {
    const middle = (start + end) / 2;
    const limit = (end - start) * 0.08;
    return middle + Math.max(-limit, Math.min(limit, weighted / mass - middle)) - padding;
  };
  return {
    bounds: { x: left - padding, y: top - padding, width: right - left, height: bottom - top },
    centerX: center(left, right, weightedX),
    centerY: center(top, bottom, weightedY),
  };
}

function flapTopAt(x: number) {
  const clamped = Math.max(FLAP.x, Math.min(FLAP.x + FLAP.width, x));
  const segment = Math.max(1, FLAP_TOP.findIndex(([end]) => clamped <= end));
  const [left, start] = FLAP_TOP[segment - 1];
  const [right, end] = FLAP_TOP[segment];
  return start + (end - start) * (clamped - left) / (right - left);
}

export function stickerAlignmentOffset(
  axis: "x" | "y", align: Alignment, size: number, optics?: StickerOptics, horizontalOffset = 0,
) {
  const horizontal = axis === "x";
  const span = horizontal ? FLAP.width : FLAP.height;
  const start = optics?.bounds[axis] ?? 0;
  const extent = (horizontal ? optics?.bounds.width : optics?.bounds.height) ?? size;
  if (align === 0) {
    const regularOffset = size / 2 - span / 2 + STICKER_INSET - start;
    if (horizontal) return regularOffset;
    const left = FLAP.x + FLAP.width / 2 + horizontalOffset - size / 2 + (optics?.bounds.x ?? 0);
    const right = left + (optics?.bounds.width ?? size);
    // The lip rises toward the right, then rounds down at that corner. Either end
    // of the visible sticker span can require the lower top alignment.
    return regularOffset + Math.max(flapTopAt(left), flapTopAt(right)) - FLAP.y;
  }
  if (align === 2) return size / 2 + span / 2 - STICKER_INSET - start - extent;
  const center = (horizontal ? optics?.centerX : optics?.centerY) ?? size / 2;
  return size / 2 - center;
}

type CoverLayer = { image: HTMLImageElement; box: Box; fill: CoverFill; saturation: number; opacity: number };
const COVER_LIGHTING = Array.from({ length: 511 }, (_, tone) => {
  // The front's midtone uses the source exposure. The folder texture sets
  // the relative brightness of highlights and shadows around that point.
  const light = tone / 510 - 0.73;
  return { shadow: 1 + Math.min(0, light) * 0.95, highlight: -Math.expm1(-Math.max(0, light) * 6.5) };
});
const COVER_SOURCE = Array.from({ length: 256 }, (_, peak) => {
  const shoulder = Math.max(0, peak - 237);
  const reference = peak - 0.35 * shoulder ** 2 / (255 - 237);
  return { exposure: peak > 0 ? reference / peak : 1, headroom: 1 - reference / 254 };
});
const REAR_SHIFT = 8;
const REAR_SHADE = 0.98;
// Shift the raised tab at full strength, then taper across the narrow right shoulder.
const REAR_SAMPLE_SHIFT = Array.from({ length: CANVAS_SIZE }, (_, x) =>
  Math.round(REAR_SHIFT * Math.max(0, Math.min(1, (134 - x) / 16))),
);
let coverContext: CanvasRenderingContext2D | null | undefined;

function coverGain(data: Uint8ClampedArray, offset: number, shadow: number, highlight: number) {
  const peak = Math.max(data[offset], data[offset + 1], data[offset + 2]);
  const { exposure, headroom } = COVER_SOURCE[peak];
  // Reserve highlight detail, then apply the same screen-like gain to all three channels.
  return exposure * (shadow + highlight * headroom);
}

function coverLuma(data: Uint8ClampedArray, offset: number) {
  return data[offset] * 0.2126 + data[offset + 1] * 0.7152 + data[offset + 2] * 0.0722;
}

function compositeCover(texture: FolderTexture, cover: CoverLayer) {
  if (!cover.opacity) return texture.pixels;
  if (coverContext === undefined) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = CANVAS_SIZE;
    coverContext = canvas.getContext("2d", { willReadFrequently: true });
  }
  if (!coverContext) return texture.pixels;
  coverContext.clearRect(0, 0, CANVAS_SIZE, CANVAS_SIZE);
  drawImage(coverContext, cover.image, cover.box);
  const result = coverContext.getImageData(0, 0, CANVAS_SIZE, CANVAS_SIZE);
  const output = result.data;
  const base = texture.pixels.data;
  const whole = cover.fill === "whole";
  const desaturation = 1 - cover.saturation;
  for (let pixel = 0; pixel < texture.tones.length; pixel++) {
    const offset = pixel * 4;
    const alpha = base[offset + 3];
    if (alpha === 0) {
      output[offset + 3] = 0;
      continue;
    }
    const front = texture.front[pixel] / 255;
    const frontAmount = front * output[offset + 3] / 255 * cover.opacity;
    // The shifted sample is to the right of the current pixel and is still unmodified.
    const backOffset = offset + (whole && front < 1 ? REAR_SAMPLE_SHIFT[pixel % CANVAS_SIZE] * 4 : 0);
    const backAmount = whole ? (1 - front) * output[backOffset + 3] / 255 * cover.opacity : 0;
    const baseAmount = 1 - frontAmount - backAmount;
    const { shadow, highlight } = COVER_LIGHTING[texture.tones[pixel]];
    const frontGain = frontAmount ? coverGain(output, offset, shadow, highlight) * frontAmount : 0;
    const backGain = backAmount ? coverGain(output, backOffset, shadow * REAR_SHADE, highlight * REAR_SHADE) * backAmount : 0;
    const gray = desaturation ? desaturation * (coverLuma(output, offset) * frontGain +
      coverLuma(output, backOffset) * backGain) : 0;
    const frontChroma = frontGain * cover.saturation;
    const backChroma = backGain * cover.saturation;
    for (let channel = 0; channel < 3; channel++) {
      output[offset + channel] = base[offset + channel] * baseAmount +
        output[offset + channel] * frontChroma + output[backOffset + channel] * backChroma + gray;
    }
    output[offset + 3] = alpha;
  }
  return result;
}

export function paintDesign(
  context: CanvasRenderingContext2D,
  layers: {
    base?: HTMLImageElement;
    color: FolderColor;
    cover?: CoverLayer;
    sticker?: Sticker;
    stickerBox: Box;
    opacity: number;
    direction: "ltr" | "rtl";
  },
) {
  context.clearRect(0, 0, CANVAS_SIZE, CANVAS_SIZE);
  if (layers.base) {
    const texture = shadeFolder(layers.base, layers.color);
    if (texture) context.putImageData(layers.cover ? compositeCover(texture, layers.cover) : texture.pixels, 0, 0);
    else context.drawImage(layers.base, 0, 0, CANVAS_SIZE, CANVAS_SIZE);
  }
  if (layers.sticker) {
    context.save();
    context.globalAlpha = layers.opacity;
    context.direction = layers.direction;
    drawSticker(context, layers.sticker, layers.stickerBox);
    context.restore();
  }
}
