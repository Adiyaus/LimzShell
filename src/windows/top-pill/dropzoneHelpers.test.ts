import assert from "node:assert/strict";
import test from "node:test";
import type { DropzoneActionResult, StashItem } from "../../types/ipc.ts";
import {
  filterDropzoneImageItems,
  formatDropzoneError,
  formatDropzoneResultTitle,
  getDropzoneCopyPathsLabel,
  getDropzoneCopyPathsPayload,
  getDropzoneDisplayFilename,
  getDropzoneImageButtonLabel,
  isDropzoneImageItem,
} from "./dropzoneHelpers.ts";

function makeStashItem(overrides: Partial<StashItem>): StashItem {
  return {
    id: "s-1",
    name: "sample.png",
    path: "C:\\Users\\Demo\\Pictures\\sample.png",
    extension: "png",
    isDir: false,
    sizeBytes: 1024,
    mimeHint: "image/png",
    thumbnailBase64: null,
    addedAtMs: 1,
    ...overrides,
  };
}

test("isDropzoneImageItem and filterDropzoneImageItems detect valid image files only", () => {
  const items: StashItem[] = [
    makeStashItem({ id: "1", name: "a.PNG", extension: "PNG", isDir: false }),
    makeStashItem({ id: "2", name: "b.jpg", extension: "jpg", isDir: false }),
    makeStashItem({ id: "3", name: "notes.txt", extension: "txt", isDir: false }),
    makeStashItem({ id: "4", name: "folder.png", extension: "png", isDir: true }),
    makeStashItem({ id: "5", name: "hero.webp", extension: "webp", isDir: false }),
  ];

  assert.equal(isDropzoneImageItem(items[0]), true);
  assert.equal(isDropzoneImageItem(items[2]), false);
  assert.equal(isDropzoneImageItem(items[3]), false);

  const filtered = filterDropzoneImageItems(items);
  assert.deepEqual(
    filtered.map((item) => item.id),
    ["1", "2", "5"],
  );
});

test("getDropzoneImageButtonLabel and getDropzoneCopyPathsLabel adapt to counts", () => {
  assert.equal(getDropzoneImageButtonLabel(0), "");
  assert.equal(getDropzoneImageButtonLabel(1), "Image");
  assert.equal(getDropzoneImageButtonLabel(3), "Images (3)");

  assert.equal(getDropzoneCopyPathsLabel(1), "Copy Path");
  assert.equal(getDropzoneCopyPathsLabel(2), "Copy Paths");
});

test("getDropzoneCopyPathsPayload joins non-empty paths with newlines", () => {
  assert.equal(
    getDropzoneCopyPathsPayload([
      { path: "C:\\a.png" },
      { path: "  " },
      { path: "C:\\b.txt" },
    ]),
    "C:\\a.png\nC:\\b.txt",
  );
});

test("getDropzoneDisplayFilename extracts clean basename from Windows and POSIX paths", () => {
  assert.equal(
    getDropzoneDisplayFilename("C:\\Users\\Demo\\Desktop\\LimzShell_Archive (2).zip"),
    "LimzShell_Archive (2).zip",
  );
  assert.equal(getDropzoneDisplayFilename("/tmp/photos/photo_1280.jpg"), "photo_1280.jpg");
  assert.equal(getDropzoneDisplayFilename("   "), "Output");
});

test("formatDropzoneResultTitle summarizes single and multi-file outputs cleanly", () => {
  const single: DropzoneActionResult = {
    action: "zip",
    outputPaths: ["C:\\Temp\\Archive.zip"],
    summary: "Zipped 2 files into Archive.zip",
    totalBytes: 4096,
  };
  assert.equal(formatDropzoneResultTitle(single), "Archive.zip");

  const multi: DropzoneActionResult = {
    action: "image",
    outputPaths: ["C:\\Temp\\a_1280.jpg", "C:\\Temp\\b_1280.jpg"],
    summary: "Converted 2 images to JPG",
    totalBytes: 8192,
  };
  assert.equal(formatDropzoneResultTitle(multi), "2 images saved");
});

test("formatDropzoneError produces friendly non-empty error copy", () => {
  assert.equal(formatDropzoneError("Total input size exceeds 250 MB zip limit"), "Total input size exceeds 250 MB zip limit");
  assert.equal(formatDropzoneError(new Error("Access denied")), "Access denied");
  assert.equal(formatDropzoneError(""), "Dropzone action failed");
});
