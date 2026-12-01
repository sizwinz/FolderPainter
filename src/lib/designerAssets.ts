import type React from "react";
import {
  Code, Terminal, Database, Server, Cpu, Cloud, Bug, GitBranch, FileText, Briefcase,
  Archive, Calendar, BarChart3, Tag, Inbox, Camera, Music, Palette, Video, Paintbrush,
  Gamepad2, Sparkles, Lock, Shield, Key, Settings, Star, Heart, CheckCircle2, AlertTriangle,
} from "lucide-react";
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

interface VectorStickerItem {
  id: string;
  name: string;
  category: keyof typeof BADGE_CATEGORIES;
  icon: React.ElementType;
}

export const BADGE_CATEGORIES = {
  development: "Development",
  work: "Files & Work",
  media: "Media & Creativity",
  security: "Security & Settings",
  indicators: "Status & Favorites",
} as const;

export const BADGES: VectorStickerItem[] = [
  { id: "code", name: "Code", category: "development", icon: Code },
  { id: "terminal", name: "Terminal", category: "development", icon: Terminal },
  { id: "database", name: "Database", category: "development", icon: Database },
  { id: "server", name: "Server", category: "development", icon: Server },
  { id: "cpu", name: "CPU", category: "development", icon: Cpu },
  { id: "cloud", name: "Cloud", category: "development", icon: Cloud },
  { id: "git", name: "Git Branch", category: "development", icon: GitBranch },
  { id: "bug", name: "Bug", category: "development", icon: Bug },
  { id: "file", name: "Document", category: "work", icon: FileText },
  { id: "briefcase", name: "Briefcase", category: "work", icon: Briefcase },
  { id: "archive", name: "Archive", category: "work", icon: Archive },
  { id: "calendar", name: "Calendar", category: "work", icon: Calendar },
  { id: "chart", name: "Analytics", category: "work", icon: BarChart3 },
  { id: "tag", name: "Tag", category: "work", icon: Tag },
  { id: "inbox", name: "Inbox", category: "work", icon: Inbox },
  { id: "camera", name: "Camera", category: "media", icon: Camera },
  { id: "music", name: "Music", category: "media", icon: Music },
  { id: "palette", name: "Palette", category: "media", icon: Palette },
  { id: "video", name: "Video", category: "media", icon: Video },
  { id: "brush", name: "Paintbrush", category: "media", icon: Paintbrush },
  { id: "gamepad", name: "Gaming", category: "media", icon: Gamepad2 },
  { id: "sparkles", name: "Sparkles", category: "indicators", icon: Sparkles },
  { id: "lock", name: "Lock", category: "security", icon: Lock },
  { id: "shield", name: "Shield", category: "security", icon: Shield },
  { id: "key", name: "Key", category: "security", icon: Key },
  { id: "settings", name: "Settings", category: "security", icon: Settings },
  { id: "star", name: "Star", category: "indicators", icon: Star },
  { id: "heart", name: "Heart", category: "indicators", icon: Heart },
  { id: "check", name: "Approved", category: "indicators", icon: CheckCircle2 },
  { id: "warning", name: "Warning", category: "indicators", icon: AlertTriangle },
];

export const FOLDER_COLORS = [
  { name: "Default", hex: "#FFDA73", hue: 44, sat: 1.0, lit: 0.73 },
  { name: "Sky Blue", hex: "#0288D1", hue: 201, sat: 0.98, lit: 0.41 },
  { name: "Navy Blue", hex: "#1565C0", hue: 212, sat: 0.8, lit: 0.42 },
  { name: "Emerald", hex: "#2E7D32", hue: 123, sat: 0.46, lit: 0.34 },
  { name: "Lime Green", hex: "#7CB342", hue: 88, sat: 0.5, lit: 0.48 },
  { name: "Ruby Red", hex: "#C62828", hue: 0, sat: 0.66, lit: 0.47 },
  { name: "Crimson", hex: "#AD1457", hue: 334, sat: 0.86, lit: 0.38 },
  { name: "Purple", hex: "#6A1B9A", hue: 277, sat: 0.7, lit: 0.36 },
  { name: "Amber", hex: "#EF6C00", hue: 27, sat: 1.0, lit: 0.47 },
  { name: "Graphite", hex: "#374151", hue: 217, sat: 0.19, lit: 0.27 },
  { name: "Slate", hex: "#64748B", hue: 215, sat: 0.16, lit: 0.47 },
  { name: "White/Silver", hex: "#E2E8F0", hue: 210, sat: 0.2, lit: 0.91 },
];

const PRESET_TEXTURES: Record<string, string> = {
  Default: defaultFolderPng,
  "Sky Blue": azureFolderPng,
  "Navy Blue": blueFolderPng,
  Emerald: greenFolderPng,
  "Lime Green": lemonFolderPng,
  "Ruby Red": redFolderPng,
  Crimson: pinkFolderPng,
  Purple: violetFolderPng,
  Amber: orangeFolderPng,
  Graphite: blackFolderPng,
  Slate: grayFolderPng,
  "White/Silver": whiteFolderPng,
};

export function folderTexture(folderHue: number, folderSat: number, folderLit: number) {
  const preset = FOLDER_COLORS.find(({ hue, sat, lit }) => hue === folderHue && sat === folderSat && lit === folderLit);
  const image = preset && PRESET_TEXTURES[preset.name];
  if (image) return { folderBaseImage: image, folderBaseFilter: undefined };
  if (folderHue === 14 && folderSat === 0.25 && folderLit === 0.34) {
    return { folderBaseImage: brownFolderPng, folderBaseFilter: undefined };
  }

  // Preserve the folder shading while responding to individual HSL steps.
  const hueRotate = folderHue - 44;
  const saturate = folderSat * 100;
  const brightness = folderLit / 0.73 * 100;
  const filter = 'hue-rotate(' + hueRotate + 'deg) saturate(' + saturate + '%) brightness(' + brightness + '%)';
  return { folderBaseImage: defaultFolderPng, folderBaseFilter: filter };
}
