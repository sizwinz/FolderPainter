import type { ElementType } from "react";
import {
  AlertTriangle,
  Archive,
  BarChart3,
  Briefcase,
  Bug,
  Calendar,
  Camera,
  CheckCircle2,
  Cloud,
  Code,
  Cpu,
  Database,
  FileText,
  Gamepad2,
  GitBranch,
  Heart,
  Inbox,
  Key,
  Lock,
  Music,
  Paintbrush,
  Palette,
  Server,
  Settings,
  Shield,
  Sparkles,
  Star,
  Tag,
  Terminal,
  Video,
} from "lucide-react";

export type DesignerSubTab = "color" | "cover" | "sticker" | "text" | "presets";

export interface VectorStickerItem {
  id: string;
  name: string;
  icon: ElementType;
}

export const BUILTIN_VECTOR_STICKERS: VectorStickerItem[] = [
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

export const PRESET_FOLDER_COLORS = [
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

export const STICKER_TINT_OPTIONS = [
  { label: "Original", value: null },
  { label: "Monochrome White", value: "#FFFFFF" },
  { label: "Graphite Dark", value: "#1F2937" },
  { label: "Gold Badge", value: "#F59E0B" },
  { label: "Accent Blue", value: "#2563EB" },
  { label: "Ruby Red", value: "#DC2626" },
];

export const EMOJI_CATEGORIES = [
  {
    id: "smileys",
    name: "Smileys & Emotion",
    emojis: [
      "😀", "😃", "😄", "😁", "😆", "😅", "🤣", "😂", "🙂", "🙃", "😉", "😊", "😇", "🥰", "😍", "🤩", "😘", "😗",
      "😚", "😋", "😛", "😜", "🤪", "😝", "🤑", "🤗", "🤭", "🤫", "🤔", "🫡", "🤐", "🤨", "😐", "😑", "😶", "🫥",
      "😏", "😒", "🙄", "😬", "😮‍💨", "🤥", "🫨", "😌", "😔", "😪", "🤤", "😴", "😷", "🤒", "🤕", "🤢", "🤮", "🤧",
      "🥵", "🥶", "🥴", "😵", "🤯", "🤠", "🥳", "🥸", "😎", "🤓", "🧐", "😕", "🫤", "😟", "🙁", "☹️", "😮", "😯",
      "😲", "😳", "🥺", "🥹", "😦", "😧", "😨", "😰", "😥", "😢", "😭", "😱", "😖", "😣", "😞", "😓", "😩", "😫",
      "🥱", "😤", "😡", "😠", "🤬", "😈", "👿", "💀", "☠️", "💩", "🤡", "👹", "👺", "👻", "👽", "👾", "🤖", "😺",
      "😸", "😹", "😻", "😼", "😽", "🙀", "😿", "😾",
    ],
  },
  {
    id: "people",
    name: "People & Body",
    emojis: [
      "👋", "🤚", "🖐️", "✋", "🖖", "🫱", "🫲", "🫳", "🫴", "🫷", "🫸", "👌", "🤌", "🤏", "✌️", "🤞", "🫰", "🤟",
      "🤘", "🤙", "👈", "👉", "👆", "🖕", "👇", "☝️", "🫵", "👍", "👎", "✊", "👊", "🤛", "🤜", "👏", "🙌", "🫶",
      "👐", "🤲", "🤝", "🙏", "✍️", "💅", "🤳", "💪", "🦾", "🦿", "🦵", "🦶", "👂", "🦻", "👃", "🫀", "🫁", "🧠",
      "🦷", "🦴", "👀", "👁️", "👅", "👄", "🫦", "👶", "🧒", "👦", "👧", "🧑", "👱", "👨", "🧔", "👩", "🧓", "👴", "👵",
    ],
  },
  {
    id: "animals",
    name: "Animals & Nature",
    emojis: [
      "🐶", "🐱", "🐭", "🐹", "🐰", "🦊", "🐻", "🐼", "🐻‍❄️", "🐨", "🐯", "🦁", "🐮", "🐷", "🐸", "🐵", "🐔", "🐧",
      "🐦", "🐤", "🦆", "🦅", "🦉", "🦇", "🐺", "🐗", "🐴", "🦄", "🐝", "🐛", "🦋", "🐌", "🐞", "🐜", "🪰", "🪲",
      "🕷️", "🦂", "🐢", "🐍", "🦎", "🦖", "🦕", "🐙", "🦑", "🦐", "🦞", "🦀", "🐡", "🐠", "🐟", "🐬", "🐳", "🐋",
      "🦈", "🐊", "🐅", "🐆", "🦓", "🦍", "🦧", "🐘", "🦛", "🦏", "🐪", "🦒", "🦘", "🐉", "🌵", "🎄", "🌲", "🌳",
      "🌴", "🌱", "🌿", "☘️", "🍀", "🎍", "🪴", "🎋", "🍃", "🍂", "🍁", "🍄", "🐚", "🪨", "🌾", "💐", "🌷", "🌹",
      "🌻", "🌼", "🌸", "🌺", "☀️", "🌤️", "⛅", "🌥️", "☁️", "🌧️", "⛈️", "🌩️", "🌨️", "❄️", "☃️", "🔥", "💧", "🌊",
    ],
  },
  {
    id: "food",
    name: "Food & Drink",
    emojis: [
      "🍏", "🍎", "🍐", "🍊", "🍋", "🍌", "🍉", "🍇", "🍓", "🫐", "🍈", "🍒", "🍑", "🥭", "🍍", "🥥", "🥝", "🍅",
      "🥑", "🍆", "🥦", "🌽", "🌶️", "🧄", "🧅", "🥔", "🍠", "🥐", "🥯", "🍞", "🥖", "🥨", "🧀", "🥚", "🍳", "🧈",
      "🥞", "🧇", "🥓", "🥩", "🍗", "🍖", "🌭", "🍔", "🍟", "🍕", "🥪", "🌮", "🌯", "🥗", "🥘", "🍝", "🍜", "🍲",
      "🍛", "🍣", "🍱", "🥟", "🍤", "🍙", "🍚", "🍘", "🍢", "🥮", "🍦", "🍧", "🍨", "🍩", "🍪", "🎂", "🍰", "🧁",
      "🥧", "🍫", "🍬", "🍭", "🍮", "🍯", "☕", "🍵", "🧃", "🥤", "🧋", "🍺", "🍻", "🥂", "🍷", "🥃", "🍸", "🍹",
    ],
  },
  {
    id: "activities",
    name: "Activities & Games",
    emojis: [
      "⚽", "🏀", "🏈", "⚾", "🥎", "🎾", "🏐", "🥏", "🎱", "🪀", "🏓", "🏸", "🏒", "🏑", "🥍", "🏏", "🪃", "🥅",
      "⛳", "🪁", "🏹", "🎣", "🤿", "🥊", "🥋", "🎽", "🛹", "🛼", "🛷", "⛸️", "🥌", "🎿", "🏂", "🏋️", "🤺", "🧗",
      "🎯", "🎮", "🕹️", "🎰", "🎲", "🧩", "♟️", "🎭", "🎨", "🧵", "🪡", "🧶", "🎼", "🎤", "🎧", "🎷", "🎸", "🎹",
      "🎺", "🎻", "🥁", "🎬", "🏆", "🥇", "🥈", "🥉", "🏅", "🎖️", "🎫", "🎟️", "🎪", "🎠", "🎡", "🎢",
    ],
  },
  {
    id: "objects",
    name: "Objects & Tech",
    emojis: [
      "💻", "🖥️", "🖨️", "⌨️", "🖱️", "💽", "💾", "💿", "📀", "📷", "📸", "📹", "🎥", "📽️", "📱", "☎️", "📞", "📟",
      "📺", "📻", "🎙️", "⏱️", "⏰", "🕰️", "⌛", "📡", "🔋", "🪫", "🔌", "💡", "🔦", "🕯️", "💸", "💵", "💰", "💳",
      "💎", "⚖️", "🧰", "🔧", "🔨", "⚒️", "🛠️", "⚙️", "🧱", "🧲", "🔫", "💣", "🧨", "🗡️", "⚔️", "🛡️", "🔮", "🧿",
      "💈", "⚗️", "🔭", "🔬", "💊", "💉", "🩸", "🧬", "🔑", "🗝️", "🚪", "📦", "🏷️", "📫", "📬", "📮", "📜", "📄",
      "📊", "📈", "📉", "📅", "📆", "🗃️", "📋", "📁", "📂", "🗂️", "🗞️", "📰", "📓", "📕", "📗", "📘", "📚", "📖",
      "🔖", "🔗", "📎", "✂️", "🖊️", "🖋️", "📝", "✏️", "🔍", "🔎", "🔒", "🔓", "🔏", "🔐",
    ],
  },
  {
    id: "symbols",
    name: "Symbols & Hearts",
    emojis: [
      "❤️", "🧡", "💛", "💚", "💙", "💜", "🖤", "🤍", "🤎", "💔", "❣️", "💕", "💞", "💓", "💗", "💖", "💘", "💝",
      "💟", "☮️", "✝️", "☪️", "🕉️", "☸️", "✡️", "🔯", "🕎", "☯️", "☦️", "🛐", "⛎", "♈", "♉", "♊", "♋", "♌",
      "♍", "♎", "♏", "♐", "♑", "♒", "♓", "🆔", "⚛️", "🉑", "☢️", "☣️", "📴", "📳", "🈶", "🈚", "🈸", "🈺", "🈷️",
      "✴️", "🆚", "💮", "🉐", "㊙️", "㊗️", "🈴", "🈵", "🈹", "🈲", "🅰️", "🅱️", "🆎", "🆑", "🅾️", "🆘", "❌", "⭕",
      "🛑", "⛔", "📛", "🚫", "💯", "💢", "♨️", "🚷", "🚯", "🚳", "🚱", "🔞", "📵", "🚭", "❗", "❕", "❓", "❔",
      "‼️", "⁉️", "🔅", "🔆", "〽️", "⚠️", "🚸", "🔱", "⚜️", "🔰", "♻️", "✅", "🈯", "💹", "❇️", "✳️", "❎", "🌐",
      "💠", "Ⓜ️", "🌀", "💤", "🏧", "🚾", "♿", "🅿️", "🈳", "🈂️", "🛂", "🛃", "🛄", "🛅", "🚹", "🚺", "🚼", "🚻",
      "🚮", "🎦", "📶", "🈁", "🆖", "🆗", "🆙", "🆒", "🆕", "🆓", "🔟", "🔢", "#️⃣", "*️⃣", "0️⃣", "1️⃣", "2️⃣", "3️⃣",
      "4️⃣", "5️⃣", "6️⃣", "7️⃣", "8️⃣", "9️⃣", "🔘", "🔴", "🟠", "🟡", "🟢", "🔵", "🟣", "⚫", "⚪", "🟤", "🔺", "🔻",
      "🔸", "🔹", "🔶", "🔷", "🔳", "🔲", "▪️", "▫️", "◾", "◽", "◼️", "◻️", "🟥", "🟧", "🟨", "🟩", "🟦", "🟪", "⬛", "⬜", "🟫",
    ],
  },
];
