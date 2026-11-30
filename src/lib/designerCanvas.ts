export const CANVAS_SIZE = 256;
export const FLAP = { x: 16, y: 62, width: 224, height: 148, radius: 16 };

export type Box = { x: number; y: number; width: number; height: number };
export type TextStyle = { font: string; color: string; bold: boolean; italic: boolean };
type Sticker =
  | { kind: "text"; value: string; style: TextStyle }
  | { kind: "image"; image: HTMLImageElement; tint?: string };

const tintedBadges = new WeakMap<HTMLImageElement, { color: string; bitmap: HTMLCanvasElement }>();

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
    filter?: string;
    cover?: { image: HTMLImageElement; box: Box };
    sticker?: Sticker;
    stickerBox: Box;
    opacity: number;
    direction: "ltr" | "rtl";
  },
) {
  context.clearRect(0, 0, CANVAS_SIZE, CANVAS_SIZE);
  if (layers.base) {
    context.save();
    context.filter = layers.filter ?? "none";
    context.drawImage(layers.base, 0, 0, CANVAS_SIZE, CANVAS_SIZE);
    context.restore();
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
