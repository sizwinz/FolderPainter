import { useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  CheckCircle2,
  Layers,
  Loader2,
  MousePointerClick,
  PowerOff,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  X,
} from "lucide-react";
import { getContextMenuStatus, setContextMenuMode } from "../lib/invoke";
import type { ContextMenuMode, ContextMenuStatus } from "../lib/types";

interface ContextMenuModalProps {
  isOpen: boolean;
  onClose: () => void;
  onStatusChange?: (status: ContextMenuStatus) => void;
}

export function ContextMenuModal({
  isOpen,
  onClose,
  onStatusChange,
}: ContextMenuModalProps) {
  const [status, setStatus] = useState<ContextMenuStatus | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [isUpdating, setIsUpdating] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showCertTrustRetry, setShowCertTrustRetry] = useState(false);
  const onCloseRef = useRef(onClose);
  const onStatusChangeRef = useRef(onStatusChange);

  useEffect(() => {
    onCloseRef.current = onClose;
    onStatusChangeRef.current = onStatusChange;
  });

  useEffect(() => {
    if (!isOpen) return;
    let cancelled = false;
    setError(null);
    setShowCertTrustRetry(false);
    setIsLoading(true);
    getContextMenuStatus()
      .then((nextStatus) => {
        if (!cancelled) {
          setStatus(nextStatus);
          onStatusChangeRef.current?.(nextStatus);
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setIsLoading(false);
        }
      });

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onCloseRef.current();
      }
    };
    window.addEventListener("keydown", handleKeyDown);

    return () => {
      cancelled = true;
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [isOpen]);

  if (!isOpen) return null;

  const handleSelectMode = async (
    mode: ContextMenuMode,
    trustCertIfNeeded = false
  ) => {
    if (isUpdating) return;
    setError(null);
    setShowCertTrustRetry(false);
    setIsUpdating(true);
    try {
      const updated = await setContextMenuMode(mode, trustCertIfNeeded);
      setStatus(updated);
      onStatusChange?.(updated);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      if (
        mode === "win11_modern" &&
        !trustCertIfNeeded &&
        status &&
        !status.developer_mode_enabled &&
        status.has_msix_artifacts
      ) {
        setShowCertTrustRetry(true);
      }
    } finally {
      setIsUpdating(false);
    }
  };

  const modeLabel = (mode: ContextMenuMode): string => {
    if (mode === "win11_modern") return "Windows 11 Top-Level";
    if (mode === "classic") return "Classic Submenu";
    return "Disabled";
  };

  const canEnableWin11 =
    Boolean(status?.win11_supported) && Boolean(status?.has_msix_artifacts);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 backdrop-blur-[2px] p-4"
      onClick={onClose}
    >
      <div
        className="w-full max-w-lg rounded-2xl border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-950 shadow-2xl overflow-hidden"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="px-5 py-4 border-b border-zinc-200 dark:border-zinc-800 flex items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-lg bg-blue-50 dark:bg-blue-950/60 border border-blue-200 dark:border-blue-900 flex items-center justify-center">
              <MousePointerClick className="w-4 h-4 text-blue-600 dark:text-blue-400" />
            </div>
            <div>
              <h2 className="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
                Explorer Context Menu
              </h2>
              <p className="text-[11px] text-zinc-500 dark:text-zinc-400">
                Right-click any folder or folder background to paint or restore icons
              </p>
            </div>
          </div>
          <button
            onClick={onClose}
            className="p-1.5 rounded-lg text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 transition-colors"
            title="Close"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body */}
        <div className="p-5 space-y-3">
          {error && (
            <div className="p-3 rounded-xl bg-red-50 dark:bg-red-950/40 border border-red-200 dark:border-red-900 space-y-2 text-xs text-red-700 dark:text-red-300">
              <div className="flex items-start gap-2.5">
                <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
                <span className="leading-relaxed">{error}</span>
              </div>
              {showCertTrustRetry && (
                <div className="pl-6">
                  <button
                    type="button"
                    disabled={isUpdating}
                    onClick={() => handleSelectMode("win11_modern", true)}
                    className="px-2.5 py-1.5 rounded-lg text-[11px] font-medium bg-red-600 hover:bg-red-700 text-white inline-flex items-center gap-1.5 transition-colors disabled:opacity-50"
                  >
                    <ShieldCheck className="w-3.5 h-3.5" />
                    <span>Trust Signed Package Certificate (UAC)</span>
                  </button>
                </div>
              )}
            </div>
          )}

          {isLoading && !status ? (
            <div className="py-10 flex items-center justify-center gap-2 text-xs text-zinc-500 dark:text-zinc-400">
              <Loader2 className="w-4 h-4 animate-spin" />
              <span>Checking Windows Explorer registration...</span>
            </div>
          ) : (
            <div className="space-y-2.5">
              {/* Classic Option */}
              <button
                type="button"
                disabled={isUpdating}
                onClick={() => handleSelectMode("classic")}
                className={`w-full text-left p-3.5 rounded-xl border transition-all flex items-start gap-3 ${
                  status?.mode === "classic"
                    ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30"
                    : "border-zinc-200 dark:border-zinc-800 hover:border-zinc-300 dark:hover:border-zinc-700 bg-zinc-50/50 dark:bg-zinc-900/40"
                } disabled:opacity-60`}
              >
                <div className="w-8 h-8 rounded-lg bg-zinc-100 dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 flex items-center justify-center shrink-0 mt-0.5">
                  <Layers className="w-4 h-4 text-zinc-700 dark:text-zinc-300" />
                </div>
                <div className="flex-1 min-w-0">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                      Classic Explorer Submenu
                    </span>
                    <div className="flex items-center gap-1.5">
                      <span className="px-2 py-0.5 rounded-full text-[10px] font-medium bg-emerald-100 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-900">
                        Zero Setup
                      </span>
                      {status?.mode === "classic" && (
                        <CheckCircle2 className="w-4 h-4 text-blue-600 dark:text-blue-400" />
                      )}
                    </div>
                  </div>
                  <p className="text-[11px] text-zinc-600 dark:text-zinc-400 mt-1 leading-relaxed">
                    Installs per-user HKCU Explorer verbs with no admin privileges required. Available directly on Windows 10 and under "Show more options" on Windows 11.
                  </p>
                </div>
              </button>

              {/* Windows 11 Modern Option */}
              <button
                type="button"
                disabled={isUpdating || !canEnableWin11}
                onClick={() => handleSelectMode("win11_modern")}
                className={`w-full text-left p-3.5 rounded-xl border transition-all flex items-start gap-3 ${
                  status?.mode === "win11_modern"
                    ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30"
                    : "border-zinc-200 dark:border-zinc-800 hover:border-zinc-300 dark:hover:border-zinc-700 bg-zinc-50/50 dark:bg-zinc-900/40"
                } disabled:opacity-55`}
              >
                <div className="w-8 h-8 rounded-lg bg-blue-50 dark:bg-blue-950/60 border border-blue-200 dark:border-blue-900 flex items-center justify-center shrink-0 mt-0.5">
                  <Sparkles className="w-4 h-4 text-blue-600 dark:text-blue-400" />
                </div>
                <div className="flex-1 min-w-0">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                      Windows 11 Top-Level Menu
                    </span>
                    <div className="flex items-center gap-1.5">
                      {!status?.win11_supported ? (
                        <span className="px-2 py-0.5 rounded-full text-[10px] font-medium bg-zinc-200 dark:bg-zinc-800 text-zinc-600 dark:text-zinc-400">
                          Win 11 Only
                        </span>
                      ) : status?.developer_mode_enabled ? (
                        <span className="px-2 py-0.5 rounded-full text-[10px] font-medium bg-blue-100 dark:bg-blue-950/60 text-blue-700 dark:text-blue-300 border border-blue-200 dark:border-blue-900">
                          Ready
                        </span>
                      ) : (
                        <span className="px-2 py-0.5 rounded-full text-[10px] font-medium bg-amber-100 dark:bg-amber-950/60 text-amber-700 dark:text-amber-300 border border-amber-200 dark:border-amber-900">
                          Needs Dev Mode / Signed MSIX
                        </span>
                      )}
                      {status?.mode === "win11_modern" && (
                        <CheckCircle2 className="w-4 h-4 text-blue-600 dark:text-blue-400" />
                      )}
                    </div>
                  </div>
                  <p className="text-[11px] text-zinc-600 dark:text-zinc-400 mt-1 leading-relaxed">
                    Shows "Change Folder Icon" in the primary Windows 11 menu and hides the duplicate Classic entry automatically.
                  </p>
                  {status && !status.has_msix_artifacts && (
                    <p className="text-[11px] text-amber-600 dark:text-amber-400 mt-1">
                      Shell extension DLL artifacts were not found in this build.
                    </p>
                  )}
                </div>
              </button>

              {/* Off Option */}
              <button
                type="button"
                disabled={isUpdating}
                onClick={() => handleSelectMode("off")}
                className={`w-full text-left p-3.5 rounded-xl border transition-all flex items-start gap-3 ${
                  status?.mode === "off"
                    ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30"
                    : "border-zinc-200 dark:border-zinc-800 hover:border-zinc-300 dark:hover:border-zinc-700 bg-zinc-50/50 dark:bg-zinc-900/40"
                } disabled:opacity-60`}
              >
                <div className="w-8 h-8 rounded-lg bg-zinc-100 dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 flex items-center justify-center shrink-0 mt-0.5">
                  <PowerOff className="w-4 h-4 text-zinc-600 dark:text-zinc-400" />
                </div>
                <div className="flex-1 min-w-0">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                      Disabled
                    </span>
                    {status?.mode === "off" && (
                      <CheckCircle2 className="w-4 h-4 text-blue-600 dark:text-blue-400" />
                    )}
                  </div>
                  <p className="text-[11px] text-zinc-600 dark:text-zinc-400 mt-1 leading-relaxed">
                    Removes FolderPainter entries from File Explorer and prevents automatic re-registration on startup.
                  </p>
                </div>
              </button>
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="px-5 py-3 border-t border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-zinc-900 flex items-center justify-between gap-3">
          <div className="flex items-center gap-2 text-[11px] text-zinc-500 dark:text-zinc-400 min-w-0 truncate">
            {isUpdating ? (
              <>
                <Loader2 className="w-3.5 h-3.5 animate-spin text-blue-500 shrink-0" />
                <span>Updating Windows Explorer integration...</span>
              </>
            ) : status ? (
              <span className="truncate">
                Active: <strong className="text-zinc-700 dark:text-zinc-200">{modeLabel(status.mode)}</strong> (v{status.version})
              </span>
            ) : (
              <span>FolderPainter</span>
            )}
          </div>
          <div className="flex items-center gap-2 shrink-0">
            {status && (
              <button
                type="button"
                disabled={isUpdating || isLoading}
                onClick={() => handleSelectMode(status.mode)}
                title="Re-sync menu icons and executable paths"
                className="px-2.5 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-300 hover:bg-zinc-200 dark:hover:bg-zinc-800 rounded-lg transition-colors inline-flex items-center gap-1.5 disabled:opacity-50"
              >
                <RefreshCw className={`w-3.5 h-3.5 ${isUpdating ? "animate-spin" : ""}`} />
                <span>Re-sync</span>
              </button>
            )}
            <button
              type="button"
              onClick={onClose}
              className="px-3 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-300 hover:bg-zinc-200 dark:hover:bg-zinc-800 rounded-lg transition-colors"
            >
              Close
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
