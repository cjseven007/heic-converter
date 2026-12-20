import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AlertTriangle, ArrowLeft, Ban, Check, Info, Layers, Loader2, RotateCcw, Star, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { PhotoViewer } from "@/components/photo-viewer";
import { Thumb } from "@/components/thumb";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { cancelSimilar, findSimilar, restorePhotos, trashPhotos } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import { STRICTNESS, type Photo, type SimilarGroup, type Strictness } from "@/lib/types";
import { cn } from "@/lib/utils";

interface BurstCleanerProps {
  /** Photos to look through (the selection, or the whole library) */
  photos: Photo[];
  onBack: () => void;
  /** Photos that were moved to the trash, so the library can drop them */
  onTrashed: (photoIds: string[]) => void;
  /** Photos put back by Undo */
  onRestored: (photos: Photo[]) => void;
}

type Mark = "keep" | "delete";
type Status = { kind: "analysing"; done: number; total: number } | { kind: "done"; failed: number } | { kind: "error"; message: string };

export function BurstCleaner({ photos, onBack, onTrashed, onRestored }: BurstCleanerProps) {
  const [strictness, setStrictness] = useState<Strictness>("normal");
  const [ignoreTime, setIgnoreTime] = useState(false);
  const [status, setStatus] = useState<Status>({ kind: "analysing", done: 0, total: photos.length });
  const [groups, setGroups] = useState<SimilarGroup[]>([]);
  const [marks, setMarks] = useState<Map<string, Mark>>(new Map());
  const [includeVideos, setIncludeVideos] = useState(true);
  const [trashing, setTrashing] = useState(false);
  const [viewer, setViewer] = useState<{ group: number; index: number } | null>(null);
  const runId = useRef(0);

  const byId = useMemo(() => new Map(photos.map((p) => [p.id, p])), [photos]);
  // Analyse only the photos we were given at the start; trashing shouldn't re-run it
  const initialIds = useRef(photos.map((p) => p.id));

  // (Re)run grouping whenever the settings change. Analysis results are cached on
  // disk, so only the first run over a folder has to decode every photo.
  useEffect(() => {
    const id = ++runId.current;
    const s = STRICTNESS[strictness];
    setStatus({ kind: "analysing", done: 0, total: initialIds.current.length });
    findSimilar(
      initialIds.current,
      { maxDistance: s.maxDistance, windowSeconds: ignoreTime ? null : s.windowSeconds },
      (e) => {
        if (id !== runId.current) return; // a newer run started
        if (e.event === "progress") setStatus({ kind: "analysing", ...e.data });
        else if (e.event === "cancelled") onBack();
        else {
          setGroups(e.data.groups);
          setMarks(defaultMarks(e.data.groups));
          setStatus({ kind: "done", failed: e.data.failed });
        }
      }
    ).catch((err) => id === runId.current && setStatus({ kind: "error", message: String(err) }));
    // eslint-disable-next-line react-hooks/exhaustive-deps -- onBack only matters for cancel
  }, [strictness, ignoreTime]);

  // Hide photos that are no longer in the library (trashed)
  const visibleGroups = useMemo(
    () =>
      groups
        .map((g) => ({ ...g, photos: g.photos.filter((p) => byId.has(p.id)) }))
        .filter((g) => g.photos.length >= 2),
    [groups, byId]
  );

  const toDelete = visibleGroups.flatMap((g) => g.photos.filter((p) => marks.get(p.id) === "delete").map((p) => p.id));
  const deleteBytes = toDelete.reduce((sum, id) => sum + (byId.get(id)?.sizeBytes ?? 0), 0);
  const keepCount = visibleGroups.reduce((n, g) => n + g.photos.filter((p) => marks.get(p.id) !== "delete").length, 0);
  const allDeletedGroups = visibleGroups.filter((g) => g.photos.every((p) => marks.get(p.id) === "delete")).length;

  const setMark = (id: string, mark: Mark) => setMarks((m) => new Map(m).set(id, mark));
  const toggle = (id: string) => setMark(id, marks.get(id) === "delete" ? "keep" : "delete");
  const setGroup = (g: SimilarGroup, keepBestOnly: boolean) =>
    setMarks((m) => {
      const next = new Map(m);
      g.photos.forEach((p) => next.set(p.id, keepBestOnly && p.id !== g.bestId ? "delete" : "keep"));
      return next;
    });

  const moveToTrash = useCallback(async () => {
    if (toDelete.length === 0) return;
    setTrashing(true);
    const trashedPhotos = toDelete.map((id) => byId.get(id)!).filter(Boolean);
    try {
      const result = await trashPhotos(toDelete, includeVideos);
      const trashedSet = new Set(result.trashed);
      const gone = trashedPhotos.filter((p) => trashedSet.has(p.id));
      onTrashed(gone.map((p) => p.id));

      if (result.failed.length > 0) {
        toast.error(`${result.failed.length} file(s) couldn't be moved to the trash`, {
          description: result.failed[0].error,
        });
      }
      const videos = result.trashed.length - gone.length;
      const message = `Moved ${gone.length} photo${gone.length === 1 ? "" : "s"}${
        videos > 0 ? ` and ${videos} Live Photo video${videos === 1 ? "" : "s"}` : ""
      } to the trash`;
      toast.success(message, {
        description: `Freed ${formatBytes(gone.reduce((s, p) => s + p.sizeBytes, 0))}`,
        duration: 12_000,
        action: result.canUndo
          ? {
              label: "Undo",
              onClick: async () => {
                try {
                  const n = await restorePhotos(result.trashed);
                  onRestored(gone);
                  toast.success(`Restored ${n} file${n === 1 ? "" : "s"}`);
                } catch (err) {
                  toast.error(`Couldn't restore: ${String(err)}`);
                }
              },
            }
          : undefined,
      });
      if (!result.canUndo) toast.info("To undo, open the Trash in Finder and use Put Back.");
    } catch (err) {
      toast.error(`Couldn't move to trash: ${String(err)}`);
    } finally {
      setTrashing(false);
    }
  }, [toDelete, byId, includeVideos, onTrashed, onRestored]);

  const viewerPhotos = viewer ? visibleGroups[viewer.group]?.photos.map((p) => byId.get(p.id)!) ?? [] : [];

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {/* Toolbar */}
      <div className="flex flex-wrap items-center gap-3 border-b px-4 py-2">
        <Button variant="ghost" size="sm" onClick={onBack}>
          <ArrowLeft /> Library
        </Button>
        <div className="flex items-center gap-2 font-medium">
          <Layers className="size-4" /> Burst cleaner
        </div>
        <div className="ml-auto flex items-center gap-4">
          <div className="flex items-center gap-2">
            <Label className="text-muted-foreground">Match</Label>
            <Select value={strictness} onValueChange={(v) => setStrictness(v as Strictness)}>
              <SelectTrigger className="w-28">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {(Object.keys(STRICTNESS) as Strictness[]).map((k) => (
                  <SelectItem key={k} value={k}>
                    {STRICTNESS[k].label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <div className="flex items-center gap-2">
            <Switch id="ignore-time" checked={ignoreTime} onCheckedChange={setIgnoreTime} />
            <Label htmlFor="ignore-time" className="text-muted-foreground">
              Ignore time taken
            </Label>
          </div>
        </div>
      </div>

      {/* Body */}
      <div className="min-h-0 flex-1 overflow-y-auto">
        {status.kind === "analysing" && (
          <div className="mx-auto mt-24 max-w-sm space-y-3 text-center">
            <Loader2 className="mx-auto size-6 animate-spin text-muted-foreground" />
            <p className="font-medium">
              Looking for similar photos… {status.done} / {status.total}
            </p>
            <Progress value={status.total ? (status.done / status.total) * 100 : 0} />
            <p className="text-xs text-muted-foreground">
              The first time, every photo has to be decoded. After that it's instant.
            </p>
            <Button variant="outline" size="sm" onClick={() => cancelSimilar()}>
              <Ban /> Cancel
            </Button>
          </div>
        )}

        {status.kind === "error" && (
          <p className="mt-24 text-center text-destructive">Something went wrong: {status.message}</p>
        )}

        {status.kind === "done" && visibleGroups.length === 0 && (
          <div className="mx-auto mt-24 max-w-sm space-y-2 text-center">
            <Check className="mx-auto size-8 text-green-600" />
            <p className="font-medium">No similar photos found</p>
            <p className="text-sm text-muted-foreground">
              {strictness !== "loose"
                ? 'Try "Loose" matching, or turn on "Ignore time taken".'
                : "Nothing here looks like a burst."}
            </p>
          </div>
        )}

        {status.kind === "done" && visibleGroups.length > 0 && (
          <div className="space-y-4 p-4">
            <p className="flex items-start gap-2 rounded-lg bg-muted/60 px-3 py-2 text-xs text-muted-foreground">
              <Info className="mt-0.5 size-3.5 shrink-0" />
              <span>
                <Star className="inline size-3 fill-amber-500 text-amber-500" /> <b>Sharpest</b> is picked
                automatically: the app measures fine detail (edges), counting the centre of the frame double because
                that's usually where the subject is, and lowers the score for blown-out highlights or crushed shadows.
                It can't tell whether someone blinked. Click a photo to check it full size (press <b>1</b> for 100%,{" "}
                <b>K</b> keep, <b>D</b> delete).
              </span>
            </p>
            {status.failed > 0 && (
              <p className="text-xs text-amber-600">{status.failed} photo(s) couldn't be analysed and were left out.</p>
            )}
            {visibleGroups.map((g, gi) => (
              <section key={g.photos[0].id} className="rounded-xl border p-3">
                <div className="mb-2 flex items-center gap-2 text-sm">
                  <span className="font-medium">Group {gi + 1}</span>
                  <span className="text-muted-foreground">
                    {g.photos.length} photos
                    {g.spanSeconds > 0 && ` · taken over ${formatSpan(g.spanSeconds)}`}
                  </span>
                  <div className="ml-auto flex gap-1">
                    <Button variant="ghost" size="sm" onClick={() => setGroup(g, true)}>
                      Keep best only
                    </Button>
                    <Button variant="ghost" size="sm" onClick={() => setGroup(g, false)}>
                      Keep all
                    </Button>
                  </div>
                </div>
                <div className="flex gap-3 overflow-x-auto pb-1">
                  {g.photos.map((p, pi) => {
                    const photo = byId.get(p.id)!;
                    const deleting = marks.get(p.id) === "delete";
                    return (
                      <div
                        key={p.id}
                        role="button"
                        tabIndex={0}
                        onClick={() => setViewer({ group: gi, index: pi })}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") setViewer({ group: gi, index: pi });
                          if (e.key === " " || e.key.toLowerCase() === "x") {
                            e.preventDefault();
                            toggle(p.id);
                          }
                        }}
                        title="Click to view full size"
                        className={cn(
                          "group relative w-40 shrink-0 cursor-zoom-in overflow-hidden rounded-lg text-left outline-none ring-2 transition",
                          "focus-visible:ring-ring",
                          deleting ? "ring-red-500/80" : "ring-green-600"
                        )}
                      >
                        <Thumb
                          photoId={p.id}
                          alt={photo.name}
                          className={cn("aspect-[3/4] w-full transition", deleting && "opacity-40 grayscale")}
                        />
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            toggle(p.id);
                          }}
                          title={deleting ? "Marked for deletion: click to keep" : "Kept: click to mark for deletion"}
                          className={cn(
                            "absolute top-2 left-2 flex cursor-pointer items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium text-white shadow hover:brightness-110",
                            deleting ? "bg-red-600" : "bg-green-600"
                          )}
                        >
                          {deleting ? <Trash2 className="size-3" /> : <Check className="size-3" />}
                          {deleting ? "Delete" : "Keep"}
                        </button>
                        {p.id === g.bestId && (
                          <span className="absolute top-2 right-2 flex items-center gap-1 rounded-full bg-amber-500 px-2 py-0.5 text-xs font-medium text-white">
                            <Star className="size-3 fill-current" /> Sharpest
                          </span>
                        )}
                        <div className="pointer-events-none absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/70 to-transparent p-2 text-xs text-white">
                          <div className="truncate">{photo.name}</div>
                          <div className="mt-1 h-1 overflow-hidden rounded-full bg-white/30" title="Sharpness">
                            <div className="h-full bg-white" style={{ width: `${Math.round(p.sharpness * 100)}%` }} />
                          </div>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </section>
            ))}
          </div>
        )}
      </div>

      {/* Summary bar */}
      {status.kind === "done" && visibleGroups.length > 0 && (
        <div className="flex flex-wrap items-center gap-4 border-t bg-background px-4 py-3">
          <div className="text-sm">
            <span className="font-medium">
              Delete {toDelete.length} photo{toDelete.length === 1 ? "" : "s"}
            </span>
            <span className="text-muted-foreground">
              {" "}
              · frees {formatBytes(deleteBytes)} · keeping {keepCount}
            </span>
            {allDeletedGroups > 0 && (
              <p className="flex items-center gap-1 text-xs text-amber-600">
                <AlertTriangle className="size-3" />
                {allDeletedGroups} group{allDeletedGroups === 1 ? " has" : "s have"} every photo marked for deletion
              </p>
            )}
          </div>
          <div className="ml-auto flex items-center gap-4">
            <div className="flex items-center gap-2">
              <Switch id="live-videos" checked={includeVideos} onCheckedChange={setIncludeVideos} />
              <Label htmlFor="live-videos" className="text-muted-foreground">
                Also delete Live Photo videos
              </Label>
            </div>
            <Button variant="outline" size="sm" onClick={() => setMarks(defaultMarks(visibleGroups))}>
              <RotateCcw /> Reset
            </Button>
            <Button variant="destructive" onClick={moveToTrash} disabled={trashing || toDelete.length === 0}>
              {trashing ? <Loader2 className="animate-spin" /> : <Trash2 />}
              Move {toDelete.length} to Trash
            </Button>
          </div>
        </div>
      )}

      {viewer && viewerPhotos.length > 0 && (
        <PhotoViewer
          photos={viewerPhotos}
          index={Math.min(viewer.index, viewerPhotos.length - 1)}
          onIndexChange={(index) => setViewer((v) => v && { ...v, index })}
          onClose={() => setViewer(null)}
          actions={(photo) => {
            const deleting = marks.get(photo.id) === "delete";
            const isBest = visibleGroups[viewer.group]?.bestId === photo.id;
            return (
              <div className="mr-2 flex items-center gap-1">
                {isBest && (
                  <span className="mr-1 flex items-center gap-1 rounded-full bg-amber-500 px-2 py-0.5 text-xs font-medium">
                    <Star className="size-3 fill-current" /> Sharpest
                  </span>
                )}
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setMark(photo.id, "keep")}
                  className={cn(!deleting && "bg-green-600 hover:bg-green-600/90")}
                  title="Keep (K)"
                >
                  <Check /> Keep
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setMark(photo.id, "delete")}
                  className={cn(deleting && "bg-red-600 hover:bg-red-600/90")}
                  title="Delete (D)"
                >
                  <Trash2 /> Delete
                </Button>
              </div>
            );
          }}
          onKey={(key, photo) => {
            if (key.toLowerCase() === "k") setMark(photo.id, "keep");
            else if (key.toLowerCase() === "d") setMark(photo.id, "delete");
            else return false;
            return true;
          }}
        />
      )}
    </div>
  );
}

/** Keep the sharpest photo of each group, mark the rest for deletion. */
function defaultMarks(groups: SimilarGroup[]): Map<string, Mark> {
  const m = new Map<string, Mark>();
  for (const g of groups) for (const p of g.photos) m.set(p.id, p.id === g.bestId ? "keep" : "delete");
  return m;
}

function formatSpan(seconds: number) {
  return seconds < 60 ? `${seconds.toFixed(seconds < 10 ? 1 : 0)} s` : `${Math.round(seconds / 60)} min`;
}
