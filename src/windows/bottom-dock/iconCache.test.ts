import assert from "node:assert/strict";
import test from "node:test";
import {
  BoundedIconLruCache,
  FRONTEND_ICON_CACHE_MAX,
  ICON_BATCH_MAX_PATHS,
  selectMissingIconPaths,
} from "./iconCache.ts";

test("BoundedIconLruCache evicts least recently used entry when capacity is exceeded", () => {
  const cache = new BoundedIconLruCache(3);
  cache.set("a", "data:image/png;base64,A");
  cache.set("b", "data:image/png;base64,B");
  cache.set("c", "data:image/png;base64,C");

  // Touch "a" so "b" becomes least recently used.
  assert.equal(cache.get("a"), "data:image/png;base64,A");

  cache.set("d", "data:image/png;base64,D");

  assert.equal(cache.size, 3);
  assert.equal(cache.has("b"), false);
  assert.equal(cache.peek("A"), "data:image/png;base64,A");
  assert.equal(cache.get("a"), "data:image/png;base64,A");
  assert.equal(cache.get("c"), "data:image/png;base64,C");
  assert.equal(cache.get("d"), "data:image/png;base64,D");

  // peek() must read without promoting LRU order: "a" is currently oldest, so inserting "e" evicts "a".
  assert.equal(cache.peek("a"), "data:image/png;base64,A");
  cache.set("e", "data:image/png;base64,E");
  assert.equal(cache.has("a"), false);
  assert.equal(cache.has("e"), true);
});

test("BoundedIconLruCache updates existing key in place without evicting others and supports clear", () => {
  const cache = new BoundedIconLruCache(2);
  cache.set("x", "old");
  cache.set("y", "keep");
  cache.set("x", "new");

  assert.equal(cache.size, 2);
  assert.equal(cache.get("x"), "new");
  assert.equal(cache.get("y"), "keep");

  cache.setMany({ z: "third" });
  assert.equal(cache.size, 2);
  // "y" was accessed after "x", so "x" is evicted.
  assert.equal(cache.has("x"), false);
  assert.equal(cache.has("y"), true);
  assert.equal(cache.has("z"), true);

  cache.clear();
  assert.equal(cache.size, 0);
  assert.equal(FRONTEND_ICON_CACHE_MAX, 64);
  assert.equal(ICON_BATCH_MAX_PATHS, 32);
});

test("selectMissingIconPaths deduplicates case-insensitively, skips cached/in-flight/failed, and clamps batch", () => {
  const cache = new BoundedIconLruCache(16);
  cache.set("C:\\Cached.exe", "data:image/png;base64,cached");
  const inFlight = new Set(["c:\\inflight.exe"]);
  const failed = new Set(["c:\\missing.exe"]);

  const input = [
    "",
    "   ",
    "C:\\Cached.exe",
    "c:\\cached.exe",
    "C:\\InFlight.exe",
    "C:\\Missing.exe",
    "C:\\App1.exe",
    "c:\\app1.exe",
    "C:\\App2.exe",
    "C:\\App3.exe",
    "C:\\App4.exe",
  ];

  const batch = selectMissingIconPaths(input, cache, inFlight, failed, 3);
  assert.deepEqual(batch, ["C:\\App1.exe", "C:\\App2.exe", "C:\\App3.exe"]);
});
