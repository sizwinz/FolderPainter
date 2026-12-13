import React, { useState, useEffect, useRef, useMemo, useCallback } from "react";
import { AlertTriangle, Bookmark, Image as ImageIcon, Palette, Smile, Type, X } from "lucide-react";
import {
  generateDesignedIcon,
  selectImageDialog,
  getIconPreviewDataUrl,
  librarySaveDesignedIcon,
  libraryUpdateDesignedIcon,
  listSystemFonts,
} from "../lib/invoke";
import { useLanguage } from "../lib/i18n";
import {
  DEFAULT_DESIGN_DOCUMENT,
  EMOJI_KEYWORDS,
  loadCustomDesignPresets,
  parseDesignDocument,
  renderTextOverlayDataUrl,
  saveCustomDesignPresets,
  type DesignPresetItem,
} from "../lib/designerPresets";
import type {
  DesignOptions,
  DesignerDocumentState,
  LoadedDesignerContext,
  StagedDesignMeta,
} from "../lib/types";
import type { StatusMessage } from "../hooks/useFolderIcon";
import {
  BUILTIN_VECTOR_STICKERS,
  EMOJI_CATEGORIES,
  type DesignerSubTab,
} from "./designer/designerData";
import { DesignerCanvas } from "./designer/DesignerCanvas";
import { ColorLayerControls } from "./designer/ColorLayerControls";
import { CoverLayerControls } from "./designer/CoverLayerControls";
import { StickerPicker } from "./designer/StickerPicker";
import { TextBadgeControls } from "./designer/TextBadgeControls";
import { DesignerTemplates } from "./designer/DesignerTemplates";

import defaultFolderPng from "../assets/windows_default_folder.png";
import azureFolderPng from "../assets/windows11_folders/azure.png";
import blackFolderPng from "../assets/windows11_folders/black.png";
import blueFolderPng from "../assets/windows11_folders/blue.png";
import brownFolderPng from "../assets/windows11_folders/brown.png";
import grayFolderPng from "../assets/windows11_folders/gray.png";
import greenFolderPng from "../assets/windows11_folders/green.png";
import lemonFolderPng from "../assets/windows11_folders/lemon.png";
import orangeFolderPng from "../assets/windows11_folders/orange.png";
import pinkFolderPng from "../assets/windows11_folders/pink.png";
import redFolderPng from "../assets/windows11_folders/red.png";
import violetFolderPng from "../assets/windows11_folders/violet.png";
import whiteFolderPng from "../assets/windows11_folders/white.png";
import yellowFolderPng from "../assets/windows11_folders/yellow.png";

interface IconDesignerTabProps {
  onSelectDesignedIcon: (
    iconPath: string,
    previewUrl: string,
    designMeta?: StagedDesignMeta | null
  ) => void;
  onSavedToLibrary?: (
    iconPath: string,
    previewUrl: string,
    designMeta?: StagedDesignMeta | null
  ) => void;
  onShowStatus?: (msg: StatusMessage) => void;
  loadedDesign?: LoadedDesignerContext | null;
  onConsumeLoadedDesign?: () => void;
  dropZoneRef?: React.RefObject<HTMLDivElement | null>;
  isDraggingImage?: boolean;
  droppedImagePath?: { path: string; nonce: number } | null;
  onConsumeDroppedImage?: () => void;
}

