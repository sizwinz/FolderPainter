import type React from "react";
import {
  Code, Terminal, Database, Server, Cpu, Cloud, Bug, GitBranch, FileText, Briefcase,
  Archive, Calendar, BarChart3, Tag, Inbox, Camera, Music, Palette, Video, Paintbrush,
  Gamepad2, Sparkles, Lock, Shield, Key, Settings, Star, Heart, CheckCircle2, AlertTriangle,
} from "lucide-react";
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
