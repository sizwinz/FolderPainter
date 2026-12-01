import { colorKey, folderLightness, folderSaturation, hslChannels, type FolderColor } from "./folderColors";

export const CANVAS_SIZE = 256;
export const FLAP = { x: 16, y: 62, width: 224, height: 148, radius: 16 };

export type Box = { x: number; y: number; width: number; height: number };
export type TextStyle = { font: string; color: string; bold: boolean; italic: boolean };
type Sticker =
  | { kind: "text"; value: string; style: TextStyle }
  | { kind: "image"; image: HTMLImageElement; tint?: string };

const tintedBadges = new WeakMap<HTMLImageElement, { color: string; bitmap: HTMLCanvasElement }>();

const folderTextures = new WeakMap<HTMLImageElement, {
  pixels: ImageData;
  tones: Uint16Array;
  color: string;
}>();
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
    texture = { pixels, tones, color: "" };
    folderTextures.set(image, texture);
  }

  const key = colorKey(color);
  if (texture.color === key) return texture.pixels;
  const base = folderLightness(color.lit);
  const saturation = folderSaturation(color);
  const palette = FOLDER_SHADING.map((shade) => hslChannels(color.hue, saturation, base + shade));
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
  return pixels;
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

export function paintDesign(
  context: CanvasRenderingContext2D,
  layers: {
    base?: HTMLImageElement;
    color: FolderColor;
    cover?: { image: HTMLImageElement; box: Box };
    sticker?: Sticker;
    stickerBox: Box;
    opacity: number;
    direction: "ltr" | "rtl";
  },
) {
  context.clearRect(0, 0, CANVAS_SIZE, CANVAS_SIZE);
  if (layers.base) {
    const pixels = shadeFolder(layers.base, layers.color);
    if (pixels) context.putImageData(pixels, 0, 0);
    else context.drawImage(layers.base, 0, 0, CANVAS_SIZE, CANVAS_SIZE);
  }
  if (layers.cover) {
    context.save();
    context.beginPath();
    context.roundRect(FLAP.x, FLAP.y, FLAP.width, FLAP.height, FLAP.radius);
    context.clip();
    drawImage(context, layers.cover.image, layers.cover.box);
    context.restore();
  }
  if (layers.sticker) {
    context.save();
    context.globalAlpha = layers.opacity;
    context.direction = layers.direction;
    if (layers.sticker.kind === "text") {
      drawText(context, layers.sticker.value, layers.sticker.style, layers.stickerBox);
    } else {
      const { image, tint } = layers.sticker;
      drawImage(context, tint ? tintBadge(image, tint) : image, fittedBox(image, layers.stickerBox, "contain"));
    }
    context.restore();
  }
}
