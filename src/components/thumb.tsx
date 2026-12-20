import { useState } from "react";
import { ImageOff, Play } from "lucide-react";
import { GRID_SIZE, previewUrl } from "@/lib/api";
import { formatDuration } from "@/lib/format";
import { cn } from "@/lib/utils";

interface ThumbProps {
  photoId: string;
  alt: string;
  className?: string;
  /** For videos: shows a play icon, the duration and a "Live" tag for Live Photos */
  video?: { durationMs?: number; livePhoto?: boolean };
}

/** Grid-size thumbnail: shimmer while Rust decodes it, fade in when ready,
 *  and a clear icon if the file can't be decoded (e.g. 10-bit HEIC). */
export function Thumb({ photoId, alt, className, video }: ThumbProps) {
  const [state, setState] = useState<"loading" | "loaded" | "error">("loading");
  return (
    <div className={cn("relative overflow-hidden bg-muted", state === "loading" && "animate-pulse", className)}>
      {state === "error" ? (
        <div className="absolute inset-0 flex flex-col items-center justify-center gap-1 text-xs text-muted-foreground">
          <ImageOff className="size-5" />
          Can't preview
        </div>
      ) : (
        <img
          src={previewUrl(photoId, GRID_SIZE)}
          alt={alt}
          loading="lazy"
          decoding="async"
          draggable={false}
          onLoad={() => setState("loaded")}
          onError={() => setState("error")}
          className={cn(
            "h-full w-full object-cover transition-opacity duration-300",
            state === "loaded" ? "opacity-100" : "opacity-0"
          )}
        />
      )}
      {video && (
        <>
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
            <span className="rounded-full bg-black/45 p-2 text-white backdrop-blur-sm">
              <Play className="size-4 fill-current" />
            </span>
          </div>
          <div className="pointer-events-none absolute top-2 right-2 flex gap-1 text-[11px] font-medium text-white">
            {video.livePhoto && <span className="rounded bg-black/55 px-1.5 py-0.5">LIVE</span>}
            {video.durationMs != null && (
              <span className="rounded bg-black/55 px-1.5 py-0.5 tabular-nums">{formatDuration(video.durationMs)}</span>
            )}
          </div>
        </>
      )}
    </div>
  );
}
