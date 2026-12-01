import { useEffect, useState, type KeyboardEvent } from "react";
import { AlignCenter, AlignEndVertical, AlignStartVertical, AlignStartHorizontal, AlignCenterHorizontal, AlignEndHorizontal } from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { loadSfSymbolBlock, loadSfSymbolIndex } from "../lib/sfSymbols";
import type { Alignment, LayerAlignment } from "../lib/designerCanvas";

const AXES = [
  { label: "Horizontal alignment", key: "x", modes: [
    ["Align left", "align.horizontal.left", AlignStartVertical],
    ["Align horizontally centered", "align.horizontal.center", AlignCenter],
    ["Align right", "align.horizontal.right", AlignEndVertical],
  ] },
  { label: "Vertical alignment", key: "y", modes: [
    ["Align top", "align.vertical.top", AlignStartHorizontal],
    ["Align vertically centered", "align.vertical.center", AlignCenterHorizontal],
    ["Align bottom", "align.vertical.bottom", AlignEndHorizontal],
  ] },
] as const;

const symbolNames = new Set<string>(AXES.flatMap(({ modes }) => modes.flatMap(([, name]) => [name, name + ".fill"])));
let symbols: Promise<Map<string, string>> | undefined;
function alignmentSymbols() {
  symbols ??= loadSfSymbolIndex().then(async ({ symbols, blockSize }) => {
    const result = await Promise.all(symbols.flatMap(([name], index) => symbolNames.has(name)
      ? [loadSfSymbolBlock(Math.floor(index / blockSize)).then((block) => [name, block[index % blockSize]] as const)] : []));
    return new Map(result);
  });
  return symbols;
}

export function StickerAlignment({ alignment, onAlign, onNudge, label = "Sticker alignment" }: {
  alignment: LayerAlignment;
  label?: string;
  onAlign: (axis: "x" | "y", position: Alignment) => void;
  onNudge: (event: KeyboardEvent<HTMLElement>) => void;
}) {
  const { t } = useLanguage();
  const [icons, setIcons] = useState<Map<string, string>>();
  useEffect(() => {
    let mounted = true;
    alignmentSymbols().then((paths) => { if (mounted) setIcons(paths); }).catch(() => {});
    return () => { mounted = false; };
  }, []);
  return (
    <div className="flex flex-wrap items-center gap-1.5 @min-[21rem]/sticker-controls:gap-2" role="group" aria-label={t(label)}>
      {AXES.map(({ label, key, modes }) => (
        <div key={key} role="group" aria-label={t(label)}
          className="flex items-center gap-0.5 rounded-lg border border-zinc-200 p-0.5 dark:border-zinc-800">
          {modes.map(([mode, symbol, Icon], index) => {
            const selected = alignment[key] === index;
            const path = (selected ? icons?.get(symbol + ".fill") : undefined) ?? icons?.get(symbol);
            return (
              <button key={mode} type="button" aria-label={t(mode)} title={t(mode)}
                aria-pressed={selected} onClick={() => onAlign(key, index as Alignment)}
                onKeyDown={onNudge}
                className="grid size-7 place-items-center rounded-md border border-transparent hover:bg-zinc-100 aria-pressed:border-blue-400 aria-pressed:bg-blue-50 aria-pressed:text-blue-700 @min-[21rem]/sticker-controls:size-8 dark:hover:bg-zinc-800 dark:aria-pressed:bg-blue-950 dark:aria-pressed:text-blue-300">
                {path ? <svg viewBox="0 0 24 24" className="size-5" fill="currentColor" aria-hidden><path d={path} /></svg>
                  : <Icon className="size-4" fill={selected ? "currentColor" : "none"} aria-hidden />}
              </button>
            );
          })}
        </div>
      ))}
    </div>
  );
}
