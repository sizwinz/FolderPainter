import type { ElementType, KeyboardEvent, PointerEvent, RefObject } from "react";
import {
  BookmarkPlus,
  Check,
  Copy,
  Eye,
  EyeOff,
  Folder,
  Layers,
  Loader2,
  Maximize2,
  Save,
  Sparkles,
  Trash2,
} from "lucide-react";
import { buildFontFamilyCss } from "../../lib/designerPresets";
import { useLanguage } from "../../lib/i18n";
import type { DesignerSubTab } from "./designerData";

interface DesignerCanvasProps {
  svgCanvasRef: RefObject<SVGSVGElement | null>;
  activeSubTab: DesignerSubTab;
  showBase: boolean;
  showCover: boolean;
  showSticker: boolean;
  showText: boolean;
  hasCover: boolean;
  hasSticker: boolean;
  hasTextBadge: boolean;
  folderBaseImage: string;
  folderBaseFilter?: string;
  coverDataUrl: string | null;
  coverFitMode: "cover" | "contain" | "custom";
  coverGeometry: { x: number; y: number; width: number; height: number };
  stickerGeometry: { x: number; y: number; size: number };
  stickerOpacity: number;
  resolvedStickerUrl: string | null;
  selectedStickerUrl: string | null;
  selectedEmoji: string | null;
  customStickerDataUrl: string | null;
  ActiveVectorIcon: ElementType | null;
  stickerTintHex: string | null;
  badgeText: string;
  badgeFont: string;
  badgeBold: boolean;
  badgeItalic: boolean;
  badgeColor: string;
  badgeScale: number;
  badgeOffsetX: number;
  badgeOffsetY: number;
  isGenerating: boolean;
  isSavingLibrary: boolean;
  isUpdatingLibrary?: boolean;
  isEditingSavedDesign?: boolean;
  stagedSuccess: boolean;
  onSelectSubTab: (tab: DesignerSubTab) => void;
  onToggleShowBase: () => void;
  onToggleShowCover: () => void;
  onToggleShowSticker: () => void;
  onToggleShowText: () => void;
  onCanvasKeyDown: (e: KeyboardEvent) => void;
  onPointerDown: (
    e: PointerEvent,
    target: "cover" | "sticker" | "text",
    type: "move" | "nw" | "ne" | "se" | "sw"
  ) => void;
  onPointerMove: (e: PointerEvent) => void;
  onPointerUp: (e: PointerEvent) => void;
  onCycleCoverFitMode: () => void;
  onClearCover: () => void;
  onResetStickerPosition: () => void;
  onClearSticker: () => void;
  onGenerateAndStage: () => void;
  onSaveDesignToLibrary: () => void;
  onUpdateSavedDesign?: () => void;
}

