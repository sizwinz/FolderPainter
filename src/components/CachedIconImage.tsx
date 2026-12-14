import React, { useEffect, useRef, useState } from "react";
import { Image as ImageIcon } from "lucide-react";

interface CachedIconImageProps {
  src: string;
  alt: string;
  className?: string;
  style?: React.CSSProperties;
}

export const ICON_CACHE_NAME = "folderpainter-icons-v1";
const CACHE_NAME = ICON_CACHE_NAME;
const MAX_CACHE_ENTRIES = 250;

export const memoryBlobCache = new Map<string, string>();
const inFlightRequests = new Map<string, Promise<string>>();

export async function clearMemoryIconCache(): Promise<void> {
  for (const val of memoryBlobCache.values()) {
    if (val.startsWith("blob:")) {
      try {
        URL.revokeObjectURL(val);
      } catch {
        // Ignore already-revoked object URLs
      }
    }
  }
  memoryBlobCache.clear();
  inFlightRequests.clear();
  if (typeof caches !== "undefined") {
    try {
      await caches.delete(ICON_CACHE_NAME);
    } catch {
      // Ignore Cache API cleanup errors
    }
  }
}

export function isDirectLocalUrl(src: string): boolean {
  return (
    src.startsWith("data:") ||
    src.startsWith("blob:") ||
    src.startsWith("asset:") ||
    src.startsWith("/") ||
    src.startsWith("http://asset.localhost") ||
    src.startsWith("https://asset.localhost")
  );
}

function getCachedEntry(key: string): string | undefined {
  const existing = memoryBlobCache.get(key);
  if (existing !== undefined) {
    // Refresh LRU recency cleanly
    memoryBlobCache.delete(key);
    memoryBlobCache.set(key, existing);
  }
  return existing;
}

function setCachedEntry(key: string, value: string): void {
  if (isDirectLocalUrl(key)) {
    return;
  }
  if (memoryBlobCache.has(key)) {
    memoryBlobCache.delete(key);
  }
  while (memoryBlobCache.size >= MAX_CACHE_ENTRIES) {
    const oldestKey = memoryBlobCache.keys().next().value;
    if (oldestKey === undefined) break;
    const oldestVal = memoryBlobCache.get(oldestKey);
    memoryBlobCache.delete(oldestKey);
    if (oldestVal && oldestVal.startsWith("blob:")) {
      try {
        URL.revokeObjectURL(oldestVal);
      } catch {
        // Ignore already-revoked object URLs
      }
    }
  }
  memoryBlobCache.set(key, value);
}

export async function resolveIconUrl(src: string): Promise<string> {
  if (!src || isDirectLocalUrl(src)) {
    return src;
  }

  const memHit = getCachedEntry(src);
  if (memHit !== undefined) {
    return memHit;
  }

  if (inFlightRequests.has(src)) {
    return inFlightRequests.get(src)!;
  }

  const fetchTask = (async () => {
    try {
      if (typeof caches !== "undefined") {
        const cache = await caches.open(CACHE_NAME);
        const cachedResp = await cache.match(src);
        if (cachedResp) {
          const blob = await cachedResp.blob();
          const blobUrl = URL.createObjectURL(blob);
          setCachedEntry(src, blobUrl);
          return blobUrl;
        }

        const resp = await fetch(src, { mode: "cors", credentials: "omit" });
        if (resp.ok) {
          await cache.put(src, resp.clone());
          const blob = await resp.blob();
          const blobUrl = URL.createObjectURL(blob);
          setCachedEntry(src, blobUrl);
          return blobUrl;
        }
      }
    } catch {
      // Fall back to direct URL if cache API or network fails
    }

    setCachedEntry(src, src);
    return src;
  })();

  inFlightRequests.set(src, fetchTask);
  try {
    return await fetchTask;
  } finally {
    inFlightRequests.delete(src);
  }
}

export const CachedIconImage: React.FC<CachedIconImageProps> = ({
  src,
  alt,
  className = "",
  style,
}) => {
  const initialDirect = isDirectLocalUrl(src) ? src : getCachedEntry(src) || "";
  const [imageSrc, setImageSrc] = useState<string>(initialDirect);
  const [isLoaded, setIsLoaded] = useState<boolean>(Boolean(initialDirect));
  const [hasError, setHasError] = useState<boolean>(false);
  const [isVisible, setIsVisible] = useState<boolean>(Boolean(initialDirect));
  const containerRef = useRef<HTMLDivElement | null>(null);
  const requestSeqRef = useRef<number>(0);

  useEffect(() => {
    const seq = ++requestSeqRef.current;
    setHasError(false);

    if (!src) {
      setImageSrc("");
      setIsLoaded(false);
      return;
    }

    if (isDirectLocalUrl(src)) {
      setImageSrc(src);
      setIsLoaded(true);
      setIsVisible(true);
      return;
    }

    const cached = getCachedEntry(src);
    if (cached) {
      setImageSrc(cached);
      setIsLoaded(true);
      setIsVisible(true);
      return;
    }

    setImageSrc("");
    setIsLoaded(false);

    if (isVisible) {
      resolveIconUrl(src)
        .then((resolvedUrl) => {
          if (seq === requestSeqRef.current) {
            setImageSrc(resolvedUrl);
          }
        })
        .catch(() => {
          if (seq === requestSeqRef.current) {
            setImageSrc(src);
          }
        });
    }
  }, [src, isVisible]);

  useEffect(() => {
    if (isVisible || !containerRef.current || isDirectLocalUrl(src)) {
      return;
    }

    const observer = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting) {
          setIsVisible(true);
          observer.disconnect();
        }
      },
      { rootMargin: "200px" }
    );

    observer.observe(containerRef.current);
    return () => observer.disconnect();
  }, [src, isVisible]);

  return (
    <div
      ref={containerRef}
      className="relative w-full h-full flex items-center justify-center min-h-[40px]"
    >
      {!isLoaded && !hasError && (
        <div className="absolute inset-1 bg-zinc-200/50 dark:bg-zinc-800/50 rounded-md animate-pulse" />
      )}
      {hasError ? (
        <ImageIcon className="w-5 h-5 text-zinc-300 dark:text-zinc-600" />
      ) : imageSrc ? (
        <img
          src={imageSrc}
          alt={alt}
          loading="lazy"
          decoding="async"
          onLoad={() => setIsLoaded(true)}
          onError={() => setHasError(true)}
          style={style}
          className={`${className} transition-opacity duration-150 ${
            isLoaded ? "opacity-100" : "opacity-0"
          }`}
        />
      ) : null}
    </div>
  );
};