export const IconDesignerTab: React.FC<IconDesignerTabProps> = ({
  onSelectDesignedIcon,
  onSavedToLibrary,
  onShowStatus,
  loadedDesign,
  onConsumeLoadedDesign,
  dropZoneRef,
  isDraggingImage = false,
  droppedImagePath,
  onConsumeDroppedImage,
}) => {
  const { t } = useLanguage();
  const [activeSubTab, setActiveSubTab] = useState<DesignerSubTab>("color");

  // Layer visibility switches (reflected identically in canvas preview and compiled .ico)
  const [showBase, setShowBase] = useState<boolean>(true);
  const [showCover, setShowCover] = useState<boolean>(true);
  const [showSticker, setShowSticker] = useState<boolean>(true);
  const [showText, setShowText] = useState<boolean>(true);

  // Base Color State (Authentic Windows 11 Default Folder)
  const [folderHue, setFolderHue] = useState<number>(44);
  const [folderSat, setFolderSat] = useState<number>(1.0);
  const [folderLit, setFolderLit] = useState<number>(0.73);

  // Cover Image State
  const [customCoverPath, setCustomCoverPath] = useState<string | null>(null);
  const [coverDataUrl, setCoverDataUrl] = useState<string | null>(null);
  const [coverNaturalSize, setCoverNaturalSize] = useState<{ width: number; height: number }>({
    width: 216,
    height: 140,
  });
  const [coverFitMode, setCoverFitMode] = useState<"cover" | "contain" | "custom">("cover");
  const [coverScale, setCoverScale] = useState<number>(1.0);
  const [coverOffsetX, setCoverOffsetX] = useState<number>(0);
  const [coverOffsetY, setCoverOffsetY] = useState<number>(0);

  // Sticker State
  const [selectedEmoji, setSelectedEmoji] = useState<string | null>("🐱");
  const [selectedVectorId, setSelectedVectorId] = useState<string | null>(null);
  const [selectedStickerUrl, setSelectedStickerUrl] = useState<string | null>(null);
  const [resolvedStickerUrl, setResolvedStickerUrl] = useState<string | null>(null);
  const [customStickerPath, setCustomStickerPath] = useState<string | null>(null);
  const [customStickerDataUrl, setCustomStickerDataUrl] = useState<string | null>(null);
  const [stickerCategory, setStickerCategory] = useState<string>("all");
  const [stickerSearch, setStickerSearch] = useState<string>("");
  const [stickerScale, setStickerScale] = useState<number>(0.38);
  const [stickerOffsetX, setStickerOffsetX] = useState<number>(0);
  const [stickerOffsetY, setStickerOffsetY] = useState<number>(10);
  const [stickerOpacity, setStickerOpacity] = useState<number>(1.0);
  const [stickerTintHex, setStickerTintHex] = useState<string | null>("#FFFFFF");

  // Text & Badge Layer State
  const [badgeText, setBadgeText] = useState<string>("");
  const [badgeFont, setBadgeFont] = useState<string>("");
  const [badgeBold, setBadgeBold] = useState<boolean>(true);
  const [badgeItalic, setBadgeItalic] = useState<boolean>(false);
  const [badgeColor, setBadgeColor] = useState<string>("#FFFFFF");
  const [badgeScale, setBadgeScale] = useState<number>(34);
  const [badgeOffsetX, setBadgeOffsetX] = useState<number>(0);
  const [badgeOffsetY, setBadgeOffsetY] = useState<number>(0);
  const [systemFonts, setSystemFonts] = useState<string[]>([]);
  const [fontsUnavailable, setFontsUnavailable] = useState<boolean>(false);
  const [fontSearch, setFontSearch] = useState<string>("");

  // Presets State
  const [customPresets, setCustomPresets] = useState<DesignPresetItem[]>(() =>
    loadCustomDesignPresets()
  );
  const [presetNameInput, setPresetNameInput] = useState<string>("");

  // Drag / Interactive Transform Interaction State
  const [dragState, setDragState] = useState<{
    target: "cover" | "sticker" | "text";
    type: "move" | "nw" | "ne" | "se" | "sw";
    startX: number;
    startY: number;
    initOffsetX: number;
    initOffsetY: number;
    initScale: number;
  } | null>(null);

  // Staging / Status State
  const [isGenerating, setIsGenerating] = useState<boolean>(false);
  const [stagedSuccess, setStagedSuccess] = useState<boolean>(false);
  const [isSavingLibrary, setIsSavingLibrary] = useState(false);
  const [isUpdatingLibrary, setIsUpdatingLibrary] = useState(false);
  const [editingLibraryIcon, setEditingLibraryIcon] = useState<{
    id: string;
    name: string;
  } | null>(null);
  const [isFlattenedFallback, setIsFlattenedFallback] = useState(false);

  const svgCanvasRef = useRef<SVGSVGElement | null>(null);
  const hiddenSvgContainerRef = useRef<HTMLDivElement | null>(null);
  const appliedDesignNonceRef = useRef<number | null>(null);
  const handledDropNonceRef = useRef<number | null>(null);
  const activeSubTabRef = useRef<DesignerSubTab>(activeSubTab);
  const onShowStatusRef = useRef(onShowStatus);
  const onConsumeLoadedDesignRef = useRef(onConsumeLoadedDesign);
  const onConsumeDroppedImageRef = useRef(onConsumeDroppedImage);
  const tRef = useRef(t);
  activeSubTabRef.current = activeSubTab;
  onShowStatusRef.current = onShowStatus;
  onConsumeLoadedDesignRef.current = onConsumeLoadedDesign;
  onConsumeDroppedImageRef.current = onConsumeDroppedImage;
  tRef.current = t;

  // Authentic Windows 11 Folder Base Image & Custom HSL Tint Filter
  const { folderBaseImage, folderBaseFilter } = useMemo(() => {
    const h = Math.round(folderHue);
    if (Math.abs(folderHue - 44) <= 2.5 && folderSat >= 0.94 && Math.abs(folderLit - 0.725) <= 0.05) {
      return { folderBaseImage: defaultFolderPng, folderBaseFilter: undefined };
    }
    if (h >= 195 && h <= 204 && folderSat >= 0.8) return { folderBaseImage: azureFolderPng, folderBaseFilter: undefined };
    if (h >= 205 && h <= 220 && folderSat >= 0.6) return { folderBaseImage: blueFolderPng, folderBaseFilter: undefined };
    if (h >= 115 && h <= 135 && folderSat >= 0.3) return { folderBaseImage: greenFolderPng, folderBaseFilter: undefined };
    if (h >= 80 && h <= 95 && folderSat >= 0.3) return { folderBaseImage: lemonFolderPng, folderBaseFilter: undefined };
    if ((h >= 350 || h <= 10) && folderSat >= 0.6) return { folderBaseImage: redFolderPng, folderBaseFilter: undefined };
    if (h >= 330 && h <= 348 && folderSat >= 0.6) return { folderBaseImage: pinkFolderPng, folderBaseFilter: undefined };
    if (h >= 275 && h <= 300 && folderSat >= 0.5) return { folderBaseImage: violetFolderPng, folderBaseFilter: undefined };
    if (h >= 25 && h <= 40 && folderSat >= 0.8) return { folderBaseImage: orangeFolderPng, folderBaseFilter: undefined };
    if (folderSat < 0.05 && folderLit < 0.25) return { folderBaseImage: blackFolderPng, folderBaseFilter: undefined };
    if (folderSat < 0.25 && folderLit > 0.85) return { folderBaseImage: whiteFolderPng, folderBaseFilter: undefined };
    if (folderSat < 0.25 && folderLit >= 0.3 && folderLit <= 0.6) return { folderBaseImage: grayFolderPng, folderBaseFilter: undefined };
    if (h >= 11 && h <= 19 && folderSat <= 0.35) return { folderBaseImage: brownFolderPng, folderBaseFilter: undefined };
    if (h >= 57 && h <= 63 && folderSat >= 0.9 && folderLit >= 0.42 && folderLit <= 0.56) {
      return { folderBaseImage: yellowFolderPng, folderBaseFilter: undefined };
    }

    const hueRotate = Math.round(folderHue - 44);
    const saturate = Math.round((folderSat / 0.98) * 100);
    const brightness = Math.round((folderLit / 0.725) * 100);
    const filter = `hue-rotate(${hueRotate}deg) saturate(${saturate}%) brightness(${brightness}%)`;
    return { folderBaseImage: defaultFolderPng, folderBaseFilter: filter };
  }, [folderHue, folderSat, folderLit]);

  const ActiveVectorIcon = useMemo(() => {
    if (!selectedVectorId) return null;
    return BUILTIN_VECTOR_STICKERS.find((s) => s.id === selectedVectorId)?.icon || null;
  }, [selectedVectorId]);

  const coverGeometry = useMemo(() => {
    const flapW = 224;
    const flapH = 148;
    const natW = coverNaturalSize.width || flapW;
    const natH = coverNaturalSize.height || flapH;

    const baseScale =
      coverFitMode === "contain"
        ? Math.min(flapW / natW, flapH / natH)
        : Math.max(flapW / natW, flapH / natH);

    const w = natW * baseScale * coverScale;
    const h = natH * baseScale * coverScale;
    const x = 128 + coverOffsetX - w / 2;
    const y = 136 + coverOffsetY - h / 2;

    return { x, y, width: w, height: h };
  }, [coverNaturalSize, coverFitMode, coverScale, coverOffsetX, coverOffsetY]);

  useEffect(() => {
    let active = true;
    listSystemFonts()
      .then((fonts) => {
        if (active) {
          setSystemFonts(fonts);
          setFontsUnavailable(fonts.length === 0);
        }
      })
      .catch(() => {
        if (active) setFontsUnavailable(true);
      });
    return () => {
      active = false;
    };
  }, []);

  const applyDocumentState = useCallback((doc: DesignerDocumentState) => {
    setFolderHue(doc.hue);
    setFolderSat(doc.saturation);
    setFolderLit(doc.lightness);
    setCustomCoverPath(doc.customCoverPath ?? null);
    setCoverDataUrl(doc.coverDataUrl ?? null);
    if (doc.coverDataUrl) {
      const img = new Image();
      img.onload = () => {
        setCoverNaturalSize({
          width: img.naturalWidth || 216,
          height: img.naturalHeight || 140,
        });
      };
      img.src = doc.coverDataUrl;
    } else {
      setCoverNaturalSize({ width: 216, height: 140 });
    }
    setCoverFitMode(doc.coverFitMode ?? "cover");
    setCoverScale(doc.coverScale ?? 1.0);
    setCoverOffsetX(doc.coverOffsetX ?? 0);
    setCoverOffsetY(doc.coverOffsetY ?? 0);
    setSelectedVectorId(doc.selectedVectorId ?? null);
    setSelectedEmoji(doc.selectedEmoji ?? null);
    setSelectedStickerUrl(null);
    setResolvedStickerUrl(null);
    setCustomStickerPath(doc.customStickerPath ?? null);
    setCustomStickerDataUrl(doc.customStickerDataUrl ?? null);
    setStickerScale(doc.stickerScale ?? 0.45);
    setStickerOffsetX(doc.stickerOffsetX ?? 0);
    setStickerOffsetY(doc.stickerOffsetY ?? 0);
    setStickerOpacity(doc.stickerOpacity ?? 1.0);
    setStickerTintHex("stickerTintHex" in doc ? (doc.stickerTintHex ?? null) : "#FFFFFF");
    setBadgeText(doc.badgeText ?? "");
    setBadgeFont(doc.badgeFont ?? "");
    setBadgeBold(doc.badgeBold ?? true);
    setBadgeItalic(doc.badgeItalic ?? false);
    setBadgeColor(doc.badgeColor ?? "#FFFFFF");
    setBadgeScale(doc.badgeScale ?? 34);
    setBadgeOffsetX(doc.badgeOffsetX ?? 0);
    setBadgeOffsetY(doc.badgeOffsetY ?? 0);
    setShowBase(doc.showBase !== false);
    setShowCover(doc.showCover !== false);
    setShowSticker(doc.showSticker !== false);
    setShowText(doc.showText !== false);
  }, []);

  useEffect(() => {
    if (!loadedDesign?.designJson) return;
    if (appliedDesignNonceRef.current === loadedDesign.nonce) return;
    appliedDesignNonceRef.current = loadedDesign.nonce;
    const parsed = parseDesignDocument(loadedDesign.designJson);
    if (parsed) {
      applyDocumentState(parsed);
      setEditingLibraryIcon(
        loadedDesign.libraryIconId
          ? {
              id: loadedDesign.libraryIconId,
              name: loadedDesign.libraryIconName || loadedDesign.name,
            }
          : null
      );
      setIsFlattenedFallback(Boolean(loadedDesign.isFlattenedFallback));
      onShowStatusRef.current?.({
        text: loadedDesign.isFlattenedFallback
          ? tRef.current('Loaded flattened fallback for "{name}" into Icon Designer.', {
              name: loadedDesign.name,
            })
          : tRef.current('Loaded editable design "{name}" into Icon Designer.', {
              name: loadedDesign.name,
            }),
        type: "info",
      });
    }
    onConsumeLoadedDesignRef.current?.();
  }, [loadedDesign, applyDocumentState]);

  const stickerGeometry = useMemo(() => {
    const size = 256 * stickerScale;
    const x = 128 + stickerOffsetX - size / 2;
    const y = 154 + stickerOffsetY - size / 2;
    return { x, y, size };
  }, [stickerScale, stickerOffsetX, stickerOffsetY]);

  const renderSvgStickerDataUrl = async (): Promise<string | null> => {
    const container = hiddenSvgContainerRef.current;
    if (!container) return null;
    const svgEl = container.querySelector("svg");
    if (!svgEl) return null;

    try {
      const xml = new XMLSerializer().serializeToString(svgEl);
      const svgBlob = new Blob([xml], { type: "image/svg+xml;charset=utf-8" });
      const blobUrl = URL.createObjectURL(svgBlob);

      return await new Promise<string>((resolve, reject) => {
        const img = new Image();
        img.onload = () => {
          const canvas = document.createElement("canvas");
          canvas.width = 256;
          canvas.height = 256;
          const ctx = canvas.getContext("2d");
          if (ctx) {
            ctx.drawImage(img, 0, 0, 256, 256);
            URL.revokeObjectURL(blobUrl);
            resolve(canvas.toDataURL("image/png"));
          } else {
            URL.revokeObjectURL(blobUrl);
            reject(new Error("Canvas context unavailable"));
          }
        };
        img.onerror = () => {
          URL.revokeObjectURL(blobUrl);
          reject(new Error("SVG rasterization failed"));
        };
        img.src = blobUrl;
      });
    } catch {
      return null;
    }
  };

  const renderEmojiStickerDataUrl = (emoji: string): string => {
    const canvas = document.createElement("canvas");
    canvas.width = 256;
    canvas.height = 256;
    const ctx = canvas.getContext("2d");
    if (ctx) {
      ctx.font = "180px 'Segoe UI Emoji', 'Apple Color Emoji', 'Noto Color Emoji', sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(emoji, 128, 140);
      return canvas.toDataURL("image/png");
    }
    return "";
  };

  const buildCurrentDocumentState = useCallback((): DesignerDocumentState => ({
    ...DEFAULT_DESIGN_DOCUMENT,
    hue: folderHue,
    saturation: folderSat,
    lightness: folderLit,
    coverDataUrl,
    customCoverPath,
    coverFitMode,
    coverScale,
    coverOffsetX,
    coverOffsetY,
    selectedVectorId,
    selectedEmoji,
    customStickerPath,
    customStickerDataUrl,
    stickerScale,
    stickerOffsetX,
    stickerOffsetY,
    stickerOpacity,
    stickerTintHex,
    badgeText,
    badgeFont,
    badgeBold,
    badgeItalic,
    badgeColor,
    badgeScale,
    badgeOffsetX,
    badgeOffsetY,
    showBase,
    showCover,
    showSticker,
    showText,
  }), [
    folderHue,
    folderSat,
    folderLit,
    coverDataUrl,
    customCoverPath,
    coverFitMode,
    coverScale,
    coverOffsetX,
    coverOffsetY,
    selectedVectorId,
    selectedEmoji,
    customStickerPath,
    customStickerDataUrl,
    stickerScale,
    stickerOffsetX,
    stickerOffsetY,
    stickerOpacity,
    stickerTintHex,
    badgeText,
    badgeFont,
    badgeBold,
    badgeItalic,
    badgeColor,
    badgeScale,
    badgeOffsetX,
    badgeOffsetY,
    showBase,
    showCover,
    showSticker,
    showText,
  ]);

  const buildCurrentDesignOptions = useCallback(async (): Promise<DesignOptions> => {
    let stickerDataUrl: string | null = null;
    if (showSticker) {
      if (selectedStickerUrl) {
        stickerDataUrl = selectedStickerUrl;
      } else if (selectedEmoji) {
        stickerDataUrl = renderEmojiStickerDataUrl(selectedEmoji);
      } else if (customStickerDataUrl) {
        stickerDataUrl = customStickerDataUrl;
      } else if (selectedVectorId) {
        stickerDataUrl = await renderSvgStickerDataUrl();
      }
    }

    const textOverlayDataUrl = showText
      ? renderTextOverlayDataUrl({
          text: badgeText,
          font: badgeFont,
          bold: badgeBold,
          italic: badgeItalic,
          color: badgeColor,
          scale: badgeScale,
          offsetX: badgeOffsetX,
          offsetY: badgeOffsetY,
        })
      : null;

    return {
      hue: folderHue,
      saturation: folderSat,
      lightness: folderLit,
      custom_cover_path: showCover ? customCoverPath : null,
      custom_cover_data_url: showCover ? coverDataUrl : null,
      cover_fit_mode: coverFitMode,
      cover_scale: coverScale,
      cover_offset_x: coverOffsetX,
      cover_offset_y: coverOffsetY,
      sticker_path: showSticker ? customStickerPath : null,
      sticker_data_url: stickerDataUrl,
      sticker_scale: stickerScale,
      sticker_offset_x: stickerOffsetX,
      sticker_offset_y: stickerOffsetY,
      sticker_opacity: stickerOpacity,
      sticker_tint_hex: selectedVectorId ? stickerTintHex : null,
      text_overlay_data_url: textOverlayDataUrl,
      show_base: showBase,
      show_cover: showCover,
      show_sticker: showSticker,
      show_text: showText,
    };
  }, [
    folderHue,
    folderSat,
    folderLit,
    customCoverPath,
    coverDataUrl,
    coverFitMode,
    coverScale,
    coverOffsetX,
    coverOffsetY,
    selectedStickerUrl,
    selectedEmoji,
    customStickerPath,
    customStickerDataUrl,
    selectedVectorId,
    stickerScale,
    stickerOffsetX,
    stickerOffsetY,
    stickerOpacity,
    stickerTintHex,
    badgeText,
    badgeFont,
    badgeBold,
    badgeItalic,
    badgeColor,
    badgeScale,
    badgeOffsetX,
    badgeOffsetY,
    showBase,
    showCover,
    showSticker,
    showText,
  ]);

  const handleGenerateAndStage = useCallback(async () => {
    setIsGenerating(true);
    setStagedSuccess(false);

    try {
      const options = await buildCurrentDesignOptions();
      const designJson = JSON.stringify(buildCurrentDocumentState());
      const result = await generateDesignedIcon(options);
      onSelectDesignedIcon(result.icon_path, result.preview_data_url, {
        designJson,
        sourceIconId: null,
      });
      setStagedSuccess(true);
      setTimeout(() => setStagedSuccess(false), 2000);
    } catch (err) {
      console.error("Failed to generate designed icon:", err);
      onShowStatus?.({
        text: typeof err === "string" ? err : "Could not prepare the design. Try again.",
        type: "error",
      });
    } finally {
      setIsGenerating(false);
    }
  }, [buildCurrentDesignOptions, buildCurrentDocumentState, onSelectDesignedIcon, onShowStatus]);

  const deriveDesignDisplayName = useCallback(() => {
    if (badgeText.trim()) return `Folder "${badgeText.trim().slice(0, 18)}"`;
    if (selectedEmoji) return `Custom ${selectedEmoji} Folder`;
    if (customCoverPath || coverDataUrl) return "Covered Studio Folder";
    if (selectedVectorId) return `Studio ${selectedVectorId} Folder`;
    return "Custom Studio Folder";
  }, [badgeText, selectedEmoji, customCoverPath, coverDataUrl, selectedVectorId]);

  const handleSaveDesignToLibrary = useCallback(async () => {
    setIsSavingLibrary(true);
    try {
      const options = await buildCurrentDesignOptions();
      const designJson = JSON.stringify(buildCurrentDocumentState());
      const baseLabel = deriveDesignDisplayName();
      const label = editingLibraryIcon
        ? `${editingLibraryIcon.name} (Copy)`
        : baseLabel;
      const outcome = await librarySaveDesignedIcon(label, options, null, designJson);
      setEditingLibraryIcon({
        id: outcome.icon.id,
        name: outcome.icon.display_name,
      });
      onSavedToLibrary?.(
        outcome.icon.file_path,
        outcome.icon.preview_data_url || "",
        {
          designJson: outcome.icon.design_json || designJson,
          sourceIconId: outcome.icon.id,
        }
      );
      onShowStatus?.({
        text: t('Saved "{name}" to My Icons (editable design preserved).', {
          name: outcome.icon.display_name,
        }),
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus?.({
        text: typeof err === "string" ? err : t("Failed saving design to My Icons."),
        type: "error",
      });
    } finally {
      setIsSavingLibrary(false);
    }
  }, [
    buildCurrentDesignOptions,
    buildCurrentDocumentState,
    deriveDesignDisplayName,
    editingLibraryIcon,
    onSavedToLibrary,
    onShowStatus,
    t,
  ]);

  const handleUpdateSavedDesign = useCallback(async () => {
    if (!editingLibraryIcon) return;
    setIsUpdatingLibrary(true);
    try {
      const options = await buildCurrentDesignOptions();
      const designJson = JSON.stringify(buildCurrentDocumentState());
      const outcome = await libraryUpdateDesignedIcon(
        editingLibraryIcon.id,
        editingLibraryIcon.name,
        options,
        designJson
      );
      setEditingLibraryIcon({
        id: outcome.icon.id,
        name: outcome.icon.display_name,
      });
      onSavedToLibrary?.(
        outcome.icon.file_path,
        outcome.icon.preview_data_url || "",
        {
          designJson: outcome.icon.design_json || designJson,
          sourceIconId: outcome.icon.id,
        }
      );
      onShowStatus?.({
        text: t(
          'Updated saved icon "{name}". Existing folders keep their current look until reapplied.',
          {
            name: outcome.icon.display_name,
          }
        ),
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus?.({
        text: typeof err === "string" ? err : t("Failed updating saved design."),
        type: "error",
      });
    } finally {
      setIsUpdatingLibrary(false);
    }
  }, [
    editingLibraryIcon,
    buildCurrentDesignOptions,
    buildCurrentDocumentState,
    onSavedToLibrary,
    onShowStatus,
    t,
  ]);

  useEffect(() => {
    setResolvedStickerUrl(null);
  }, [selectedStickerUrl]);

  const reportImageError = useCallback((target: "cover" | "sticker", err: unknown) => {
    const fallbackMsg =
      target === "cover"
        ? tRef.current("Failed to load cover image.")
        : tRef.current("Failed to load custom sticker image.");
    const errMsg =
      typeof err === "string" && err.trim()
        ? err
        : err instanceof Error && err.message
          ? err.message
          : fallbackMsg;
    onShowStatusRef.current?.({ text: errMsg, type: "error" });
  }, []);

  const attachImageFromPath = useCallback(
    async (target: "cover" | "sticker", selectedPath: string) => {
      try {
        const dataUrl = await getIconPreviewDataUrl(selectedPath);
        if (target === "cover") {
          setCustomCoverPath(selectedPath);
          setCoverDataUrl(dataUrl);
          setShowCover(true);
          setActiveSubTab("cover");

          const img = new Image();
          img.onload = () => {
            setCoverNaturalSize({
              width: img.naturalWidth || 216,
              height: img.naturalHeight || 140,
            });
          };
          img.src = dataUrl;
        } else {
          setCustomStickerPath(selectedPath);
          setCustomStickerDataUrl(dataUrl);
          setSelectedEmoji(null);
          setSelectedVectorId(null);
          setShowSticker(true);
          setActiveSubTab("sticker");
        }
      } catch (e: unknown) {
        console.error(`Failed to load ${target} preview:`, e);
        reportImageError(target, e);
      }
    },
    [reportImageError]
  );

  const pickImageAndAttach = useCallback(
    async (target: "cover" | "sticker") => {
      try {
        const selected = await selectImageDialog();
        if (selected) {
          await attachImageFromPath(target, selected);
        }
      } catch (e: unknown) {
        console.error(`Failed to select ${target} image:`, e);
        reportImageError(target, e);
      }
    },
    [attachImageFromPath, reportImageError]
  );

  useEffect(() => {
    if (!droppedImagePath?.path) return;
    if (handledDropNonceRef.current === droppedImagePath.nonce) return;
    handledDropNonceRef.current = droppedImagePath.nonce;
    const target = activeSubTabRef.current === "sticker" ? "sticker" : "cover";
    void attachImageFromPath(target, droppedImagePath.path);
    onConsumeDroppedImageRef.current?.();
  }, [droppedImagePath, attachImageFromPath]);

  const handleUploadCover = () => {
    void pickImageAndAttach("cover");
  };

  const handleUploadCustomSticker = () => {
    void pickImageAndAttach("sticker");
  };

  const handleClearCover = () => {
    setCustomCoverPath(null);
    setCoverDataUrl(null);
    setCoverScale(1.0);
    setCoverOffsetX(0);
    setCoverOffsetY(0);
    setCoverFitMode("cover");
  };

  const handleClearSticker = () => {
    setSelectedStickerUrl(null);
    setResolvedStickerUrl(null);
    setSelectedEmoji(null);
    setSelectedVectorId(null);
    setCustomStickerPath(null);
    setCustomStickerDataUrl(null);
    setStickerOffsetX(0);
    setStickerOffsetY(10);
  };

  const handleResetColor = () => {
    setFolderHue(44);
    setFolderSat(1.0);
    setFolderLit(0.73);
  };

  const handleCycleCoverFitMode = () => {
    if (coverFitMode === "cover") {
      setCoverFitMode("contain");
    } else if (coverFitMode === "contain") {
      setCoverFitMode("custom");
    } else {
      setCoverFitMode("cover");
      setCoverScale(1.0);
      setCoverOffsetX(0);
      setCoverOffsetY(0);
    }
  };

  const handlePointerDown = (
    e: React.PointerEvent,
    target: "cover" | "sticker" | "text",
    type: "move" | "nw" | "ne" | "se" | "sw"
  ) => {
    e.stopPropagation();
    e.preventDefault();
    (e.target as HTMLElement).setPointerCapture(e.pointerId);

    const initOffsetX =
      target === "cover" ? coverOffsetX : target === "sticker" ? stickerOffsetX : badgeOffsetX;
    const initOffsetY =
      target === "cover" ? coverOffsetY : target === "sticker" ? stickerOffsetY : badgeOffsetY;
    const initScale =
      target === "cover" ? coverScale : target === "sticker" ? stickerScale : badgeScale;

    setDragState({
      target,
      type,
      startX: e.clientX,
      startY: e.clientY,
      initOffsetX,
      initOffsetY,
      initScale,
    });
  };

  const handlePointerMove = (e: React.PointerEvent) => {
    if (!dragState || !svgCanvasRef.current) return;
    e.preventDefault();

    const rect = svgCanvasRef.current.getBoundingClientRect();
    const scaleRatio = 256 / (rect.width || 256);
    const deltaX = (e.clientX - dragState.startX) * scaleRatio;
    const deltaY = (e.clientY - dragState.startY) * scaleRatio;

    if (dragState.type === "move") {
      if (dragState.target === "cover") {
        setCoverOffsetX(Math.round(dragState.initOffsetX + deltaX));
        setCoverOffsetY(Math.round(dragState.initOffsetY + deltaY));
      } else if (dragState.target === "sticker") {
        setStickerOffsetX(Math.round(dragState.initOffsetX + deltaX));
        setStickerOffsetY(Math.round(dragState.initOffsetY + deltaY));
      } else {
        setBadgeOffsetX(Math.round(dragState.initOffsetX + deltaX));
        setBadgeOffsetY(Math.round(dragState.initOffsetY + deltaY));
      }
    } else {
      const sign = dragState.type === "se" || dragState.type === "ne" ? 1 : -1;
      const dist =
        (deltaX * sign + deltaY * (dragState.type === "se" || dragState.type === "sw" ? 1 : -1)) / 2;
      const scaleMultiplier = Math.max(0.15, 1 + dist / 80);

      if (dragState.target === "cover") {
        setCoverScale(Number((dragState.initScale * scaleMultiplier).toFixed(2)));
        if (coverFitMode !== "custom") {
          setCoverFitMode("custom");
        }
      } else if (dragState.target === "sticker") {
        setStickerScale(
          Number(Math.min(0.9, Math.max(0.15, dragState.initScale * scaleMultiplier)).toFixed(2))
        );
      } else {
        setBadgeScale(Math.round(Math.min(92, Math.max(12, dragState.initScale * scaleMultiplier))));
      }
    }
  };

  const handlePointerUp = (e: React.PointerEvent) => {
    if (dragState) {
      try {
        (e.target as HTMLElement).releasePointerCapture(e.pointerId);
      } catch {
        // Ignore if pointer capture already lost
      }
      setDragState(null);
    }
  };

  const handleCanvasKeyDown = (e: React.KeyboardEvent) => {
    const activeLayer =
      activeSubTab === "cover" || activeSubTab === "sticker" || activeSubTab === "text"
        ? activeSubTab
        : badgeText.trim()
        ? "text"
        : coverDataUrl
        ? "cover"
        : "sticker";
    const step = e.shiftKey ? 10 : 2;
    let dx = 0;
    let dy = 0;
    if (e.key === "ArrowLeft") dx = -step;
    else if (e.key === "ArrowRight") dx = step;
    else if (e.key === "ArrowUp") dy = -step;
    else if (e.key === "ArrowDown") dy = step;

    if (dx !== 0 || dy !== 0) {
      e.preventDefault();
      if (activeLayer === "cover") {
        setCoverOffsetX((v) => Math.max(-120, Math.min(120, v + dx)));
        setCoverOffsetY((v) => Math.max(-100, Math.min(100, v + dy)));
      } else if (activeLayer === "sticker") {
        setStickerOffsetX((v) => Math.max(-100, Math.min(100, v + dx)));
        setStickerOffsetY((v) => Math.max(-100, Math.min(100, v + dy)));
      } else {
        setBadgeOffsetX((v) => Math.max(-110, Math.min(110, v + dx)));
        setBadgeOffsetY((v) => Math.max(-90, Math.min(90, v + dy)));
      }
      return;
    }

    if (e.key === "+" || e.key === "=" || e.key === "-") {
      e.preventDefault();
      const sign = e.key === "-" ? -1 : 1;
      if (activeLayer === "cover") {
        setCoverFitMode("custom");
        setCoverScale((s) => Number(Math.max(0.25, Math.min(2.5, s + sign * 0.05)).toFixed(2)));
      } else if (activeLayer === "sticker") {
        setStickerScale((s) => Number(Math.max(0.15, Math.min(1.0, s + sign * 0.03)).toFixed(2)));
      } else {
        setBadgeScale((s) => Math.max(12, Math.min(84, s + sign * 2)));
      }
      return;
    }

    if (e.key.toLowerCase() === "r") {
      e.preventDefault();
      if (activeLayer === "cover") {
        setCoverOffsetX(0);
        setCoverOffsetY(0);
        setCoverScale(1.0);
      } else if (activeLayer === "sticker") {
        setStickerOffsetX(0);
        setStickerOffsetY(10);
      } else {
        setBadgeOffsetX(0);
        setBadgeOffsetY(0);
      }
    }
  };

  const filteredEmojiCategories = useMemo(() => {
    if (!stickerSearch.trim()) {
      if (stickerCategory === "all" || stickerCategory === "unicode") {
        return EMOJI_CATEGORIES;
      }
      return EMOJI_CATEGORIES.filter((c) => c.id === stickerCategory);
    }
    const q = stickerSearch.toLowerCase().trim();
    return EMOJI_CATEGORIES.map((cat) => ({
      ...cat,
      emojis: cat.emojis.filter(
        (emoji) =>
          emoji.includes(q) ||
          (EMOJI_KEYWORDS[emoji] || "").includes(q) ||
          cat.name.toLowerCase().includes(q) ||
          cat.id.includes(q)
      ),
    })).filter((cat) => cat.emojis.length > 0);
  }, [stickerCategory, stickerSearch]);

  const filteredVectorStickers = useMemo(() => {
    if (!stickerSearch.trim()) return BUILTIN_VECTOR_STICKERS;
    const q = stickerSearch.toLowerCase().trim();
    return BUILTIN_VECTOR_STICKERS.filter((s) => s.name.toLowerCase().includes(q));
  }, [stickerSearch]);

  const filteredFonts = useMemo(() => {
    const q = fontSearch.trim().toLowerCase();
    const list = ["", ...systemFonts];
    if (!q) return list.slice(0, 80);
    return list.filter((f) => (f || t("System default")).toLowerCase().includes(q)).slice(0, 80);
  }, [systemFonts, fontSearch, t]);

  const hasCover = Boolean(coverDataUrl);
  const hasSticker = Boolean(
    selectedStickerUrl ||
      selectedEmoji ||
      customStickerDataUrl ||
      customStickerPath ||
      selectedVectorId
  );
  const hasTextBadge = badgeText.trim().length > 0;

  return (
    <div className="flex flex-col h-full overflow-hidden gap-3 select-none @container">
      {/* Hidden offscreen container used to rasterize SVG stickers */}
      <div
        ref={hiddenSvgContainerRef}
        style={{ position: "absolute", left: -9999, top: -9999, width: 256, height: 256 }}
        aria-hidden="true"
      >
        {ActiveVectorIcon && (
          <ActiveVectorIcon
            width={256}
            height={256}
            stroke={stickerTintHex || "#FFFFFF"}
            strokeWidth={1.8}
            fill="none"
          />
        )}
      </div>

      {/* Top SubTabs: Color, Sticker, Cover Photo, Text, Templates */}
      <div
        role="tablist"
        aria-label={t("Designer tools")}
        className="flex flex-wrap items-center gap-1.5 px-3 py-2 bg-zinc-100/80 dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 rounded-2xl shrink-0"
      >
        <button
          type="button"
          role="tab"
          aria-selected={activeSubTab === "color"}
          onClick={() => setActiveSubTab("color")}
          className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-semibold cursor-pointer transition-all ${
            activeSubTab === "color"
              ? "bg-blue-600 text-white shadow-xs"
              : "bg-white dark:bg-zinc-800 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-200/70 dark:hover:bg-zinc-700"
          }`}
        >
          <Palette className="w-3.5 h-3.5" />
          <span>{t("Color")}</span>
        </button>

        <div
          className={`inline-flex items-center rounded-xl transition-all ${
            activeSubTab === "sticker"
              ? "bg-blue-600 text-white shadow-xs"
              : "bg-white dark:bg-zinc-800 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-200/70 dark:hover:bg-zinc-700"
          }`}
        >
          <button
            type="button"
            role="tab"
            aria-selected={activeSubTab === "sticker"}
            onClick={() => setActiveSubTab("sticker")}
            className={`flex items-center gap-1.5 py-1.5 pl-3 text-xs font-semibold cursor-pointer ${
              hasSticker ? "pr-1.5" : "pr-3"
            }`}
          >
            <Smile className="w-3.5 h-3.5" />
            <span>{t("Sticker")}</span>
            {hasSticker && (
              <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 inline-block" />
            )}
          </button>
          {hasSticker && (
            <button
              type="button"
              onClick={handleClearSticker}
              title={t("Remove sticker")}
              aria-label={t("Remove sticker")}
              className="mr-1.5 p-0.5 hover:bg-black/20 rounded transition-colors cursor-pointer"
            >
              <X className="w-3 h-3" />
            </button>
          )}
        </div>

        <div
          className={`inline-flex items-center rounded-xl transition-all ${
            activeSubTab === "cover"
              ? "bg-blue-600 text-white shadow-xs"
              : "bg-white dark:bg-zinc-800 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-200/70 dark:hover:bg-zinc-700"
          }`}
        >
          <button
            type="button"
            role="tab"
            aria-selected={activeSubTab === "cover"}
            onClick={() => setActiveSubTab("cover")}
            className={`flex items-center gap-1.5 py-1.5 pl-3 text-xs font-semibold cursor-pointer ${
              hasCover ? "pr-1.5" : "pr-3"
            }`}
          >
            <ImageIcon className="w-3.5 h-3.5" />
            <span>{t("Cover Photo")}</span>
            {hasCover && (
              <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 inline-block" />
            )}
          </button>
          {hasCover && (
            <button
              type="button"
              onClick={handleClearCover}
              title={t("Remove cover")}
              aria-label={t("Remove cover")}
              className="mr-1.5 p-0.5 hover:bg-black/20 rounded transition-colors cursor-pointer"
            >
              <X className="w-3 h-3" />
            </button>
          )}
        </div>

        <div
          className={`inline-flex items-center rounded-xl transition-all ${
            activeSubTab === "text"
              ? "bg-blue-600 text-white shadow-xs"
              : "bg-white dark:bg-zinc-800 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-200/70 dark:hover:bg-zinc-700"
          }`}
        >
          <button
            type="button"
            role="tab"
            aria-selected={activeSubTab === "text"}
            onClick={() => setActiveSubTab("text")}
            className={`flex items-center gap-1.5 py-1.5 pl-3 text-xs font-semibold cursor-pointer ${
              hasTextBadge ? "pr-1.5" : "pr-3"
            }`}
          >
            <Type className="w-3.5 h-3.5" />
            <span>{t("Text")}</span>
            {hasTextBadge && (
              <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 inline-block" />
            )}
          </button>
          {hasTextBadge && (
            <button
              type="button"
              onClick={() => {
                setBadgeText("");
                setBadgeOffsetX(0);
                setBadgeOffsetY(0);
              }}
              title={t("Remove text")}
              aria-label={t("Remove text")}
              className="mr-1.5 p-0.5 hover:bg-black/20 rounded transition-colors cursor-pointer"
            >
              <X className="w-3 h-3" />
            </button>
          )}
        </div>

        <button
          type="button"
          role="tab"
          aria-selected={activeSubTab === "presets"}
          onClick={() => setActiveSubTab("presets")}
          className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-semibold cursor-pointer transition-all ${
            activeSubTab === "presets"
              ? "bg-blue-600 text-white shadow-xs"
              : "bg-white dark:bg-zinc-800 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-200/70 dark:hover:bg-zinc-700"
          }`}
        >
          <Bookmark className="w-3.5 h-3.5" />
          <span>{t("Templates")}</span>
        </button>
      </div>

      {/* Main Studio Body: Canvas on Left, Controls on Right */}
      {isFlattenedFallback && (
        <div
          role="status"
          className="px-3 py-2 rounded-xl border border-amber-300/80 dark:border-amber-800/80 bg-amber-50 dark:bg-amber-950/40 text-amber-900 dark:text-amber-200 text-xs flex items-center justify-between gap-2 shrink-0"
        >
          <div className="flex items-center gap-2 min-w-0">
            <AlertTriangle className="w-4 h-4 text-amber-600 dark:text-amber-400 shrink-0" />
            <span>
              {t(
                "Flattened-image fallback: original layer metadata was not saved with this icon. You can still resize, add overlays, or save it as a new design."
              )}
            </span>
          </div>
          <button
            type="button"
            onClick={() => setIsFlattenedFallback(false)}
            title={t("Dismiss notice")}
            aria-label={t("Dismiss notice")}
            className="p-0.5 rounded hover:bg-amber-200/50 dark:hover:bg-amber-800/40 cursor-pointer shrink-0"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      )}

      <div
        ref={dropZoneRef}
        className="flex-1 flex flex-col @xl:flex-row gap-3.5 overflow-y-auto @xl:overflow-hidden min-h-0"
      >
        <DesignerCanvas
          svgCanvasRef={svgCanvasRef}
          activeSubTab={activeSubTab}
          showBase={showBase}
          showCover={showCover}
          showSticker={showSticker}
          showText={showText}
          hasCover={hasCover}
          hasSticker={hasSticker}
          hasTextBadge={hasTextBadge}
          folderBaseImage={folderBaseImage}
          folderBaseFilter={folderBaseFilter}
          coverDataUrl={coverDataUrl}
          coverFitMode={coverFitMode}
          coverGeometry={coverGeometry}
          stickerGeometry={stickerGeometry}
          stickerOpacity={stickerOpacity}
          resolvedStickerUrl={resolvedStickerUrl}
          selectedStickerUrl={selectedStickerUrl}
          selectedEmoji={selectedEmoji}
          customStickerDataUrl={customStickerDataUrl}
          ActiveVectorIcon={ActiveVectorIcon}
          stickerTintHex={stickerTintHex}
          badgeText={badgeText}
          badgeFont={badgeFont}
          badgeBold={badgeBold}
          badgeItalic={badgeItalic}
          badgeColor={badgeColor}
          badgeScale={badgeScale}
          badgeOffsetX={badgeOffsetX}
          badgeOffsetY={badgeOffsetY}
          isGenerating={isGenerating}
          isSavingLibrary={isSavingLibrary}
          isUpdatingLibrary={isUpdatingLibrary}
          isEditingSavedDesign={Boolean(editingLibraryIcon)}
          stagedSuccess={stagedSuccess}
          onSelectSubTab={setActiveSubTab}
          onToggleShowBase={() => setShowBase((v) => !v)}
          onToggleShowCover={() => setShowCover((v) => !v)}
          onToggleShowSticker={() => setShowSticker((v) => !v)}
          onToggleShowText={() => setShowText((v) => !v)}
          onCanvasKeyDown={handleCanvasKeyDown}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onCycleCoverFitMode={handleCycleCoverFitMode}
          onClearCover={handleClearCover}
          onResetStickerPosition={() => {
            setStickerOffsetX(0);
            setStickerOffsetY(10);
          }}
          onClearSticker={handleClearSticker}
          onGenerateAndStage={handleGenerateAndStage}
          onSaveDesignToLibrary={handleSaveDesignToLibrary}
          onUpdateSavedDesign={handleUpdateSavedDesign}
        />

        {/* Right Column: Dynamic Tool Panel Based on Active SubTab */}
        <div className="flex-1 min-w-0 @xl:overflow-y-auto p-4 rounded-2xl border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900/60 shadow-xs">
          {activeSubTab === "color" && (
            <ColorLayerControls
              folderHue={folderHue}
              folderSat={folderSat}
              folderLit={folderLit}
              onSelectPreset={(hue, sat, lit) => {
                setFolderHue(hue);
                setFolderSat(sat);
                setFolderLit(lit);
              }}
              onChangeHue={setFolderHue}
              onChangeSat={setFolderSat}
              onChangeLit={setFolderLit}
              onResetColor={handleResetColor}
            />
          )}

          {activeSubTab === "cover" && (
            <CoverLayerControls
              hasCover={hasCover}
              isDraggingImage={isDraggingImage}
              coverFitMode={coverFitMode}
              coverScale={coverScale}
              coverOffsetX={coverOffsetX}
              coverOffsetY={coverOffsetY}
              onUploadCover={handleUploadCover}
              onClearCover={handleClearCover}
              onChangeCoverFitMode={setCoverFitMode}
              onChangeCoverScale={(scale) => {
                setCoverScale(scale);
                setCoverFitMode("custom");
              }}
              onChangeCoverOffsetX={setCoverOffsetX}
              onChangeCoverOffsetY={setCoverOffsetY}
              onResetTransform={() => {
                setCoverScale(1.0);
                setCoverOffsetX(0);
                setCoverOffsetY(0);
                setCoverFitMode("cover");
              }}
            />
          )}

          {activeSubTab === "sticker" && (
            <StickerPicker
              stickerCategory={stickerCategory}
              stickerSearch={stickerSearch}
              selectedEmoji={selectedEmoji}
              selectedVectorId={selectedVectorId}
              hasSticker={hasSticker}
              stickerScale={stickerScale}
              stickerOpacity={stickerOpacity}
              stickerTintHex={stickerTintHex}
              filteredEmojiCategories={filteredEmojiCategories}
              filteredVectorStickers={filteredVectorStickers}
              onChangeCategory={setStickerCategory}
              onChangeSearch={setStickerSearch}
              onUploadCustomSticker={handleUploadCustomSticker}
              onSelectEmoji={(emoji) => {
                setSelectedEmoji(emoji);
                setSelectedStickerUrl(null);
                setSelectedVectorId(null);
                setCustomStickerPath(null);
                setCustomStickerDataUrl(null);
              }}
              onSelectVectorId={(id) => {
                setSelectedVectorId(id);
                setSelectedEmoji(null);
                setSelectedStickerUrl(null);
                setCustomStickerPath(null);
                setCustomStickerDataUrl(null);
              }}
              onChangeScale={setStickerScale}
              onChangeOpacity={setStickerOpacity}
              onApplyPositionPreset={(x, y) => {
                setStickerOffsetX(x);
                setStickerOffsetY(y);
              }}
              onChangeTintHex={setStickerTintHex}
            />
          )}

          {activeSubTab === "text" && (
            <TextBadgeControls
              hasTextBadge={hasTextBadge}
              badgeText={badgeText}
              badgeFont={badgeFont}
              badgeBold={badgeBold}
              badgeItalic={badgeItalic}
              badgeColor={badgeColor}
              badgeScale={badgeScale}
              badgeOffsetX={badgeOffsetX}
              badgeOffsetY={badgeOffsetY}
              fontSearch={fontSearch}
              fontsUnavailable={fontsUnavailable}
              filteredFonts={filteredFonts}
              onClearText={() => {
                setBadgeText("");
                setBadgeOffsetX(0);
                setBadgeOffsetY(0);
              }}
              onChangeText={setBadgeText}
              onToggleBold={() => setBadgeBold((v) => !v)}
              onToggleItalic={() => setBadgeItalic((v) => !v)}
              onChangeScale={setBadgeScale}
              onChangeColor={setBadgeColor}
              onChangeOffsetX={setBadgeOffsetX}
              onChangeOffsetY={setBadgeOffsetY}
              onChangeFontSearch={setFontSearch}
              onSelectFont={setBadgeFont}
            />
          )}

          {activeSubTab === "presets" && (
            <DesignerTemplates
              presetNameInput={presetNameInput}
              customPresets={customPresets}
              onChangePresetNameInput={setPresetNameInput}
              onSavePreset={() => {
                const newItem: DesignPresetItem = {
                  id: `custom-${Date.now()}`,
                  name: presetNameInput.trim(),
                  doc: buildCurrentDocumentState(),
                };
                const next = [newItem, ...customPresets];
                setCustomPresets(next);
                saveCustomDesignPresets(next);
                setPresetNameInput("");
                onShowStatus?.({
                  text: t('Saved preset "{name}".', { name: newItem.name }),
                  type: "success",
                });
              }}
              onApplyPreset={(preset) => {
                applyDocumentState(preset.doc);
                onShowStatus?.({
                  text: t('Loaded design preset "{name}".', { name: preset.name }),
                  type: "info",
                });
              }}
              onDeleteCustomPreset={(presetId) => {
                const next = customPresets.filter((p) => p.id !== presetId);
                setCustomPresets(next);
                saveCustomDesignPresets(next);
              }}
            />
          )}
        </div>
      </div>
    </div>
  );
};
