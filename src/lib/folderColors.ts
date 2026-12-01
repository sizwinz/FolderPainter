export type FolderColor = { hue: number; sat: number; lit: number };

export const DEFAULT_FOLDER_COLORS = [
  { name: "Default", hue: 44, sat: 100, lit: 73 },
  { name: "Ruby Red", hue: 2, sat: 78, lit: 55 },
  { name: "Amber", hue: 28, sat: 91, lit: 52 },
  { name: "Emerald", hue: 143, sat: 63, lit: 43 },
  { name: "Teal Mint", hue: 174, sat: 64, lit: 44 },
  { name: "Sky Blue", hue: 201, sat: 87, lit: 56 },
  { name: "Indigo", hue: 231, sat: 67, lit: 61 },
  { name: "Purple", hue: 272, sat: 65, lit: 60 },
  { name: "Rose Pink", hue: 333, sat: 75, lit: 62 },
  { name: "White/Silver", hue: 218, sat: 18, lit: 89 },
  { name: "Slate", hue: 217, sat: 17, lit: 48 },
  { name: "Graphite", hue: 218, sat: 12, lit: 25 },
] satisfies (FolderColor & { name: string })[];

export function colorKey({ hue, sat, lit }: FolderColor) {
  return `${hue % 360}:${sat}:${lit}`;
}

export function isFolderColor(value: unknown): value is FolderColor {
  if (typeof value !== "object" || value === null) return false;
  const inRange = (number: unknown, max: number) =>
    typeof number === "number" && Number.isInteger(number) && number >= 0 && number <= max;
  const { hue, sat, lit } = value as Partial<FolderColor>;
  return inRange(hue, 360) && inRange(sat, 100) && inRange(lit, 100);
}

function folderLightness(lit: number) {
  const lightness = lit / 100;
  // Keep the midtones responsive and reserve room around the light and dark endpoints for shading.
  const shadow = Math.max(0, (0.44 - lightness) / 0.44);
  const highlight = Math.max(0, (lightness - 0.66) / 0.34);
  return lightness + 0.2 * shadow ** 2 - 0.16 * highlight ** 2;
}

function toLinear(value: number) {
  return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
}

function toSrgb(value: number) {
  return value <= 0.0031308 ? 12.92 * value : 1.055 * value ** (1 / 2.4) - 0.055;
}

export function createFolderColorSampler({ hue, sat, lit }: FolderColor, flat = false) {
  const baseLightness = flat ? lit / 100 : folderLightness(lit);
  const concentration = sat / 100;
  const nearWhite = flat ? 0 : (Math.max(0, (lit - 76) / 24) * (1 - concentration)) ** 2;
  const paperLightness = 0.97 - 0.7 * (1 - lit / 100);
  const distanceFromMidtone = 2 * lit / 100 - 1;
  const pigmentLimit = 0.94 - 0.23 * distanceFromMidtone ** 4;
  const hueFactors = [0, 8, 4].map((offset) => {
    const sector = (offset + hue / 30) % 12;
    return -Math.max(-1, Math.min(sector - 3, 9 - sector, 1));
  });
  return (shade = 0) => {
    // Fit neutral highlights into the remaining headroom and keep the shaded
    // face close to white. Saturated paints continue to use the pigment curve.
    const paint = baseLightness + shade;
    const headroom = 1 - paperLightness;
    const paper = paperLightness - headroom * Math.expm1(-0.36 * shade / headroom);
    const lightness = paint + (paper - paint) * nearWhite;
    if (lightness === 0) return [0, 0, 0];
    const neutral = toLinear(lightness);
    const amplitude = pigmentLimit * Math.max(0, 0.5 - Math.hypot(lightness - 0.5, 0.04));
    return hueFactors.map((factor) => {
      const pigment = toLinear(lightness + amplitude * factor);
      // Blend optical densities, whose negative logarithms add, in linear light.
      return 255 * toSrgb(neutral * (pigment / neutral) ** concentration);
    });
  };
}

export function folderColorHex(color: FolderColor, flat = false) {
  return "#" + createFolderColorSampler(color, flat)()
    .map((channel) => Math.round(channel).toString(16).padStart(2, "0")).join("").toUpperCase();
}
