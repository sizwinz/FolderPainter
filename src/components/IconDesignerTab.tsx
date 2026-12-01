import {
  useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { Bold, Check, ImagePlus, Italic, Loader2, RotateCcw, Sparkles, Trash2 } from "lucide-react";
import { BADGES, FOLDER_COLORS, folderTexture } from "../lib/designerAssets";
import { CANVAS_SIZE, FLAP, fittedBox, loadBitmap, paintDesign, type Box, type TextStyle } from "../lib/designerCanvas";
import { getIconPreviewDataUrl, listPresetColors, listSystemFonts, loadStickerImage, saveDesignedIcon, selectImageDialog } from "../lib/invoke";
import { useLanguage } from "../lib/i18n";
import { loadSfSymbolWeights, type SfSymbolSelection, type SfSymbolWeightPaths } from "../lib/sfSymbols";
import { StickerPicker } from "./StickerPicker";

const BUTTON = "inline-flex min-h-8 items-center justify-center gap-1.5 rounded-md border border-zinc-300 px-2.5 py-1 text-xs font-medium hover:bg-zinc-100 focus-visible:outline focus-visible:outline-2 focus-visible:outline-blue-500 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800";
const FIELD = "w-full min-w-0 rounded-md border border-zinc-300 bg-white px-2.5 py-2 text-xs focus-visible:outline focus-visible:outline-2 focus-visible:outline-blue-500 dark:border-zinc-700 dark:bg-zinc-900";
const PANEL = "space-y-3 rounded-xl border border-zinc-200 bg-white p-3 dark:border-zinc-800 dark:bg-zinc-900/40";
const INITIAL_COLOR = { hue: 44, sat: 1, lit: 0.73 };
const INITIAL_COVER = { x: 0, y: 0, scale: 1 };
const INITIAL_STICKER = { x: 0, y: 10, scale: 0.38 };
const DEFAULT_TEXT_STYLE = { font: "", color: "#242424", bold: false, italic: false };
const BADGE_WEIGHTS = ["Thin", "Regular", "Thick"] as const;
const BADGE_STROKE_WIDTH = { Thin: 1.25, Regular: 2, Thick: 3 };
const TABS = [
  ["color", "Base color"], ["cover", "Cover image"], ["sticker", "Stickers & emoji"],
] as const;

type LayerTransform = typeof INITIAL_STICKER;
type BadgeWeight = (typeof BADGE_WEIGHTS)[number];
type Sticker =
  | { kind: "text" }
  | { kind: "badge"; id: string; symbol?: SfSymbolSelection }
  | { kind: "image"; url: string }
  | null;
type Grip = "move" | "nw" | "ne" | "se" | "sw";
type StudioTab = (typeof TABS)[number][0];
type Drag = { layer: "cover" | "sticker"; grip: Grip; startX: number; startY: number; factor: number; initial: LayerTransform };

function useBitmap(source?: string) {
  const [result, setResult] = useState<{ source: string; image?: HTMLImageElement }>();
  useEffect(() => {
    if (!source) return;
    let active = true;
    loadBitmap(source).then((image) => { if (active) setResult({ source, image }); })
      .catch(() => { if (active) setResult({ source }); });
    return () => { active = false; };
  }, [source]);
  return source && result?.source === source ? result : undefined;
}

function TransformHandles({
  box, label, onStart,
}: { box: Box; label: string; onStart: (event: ReactPointerEvent, grip: Grip) => void }) {
  return (
    <g>
      <rect data-testid="layer-move" aria-label={label} {...box} fill="transparent" stroke="#3683fa"
        strokeWidth="1.5" strokeDasharray="4 2" className="cursor-move"
        onPointerDown={(event) => onStart(event, "move")} />
      {([["nw", 0, 0], ["ne", 1, 0], ["se", 1, 1], ["sw", 0, 1]] as const).map(([grip, x, y]) => (
        <rect key={grip} x={box.x + box.width * x - 5} y={box.y + box.height * y - 5}
          width="10" height="10" rx="2" fill="white" stroke="#3683fa" strokeWidth="1.5"
          style={{ cursor: x === y ? "nwse-resize" : "nesw-resize" }}
          onPointerDown={(event) => onStart(event, grip)} />
      ))}
    </g>
  );
}

function LayerPositionFields({ value, onChange }: {
  value: LayerTransform;
  onChange: (value: LayerTransform) => void;
}) {
  const { t } = useLanguage();
  return (
    <div className="grid grid-cols-2 gap-2">
      {(["x", "y"] as const).map((axis) => (
        <label key={axis} className="min-w-0 text-xs font-medium">{t(axis === "x" ? "Position X" : "Position Y")}
          <input type="number" min="-224" max="224" className={FIELD + " mt-1"} value={value[axis]}
            onChange={(event) => onChange({ ...value, [axis]: Math.max(-224, Math.min(224, Number(event.target.value))) })} />
        </label>
      ))}
    </div>
  );
}

let systemFonts: Promise<string[]> | undefined;
function loadSystemFonts() {
  systemFonts ??= listSystemFonts().catch((error) => {
    systemFonts = undefined;
    throw error;
  });
  return systemFonts;
}

export function IconDesignerTab({ onSelectDesignedIcon, onEdited, staged, generating, onGeneratingChange }: {
  onSelectDesignedIcon: (iconPath: string, previewUrl: string) => void;
  onEdited: (edited: boolean) => void;
  staged: boolean;
  generating: boolean;
  onGeneratingChange: (generating: boolean) => void;
}) {
  const { t } = useLanguage();
  const [tab, setTab] = useState<StudioTab>("color");
  const [color, setColor] = useState(INITIAL_COLOR);
  const [colors, setColors] = useState(FOLDER_COLORS);
  const [showTextStyle, setShowTextStyle] = useState(false);
  const [coverUrl, setCoverUrl] = useState<string>();
  const [coverFit, setCoverFit] = useState<"cover" | "contain">("cover");
  const [coverTransform, setCoverTransform] = useState(INITIAL_COVER);
  const [sticker, setSticker] = useState<Sticker>(null);
  const [stickerTransform, setStickerTransform] = useState(INITIAL_STICKER);
  const [opacity, setOpacity] = useState(1);
  const [text, setText] = useState("");
  const [textStyle, setTextStyle] = useState<TextStyle>(DEFAULT_TEXT_STYLE);
  const [badgeColor, setBadgeColor] = useState("#FFFFFF");
  const [badgeWeight, setBadgeWeight] = useState<BadgeWeight>("Regular");
  const [loadedSfWeights, setLoadedSfWeights] = useState<{ symbol: SfSymbolSelection; paths: SfSymbolWeightPaths | null }>();
  const [fonts, setFonts] = useState<string[]>([]);
  const [fontError, setFontError] = useState(false);
  const [importing, setImporting] = useState(false);
  const [onlineUrl, setOnlineUrl] = useState<string | null>(null);
  const [stageStatus, setStageStatus] = useState<"error" | "image" | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const badgeSvg = useRef<SVGSVGElement>(null);
  const [badgePreview, setBadgePreview] = useState<{ id: string; weight: BadgeWeight; url: string }>();
  const textarea = useRef<HTMLTextAreaElement>(null);
  const drag = useRef<Drag | null>(null);
  const request = useRef(0);
  const stageRequest = useRef(0);
  const editor = useRef<HTMLDivElement>(null);

  const texture = folderTexture(color.hue, color.sat, color.lit);
  const base = useBitmap(texture.folderBaseImage);
  const cover = useBitmap(coverUrl);
  const badgeId = sticker?.kind === "badge" ? sticker.id : null;
  const sfSymbol = sticker?.kind === "badge" ? sticker.symbol : undefined;
  const sfWeightPaths = loadedSfWeights?.symbol === sfSymbol ? loadedSfWeights?.paths : undefined;
  const BadgeIcon = BADGES.find((badge) => badge.id === badgeId)?.icon;
  const activeBadgeWeight = BadgeIcon || sfWeightPaths ? badgeWeight : "Regular";
  const badgeOutline = (activeBadgeWeight === "Thin" ? sfWeightPaths?.[0]
    : activeBadgeWeight === "Thick" ? sfWeightPaths?.[1] : undefined) ?? sfSymbol?.outline;
  const waitingForSfWeight = sfSymbol?.weights && badgeWeight !== "Regular" && sfWeightPaths === undefined;
  const badgeBitmap = !waitingForSfWeight && badgePreview?.id === badgeId && badgePreview.weight === activeBadgeWeight
    ? badgePreview.url : undefined;
  const stickerUrl = sticker?.kind === "image" ? sticker.url : badgeBitmap;
  const stickerImage = useBitmap(stickerUrl);
  const hasSticker = Boolean(stickerUrl || (sticker?.kind === "text" && text.trim()));
  const stickerSize = FLAP.width * stickerTransform.scale;
  const stickerBox = useMemo(() => ({
    x: 128 + stickerTransform.x - stickerSize / 2, y: 136 + stickerTransform.y - stickerSize / 2,
    width: stickerSize, height: stickerSize,
  }), [stickerTransform, stickerSize]);
  const coverBox = useMemo(() => cover?.image && fittedBox(cover.image, {
    ...FLAP, x: FLAP.x + coverTransform.x, y: FLAP.y + coverTransform.y,
  }, coverFit, coverTransform.scale), [cover, coverFit, coverTransform]);
  const imageFailed = Boolean((base && !base.image) || (cover && !cover.image) || (stickerImage && !stickerImage.image));
  const canStage = Boolean(base?.image && (!coverUrl || cover?.image) && (!(stickerUrl || badgeId) || stickerImage?.image));
  const firstLetter = text.match(/\p{L}/u)?.[0] ?? "";
  const direction = /[\p{Script=Arabic}\p{Script=Hebrew}]/u.test(firstLetter) ? "rtl" : "ltr";

  useEffect(() => {
    let active = true;
    listPresetColors().then((presets) => {
      if (!active) return;
      const known = new Set(FOLDER_COLORS.map(({ hex }) => hex.toLowerCase()));
      setColors([...FOLDER_COLORS, ...presets.filter(({ hex }) => !known.has(hex.toLowerCase()))
        .map(({ name, hex, hue, saturation, lightness }) => ({
          name, hex, hue, sat: Math.round(saturation * 100) / 100, lit: Math.round(lightness * 100) / 100,
        }))]);
    }).catch(() => {});
    return () => { active = false; };
  }, []);

  useEffect(() => {
    if (tab !== "sticker") return;
    let active = true;
    loadSystemFonts().then((values) => { if (active) { setFonts(values); setFontError(false); } })
      .catch(() => { if (active) setFontError(true); });
    return () => { active = false; };
  }, [tab]);

  useEffect(() => {
    if (!sfSymbol?.weights) return;
    let active = true;
    loadSfSymbolWeights(sfSymbol.weights).then((paths) => { if (active) setLoadedSfWeights({ symbol: sfSymbol, paths }); })
      .catch(() => { if (active) setLoadedSfWeights({ symbol: sfSymbol, paths: null }); });
    return () => { active = false; };
  }, [sfSymbol]);

  useLayoutEffect(() => {
    if (!badgeId || !badgeSvg.current) return;
    const svg = new XMLSerializer().serializeToString(badgeSvg.current);
    setBadgePreview({ id: badgeId, weight: activeBadgeWeight, url: "data:image/svg+xml," + encodeURIComponent(svg) });
  }, [badgeId, badgeOutline, activeBadgeWeight]);

  useLayoutEffect(() => {
    const context = canvas.current?.getContext("2d");
    if (!context) return;
    paintDesign(context, {
      base: base?.image,
      filter: texture.folderBaseFilter,
      cover: cover?.image && coverBox ? { image: cover.image, box: coverBox } : undefined,
      sticker: sticker?.kind === "text" && text.trim() ? { kind: "text", value: text, style: textStyle }
        : stickerImage?.image ? { kind: "image", image: stickerImage.image, tint: badgeId ? badgeColor : undefined } : undefined,
      stickerBox, opacity, direction,
    });
  }, [base, texture.folderBaseFilter, cover, coverBox, sticker, text, textStyle, stickerImage, stickerBox, opacity, direction, badgeId, badgeColor]);

  useEffect(() => () => { request.current++; stageRequest.current++; }, []);

  const edit = useCallback(() => {
    stageRequest.current++;
    onGeneratingChange(false);
    onEdited(true);
    setStageStatus(null);
  }, [onEdited, onGeneratingChange]);

  const updateText = useCallback((value: string) => {
    request.current++;
    setImporting(false);
    setOnlineUrl(null);
    setText(value);
    setSticker({ kind: "text" });
    edit();
  }, [edit]);

  const insertEmoji = useCallback((emoji: string) => {
    const input = textarea.current;
    if (!input) return;
    const start = input.selectionStart;
    const end = input.selectionEnd;
    updateText(input.value.slice(0, start) + emoji + input.value.slice(end));
    requestAnimationFrame(() => {
      if (textarea.current === input) {
        input.setSelectionRange(start + emoji.length, start + emoji.length);
      }
    });
  }, [updateText]);

  const selectBadge = useCallback((id: string, symbol?: SfSymbolSelection) => {
    request.current++;
    setImporting(false);
    setOnlineUrl(null);
    setSticker({ kind: "badge", id, symbol });
    edit();
  }, [edit]);

  const selectSfSymbol = useCallback((symbol: SfSymbolSelection) => {
    selectBadge("sf:" + symbol.name, symbol);
  }, [selectBadge]);

  const selectOnline = useCallback(async (url: string) => {
    const token = ++request.current;
    edit();
    setImporting(true);
    try {
      const data = await loadStickerImage(url);
      if (request.current !== token) return;
      setOnlineUrl(url);
      setSticker({ kind: "image", url: data });
    } catch {
      if (request.current === token) setStageStatus("image");
    } finally {
      if (request.current === token) setImporting(false);
    }
  }, [edit]);

  const importImage = async (layer: "cover" | "sticker") => {
    const token = ++request.current;
    setImporting(true);
    try {
      const path = await selectImageDialog(t("Select image"), t("Supported images"));
      if (!path || request.current !== token) return;
      const url = await getIconPreviewDataUrl(path);
      if (request.current !== token) return;
      edit();
      if (layer === "cover") {
        setCoverUrl(url);
        setCoverTransform(INITIAL_COVER);
      } else {
        setOnlineUrl(null);
        setSticker({ kind: "image", url });
      }
    } catch {
      if (request.current === token) setStageStatus("image");
    } finally {
      if (request.current === token) setImporting(false);
    }
  };

  const stage = async () => {
    if (!canvas.current || !canStage || importing || generating) return;
    const token = ++stageRequest.current;
    onGeneratingChange(true);
    try {
      const png = canvas.current.toDataURL("image/png");
      const path = await saveDesignedIcon(png);
      if (stageRequest.current !== token) return;
      onSelectDesignedIcon(path, png);
      setStageStatus(null);
    } catch {
      if (stageRequest.current === token) setStageStatus("error");
    } finally {
      if (stageRequest.current === token) onGeneratingChange(false);
    }
  };

  const startDrag = (event: ReactPointerEvent, layer: Drag["layer"], grip: Grip) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = {
      layer, grip, startX: event.clientX, startY: event.clientY,
      factor: CANVAS_SIZE / (canvas.current?.getBoundingClientRect().width || CANVAS_SIZE),
      initial: layer === "cover" ? coverTransform : stickerTransform,
    };
  };

  const moveDrag = (event: ReactPointerEvent<SVGSVGElement>) => {
    const current = drag.current;
    if (!current) return;
    const { grip, layer, initial, factor } = current;
    const dx = (event.clientX - current.startX) * factor;
    const dy = (event.clientY - current.startY) * factor;
    const change = layer === "cover" ? setCoverTransform : setStickerTransform;
    edit();
    if (grip === "move") {
      change({ ...initial, x: Math.round(Math.max(-224, Math.min(224, initial.x + dx))),
        y: Math.round(Math.max(-180, Math.min(180, initial.y + dy))) });
    } else {
      const delta = ((grip.endsWith("e") ? dx : -dx) + (grip.startsWith("s") ? dy : -dy)) / 2;
      const scale = initial.scale * (1 + delta / 80);
      change({ ...initial, scale: Math.max(0.15, Math.min(layer === "cover" ? 5 : 0.95, scale)) });
    }
  };

  const clearSticker = () => {
    request.current++;
    setImporting(false);
    setOnlineUrl(null);
    setText("");
    setSticker(null);
    setStickerTransform(INITIAL_STICKER);
    setOpacity(1);
    edit();
  };
  const updateStyle = (value: Partial<TextStyle>) => {
    setTextStyle((current) => ({ ...current, ...value }));
    edit();
  };

  return (
    <div className="@container flex h-full min-h-0 flex-col gap-3">
      {BadgeIcon && <span hidden><BadgeIcon ref={badgeSvg} size={192} color="#FFFFFF" strokeWidth={BADGE_STROKE_WIDTH[badgeWeight]} /></span>}
      {badgeOutline && (
        <span hidden>
          <svg ref={badgeSvg} xmlns="http://www.w3.org/2000/svg" width="192" height="192" viewBox="0 0 24 24">
            <path d={badgeOutline} fill="#FFFFFF" />
          </svg>
        </span>
      )}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap gap-1" role="group" aria-label={t("Design tools")}>
          {TABS.map(([id, label]) => (
            <button key={id} type="button" aria-pressed={tab === id} onClick={() => { if (tab !== id) { setTab(id); editor.current?.scrollTo(0, 0); } }}
              className={BUTTON + " border-transparent aria-pressed:border-blue-400 aria-pressed:bg-blue-50 aria-pressed:text-blue-800 dark:aria-pressed:bg-blue-950 dark:aria-pressed:text-blue-200"}>
              {t(label)}
            </button>
          ))}
        </div>
        <button type="button" onClick={stage} disabled={!canStage || generating || importing || staged}
          className="inline-flex min-h-8 items-center justify-center gap-1.5 rounded-md bg-blue-700 px-3 py-1 text-xs font-semibold text-white hover:bg-blue-800 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-blue-600 disabled:opacity-50">
          {generating ? <Loader2 className="size-3.5 animate-spin" aria-hidden /> : staged
            ? <Check className="size-3.5" aria-hidden /> : <Sparkles className="size-3.5" aria-hidden />}
          {t(generating ? "Preparing design…" : staged ? "Design staged" : "Stage design")}
        </button>
      </div>
      {(stageStatus === "image" || stageStatus === "error" || imageFailed) && (
        <p role="alert" className="rounded-md bg-red-50 px-3 py-2 text-xs text-red-800 dark:bg-red-950 dark:text-red-200">
          {t(stageStatus === "error" ? "Could not prepare the design. Try again." : "Could not load this image. Try another image.")}
        </p>
      )}
      {staged && <span className="sr-only" role="status">{t("Design staged")}</span>}
      <div className="grid min-h-0 flex-1 gap-3 overflow-y-auto pr-0.5 @min-[390px]:grid-cols-[minmax(9rem,0.45fr)_minmax(0,1fr)] @min-[390px]:grid-rows-[minmax(0,1fr)] @min-[390px]:overflow-hidden">
        <section className={PANEL + " self-start @min-[390px]:max-h-full @min-[390px]:overflow-y-auto"} aria-labelledby="design-preview-title">
          <div className="flex flex-wrap items-center justify-between gap-1">
            <h2 id="design-preview-title" className="text-sm font-semibold">{t("Icon canvas")}</h2>
            <span className="text-[11px] text-zinc-500 dark:text-zinc-400">256 × 256</span>
          </div>
          <div className="relative mx-auto aspect-square w-full max-w-64 overflow-hidden rounded-lg border border-zinc-200 bg-zinc-50 dark:border-zinc-800 dark:bg-zinc-950">
            <canvas ref={canvas} width={CANVAS_SIZE} height={CANVAS_SIZE} role="img" aria-label={t("Design preview")}
              className="block size-full" />
            <svg viewBox="0 0 256 256" className="absolute inset-0 size-full touch-none"
              onPointerMove={moveDrag} onPointerUp={() => { drag.current = null; }}
              onLostPointerCapture={() => { drag.current = null; }} aria-hidden="true">
              {tab === "cover" && coverBox && <TransformHandles box={coverBox} label={t("Move cover")} onStart={(event, grip) => startDrag(event, "cover", grip)} />}
              {tab === "sticker" && hasSticker && <TransformHandles box={stickerBox} label={t("Move sticker")} onStart={(event, grip) => startDrag(event, "sticker", grip)} />}
            </svg>
          </div>
          {tab === "sticker" && (
            <section className="space-y-2 border-t border-zinc-200 pt-2 dark:border-zinc-800" aria-labelledby="text-sticker-title">
              <label id="text-sticker-title" htmlFor="sticker-text" className="block text-sm font-semibold">{t("Text & emoji")}</label>
              <textarea ref={textarea} id="sticker-text" rows={1} dir="auto" value={text}
                className={FIELD + " block min-h-10 select-text resize-y text-sm"} placeholder={t("Type text or emoji")}
                onChange={(event) => updateText(event.target.value)} />
              {sticker?.kind === "text" && text.trim() && (
                <button type="button" aria-expanded={showTextStyle} aria-controls="sticker-text-style"
                  className={BUTTON} onClick={() => setShowTextStyle((visible) => !visible)}>
                  {t("Text formatting")}
                </button>
              )}
              <div id="sticker-text-style" hidden={!showTextStyle || sticker?.kind !== "text" || !text.trim()}
                className="space-y-2">
                <label className="min-w-0 text-xs font-medium">{t("Font")}
                  <select className={FIELD + " block mt-1"} value={textStyle.font} onChange={(event) => updateStyle({ font: event.target.value })}>
                    <option value="">{t("System default")}</option>
                    {fonts.map((font) => <option key={font} value={font}>{font}</option>)}
                  </select>
                </label>
                <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label={t("Text styling")}>
                  <button type="button" className={BUTTON + " aria-pressed:border-blue-600 aria-pressed:bg-blue-50 aria-pressed:text-blue-700 dark:aria-pressed:bg-blue-950 dark:aria-pressed:text-blue-300"}
                    title={t("Bold")} aria-label={t("Bold")} aria-pressed={textStyle.bold} onClick={() => updateStyle({ bold: !textStyle.bold })}><Bold className="size-4" aria-hidden /></button>
                  <button type="button" className={BUTTON + " aria-pressed:border-blue-600 aria-pressed:bg-blue-50 aria-pressed:text-blue-700 dark:aria-pressed:bg-blue-950 dark:aria-pressed:text-blue-300"}
                    title={t("Italic")} aria-label={t("Italic")} aria-pressed={textStyle.italic} onClick={() => updateStyle({ italic: !textStyle.italic })}><Italic className="size-4" aria-hidden /></button>
                  <label className="ml-1 flex items-center gap-1.5 whitespace-nowrap text-xs font-medium">{t("Text color")}
                    <input type="color" className="h-8 w-9 cursor-pointer rounded-md border border-zinc-300 bg-transparent p-0.5 dark:border-zinc-700"
                      value={textStyle.color} onChange={(event) => updateStyle({ color: event.target.value })} />
                  </label>
                </div>
              </div>
              {fontError && <p className="text-xs text-zinc-600 dark:text-zinc-400">{t("Installed fonts are unavailable. Your system default is still available.")}</p>}
            </section>
          )}
          {hasSticker && tab === "sticker" && (
            <div className="space-y-2">
              <label className="block text-xs font-medium">{t("Size")} <span aria-hidden>{Math.round(stickerTransform.scale * 100)}%</span>
                <input className="block w-full accent-blue-600" aria-label={t("Size")} type="range" min="15" max="95" value={Math.round(stickerTransform.scale * 100)}
                  onChange={(event) => { setStickerTransform({ ...stickerTransform, scale: Number(event.target.value) / 100 }); edit(); }} />
              </label>
              <label className="block text-xs font-medium">{t("Opacity")} <span aria-hidden>{Math.round(opacity * 100)}%</span>
                <input className="block w-full accent-blue-600" aria-label={t("Opacity")} type="range" min="0" max="100" value={Math.round(opacity * 100)}
                  onChange={(event) => { setOpacity(Number(event.target.value) / 100); edit(); }} />
              </label>
              <LayerPositionFields value={stickerTransform} onChange={(value) => { setStickerTransform(value); edit(); }} />
              {badgeId && (
                <div className="space-y-2 border-t border-zinc-200 pt-2 dark:border-zinc-800">
                  <label className="flex items-center gap-2 text-xs font-medium">{t("Badge color")}
                    <input type="color" className="h-8 w-10 cursor-pointer rounded-md border border-zinc-300 bg-transparent p-0.5 dark:border-zinc-700"
                      value={badgeColor} onChange={(event) => { setBadgeColor(event.target.value); edit(); }} />
                  </label>
                  {(BadgeIcon || sfWeightPaths) && <div className="flex flex-wrap items-center gap-2" role="group" aria-label={t("Badge weight")}>
                    <span className="text-xs font-medium">{t("Badge weight")}</span>
                    <div className="flex flex-wrap gap-1">
                      {BADGE_WEIGHTS.map((weight) => (
                        <button type="button" key={weight} aria-pressed={weight === badgeWeight}
                          className={BUTTON + " aria-pressed:border-blue-600 aria-pressed:bg-blue-50 aria-pressed:text-blue-700 dark:aria-pressed:bg-blue-950 dark:aria-pressed:text-blue-300"}
                          onClick={() => { if (weight !== badgeWeight) { setBadgeWeight(weight); edit(); } }}>
                          {t(weight === "Thick" && sfSymbol ? "Bold" : weight)}
                        </button>
                      ))}
                    </div>
                  </div>}
                </div>
              )}
              <button type="button" onClick={clearSticker} className={BUTTON}><Trash2 className="size-3.5" aria-hidden />{t("Remove sticker")}</button>
            </div>
          )}
        </section>
        <div ref={editor} className="min-w-0 space-y-3 px-0.5 @min-[390px]:overflow-y-auto @min-[390px]:pb-1">
          {tab === "color" && (
            <section className={PANEL}>
              <h2 className="text-sm font-semibold">{t("Folder color")}</h2>
              <div className="grid grid-cols-[repeat(auto-fill,minmax(2.25rem,1fr))] gap-2" role="group" aria-label={t("Color presets")}>
                {colors.map((preset) => (
                  <button key={preset.name} type="button" title={t(preset.name)} aria-label={t(preset.name)}
                    aria-pressed={color.hue === preset.hue && color.sat === preset.sat && color.lit === preset.lit}
                    onClick={() => { setColor(preset); edit(); }}
                    className="mx-auto size-8 rounded-full focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-blue-600 border border-zinc-400/50 aria-pressed:outline aria-pressed:outline-2 aria-pressed:outline-offset-2 aria-pressed:outline-blue-600"
                    style={{ backgroundColor: preset.hex }} />
                ))}
              </div>
              {([["hue", "Hue", 360, 1], ["sat", "Saturation", 100, 100], ["lit", "Lightness", 100, 100]] as const).map(([key, label, max, factor]) => (
                <label key={key} className="block text-xs font-medium">{t(label)} <span aria-hidden>{Math.round(color[key] * factor)}{key === "hue" ? "°" : "%"}</span>
                  <input type="range" aria-label={t(label)} min="0" max={max} className="block w-full accent-blue-600" value={Math.round(color[key] * factor)}
                    onChange={(event) => { setColor({ ...color, [key]: Number(event.target.value) / factor }); edit(); }} />
                </label>
              ))}
              <button type="button" className={BUTTON} onClick={() => { setColor(INITIAL_COLOR); edit(); }}><RotateCcw className="size-3.5" aria-hidden />{t("Reset color")}</button>
            </section>
          )}
          {tab === "cover" && (
            <section className={PANEL}>
              <h2 className="text-sm font-semibold">{t("Cover image")}</h2>
              <p className="text-xs text-zinc-600 dark:text-zinc-400">{t("The image is clipped to the front of the folder.")}</p>
              <div className="flex flex-wrap gap-2">
                <button type="button" className={BUTTON} disabled={importing} onClick={() => importImage("cover")}><ImagePlus className="size-3.5" aria-hidden />{t(coverUrl ? "Replace image" : "Choose image")}</button>
                {coverUrl && <button type="button" className={BUTTON} onClick={() => { setCoverUrl(undefined); setCoverTransform(INITIAL_COVER); edit(); }}><Trash2 className="size-3.5" aria-hidden />{t("Remove cover")}</button>}
              </div>
              {coverUrl && <>
                <label className="block text-xs font-medium">{t("Image fit")}
                  <select className={FIELD + " mt-1"} value={coverFit}
                    onChange={(event) => { setCoverFit(event.target.value === "contain" ? "contain" : "cover"); setCoverTransform(INITIAL_COVER); edit(); }}>
                    <option value="cover">{t("Fill folder front")}</option><option value="contain">{t("Fit whole image")}</option>
                  </select>
                </label>
                <label className="block text-xs font-medium">{t("Image size")} <span aria-hidden>{Math.round(coverTransform.scale * 100)}%</span>
                  <input type="range" aria-label={t("Image size")} min="15" max="500" value={Math.round(coverTransform.scale * 100)} className="block w-full accent-blue-600"
                    onChange={(event) => { setCoverTransform({ ...coverTransform, scale: Number(event.target.value) / 100 }); edit(); }} />
                </label>
                <LayerPositionFields value={coverTransform} onChange={(value) => { setCoverTransform(value); edit(); }} />
                <button type="button" className={BUTTON} onClick={() => { setCoverTransform(INITIAL_COVER); edit(); }}>
                  <RotateCcw className="size-3.5" aria-hidden />{t("Reset image position")}
                </button>
              </>}
            </section>
          )}
          {tab === "sticker" && <>
            <section className={PANEL} aria-label={t("Browse stickers")}>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h2 className="text-sm font-semibold">{t("Browse stickers")}</h2>
                <button type="button" className={BUTTON} disabled={importing} onClick={() => importImage("sticker")}>
                  <ImagePlus className="size-3.5" aria-hidden />{t("Use an image")}
                </button>
              </div>
              {importing && <p role="status" className="text-xs text-zinc-600 dark:text-zinc-400">{t("Loading image…")}</p>}
              <StickerPicker badge={badgeId} onlineUrl={onlineUrl} onEmoji={insertEmoji} onBadge={selectBadge}
                onSfSymbol={selectSfSymbol} onOnline={selectOnline} />
            </section>
          </>}
        </div>
      </div>
    </div>
  );
}
