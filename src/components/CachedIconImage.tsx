import { memo, useState } from "react";
import { Image as ImageIcon } from "lucide-react";

export const CachedIconImage = memo(function CachedIconImage({
  src, alt, className = "size-10 object-contain",
}: { src: string; alt: string; className?: string }) {
  const [failed, setFailed] = useState<string>();
  const local = src.startsWith("data:") || src.startsWith("blob:");
  if (failed === src) return <ImageIcon className="size-5 text-zinc-400" aria-hidden />;
  return <img key={src} src={src} alt={alt} className={className} draggable={false}
    loading={local ? "eager" : "lazy"} decoding="async" onError={() => setFailed(src)} />;
});
