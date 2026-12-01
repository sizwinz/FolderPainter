import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  Accessibility, Apple, ArrowUpDown, Backpack, Car, Camera, CirclePlus, Clock,
  ChevronDown, Code, CloudSun, Dumbbell, Ellipsis, Flag, Folder, Gamepad2, Grid2X2, Hash, HeartPulse,
  House, Keyboard, Leaf, MapPin, MessageCircle, MonitorSmartphone, PawPrint,
  Pencil, Plane, Shapes, Shield, ShoppingBag, Smile, Star, TrainFront, Type, User,
  Video, Wifi, Wrench, type LucideIcon,
} from "lucide-react";
import { useLanguage } from "../lib/i18n";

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

export function StickerCategoryTags({ label, categories, value, onChange, collapseAtNarrowWidth = false }: {
  label: string;
  categories: readonly StickerCategory[];
  value: string;
  onChange: (id: string) => void;
  collapseAtNarrowWidth?: boolean;
}) {
  const { t } = useLanguage();
  const gridId = useId();
  const grid = useRef<HTMLDivElement>(null);
  const [columns, setColumns] = useState(7);
  const [expanded, setExpanded] = useState(false);
  const revealAfterCollapse = useRef(false);

  useEffect(() => {
    const element = grid.current;
    if (!collapseAtNarrowWidth || !element) return;
    const updateColumns = () => {
      const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
      const width = element.clientWidth;
      setColumns(width >= 24 * rem ? Infinity : Math.max(1, Math.floor((width + 0.25 * rem) / (2.375 * rem))));
    };
    updateColumns();
    const observer = new ResizeObserver(updateColumns);
    observer.observe(element);
    return () => observer.disconnect();
  }, [collapseAtNarrowWidth]);

  useLayoutEffect(() => {
    if (expanded || !revealAfterCollapse.current) return;
    revealAfterCollapse.current = false;
    grid.current?.scrollIntoView({ block: "nearest" });
  }, [expanded]);

  const canExpand = collapseAtNarrowWidth && categories.length > columns;
  const shown = canExpand && !expanded ? categories.slice(0, columns) : categories;
  const selected = categories.find(({ id }) => id === value);
  const visible = canExpand && !expanded && selected && !shown.includes(selected)
    ? [...shown.slice(0, -1), selected] : shown;

  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const lastIndex = visible.length - 1;
    let nextIndex: number;
    switch (event.key) {
      case "ArrowRight":
      case "ArrowDown": nextIndex = (index + 1) % visible.length; break;
      case "ArrowLeft":
      case "ArrowUp": nextIndex = (index + lastIndex) % visible.length; break;
      case "Home": nextIndex = 0; break;
      case "End": nextIndex = lastIndex; break;
      default: return;
    }
    event.preventDefault();
    onChange(visible[nextIndex].id);
    grid.current?.querySelectorAll("button")[nextIndex]?.focus();
  };

  return (
    <div className="space-y-1">
      <div ref={grid} id={gridId} role="radiogroup" aria-label={label} className="grid grid-cols-[repeat(auto-fit,minmax(2.125rem,1fr))] gap-1">
        {visible.map(({ id, label, iconId }, index) => {
          const Icon = CATEGORY_ICONS[iconId ?? id] ?? Shapes;
          const active = id === value;
          return (
            <button key={id} type="button" role="radio" aria-checked={active} aria-label={label} title={label}
              tabIndex={active ? 0 : -1} onClick={() => onChange(id)} onKeyDown={(event) => onKeyDown(event, index)}
              className="grid h-9 min-w-0 place-items-center rounded-md border border-zinc-300 text-zinc-600 hover:border-blue-400 hover:bg-blue-50 focus-visible:outline-2 focus-visible:outline-blue-500 aria-checked:border-blue-500 aria-checked:bg-blue-100 aria-checked:text-blue-800 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-blue-950 dark:aria-checked:border-blue-400 dark:aria-checked:bg-blue-950 dark:aria-checked:text-blue-200">
              <Icon className="size-[18px]" aria-hidden />
            </button>
          );
        })}
      </div>
      {canExpand && (
        <button type="button" aria-expanded={expanded} aria-controls={gridId}
          className="ml-auto flex min-h-7 items-center gap-1 rounded px-1 text-xs text-blue-700 hover:underline dark:text-blue-300"
          onClick={() => { revealAfterCollapse.current = expanded; setExpanded(!expanded); }}>
          {expanded ? t("Fewer categories") : t("Show all {count} categories", { count: categories.length - 1 })}
          <ChevronDown className={"size-3.5" + (expanded ? " rotate-180" : "")} aria-hidden />
        </button>
      )}
    </div>
  );
}
