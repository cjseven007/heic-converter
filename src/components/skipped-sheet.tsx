import { FileX2, FolderOpen } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { revealInFolder } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import type { SkippedFile } from "@/lib/types";

interface SkippedSheetProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  files: SkippedFile[];
}

/** Lists files that weren't added because they aren't HEIC, grouped by reason. */
export function SkippedSheet({ open, onOpenChange, files }: SkippedSheetProps) {
  const byReason = new Map<string, SkippedFile[]>();
  for (const f of files) byReason.set(f.reason, [...(byReason.get(f.reason) ?? []), f]);
  const groups = [...byReason.entries()].sort((a, b) => b[1].length - a[1].length);

  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent className="w-full overflow-y-auto sm:max-w-md">
        <SheetHeader>
          <SheetTitle>
            {files.length} file{files.length === 1 ? "" : "s"} not added
          </SheetTitle>
          <SheetDescription>
            These files were skipped and left untouched.
          </SheetDescription>
        </SheetHeader>

        <div className="flex flex-col gap-5 px-4 pb-4">
          {groups.map(([reason, list]) => (
            <section key={reason} className="space-y-2">
              <div className="flex items-center gap-2 text-sm font-medium">
                {reason}
                <Badge variant="secondary">{list.length}</Badge>
              </div>
              <ul className="divide-y rounded-md border text-sm">
                {list.map((f) => (
                  <li key={f.path} className="group flex items-center gap-2 px-3 py-2">
                    <FileX2 className="size-4 shrink-0 text-muted-foreground" />
                    <span className="min-w-0 flex-1 truncate" title={f.path}>
                      {f.name}
                    </span>
                    <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
                      {formatBytes(f.sizeBytes)}
                    </span>
                    <Button
                      variant="ghost"
                      size="icon"
                      className="size-7 opacity-0 group-hover:opacity-100"
                      aria-label={`Show ${f.name} in folder`}
                      onClick={() => revealInFolder(f.path)}
                    >
                      <FolderOpen className="size-4" />
                    </Button>
                  </li>
                ))}
              </ul>
            </section>
          ))}
        </div>
      </SheetContent>
    </Sheet>
  );
}
