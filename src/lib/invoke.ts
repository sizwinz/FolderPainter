import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  CatalogResponse,
  CollectionsResponse,
  ConvertedIconResult,
  FolderIconPreview,
  GeneratedIconResult,
  PresetColor,
  UndoEntry,
  UndoStateInfo,
} from "./types";

export function takeFolderLaunch(): Promise<string | null> {
  return invoke("take_folder_launch");
}

export function getFolderMenuVisibility(): Promise<boolean | null> {
  return invoke("get_folder_menu_visibility");
}

export function setFolderMenuVisibility(visible: boolean): Promise<boolean | null> {
  return invoke("set_folder_menu_visibility", { visible });
}

export async function selectFolderDialog(title = "Select Folder to Customize"): Promise<string | null> {
  const selected = await open({
    directory: true,
    multiple: false,
    title,
  });
  if (typeof selected === "string") {
    return selected;
  }
  return null;
}

export async function selectImageDialog(
  title = "Select Image to Convert into Icon",
  imageFilter = "Supported Images",
): Promise<string | null> {
  const selected = await open({
    directory: false,
    multiple: false,
    title,
    filters: [
      {
        name: imageFilter,
        extensions: ["png", "jpg", "jpeg", "bmp", "webp", "ico"],
      },
    ],
  });
  if (typeof selected === "string") {
    return selected;
  }
  return null;
}

export async function listPresetColors(): Promise<PresetColor[]> {
  return await invoke<PresetColor[]>("list_preset_colors");
}

export async function getDefaultFolderPreview(): Promise<string> {
  return await invoke<string>("get_default_folder_preview");
}

export async function generateColorIcon(
  hue: number,
  saturation: number,
  lightness: number
): Promise<GeneratedIconResult> {
  return await invoke<GeneratedIconResult>("generate_color_icon", {
    hue,
    saturation,
    lightness,
  });
}

export function saveDesignedIcon(pngDataUrl: string): Promise<string> {
  return invoke<string>("save_designed_icon", { pngDataUrl });
}

export function listSystemFonts(): Promise<string[]> {
  return invoke<string[]>("list_system_fonts");
}

export function loadStickerImage(url: string): Promise<string> {
  return invoke<string>("load_sticker_image", { url });
}

export async function convertImageToIcon(imagePath: string): Promise<ConvertedIconResult> {
  return await invoke<ConvertedIconResult>("convert_image_to_icon", {
    imagePath,
  });
}

export async function getIconPreviewDataUrl(iconPath: string): Promise<string> {
  return await invoke<string>("get_icon_preview_data_url", {
    iconPath,
  });
}

export async function fetchCollections(): Promise<CollectionsResponse> {
  return await invoke<CollectionsResponse>("fetch_collections");
}

export async function fetchIcons(
  offset: number,
  limit: number,
  query?: string
): Promise<CatalogResponse> {
  return await invoke<CatalogResponse>("fetch_icons", {
    offset,
    limit,
    query: query || null,
  });
}

export async function fetchStickers(
  offset: number,
  limit: number,
): Promise<CatalogResponse> {
  return await invoke<CatalogResponse>("fetch_stickers", { offset, limit });
}

export async function downloadAndConvertIcon(url: string): Promise<string> {
  return await invoke<string>("download_and_convert_icon", {
    url,
  });
}

export async function clearIconCache(): Promise<void> {
  await invoke("clear_icon_cache");
}

export async function repairIconCache(folderPath?: string) {
  return await invoke<"refresh_requested" | "folder_verified" | "no_custom_icon">("repair_icon_cache", { folderPath });
}

export async function applyIcon(
  folderPath: string,
  iconPath: string,
  recursive?: boolean
): Promise<number> {
  return await invoke<number>("apply_icon_tracked", {
    folderPath,
    iconPath,
    recursive: recursive ?? false,
  });
}

export async function restoreIcon(
  folderPath: string,
  recursive?: boolean
): Promise<number> {
  return await invoke<number>("restore_icon_tracked", {
    folderPath,
    recursive: recursive ?? false,
  });
}

export async function getCurrentIcon(
  folderPath: string
): Promise<string | null> {
  return await invoke<string | null>("get_current_icon", {
    folderPath,
  });
}

export async function getFolderCurrentIconPreview(
  folderPath: string
): Promise<FolderIconPreview> {
  return await invoke<FolderIconPreview>("get_folder_current_icon_preview", {
    folderPath,
  });
}

export async function undoLast(): Promise<UndoEntry | null> {
  return await invoke<UndoEntry | null>("undo_last");
}

export async function undoSpecific(entryId: string): Promise<UndoEntry | null> {
  return await invoke<UndoEntry | null>("undo_specific", {
    entryId,
  });
}

export async function redoLast(): Promise<UndoEntry | null> {
  return await invoke<UndoEntry | null>("redo_last");
}

export async function getUndoState(): Promise<UndoStateInfo> {
  return await invoke<UndoStateInfo>("get_undo_state");
}

export async function setWindowTheme(theme: "dark" | "light"): Promise<void> {
  try {
    await invoke("set_window_theme", { theme });
  } catch (err) {
    console.warn("Failed to set window theme:", err);
  }
}
