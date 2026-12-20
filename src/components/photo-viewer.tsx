import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { ChevronLeft, ChevronRight, Info, MapPin, X, ZoomIn, ZoomOut } from "lucide-react";
import { Button } from "@/components/ui/button";
import { GRID_SIZE, VIEWER_SIZE, getPhotoInfo, openExternal, previewUrl } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import type { Photo, PhotoInfo } from "@/lib/types";
import { cn } from "@/lib/utils";
import { VideoInfoPanel, VideoStage } from "@/components/video-stage";

interface PhotoViewerProps {
  photos: Photo[];
  index: number;
  onIndexChange: (index: number) => void;
  onClose: () => void;
  /** Extra buttons for the top bar (e.g. Keep / Delete in the burst cleaner) */
  actions?: (photo: Photo) => React.ReactNode;
  /** Extra keyboard shortcuts; return true if the key was handled */
  onKey?: (key: string, photo: Photo) => boolean;
}

type Zoom = { scale: number; x: number; y: number };
const FIT: Zoom = { scale: 1, x: 0, y: 0 };

/** Full-screen viewer. Keys: ←/→ navigate, 1 = actual size (100%), +/- zoom, 0 fit,
 *  I info, Esc close. Mouse: wheel zooms around the cursor, drag pans, double-click
 *  toggles between fit and actual size. */
export function PhotoViewer({ photos, index, onIndexChange, onClose, actions, onKey }: PhotoViewerProps) {
  const photo = photos[index];
  const isVideo = photo?.kind === "video";
  const [showInfo, setShowInfo] = useState(() => localStorageGet("viewer.info") === "1");
  const [zoom, setZoom] = useState<Zoom>(FIT);
  const [info, setInfo] = useState<PhotoInfo | null>(null);
  /** On-screen pixels per image pixel when fitted (e.g. 0.18 for a 24 MP photo) */
  const [fitScale, setFitScale] = useState(1);
  /** Zoom factor (relative to fit) that shows the photo at 100% */
  const actualSize = Math.max(1, 1 / fitScale);
  const maxZoom = Math.max(8, actualSize * 2);

  useEffect(() => {
    if (!photo || photo.kind === "video") return;
    let cancelled = false;
    setInfo(null);
    getPhotoInfo(photo.id)
      .then((i) => !cancelled && setInfo(i))
      .catch(() => !cancelled && setInfo({ sizeBytes: photo.sizeBytes }));
    return () => {
      cancelled = true;
    };
  }, [photo]);

  const go = useCallback(
    (delta: number) => {
      const next = Math.min(Math.max(index + delta, 0), photos.length - 1);
      if (next !== index) {
        setZoom(FIT);
        onIndexChange(next);
      }
    },
    [index, photos.length, onIndexChange]
  );

  const zoomTo = useCallback(
    (scale: number) =>
      setZoom((z) => {
        const s = clamp(scale, 1, maxZoom);
        return s === 1 ? FIT : { scale: s, x: (z.x * s) / z.scale, y: (z.y * s) / z.scale };
      }),
    [maxZoom]
  );

  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      // Let the video player handle its own keys (arrows seek, space pauses)
      if (e.target instanceof HTMLVideoElement && e.key !== "Escape") return;
      if (photo && onKey?.(e.key, photo)) return;
      if (e.key === "Escape") onClose();
      else if (e.key === "ArrowRight") go(1);
      else if (e.key === "ArrowLeft") go(-1);
      else if (e.key === "+" || e.key === "=") zoomTo(zoom.scale * 1.5);
      else if (e.key === "-") zoomTo(zoom.scale / 1.5);
      else if (e.key === "0") setZoom(FIT);
      else if (e.key === "1") setZoom({ scale: actualSize, x: 0, y: 0 });
      else if (e.key.toLowerCase() === "i") setShowInfo((s) => !s);
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [go, zoomTo, onClose, onKey, photo, zoom.scale, actualSize]);

  useEffect(() => localStorageSet("viewer.info", showInfo ? "1" : "0"), [showInfo]);

  // Warm up the neighbours so arrow keys feel instant
  useEffect(() => {
    for (const n of [photos[index + 1], photos[index - 1]]) {
      if (n && n.kind !== "video") new Image().src = previewUrl(n.id, VIEWER_SIZE);
    }
  }, [index, photos]);

  if (!photo) return null;
  const percent = Math.round(zoom.scale * fitScale * 100);

  return (
    <div className="fixed inset-0 z-50 flex flex-col bg-black text-white">
      <div className="flex items-center justify-between gap-2 p-3">
        <div className="min-w-0 truncate text-sm">
          <span className="font-medium">{photo.name}</span>
          <span className="ml-2 opacity-60">
            {formatBytes(photo.sizeBytes)} · {index + 1} / {photos.length}
          </span>
        </div>
        <div className="flex items-center gap-1">
          {actions?.(photo)}
          {!isVideo && (
          <>
          <Button variant="ghost" size="icon" onClick={() => zoomTo(zoom.scale / 1.5)} aria-label="Zoom out" disabled={zoom.scale === 1}>
            <ZoomOut />
          </Button>
          <button
            type="button"
            className="w-20 text-center text-xs tabular-nums opacity-80 hover:opacity-100"
            onClick={() => setZoom(FIT)}
            title="Fit to window (0)"
          >
            {zoom.scale === 1 ? `Fit · ${percent}%` : `${percent}%`}
          </button>
          <Button variant="ghost" size="icon" onClick={() => zoomTo(zoom.scale * 1.5)} aria-label="Zoom in" disabled={zoom.scale >= maxZoom}>
            <ZoomIn />
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => setZoom({ scale: actualSize, x: 0, y: 0 })}
            title="Actual size: one image pixel per screen pixel (1)"
            className={cn(Math.abs(zoom.scale - actualSize) < 0.01 && "bg-white/15")}
          >
            100%
          </Button>
          </>
          )}
          <Button
            variant="ghost"
            size="icon"
            onClick={() => setShowInfo((s) => !s)}
            aria-label="Photo info"
            aria-pressed={showInfo}
            className={cn(showInfo && "bg-white/15")}
          >
            <Info />
          </Button>
          <Button variant="ghost" size="icon" onClick={onClose} aria-label="Close viewer">
            <X />
          </Button>
        </div>
      </div>

      <div className="flex min-h-0 flex-1">
        <div className="relative min-w-0 flex-1">
          {isVideo ? (
            <VideoStage key={photo.id} photo={photo} />
          ) : (
          <Stage
            key={photo.id}
            photo={photo}
            fullSize={info?.width && info.height ? [info.width, info.height] : null}
            zoom={zoom}
            setZoom={setZoom}
            maxZoom={maxZoom}
            actualSize={actualSize}
            onFitScale={setFitScale}
          />
          )}
          <Button
            variant="ghost"
            size="icon"
            className="absolute top-1/2 left-3 -translate-y-1/2 bg-black/30"
            disabled={index === 0}
            onClick={() => go(-1)}
            aria-label="Previous photo"
          >
            <ChevronLeft />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            className="absolute top-1/2 right-3 -translate-y-1/2 bg-black/30"
            disabled={index === photos.length - 1}
            onClick={() => go(1)}
            aria-label="Next photo"
          >
            <ChevronRight />
          </Button>
        </div>
        {showInfo && (isVideo ? <VideoInfoPanel photo={photo} /> : <InfoPanel photo={photo} info={info} />)}
      </div>
    </div>
  );
}

