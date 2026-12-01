import { useEffect, useState, type KeyboardEvent } from "react";
import { AlignCenter, AlignEndVertical, AlignStartVertical, AlignStartHorizontal, AlignCenterHorizontal, AlignEndHorizontal } from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { loadSfSymbolBlock, loadSfSymbolIndex } from "../lib/sfSymbols";
import { FLAP } from "../lib/designerCanvas";

const AXES = [
  { label: "Horizontal alignment", key: "x", span: FLAP.width, modes: [
    ["Align left", "align.horizontal.left", AlignStartVertical],
    ["Align horizontally centered", "align.horizontal.center", AlignCenter],
    ["Align right", "align.horizontal.right", AlignEndVertical],
  ] },
  { label: "Vertical alignment", key: "y", span: FLAP.height, modes: [
    ["Align top", "align.vertical.top", AlignStartHorizontal],
    ["Align vertically centered", "align.vertical.center", AlignCenterHorizontal],
    ["Align bottom", "align.vertical.bottom", AlignEndHorizontal],
  ] },
] as const;

const symbolNames = new Set<string>(AXES.flatMap(({ modes }) => modes.map(([, name]) => name)));
let symbols: Promise<Map<string, string>> | undefined;
function alignmentSymbols() {
  symbols ??= loadSfSymbolIndex().then(async ({ symbols, blockSize }) => {
    const result = await Promise.all(symbols.flatMap(([name], index) => symbolNames.has(name)
      ? [loadSfSymbolBlock(Math.floor(index / blockSize)).then((block) => [name, block[index % blockSize]] as const)] : []));
    return new Map(result);
  });
  return symbols;
}

export function StickerAlignment({ x, y, size, onAlign, onNudge }: {
  x: number;
  y: number;
  size: number;
  onAlign: (axis: "x" | "y", position: number) => void;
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
    <div className="flex items-center gap-1.5" role="group" aria-label={t("Sticker alignment")}>
      {AXES.map(({ label, key, span, modes }) => {
        const edge = Math.round((span - size) / 2);
        const positions = [-edge, 0, edge];
        const coordinate = key === "x" ? x : y;
        const index = positions.indexOf(coordinate);
        const [mode, symbol, Icon] = modes[index < 0 ? 1 : index];
        const path = icons?.get(symbol);
        const accessibleName = t(label) + " · " + t(index < 0 ? "Custom position" : mode);
        return (
          <button key={key} type="button" aria-label={accessibleName} title={accessibleName} disabled={edge === 0}
            onClick={() => onAlign(key, positions[(index + 1) % positions.length])}
            onKeyDown={onNudge}
            className="grid size-8 place-items-center rounded-md border border-zinc-300 hover:bg-zinc-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800">
            {path ? <svg viewBox="0 0 24 24" className="size-5" fill="currentColor" aria-hidden><path d={path} /></svg>
              : <Icon className="size-4" aria-hidden />}
          </button>
        );
      })}
    </div>
  );
}
