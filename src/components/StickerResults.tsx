import { ChevronLeft, ChevronRight } from "lucide-react";
import { useLanguage } from "../lib/i18n";

export const STICKER_PAGE_SIZE = 36;
export const STICKER_GRID = "grid grid-cols-[repeat(auto-fill,minmax(3.125rem,1fr))] gap-1.5";
export const STICKER_TILE = "grid aspect-square min-w-0 place-items-center rounded-lg border border-transparent text-zinc-800 hover:border-blue-300 hover:bg-blue-50 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-blue-500 aria-pressed:border-blue-500 aria-pressed:bg-blue-50 disabled:opacity-50 dark:text-zinc-100 dark:hover:border-blue-700 dark:hover:bg-blue-950 dark:aria-pressed:border-blue-400 dark:aria-pressed:bg-blue-950";

export function StickerPagination({ count, page, category, onChange }: {
  count: number;
  page: number;
  category?: string;
  onChange: (page: number) => void;
}) {
  const { t } = useLanguage();
  const pages = Math.ceil(count / STICKER_PAGE_SIZE);
  const first = page * STICKER_PAGE_SIZE + 1;
  const last = Math.min(count, first + STICKER_PAGE_SIZE - 1);

  return (
    <div className="flex min-h-9 flex-wrap items-center justify-between gap-x-2 gap-y-1 border-b border-zinc-200 pb-1.5 dark:border-zinc-800">
      <div className="flex min-w-0 flex-wrap items-baseline gap-x-2">
        {category && <span className="text-xs font-medium text-zinc-800 dark:text-zinc-200">{category}</span>}
        <span aria-live="polite" className="text-xs tabular-nums text-zinc-600 dark:text-zinc-400">
          {pages > 1 ? t("{first}–{last} of {count}", { first, last, count })
            : count === 1 ? t("1 result") : t("{count} results", { count })}
        </span>
      </div>
      {pages > 1 && (
        <div role="group" aria-label={t("Result pages")} className="flex items-center gap-1">
          {[
            { label: "Previous page", Icon: ChevronLeft, target: page - 1 },
            { label: "Next page", Icon: ChevronRight, target: page + 1 },
          ].map(({ label, Icon, target }) => {
            const unavailable = target < 0 || target >= pages;
            return (
              <button key={label} type="button" aria-label={t(label)} aria-disabled={unavailable} title={t(label)}
                onClick={() => { if (!unavailable) onChange(target); }}
                className="grid size-8 place-items-center rounded-md border border-zinc-200 text-zinc-700 hover:bg-zinc-100 focus-visible:outline-2 focus-visible:outline-blue-500 aria-disabled:cursor-default aria-disabled:opacity-45 dark:border-zinc-700 dark:text-zinc-200 dark:hover:bg-zinc-800">
                <Icon className="size-4" aria-hidden />
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
