import { FolderOpen, ImagePlus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

interface DropZoneProps {
  title: string;
  description: string;
  hovering: boolean;
  loading: boolean;
  /** Files from an earlier drop that weren't HEIC */
  skippedCount: number;
  onShowSkipped: () => void;
  onPickFiles: () => void;
  onPickFolder: () => void;
}

export function DropZone({
  title,
  description,
  hovering,
  loading,
  skippedCount,
  onShowSkipped,
  onPickFiles,
  onPickFolder,
}: DropZoneProps) {
  return (
    <div className="flex flex-1 items-center justify-center p-8">
      <div
        className={cn(
          "flex w-full max-w-xl flex-col items-center gap-6 rounded-2xl border-2 border-dashed p-12 text-center transition-colors",
          hovering ? "border-primary bg-primary/5" : "border-muted-foreground/25"
        )}
      >
        <div className="rounded-full bg-muted p-4">
          <ImagePlus className="size-8 text-muted-foreground" />
        </div>
        <div className="space-y-1">
          <h2 className="text-xl font-semibold">
            {hovering ? "Drop to add" : title}
          </h2>
          <p className="text-sm text-muted-foreground">{description}</p>
        </div>
        <div className="flex gap-3">
          <Button onClick={onPickFiles} disabled={loading}>
            <ImagePlus /> Choose photos
          </Button>
          <Button variant="outline" onClick={onPickFolder} disabled={loading}>
            <FolderOpen /> Choose folder
          </Button>
        </div>
        {loading && <p className="text-sm text-muted-foreground">Scanning…</p>}
        {!loading && skippedCount > 0 && (
          <Button variant="link" size="sm" onClick={onShowSkipped}>
            {skippedCount} file{skippedCount === 1 ? " was" : "s were"} skipped. View list
          </Button>
        )}
      </div>
    </div>
  );
}
