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

export function folderLightness(lit: number) {
  const lightness = lit / 100;
  // Keep the midtones responsive and reserve room around the light and dark endpoints for shading.
  const shadow = Math.max(0, (0.44 - lightness) / 0.44);
  const highlight = Math.max(0, (lightness - 0.66) / 0.34);
  return lightness + 0.2 * shadow ** 2 - 0.16 * highlight ** 2;
}

export function folderSaturation({ sat, lit }: FolderColor) {
  const distanceFromMidtone = 2 * lit / 100 - 1;
  return sat / 100 * (0.94 - 0.23 * distanceFromMidtone ** 4);
}

export function hslChannels(hue: number, saturation: number, lightness: number) {
  // Round off the HSL chroma peak so the ramp keeps a continuous slope through its midtone.
  const amplitude = saturation * (0.5 - Math.hypot(lightness - 0.5, 0.04));
  const channel = (offset: number) => {
    const sector = (offset + hue / 30) % 12;
    return 255 * (lightness - amplitude * Math.max(-1, Math.min(sector - 3, 9 - sector, 1)));
  };
  return [channel(0), channel(8), channel(4)] as const;
}

export function folderColorHex(color: FolderColor) {
  return "#" + hslChannels(color.hue, folderSaturation(color), folderLightness(color.lit))
    .map((channel) => Math.round(channel).toString(16).padStart(2, "0")).join("").toUpperCase();
}
