import { useState } from "react";
import { ImagePlus, RefreshCw, Wand2 } from "lucide-react";
import { ConvertSheet } from "@/components/convert-sheet";
import { LibraryPane } from "@/components/library-pane";
import { Button } from "@/components/ui/button";
import { pickFiles } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import { useLibrary } from "@/lib/use-library";

/** "Convert" tab: HEIC photos and iPhone videos (MOV/MP4) are added. */
export function ConvertWorkspace({ active }: { active: boolean }) {
  const lib = useLibrary("convert", active);
  const [convertOpen, setConvertOpen] = useState(false);
  const { photos, selected } = lib;
  const target = selected.size > 0 ? photos.filter((p) => selected.has(p.id)) : photos;
  const allSelected = photos.length > 0 && selected.size === photos.length;
  const videoCount = photos.filter((p) => p.kind === "video").length;
  const photoCount = photos.length - videoCount;
  const counts = [
    photoCount > 0 && `${photoCount} HEIC photo${photoCount === 1 ? "" : "s"}`,
    videoCount > 0 && `${videoCount} video${videoCount === 1 ? "" : "s"}`,
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <div className={active ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
      {photos.length > 0 && (
        <div className="flex flex-wrap items-center gap-2 border-b px-4 py-2">
          <p className="mr-auto text-sm text-muted-foreground">
            {counts} · {formatBytes(photos.reduce((s, p) => s + p.sizeBytes, 0))}
            {selected.size > 0 && ` · ${selected.size} selected`}
          </p>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => lib.setSelected(allSelected ? new Set() : new Set(photos.map((p) => p.id)))}
          >
            {allSelected ? "Select none" : "Select all"}
          </Button>
          <Button variant="outline" size="sm" onClick={async () => lib.addPaths(await pickFiles("convert"))} disabled={lib.loading}>
            <ImagePlus /> Add
          </Button>
          <Button size="sm" onClick={() => setConvertOpen(true)}>
            <Wand2 /> Convert {selected.size > 0 ? selected.size : "all"}
          </Button>
          <Button variant="ghost" size="icon" aria-label="Clear list" title="Clear list" onClick={lib.clear}>
            <RefreshCw />
          </Button>
        </div>
      )}

      <LibraryPane
        library={lib}
        dropTitle="Drop iPhone photos or a folder"
        dropDescription="Converts HEIC photos to JPEG, PNG or WebP, and MOV videos to MP4. Other files are listed separately and left untouched."
        skippedWhy="aren't HEIC photos or videos"
      />

      <ConvertSheet open={convertOpen} onOpenChange={setConvertOpen} photos={target} />
    </div>
  );
}
