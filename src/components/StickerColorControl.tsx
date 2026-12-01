import { useId, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { X } from "lucide-react";
import { folderColorHex, type FolderColor } from "../lib/folderColors";
import { useLanguage } from "../lib/i18n";
import { FolderColorPanel } from "./FolderColorPanel";

export function StickerColorControl({ label, color, onChange, anchor }: {
  label: string;
  color: FolderColor;
  onChange: (next: FolderColor) => void;
  anchor: RefObject<HTMLDivElement | null>;
}) {
  const { t } = useLanguage();
  const title = useId();
  const button = useRef<HTMLButtonElement>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const [open, setOpen] = useState(false);
  useLayoutEffect(() => {
    const pane = anchor.current;
    const element = dialog.current;
    if (!open || !pane || !element) return;
    const position = () => {
      const bounds = pane.getBoundingClientRect();
      if (bounds.width < 264 || bounds.height < 180) {
        element.removeAttribute("style");
        return;
      }
      // Keep the canvas visible at its actual brightness while the color changes.
      Object.assign(element.style, {
        inset: "auto", margin: "0", top: bounds.top + "px", left: bounds.left + "px",
        width: Math.min(bounds.width, 496) + "px", maxHeight: bounds.height + "px",
      });
    };
    position();
    const observer = new ResizeObserver(position);
    observer.observe(pane);
    window.addEventListener("resize", position);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", position);
      element.removeAttribute("style");
    };
  }, [anchor, open]);
  return (
    <>
      <button ref={button} type="button" aria-label={label} title={label} aria-haspopup="dialog"
        className="grid size-8 shrink-0 place-items-center rounded-md border border-zinc-300 hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        onClick={() => { setOpen(true); dialog.current?.showModal(); }}>
        <span className="size-5 rounded-full border border-black/20 dark:border-white/25" style={{ backgroundColor: folderColorHex(color, true) }} />
      </button>
      <dialog ref={dialog} aria-labelledby={title} onClose={() => { setOpen(false); button.current?.focus(); }}
        className="m-auto max-h-[85vh] w-[min(90vw,31rem)] overflow-y-auto rounded-xl border border-zinc-300 bg-white text-zinc-900 shadow-xl backdrop:bg-transparent dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100">
        <div className="flex items-center justify-between gap-2 border-b border-zinc-200 px-4 py-2.5 dark:border-zinc-700">
          <h2 id={title} className="text-sm font-semibold">{label}</h2>
          <button type="button" aria-label={t("Close")} onClick={() => dialog.current?.close()}
            className="grid size-8 place-items-center rounded-md hover:bg-zinc-100 dark:hover:bg-zinc-800">
            <X className="size-4" aria-hidden />
          </button>
        </div>
        {open && <FolderColorPanel flat className="space-y-3 p-4" color={color} onChange={onChange} />}
      </dialog>
    </>
  );
}
