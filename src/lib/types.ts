export interface PresetColor {
  name: string;
  hex: string;
  hue: number;
  saturation: number;
  lightness: number;
}

export interface GeneratedIconResult {
  icon_path: string;
  preview_data_url: string;
}

export interface ConvertedIconResult {
  icon_path: string;
  preview_data_url: string;
}

export interface FolderIconPreview {
  has_custom_icon: boolean;
  icon_path: string | null;
  preview_data_url: string;
}

export interface UndoEntry {
  id?: string;
  folder_path: string;
  folder_name?: string;
  previous_icon: string | null;
  new_icon: string | null;
  action_type?: string;
  recursive?: boolean;
  timestamp?: number;
  preview_data_url?: string | null;
}

export interface UndoStateInfo {
  can_undo: boolean;
  can_redo: boolean;
  undo_count: number;
  redo_count: number;
  last_undo?: UndoEntry | null;
  last_redo?: UndoEntry | null;
  undo_stack?: UndoEntry[];
  redo_stack?: UndoEntry[];
}

export interface CollectionAuthor {
  name: string;
  url?: string;
}

export interface CollectionItem {
  id: string;
  title: string;
  author?: CollectionAuthor;
}

export interface CollectionsResponse {
  total: number;
  collections: CollectionItem[];
}

export interface IconAsset {
  size: number;
  url: string;
}

export interface IconItem {
  id: string;
  name: string;
  collectionId: string;
  library?: string;
  tags?: string[];
  assets: IconAsset[];
}

export interface CatalogResponse {
  offset: number;
  limit: number;
  total: number;
  collections?: CollectionItem[];
  items: IconItem[];
}

export type MainTabType = "library" | "presets" | "designer" | "import_image";
export type TabType = MainTabType;
