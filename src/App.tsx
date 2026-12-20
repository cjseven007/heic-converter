import { useState } from "react";
import { Layers, Wand2 } from "lucide-react";
import { ConvertWorkspace } from "@/components/convert-workspace";
import { SimilarWorkspace } from "@/components/similar-workspace";
import { UpdateChecker } from "@/components/update-checker";
import { cn } from "@/lib/utils";

type Tab = "convert" | "similar";

const TABS: { id: Tab; label: string; hint: string; icon: typeof Wand2 }[] = [
  { id: "convert", label: "Convert", hint: "HEIC photos and videos", icon: Wand2 },
  { id: "similar", label: "Find similar", hint: "Clean up bursts", icon: Layers },
];

/** Two separate tools, each with its own list of files, picked from the sidebar.
 *  Both stay mounted so switching keeps your files, selection and progress. */
export default function App() {
  const [tab, setTab] = useState<Tab>("convert");

  return (
    <div className="flex h-screen">
      <aside className="flex w-56 shrink-0 flex-col border-r bg-muted/40">
        <h1 className="flex items-center gap-2 px-4 pt-4 pb-3 font-semibold">
          <img src="/logo.svg" alt="" className="size-7" draggable={false} />
          HEIC Converter
        </h1>
        <nav className="flex flex-col gap-1 px-2" role="tablist" aria-orientation="vertical">
          {TABS.map(({ id, label, hint, icon: Icon }) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={tab === id}
              onClick={() => setTab(id)}
              className={cn(
                "flex items-start gap-3 rounded-md px-3 py-2 text-left text-sm transition-colors",
                tab === id
                  ? "bg-background font-medium text-foreground shadow-sm"
                  : "text-muted-foreground hover:bg-background/60 hover:text-foreground"
              )}
            >
              <Icon className="mt-0.5 size-4 shrink-0" />
              <span>
                <span className="block">{label}</span>
                <span className="block text-xs font-normal text-muted-foreground">{hint}</span>
              </span>
            </button>
          ))}
        </nav>
        <UpdateChecker />
      </aside>

      <div className="flex min-w-0 flex-1 flex-col">
        <ConvertWorkspace active={tab === "convert"} />
        <SimilarWorkspace active={tab === "similar"} />
      </div>
    </div>
  );
}
