import { useEffect, useMemo, useRef, useState } from "react";
import { motion } from "framer-motion";
import {
  IconCheck,
  IconClipboard,
  IconCopy,
  IconExternalLink,
  IconFile,
  IconFileArchive,
  IconFileImage,
  IconFileText,
  IconFilm,
  IconFolder,
  IconFolderArchive,
  IconGrip,
  IconLink,
  IconMusicNote,
  IconTrash,
  IconUploadCloud,
  IconX,
} from "@/components/icons/ShellIcons";
import type {
  ClipboardItem,
  DropzoneActionResult,
  DropzoneImageFormat,
  DropzoneResizePreset,
  StashItem,
} from "@/types/ipc";
import {
  filterDropzoneImageItems,
  formatDropzoneError,
  formatDropzoneResultTitle,
  getDropzoneCopyPathsLabel,
  getDropzoneCopyPathsPayload,
  getDropzoneImageButtonLabel,
} from "../dropzoneHelpers";
import { formatBytes } from "../topPillHelpers";
import { StashClipboardTab } from "./StashClipboardTab";

export type StashSubTab = "files" | "clipboard";

type DropzoneBusyAction = "zip" | "image" | null;
type DropzoneFeedback =
  | { kind: "success"; result: DropzoneActionResult }
  | { kind: "error"; message: string }
  | null;

const IMAGE_FORMAT_OPTIONS: ReadonlyArray<{ id: DropzoneImageFormat; label: string }> = [
  { id: "png", label: "PNG" },
  { id: "jpeg", label: "JPG" },
];

const IMAGE_RESIZE_OPTIONS: ReadonlyArray<{ id: DropzoneResizePreset; label: string }> = [
  { id: "original", label: "Orig" },
  { id: "max1920", label: "1920" },
  { id: "max1280", label: "1280" },
  { id: "max800", label: "800" },
];

interface StashViewProps {
  activeSubTab: StashSubTab;
  onSubTabChange: (sub: StashSubTab) => void;
  items: StashItem[];
  clipboardItems: ClipboardItem[];
  nowMs: number;
  onOpenItem: (path: string) => void;
  onCopyItem: (path: string, mode: "file" | "path") => Promise<void>;
  onRemoveItem: (id: string) => void;
  onClearAll: () => void;
  onStartDragOut: (path: string) => void;
  onZipFiles: (paths: string[]) => Promise<DropzoneActionResult>;
  onProcessImages: (
    paths: string[],
    format: DropzoneImageFormat,
    resize: DropzoneResizePreset,
  ) => Promise<DropzoneActionResult>;
  onRevealPath: (path: string) => Promise<void>;
  onCopyClipboardItem: (id: string) => Promise<void>;
  onTogglePinClipboardItem: (id: string) => void;
  onDeleteClipboardItem: (id: string) => void;
  onClearClipboardHistory: () => void;
}

function StashFileIcon({ item }: { item: StashItem }) {
  if (item.thumbnailBase64) {
    return (
      <img
        src={item.thumbnailBase64}
        alt={item.name}
        width={26}
        height={26}
        draggable={false}
        className="h-6.5 w-6.5 rounded-[7px] object-cover"
      />
    );
  }
  if (item.isDir) {
    return <IconFolder className="h-[19px] w-[19px] text-[var(--semantic-amber)]" />;
  }
  const mime = item.mimeHint ?? "";
  if (mime.startsWith("image/")) {
    return <IconFileImage className="h-[19px] w-[19px] text-[var(--shell-text-secondary)]" />;
  }
  if (mime.startsWith("audio/")) {
    return <IconMusicNote className="h-[19px] w-[19px] text-[var(--shell-text-secondary)]" />;
  }
  if (mime.startsWith("video/")) {
    return <IconFilm className="h-[19px] w-[19px] text-[var(--shell-text-secondary)]" />;
  }
  if (mime === "application/zip") {
    return <IconFileArchive className="h-[19px] w-[19px] text-[var(--shell-text-secondary)]" />;
  }
  if (mime.startsWith("text/") || mime === "application/pdf" || mime === "application/json") {
    return <IconFileText className="h-[19px] w-[19px] text-[var(--shell-text-secondary)]" />;
  }
  return <IconFile className="h-[19px] w-[19px] text-[var(--shell-text-secondary)]" />;
}

