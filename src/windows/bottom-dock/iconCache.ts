export const FRONTEND_ICON_CACHE_MAX = 64;
export const ICON_BATCH_MAX_PATHS = 32;

/** Bounded in-memory LRU cache backed by JS `Map` insertion order. */
export class BoundedIconLruCache {
  private readonly maxEntries: number;
  private readonly entries = new Map<string, string>();

  constructor(maxEntries = FRONTEND_ICON_CACHE_MAX) {
    this.maxEntries = Math.max(1, Math.floor(maxEntries));
  }

  get size(): number {
    return this.entries.size;
  }

  private normalizeKey(key: string): string {
    return key.trim().toLowerCase();
  }

  has(key: string): boolean {
    const norm = this.normalizeKey(key);
    return norm.length > 0 && this.entries.has(norm);
  }

  /** Reads a cached icon without mutating LRU recency (safe during render). */
  peek(key: string): string | undefined {
    const norm = this.normalizeKey(key);
    if (!norm) return undefined;
    return this.entries.get(norm);
  }

  get(key: string): string | undefined {
    const norm = this.normalizeKey(key);
    if (!norm) return undefined;
    const val = this.entries.get(norm);
    if (val === undefined) return undefined;
    this.entries.delete(norm);
    this.entries.set(norm, val);
    return val;
  }

  set(key: string, value: string): void {
    const norm = this.normalizeKey(key);
    if (!norm || !value) return;
    if (this.entries.has(norm)) {
      this.entries.delete(norm);
    } else if (this.entries.size >= this.maxEntries) {
      const oldestKey = this.entries.keys().next().value;
      if (oldestKey !== undefined) {
        this.entries.delete(oldestKey);
      }
    }
    this.entries.set(norm, value);
  }

  setMany(record: Record<string, string>): void {
    for (const [key, value] of Object.entries(record)) {
      if (key && value) {
        this.set(key, value);
      }
    }
  }

  clear(): void {
    this.entries.clear();
  }
}

export function selectMissingIconPaths(
  paths: readonly string[],
  cache: Pick<BoundedIconLruCache, "has">,
  inFlight: ReadonlySet<string>,
  failed: ReadonlySet<string>,
  maxBatch = ICON_BATCH_MAX_PATHS,
): string[] {
  const limit = Math.max(0, Math.floor(maxBatch));
  if (limit === 0) return [];

  const batch: string[] = [];
  const seenLower = new Set<string>();

  for (const raw of paths) {
    const trimmed = raw.trim();
    if (!trimmed) continue;
    const lower = trimmed.toLowerCase();
    if (seenLower.has(lower)) continue;
    seenLower.add(lower);

    if (cache.has(trimmed) || cache.has(lower) || inFlight.has(lower) || failed.has(lower)) {
      continue;
    }

    batch.push(trimmed);
    if (batch.length >= limit) {
      break;
    }
  }

  return batch;
}

export const searchIconLruCache = new BoundedIconLruCache(FRONTEND_ICON_CACHE_MAX);
