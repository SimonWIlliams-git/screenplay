import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { DocumentModel, UiLanguage } from "../types";

interface UseAutoSaveOptions {
  doc: DocumentModel | null;
  dirty: boolean;
  anyTabDirty: boolean;
  filePath: string | null;
  language: UiLanguage;
  flushPendingDelta: () => Promise<void>;
  onBackupSaved: (label: string) => void;
  onRequestClosePrompt: (prompt: {
    label: string;
    isAppClose?: boolean;
    run: () => void;
  }) => void;
}

export function useAutoSave({
  doc,
  dirty,
  anyTabDirty,
  filePath,
  language,
  flushPendingDelta,
  onBackupSaved,
  onRequestClosePrompt,
}: UseAutoSaveOptions) {
  // Sync dirty flag across ALL open tabs to Rust for native CloseRequested protection
  // Skip redundant `set_dirty_state(false)` IPC on initial mount when nothing is dirty yet.
  const prevSyncedDirtyRef = useRef<boolean>(false);
  useEffect(() => {
    if (prevSyncedDirtyRef.current === anyTabDirty) return;
    prevSyncedDirtyRef.current = anyTabDirty;
    invoke("set_dirty_state", { dirty: anyTabDirty }).catch(() => {});
  }, [anyTabDirty]);

  const languageRef = useRef(language);
  languageRef.current = language;
  const onRequestClosePromptRef = useRef(onRequestClosePrompt);
  onRequestClosePromptRef.current = onRequestClosePrompt;

  // Listen for native Tauri window close requests when unsaved changes exist (StrictMode-safe!)
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    listen("app-close-requested", () => {
      onRequestClosePromptRef.current({
        label: languageRef.current === "it" ? "chiudere Screenplay" : "closing Screenplay",
        isAppClose: true,
        run: () => {
          invoke("confirm_close_window").catch(() => {});
        },
      });
    })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, []);

  const docRef = useRef(doc);
  docRef.current = doc;
  const dirtyRef = useRef(dirty);
  dirtyRef.current = dirty;
  const anyTabDirtyRef = useRef(anyTabDirty);
  anyTabDirtyRef.current = anyTabDirty;
  const filePathRef = useRef(filePath);
  filePathRef.current = filePath;
  const flushPendingDeltaRef = useRef(flushPendingDelta);
  flushPendingDeltaRef.current = flushPendingDelta;
  const onBackupSavedRef = useRef(onBackupSaved);
  onBackupSavedRef.current = onBackupSaved;

  // Crash-safe zero-IPC autosave every 30s when there are unsaved changes
  useEffect(() => {
    const timer = window.setInterval(() => {
      if (!dirtyRef.current || !docRef.current) return;
      flushPendingDeltaRef
        .current()
        .then(() =>
          invoke<string>("autosave_backup", {
            doc: null,
            currentPath: filePathRef.current,
          })
        )
        .then((res) => {
          if (res === "skipped") return;
          const stamp = new Date().toLocaleTimeString([], {
            hour: "2-digit",
            minute: "2-digit",
          });
          onBackupSavedRef.current(`Backup ${stamp}`);
        })
        .catch(() => {});
    }, 30000);
    return () => window.clearInterval(timer);
  }, []);

  // Warn on window close if unsaved changes exist in ANY open tab
  useEffect(() => {
    const handler = (e: BeforeUnloadEvent) => {
      if (anyTabDirtyRef.current) {
        e.preventDefault();
        e.returnValue = "";
      }
    };
    window.addEventListener("beforeunload", handler);
    return () => window.removeEventListener("beforeunload", handler);
  }, []);
}