export function StashView({
  activeSubTab,
  onSubTabChange,
  items,
  clipboardItems,
  nowMs,
  onOpenItem,
  onCopyItem,
  onRemoveItem,
  onClearAll,
  onStartDragOut,
  onZipFiles,
  onProcessImages,
  onRevealPath,
  onCopyClipboardItem,
  onTogglePinClipboardItem,
  onDeleteClipboardItem,
  onClearClipboardHistory,
}: StashViewProps) {
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [busyAction, setBusyAction] = useState<DropzoneBusyAction>(null);
  const [imagePanelOpen, setImagePanelOpen] = useState(false);
  const [imageFormat, setImageFormat] = useState<DropzoneImageFormat>("png");
  const [imageResize, setImageResize] = useState<DropzoneResizePreset>("max1280");
  const [feedback, setFeedback] = useState<DropzoneFeedback>(null);

  const dragOriginRef = useRef<{ path: string; x: number; y: number } | null>(null);
  const copiedTimerRef = useRef<number | null>(null);

  const imageItems = useMemo(() => filterDropzoneImageItems(items), [items]);
  const imageButtonLabel = getDropzoneImageButtonLabel(imageItems.length);
  const showImageControls = imagePanelOpen && imageItems.length > 0;

  useEffect(() => {
    if (imageItems.length === 0 && imagePanelOpen) {
      setImagePanelOpen(false);
    }
  }, [imageItems.length, imagePanelOpen]);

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

  const markCopied = (key: string) => {
    setCopiedKey(key);
    if (copiedTimerRef.current !== null) {
      window.clearTimeout(copiedTimerRef.current);
    }
    copiedTimerRef.current = window.setTimeout(() => setCopiedKey(null), 1300);
  };

  const handleCopyFile = async (item: StashItem, mode: "file" | "path") => {
    try {
      await onCopyItem(item.path, mode);
      markCopied(`${item.id}:${mode}`);
    } catch {
      // Ignore transient clipboard failures
    }
  };

  const handleCopyAllPaths = async () => {
    const payload = getDropzoneCopyPathsPayload(items);
    if (!payload) return;
    try {
      await onCopyItem(payload, "path");
      markCopied("dropzone:all-paths");
    } catch (err) {
      setFeedback({ kind: "error", message: formatDropzoneError(err) });
    }
  };

  const handleZipAll = async () => {
    if (busyAction !== null || items.length === 0) return;
    setBusyAction("zip");
    setFeedback(null);
    try {
      const result = await onZipFiles(items.map((item) => item.path));
      setFeedback({ kind: "success", result });
    } catch (err) {
      setFeedback({ kind: "error", message: formatDropzoneError(err) });
    } finally {
      setBusyAction(null);
    }
  };

  const handleApplyImages = async () => {
    if (busyAction !== null || imageItems.length === 0) return;
    setBusyAction("image");
    setFeedback(null);
    try {
      const result = await onProcessImages(
        imageItems.map((item) => item.path),
        imageFormat,
        imageResize,
      );
      setImagePanelOpen(false);
      setFeedback({ kind: "success", result });
    } catch (err) {
      setFeedback({ kind: "error", message: formatDropzoneError(err) });
    } finally {
      setBusyAction(null);
    }
  };

  const handleRevealOutput = async (path: string) => {
    try {
      await onRevealPath(path);
    } catch (err) {
      setFeedback({ kind: "error", message: formatDropzoneError(err) });
    }
  };

  const handleCopyOutputPaths = async (paths: string[]) => {
    const payload = paths.join("\n");
    if (!payload) return;
    try {
      await onCopyItem(payload, "path");
      markCopied("dropzone:result-path");
    } catch (err) {
      setFeedback({ kind: "error", message: formatDropzoneError(err) });
    }
  };

  const hasUnpinnedClipboard = clipboardItems.some((item) => !item.pinned);
  const fileListMaxHeightClass =
    showImageControls && feedback
      ? "max-h-[44px]"
      : showImageControls || feedback
        ? "max-h-[64px]"
        : "max-h-[92px]";

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between gap-2 border-b border-[var(--shell-divider)] pb-1.5">
        <div role="tablist" aria-label="Stash views" className="inline-flex items-center gap-3.5">
          {(
            [
              {
                id: "files",
                label: "Files",
                count: items.length,
                Icon: IconFolderArchive,
              },
              {
                id: "clipboard",
                label: "Clipboard",
                count: clipboardItems.length,
                Icon: IconClipboard,
              },
            ] as const
          ).map(({ id, label, count, Icon }) => {
            const active = activeSubTab === id;
            return (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => onSubTabChange(id)}
                className={`ui-transition relative flex h-7 items-center gap-1.5 px-1 text-[13px] font-medium ${
                  active
                    ? "text-[var(--shell-text-primary)]"
                    : "text-[var(--shell-text-secondary)] hover:text-[var(--shell-text-body)]"
                }`}
              >
                <Icon active={active} className="h-[16px] w-[16px]" />
                <span>{label}</span>
                {count > 0 && (
                  <span className="text-[11.5px] text-[var(--shell-text-secondary)] tabular-nums">
                    {count}
                  </span>
                )}
                {active && (
                  <motion.span
                    layoutId="stash-subtab-pill"
                    transition={{ type: "spring", stiffness: 420, damping: 32 }}
                    className="active-indicator-h absolute inset-x-0 -bottom-[7px]"
                  />
                )}
              </button>
            );
          })}
        </div>

        {activeSubTab === "files" && items.length > 0 && (
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => {
              setFeedback(null);
              setImagePanelOpen(false);
              onClearAll();
            }}
            disabled={busyAction !== null}
            title="Clear all stashed files"
            className="ui-transition flex h-7 items-center gap-1.5 rounded-[var(--shell-radius-inner)] px-2.5 text-[12.5px] font-medium text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--semantic-crimson)] disabled:opacity-40"
          >
            <IconTrash className="h-3.5 w-3.5" />
            <span>Clear</span>
          </motion.button>
        )}

        {activeSubTab === "clipboard" && clipboardItems.length > 0 && (
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onClearClipboardHistory}
            disabled={!hasUnpinnedClipboard}
            title="Clear unpinned clipboard history"
            className="ui-transition flex h-7 items-center gap-1.5 rounded-[var(--shell-radius-inner)] px-2.5 text-[12.5px] font-medium text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--semantic-crimson)] disabled:opacity-35"
          >
            <IconTrash className="h-3.5 w-3.5" />
            <span>Clear</span>
          </motion.button>
        )}
      </div>

      {activeSubTab === "files" ? (
        items.length === 0 ? (
          <div className="flex flex-col items-center justify-center py-4 text-center">
            <IconUploadCloud className="mb-2 h-5 w-5 text-[var(--shell-text-secondary)]" />
            <p className="text-[14px] font-medium text-[var(--shell-text-primary)]">Drop files onto Top Pill</p>
            <p className="mt-0.5 text-[13px] text-[var(--shell-text-secondary)]">
              Stage, zip, convert images, or drag out
            </p>
          </div>
        ) : (
          <div className="flex flex-col gap-1.5">
            {/* Smart Dropzone Action Bar */}
            <div
              role="toolbar"
              aria-label="Dropzone quick actions"
              className="flex items-center gap-1.5 border-b border-[var(--shell-divider)] pb-1.5"
            >
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={() => void handleCopyAllPaths()}
                disabled={busyAction !== null}
                aria-label={getDropzoneCopyPathsLabel(items.length)}
                className="oled-interactive flex h-7 items-center gap-1.5 rounded-[var(--shell-radius-inner)] px-2.5 text-[12px] font-medium text-[var(--shell-text-body)] hover:text-[var(--shell-text-primary)] disabled:opacity-45"
              >
                {copiedKey === "dropzone:all-paths" ? (
                  <>
                    <IconCheck className="h-3.5 w-3.5 text-[var(--semantic-emerald)]" />
                    <span className="text-[var(--semantic-emerald)]">Copied</span>
                  </>
                ) : (
                  <>
                    <IconLink className="h-3.5 w-3.5 text-[var(--shell-text-secondary)]" />
                    <span>{getDropzoneCopyPathsLabel(items.length)}</span>
                  </>
                )}
              </motion.button>

              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={() => void handleZipAll()}
                disabled={busyAction !== null}
                aria-busy={busyAction === "zip"}
                aria-label="Zip staged files"
                className="oled-interactive flex h-7 items-center gap-1.5 rounded-[var(--shell-radius-inner)] px-2.5 text-[12px] font-medium text-[var(--shell-text-body)] hover:text-[var(--shell-text-primary)] disabled:opacity-45"
              >
                <IconFileArchive className="h-3.5 w-3.5 text-[var(--shell-text-secondary)]" />
                <span>{busyAction === "zip" ? "Zipping..." : "Zip"}</span>
              </motion.button>

              {imageItems.length > 0 && (
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.95 }}
                  onClick={() => setImagePanelOpen((prev) => !prev)}
                  disabled={busyAction !== null}
                  aria-expanded={showImageControls}
                  aria-label={`Convert or resize ${imageItems.length} image${imageItems.length === 1 ? "" : "s"}`}
                  className={`ui-transition flex h-7 items-center gap-1.5 rounded-[var(--shell-radius-inner)] border px-2.5 text-[12px] font-medium disabled:opacity-45 ${
                    showImageControls
                      ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--shell-text-primary)]"
                      : "border-[var(--shell-divider)] bg-[var(--shell-interactive-bg)] text-[var(--shell-text-body)] hover:border-[var(--shell-border-strong)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
                  }`}
                >
                  <IconFileImage
                    active={showImageControls}
                    className="h-3.5 w-3.5 text-[var(--accent-primary)]"
                  />
                  <span className="tabular-nums">{imageButtonLabel}</span>
                </motion.button>
              )}
            </div>

            {/* Contextual Image Convert / Resize Preset Strip */}
            {showImageControls && (
              <div className="flex items-center justify-between gap-1.5 border-b border-[var(--shell-divider)] pb-1.5">
                <div className="flex items-center gap-1.5">
                  <div
                    role="group"
                    aria-label="Output image format"
                    className="recessed-well inline-flex items-center rounded-[var(--shell-radius-inner)] p-0.5"
                  >
                    {IMAGE_FORMAT_OPTIONS.map((opt) => {
                      const active = imageFormat === opt.id;
                      return (
                        <button
                          key={opt.id}
                          type="button"
                          aria-pressed={active}
                          disabled={busyAction !== null}
                          onClick={() => setImageFormat(opt.id)}
                          className={`ui-transition h-6 rounded-[var(--shell-radius-inner)] px-2 text-[11.5px] font-medium ${
                            active
                              ? "bg-[var(--accent-soft)] text-[var(--shell-text-primary)]"
                              : "text-[var(--shell-text-secondary)] hover:text-[var(--shell-text-body)]"
                          }`}
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>

                  <div
                    role="group"
                    aria-label="Max image dimension"
                    className="recessed-well inline-flex items-center rounded-[var(--shell-radius-inner)] p-0.5"
                  >
                    {IMAGE_RESIZE_OPTIONS.map((opt) => {
                      const active = imageResize === opt.id;
                      return (
                        <button
                          key={opt.id}
                          type="button"
                          aria-pressed={active}
                          disabled={busyAction !== null}
                          onClick={() => setImageResize(opt.id)}
                          className={`ui-transition h-6 rounded-[var(--shell-radius-inner)] px-1.5 text-[11.5px] font-medium tabular-nums ${
                            active
                              ? "bg-[var(--accent-soft)] text-[var(--shell-text-primary)]"
                              : "text-[var(--shell-text-secondary)] hover:text-[var(--shell-text-body)]"
                          }`}
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <motion.button
                  type="button"
                  whileTap={{ scale: 0.95 }}
                  onClick={() => void handleApplyImages()}
                  disabled={busyAction !== null}
                  aria-busy={busyAction === "image"}
                  aria-label="Apply image conversion and resize"
                  className="ui-transition flex h-7 shrink-0 items-center justify-center rounded-[var(--shell-radius-inner)] border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2.5 text-[12px] font-semibold text-[var(--shell-text-primary)] hover:brightness-110 disabled:opacity-45"
                >
                  {busyAction === "image" ? "Working..." : "Apply"}
                </motion.button>
              </div>
            )}

            {/* Result / Error Feedback Bar */}
            {feedback && (
              <div
                role="status"
                aria-live="polite"
                className="flex items-center justify-between gap-2 border-b border-[var(--shell-divider)] pb-1.5 text-[12px]"
              >
                {feedback.kind === "success" ? (
                  <>
                    <div className="flex min-w-0 items-center gap-1.5">
                      <IconCheck className="h-3.5 w-3.5 shrink-0 text-[var(--semantic-emerald)]" />
                      <span className="truncate font-medium text-[var(--shell-text-primary)]">
                        {formatDropzoneResultTitle(feedback.result)}
                      </span>
                      <span className="shrink-0 text-[11.5px] text-[var(--shell-text-secondary)] tabular-nums">
                        {formatBytes(feedback.result.totalBytes)}
                      </span>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      {feedback.result.outputPaths[0] && (
                        <motion.button
                          type="button"
                          whileTap={{ scale: 0.95 }}
                          onClick={() =>
                            void handleRevealOutput(feedback.result.outputPaths[0])
                          }
                          aria-label="Reveal output in Explorer"
                          className="ui-transition h-6 rounded-[var(--shell-radius-inner)] px-2 text-[11.5px] font-medium text-[var(--accent-primary)] hover:bg-[var(--shell-hover-bg)]"
                        >
                          Reveal
                        </motion.button>
                      )}
                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.95 }}
                        onClick={() =>
                          void handleCopyOutputPaths(feedback.result.outputPaths)
                        }
                        aria-label="Copy output path"
                        className="ui-transition h-6 rounded-[var(--shell-radius-inner)] px-2 text-[11.5px] font-medium text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
                      >
                        {copiedKey === "dropzone:result-path" ? "Copied" : "Copy Path"}
                      </motion.button>
                      <button
                        type="button"
                        onClick={() => setFeedback(null)}
                        aria-label="Dismiss result"
                        className="ui-transition flex h-6 w-6 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
                      >
                        <IconX className="h-3 w-3" />
                      </button>
                    </div>
                  </>
                ) : (
                  <>
                    <span className="min-w-0 flex-1 truncate text-[var(--semantic-crimson)]">
                      {feedback.message}
                    </span>
                    <button
                      type="button"
                      onClick={() => setFeedback(null)}
                      aria-label="Dismiss error"
                      className="ui-transition flex h-6 w-6 shrink-0 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
                    >
                      <IconX className="h-3 w-3" />
                    </button>
                  </>
                )}
              </div>
            )}

            <div
              data-pill-scrollable="true"
              className={`pill-scroll flex ${fileListMaxHeightClass} flex-col divide-y divide-[var(--shell-divider)] overflow-y-auto pr-0.5`}
            >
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
                    className="group ui-transition row-hover-selected relative flex cursor-grab items-center gap-2 rounded-[var(--shell-radius-sm)] py-1.5 pr-1.5 pl-3 active:cursor-grabbing"
                  >
                    <span
                      aria-hidden="true"
                      className="active-indicator-v pointer-events-none absolute top-1.5 bottom-1.5 left-0.5 opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-within:opacity-100"
                    />

                    <IconGrip className="h-4 w-4 shrink-0 text-[var(--shell-icon-muted)] group-hover:text-[var(--shell-text-body)]" />

                    <div className="flex h-6.5 w-6.5 shrink-0 items-center justify-center">
                      <StashFileIcon item={item} />
                    </div>

                    <div className="min-w-0 flex-1">
                      <p className="truncate text-[14px] font-medium tracking-[-0.015em] text-[var(--shell-text-primary)]">
                        {item.name}
                      </p>
                      <p className="truncate text-[12px] text-[var(--shell-text-secondary)] tabular-nums">
                        {item.isDir ? "Folder" : formatBytes(item.sizeBytes)}
                        {item.extension && !item.isDir ? ` · .${item.extension}` : ""}
                      </p>
                    </div>

                    <div
                      className={`flex shrink-0 items-center gap-1 transition-opacity duration-150 ${
                        copiedFile || copiedPath
                          ? "opacity-100"
                          : "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
                      }`}
                      onPointerDown={(e) => e.stopPropagation()}
                    >
                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.95 }}
                        onClick={() => onOpenItem(item.path)}
                        title="Open in OS"
                        aria-label={`Open ${item.name}`}
                        className="ui-transition flex h-7 w-7 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-active-bg)] hover:text-[var(--shell-text-primary)]"
                      >
                        <IconExternalLink className="h-3.5 w-3.5" />
                      </motion.button>

                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.95 }}
                        onClick={() => void handleCopyFile(item, "file")}
                        title="Copy File"
                        aria-label={`Copy file ${item.name}`}
                        className="ui-transition flex h-7 w-7 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-active-bg)] hover:text-[var(--shell-text-primary)]"
                      >
                        {copiedFile ? (
                          <IconCheck className="h-3.5 w-3.5 text-[var(--semantic-emerald)]" />
                        ) : (
                          <IconCopy className="h-3.5 w-3.5" />
                        )}
                      </motion.button>

                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.95 }}
                        onClick={() => void handleCopyFile(item, "path")}
                        title="Copy Path"
                        aria-label={`Copy path ${item.name}`}
                        className="ui-transition flex h-7 w-7 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-active-bg)] hover:text-[var(--shell-text-primary)]"
                      >
                        {copiedPath ? (
                          <IconCheck className="h-3.5 w-3.5 text-[var(--semantic-emerald)]" />
                        ) : (
                          <IconLink className="h-3.5 w-3.5" />
                        )}
                      </motion.button>

                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.95 }}
                        onClick={() => onRemoveItem(item.id)}
                        title="Remove from Stash"
                        aria-label={`Remove ${item.name}`}
                        className="ui-transition flex h-7 w-7 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-active-bg)] hover:text-[var(--semantic-crimson)]"
                      >
                        <IconX className="h-3.5 w-3.5" />
                      </motion.button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )
      ) : (
        <StashClipboardTab
          clipboardItems={clipboardItems}
          nowMs={nowMs}
          onCopyClipboardItem={onCopyClipboardItem}
          onTogglePinClipboardItem={onTogglePinClipboardItem}
          onDeleteClipboardItem={onDeleteClipboardItem}
        />
      )}
    </div>
  );
}
