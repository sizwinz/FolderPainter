import {
  useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState,
  type PointerEvent as ReactPointerEvent, type KeyboardEvent,
} from "react";
import { Check, ImagePlus, Loader2, RotateCcw, Sparkles, Trash2 } from "lucide-react";
import { BADGES } from "../lib/designerAssets";
import { DEFAULT_FOLDER_COLORS, colorKey, folderColorHex, type FolderColor } from "../lib/folderColors";
import defaultFolder from "../assets/windows_default_folder.png";
import { CANVAS_SIZE, COVER_FRAMES, FLAP, coverPosition, fittedBox, loadBitmap, measureSticker, paintDesign, stickerAlignmentOffset,
  type Box, type CoverFill, type LayerAlignment, type TextStyle } from "../lib/designerCanvas";
import { getIconPreviewDataUrl, listSystemFonts, loadStickerImage, saveDesignedIcon, selectImageDialog } from "../lib/invoke";
import { useLanguage } from "../lib/i18n";
import { loadSfSymbolWeights, type SfSymbolSelection, type SfSymbolWeightPaths } from "../lib/sfSymbols";
import { StickerPicker } from "./StickerPicker";
import { FolderColorPanel } from "./FolderColorPanel";
import { StickerAlignment } from "./StickerAlignment";
import { StickerTextEditor } from "./StickerTextEditor";
import { SelectMenu } from "./SelectMenu";

const BUTTON = "inline-flex min-h-8 items-center justify-center gap-1.5 rounded-md border border-zinc-300 px-2.5 py-1 text-xs font-medium hover:bg-zinc-100 focus-visible:outline focus-visible:outline-2 focus-visible:outline-blue-500 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800";
const PANEL_FRAME = "rounded-xl border border-zinc-200 bg-white p-3 dark:border-zinc-800 dark:bg-zinc-900/40";
const PANEL = "space-y-3 " + PANEL_FRAME;
const INITIAL_COVER = { x: 0, y: 0, scale: 1 };
const INITIAL_STICKER = { x: 0, y: 10, scale: 0.38 };
const INITIAL_ALIGNMENT: LayerAlignment = { x: 1, y: null };
const CENTERED: LayerAlignment = { x: 1, y: 1 };
const DEFAULT_TEXT_STYLE = { font: "", bold: false, italic: false };
const EMOJI_STYLE = { font: "Segoe UI Emoji", color: "#242424", bold: false, italic: false };
const BADGE_WEIGHTS = ["Thin", "Regular", "Thick"] as const;
const BADGE_STROKE_WIDTH = { Thin: 1.25, Regular: 2, Thick: 3 };
const TABS = [
  ["color", "Base color"], ["cover", "Cover image"], ["sticker", "Stickers"],
] as const;

