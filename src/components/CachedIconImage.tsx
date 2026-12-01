import { memo, useState } from "react";
import { Image as ImageIcon } from "lucide-react";

export const CachedIconImage = memo(function CachedIconImage({
  src, alt, className = "size-10 object-contain",
}: { src: string; alt: string; className?: string }) {
  const [failed, setFailed] = useState<string>();
  const [loaded, setLoaded] = useState<string>();
  const local = src.startsWith("data:") || src.startsWith("blob:");
  if (failed === src) return <span className={className + " grid place-items-center"}><ImageIcon className="size-5 text-zinc-500" aria-hidden /></span>;
  if (local) return <img src={src} alt={alt} className={className} draggable={false} onError={() => setFailed(src)} />;
  const pending = loaded !== src;
  return (
    <span className={className + " relative block"}>
      {pending && <span className="absolute inset-1 rounded-md bg-zinc-200 motion-safe:animate-pulse dark:bg-zinc-800" aria-hidden />}
      <img key={src} src={src} alt={alt} className={"size-full object-contain" + (pending ? " opacity-0" : "")} draggable={false}
        loading="lazy" decoding="async" onLoad={() => setLoaded(src)} onError={() => setFailed(src)} />
    </span>
  );
});
