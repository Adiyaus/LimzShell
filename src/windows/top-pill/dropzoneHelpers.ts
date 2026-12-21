import type { DropzoneActionResult, StashItem } from "../../types/ipc.ts";

const SUPPORTED_IMAGE_EXTENSIONS = new Set([
  "png",
  "jpg",
  "jpeg",
  "webp",
  "bmp",
  "gif",
  "tif",
  "tiff",
]);

export function isDropzoneImageItem(
  item: Pick<StashItem, "isDir" | "extension">,
): boolean {
  if (item.isDir) return false;
  const ext = item.extension.trim().toLowerCase().replace(/^\./, "");
  return SUPPORTED_IMAGE_EXTENSIONS.has(ext);
}

export function filterDropzoneImageItems(items: StashItem[]): StashItem[] {
  return items.filter(isDropzoneImageItem);
}

export function getDropzoneImageButtonLabel(imageCount: number): string {
  if (!Number.isFinite(imageCount) || imageCount <= 0) return "";
  return imageCount === 1 ? "Image" : `Images (${Math.floor(imageCount)})`;
}

export function getDropzoneCopyPathsLabel(itemCount: number): string {
  return itemCount > 1 ? "Copy Paths" : "Copy Path";
}

export function getDropzoneCopyPathsPayload(
  items: Array<Pick<StashItem, "path">>,
): string {
  return items
    .map((item) => item.path.trim())
    .filter((path) => path.length > 0)
    .join("\n");
}

export function getDropzoneDisplayFilename(path: string): string {
  const cleaned = path.trim().replace(/[\\/]+$/, "");
  if (!cleaned) return "Output";
  const segments = cleaned.split(/[\\/]/).filter(Boolean);
  return segments[segments.length - 1] ?? "Output";
}

export function formatDropzoneResultTitle(result: DropzoneActionResult): string {
  if (result.outputPaths.length === 1) {
    return getDropzoneDisplayFilename(result.outputPaths[0]);
  }
  if (result.outputPaths.length > 1) {
    const noun = result.action === "image" ? "images" : "files";
    return `${result.outputPaths.length} ${noun} saved`;
  }
  return result.summary.trim() || "Completed";
}

export function formatDropzoneError(err: unknown): string {
  if (typeof err === "string" && err.trim().length > 0) {
    return err.trim();
  }
  if (err instanceof Error && err.message.trim().length > 0) {
    return err.message.trim();
  }
  return "Dropzone action failed";
}
