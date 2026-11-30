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
import yellowFolderPng from "../assets/windows11_folders/yellow.png";

interface VectorStickerItem {
  id: string;
  name: string;
  icon: React.ElementType;
}

export const BADGES: VectorStickerItem[] = [
  { id: "code", name: "Code", icon: Code },
  { id: "terminal", name: "Terminal", icon: Terminal },
  { id: "database", name: "Database", icon: Database },
  { id: "server", name: "Server", icon: Server },
  { id: "cpu", name: "CPU", icon: Cpu },
  { id: "cloud", name: "Cloud", icon: Cloud },
  { id: "git", name: "Git Branch", icon: GitBranch },
  { id: "bug", name: "Bug", icon: Bug },
  { id: "file", name: "Document", icon: FileText },
  { id: "briefcase", name: "Briefcase", icon: Briefcase },
  { id: "archive", name: "Archive", icon: Archive },
  { id: "calendar", name: "Calendar", icon: Calendar },
  { id: "chart", name: "Analytics", icon: BarChart3 },
  { id: "tag", name: "Tag", icon: Tag },
  { id: "inbox", name: "Inbox", icon: Inbox },
  { id: "camera", name: "Camera", icon: Camera },
  { id: "music", name: "Music", icon: Music },
  { id: "palette", name: "Palette", icon: Palette },
  { id: "video", name: "Video", icon: Video },
  { id: "brush", name: "Paintbrush", icon: Paintbrush },
  { id: "gamepad", name: "Gaming", icon: Gamepad2 },
  { id: "sparkles", name: "Sparkles", icon: Sparkles },
  { id: "lock", name: "Lock", icon: Lock },
  { id: "shield", name: "Shield", icon: Shield },
  { id: "key", name: "Key", icon: Key },
  { id: "settings", name: "Settings", icon: Settings },
  { id: "star", name: "Star", icon: Star },
  { id: "heart", name: "Heart", icon: Heart },
  { id: "check", name: "Approved", icon: CheckCircle2 },
  { id: "warning", name: "Warning", icon: AlertTriangle },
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

export function folderTexture(folderHue: number, folderSat: number, folderLit: number) {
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

    // Custom HSL: tint the authentic Windows default folder with real-time CSS filter
    const hueRotate = Math.round(folderHue - 44);
    const saturate = Math.round((folderSat / 0.98) * 100);
    const brightness = Math.round((folderLit / 0.725) * 100);
    const filter = `hue-rotate(${hueRotate}deg) saturate(${saturate}%) brightness(${brightness}%)`;
    return { folderBaseImage: defaultFolderPng, folderBaseFilter: filter };
}
