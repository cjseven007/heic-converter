import { useCallback, useEffect, useState } from "react";
import { Download, Loader2, RefreshCw, Sparkles } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { appVersion, checkForUpdate, type AvailableUpdate } from "@/lib/updater";

/** Sidebar footer: app version, "Check for updates", and an install card when a new
 *  version is out. Checks automatically a few seconds after start (not in dev mode). */
export function UpdateChecker() {
  const [version, setVersion] = useState("");
  const [checking, setChecking] = useState(false);
  const [update, setUpdate] = useState<AvailableUpdate | null>(null);
  const [installing, setInstalling] = useState<number | null | false>(false);
  const [showNotes, setShowNotes] = useState(false);

  const check = useCallback(async (manual: boolean) => {
    setChecking(true);
    try {
      const found = await checkForUpdate();
      setUpdate(found);
      if (found && !manual) {
        toast.info(`Version ${found.version} is available`, {
          description: "Install it from the bottom of the sidebar.",
          duration: 10_000,
        });
      } else if (!found && manual) {
        toast.success("You're on the latest version");
      }
    } catch (err) {
      // Offline, or the release isn't published yet: only bother the user if they asked
      if (manual) toast.error(`Couldn't check for updates: ${String(err)}`);
      else console.warn("update check failed", err);
    } finally {
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    appVersion().then(setVersion);
    if (import.meta.env.DEV) return; // no releases to compare against while developing
    const t = setTimeout(() => check(false), 3000);
    return () => clearTimeout(t);
  }, [check]);

  const install = async () => {
    if (!update) return;
    setInstalling(null);
    try {
      await update.install(setInstalling);
    } catch (err) {
      setInstalling(false);
      toast.error(`Update failed: ${String(err)}`);
    }
  };

  return (
    <div className="mt-auto space-y-2 p-3">
      {update && (
        <div className="space-y-2 rounded-lg border bg-background p-3 text-sm shadow-sm">
          <div className="flex items-center gap-2 font-medium">
            <Sparkles className="size-4 text-amber-500" />
            Version {update.version} is out
          </div>
          {update.notes && (
            <>
              <button
                type="button"
                className="text-xs text-muted-foreground underline-offset-2 hover:underline"
                onClick={() => setShowNotes((s) => !s)}
              >
                {showNotes ? "Hide" : "What's new"}
              </button>
              {showNotes && (
                <p className="max-h-48 overflow-y-auto text-xs whitespace-pre-wrap text-muted-foreground">
                  {update.notes}
                </p>
              )}
            </>
          )}
          {installing === false ? (
            <Button size="sm" className="w-full" onClick={install}>
              <Download /> Install and restart
            </Button>
          ) : (
            <div className="space-y-1">
              <Progress value={installing === null ? 5 : installing * 100} />
              <p className="text-xs text-muted-foreground">
                {installing === null || installing < 1 ? "Downloading…" : "Installing, the app will restart…"}
              </p>
            </div>
          )}
        </div>
      )}
      <div className="flex items-center justify-between text-xs text-muted-foreground">
        <span className="whitespace-nowrap">v{version}</span>
        <Button
          variant="ghost"
          size="sm"
          className="h-7 px-2 text-xs whitespace-nowrap"
          onClick={() => check(true)}
          disabled={checking || installing !== false}
          title="Check for updates"
        >
          {checking ? <Loader2 className="size-3 animate-spin" /> : <RefreshCw className="size-3" />}
          Check for updates
        </Button>
      </div>
    </div>
  );
}
