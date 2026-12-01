import { Search } from "lucide-react";
import { useLayoutEffect, useState, type ReactNode } from "react";

export const STICKER_TILE = "grid h-full w-full min-w-0 place-items-center rounded-lg border border-transparent text-zinc-800 hover:border-blue-300 hover:bg-blue-50 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-blue-500 aria-pressed:border-blue-500 aria-pressed:bg-blue-50 disabled:opacity-50 dark:text-zinc-100 dark:hover:border-blue-700 dark:hover:bg-blue-950 dark:aria-pressed:border-blue-400 dark:aria-pressed:bg-blue-950";
export const RESULTS_PANE = "min-h-0 flex-1 overflow-y-auto overscroll-contain [scrollbar-gutter:stable]";

export function useStickerWindow(count: number, filter: string, tile?: { width: number; height: number }) {
  const [element, ref] = useState<HTMLDivElement | null>(null);
  const [viewport, setViewport] = useState({ width: 0, height: 0, top: 0 });
  const compact = !tile && (viewport.width < 335 || viewport.height < 220);
  const minWidth = tile?.width ?? (compact ? 42 : 50);
  const rowHeight = tile?.height ?? (compact ? 44 : 52);
  const gap = compact ? 4 : 6;
  const stride = rowHeight + gap;

  useLayoutEffect(() => {
    if (!element) return;
    const update = () => {
      if (element.clientWidth === 0) return;
      const next = { width: element.clientWidth, height: element.clientHeight, top: element.scrollTop };
      setViewport((prev) => prev.width === next.width && prev.height === next.height && prev.top === next.top ? prev : next);
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(element);
    element.addEventListener("scroll", update, { passive: true });
    return () => {
      observer.disconnect();
      element.removeEventListener("scroll", update);
    };
  }, [element]);

  useLayoutEffect(() => {
    if (element) element.scrollTop = 0;
    setViewport((previous) => previous.top === 0 ? previous : { ...previous, top: 0 });
  }, [element, filter]);

  const columns = Math.max(1, Math.floor((viewport.width + gap) / (minWidth + gap)));
  const rows = Math.ceil(count / columns);
  const gridHeight = Math.max(0, rows * stride - gap);
  const scroll = Math.min(viewport.top, Math.max(0, gridHeight - viewport.height));
  const first = Math.max(0, Math.floor(scroll / stride) - 1);
  const last = Math.ceil((scroll + viewport.height) / stride) + 2;
  return {
    ref,
    compact,
    start: first * columns,
    end: last * columns,
    gridStyle: { height: gridHeight, paddingTop: first * stride, gap, gridAutoRows: rowHeight,
      gridTemplateColumns: "repeat(" + columns + ", minmax(0, 1fr))" },
  };
}

export function StickerSearch({ label, value, onChange, trailing, placeholder = label }: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  trailing?: ReactNode;
  placeholder?: string;
}) {
  return (
    <div className="flex shrink-0 items-center gap-x-2 rounded-md border border-zinc-300 bg-white px-2.5 focus-within:border-blue-500 dark:border-zinc-700 dark:bg-zinc-900">
      <Search className="size-4 shrink-0 text-zinc-500 dark:text-zinc-400" aria-hidden />
      <input type="search" aria-label={label} placeholder={placeholder} value={value}
        className="min-w-0 flex-1 bg-transparent py-2 text-sm outline-none"
        onChange={(event) => onChange(event.target.value)} />
      {trailing}
    </div>
  );
}
