import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { recordDiagnosticError } from "@/lib/diagnostics";
import type { InstalledApp } from "@/types/ipc";
import { ICON_BATCH_MAX_PATHS, searchIconLruCache, selectMissingIconPaths } from "../iconCache";
import type { AlphabetAppGroup, SearchResultItem } from "../searchHelpers";

const ICON_BATCH_DEBOUNCE_MS = 35;
const INITIAL_ALL_VIEW_PREFETCH_COUNT = 16;

interface UseSearchIconPrefetchParams {
  isOpen: boolean;
  viewMode: "search" | "all";
  results: SearchResultItem[];
  alphabetGroups: AlphabetAppGroup[];
  allListScrollRef: RefObject<HTMLDivElement | null>;
}

export function useSearchIconPrefetch({
  isOpen,
  viewMode,
  results,
  alphabetGroups,
  allListScrollRef,
}: UseSearchIconPrefetchParams) {
  const [iconRenderVersion, setIconRenderVersion] = useState(0);
  const [observedAllPaths, setObservedAllPaths] = useState<string[]>([]);
  const [batchContinueSeq, setBatchContinueSeq] = useState(0);

  const allRowObserverRef = useRef<IntersectionObserver | null>(null);
  const allRowNodesRef = useRef<Map<string, HTMLDivElement>>(new Map());
  const inFlightIconPathsRef = useRef<Set<string>>(new Set());
  const failedIconPathsRef = useRef<Set<string>>(new Set());
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    const inFlight = inFlightIconPathsRef.current;
    const rowNodes = allRowNodesRef.current;
    return () => {
      mountedRef.current = false;
      inFlight.clear();
      allRowObserverRef.current?.disconnect();
      allRowObserverRef.current = null;
      rowNodes.clear();
    };
  }, []);

  const visibleIconTargetPaths = useMemo(() => {
    if (!isOpen) return [];
    if (viewMode === "search") {
      const paths: string[] = [];
      for (const item of results) {
        if (item.kind === "app" && !item.app.iconBase64) {
          paths.push(item.app.launchPath);
        }
      }
      return paths;
    }

    if (observedAllPaths.length > 0) {
      return observedAllPaths;
    }

    const initialPaths: string[] = [];
    for (const group of alphabetGroups) {
      for (const app of group.apps) {
        if (initialPaths.length >= INITIAL_ALL_VIEW_PREFETCH_COUNT) break;
        if (!app.iconBase64) {
          initialPaths.push(app.launchPath);
        }
      }
      if (initialPaths.length >= INITIAL_ALL_VIEW_PREFETCH_COUNT) break;
    }
    return initialPaths;
  }, [alphabetGroups, isOpen, observedAllPaths, results, viewMode]);

  useEffect(() => {
    if (!isOpen || viewMode !== "all") {
      allRowObserverRef.current?.disconnect();
      allRowObserverRef.current = null;
      setObservedAllPaths((prev) => (prev.length === 0 ? prev : []));
      return;
    }

    const root = allListScrollRef.current;
    if (!root || typeof IntersectionObserver === "undefined") {
      return;
    }

    const observer = new IntersectionObserver(
      (entries) => {
        setObservedAllPaths((prev) => {
          const next = new Set(prev);
          let changed = false;
          for (const entry of entries) {
            const launchPath = (entry.target as HTMLElement).dataset.launchPath;
            if (!launchPath) continue;
            if (entry.isIntersecting) {
              if (!next.has(launchPath)) {
                next.add(launchPath);
                changed = true;
              }
            } else if (next.delete(launchPath)) {
              changed = true;
            }
          }
          return changed ? Array.from(next) : prev;
        });
      },
      { root, rootMargin: "120px 0px" },
    );

    allRowObserverRef.current = observer;
    for (const node of allRowNodesRef.current.values()) {
      observer.observe(node);
    }

    return () => {
      observer.disconnect();
      if (allRowObserverRef.current === observer) {
        allRowObserverRef.current = null;
      }
    };
  }, [allListScrollRef, alphabetGroups, isOpen, viewMode]);

  const registerAllAppRowRef = useCallback((launchPath: string, node: HTMLDivElement | null) => {
    const prev = allRowNodesRef.current.get(launchPath);
    if (prev && prev !== node) {
      allRowObserverRef.current?.unobserve(prev);
      allRowNodesRef.current.delete(launchPath);
    }
    if (node) {
      allRowNodesRef.current.set(launchPath, node);
      allRowObserverRef.current?.observe(node);
    }
  }, []);

  const seedObservedPaths = useCallback((seedPaths: string[]) => {
    if (seedPaths.length === 0) return;
    setObservedAllPaths((prev) => {
      const merged = new Set(prev);
      let changed = false;
      for (const p of seedPaths) {
        if (!merged.has(p)) {
          merged.add(p);
          changed = true;
        }
      }
      return changed ? Array.from(merged) : prev;
    });
  }, []);

  useEffect(() => {
    if (!isOpen || visibleIconTargetPaths.length === 0) return;

    for (const path of visibleIconTargetPaths) {
      searchIconLruCache.get(path);
    }

    const pending = selectMissingIconPaths(
      visibleIconTargetPaths,
      searchIconLruCache,
      inFlightIconPathsRef.current,
      failedIconPathsRef.current,
      ICON_BATCH_MAX_PATHS,
    );
    if (pending.length === 0) return;

    let cancelled = false;
    const timer = window.setTimeout(() => {
      if (cancelled || !mountedRef.current) return;
      const batch = selectMissingIconPaths(
        visibleIconTargetPaths,
        searchIconLruCache,
        inFlightIconPathsRef.current,
        failedIconPathsRef.current,
        ICON_BATCH_MAX_PATHS,
      );
      if (batch.length === 0) return;

      for (const path of batch) {
        inFlightIconPathsRef.current.add(path.toLowerCase());
      }

      void invoke<Record<string, string>>("get_app_icons_batch", { paths: batch })
        .then((fetched) => {
          for (const path of batch) {
            inFlightIconPathsRef.current.delete(path.toLowerCase());
          }
          const resolvedMap = fetched && typeof fetched === "object" ? fetched : {};
          searchIconLruCache.setMany(resolvedMap);

          for (const path of batch) {
            if (!resolvedMap[path] && !searchIconLruCache.has(path)) {
              failedIconPathsRef.current.add(path.toLowerCase());
            }
          }

          if (!mountedRef.current) return;
          if (Object.keys(resolvedMap).length > 0) {
            setIconRenderVersion((v) => v + 1);
          }
          if (batch.length >= ICON_BATCH_MAX_PATHS) {
            setBatchContinueSeq((seq) => seq + 1);
          }
        })
        .catch((err) => {
          for (const path of batch) {
            inFlightIconPathsRef.current.delete(path.toLowerCase());
          }
          recordDiagnosticError("search.get_app_icons_batch", err);
        });
    }, ICON_BATCH_DEBOUNCE_MS);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [batchContinueSeq, isOpen, visibleIconTargetPaths]);

  const resolveAppIconSrc = useCallback(
    (app: InstalledApp): string | null => {
      void iconRenderVersion;
      return app.iconBase64 ?? searchIconLruCache.peek(app.launchPath) ?? null;
    },
    [iconRenderVersion],
  );

  const resetIconCache = useCallback(() => {
    searchIconLruCache.clear();
    failedIconPathsRef.current.clear();
    setIconRenderVersion((v) => v + 1);
  }, []);

  return {
    resolveAppIconSrc,
    registerAllAppRowRef,
    seedObservedPaths,
    resetIconCache,
  };
}
