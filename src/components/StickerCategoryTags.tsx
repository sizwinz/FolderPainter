import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import {
  Accessibility, Apple, ArrowUpDown, Backpack, Car, Camera, CirclePlus, Clock,
  ChevronsDown, Code, CloudSun, Dumbbell, Ellipsis, Flag, Folder, Gamepad2, Grid2X2, Hash, HeartPulse,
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

export function StickerCategoryTags({ label, categories, value, onChange }: {
  label: string;
  categories: readonly StickerCategory[];
  value: string;
  onChange: (id: string) => void;
}) {
  const { t } = useLanguage();
  const gridId = useId();
  const grid = useRef<HTMLDivElement>(null);
  const [columns, setColumns] = useState(7);
  const [expanded, setExpanded] = useState(false);

  useEffect(() => {
    const element = grid.current;
    if (!element) return;
    const updateColumns = () => {
      const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
      const minColumnWidth = parseFloat(getComputedStyle(element).getPropertyValue("--category-width")) * rem;
      const width = element.clientWidth;
      setColumns(Math.max(1, Math.floor((width + 0.25 * rem) / (minColumnWidth + 0.25 * rem))));
    };
    updateColumns();
    const observer = new ResizeObserver(updateColumns);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const collapsedRows = columns < 10 ? 1 : 2;
  const collapsedCount = columns * collapsedRows;
  const hiddenCount = Math.max(0, categories.length - collapsedCount);
  const canExpand = categories.length > columns * 2;
  const collapsed = canExpand && !expanded;
  const selectedIndex = categories.findIndex(({ id }) => id === value);
  const arranged = [...categories];
  if (collapsed && selectedIndex >= collapsedCount) {
    [arranged[collapsedCount - 1], arranged[selectedIndex]] = [arranged[selectedIndex], arranged[collapsedCount - 1]];
  }
  const visibleCount = collapsed ? collapsedCount : arranged.length;
  const rows = Math.ceil(arranged.length / columns);
  const displayedRows = collapsed ? collapsedRows : rows;
  const peek = collapsed && collapsedRows === 1;
  const toggleLabel = expanded ? t("Fewer categories") : t("{count} more categories", { count: hiddenCount });

  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const lastIndex = visibleCount - 1;
    let nextIndex: number;
    switch (event.key) {
      case "ArrowRight":
      case "ArrowDown": nextIndex = (index + 1) % visibleCount; break;
      case "ArrowLeft":
      case "ArrowUp": nextIndex = (index + lastIndex) % visibleCount; break;
      case "Home": nextIndex = 0; break;
      case "End": nextIndex = lastIndex; break;
      default: return;
    }
    event.preventDefault();
    onChange(arranged[nextIndex].id);
    grid.current?.querySelectorAll("button")[nextIndex]?.focus();
  };

  return (
    <div className="relative shrink-0 [--category-height:2.25rem] [--category-width:2.125rem] [@media(max-height:560px)]:[--category-height:1.625rem] [@media(max-height:560px)]:[--category-width:1.5rem]">
      <div className={canExpand ? "overflow-clip transition-[max-height] duration-200 ease-out motion-reduce:transition-none" : undefined}
        style={canExpand ? {
          maxHeight: `calc(${displayedRows} * (var(--category-height) + 0.25rem) - 0.25rem + ${peek ? "1rem" : "0rem"})`,
          maskImage: peek ? "linear-gradient(black calc(100% - 0.5rem), transparent)" : undefined,
        } : undefined}>
        <div ref={grid} id={gridId} role="radiogroup" aria-label={label} className="grid grid-cols-[repeat(auto-fit,minmax(var(--category-width),1fr))] gap-1">
          {arranged.map(({ id, label, iconId }, index) => {
            const Icon = CATEGORY_ICONS[iconId ?? id] ?? Shapes;
            const active = id === value;
            const tuckedAway = index >= visibleCount;
            return (
              <button key={id} type="button" role="radio" aria-checked={active} aria-label={label} title={label}
                aria-hidden={tuckedAway || undefined} disabled={tuckedAway}
                tabIndex={active && !tuckedAway ? 0 : -1} onClick={() => onChange(id)} onKeyDown={(event) => onKeyDown(event, index)}
                className="grid h-(--category-height) min-w-0 place-items-center rounded-md border border-zinc-300 text-zinc-600 hover:border-blue-400 hover:bg-blue-50 focus-visible:outline-2 focus-visible:outline-blue-500 aria-checked:border-blue-500 aria-checked:bg-blue-100 aria-checked:text-blue-800 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-blue-950 dark:aria-checked:border-blue-400 dark:aria-checked:bg-blue-950 dark:aria-checked:text-blue-200">
                <Icon className="size-[18px]" aria-hidden />
              </button>
            );
          })}
        </div>
      </div>
      {canExpand && (
        <button type="button" aria-expanded={expanded} aria-controls={gridId} aria-label={toggleLabel} title={toggleLabel}
          className="ml-auto grid h-6 w-8 place-items-center rounded-md border border-zinc-200 text-blue-700 hover:bg-blue-50 focus-visible:outline-2 focus-visible:outline-blue-500 dark:border-zinc-700 dark:text-blue-300 dark:hover:bg-zinc-800"
          onClick={() => setExpanded(!expanded)}>
          <ChevronsDown className={"size-4 transition-transform motion-reduce:transition-none" + (expanded ? " rotate-180" : "")} aria-hidden />
        </button>
      )}
    </div>
  );
}
