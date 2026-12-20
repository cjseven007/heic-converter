import { useState } from "react";
import { ImagePlus, Layers, RefreshCw } from "lucide-react";
import { BurstCleaner } from "@/components/burst-cleaner";
import { LibraryPane } from "@/components/library-pane";
import { Button } from "@/components/ui/button";
import { pickFiles } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import type { Photo } from "@/lib/types";
import { useLibrary } from "@/lib/use-library";

/** "Find similar" tab: any image the app can decode (HEIC, JPEG, PNG, WebP, GIF, BMP, TIFF). */
export function SimilarWorkspace({ active }: { active: boolean }) {
  const lib = useLibrary("similar", active);
  /** Images being cleaned; null = showing the list */
  const [cleaning, setCleaning] = useState<Photo[] | null>(null);
  const { photos, selected } = lib;
  const target = selected.size > 0 ? photos.filter((p) => selected.has(p.id)) : photos;
  const allSelected = photos.length > 0 && selected.size === photos.length;
  const inLibrary = new Set(photos.map((p) => p.id));

  return (
    <div className={active ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
      {cleaning ? (
        <BurstCleaner
          // Trashed images disappear from the cleaner too
          photos={cleaning.filter((p) => inLibrary.has(p.id))}
          onBack={() => setCleaning(null)}
          onTrashed={lib.remove}
          onRestored={lib.restore}
        />
      ) : (
        <>
          {photos.length > 0 && (
            <div className="flex flex-wrap items-center gap-2 border-b px-4 py-2">
              <p className="mr-auto text-sm text-muted-foreground">
                {photos.length} image{photos.length === 1 ? "" : "s"} · {formatBytes(photos.reduce((s, p) => s + p.sizeBytes, 0))}
                {selected.size > 0 && ` · ${selected.size} selected`}
              </p>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => lib.setSelected(allSelected ? new Set() : new Set(photos.map((p) => p.id)))}
              >
                {allSelected ? "Select none" : "Select all"}
              </Button>
              <Button variant="outline" size="sm" onClick={async () => lib.addPaths(await pickFiles("similar"))} disabled={lib.loading}>
                <ImagePlus /> Add
              </Button>
              <Button size="sm" onClick={() => setCleaning(target)} disabled={target.length < 2}>
                <Layers /> Find similar{selected.size > 0 ? ` in ${selected.size}` : ""}
              </Button>
              <Button variant="ghost" size="icon" aria-label="Clear list" title="Clear list" onClick={lib.clear}>
                <RefreshCw />
              </Button>
            </div>
          )}
          <LibraryPane
            library={lib}
            dropTitle="Drop a folder of photos"
            dropDescription="Finds bursts and near-duplicates so you can keep the best shot. Works with HEIC, JPEG, PNG, WebP, GIF, BMP and TIFF."
            skippedWhy="aren't supported images"
          />
        </>
      )}
    </div>
  );
}