type LayerTransform = typeof INITIAL_STICKER;
type BadgeWeight = (typeof BADGE_WEIGHTS)[number];
type Sticker =
  | { kind: "text" }
  | { kind: "emoji"; id: string; value: string }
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
  const [stickerBrowserOpened, setStickerBrowserOpened] = useState(false);
  const [color, setColor] = useState<FolderColor>(DEFAULT_FOLDER_COLORS[0]);
  const [coverUrl, setCoverUrl] = useState<string>();
  const [coverFill, setCoverFill] = useState<CoverFill>("front");
  const [coverTransform, setCoverTransform] = useState(INITIAL_COVER);
  const [coverAlignment, setCoverAlignment] = useState(CENTERED);
  const [coverSaturation, setCoverSaturation] = useState(1);
  const [coverOpacity, setCoverOpacity] = useState(1);
  const [sticker, setSticker] = useState<Sticker>(null);
  const [stickerTransform, setStickerTransform] = useState(INITIAL_STICKER);
  const [stickerAlignment, setStickerAlignment] = useState(INITIAL_ALIGNMENT);
  const [opacity, setOpacity] = useState(1);
  const [text, setText] = useState("");
  const [textStyle, setTextStyle] = useState(DEFAULT_TEXT_STYLE);
  const [stickerColor, setStickerColor] = useState<FolderColor>({ hue: 0, sat: 0, lit: 100 });
  const stickerHex = folderColorHex(stickerColor, true);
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
  const canvasFrame = useRef<HTMLDivElement>(null);
  const drag = useRef<Drag | null>(null);
  const request = useRef(0);
  const stageRequest = useRef(0);

  const base = useBitmap(defaultFolder);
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
  const activeEmoji = sticker?.kind === "emoji" ? sticker.value : null;
  const activeText = activeEmoji ?? (sticker?.kind === "text" && text.trim() ? text : "");
  const hasSticker = Boolean(badgeId || stickerUrl || activeText);
  const tintable = Boolean(badgeId || (sticker?.kind === "text" && activeText));
  const stickerSize = FLAP.width * stickerTransform.scale;
  const firstLetter = activeText.match(/\p{L}/u)?.[0] ?? "";
  const direction = /[\p{Script=Arabic}\p{Script=Hebrew}]/u.test(firstLetter) ? "rtl" : "ltr";
  const { font, bold, italic } = activeEmoji ? EMOJI_STYLE : textStyle;
  const bitmap = stickerImage?.image;
  const optics = useMemo(() => {
    if (activeText) return measureSticker({ kind: "text", value: activeText, style: { font, bold, italic, color: "#fff" } }, stickerSize, direction);
    if (bitmap) return measureSticker({ kind: "image", image: bitmap }, stickerSize, direction);
  }, [activeText, font, bold, italic, bitmap, stickerSize, direction]);
  const stickerX = stickerAlignment.x === null ? stickerTransform.x : stickerAlignmentOffset("x", stickerAlignment.x, stickerSize, optics);
  const stickerY = stickerAlignment.y === null ? stickerTransform.y : stickerAlignmentOffset("y", stickerAlignment.y, stickerSize, optics, stickerX);
  const stickerBox = useMemo(() => ({
    x: FLAP.x + FLAP.width / 2 + stickerX - stickerSize / 2,
    y: FLAP.y + FLAP.height / 2 + stickerY - stickerSize / 2,
    width: stickerSize, height: stickerSize,
  }), [stickerX, stickerY, stickerSize]);
  const stickerHandles = optics ? {
    x: stickerBox.x + optics.bounds.x - Math.max(0, 16 - optics.bounds.width) / 2,
    y: stickerBox.y + optics.bounds.y - Math.max(0, 16 - optics.bounds.height) / 2,
    width: Math.max(16, optics.bounds.width),
    height: Math.max(16, optics.bounds.height),
  } : stickerBox;
  const coverFrame = COVER_FRAMES[coverFill];
  const fittedCover = useMemo(() => cover?.image && fittedBox(cover.image, coverFrame, "cover", coverTransform.scale),
    [cover, coverFrame, coverTransform.scale]);
  const coverX = fittedCover ? coverPosition(coverFrame.width, fittedCover.width, coverTransform.x, coverAlignment.x) : 0;
  const coverY = fittedCover ? coverPosition(coverFrame.height, fittedCover.height, coverTransform.y, coverAlignment.y) : 0;
  const coverBox = useMemo(() => fittedCover && ({ ...fittedCover, x: fittedCover.x + coverX, y: fittedCover.y + coverY }),
    [fittedCover, coverX, coverY]);
  const imageFailed = Boolean((base && !base.image) || (cover && !cover.image) || (stickerImage && !stickerImage.image));
  const canStage = Boolean(base?.image && (!coverUrl || cover?.image) && (!(stickerUrl || badgeId) || stickerImage?.image));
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
      color,
      cover: cover?.image && coverBox ? {
        image: cover.image, box: coverBox, fill: coverFill, saturation: coverSaturation, opacity: coverOpacity,
      } : undefined,
      sticker: activeText ? { kind: "text", value: activeText,
        style: activeEmoji ? EMOJI_STYLE : { ...textStyle, color: stickerHex } }
        : bitmap ? { kind: "image", image: bitmap, tint: badgeId ? stickerHex : undefined } : undefined,
      stickerBox, opacity, direction,
    });
  }, [base, color, cover, coverBox, coverFill, coverSaturation, coverOpacity,
    activeText, activeEmoji, textStyle, bitmap, stickerBox, opacity, direction, badgeId, stickerHex]);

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

  const selectEmoji = useCallback((id: string, value: string) => {
    request.current++;
    setImporting(false);
    setOnlineUrl(null);
    setSticker({ kind: "emoji", id, value });
    edit();
  }, [edit]);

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
        setCoverAlignment(CENTERED);
        setCoverSaturation(1);
        setCoverOpacity(1);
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
    canvasFrame.current?.focus({ preventScroll: true });
    drag.current = {
      layer, grip, startX: event.clientX, startY: event.clientY,
      factor: CANVAS_SIZE / (canvas.current?.getBoundingClientRect().width || CANVAS_SIZE),
      initial: layer === "cover" ? { ...coverTransform, x: coverX, y: coverY } : { ...stickerTransform, x: stickerX, y: stickerY },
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
      if (layer === "sticker") {
        const moveX = Math.round(dx);
        const moveY = Math.round(dy);
        change({ ...initial, x: Math.max(-224, Math.min(224, initial.x + moveX)),
          y: Math.max(-180, Math.min(180, initial.y + moveY)) });
        setStickerAlignment((current) => ({ x: moveX ? null : current.x, y: moveY ? null : current.y }));
      } else if (fittedCover) {
        const x = coverPosition(coverFrame.width, fittedCover.width, initial.x + dx, null);
        const y = coverPosition(coverFrame.height, fittedCover.height, initial.y + dy, null);
        change({ ...initial, x, y });
        setCoverAlignment((current) => ({ x: x === initial.x ? current.x : null, y: y === initial.y ? current.y : null }));
      }
    } else {
      const delta = ((grip.endsWith("e") ? dx : -dx) + (grip.startsWith("s") ? dy : -dy)) / 2;
      const scale = initial.scale * (1 + delta / 80);
      change({ ...initial, scale: layer === "cover" ? Math.max(1, Math.min(5, scale)) : Math.max(0.15, Math.min(0.95, scale)) });
    }
  };

  const clearSticker = () => {
    request.current++;
    setImporting(false);
    setOnlineUrl(null);
    if (sticker?.kind === "text") setText("");
    setSticker(null);
    setStickerTransform(INITIAL_STICKER);
    setStickerAlignment(INITIAL_ALIGNMENT);
    setOpacity(1);
    edit();
  };
  const updateStyle = (value: Partial<Omit<TextStyle, "color">>) => {
    setTextStyle((current) => ({ ...current, ...value }));
    if (text.trim() && sticker?.kind !== "text") updateText(text);
    else if (text.trim()) edit();
  };

  const nudgeLayer = (event: KeyboardEvent<HTMLElement>) => {
    const delta = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
    if (!delta || (tab === "cover" ? !fittedCover : !hasSticker)) return;
    event.preventDefault();
    const step = event.shiftKey ? 10 : 1;
    const [dx, dy] = delta;
    if (tab === "cover" && fittedCover) {
      const x = coverPosition(coverFrame.width, fittedCover.width, coverX + dx * step, null);
      const y = coverPosition(coverFrame.height, fittedCover.height, coverY + dy * step, null);
      if (x === coverX && y === coverY) return;
      setCoverTransform({ ...coverTransform, x, y });
      setCoverAlignment((current) => ({ x: x === coverX ? current.x : null, y: y === coverY ? current.y : null }));
      edit();
      return;
    }
    setStickerTransform({ ...stickerTransform,
      x: Math.max(-224, Math.min(224, stickerX + dx * step)),
      y: Math.max(-180, Math.min(180, stickerY + dy * step)),
    });
    setStickerAlignment((current) => ({ x: dx ? null : current.x, y: dy ? null : current.y }));
    edit();
  };
  const canMoveCover = tab === "cover" && Boolean(coverBox);
  const canMoveSticker = tab === "sticker" && hasSticker;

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
            <button key={id} type="button" aria-pressed={tab === id} onClick={() => {
              if (id === "sticker") setStickerBrowserOpened(true);
              setTab(id);
            }}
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
      <div className={"grid min-h-0 flex-1 grid-rows-[minmax(0,1fr)] gap-3 pr-0.5 " +
        (tab === "sticker"
          ? "grid-cols-[minmax(17.625rem,0.43fr)_minmax(15rem,1fr)] overflow-x-auto overflow-y-hidden"
          : "grid-cols-[minmax(11.5rem,0.43fr)_minmax(0,1fr)] overflow-clip")}>
        <section className={PANEL + " flex max-h-full min-h-0 flex-col self-start overflow-hidden"}
          aria-labelledby="design-preview-title">
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-1">
            <h2 id="design-preview-title" className="text-sm font-semibold">{t("Icon canvas")}</h2>
            <span className="text-[11px] text-zinc-500 dark:text-zinc-400">256 × 256</span>
          </div>
          <div ref={canvasFrame} tabIndex={canMoveCover || canMoveSticker ? 0 : undefined}
            aria-label={canMoveCover ? t("Move cover with arrow keys") : canMoveSticker ? t("Move sticker with arrow keys") : undefined}
            role={canMoveCover || canMoveSticker ? "group" : undefined} onKeyDown={nudgeLayer}
            className={"relative mx-auto aspect-square w-full shrink-0 overflow-hidden rounded-lg border border-zinc-200 bg-zinc-50 dark:border-zinc-800 dark:bg-zinc-950 " +
              (tab === "sticker" && hasSticker ? "max-w-[clamp(6rem,calc(100dvh-22rem),16rem)]" : "max-w-64")}>
            <canvas ref={canvas} width={CANVAS_SIZE} height={CANVAS_SIZE} role="img" aria-label={t("Design preview")}
              className="block size-full" />
            <svg viewBox="0 0 256 256" className="absolute inset-0 size-full touch-none"
              onPointerMove={moveDrag} onPointerUp={() => { drag.current = null; }}
              onLostPointerCapture={() => { drag.current = null; }} aria-hidden="true">
              {tab === "cover" && coverBox && <TransformHandles box={coverBox} label={t("Move cover")} onStart={(event, grip) => startDrag(event, "cover", grip)} />}
              {tab === "sticker" && hasSticker && <TransformHandles box={stickerHandles} label={t("Move sticker")} onStart={(event, grip) => startDrag(event, "sticker", grip)} />}
            </svg>
          </div>
          {hasSticker && tab === "sticker" && (
            <div role="region" aria-label={t("Sticker controls")}
              className="@container/sticker-controls min-h-0 space-y-2 overflow-y-auto overscroll-contain pr-1 [scrollbar-gutter:stable]">
              <label className="block text-xs font-medium">{t("Size")} <span aria-hidden>{Math.round(stickerTransform.scale * 100)}%</span>
                <input className="block w-full accent-blue-600" aria-label={t("Size")} type="range" min="15" max="95" value={Math.round(stickerTransform.scale * 100)}
                  onChange={(event) => { setStickerTransform({ ...stickerTransform, scale: Number(event.target.value) / 100 }); edit(); }} />
              </label>
              <label className="block text-xs font-medium">{t("Opacity")} <span aria-hidden>{Math.round(opacity * 100)}%</span>
                <input className="block w-full accent-blue-600" aria-label={t("Opacity")} type="range" min="0" max="100" value={Math.round(opacity * 100)}
                  onChange={(event) => { setOpacity(Number(event.target.value) / 100); edit(); }} />
              </label>
              <div className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-2 @min-[21rem]/sticker-controls:flex">
                {badgeId && (BadgeIcon || sfWeightPaths) && (
                  <SelectMenu label={t("Badge weight")} value={badgeWeight}
                    className="col-span-2 h-8 shrink-0 justify-self-start"
                    onChange={(weight) => { setBadgeWeight(weight); edit(); }}
                    options={BADGE_WEIGHTS.map((weight) => ({
                      value: weight, label: t(weight === "Thick" && sfSymbol ? "Bold" : weight),
                    }))} />
                )}
                <StickerAlignment alignment={stickerAlignment} onNudge={nudgeLayer}
                  onAlign={(axis, next) => { setStickerAlignment((current) => ({ ...current, [axis]: next })); edit(); }} />
                <button type="button" aria-label={t("Remove sticker")} title={t("Remove sticker")}
                  onClick={clearSticker} className={BUTTON + " ml-auto size-8 shrink-0 px-0"}>
                  <Trash2 className="size-3.5" aria-hidden />
                </button>
              </div>
              {tintable && (
                <FolderColorPanel flat className="space-y-2 border-t border-zinc-200 pt-2 dark:border-zinc-800" color={stickerColor}
                  onChange={(next) => { setStickerColor(next); edit(); }} />
              )}
            </div>
          )}
        </section>
        <div className={"min-h-0 min-w-0 px-0.5 " + (tab === "sticker" ? "overflow-hidden" : "overflow-y-auto pb-1")}>
          {tab === "color" && (
            <FolderColorPanel className={PANEL} color={color} onChange={(next) => {
              if (colorKey(next) === colorKey(color)) {
                // Hue 0° and 360° render identically but occupy different ends of the track.
                if (next.hue !== color.hue) setColor(next);
                return;
              }
              setColor(next);
              edit();
            }} />
          )}
          {tab === "cover" && (
            <section className={PANEL} aria-label={t("Cover image")}>
              <h2 className="text-sm font-semibold">{t("Cover image")}</h2>
              <div className="flex flex-wrap gap-2">
                <button type="button" className={BUTTON} disabled={importing} onClick={() => importImage("cover")}><ImagePlus className="size-3.5" aria-hidden />{t(coverUrl ? "Replace image" : "Choose image")}</button>
                {coverUrl && <button type="button" className={BUTTON} onClick={() => { setCoverUrl(undefined); setCoverTransform(INITIAL_COVER); edit(); }}><Trash2 className="size-3.5" aria-hidden />{t("Remove cover")}</button>}
              </div>
              {coverUrl && <>
                <div className="space-y-1.5 text-xs font-medium">
                  <div>{t("Fill area")}</div>
                  <div role="group" aria-label={t("Fill area")} className="inline-grid grid-cols-2 gap-1 rounded-lg bg-zinc-100 p-1 dark:bg-zinc-900">
                    {([["front", "Front"], ["whole", "Whole folder"]] as const).map(([fill, label]) => (
                      <button key={fill} type="button" aria-pressed={coverFill === fill}
                        className="min-h-8 rounded-md px-3 text-zinc-600 hover:text-zinc-900 aria-pressed:bg-white aria-pressed:text-blue-700 aria-pressed:shadow-sm dark:text-zinc-400 dark:hover:text-white dark:aria-pressed:bg-zinc-800 dark:aria-pressed:text-blue-300"
                        onClick={() => { if (coverFill !== fill) { setCoverFill(fill); edit(); } }}>{t(label)}</button>
                    ))}
                  </div>
                </div>
                <label className="block text-xs font-medium">{t("Image size")} <span aria-hidden>{Math.round(coverTransform.scale * 100)}%</span>
                  <input type="range" aria-label={t("Image size")} min="100" max="500" value={Math.round(coverTransform.scale * 100)} className="block w-full accent-blue-600"
                    onChange={(event) => { setCoverTransform({ ...coverTransform, scale: Number(event.target.value) / 100 }); edit(); }} />
                </label>
                <label className="block text-xs font-medium">{t("Saturation")} <span aria-hidden>{Math.round(coverSaturation * 100)}%</span>
                  <input type="range" aria-label={t("Saturation")} min="0" max="100" value={Math.round(coverSaturation * 100)} className="block w-full accent-blue-600"
                    onChange={(event) => { setCoverSaturation(Number(event.target.value) / 100); edit(); }} />
                </label>
                <label className="block text-xs font-medium">{t("Opacity")} <span aria-hidden>{Math.round(coverOpacity * 100)}%</span>
                  <input type="range" aria-label={t("Opacity")} min="0" max="100" value={Math.round(coverOpacity * 100)} className="block w-full accent-blue-600"
                    onChange={(event) => { setCoverOpacity(Number(event.target.value) / 100); edit(); }} />
                </label>
                <div className="flex flex-wrap items-center gap-2">
                  <StickerAlignment label="Cover alignment" alignment={coverAlignment} onNudge={nudgeLayer}
                    onAlign={(axis, next) => { setCoverAlignment((current) => ({ ...current, [axis]: next })); edit(); }} />
                  <button type="button" className={BUTTON} onClick={() => { setCoverTransform(INITIAL_COVER); setCoverAlignment(CENTERED); edit(); }}>
                    <RotateCcw className="size-3.5" aria-hidden />{t("Reset image position")}
                  </button>
                </div>
              </>}
            </section>
          )}
          {stickerBrowserOpened && (
            <section className={PANEL_FRAME + " h-full min-h-0 flex-col gap-2.5 [@media(max-height:560px)]:py-2 " + (tab === "sticker" ? "flex" : "hidden")}
              aria-label={t("Browse stickers")}>
              <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
                <h2 className="text-sm font-semibold">{t("Browse stickers")}</h2>
                <button type="button" className={BUTTON + " @max-[520px]:size-8 @max-[520px]:px-0"}
                  aria-label={t("Use an image")} title={t("Use an image")} disabled={importing} onClick={() => importImage("sticker")}>
                  <ImagePlus className="size-3.5" aria-hidden /><span className="@max-[520px]:hidden">{t("Use an image")}</span>
                </button>
              </div>
              {importing && <p role="status" className="text-xs text-zinc-600 dark:text-zinc-400">{t("Loading image…")}</p>}
              <StickerPicker badge={badgeId} emoji={sticker?.kind === "emoji" ? sticker.id : null} onlineUrl={onlineUrl} onEmoji={selectEmoji} onBadge={selectBadge}
                onSfSymbol={selectSfSymbol} onOnline={selectOnline} textEditor={
                  <StickerTextEditor value={text} onText={updateText} style={textStyle} onStyle={updateStyle} fonts={fonts} fontsUnavailable={fontError} />
                } />
            </section>
          )}
        </div>
      </div>
    </div>
  );
}
