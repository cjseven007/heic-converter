import { useEffect, useState } from "react";
import { AlertTriangle, Ban, CheckCircle2, FolderOpen, Loader2, XCircle } from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { cancelConversion, convertPhotos, getFfmpegStatus, pickFolder, revealInFolder } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import {
  DEFAULT_OPTIONS,
  DEFAULT_VIDEO_OPTIONS,
  PRESETS,
  type ConvertOptions,
  type FfmpegStatus,
  type VideoMode,
  type VideoOptions,
  type VideoQuality,
  type ConvertResult,
  type MetadataMode,
  type OutputFormat,
  type Photo,
  type SizeMode,
} from "@/lib/types";

interface ConvertSheetProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  photos: Photo[];
}

const TARGET_SIZES_KB = [200, 500, 1024, 2048, 5120];
const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

export function ConvertSheet({ open, onOpenChange, photos }: ConvertSheetProps) {
  const [options, setOptions] = useState<ConvertOptions>(DEFAULT_OPTIONS);
  const [running, setRunning] = useState(false);
  const [total, setTotal] = useState(0);
  const [results, setResults] = useState<ConvertResult[]>([]);
  /** Cancel pressed; waiting for the photos already in progress to finish */
  const [cancelling, setCancelling] = useState(false);
  /** How many photos were skipped by the last cancel */
  const [cancelled, setCancelled] = useState(0);
  const [videoOptions, setVideoOptions] = useState<VideoOptions>(DEFAULT_VIDEO_OPTIONS);
  /** Live Photo clips are usually not worth converting, so they're left out by default */
  const [includeLive, setIncludeLive] = useState(false);
  const [ffmpeg, setFfmpeg] = useState<FfmpegStatus | null>(null);
  /** The video being converted right now */
  const [current, setCurrent] = useState<{ photoId: string; fraction: number } | null>(null);

  const images = photos.filter((p) => p.kind !== "video");
  const allVideos = photos.filter((p) => p.kind === "video");
  const liveVideos = allVideos.filter((p) => p.livePhoto);
  const videos = includeLive ? allVideos : allVideos.filter((p) => !p.livePhoto);
  const items = [...images, ...videos];
  const setVideo = <K extends keyof VideoOptions>(key: K, value: VideoOptions[K]) =>
    setVideoOptions((o) => ({ ...o, [key]: value }));

  useEffect(() => {
    if (open && allVideos.length > 0 && !ffmpeg) getFfmpegStatus().then(setFfmpeg).catch(() => {});
  }, [open, allVideos.length, ffmpeg]);

  // Closing the panel starts fresh next time: clear the last run's progress, results
  // and errors (and the Live Photo choice, which depends on what's selected).
  // Your format/quality settings are kept. The panel can't close mid-conversion.
  useEffect(() => {
    if (open || running) return;
    setResults([]);
    setTotal(0);
    setCancelled(0);
    setCancelling(false);
    setCurrent(null);
    setIncludeLive(false);
  }, [open, running]);

  const set = <K extends keyof ConvertOptions>(key: K, value: ConvertOptions[K]) =>
    setOptions((o) => ({ ...o, [key]: value }));

  const originalBytes = items.reduce((sum, p) => sum + p.sizeBytes, 0);
  const outputBytes = results.reduce((sum, r) => sum + (r.outputBytes ?? 0), 0);
  const failed = results.filter((r) => r.error);
  const succeeded = results.filter((r) => r.outputPath);
  const done = !running && results.length > 0;
  // Photos that couldn't get under the size limit even when shrunk
  const overLimit =
    options.sizeMode === "targetSize"
      ? succeeded.filter((r) => (r.outputBytes ?? 0) > options.targetSizeKb * 1024).length
      : 0;

  async function chooseOutputDir() {
    const dir = await pickFolder();
    if (dir) set("outputDir", dir);
  }

  async function start() {
    setRunning(true);
    setCancelling(false);
    setCancelled(0);
    setResults([]);
    setCurrent(null);
    setTotal(items.length);
    try {
      await convertPhotos(
        items.map((p) => p.id),
        options,
        videoOptions,
        (e) => {
          if (e.event === "started") setTotal(e.data.total);
          if (e.event === "fileProgress") setCurrent(e.data);
          if (e.event === "fileDone") {
            setResults((r) => [...r, e.data]);
            setCurrent((c) => (c?.photoId === e.data.photoId ? null : c));
          }
          if (e.event === "finished") {
            const { ok, failed, cancelled } = e.data;
            setCancelled(cancelled);
            if (cancelled > 0) toast.info(`Cancelled: ${ok} converted, ${cancelled} skipped`);
            else if (failed > 0) toast.warning(`${ok} converted, ${failed} failed`);
            else toast.success(`Converted ${plural(ok, "file")}`);
          }
        }
      );
    } catch (err) {
      toast.error(`Conversion failed: ${String(err)}`);
    } finally {
      setRunning(false);
      setCancelling(false);
      setCurrent(null);
    }
  }

  async function cancel() {
    setCancelling(true);
    await cancelConversion();
  }

  return (
    <Sheet open={open} onOpenChange={(o) => !running && onOpenChange(o)}>
      <SheetContent className="w-full overflow-y-auto sm:max-w-md">
        <SheetHeader>
          <SheetTitle>
            Convert{" "}
            {[images.length > 0 && plural(images.length, "photo"), videos.length > 0 && plural(videos.length, "video")]
              .filter(Boolean)
              .join(" and ") || "nothing"}
          </SheetTitle>
          <SheetDescription>{formatBytes(originalBytes)} total · originals are never modified</SheetDescription>
        </SheetHeader>

        <div className="flex flex-col gap-6 px-4">
          {images.length > 0 && (
          <>
          {allVideos.length > 0 && <h3 className="-mb-2 text-sm font-semibold">Photos</h3>}
          {/* Presets */}
          <div className="flex flex-wrap gap-2">
            {PRESETS.map((p) => (
              <Button
                key={p.id}
                size="sm"
                variant="outline"
                disabled={running}
                onClick={() => setOptions((o) => ({ ...o, ...p.options }))}
              >
                {p.label}
              </Button>
            ))}
          </div>

          {/* Format */}
          <div className="space-y-3">
            <Label>Format</Label>
            <RadioGroup
              value={options.format}
              onValueChange={(v) => set("format", v as OutputFormat)}
              className="grid-cols-3"
              disabled={running}
            >
              {(["jpeg", "png", "webp"] as const).map((f) => (
                <Label
                  key={f}
                  htmlFor={`fmt-${f}`}
                  className="flex cursor-pointer items-center gap-2 rounded-md border p-3 has-[[data-state=checked]]:border-primary"
                >
                  <RadioGroupItem id={`fmt-${f}`} value={f} />
                  {f.toUpperCase()}
                </Label>
              ))}
            </RadioGroup>
            {options.format === "png" && options.sizeMode === "targetSize" && (
              <p className="text-xs text-amber-600">
                PNG is lossless, so it can only hit a size limit by shrinking the image. JPEG or WebP will look
                much better at small sizes.
              </p>
            )}
          </div>

          {/* Size */}
          <div className="space-y-3">
            <Label>Size</Label>
            <Select value={options.sizeMode} onValueChange={(v) => set("sizeMode", v as SizeMode)} disabled={running}>
              <SelectTrigger className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="quality">By quality</SelectItem>
                <SelectItem value="targetSize">Under a file size</SelectItem>
                <SelectItem value="maxDimension">Limit dimensions</SelectItem>
              </SelectContent>
            </Select>

            {options.sizeMode === "quality" && options.format !== "png" && (
              <div className="space-y-2">
                <div className="flex justify-between text-sm">
                  <span className="text-muted-foreground">Quality</span>
                  <span className="tabular-nums">{options.quality}</span>
                </div>
                <Slider
                  min={40}
                  max={100}
                  step={1}
                  value={[options.quality]}
                  onValueChange={([v]) => set("quality", v)}
                  disabled={running}
                />
              </div>
            )}

            {options.sizeMode === "targetSize" && (
              <Select
                value={String(options.targetSizeKb)}
                onValueChange={(v) => set("targetSizeKb", Number(v))}
                disabled={running}
              >
                <SelectTrigger className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {TARGET_SIZES_KB.map((kb) => (
                    <SelectItem key={kb} value={String(kb)}>
                      Under {formatBytes(kb * 1024)}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            )}

            {options.sizeMode === "maxDimension" && (
              <Select
                value={String(options.maxDimension)}
                onValueChange={(v) => set("maxDimension", Number(v))}
                disabled={running}
              >
                <SelectTrigger className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {[1080, 1600, 2048, 3000, 4096].map((px) => (
                    <SelectItem key={px} value={String(px)}>
                      Long edge {px}px
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            )}
          </div>

          </>
          )}

          {/* Videos */}
          {allVideos.length > 0 && (
            <div className="space-y-3">
              {images.length > 0 && <h3 className="text-sm font-semibold">Videos</h3>}
              {ffmpeg && !ffmpeg.available && (
                <p className="text-xs text-destructive">
                  FFmpeg wasn't found, so videos can't be converted. Run <code>npm run fetch-ffmpeg</code> and restart.
                </p>
              )}
              <RadioGroup
                value={videoOptions.mode}
                onValueChange={(v) => setVideo("mode", v as VideoMode)}
                disabled={running}
              >
                {(
                  [
                    ["fast", "Fast: MP4, same quality", "Changes only the container, so it takes seconds and loses nothing. Keeps HEVC, which most phones made after 2017 can play."],
                    ["compatible", "Compatible: H.264", "Re-encodes so it plays on any phone, PC and WhatsApp. Slower; HDR becomes normal colours."],
                  ] as const
                ).map(([value, title, desc]) => (
                  <Label
                    key={value}
                    htmlFor={`vmode-${value}`}
                    className="flex cursor-pointer items-start gap-2 rounded-md border p-3 font-normal has-[[data-state=checked]]:border-primary"
                  >
                    <RadioGroupItem id={`vmode-${value}`} value={value} className="mt-0.5" />
                    <span>
                      <span className="block font-medium">{title}</span>
                      <span className="block text-xs text-muted-foreground">{desc}</span>
                    </span>
                  </Label>
                ))}
              </RadioGroup>
              {videoOptions.mode === "compatible" && (
                <div className="grid grid-cols-2 gap-3">
                  <div className="space-y-1.5">
                    <Label className="text-xs text-muted-foreground">Quality</Label>
                    <Select value={videoOptions.quality} onValueChange={(v) => setVideo("quality", v as VideoQuality)} disabled={running}>
                      <SelectTrigger className="w-full">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="high">High</SelectItem>
                        <SelectItem value="medium">Medium</SelectItem>
                        <SelectItem value="small">Small file</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  <div className="space-y-1.5">
                    <Label className="text-xs text-muted-foreground">Resolution</Label>
                    <Select
                      value={String(videoOptions.maxShortSide ?? "original")}
                      onValueChange={(v) => setVideo("maxShortSide", v === "original" ? null : Number(v))}
                      disabled={running}
                    >
                      <SelectTrigger className="w-full">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="original">Original</SelectItem>
                        <SelectItem value="1080">1080p</SelectItem>
                        <SelectItem value="720">720p</SelectItem>
                        <SelectItem value="480">480p</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  {ffmpeg?.h264Encoder && (
                    <p className="col-span-2 text-xs text-muted-foreground">Encoder: {ffmpeg.h264Encoder}</p>
                  )}
                </div>
              )}
              {liveVideos.length > 0 && (
                <div className="flex items-center justify-between gap-4">
                  <div>
                    <Label htmlFor="live">Include Live Photo clips</Label>
                    <p className="text-xs text-muted-foreground">
                      {plural(liveVideos.length, "short clip")} from Live Photos
                    </p>
                  </div>
                  <Switch id="live" checked={includeLive} onCheckedChange={setIncludeLive} disabled={running} />
                </div>
              )}
            </div>
          )}

          {/* Metadata */}
          <div className="space-y-3">
            <Label>Metadata</Label>
            <Select value={options.metadata} onValueChange={(v) => set("metadata", v as MetadataMode)} disabled={running}>
              <SelectTrigger className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="stripGps">Remove location only</SelectItem>
                <SelectItem value="keepBasic">Keep date & orientation only</SelectItem>
                <SelectItem value="keepAll">Keep everything</SelectItem>
                <SelectItem value="stripAll">Remove everything</SelectItem>
              </SelectContent>
            </Select>
          </div>

          {images.length > 0 && (
          <>
          {/* Colour */}
          <div className="flex items-center justify-between gap-4">
            <div>
              <Label htmlFor="srgb">Convert colours to sRGB</Label>
              <p className="text-xs text-muted-foreground">Keeps iPhone colours from looking dull on Android</p>
            </div>
            <Switch id="srgb" checked={options.toSrgb} onCheckedChange={(v) => set("toSrgb", v)} disabled={running} />
          </div>

          </>
          )}

          {/* Output */}
          <div className="space-y-3">
            <Label>Save to</Label>
            <div className="flex items-center gap-2">
              <Button variant="outline" size="sm" onClick={chooseOutputDir} disabled={running}>
                <FolderOpen /> Choose folder
              </Button>
              {options.outputDir ? (
                <Button variant="link" size="sm" onClick={() => set("outputDir", null)} disabled={running}>
                  Reset
                </Button>
              ) : null}
            </div>
            <p className="truncate text-xs text-muted-foreground">
              {options.outputDir ?? "Same folder as each original"}
            </p>
          </div>

          {/* Progress & results */}
          {(running || done) && (
            <div className="space-y-3 rounded-lg border p-3">
              <div className="flex items-center justify-between text-sm">
                <span className="flex items-center gap-2">
                  {running ? (
                    <Loader2 className="size-4 animate-spin" />
                  ) : cancelled > 0 ? (
                    <Ban className="size-4 text-muted-foreground" />
                  ) : (
                    <CheckCircle2 className="size-4 text-green-600" />
                  )}
                  {results.length} / {total}
                  {cancelling && <span className="text-muted-foreground">· stopping after current photos…</span>}
                  {!running && cancelled > 0 && <span className="text-muted-foreground">· {cancelled} cancelled</span>}
                </span>
                {done && (
                  <Badge variant="secondary">
                    {formatBytes(originalBytes)} → {formatBytes(outputBytes)}
                  </Badge>
                )}
              </div>
              <Progress value={total ? ((results.length + (current?.fraction ?? 0)) / total) * 100 : 0} />
              {running && current && (
                <p className="truncate text-xs text-muted-foreground">
                  Converting {items.find((p) => p.id === current.photoId)?.name ?? "video"}…{" "}
                  {Math.round(current.fraction * 100)}%
                </p>
              )}
              {done && succeeded.length > 0 && (
                <Button
                  variant="outline"
                  size="sm"
                  className="w-full"
                  onClick={() => revealInFolder(succeeded[0].outputPath!)}
                >
                  <FolderOpen /> Show in folder
                </Button>
              )}
              {overLimit > 0 && (
                <p className="flex items-start gap-1 text-xs text-amber-600">
                  <AlertTriangle className="mt-0.5 size-3 shrink-0" />
                  {overLimit} photo{overLimit === 1 ? "" : "s"} couldn't get under{" "}
                  {formatBytes(options.targetSizeKb * 1024)}; saved the smallest version.
                </p>
              )}
              {failed.length > 0 && (
                <ul className="space-y-1 text-xs">
                  {failed.map((r) => (
                    <li key={r.photoId} className="flex items-start gap-1 text-destructive">
                      <XCircle className="mt-0.5 size-3 shrink-0" />
                      <span className="truncate">
                        {items.find((p) => p.id === r.photoId)?.name ?? r.photoId}: {r.error}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </div>

        <SheetFooter>
          {running ? (
            <Button variant="outline" onClick={cancel} disabled={cancelling}>
              {cancelling ? <Loader2 className="animate-spin" /> : <Ban />}
              {cancelling ? "Cancelling…" : "Cancel"}
            </Button>
          ) : (
            <Button onClick={start} disabled={items.length === 0}>
              {done ? "Convert again" : "Convert"}
            </Button>
          )}
        </SheetFooter>
      </SheetContent>
    </Sheet>
  );
}
