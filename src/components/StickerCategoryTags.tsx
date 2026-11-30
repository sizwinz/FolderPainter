import type { KeyboardEvent } from "react";
import {
  Accessibility, Apple, ArrowUpDown, Backpack, Car, Camera, CirclePlus, Clock,
  Code, CloudSun, Dumbbell, Ellipsis, Flag, Folder, Gamepad2, Grid2X2, Hash, HeartPulse,
  House, Keyboard, Leaf, MapPin, MessageCircle, MonitorSmartphone, PawPrint,
  Pencil, Plane, Shapes, Shield, ShoppingBag, Smile, Star, TrainFront, Type, User,
  Video, Wifi, Wrench, type LucideIcon,
} from "lucide-react";

const CATEGORY_ICONS: Record<string, LucideIcon> = {
  all: Grid2X2,
  "smileys-emotion": Smile,
  "people-body": User,
  "animals-nature": PawPrint,
  "food-drink": Apple,
  "travel-places": Plane,
  activities: Dumbbell,
  objects: Backpack,
  symbols: Shapes,
  flags: Flag,
  development: Code,
  work: Folder,
  media: Video,
  security: Shield,
  indicators: Star,
  communication: MessageCircle,
  weather: CloudSun,
  maps: MapPin,
  objectsandtools: Wrench,
  devices: MonitorSmartphone,
  cameraandphotos: Camera,
  gaming: Gamepad2,
  connectivity: Wifi,
  transportation: TrainFront,
  automotive: Car,
  accessibility: Accessibility,
  privacyandsecurity: Shield,
  human: User,
  home: House,
  fitness: Dumbbell,
  nature: Leaf,
  editing: Pencil,
  textformatting: Type,
  keyboard: Keyboard,
  commerce: ShoppingBag,
  time: Clock,
  health: HeartPulse,
  shapes: Shapes,
  arrows: ArrowUpDown,
  indices: Hash,
  math: CirclePlus,
  other: Ellipsis,
};

type StickerCategory = { id: string; label: string; iconId?: string };

export function StickerCategoryTags({ label, categories, value, onChange }: {
  label: string;
  categories: readonly StickerCategory[];
  value: string;
  onChange: (id: string) => void;
}) {
  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const lastIndex = categories.length - 1;
    let nextIndex: number;
    switch (event.key) {
      case "ArrowRight":
      case "ArrowDown": nextIndex = (index + 1) % categories.length; break;
      case "ArrowLeft":
      case "ArrowUp": nextIndex = (index + lastIndex) % categories.length; break;
      case "Home": nextIndex = 0; break;
      case "End": nextIndex = lastIndex; break;
      default: return;
    }
    event.preventDefault();
    onChange(categories[nextIndex].id);
    event.currentTarget.parentElement?.querySelectorAll("button")[nextIndex]?.focus();
  };

  return (
    <div role="radiogroup" aria-label={label} className="flex flex-wrap gap-1">
      {categories.map(({ id, label, iconId }, index) => {
        const Icon = CATEGORY_ICONS[iconId ?? id] ?? Shapes;
        const active = id === value;
        return (
          <button key={id} type="button" role="radio" aria-checked={active} aria-label={label} title={label}
            tabIndex={active ? 0 : -1} onClick={() => onChange(id)} onKeyDown={(event) => onKeyDown(event, index)}
            className="grid size-8 shrink-0 place-items-center rounded-md border border-zinc-200 text-zinc-600 hover:border-blue-400 hover:bg-blue-50 focus-visible:outline focus-visible:outline-2 focus-visible:outline-blue-500 aria-checked:border-blue-500 aria-checked:bg-blue-100 aria-checked:text-blue-800 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-blue-950 dark:aria-checked:border-blue-400 dark:aria-checked:bg-blue-950 dark:aria-checked:text-blue-200">
            <Icon className="size-4" aria-hidden />
          </button>
        );
      })}
    </div>
  );
}
