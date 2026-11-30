import { useEffect } from "react";
import type { ScriptTab } from "./undoHistory";

interface UseKeyboardShortcutsOptions {
  tabs: ScriptTab[];
  activeTabId: string;
  findInputRef: React.RefObject<HTMLInputElement | null>;
  onToggleFocusMode: () => void;
  onSave: (saveAs: boolean) => void;
  onExportPdf: () => void;
  onPrint: () => void;
  onToggleCommandPalette: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onOpenFind: (withReplace: boolean) => void;
  onResetZoom: () => void;
  onNewTab: () => void;
  onCloseTab: (tabId: string) => void;
  onSelectTab: (tabId: string) => void;
}

export function useKeyboardShortcuts({
  tabs,
  activeTabId,
  findInputRef,
  onToggleFocusMode,
  onSave,
  onExportPdf,
  onPrint,
  onToggleCommandPalette,
  onUndo,
  onRedo,
  onOpenFind,
  onResetZoom,
  onNewTab,
  onCloseTab,
  onSelectTab,
}: UseKeyboardShortcutsOptions) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "F11") {
        e.preventDefault();
        onToggleFocusMode();
        return;
      }
      if ((e.ctrlKey || e.metaKey) && !e.altKey) {
        const k = e.key.toLowerCase();
        if (k === "s") {
          e.preventDefault();
          onSave(e.shiftKey);
        } else if (k === "e") {
          e.preventDefault();
          onExportPdf();
        } else if (k === "p") {
          e.preventDefault();
          onPrint();
        } else if (k === "k") {
          e.preventDefault();
          onToggleCommandPalette();
        } else if (k === "z" && !e.shiftKey) {
          e.preventDefault();
          onUndo();
        } else if (k === "y" || (k === "z" && e.shiftKey)) {
          e.preventDefault();
          onRedo();
        } else if (k === "f") {
          e.preventDefault();
          onOpenFind(false);
          requestAnimationFrame(() => findInputRef.current?.focus());
        } else if (k === "h") {
          e.preventDefault();
          onOpenFind(true);
          requestAnimationFrame(() => findInputRef.current?.focus());
        } else if (e.key === "0") {
          e.preventDefault();
          onResetZoom();
        } else if (k === "t") {
          e.preventDefault();
          onNewTab();
        } else if (k === "w" && tabs.length > 1) {
          e.preventDefault();
          onCloseTab(activeTabId);
        } else if (e.key === "Tab" && tabs.length > 1) {
          e.preventDefault();
          const idx = tabs.findIndex((t) => t.id === activeTabId);
          if (idx !== -1) {
            const nextIdx = (idx + (e.shiftKey ? -1 : 1) + tabs.length) % tabs.length;
            onSelectTab(tabs[nextIdx].id);
          }
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [
    tabs,
    activeTabId,
    findInputRef,
    onToggleFocusMode,
    onSave,
    onExportPdf,
    onPrint,
    onToggleCommandPalette,
    onUndo,
    onRedo,
    onOpenFind,
    onResetZoom,
    onNewTab,
    onCloseTab,
    onSelectTab,
  ]);
}
