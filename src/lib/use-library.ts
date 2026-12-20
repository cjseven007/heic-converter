import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { onFileDrop, scanPaths } from "@/lib/api";
import type { Photo, ScanMode, SkippedFile } from "@/lib/types";

/** The files one tab is working with. Each tab (converter, find similar) has its own. */
export function useLibrary(mode: ScanMode, active: boolean) {
  const [photos, setPhotos] = useState<Photo[]>([]);
  const [skipped, setSkipped] = useState<SkippedFile[]>([]);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [loading, setLoading] = useState(false);
  const [hovering, setHovering] = useState(false);
  const [skippedOpen, setSkippedOpen] = useState(false);

  const addPaths = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) return;
      setLoading(true);
      try {
        const found = await scanPaths(paths, mode);
        setPhotos((prev) => {
          const seen = new Set(prev.map((p) => p.id));
          return [...prev, ...found.photos.filter((p) => !seen.has(p.id))];
        });
        setSkipped((prev) => {
          const seen = new Set(prev.map((s) => s.path));
          return [...prev, ...found.skipped.filter((s) => !seen.has(s.path))];
        });
        if (found.photos.length === 0) {
          const n = found.skipped.length;
          toast.info(mode === "convert" ? "No HEIC photos or videos found" : "No images found", {
            description: n > 0 ? `${n} other file${n === 1 ? " was" : "s were"} skipped.` : undefined,
            action: n > 0 ? { label: "View", onClick: () => setSkippedOpen(true) } : undefined,
          });
        }
      } catch (err) {
        toast.error(`Couldn't read those files: ${String(err)}`);
      } finally {
        setLoading(false);
      }
    },
    [mode]
  );

  // Native drag & drop goes to whichever tab is showing
  useEffect(() => {
    if (!active) return;
    let unlisten: (() => void) | undefined;
    let disposed = false;
    onFileDrop({ onHover: setHovering, onDrop: addPaths }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
      setHovering(false);
    };
  }, [active, addPaths]);

  const remove = useCallback((ids: string[]) => {
    const gone = new Set(ids);
    setPhotos((prev) => prev.filter((p) => !gone.has(p.id)));
    setSelected((prev) => new Set([...prev].filter((id) => !gone.has(id))));
  }, []);

  const restore = useCallback((restored: Photo[]) => {
    setPhotos((prev) => {
      const seen = new Set(prev.map((p) => p.id));
      return [...prev, ...restored.filter((p) => !seen.has(p.id))].sort((a, b) => a.id.localeCompare(b.id));
    });
  }, []);

  const clear = useCallback(() => {
    setPhotos([]);
    setSkipped([]);
    setSelected(new Set());
  }, []);

  return {
    mode,
    photos,
    skipped,
    selected,
    setSelected,
    loading,
    hovering,
    skippedOpen,
    setSkippedOpen,
    addPaths,
    remove,
    restore,
    clear,
  };
}

export type Library = ReturnType<typeof useLibrary>;
