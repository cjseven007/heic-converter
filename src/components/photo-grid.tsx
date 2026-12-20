import { useState } from "react";
import { Check } from "lucide-react";
import { Thumb } from "@/components/thumb";
import { formatBytes } from "@/lib/format";
import type { Photo } from "@/lib/types";
import { cn } from "@/lib/utils";

interface PhotoGridProps {
  photos: Photo[];
  selected: Set<string>;
  onSelectedChange: (selected: Set<string>) => void;
  /** Open the photo in the full-size viewer */
  onOpen: (index: number) => void;
}

/** Click a photo to view it full size. Select with the circle in the corner,
 *  Ctrl/⌘-click to toggle, Shift-click to select a range. */
export function PhotoGrid({ photos, selected, onSelectedChange, onOpen }: PhotoGridProps) {
  const [anchor, setAnchor] = useState<number | null>(null);
  const selecting = selected.size > 0;

  const toggle = (index: number, range: boolean) => {
    const next = new Set(selected);
    if (range && anchor !== null) {
      const [from, to] = anchor < index ? [anchor, index] : [index, anchor];
      photos.slice(from, to + 1).forEach((p) => next.add(p.id));
    } else {
      const id = photos[index].id;
      if (next.has(id)) next.delete(id);
      else next.add(id);
      setAnchor(index);
    }
    onSelectedChange(next);
  };

  return (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-3 p-4">
      {photos.map((photo, i) => {
        const isSelected = selected.has(photo.id);
        return (
          <div
            key={photo.id}
            role="button"
            tabIndex={0}
            onClick={(e) => {
              if (e.shiftKey || e.ctrlKey || e.metaKey) toggle(i, e.shiftKey);
              else onOpen(i);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") onOpen(i);
              if (e.key === " ") {
                e.preventDefault();
                toggle(i, e.shiftKey);
              }
            }}
            title={photo.kind === "video" ? "Click to play" : "Click to view full size"}
            className={cn(
              "group relative cursor-zoom-in overflow-hidden rounded-lg border bg-muted outline-none",
              "focus-visible:ring-2 focus-visible:ring-ring",
              isSelected && "ring-2 ring-primary"
            )}
          >
            <Thumb
              photoId={photo.id}
              alt={photo.name}
              className="aspect-square w-full"
              video={photo.kind === "video" ? { durationMs: photo.durationMs, livePhoto: photo.livePhoto } : undefined}
            />
            <div className="pointer-events-none absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/70 to-transparent p-2 text-xs text-white">
              <div className="truncate font-medium">{photo.name}</div>
              <div className="opacity-80">{formatBytes(photo.sizeBytes)}</div>
            </div>
            <button
              type="button"
              aria-label={isSelected ? `Deselect ${photo.name}` : `Select ${photo.name}`}
              aria-pressed={isSelected}
              onClick={(e) => {
                e.stopPropagation();
                toggle(i, e.shiftKey);
              }}
              className={cn(
                "absolute top-2 left-2 flex size-6 cursor-pointer items-center justify-center rounded-full border-2 border-white shadow transition-opacity",
                isSelected
                  ? "bg-primary text-primary-foreground"
                  : cn("bg-black/30 hover:bg-black/50", selecting ? "opacity-100" : "opacity-0 group-hover:opacity-100")
              )}
            >
              {isSelected && <Check className="size-3.5" />}
            </button>
          </div>
        );
      })}
    </div>
  );
}
