import { useState } from "react";
import { FileX2 } from "lucide-react";
import { DropZone } from "@/components/drop-zone";
import { PhotoGrid } from "@/components/photo-grid";
import { PhotoViewer } from "@/components/photo-viewer";
import { SkippedSheet } from "@/components/skipped-sheet";
import { pickFiles, pickFolder } from "@/lib/api";
import type { Library } from "@/lib/use-library";

interface LibraryPaneProps {
  library: Library;
  dropTitle: string;
  dropDescription: string;
  /** e.g. "aren't HEIC" / "aren't supported images" */
  skippedWhy: string;
}

/** Drop zone or grid of a tab's files, the "N files weren't added" banner and list,
 *  and the full-size viewer (click any photo). */
export function LibraryPane({ library: lib, dropTitle, dropDescription, skippedWhy }: LibraryPaneProps) {
  const [viewerIndex, setViewerIndex] = useState<number | null>(null);
  const n = lib.skipped.length;

  return (
    <main className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      {n > 0 && lib.photos.length > 0 && (
        <button
          type="button"
          onClick={() => lib.setSkippedOpen(true)}
          className="mx-4 mt-3 flex items-center gap-2 rounded-lg border border-dashed px-3 py-2 text-left text-sm text-muted-foreground hover:bg-muted/50"
        >
          <FileX2 className="size-4 shrink-0" />
          {n} file{n === 1 ? " wasn't" : "s weren't"} added because {n === 1 ? "it" : "they"} {skippedWhy}
          <span className="ml-auto font-medium text-foreground underline-offset-2 hover:underline">View list</span>
        </button>
      )}

      {lib.photos.length === 0 ? (
        <DropZone
          title={dropTitle}
          description={dropDescription}
          hovering={lib.hovering}
          loading={lib.loading}
          skippedCount={n}
          onShowSkipped={() => lib.setSkippedOpen(true)}
          onPickFiles={async () => lib.addPaths(await pickFiles(lib.mode))}
          onPickFolder={async () => {
            const dir = await pickFolder();
            if (dir) lib.addPaths([dir]);
          }}
        />
      ) : (
        <PhotoGrid
          photos={lib.photos}
          selected={lib.selected}
          onSelectedChange={lib.setSelected}
          onOpen={setViewerIndex}
        />
      )}

      <SkippedSheet open={lib.skippedOpen} onOpenChange={lib.setSkippedOpen} files={lib.skipped} />

      {viewerIndex !== null && lib.photos.length > 0 && (
        <PhotoViewer
          photos={lib.photos}
          index={Math.min(viewerIndex, lib.photos.length - 1)}
          onIndexChange={setViewerIndex}
          onClose={() => setViewerIndex(null)}
        />
      )}
    </main>
  );
}