/** The image area. Remounted per photo (key) so loading state resets cleanly. */
function Stage({
  photo,
  fullSize,
  zoom,
  setZoom,
  maxZoom,
  actualSize,
  onFitScale,
}: {
  photo: Photo;
  /** Real pixel size of the photo, if known */
  fullSize: [number, number] | null;
  zoom: Zoom;
  setZoom: React.Dispatch<React.SetStateAction<Zoom>>;
  maxZoom: number;
  actualSize: number;
  onFitScale: (s: number) => void;
}) {
  const stageRef = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x: number; y: number; ox: number; oy: number } | null>(null);
  const [dragging, setDragging] = useState(false);
  const [loaded, setLoaded] = useState<"none" | "fit" | "full">("none");
  const [failed, setFailed] = useState(false);
  /** Natural size of the screen-size image, used if the real size is unknown */
  const [previewSize, setPreviewSize] = useState<[number, number] | null>(null);
  // Only fetch full resolution once the user zooms past what the 2048 px image can show
  const wantFull = zoom.scale > 1.2;

  // Work out how much the photo is scaled down to fit the window
  useLayoutEffect(() => {
    const el = stageRef.current;
    const size = fullSize ?? previewSize;
    if (!el || !size) return;
    const update = () => {
      const r = el.getBoundingClientRect();
      onFitScale(Math.min(r.width / size[0], r.height / size[1], 1));
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, [fullSize, previewSize, onFitScale]);

  /** Zoom towards a point (stage coordinates relative to the centre) */
  const zoomAt = (target: number, px: number, py: number) =>
    setZoom((z) => {
      const scale = clamp(target, 1, maxZoom);
      if (scale === 1) return FIT;
      const k = scale / z.scale;
      return { scale, x: px - (px - z.x) * k, y: py - (py - z.y) * k };
    });

  const relative = (e: { clientX: number; clientY: number }) => {
    const r = stageRef.current!.getBoundingClientRect();
    return [e.clientX - r.left - r.width / 2, e.clientY - r.top - r.height / 2] as const;
  };

  const onWheel = (e: React.WheelEvent) => {
    const [px, py] = relative(e);
    zoomAt(zoom.scale * Math.exp(-e.deltaY * 0.0015), px, py);
  };

  const onDoubleClick = (e: React.MouseEvent) => {
    const [px, py] = relative(e);
    if (zoom.scale > 1) setZoom(FIT);
    else zoomAt(actualSize > 1.2 ? actualSize : 2.5, px, py);
  };

  const onPointerDown = (e: React.PointerEvent) => {
    if (zoom.scale === 1) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { x: e.clientX, y: e.clientY, ox: zoom.x, oy: zoom.y };
    setDragging(true);
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    setZoom((z) => ({ ...z, x: d.ox + e.clientX - d.x, y: d.oy + e.clientY - d.y }));
  };
  const onPointerUp = () => {
    drag.current = null;
    setDragging(false);
  };

  const transform = { transform: `translate(${zoom.x}px, ${zoom.y}px) scale(${zoom.scale})` };
  const layer = "absolute inset-0 h-full w-full object-contain will-change-transform";

  return (
    <div
      ref={stageRef}
      className={cn(
        "absolute inset-0 overflow-hidden",
        zoom.scale > 1 ? (dragging ? "cursor-grabbing" : "cursor-grab") : "cursor-zoom-in"
      )}
      onWheel={onWheel}
      onDoubleClick={onDoubleClick}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
    >
      {/* 1. Cached grid thumbnail: shows instantly, slightly soft */}
      <img src={previewUrl(photo.id, GRID_SIZE)} alt="" draggable={false} className={layer} style={transform} />
      {/* 2. Screen-size image fades in on top */}
      <img
        src={previewUrl(photo.id, VIEWER_SIZE)}
        alt={photo.name}
        draggable={false}
        onLoad={(e) => {
          setPreviewSize([e.currentTarget.naturalWidth, e.currentTarget.naturalHeight]);
          setLoaded((l) => (l === "full" ? l : "fit"));
        }}
        onError={() => setFailed(true)}
        className={cn(layer, "transition-opacity duration-200", loaded === "none" ? "opacity-0" : "opacity-100")}
        style={transform}
      />
      {/* 3. Full resolution, only after zooming in */}
      {wantFull && (
        <img
          src={previewUrl(photo.id, 0)}
          alt=""
          draggable={false}
          onLoad={() => setLoaded("full")}
          className={cn(layer, loaded === "full" ? "opacity-100" : "opacity-0")}
          style={transform}
        />
      )}
      {failed && (
        <div className="absolute inset-0 flex items-center justify-center text-sm opacity-70">
          This photo can't be displayed (it may be a 10-bit HEIC).
        </div>
      )}
      {wantFull && loaded !== "full" && !failed && (
        <div className="absolute bottom-3 left-1/2 -translate-x-1/2 rounded-full bg-black/60 px-3 py-1 text-xs">
          Loading full resolution…
        </div>
      )}
    </div>
  );
}

function InfoPanel({ photo, info }: { photo: Photo; info: PhotoInfo | null }) {
  const megapixels = info?.width && info.height ? (info.width * info.height) / 1e6 : null;
  const rows: [string, string | undefined][] = info
    ? [
        ["Taken", info.takenAt],
        ["Camera", info.camera],
        ["Lens", info.lens],
        ["Size", info.width && info.height ? `${info.width} × ${info.height} (${megapixels!.toFixed(1)} MP)` : undefined],
        ["File", formatBytes(info.sizeBytes)],
        ["Aperture", info.aperture],
        ["Shutter", info.exposure],
        ["ISO", info.iso],
        ["Focal length", info.focalLength],
      ]
    : [];

  return (
    <aside className="w-72 shrink-0 overflow-y-auto border-l border-white/10 bg-neutral-950 p-4 text-sm">
      <h2 className="mb-1 truncate font-medium">{photo.name}</h2>
      <p className="mb-4 truncate text-xs opacity-50" title={photo.id}>
        {photo.id}
      </p>
      {!info ? (
        <p className="opacity-60">Loading…</p>
      ) : (
        <dl className="space-y-2">
          {rows
            .filter(([, v]) => v)
            .map(([k, v]) => (
              <div key={k} className="grid grid-cols-[6rem_1fr] gap-2">
                <dt className="opacity-50">{k}</dt>
                <dd className="break-words">{v}</dd>
              </div>
            ))}
          {info.latitude != null && info.longitude != null && (
            <div className="grid grid-cols-[6rem_1fr] gap-2">
              <dt className="opacity-50">Location</dt>
              <dd>
                <button
                  type="button"
                  className="flex items-center gap-1 text-left underline-offset-2 hover:underline"
                  onClick={() =>
                    openExternal(
                      `https://www.openstreetmap.org/?mlat=${info.latitude}&mlon=${info.longitude}#map=16/${info.latitude}/${info.longitude}`
                    )
                  }
                >
                  <MapPin className="size-3.5 shrink-0" />
                  {info.latitude.toFixed(5)}, {info.longitude.toFixed(5)}
                </button>
                <p className="mt-1 text-xs opacity-50">Removed when converting unless you choose "Keep everything".</p>
              </dd>
            </div>
          )}
        </dl>
      )}
    </aside>
  );
}

function clamp(v: number, lo: number, hi: number) {
  return Math.min(Math.max(v, lo), hi);
}

// localStorage can throw in some webview contexts; a remembered toggle isn't worth crashing for
function localStorageGet(key: string) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function localStorageSet(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* ignore */
  }
}