export function DesignerCanvas({
  svgCanvasRef,
  activeSubTab,
  showBase,
  showCover,
  showSticker,
  showText,
  hasCover,
  hasSticker,
  hasTextBadge,
  folderBaseImage,
  folderBaseFilter,
  coverDataUrl,
  coverFitMode,
  coverGeometry,
  stickerGeometry,
  stickerOpacity,
  resolvedStickerUrl,
  selectedStickerUrl,
  selectedEmoji,
  customStickerDataUrl,
  ActiveVectorIcon,
  stickerTintHex,
  badgeText,
  badgeFont,
  badgeBold,
  badgeItalic,
  badgeColor,
  badgeScale,
  badgeOffsetX,
  badgeOffsetY,
  isGenerating,
  isSavingLibrary,
  isUpdatingLibrary = false,
  isEditingSavedDesign = false,
  stagedSuccess,
  onSelectSubTab,
  onToggleShowBase,
  onToggleShowCover,
  onToggleShowSticker,
  onToggleShowText,
  onCanvasKeyDown,
  onPointerDown,
  onPointerMove,
  onPointerUp,
  onCycleCoverFitMode,
  onClearCover,
  onResetStickerPosition,
  onClearSticker,
  onGenerateAndStage,
  onSaveDesignToLibrary,
  onUpdateSavedDesign,
}: DesignerCanvasProps) {
  const { t } = useLanguage();

  return (
    <div className="w-full @xl:w-60 @3xl:w-72 shrink-0 flex flex-col items-center justify-between p-3.5 rounded-2xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-zinc-900/60 shadow-2xs @xl:overflow-y-auto">
      <div className="w-full flex items-center justify-between mb-2">
        <div className="flex items-center gap-1.5">
          <Layers className="w-4 h-4 text-blue-600 dark:text-blue-400" />
          <span className="text-xs font-bold text-zinc-900 dark:text-zinc-100">
            {t("Preview")}
          </span>
        </div>
      </div>

      {/* Live SVG Canvas Container (Keyboard Nudge & Pointer Drag Enabled) */}
      <div
        tabIndex={0}
        aria-label={t("Preview")}
        onKeyDown={onCanvasKeyDown}
        className="relative w-44 h-44 @xl:w-48 @xl:h-48 @3xl:w-56 @3xl:h-56 shrink-0 rounded-2xl border border-zinc-200/80 dark:border-zinc-700/80 bg-zinc-900/10 dark:bg-zinc-950 flex items-center justify-center overflow-hidden shadow-inner p-1 select-none focus:outline-none focus:ring-2 focus:ring-blue-500"
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
      >
        <svg
          ref={svgCanvasRef}
          viewBox="0 0 256 256"
          className="w-full h-full drop-shadow-md overflow-visible"
          xmlns="http://www.w3.org/2000/svg"
        >
          <defs>
            {/* Windows 11 Front Flap Mask: x: 16..240 (w:224), y: 62..210 (h:148), rx: 16 */}
            <clipPath id="folder-front-flap-clip">
              <rect x="16" y="62" width="224" height="148" rx="16" ry="16" />
            </clipPath>
          </defs>

          {/* 1. Authentic Windows 11 Folder Base Image */}
          {showBase && (
            <image
              href={folderBaseImage}
              style={folderBaseFilter ? { filter: folderBaseFilter } : undefined}
              x="0"
              y="0"
              width="256"
              height="256"
              preserveAspectRatio="xMidYMid meet"
              onClick={() => onSelectSubTab("color")}
              className="cursor-pointer select-none"
            />
          )}

          {/* 5. Masked Cover Image Layer */}
          {showCover && coverDataUrl && (
            <g clipPath="url(#folder-front-flap-clip)">
              <image
                href={coverDataUrl}
                x={coverGeometry.x}
                y={coverGeometry.y}
                width={coverGeometry.width}
                height={coverGeometry.height}
                preserveAspectRatio="none"
                onClick={(e) => {
                  e.stopPropagation();
                  onSelectSubTab("cover");
                }}
                className="cursor-pointer"
              />
            </g>
          )}

          {/* 6. Sticker Layer on Front Flap */}
          {showSticker && hasSticker && (
            <g
              transform={`translate(${stickerGeometry.x}, ${stickerGeometry.y})`}
              onClick={(e) => {
                e.stopPropagation();
                onSelectSubTab("sticker");
              }}
              className="cursor-pointer"
              opacity={stickerOpacity}
            >
              {resolvedStickerUrl || selectedStickerUrl ? (
                <image
                  href={resolvedStickerUrl || selectedStickerUrl || ""}
                  x="0"
                  y="0"
                  width={stickerGeometry.size}
                  height={stickerGeometry.size}
                  preserveAspectRatio="xMidYMid meet"
                />
              ) : selectedEmoji ? (
                <text
                  x={stickerGeometry.size / 2}
                  y={stickerGeometry.size / 2}
                  fontSize={stickerGeometry.size * 0.85}
                  textAnchor="middle"
                  dominantBaseline="central"
                  style={{ userSelect: "none" }}
                >
                  {selectedEmoji}
                </text>
              ) : customStickerDataUrl ? (
                <image
                  href={customStickerDataUrl}
                  x="0"
                  y="0"
                  width={stickerGeometry.size}
                  height={stickerGeometry.size}
                  preserveAspectRatio="xMidYMid meet"
                />
              ) : ActiveVectorIcon ? (
                <svg
                  width={stickerGeometry.size}
                  height={stickerGeometry.size}
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke={stickerTintHex || "#FFFFFF"}
                  strokeWidth="2"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                >
                  <ActiveVectorIcon />
                </svg>
              ) : null}
            </g>
          )}

          {/* 6b. Text & Badge Layer */}
          {showText && hasTextBadge && (
            <text
              x={128 + badgeOffsetX}
              y={154 + badgeOffsetY}
              fontSize={badgeScale}
              fontFamily={buildFontFamilyCss(badgeFont)}
              fontWeight={badgeBold ? 700 : 500}
              fontStyle={badgeItalic ? "italic" : "normal"}
              fill={badgeColor}
              textAnchor="middle"
              dominantBaseline="central"
              style={{
                filter: "drop-shadow(0px 1.5px 2px rgba(0, 0, 0, 0.35))",
                userSelect: "none",
              }}
              onClick={(e) => {
                e.stopPropagation();
                onSelectSubTab("text");
              }}
              onPointerDown={(e) => onPointerDown(e, "text", "move")}
              className="cursor-move"
            >
              {badgeText.split(/\r?\n/)[0]}
            </text>
          )}

          {/* 7. Interactive Transform Box for Cover Layer */}
          {activeSubTab === "cover" && showCover && coverDataUrl && (
            <g className="cursor-move">
              <rect
                x={coverGeometry.x}
                y={coverGeometry.y}
                width={coverGeometry.width}
                height={coverGeometry.height}
                fill="rgba(59, 130, 246, 0.08)"
                stroke="#2563EB"
                strokeWidth="1.5"
                strokeDasharray="4 2"
                onPointerDown={(e) => onPointerDown(e, "cover", "move")}
              />
              {[
                { type: "nw", cx: coverGeometry.x, cy: coverGeometry.y, cursor: "nwse-resize" },
                { type: "ne", cx: coverGeometry.x + coverGeometry.width, cy: coverGeometry.y, cursor: "nesw-resize" },
                { type: "se", cx: coverGeometry.x + coverGeometry.width, cy: coverGeometry.y + coverGeometry.height, cursor: "nwse-resize" },
                { type: "sw", cx: coverGeometry.x, cy: coverGeometry.y + coverGeometry.height, cursor: "nesw-resize" },
              ].map((h) => (
                <rect
                  key={h.type}
                  x={h.cx - 4}
                  y={h.cy - 4}
                  width="8"
                  height="8"
                  fill="#FFFFFF"
                  stroke="#2563EB"
                  strokeWidth="1.5"
                  style={{ cursor: h.cursor }}
                  onPointerDown={(e) =>
                    onPointerDown(e, "cover", h.type as "nw" | "ne" | "se" | "sw")
                  }
                />
              ))}
            </g>
          )}

          {/* 8. Interactive Transform Box for Sticker Layer */}
          {activeSubTab === "sticker" && showSticker && hasSticker && (
            <g className="cursor-move">
              <rect
                x={stickerGeometry.x}
                y={stickerGeometry.y}
                width={stickerGeometry.size}
                height={stickerGeometry.size}
                fill="rgba(59, 130, 246, 0.08)"
                stroke="#2563EB"
                strokeWidth="1.5"
                strokeDasharray="4 2"
                onPointerDown={(e) => onPointerDown(e, "sticker", "move")}
              />
              {[
                { type: "nw", cx: stickerGeometry.x, cy: stickerGeometry.y, cursor: "nwse-resize" },
                { type: "ne", cx: stickerGeometry.x + stickerGeometry.size, cy: stickerGeometry.y, cursor: "nesw-resize" },
                { type: "se", cx: stickerGeometry.x + stickerGeometry.size, cy: stickerGeometry.y + stickerGeometry.size, cursor: "nwse-resize" },
                { type: "sw", cx: stickerGeometry.x, cy: stickerGeometry.y + stickerGeometry.size, cursor: "nesw-resize" },
              ].map((h) => (
                <rect
                  key={h.type}
                  x={h.cx - 4}
                  y={h.cy - 4}
                  width="8"
                  height="8"
                  fill="#FFFFFF"
                  stroke="#2563EB"
                  strokeWidth="1.5"
                  style={{ cursor: h.cursor }}
                  onPointerDown={(e) =>
                    onPointerDown(e, "sticker", h.type as "nw" | "ne" | "se" | "sw")
                  }
                />
              ))}
            </g>
          )}
        </svg>

        {/* Floating Quick Action Mini-Toolbar */}
        {activeSubTab === "cover" && coverDataUrl && (
          <div
            className="absolute z-20 flex items-center gap-1 bg-zinc-900/90 backdrop-blur-md text-white px-1.5 py-1 rounded-md shadow-lg border border-zinc-700/80 pointer-events-auto"
            style={{
              left: "50%",
              top: "10px",
              transform: "translateX(-50%)",
            }}
          >
            <button
              type="button"
              onClick={onCycleCoverFitMode}
              title={t("Fit Mode: {mode} (Click to toggle)", { mode: coverFitMode })}
              className="p-1 hover:bg-zinc-700 rounded transition-colors text-zinc-200 hover:text-white flex items-center gap-1 text-[11px]"
            >
              <Maximize2 className="w-3.5 h-3.5" />
              <span className="capitalize">{coverFitMode}</span>
            </button>
            <div className="w-px h-3.5 bg-zinc-700 mx-0.5" />
            <button
              type="button"
              onClick={onClearCover}
              title={t("Remove cover image")}
              className="p-1 hover:bg-red-600/80 rounded transition-colors text-zinc-300 hover:text-white"
            >
              <Trash2 className="w-3.5 h-3.5" />
            </button>
          </div>
        )}

        {activeSubTab === "sticker" && hasSticker && (
          <div
            className="absolute z-20 flex items-center gap-1 bg-zinc-900/90 backdrop-blur-md text-white p-1 rounded-md shadow-lg border border-zinc-700/80 pointer-events-auto transition-all"
            style={{
              left: `${Math.max(6, Math.min(196, stickerGeometry.x))}px`,
              top: `${Math.max(6, Math.min(220, stickerGeometry.y - 28))}px`,
            }}
          >
            <button
              type="button"
              onClick={onResetStickerPosition}
              title={t("Front Pocket Center (Reset Alignment)")}
              className="p-1 bg-blue-600 hover:bg-blue-500 rounded text-white transition-colors flex items-center justify-center"
            >
              <Folder className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={onClearSticker}
              title={t("Remove sticker")}
              className="p-1 hover:bg-red-600/80 rounded transition-colors text-zinc-300 hover:text-white flex items-center justify-center"
            >
              <Trash2 className="w-3.5 h-3.5" />
            </button>
          </div>
        )}
      </div>

      {/* Layer Visibility Strip */}
      <div className="w-full mt-2 grid grid-cols-2 gap-1.5" aria-label={t("Layer Visibility")}>
        {(
          [
            { key: "color", label: t("Base Folder"), visible: showBase, toggle: onToggleShowBase, active: true },
            { key: "cover", label: t("Cover"), visible: showCover, toggle: onToggleShowCover, active: hasCover },
            { key: "sticker", label: t("Sticker"), visible: showSticker, toggle: onToggleShowSticker, active: hasSticker },
            { key: "text", label: t("Text"), visible: showText, toggle: onToggleShowText, active: hasTextBadge },
          ] as const
        ).map((layer) => (
          <div
            key={layer.key}
            className={`flex items-center justify-between gap-1.5 px-2 py-1 rounded-lg border text-[11px] font-medium ${
              activeSubTab === layer.key
                ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30 text-blue-700 dark:text-blue-300"
                : "border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 text-zinc-600 dark:text-zinc-400"
            }`}
          >
            <button
              type="button"
              onClick={() => onSelectSubTab(layer.key)}
              className="truncate text-left flex-1 cursor-pointer"
              title={layer.label}
            >
              {layer.label}
            </button>
            <button
              type="button"
              onClick={layer.toggle}
              aria-label={t("Toggle {layer}", { layer: layer.label })}
              className={`p-0.5 rounded hover:bg-zinc-200 dark:hover:bg-zinc-800 cursor-pointer ${
                layer.visible && layer.active ? "text-blue-600 dark:text-blue-400" : "opacity-45"
              }`}
            >
              {layer.visible ? <Eye className="w-3 h-3" /> : <EyeOff className="w-3 h-3" />}
            </button>
          </div>
        ))}
      </div>

      {/* Clean Use & Save Actions */}
      <div className="w-full mt-2.5 space-y-2">
        <button
          type="button"
          onClick={onGenerateAndStage}
          disabled={isGenerating || isSavingLibrary || isUpdatingLibrary}
          className={`w-full py-2.5 px-3 text-xs font-bold text-white rounded-xl transition-all flex items-center justify-center gap-2 shadow-sm cursor-pointer ${
            stagedSuccess
              ? "bg-emerald-600 hover:bg-emerald-700 shadow-emerald-500/20"
              : "bg-blue-600 hover:bg-blue-700 shadow-blue-500/20"
          }`}
        >
          {isGenerating ? (
            <>
              <Loader2 className="w-4 h-4 animate-spin" />
              <span>{t("Preparing...")}</span>
            </>
          ) : stagedSuccess ? (
            <>
              <Check className="w-4 h-4 stroke-[3]" />
              <span>{t("Ready! Click Paint Folder")}</span>
            </>
          ) : (
            <>
              <Sparkles className="w-4 h-4" />
              <span>{t("Use This Icon")}</span>
            </>
          )}
        </button>
        {isEditingSavedDesign && onUpdateSavedDesign && (
          <button
            type="button"
            onClick={onUpdateSavedDesign}
            disabled={isGenerating || isSavingLibrary || isUpdatingLibrary}
            className="w-full py-2 px-3 text-xs font-semibold rounded-xl border border-indigo-200 dark:border-indigo-800 bg-indigo-50/70 dark:bg-indigo-950/40 hover:bg-indigo-100 dark:hover:bg-indigo-900/50 text-indigo-700 dark:text-indigo-300 transition-all flex items-center justify-center gap-1.5 cursor-pointer"
          >
            {isUpdatingLibrary ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" />
            ) : (
              <Save className="w-3.5 h-3.5" />
            )}
            <span>{t("Update Saved Design")}</span>
          </button>
        )}
        <button
          type="button"
          onClick={onSaveDesignToLibrary}
          disabled={isGenerating || isSavingLibrary || isUpdatingLibrary}
          className="w-full py-2 px-3 text-xs font-semibold rounded-xl border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-zinc-700 dark:text-zinc-200 transition-all flex items-center justify-center gap-1.5 cursor-pointer"
        >
          {isSavingLibrary ? (
            <Loader2 className="w-3.5 h-3.5 animate-spin" />
          ) : isEditingSavedDesign ? (
            <Copy className="w-3.5 h-3.5 text-indigo-500" />
          ) : (
            <BookmarkPlus className="w-3.5 h-3.5 text-indigo-500" />
          )}
          <span>{isEditingSavedDesign ? t("Save as New Copy") : t("Save to My Icons")}</span>
        </button>
        <p className="text-[10px] text-zinc-500 text-center mt-1">
          {t("Drag items on the preview or use arrow keys to nudge.")}
        </p>
      </div>
    </div>
  );
}
