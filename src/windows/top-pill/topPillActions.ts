import { invoke } from "@tauri-apps/api/core";
import type {
  DropzoneActionResult,
  DropzoneImageFormat,
  DropzoneResizePreset,
  MediaState,
} from "@/types/ipc";

export function invokeMediaAction(
  command: "media_play_pause" | "media_next" | "media_previous",
  onMediaUpdated: (media: MediaState) => void,
): void {
  void invoke<boolean>(command)
    .then(() => invoke<MediaState>("get_current_media"))
    .then(onMediaUpdated)
    .catch(() => {});
}

export function invokeSeekMediaPosition(positionMs: number): void {
  void invoke<void>("seek_media_position", { positionMs: Math.max(0, Math.round(positionMs)) }).catch(
    () => {},
  );
}

export function openStashItemInOs(path: string): void {
  void invoke("open_stash_item", { path }).catch(() => {});
}

export async function copyStashItemToClipboard(
  path: string,
  mode: "file" | "path",
): Promise<void> {
  await invoke("copy_stash_item_to_clipboard", { path, mode });
}

export function removeStashItemById(id: string): void {
  void invoke<boolean>("remove_stash_item", { id }).catch(() => {});
}

export function clearAllStashItems(): void {
  void invoke("clear_stash").catch(() => {});
}

export async function copyClipboardHistoryItem(id: string): Promise<void> {
  await invoke("copy_clipboard_item", { id });
}

export function togglePinClipboardHistoryItem(id: string): void {
  void invoke<boolean>("toggle_pin_clipboard_item", { id }).catch(() => {});
}

export function deleteClipboardHistoryItem(id: string): void {
  void invoke<boolean>("delete_clipboard_item", { id }).catch(() => {});
}

export function clearAllClipboardHistory(): void {
  void invoke("clear_clipboard_history").catch(() => {});
}

export async function invokeDropzoneZipFiles(
  paths: string[],
): Promise<DropzoneActionResult> {
  return invoke<DropzoneActionResult>("dropzone_zip_files", { paths });
}

export async function invokeDropzoneProcessImages(
  paths: string[],
  format: DropzoneImageFormat,
  resize: DropzoneResizePreset,
): Promise<DropzoneActionResult> {
  return invoke<DropzoneActionResult>("dropzone_process_images", {
    paths,
    format,
    resize,
  });
}

export async function invokeDropzoneRevealPath(path: string): Promise<void> {
  await invoke<void>("dropzone_reveal_path", { path });
}
