import { useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { resolveSearchNextIndex, type SearchResultItem } from "../searchHelpers";

interface UseSearchKeyboardNavParams {
  query: string;
  viewMode: "search" | "all";
  results: SearchResultItem[];
  frequentSectionCount: number;
  isHorizontalFrequentActive: boolean;
  powerMenuOpen: boolean;
  hasRowMenu: boolean;
  onClosePowerMenu: () => void;
  onCloseRowMenu: () => void;
  onCloseSearch: () => void;
  onExecuteItem: (item: SearchResultItem) => void;
}

export function useSearchKeyboardNav({
  query,
  viewMode,
  results,
  frequentSectionCount,
  isHorizontalFrequentActive,
  powerMenuOpen,
  hasRowMenu,
  onClosePowerMenu,
  onCloseRowMenu,
  onCloseSearch,
  onExecuteItem,
}: UseSearchKeyboardNavParams) {
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [confirmCommandId, setConfirmCommandId] = useState<string | null>(null);
  const itemRefs = useRef<Array<HTMLDivElement | null>>([]);

  useEffect(() => {
    setSelectedIndex(0);
    setConfirmCommandId(null);
  }, [query]);

  useEffect(() => {
    if (selectedIndex >= results.length && results.length > 0) {
      setSelectedIndex(0);
    }
  }, [results.length, selectedIndex]);

  useEffect(() => {
    if (viewMode === "search") {
      itemRefs.current[selectedIndex]?.scrollIntoView({ block: "nearest" });
    }
  }, [selectedIndex, viewMode]);

  const handleKeyDown = (e: ReactKeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (powerMenuOpen) {
        onClosePowerMenu();
        return;
      }
      if (hasRowMenu) {
        onCloseRowMenu();
        return;
      }
      if (confirmCommandId) {
        setConfirmCommandId(null);
        return;
      }
      onCloseSearch();
      return;
    }

    if (viewMode === "all" || results.length === 0) return;

    if (
      e.key === "ArrowDown" ||
      e.key === "ArrowUp" ||
      e.key === "ArrowLeft" ||
      e.key === "ArrowRight"
    ) {
      const nextIndex = resolveSearchNextIndex({
        currentIndex: selectedIndex,
        key: e.key,
        totalCount: results.length,
        frequentCount: frequentSectionCount,
        isHorizontalFrequentActive,
      });
      if (nextIndex !== null) {
        e.preventDefault();
        setConfirmCommandId(null);
        setSelectedIndex(nextIndex);
      }
      return;
    }

    if (e.key === "Enter") {
      e.preventDefault();
      const target = results[selectedIndex] ?? results[0];
      if (target) {
        onExecuteItem(target);
      }
    }
  };

  return {
    selectedIndex,
    setSelectedIndex,
    confirmCommandId,
    setConfirmCommandId,
    itemRefs,
    handleKeyDown,
  };
}
