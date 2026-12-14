export interface RgbColor {
  r: number;
  g: number;
  b: number;
}

export interface HslColor {
  hue: number;
  saturation: number;
  lightness: number;
}

export function clampByte(val: number): number {
  if (!Number.isFinite(val)) return 0;
  return Math.max(0, Math.min(255, Math.round(val)));
}

export function normalizeHex(raw: string): string | null {
  const clean = raw.trim().replace(/^#/, "");
  if (/^[0-9a-fA-F]{3}$/.test(clean)) {
    const expanded = clean
      .split("")
      .map((ch) => ch + ch)
      .join("")
      .toUpperCase();
    return `#${expanded}`;
  }
  if (/^[0-9a-fA-F]{6}$/.test(clean)) {
    return `#${clean.toUpperCase()}`;
  }
  return null;
}

export function hexToRgb(hex: string): RgbColor | null {
  const normalized = normalizeHex(hex);
  if (!normalized) return null;
  return {
    r: parseInt(normalized.slice(1, 3), 16),
    g: parseInt(normalized.slice(3, 5), 16),
    b: parseInt(normalized.slice(5, 7), 16),
  };
}

export function rgbToHex(r: number, g: number, b: number): string {
  const toHex = (n: number) => clampByte(n).toString(16).padStart(2, "0").toUpperCase();
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

export function rgbToHsl(r: number, g: number, b: number): HslColor {
  const rf = clampByte(r) / 255;
  const gf = clampByte(g) / 255;
  const bf = clampByte(b) / 255;
  const max = Math.max(rf, gf, bf);
  const min = Math.min(rf, gf, bf);
  const l = (max + min) / 2;
  const d = max - min;

  if (d === 0) {
    return {
      hue: 0,
      saturation: 0,
      lightness: Math.round(l * 1000) / 10,
    };
  }

  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === rf) {
    h = (gf - bf) / d + (gf < bf ? 6 : 0);
  } else if (max === gf) {
    h = (bf - rf) / d + 2;
  } else {
    h = (rf - gf) / d + 4;
  }
  h *= 60;

  return {
    hue: Math.round(h * 10) / 10,
    saturation: Math.round(s * 1000) / 10,
    lightness: Math.round(l * 1000) / 10,
  };
}

export function hslToRgb(h: number, s: number, l: number): RgbColor {
  const hf = ((h % 360) + 360) % 360;
  const sf = Math.max(0, Math.min(100, s)) / 100;
  const lf = Math.max(0, Math.min(100, l)) / 100;

  if (sf === 0) {
    const v = clampByte(lf * 255);
    return { r: v, g: v, b: v };
  }

  const c = (1 - Math.abs(2 * lf - 1)) * sf;
  const x = c * (1 - Math.abs(((hf / 60) % 2) - 1));
  const m = lf - c / 2;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hf < 60) [r1, g1, b1] = [c, x, 0];
  else if (hf < 120) [r1, g1, b1] = [x, c, 0];
  else if (hf < 180) [r1, g1, b1] = [0, c, x];
  else if (hf < 240) [r1, g1, b1] = [0, x, c];
  else if (hf < 300) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];

  return {
    r: clampByte((r1 + m) * 255),
    g: clampByte((g1 + m) * 255),
    b: clampByte((b1 + m) * 255),
  };
}

export function hslToHex(h: number, s: number, l: number): string {
  const { r, g, b } = hslToRgb(h, s, l);
  return rgbToHex(r, g, b);
}
