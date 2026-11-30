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
  onRequestClosePrompt: (prompt: { label: string; run: () => void }) => void;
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
  useEffect(() => {
    invoke("set_dirty_state", { dirty: anyTabDirty }).catch(() => {});
  }, [anyTabDirty]);

  const languageRef = useRef(language);
  languageRef.current = language;
  const onRequestClosePromptRef = useRef(onRequestClosePrompt);
  onRequestClosePromptRef.current = onRequestClosePrompt;

  // Listen for native Tauri window close requests when unsaved changes exist
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen("app-close-requested", () => {
      onRequestClosePromptRef.current({
        label: languageRef.current === "it" ? "chiudere Screenplay" : "closing Screenplay",
        run: () => {
          invoke("confirm_close_window").catch(() => {});
        },
      });
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const docRef = useRef(doc);
  docRef.current = doc;
  const dirtyRef = useRef(dirty);
  dirtyRef.current = dirty;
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
        .then(() => {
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

  // Warn on window close if unsaved changes exist
  useEffect(() => {
    const handler = (e: BeforeUnloadEvent) => {
      if (dirtyRef.current) {
        e.preventDefault();
        e.returnValue = "";
      }
    };
    window.addEventListener("beforeunload", handler);
    return () => window.removeEventListener("beforeunload", handler);
  }, []);
}
