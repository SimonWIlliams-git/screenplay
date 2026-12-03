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
        const target = e.target as HTMLElement | null;
        const isModalOpen = Boolean(
          document.querySelector(".modal-backdrop, .welcome-hub-backdrop")
        );
        const isAuxiliaryInput =
          Boolean(target) &&
          (target!.tagName === "INPUT" ||
            target!.tagName === "TEXTAREA" ||
            target!.tagName === "SELECT" ||
            target!.isContentEditable) &&
          !target!.classList.contains("inline-page-textarea") &&
          !target!.closest(".dual-inline-overlay");

        if (k === "s") {
          if (isModalOpen) return;
          e.preventDefault();
          onSave(e.shiftKey);
        } else if (k === "e") {
          if (isModalOpen) return;
          e.preventDefault();
          onExportPdf();
        } else if (k === "p") {
          if (isModalOpen) return;
          e.preventDefault();
          onPrint();
        } else if (k === "k") {
          if (document.querySelector(".welcome-hub-backdrop")) return;
          e.preventDefault();
          onToggleCommandPalette();
        } else if (k === "z" && !e.shiftKey) {
          if (isAuxiliaryInput || isModalOpen) return;
          e.preventDefault();
          onUndo();
        } else if (k === "y" || (k === "z" && e.shiftKey)) {
          if (isAuxiliaryInput || isModalOpen) return;
          e.preventDefault();
          onRedo();
        } else if (k === "f") {
          if (isModalOpen) return;
          e.preventDefault();
          onOpenFind(false);
          requestAnimationFrame(() => findInputRef.current?.focus());
        } else if (k === "h") {
          if (isModalOpen) return;
          e.preventDefault();
          onOpenFind(true);
          requestAnimationFrame(() => findInputRef.current?.focus());
        } else if (e.key === "0") {
          if (isModalOpen) return;
          e.preventDefault();
          onResetZoom();
        } else if (k === "t") {
          if (isModalOpen) return;
          e.preventDefault();
          onNewTab();
        } else if (k === "w" && tabs.length > 1) {
          if (isModalOpen) return;
          e.preventDefault();
          onCloseTab(activeTabId);
        } else if (e.key === "Tab" && tabs.length > 1) {
          if (isModalOpen) return;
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
