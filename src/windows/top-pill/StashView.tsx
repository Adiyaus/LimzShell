import { useEffect, useRef, useState } from "react";
import {
  Check,
  Copy,
  ExternalLink,
  File,
  FileArchive,
  FileImage,
  FileText,
  Film,
  Folder,
  GripVertical,
  Link2,
  Music,
  Trash2,
  UploadCloud,
  X,
} from "lucide-react";
import type { StashItem } from "@/types/ipc";
import { formatBytes } from "./topPillHelpers";

interface StashViewProps {
  items: StashItem[];
  onOpenItem: (path: string) => void;
  onCopyItem: (path: string, mode: "file" | "path") => Promise<void>;
  onRemoveItem: (id: string) => void;
  onClearAll: () => void;
  onStartDragOut: (path: string) => void;
}

function StashFileIcon({ item }: { item: StashItem }) {
  if (item.thumbnailBase64) {
    return (
      <img
        src={item.thumbnailBase64}
        alt={item.name}
        draggable={false}
        className="h-full w-full object-cover"
      />
    );
  }
  if (item.isDir) {
    return <Folder className="h-4 w-4 text-amber-300" />;
  }
  const mime = item.mimeHint ?? "";
  if (mime.startsWith("image/")) {
    return <FileImage className="h-4 w-4 text-sky-300" />;
  }
  if (mime.startsWith("audio/")) {
    return <Music className="h-4 w-4 text-emerald-300" />;
  }
  if (mime.startsWith("video/")) {
    return <Film className="h-4 w-4 text-purple-300" />;
  }
  if (mime === "application/zip") {
    return <FileArchive className="h-4 w-4 text-orange-300" />;
  }
  if (mime.startsWith("text/") || mime === "application/pdf" || mime === "application/json") {
    return <FileText className="h-4 w-4 text-sky-200" />;
  }
  return <File className="h-4 w-4 text-white/65" />;
}

