import { useLanguage } from "../lib/i18n";
import { useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Upload, Loader2, CheckCircle2 } from "lucide-react";
import { convertImageToIcon, selectImageDialog } from "../lib/invoke";

interface CustomIconTabProps {
  selectedIconPath: string | null;
  onSelectIcon: (iconPath: string, previewUrl: string) => void;
}

export function CustomIconTab({ selectedIconPath, onSelectIcon }: CustomIconTabProps) {
  const { t } = useLanguage();
  const [isConverting, setIsConverting] = useState(false);
  const [converted, setConverted] = useState<{ path: string; name: string }>();
  const selected = converted?.path === selectedIconPath ? converted : undefined;
  const [isDragOver, setIsDragOver] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const converting = useRef(false);
  const mounted = useRef(false);
  const browseZone = useRef<HTMLButtonElement>(null);
  const onDrop = useRef<(paths: string[]) => void>(null);

  const processFile = async (filePath: string) => {
    if (!mounted.current || converting.current) return;
    converting.current = true;
    setIsConverting(true);
    setError(null);
    try {
      const result = await convertImageToIcon(filePath);
      if (!mounted.current) return;
      setConverted({ path: result.icon_path, name: filePath.split(/[\\/]/).pop() || filePath });
      onSelectIcon(result.icon_path, result.preview_data_url);
    } catch (err) {
      console.error(err);
      if (mounted.current) setError("Could not convert this image. Choose a supported image.");
    } finally {
      converting.current = false;
      if (mounted.current) setIsConverting(false);
    }
  };

  const handleBrowse = async () => {
    const file = await selectImageDialog(t("Select image"), t("Supported images"));
    if (file) {
      await processFile(file);
    }
  };

  useEffect(() => {
    onDrop.current = (paths) => {
      if (converting.current) return;
      if (paths.length === 1) void processFile(paths[0]);
      else setError("Drop one image at a time.");
    };
  });

  useEffect(() => {
    mounted.current = true;
    let stopped = false;
    let unsubscribe: (() => void) | undefined;
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (stopped) return;
      if (payload.type === "leave") {
        setIsDragOver(false);
        return;
      }
      const { x, y } = payload.position;
      const inside = browseZone.current?.contains(document.elementFromPoint(x / window.devicePixelRatio, y / window.devicePixelRatio));
      setIsDragOver(Boolean(inside && payload.type !== "drop"));
      if (inside && payload.type === "drop") onDrop.current?.(payload.paths);
    }).then((stop) => {
      if (stopped) stop();
      else unsubscribe = stop;
    }).catch(console.error);
    return () => {
      mounted.current = false;
      stopped = true;
      unsubscribe?.();
    };
  }, []);

  return (
    <div className="space-y-4 max-w-xl">
      <div>
        <h2 className="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
          {t("Import Custom Image")}
        </h2>
        <p className="text-xs text-zinc-500 dark:text-zinc-400">
          {t("Convert any PNG, JPG, BMP, or WebP picture directly into a multi-resolution Windows folder icon.")}
        </p>
      </div>

      <button
        type="button"
        ref={browseZone}
        data-testid="image-drop-zone"
        data-drag-over={isDragOver}
        disabled={isConverting}
        onClick={handleBrowse}
        className={`w-full p-8 rounded-xl border-2 border-dashed flex flex-col items-center justify-center text-center cursor-pointer transition-all ${
          isDragOver
            ? "border-blue-500 bg-blue-50/50 dark:bg-blue-950/20"
            : "border-zinc-300 dark:border-zinc-700 hover:border-zinc-400 dark:hover:border-zinc-600 bg-white dark:bg-zinc-900/40"
        }`}
      >
        <span className="w-12 h-12 rounded-xl bg-zinc-100 dark:bg-zinc-800 flex items-center justify-center text-zinc-500 dark:text-zinc-400 mb-3">
          {isConverting ? (
            <Loader2 className="w-6 h-6 animate-spin text-blue-600" />
          ) : (
            <Upload className="w-6 h-6" />
          )}
        </span>

        <span className="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
          {isConverting ? t("Converting image to Windows icon...") : t("Drop image here or click to browse")}
        </span>
        <span className="text-[11px] text-zinc-600 dark:text-zinc-400 mt-1">
          {t("Supports transparent PNG, JPG, BMP, WebP (256x256 recommended)")}
        </span>
      </button>
      {error && <p role="alert" className="text-sm text-rose-700 dark:text-rose-300">{t(error)} {selectedIconPath && t("The previous icon is still selected.")}</p>}

      {selected && (
        <div className="p-3 rounded-lg border border-emerald-200 dark:border-emerald-900/50 bg-emerald-50/50 dark:bg-emerald-950/20 flex items-center justify-between text-xs text-emerald-800 dark:text-emerald-300">
          <div className="flex items-center gap-2 truncate">
            <CheckCircle2 className="w-4 h-4 text-emerald-600 dark:text-emerald-400 shrink-0" />
            <span className="truncate font-medium">{selected.name}</span>
          </div>
          <span className="shrink-0 font-semibold text-[10px] uppercase tracking-wider bg-emerald-200/60 dark:bg-emerald-800/40 px-2 py-0.5 rounded">
            {t("Selected")}
          </span>
        </div>
      )}
    </div>
  );
};
