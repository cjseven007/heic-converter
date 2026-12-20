import { useEffect, useRef, useState } from "react";
import { Loader2, MapPin } from "lucide-react";
import { GRID_SIZE, getVideoInfo, mediaUrl, openExternal, prepareVideoPreview, previewUrl } from "@/lib/api";
import { formatBytes, formatDuration } from "@/lib/format";
import type { Photo, VideoInfo } from "@/lib/types";

/** Can this webview decode HEVC? (macOS: yes. Windows: only with the HEVC Video
 *  Extensions + hardware support. Linux: depends on GStreamer plugins.) */
function webviewPlaysHevc() {
  const v = document.createElement("video");
  return ['video/mp4; codecs="hvc1.2.4.L153.B0"', 'video/mp4; codecs="hvc1"'].some((t) => v.canPlayType(t) !== "");
}

type Status =
  | { kind: "checking" }
  | { kind: "playing"; src: string; preview: boolean }
  | { kind: "preparing"; started: number }
  | { kind: "error"; message: string };

/** Video player for the viewer. Plays the original file when the webview can;
 *  otherwise makes a small H.264 preview copy first (the original isn't touched). */
export function VideoStage({ photo }: { photo: Photo }) {
  const [status, setStatus] = useState<Status>({ kind: "checking" });
  const usedPreview = useRef(false);

  const switchToPreview = async () => {
    if (usedPreview.current) return;
    usedPreview.current = true;
    setStatus({ kind: "preparing", started: Date.now() });
    try {
      const path = await prepareVideoPreview(photo.id);
      setStatus({ kind: "playing", src: mediaUrl(path), preview: true });
    } catch (err) {
      setStatus({ kind: "error", message: String(err) });
    }
  };

  useEffect(() => {
    let cancelled = false;
    getVideoInfo(photo.id)
      .then((info) => {
        if (cancelled) return;
        if (info.codec === "hevc" && !webviewPlaysHevc()) switchToPreview();
        else setStatus({ kind: "playing", src: mediaUrl(photo.id), preview: false });
      })
      .catch(() => !cancelled && setStatus({ kind: "playing", src: mediaUrl(photo.id), preview: false }));
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- runs once per photo (Stage is keyed by id)
  }, [photo.id]);

  const poster = previewUrl(photo.id, GRID_SIZE);

  return (
    <div className="absolute inset-0 flex items-center justify-center p-4">
      {status.kind === "playing" ? (
        <>
          <video
            key={status.src}
            src={status.src}
            poster={poster}
            controls
            autoPlay
            playsInline
            className="max-h-full max-w-full"
            // The webview said it could play it but couldn't after all: fall back
            onError={() => (status.preview ? setStatus({ kind: "error", message: "This video can't be played." }) : switchToPreview())}
          />
          {status.preview && (
            <span
              className="absolute top-3 left-1/2 -translate-x-1/2 rounded-full bg-black/60 px-3 py-1 text-xs"
              title="This video uses HEVC, which this computer's built-in player can't play. You're watching a smaller H.264 copy; the original file is untouched."
            >
              Preview copy (720p)
            </span>
          )}
        </>
      ) : (
        <div className="relative flex max-h-full max-w-full items-center justify-center">
          <img src={poster} alt="" className="max-h-[80vh] max-w-full opacity-40 blur-sm" draggable={false} />
          <div className="absolute flex max-w-sm flex-col items-center gap-2 text-center text-sm">
            {status.kind === "error" ? (
              <p className="opacity-80">{status.message}</p>
            ) : (
              <>
                <Loader2 className="size-6 animate-spin" />
                {status.kind === "preparing" ? (
                  <>
                    <p className="font-medium">Preparing a playable preview…</p>
                    <p className="text-xs opacity-70">
                      This video uses HEVC, which this computer can't play directly. A smaller copy is made once and
                      kept for next time.
                    </p>
                    <Elapsed since={status.started} />
                  </>
                ) : (
                  <p className="opacity-70">Loading…</p>
                )}
              </>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

function Elapsed({ since }: { since: number }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, []);
  return <p className="text-xs tabular-nums opacity-60">{formatDuration(now - since)}</p>;
}

/** Info panel for videos */
export function VideoInfoPanel({ photo }: { photo: Photo }) {
  const [info, setInfo] = useState<VideoInfo | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let cancelled = false;
    setInfo(null);
    setFailed(false);
    getVideoInfo(photo.id)
      .then((i) => !cancelled && setInfo(i))
      .catch(() => !cancelled && setFailed(true));
    return () => {
      cancelled = true;
    };
  }, [photo.id]);

  const codec = info ? ({ hevc: "HEVC (H.265)", h264: "H.264" } as Record<string, string>)[info.codec] ?? info.codec : undefined;
  const rows: [string, string | undefined][] = info
    ? [
        ["Recorded", info.created?.replace("T", " ").replace(/(\.\d+)?(Z|[+-]\d{2}:?\d{2})$/, "")],
        ["Camera", info.camera],
        ["Length", formatDuration(info.durationMs)],
        ["Size", `${info.width} × ${info.height}${info.height >= 2160 || info.width >= 2160 ? " (4K)" : ""}`],
        ["Frame rate", info.fps ? `${info.fps} fps` : undefined],
        ["Video", codec ? `${codec}${info.hdr ? ` · ${info.hdr}` : ""}` : undefined],
        ["Bitrate", info.bitrateKbps ? `${(info.bitrateKbps / 1000).toFixed(1)} Mbps` : undefined],
        ["Audio", info.hasAudio ? "Yes" : "No sound"],
        ["File", formatBytes(photo.sizeBytes)],
      ]
    : [];

  return (
    <aside className="w-72 shrink-0 overflow-y-auto border-l border-white/10 bg-neutral-950 p-4 text-sm">
      <h2 className="mb-1 truncate font-medium">{photo.name}</h2>
      <p className="mb-4 truncate text-xs opacity-50" title={photo.id}>
        {photo.id}
      </p>
      {failed ? (
        <p className="opacity-60">Couldn't read this video's details.</p>
      ) : !info ? (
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
          {info.hdr && (
            <p className="text-xs opacity-50">
              HDR video. "Compatible" conversion turns it into normal (SDR) colours so it doesn't look washed out on
              other phones.
            </p>
          )}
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
              </dd>
            </div>
          )}
        </dl>
      )}
    </aside>
  );
}