export function StashView({
  items,
  onOpenItem,
  onCopyItem,
  onRemoveItem,
  onClearAll,
  onStartDragOut,
}: StashViewProps) {
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const dragOriginRef = useRef<{ path: string; x: number; y: number } | null>(null);
  const copiedTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const handlePointerMove = (event: PointerEvent) => {
      const origin = dragOriginRef.current;
      if (!origin) return;
      const dx = event.clientX - origin.x;
      const dy = event.clientY - origin.y;
      if (dx * dx + dy * dy >= 36) {
        dragOriginRef.current = null;
        onStartDragOut(origin.path);
      }
    };

    const handlePointerUp = () => {
      dragOriginRef.current = null;
    };

    window.addEventListener("pointermove", handlePointerMove);
    window.addEventListener("pointerup", handlePointerUp);
    window.addEventListener("pointercancel", handlePointerUp);
    return () => {
      window.removeEventListener("pointermove", handlePointerMove);
      window.removeEventListener("pointerup", handlePointerUp);
      window.removeEventListener("pointercancel", handlePointerUp);
      if (copiedTimerRef.current !== null) {
        window.clearTimeout(copiedTimerRef.current);
      }
    };
  }, [onStartDragOut]);

  const handleCopy = async (item: StashItem, mode: "file" | "path") => {
    try {
      await onCopyItem(item.path, mode);
      const key = `${item.id}:${mode}`;
      setCopiedKey(key);
      if (copiedTimerRef.current !== null) {
        window.clearTimeout(copiedTimerRef.current);
      }
      copiedTimerRef.current = window.setTimeout(() => setCopiedKey(null), 1300);
    } catch {
      // Ignore transient clipboard failures
    }
  };

  if (items.length === 0) {
    return (
      <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-white/15 bg-white/[0.03] px-4 py-5 text-center">
        <UploadCloud className="mb-1.5 h-5 w-5 text-sky-300/80" />
        <p className="text-[11px] font-medium text-white/85">File Stash is empty</p>
        <p className="mt-0.5 text-[10px] text-white/50">
          Drag files from Explorer onto the Pill to stage, then drag out to any app
        </p>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between px-0.5">
        <span className="text-[10px] font-medium text-white/55">
          {items.length} {items.length === 1 ? "item" : "items"} • Drag card out to share
        </span>
        <button
          type="button"
          onClick={onClearAll}
          className="flex items-center gap-1 rounded-md border border-white/10 bg-white/5 px-1.5 py-0.5 text-[10px] font-medium text-white/70 transition hover:border-rose-400/35 hover:bg-rose-500/15 hover:text-rose-200"
        >
          <Trash2 className="h-2.5 w-2.5" />
          <span>Clear All</span>
        </button>
      </div>

      <div className="flex max-h-[156px] flex-col gap-1.5 overflow-y-auto pr-0.5">
        {items.map((item) => {
          const copiedFile = copiedKey === `${item.id}:file`;
          const copiedPath = copiedKey === `${item.id}:path`;

          return (
            <div
              key={item.id}
              draggable={false}
              onPointerDown={(e) => {
                if (e.button !== 0) return;
                dragOriginRef.current = {
                  path: item.path,
                  x: e.clientX,
                  y: e.clientY,
                };
              }}
              title="Drag out to another app"
              className="group flex cursor-grab items-center gap-2 rounded-xl border border-white/10 bg-white/[0.05] px-2 py-1.5 transition hover:border-white/20 hover:bg-white/[0.09] active:cursor-grabbing"
            >
              <GripVertical className="h-3.5 w-3.5 shrink-0 text-white/25 group-hover:text-white/55" />

              <div className="flex h-8 w-8 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-white/12 bg-white/8">
                <StashFileIcon item={item} />
              </div>

              <div className="min-w-0 flex-1">
                <p className="truncate text-[11px] font-medium text-white/90">
                  {item.name}
                </p>
                <p className="truncate text-[10px] text-white/50 tabular-nums">
                  {item.isDir ? "Folder" : formatBytes(item.sizeBytes)}
                  {item.extension && !item.isDir ? ` • .${item.extension}` : ""}
                </p>
              </div>

              <div
                className="flex shrink-0 items-center gap-1"
                onPointerDown={(e) => e.stopPropagation()}
              >
                <button
                  type="button"
                  onClick={() => onOpenItem(item.path)}
                  title="Open in OS"
                  aria-label={`Open ${item.name}`}
                  className="flex h-6 w-6 items-center justify-center rounded-lg border border-white/10 bg-white/5 text-white/70 transition hover:bg-white/15 hover:text-white"
                >
                  <ExternalLink className="h-3 w-3" />
                </button>

                <button
                  type="button"
                  onClick={() => void handleCopy(item, "file")}
                  title="Copy File"
                  aria-label={`Copy file ${item.name}`}
                  className="flex h-6 w-6 items-center justify-center rounded-lg border border-white/10 bg-white/5 text-white/70 transition hover:bg-white/15 hover:text-white"
                >
                  {copiedFile ? (
                    <Check className="h-3 w-3 text-emerald-300" />
                  ) : (
                    <Copy className="h-3 w-3" />
                  )}
                </button>

                <button
                  type="button"
                  onClick={() => void handleCopy(item, "path")}
                  title="Copy Path"
                  aria-label={`Copy path ${item.name}`}
                  className="flex h-6 w-6 items-center justify-center rounded-lg border border-white/10 bg-white/5 text-white/70 transition hover:bg-white/15 hover:text-white"
                >
                  {copiedPath ? (
                    <Check className="h-3 w-3 text-emerald-300" />
                  ) : (
                    <Link2 className="h-3 w-3" />
                  )}
                </button>

                <button
                  type="button"
                  onClick={() => onRemoveItem(item.id)}
                  title="Remove from Stash"
                  aria-label={`Remove ${item.name}`}
                  className="flex h-6 w-6 items-center justify-center rounded-lg border border-white/10 bg-white/5 text-white/60 transition hover:border-rose-400/35 hover:bg-rose-500/20 hover:text-rose-200"
                >
                  <X className="h-3 w-3" />
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
