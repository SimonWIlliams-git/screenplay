import React, { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Minimize2, Search, X } from "lucide-react";
import { Navigator } from "./components/Navigator";
import { PageEditor, PaperTheme } from "./components/PageEditor";
import { InspectorPanel } from "./components/InspectorPanel";
import { StudioHeader } from "./components/StudioHeader";
import { SplitViewPane } from "./components/SplitViewPane";
import { RightToolRail } from "./components/RightToolRail";
import { StatusBar } from "./components/StatusBar";
import { TabBar, TabBarItem } from "./components/TabBar";
import type { PaletteCommand } from "./components/modals/UtilityModals";
import {
  ParsedPasteBlock,
  applyLayoutDelta,
  countDocWords,
  countTextWords,
} from "./layoutUtils";

const IndexCardsView = lazy(() =>
  import("./components/IndexCardsView").then((m) => ({ default: m.IndexCardsView }))
);
const BeatBoardView = lazy(() =>
  import("./components/BeatBoardView").then((m) => ({ default: m.BeatBoardView }))
);
const TitlePageModal = lazy(() =>
  import("./components/modals/DocumentModals").then((m) => ({ default: m.TitlePageModal }))
);
const PageLayoutModal = lazy(() =>
  import("./components/modals/DocumentModals").then((m) => ({ default: m.PageLayoutModal }))
);
const HeaderFooterModal = lazy(() =>
  import("./components/modals/DocumentModals").then((m) => ({ default: m.HeaderFooterModal }))
);
const TemplatePickerModal = lazy(() =>
  import("./components/modals/DocumentModals").then((m) => ({ default: m.TemplatePickerModal }))
);
const ElementSettingsModal = lazy(() =>
  import("./components/modals/DocumentModals").then((m) => ({ default: m.ElementSettingsModal }))
);
const ReportsModal = lazy(() =>
  import("./components/modals/ProductionModals").then((m) => ({ default: m.ReportsModal }))
);
const CalibrationModal = lazy(() =>
  import("./components/modals/ProductionModals").then((m) => ({ default: m.CalibrationModal }))
);
const PdfExportModal = lazy(() =>
  import("./components/modals/ProductionModals").then((m) => ({ default: m.PdfExportModal }))
);
const SmartTypeModal = lazy(() =>
  import("./components/modals/ProductionModals").then((m) => ({ default: m.SmartTypeModal }))
);
const RevisionManagerModal = lazy(() =>
  import("./components/modals/ProductionModals").then((m) => ({ default: m.RevisionManagerModal }))
);
const DiffViewerModal = lazy(() =>
  import("./components/modals/ProductionModals").then((m) => ({ default: m.DiffViewerModal }))
);
const BackupsModal = lazy(() =>
  import("./components/modals/UtilityModals").then((m) => ({ default: m.BackupsModal }))
);
const CommandPaletteModal = lazy(() =>
  import("./components/modals/UtilityModals").then((m) => ({ default: m.CommandPaletteModal }))
);
const SpellcheckModal = lazy(() =>
  import("./components/modals/UtilityModals").then((m) => ({ default: m.SpellcheckModal }))
);
const UnsavedChangesModal = lazy(() =>
  import("./components/modals/UtilityModals").then((m) => ({ default: m.UnsavedChangesModal }))
);
import {
  applyTextEditPreservingStyles,
  concatRuns,
  defaultTextStyle,
  splitRunsAt,
  toggleRunStyle,
} from "./richRuns";
import {
  BackupEntry,
  BeatBoardTemplate,
  BeatCard,
  BeatConnection,
  Bookmark,
  CalibrationReport,
  CompareResult,
  ContentBlock,
  DocumentBundle,
  DocumentModel,
  ElementType,
  LayoutDelta,
  LayoutDocument,
  OutlineGroup,
  Paragraph,
  PdfExportOptions,
  ProductionReports,
  ReorderResult,
  ReplaceResult,
  SceneLayoutSummary,
  ScriptDiffReport,
  ScriptNote,
  ScriptTag,
  TextRun,
  UiLanguage,
  UiTheme,
  UserSettings,
  blockIdAt,
  paragraphPlainText,
} from "./types";
import { t } from "./i18n";

function makeParagraph(
  elementType: ElementType,
  text = "",
  revisionId: number | null = null
): Paragraph {
  return {
    id: crypto.randomUUID(),
    element_type: elementType,
    runs: [
      {
        text,
        style: defaultTextStyle(),
        font: null,
        size: null,
        color: null,
        revision_id: revisionId,
      },
    ],
    starts_new_page: false,
    alignment_override: null,
    space_before_override: null,
    left_indent_override: null,
    right_indent_override: null,
    revision_id: revisionId,
    scene_properties: null,
    locked_page_break: null,
    notes: [],
  };
}

const MAX_UNDO = 200;
const MAX_SNAPSHOTS = 25;

interface DocMetaSnapshot {
  beats: BeatCard[];
  beat_connections: BeatConnection[];
  beat_board_template: string;
  outline_groups: OutlineGroup[];
  bookmarks: Bookmark[];
  tags: ScriptTag[];
}

function captureDocMeta(doc: DocumentModel): DocMetaSnapshot {
  return {
    beats: doc.beats ?? [],
    beat_connections: doc.beat_connections ?? [],
    beat_board_template: doc.beat_board_template ?? "free",
    outline_groups: doc.outline_groups ?? [],
    bookmarks: doc.bookmarks ?? [],
    tags: doc.tags ?? [],
  };
}

type UndoEntry =
  | {
      kind: "paragraph";
      blockIndex: number;
      before: Paragraph;
      after: Paragraph;
    }
  | {
      kind: "meta";
      before: DocMetaSnapshot;
      after: DocMetaSnapshot;
    }
  | {
      kind: "snapshot";
      doc: DocumentModel;
    };

function pushBoundedUndo(stack: UndoEntry[], entry: UndoEntry): UndoEntry[] {
  const next = [...stack, entry];
  // Cap full-document snapshots to MAX_SNAPSHOTS so RAM stays tiny (<2 MB during long sessions!)
  let snapCount = 0;
  const filtered: UndoEntry[] = [];
  for (let i = next.length - 1; i >= 0; i--) {
    const it = next[i];
    if (it.kind === "snapshot") {
      if (snapCount >= MAX_SNAPSHOTS) continue;
      snapCount++;
    }
    filtered.push(it);
    if (filtered.length >= MAX_UNDO) break;
  }
  return filtered.reverse();
}

interface ScriptTab {
  id: string;
  doc: DocumentModel;
  layout: LayoutDocument;
  filePath: string | null;
  dirty: boolean;
  selectedBlockIndex: number;
  undoStack: UndoEntry[];
  redoStack: UndoEntry[];
  initialWords: number;
  currentWords: number;
}

function tabDisplayLabel(filePath: string | null, doc: DocumentModel, language: UiLanguage): string {
  if (filePath) {
    return filePath.split(/[\\/]/).pop() || filePath;
  }
  const title = doc.title_page.title.trim();
  if (title && title.toUpperCase() !== "UNTITLED SCREENPLAY") {
    return title;
  }
  return language === "it" ? "Senza titolo" : "Untitled";
}

export const App: React.FC = () => {
  const [tabs, setTabs] = useState<ScriptTab[]>([]);
  const [activeTabId, setActiveTabId] = useState<string>("");
  const [doc, setDoc] = useState<DocumentModel | null>(null);
  const [layout, setLayout] = useState<LayoutDocument | null>(null);
  const [filePath, setFilePath] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);
  const [selectedBlockIndex, setSelectedBlockIndex] = useState(0);
  const [zoom, setZoom] = useState(1.0);
  const [statusMessage, setStatusMessage] = useState("Pronto — US Letter (Formato Cinema)");

  // Professional Studio UX states
  const [uiTheme, setUiTheme] = useState<UiTheme>("dark");
  const [showNavigator, setShowNavigator] = useState(true);
  const [openMenu, setOpenMenu] = useState<"file" | "edit" | "format" | "production" | null>(null);
  const [viewMode, setViewMode] = useState<"script" | "cards" | "beats">("script");
  const [splitMode, setSplitMode] = useState<"none" | "script" | "beats" | "cards">("none");
  const [splitPageFilter, setSplitPageFilter] = useState<string>("");
  const [focusMode, setFocusMode] = useState(false);
  const [typewriterMode, setTypewriterMode] = useState(false);
  const [paperTheme, setPaperTheme] = useState<PaperTheme>("white");
  const [language, setLanguage] = useState<UiLanguage>("it");
  const [defaultWatermark, setDefaultWatermark] = useState("");
  const [spellcheckEnabled, setSpellcheckEnabled] = useState(true);
  const [spellcheckLanguage, setSpellcheckLanguage] = useState("it-IT");
  const [customDictionary, setCustomDictionary] = useState<string[]>([]);
  const [inspectorTab, setInspectorTab] = useState<
    "notes" | "tuner" | "highlight" | "breakdown" | null
  >(null);
  const [prefillTagText, setPrefillTagText] = useState("");
  const settingsLoadedRef = useRef(false);
  const paginationSeqRef = useRef(0);

  // Lightweight Delta Undo / Redo history (200B paragraph deltas + bounded structural snapshots)
  const [undoStack, setUndoStack] = useState<UndoEntry[]>([]);
  const [redoStack, setRedoStack] = useState<UndoEntry[]>([]);
  const lastUndoPushRef = useRef<number>(0);

  // Find & Replace bar
  const [showFindBar, setShowFindBar] = useState(false);
  const [showReplaceRow, setShowReplaceRow] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [replaceText, setReplaceText] = useState("");
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [searchMatchIdx, setSearchMatchIdx] = useState(0);
  const findInputRef = useRef<HTMLInputElement | null>(null);

  // Session word sprint tracking (O(1) incremental word count on live typing!)
  const initialWordsRef = useRef<number | null>(null);
  const [currentWords, setCurrentWords] = useState<number>(0);
  const [lastBackupLabel, setLastBackupLabel] = useState<string>("");

  // Modals
  const [showTitleModal, setShowTitleModal] = useState(false);
  const [showLayoutModal, setShowLayoutModal] = useState(false);
  const [showElementSettingsModal, setShowElementSettingsModal] = useState(false);
  const [showHeaderFooterModal, setShowHeaderFooterModal] = useState(false);
  const [showSpellcheckModal, setShowSpellcheckModal] = useState(false);
  const [showRevisionModal, setShowRevisionModal] = useState(false);
  const [showTemplateModal, setShowTemplateModal] = useState(false);
  const [showPdfModal, setShowPdfModal] = useState(false);
  const [diffState, setDiffState] = useState<{
    report: ScriptDiffReport;
    baselinePath: string;
  } | null>(null);
  const [showTagHighlights, setShowTagHighlights] = useState(true);
  const [pendingUnsavedAction, setPendingUnsavedAction] = useState<{
    label: string;
    run: () => void | Promise<void>;
  } | null>(null);
  const [showSmartTypeModal, setShowSmartTypeModal] = useState(false);
  const [showCommandPalette, setShowCommandPalette] = useState(false);
  const [reports, setReports] = useState<ProductionReports | null>(null);
  const [showCalibration, setShowCalibration] = useState(false);
  const [calibrationReport, setCalibrationReport] = useState<CalibrationReport | null>(null);
  const [showBackupsModal, setShowBackupsModal] = useState(false);
  const [recentFiles, setRecentFiles] = useState<string[]>([]);
  const [backups, setBackups] = useState<BackupEntry[]>([]);

  const [scrollToPageSignal, setScrollToPageSignal] = useState<{
    pageLabel: string;
    nonce: number;
  } | null>(null);
  const [focusCaretSignal, setFocusCaretSignal] = useState<{
    blockIndex: number;
    caretPos?: number;
    nonce: number;
  } | null>(null);

  const applyBundle = useCallback((bundle: DocumentBundle) => {
    paginationSeqRef.current += 1;
    setDoc(bundle.document);
    setLayout(bundle.layout);
    const totalW = countDocWords(bundle.document);
    setCurrentWords(totalW);
    if (initialWordsRef.current === null) {
      initialWordsRef.current = totalW;
    }
  }, []);

  const repaginate = useCallback(
    async (nextDoc: DocumentModel, recordUndo = true, coalesceTyping = false) => {
      if (recordUndo && doc) {
        const now = Date.now();
        if (!coalesceTyping || now - lastUndoPushRef.current > 650) {
          setUndoStack((prev) => pushBoundedUndo(prev, { kind: "snapshot", doc }));
          setRedoStack([]);
          lastUndoPushRef.current = now;
        }
      }
      const seq = ++paginationSeqRef.current;
      setDoc(nextDoc);
      setCurrentWords(countDocWords(nextDoc));
      setDirty(true);
      try {
        const bundle = await invoke<DocumentBundle>("paginate_document", {
          doc: nextDoc,
        });
        if (seq !== paginationSeqRef.current) return;
        setDoc(bundle.document);
        setLayout(bundle.layout);
      } catch (err) {
        setStatusMessage(`Pagination error: ${String(err)}`);
      }
    },
    [doc]
  );

  // 1-frame (20 ms) coalescing queue for rapid key-repeat bursts (e.g. holding Backspace at 30 chars/sec)
  const pendingDeltaRef = useRef<{
    timer: number | null;
    payload: {
      seq: number;
      nextDoc: DocumentModel;
      blockIndex: number;
      runs: TextRun[];
      elementType: ElementType | null;
      revisionId: number | null;
    } | null;
  }>({ timer: null, payload: null });

  const flushPendingDelta = useCallback(async () => {
    const slot = pendingDeltaRef.current;
    if (slot.timer !== null) {
      window.clearTimeout(slot.timer);
      slot.timer = null;
    }
    const p = slot.payload;
    if (!p) return;
    slot.payload = null;
    try {
      const delta = await invoke<LayoutDelta>("update_paragraph_delta", {
        blockIndex: p.blockIndex,
        runs: p.runs,
        elementType: p.elementType,
        revisionId: p.revisionId,
      });
      if (p.seq !== paginationSeqRef.current) return;
      setLayout((prevLayout) => applyLayoutDelta(prevLayout, delta));
    } catch {
      // Fallback cleanly to full repagination if Rust cache was uninitialized
      repaginate(p.nextDoc, false, false);
    }
  }, [repaginate]);

  // Ultra-fast bidirectional delta pagination + 200-byte Delta Undo + O(1) incremental word count + 1-frame coalescing:
  // - Sends only ~100B paragraph delta to Rust
  // - Receives only the 1-2 changed pages (`LayoutDelta`, ~3 KB instead of 600 KB!)
  // - Coalesces rapid key-repeat bursts within 20 ms while keeping React typing latency at 0 ms!
  const repaginateParagraphDelta = useCallback(
    async (
      nextDoc: DocumentModel,
      blockIndex: number,
      runs: TextRun[],
      elementType: ElementType | null,
      revisionId: number | null,
      coalesceTyping = true,
      recordUndo = true
    ) => {
      if (doc) {
        const prevBlk = doc.blocks[blockIndex];
        const nextBlk = nextDoc.blocks[blockIndex];
        if (prevBlk?.kind === "Paragraph" && nextBlk?.kind === "Paragraph") {
          const wordDelta =
            countTextWords(paragraphPlainText(nextBlk.data)) -
            countTextWords(paragraphPlainText(prevBlk.data));
          if (wordDelta !== 0) {
            setCurrentWords((w) => Math.max(0, w + wordDelta));
          }
          if (recordUndo) {
            const now = Date.now();
            setUndoStack((prev) => {
              const top = prev[prev.length - 1];
              if (
                coalesceTyping &&
                now - lastUndoPushRef.current <= 650 &&
                top?.kind === "paragraph" &&
                top.blockIndex === blockIndex
              ) {
                const updated = [...prev];
                updated[updated.length - 1] = { ...top, after: nextBlk.data };
                return updated;
              }
              lastUndoPushRef.current = now;
              return pushBoundedUndo(prev, {
                kind: "paragraph",
                blockIndex,
                before: prevBlk.data,
                after: nextBlk.data,
              });
            });
            setRedoStack([]);
          }
        }
      }
      // If a pending coalesced delta exists for a DIFFERENT paragraph, flush it before switching blocks
      const prevPending = pendingDeltaRef.current.payload;
      if (prevPending && prevPending.blockIndex !== blockIndex) {
        await flushPendingDelta();
      }
      const seq = ++paginationSeqRef.current;
      setDoc(nextDoc);
      setDirty(true);

      const payload = { seq, nextDoc, blockIndex, runs, elementType, revisionId };
      if (coalesceTyping) {
        if (pendingDeltaRef.current.timer !== null) {
          window.clearTimeout(pendingDeltaRef.current.timer);
        }
        pendingDeltaRef.current.payload = payload;
        pendingDeltaRef.current.timer = window.setTimeout(() => {
          flushPendingDelta();
        }, 20);
      } else {
        if (pendingDeltaRef.current.timer !== null) {
          window.clearTimeout(pendingDeltaRef.current.timer);
          pendingDeltaRef.current.timer = null;
        }
        pendingDeltaRef.current.payload = payload;
        await flushPendingDelta();
      }
    },
    [doc, flushPendingDelta]
  );

  // Initialize default US Letter screenplay (or open CLI startup `.fdx`/`.fountain`/`.pdf` file!) + persistent user settings
  useEffect(() => {
    invoke<string | null>("get_startup_file")
      .then((startupPath) => {
        if (startupPath) {
          const lower = startupPath.toLowerCase();
          const cmd = lower.endsWith(".pdf")
            ? "import_pdf_file"
            : lower.endsWith(".fountain")
            ? "import_fountain_file"
            : lower.endsWith(".docx")
            ? "import_docx_file"
            : lower.endsWith(".rtf")
            ? "import_rtf_file"
            : "open_fdx";
          return invoke<DocumentBundle>(cmd, { path: startupPath }).then((bundle) => {
            const initialPath = lower.endsWith(".fdx") ? startupPath : null;
            const initialDirty = !lower.endsWith(".fdx");
            const words = countDocWords(bundle.document);
            const tabId = crypto.randomUUID();
            applyBundle(bundle);
            setFilePath(initialPath);
            setDirty(initialDirty);
            setSelectedBlockIndex(0);
            setTabs([
              {
                id: tabId,
                doc: bundle.document,
                layout: bundle.layout,
                filePath: initialPath,
                dirty: initialDirty,
                selectedBlockIndex: 0,
                undoStack: [],
                redoStack: [],
                initialWords: words,
                currentWords: words,
              },
            ]);
            setActiveTabId(tabId);
            setStatusMessage(
              `Opened ${startupPath} (${bundle.layout.total_pages} pages).`
            );
          });
        }
        return invoke<DocumentBundle>("new_document").then((bundle) => {
          const words = countDocWords(bundle.document);
          const tabId = crypto.randomUUID();
          applyBundle(bundle);
          setSelectedBlockIndex(0);
          setTabs([
            {
              id: tabId,
              doc: bundle.document,
              layout: bundle.layout,
              filePath: null,
              dirty: false,
              selectedBlockIndex: 0,
              undoStack: [],
              redoStack: [],
              initialWords: words,
              currentWords: words,
            },
          ]);
          setActiveTabId(tabId);
        });
      })
      .catch((err) => setStatusMessage(`Init error: ${String(err)}`));

    invoke<string[]>("list_recent_files")
      .then(setRecentFiles)
      .catch(() => {});

    invoke<UserSettings>("load_user_settings")
      .then((s) => {
        if (s.paper_theme === "white" || s.paper_theme === "warm" || s.paper_theme === "night") {
          setPaperTheme(s.paper_theme);
        }
        if (typeof s.zoom === "number" && s.zoom >= 0.6 && s.zoom <= 1.6) {
          setZoom(s.zoom);
        }
        setTypewriterMode(!!s.typewriter_mode);
        if (s.language === "it" || s.language === "en") {
          setLanguage(s.language);
        }
        if (typeof s.default_watermark === "string") {
          setDefaultWatermark(s.default_watermark);
        }
        if (typeof s.spellcheck_enabled === "boolean") {
          setSpellcheckEnabled(s.spellcheck_enabled);
        }
        if (typeof s.spellcheck_language === "string" && s.spellcheck_language.trim()) {
          setSpellcheckLanguage(s.spellcheck_language);
        }
        if (Array.isArray(s.custom_dictionary)) {
          setCustomDictionary(s.custom_dictionary);
        }
        if (s.ui_theme === "dark" || s.ui_theme === "light") {
          setUiTheme(s.ui_theme);
        }
        settingsLoadedRef.current = true;
      })
      .catch(() => {
        settingsLoadedRef.current = true;
      });
  }, [applyBundle]);

  // Apply Dark / Light UI theme cleanly to document root
  useEffect(() => {
    document.documentElement.dataset.theme = uiTheme;
  }, [uiTheme]);

  // Uniform Escape-to-close across all modals
  useEffect(() => {
    const anyModalOpen =
      !!pendingUnsavedAction ||
      showCommandPalette ||
      !!diffState ||
      showPdfModal ||
      showTitleModal ||
      showLayoutModal ||
      showElementSettingsModal ||
      showHeaderFooterModal ||
      showSpellcheckModal ||
      showRevisionModal ||
      showTemplateModal ||
      showSmartTypeModal ||
      showCalibration ||
      showBackupsModal ||
      !!reports;
    if (!anyModalOpen) return;
    const onEsc = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      if (pendingUnsavedAction) setPendingUnsavedAction(null);
      else if (showCommandPalette) setShowCommandPalette(false);
      else if (diffState) setDiffState(null);
      else if (showPdfModal) setShowPdfModal(false);
      else if (showTitleModal) setShowTitleModal(false);
      else if (showLayoutModal) setShowLayoutModal(false);
      else if (showElementSettingsModal) setShowElementSettingsModal(false);
      else if (showHeaderFooterModal) setShowHeaderFooterModal(false);
      else if (showSpellcheckModal) setShowSpellcheckModal(false);
      else if (showRevisionModal) setShowRevisionModal(false);
      else if (showTemplateModal) setShowTemplateModal(false);
      else if (showSmartTypeModal) setShowSmartTypeModal(false);
      else if (showCalibration) setShowCalibration(false);
      else if (showBackupsModal) setShowBackupsModal(false);
      else if (reports) setReports(null);
    };
    window.addEventListener("keydown", onEsc);
    return () => window.removeEventListener("keydown", onEsc);
  }, [
    pendingUnsavedAction,
    showCommandPalette,
    diffState,
    showPdfModal,
    showTitleModal,
    showLayoutModal,
    showElementSettingsModal,
    showHeaderFooterModal,
    showSpellcheckModal,
    showRevisionModal,
    showTemplateModal,
    showSmartTypeModal,
    showCalibration,
    showBackupsModal,
    reports,
  ]);

  // Close open top Studio dropdown menu on outside click or Escape
  useEffect(() => {
    if (!openMenu) return;
    const onClick = () => setOpenMenu(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpenMenu(null);
    };
    window.addEventListener("click", onClick);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("click", onClick);
      window.removeEventListener("keydown", onKey);
    };
  }, [openMenu]);

  // Persist user settings automatically on change
  useEffect(() => {
    if (!settingsLoadedRef.current) return;
    const settings: UserSettings = {
      paper_theme: paperTheme,
      zoom,
      typewriter_mode: typewriterMode,
      language,
      default_watermark: defaultWatermark,
      spellcheck_enabled: spellcheckEnabled,
      spellcheck_language: spellcheckLanguage,
      custom_dictionary: customDictionary,
      ui_theme: uiTheme,
    };
    invoke("save_user_settings", { settings }).catch(() => {});
  }, [
    paperTheme,
    zoom,
    typewriterMode,
    language,
    defaultWatermark,
    spellcheckEnabled,
    spellcheckLanguage,
    customDictionary,
    uiTheme,
  ]);

  // Sync dirty flag across ALL open tabs to Rust for native CloseRequested protection
  const anyTabDirty = dirty || tabs.some((t) => t.id !== activeTabId && t.dirty);
  useEffect(() => {
    invoke("set_dirty_state", { dirty: anyTabDirty }).catch(() => {});
  }, [anyTabDirty]);

  // Listen for native Tauri window close requests when unsaved changes exist
  const languageRef = useRef(language);
  languageRef.current = language;
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen("app-close-requested", () => {
      setPendingUnsavedAction({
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

  // Crash-safe Autosave every 30s when there are unsaved changes
  const docRef = useRef(doc);
  docRef.current = doc;
  const dirtyRef = useRef(dirty);
  dirtyRef.current = dirty;
  const filePathRef = useRef(filePath);
  filePathRef.current = filePath;
  const flushPendingDeltaRef = useRef(flushPendingDelta);
  flushPendingDeltaRef.current = flushPendingDelta;

  useEffect(() => {
    const timer = window.setInterval(() => {
      if (!dirtyRef.current || !docRef.current) return;
      // Zero-IPC autosave: flush any pending 20ms typing delta, then read directly from Rust RAM cache!
      flushPendingDeltaRef
        .current()
        .then(() =>
          invoke<string>("autosave_backup", {
            doc: null,
            currentPath: filePathRef.current,
          })
        )
        .then(() => {
          const t = new Date().toLocaleTimeString([], {
            hour: "2-digit",
            minute: "2-digit",
          });
          setLastBackupLabel(`Backup ${t}`);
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

  const guardUnsaved = (labelIt: string, labelEn: string, action: () => void | Promise<void>) => {
    if (!dirty) {
      action();
      return;
    }
    setPendingUnsavedAction({
      label: language === "it" ? labelIt : labelEn,
      run: action,
    });
  };

  const handleUndo = useCallback(async () => {
    if (undoStack.length === 0 || !doc) return;
    const entry = undoStack[undoStack.length - 1];
    setUndoStack((s) => s.slice(0, -1));
    if (entry.kind === "paragraph") {
      const blocks = [...doc.blocks];
      blocks[entry.blockIndex] = { kind: "Paragraph", data: entry.before };
      const nextDoc = { ...doc, blocks };
      setRedoStack((s) => pushBoundedUndo(s, entry));
      setSelectedBlockIndex(entry.blockIndex);
      await repaginateParagraphDelta(
        nextDoc,
        entry.blockIndex,
        entry.before.runs,
        entry.before.element_type,
        entry.before.revision_id,
        false,
        false
      );
    } else if (entry.kind === "meta") {
      const m = entry.before;
      setRedoStack((s) => pushBoundedUndo(s, entry));
      setDoc({ ...doc, ...m });
      setDirty(true);
      invoke("update_doc_meta", {
        beats: m.beats,
        beatConnections: m.beat_connections,
        beatBoardTemplate: m.beat_board_template,
        characterHighlights: null,
        outlineGroups: m.outline_groups,
        bookmarks: m.bookmarks,
        tags: m.tags,
      }).catch(() => {});
    } else {
      setRedoStack((s) => pushBoundedUndo(s, { kind: "snapshot", doc }));
      const bundle = await invoke<DocumentBundle>("paginate_document", { doc: entry.doc });
      applyBundle(bundle);
      setDirty(true);
    }
    setStatusMessage("Undid last edit.");
  }, [undoStack, doc, repaginateParagraphDelta, applyBundle]);

  const handleRedo = useCallback(async () => {
    if (redoStack.length === 0 || !doc) return;
    const entry = redoStack[redoStack.length - 1];
    setRedoStack((s) => s.slice(0, -1));
    if (entry.kind === "paragraph") {
      const blocks = [...doc.blocks];
      blocks[entry.blockIndex] = { kind: "Paragraph", data: entry.after };
      const nextDoc = { ...doc, blocks };
      setUndoStack((s) => pushBoundedUndo(s, entry));
      setSelectedBlockIndex(entry.blockIndex);
      await repaginateParagraphDelta(
        nextDoc,
        entry.blockIndex,
        entry.after.runs,
        entry.after.element_type,
        entry.after.revision_id,
        false,
        false
      );
    } else if (entry.kind === "meta") {
      const m = entry.after;
      setUndoStack((s) => pushBoundedUndo(s, entry));
      setDoc({ ...doc, ...m });
      setDirty(true);
      invoke("update_doc_meta", {
        beats: m.beats,
        beatConnections: m.beat_connections,
        beatBoardTemplate: m.beat_board_template,
        characterHighlights: null,
        outlineGroups: m.outline_groups,
        bookmarks: m.bookmarks,
        tags: m.tags,
      }).catch(() => {});
    } else {
      setUndoStack((s) => pushBoundedUndo(s, { kind: "snapshot", doc }));
      const bundle = await invoke<DocumentBundle>("paginate_document", { doc: entry.doc });
      applyBundle(bundle);
      setDirty(true);
    }
    setStatusMessage("Redid edit.");
  }, [redoStack, doc, repaginateParagraphDelta, applyBundle]);

  const snapshotCurrentIntoTabs = useCallback(
    (sourceTabs: ScriptTab[]): ScriptTab[] => {
      if (!doc || !layout || !activeTabId) return sourceTabs;
      const exists = sourceTabs.some((t) => t.id === activeTabId);
      const currentEntry: ScriptTab = {
        id: activeTabId,
        doc,
        layout,
        filePath,
        dirty,
        selectedBlockIndex,
        undoStack,
        redoStack,
        initialWords: initialWordsRef.current ?? currentWords,
        currentWords,
      };
      if (!exists) return [...sourceTabs, currentEntry];
      return sourceTabs.map((t) => (t.id === activeTabId ? currentEntry : t));
    },
    [doc, layout, activeTabId, filePath, dirty, selectedBlockIndex, undoStack, redoStack, currentWords]
  );

  const activateTabEntry = useCallback(
    (target: ScriptTab, nextTabs: ScriptTab[]) => {
      if (pendingDeltaRef.current.timer !== null) {
        window.clearTimeout(pendingDeltaRef.current.timer);
        pendingDeltaRef.current.timer = null;
        pendingDeltaRef.current.payload = null;
      }
      paginationSeqRef.current += 1;
      setTabs(nextTabs);
      setActiveTabId(target.id);
      setDoc(target.doc);
      setLayout(target.layout);
      setFilePath(target.filePath);
      setDirty(target.dirty);
      setSelectedBlockIndex(target.selectedBlockIndex);
      setUndoStack(target.undoStack);
      setRedoStack(target.redoStack);
      initialWordsRef.current = target.initialWords;
      setCurrentWords(target.currentWords);
      setDiffState(null);
      const anyDirty = nextTabs.some((t) => t.dirty);
      invoke("restore_cached_doc_cmd", {
        doc: target.doc,
        layout: target.layout,
        anyDirty,
      }).catch(() => {});
    },
    []
  );

  const handleSelectTab = useCallback(
    (targetId: string) => {
      if (targetId === activeTabId) return;
      const updated = snapshotCurrentIntoTabs(tabs);
      const target = updated.find((t) => t.id === targetId);
      if (!target) return;
      activateTabEntry(target, updated);
    },
    [activeTabId, tabs, snapshotCurrentIntoTabs, activateTabEntry]
  );

  const handleNewTab = useCallback(async () => {
    const updated = snapshotCurrentIntoTabs(tabs);
    try {
      const bundle = await invoke<DocumentBundle>("new_document");
      const words = countDocWords(bundle.document);
      const newTab: ScriptTab = {
        id: crypto.randomUUID(),
        doc: bundle.document,
        layout: bundle.layout,
        filePath: null,
        dirty: false,
        selectedBlockIndex: 0,
        undoStack: [],
        redoStack: [],
        initialWords: words,
        currentWords: words,
      };
      activateTabEntry(newTab, [...updated, newTab]);
      setStatusMessage(
        language === "it" ? "Nuova scheda copione creata." : "Created new script tab."
      );
    } catch (err) {
      setStatusMessage(`New tab failed: ${String(err)}`);
    }
  }, [tabs, snapshotCurrentIntoTabs, activateTabEntry, language]);

  const handleOpenInNewTab = useCallback(async () => {
    const picked = await open({
      multiple: false,
      filters: [
        {
          name: "Screenplay Files (.fdx, .fountain, .pdf, .docx, .rtf)",
          extensions: ["fdx", "fountain", "pdf", "docx", "rtf"],
        },
      ],
    });
    if (!picked || typeof picked !== "string") return;

    const updated = snapshotCurrentIntoTabs(tabs);
    // If already open in another tab, jump straight to it!
    const existing = updated.find(
      (t) => t.filePath && t.filePath.toLowerCase() === picked.toLowerCase()
    );
    if (existing) {
      activateTabEntry(existing, updated);
      return;
    }

    try {
      const lower = picked.toLowerCase();
      const cmd = lower.endsWith(".pdf")
        ? "import_pdf_file"
        : lower.endsWith(".fountain")
        ? "import_fountain_file"
        : lower.endsWith(".docx")
        ? "import_docx_file"
        : lower.endsWith(".rtf")
        ? "import_rtf_file"
        : "open_fdx";
      const bundle = await invoke<DocumentBundle>(cmd, { path: picked });
      const words = countDocWords(bundle.document);
      const isFdx = lower.endsWith(".fdx");
      const newTab: ScriptTab = {
        id: crypto.randomUUID(),
        doc: bundle.document,
        layout: bundle.layout,
        filePath: isFdx ? picked : null,
        dirty: !isFdx,
        selectedBlockIndex: 0,
        undoStack: [],
        redoStack: [],
        initialWords: words,
        currentWords: words,
      };
      activateTabEntry(newTab, [...updated, newTab]);
      setStatusMessage(`Opened in new tab: ${picked} (${bundle.layout.total_pages} pages).`);
      invoke<string[]>("list_recent_files").then(setRecentFiles).catch(() => {});
    } catch (err) {
      setStatusMessage(`Open in new tab failed: ${String(err)}`);
    }
  }, [tabs, snapshotCurrentIntoTabs, activateTabEntry]);

  const performCloseTab = useCallback(
    (tabId: string, baseTabs: ScriptTab[]) => {
      if (baseTabs.length <= 1) return;
      const idx = baseTabs.findIndex((t) => t.id === tabId);
      if (idx === -1) return;
      const remaining = baseTabs.filter((t) => t.id !== tabId);
      if (tabId === activeTabId) {
        const nextActive = remaining[Math.max(0, idx - 1)] ?? remaining[0];
        activateTabEntry(nextActive, remaining);
      } else {
        setTabs(remaining);
      }
    },
    [activeTabId, activateTabEntry]
  );

  const handleCloseTab = useCallback(
    (tabId: string) => {
      const updated = snapshotCurrentIntoTabs(tabs);
      if (updated.length <= 1) return;
      const target = updated.find((t) => t.id === tabId);
      if (!target) return;
      if (target.dirty) {
        if (tabId !== activeTabId) {
          activateTabEntry(target, updated);
        }
        setPendingUnsavedAction({
          label: language === "it" ? "chiudere questa scheda" : "closing this tab",
          run: () => {
            setTabs((cur) => {
              const idx = cur.findIndex((t) => t.id === tabId);
              if (cur.length <= 1 || idx === -1) return cur;
              const remaining = cur.filter((t) => t.id !== tabId);
              const nextActive = remaining[Math.max(0, idx - 1)] ?? remaining[0];
              if (nextActive) {
                // Schedule restore cleanly after state update
                setTimeout(() => activateTabEntry(nextActive, remaining), 0);
              }
              return remaining;
            });
          },
        });
        return;
      }
      performCloseTab(tabId, updated);
    },
    [tabs, activeTabId, snapshotCurrentIntoTabs, activateTabEntry, performCloseTab, language]
  );

  const handleNew = () => {
    setShowTemplateModal(true);
  };

  const handleNewFromTemplate = (templateId: string) => {
    guardUnsaved("creare un nuovo copione", "creating a new script", async () => {
      const bundle = await invoke<DocumentBundle>("new_document_from_template", { templateId });
      applyBundle(bundle);
      initialWordsRef.current = countDocWords(bundle.document);
      setUndoStack([]);
      setRedoStack([]);
      setFilePath(null);
      setDirty(false);
      setSelectedBlockIndex(0);
      setStatusMessage(`Created new screenplay from template "${templateId}".`);
    });
  };

  const openFromPath = async (picked: string) => {
    try {
      const lower = picked.toLowerCase();
      const cmd = lower.endsWith(".pdf")
        ? "import_pdf_file"
        : lower.endsWith(".fountain")
        ? "import_fountain_file"
        : lower.endsWith(".docx")
        ? "import_docx_file"
        : lower.endsWith(".rtf")
        ? "import_rtf_file"
        : "open_fdx";
      const bundle = await invoke<DocumentBundle>(cmd, { path: picked });
      applyBundle(bundle);
      initialWordsRef.current = countDocWords(bundle.document);
      setUndoStack([]);
      setRedoStack([]);
      setFilePath(lower.endsWith(".fdx") ? picked : null);
      setDirty(!lower.endsWith(".fdx"));
      setSelectedBlockIndex(0);
      setStatusMessage(
        `${lower.endsWith(".fdx") ? "Opened" : "Imported"} ${picked} (${
          bundle.layout.total_pages
        } pages).`
      );
      invoke<string[]>("list_recent_files").then(setRecentFiles).catch(() => {});
    } catch (err) {
      setStatusMessage(`Open failed: ${String(err)}`);
    }
  };

  const handleOpenFdx = () => {
    guardUnsaved("aprire un altro file", "opening another file", async () => {
      const picked = await open({
        multiple: false,
        filters: [
          {
            name: "Screenplay Files (.fdx, .fountain, .pdf, .docx, .rtf)",
            extensions: ["fdx", "fountain", "pdf", "docx", "rtf"],
          },
          { name: "Screenplay (.fdx)", extensions: ["fdx"] },
          { name: "Word Document (.docx)", extensions: ["docx"] },
          { name: "Rich Text (.rtf)", extensions: ["rtf"] },
          { name: "Screenplay PDF (.pdf)", extensions: ["pdf"] },
          { name: "Fountain (.fountain)", extensions: ["fountain"] },
        ],
      });
      if (!picked || typeof picked !== "string") return;
      await openFromPath(picked);
    });
  };

  const handleSaveFdx = useCallback(
    async (forceSaveAs = false): Promise<boolean> => {
      if (!doc) return false;
      let target = forceSaveAs ? null : filePath;
      if (!target) {
        const picked = await save({
          defaultPath: `${doc.title_page.title || "screenplay"}.fdx`,
          filters: [{ name: "Screenplay (.fdx)", extensions: ["fdx"] }],
        });
        if (!picked) return false;
        target = picked;
      }
      try {
        await flushPendingDelta();
        await invoke("save_fdx", { path: target, doc: null });
        setFilePath(target);
        setDirty(false);
        setStatusMessage(`Saved lossless .fdx to ${target}`);
        invoke<string[]>("list_recent_files").then(setRecentFiles).catch(() => {});
        return true;
      } catch (err) {
        setStatusMessage(`Save failed: ${String(err)}`);
        return false;
      }
    },
    [doc, filePath]
  );

  const handleExportPdfWithOptions = useCallback(
    async (options: PdfExportOptions) => {
      if (!doc) return;
      if (options.watermark_text !== null) {
        setDefaultWatermark(options.watermark_text);
      }
      const picked = await save({
        defaultPath: `${doc.title_page.title || "screenplay"}.pdf`,
        filters: [{ name: "Cinema PDF (.pdf)", extensions: ["pdf"] }],
      });
      if (!picked) return;
      try {
        await flushPendingDelta();
        const bytes = await invoke<number>("export_pdf_with_options_file", {
          path: picked,
          doc: null,
          options,
        });
        setStatusMessage(
          `Exported deterministic Rust PDF (${(bytes / 1024).toFixed(1)} KB${
            options.watermark_text ? " · Watermarked" : ""
          }${options.revised_pages_only ? " · Revised Pages Only" : ""}) to ${picked}`
        );
      } catch (err) {
        setStatusMessage(`PDF export failed: ${String(err)}`);
      }
    },
    [doc]
  );

  const handleExportPdf = useCallback(() => {
    setShowPdfModal(true);
  }, []);

  const handlePrint = useCallback(() => {
    window.print();
  }, []);

  const handleExportFountain = async () => {
    if (!doc) return;
    const picked = await save({
      defaultPath: `${doc.title_page.title || "screenplay"}.fountain`,
      filters: [{ name: "Fountain (.fountain)", extensions: ["fountain"] }],
    });
    if (!picked) return;
    try {
      await flushPendingDelta();
      await invoke("export_fountain_file", { path: picked, doc: null });
      setStatusMessage(`Exported Fountain to ${picked}`);
    } catch (err) {
      setStatusMessage(`Fountain export failed: ${String(err)}`);
    }
  };

  // Search matches across document blocks
  const searchMatches = useMemo(() => {
    if (!doc || !searchQuery.trim()) return [];
    const q = caseSensitive ? searchQuery : searchQuery.toLowerCase();
    const hits: number[] = [];
    doc.blocks.forEach((blk, idx) => {
      if (blk.kind === "Paragraph") {
        const txt = paragraphPlainText(blk.data);
        const cmp = caseSensitive ? txt : txt.toLowerCase();
        if (cmp.includes(q)) hits.push(idx);
      }
    });
    return hits;
  }, [doc, searchQuery, caseSensitive]);

  const jumpToBlock = useCallback(
    (blockIndex: number, caretPos?: number) => {
      setSelectedBlockIndex(blockIndex);
      if (layout) {
        for (const pg of layout.pages) {
          if (pg.lines.some((l) => l.block_index === blockIndex)) {
            setScrollToPageSignal({ pageLabel: pg.label, nonce: Date.now() });
            break;
          }
        }
      }
      setFocusCaretSignal({ blockIndex, caretPos, nonce: Date.now() });
    },
    [layout]
  );

  const jumpToSearchMatch = (delta: number) => {
    if (searchMatches.length === 0) return;
    const nextIdx =
      (searchMatchIdx + delta + searchMatches.length) % searchMatches.length;
    setSearchMatchIdx(nextIdx);
    jumpToBlock(searchMatches[nextIdx]);
  };

  const handleReplaceAll = async () => {
    if (!doc || !searchQuery.trim()) return;
    setUndoStack((prev) => pushBoundedUndo(prev, { kind: "snapshot", doc }));
    setRedoStack([]);
    const res = await invoke<ReplaceResult>("replace_all_cmd", {
      doc,
      needle: searchQuery,
      replacement: replaceText,
      caseSensitive,
    });
    setDoc(res.bundle.document);
    setLayout(res.bundle.layout);
    if (res.replaced_count > 0) setDirty(true);
    setStatusMessage(`Replaced ${res.replaced_count} occurrence(s) of "${searchQuery}".`);
  };

  // Global keyboard shortcuts (Ctrl+S, Ctrl+E, Ctrl+Z, Ctrl+Y, Ctrl+F, Ctrl+H, F11)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "F11") {
        e.preventDefault();
        setFocusMode((f) => !f);
        return;
      }
      if ((e.ctrlKey || e.metaKey) && !e.altKey) {
        const k = e.key.toLowerCase();
        if (k === "s") {
          e.preventDefault();
          handleSaveFdx(e.shiftKey);
        } else if (k === "e") {
          e.preventDefault();
          handleExportPdf();
        } else if (k === "p") {
          e.preventDefault();
          handlePrint();
        } else if (k === "k") {
          e.preventDefault();
          setShowCommandPalette((v) => !v);
        } else if (k === "z" && !e.shiftKey) {
          e.preventDefault();
          handleUndo();
        } else if (k === "y" || (k === "z" && e.shiftKey)) {
          e.preventDefault();
          handleRedo();
        } else if (k === "f") {
          e.preventDefault();
          setShowFindBar(true);
          setShowReplaceRow(false);
          requestAnimationFrame(() => findInputRef.current?.focus());
        } else if (k === "h") {
          e.preventDefault();
          setShowFindBar(true);
          setShowReplaceRow(true);
          requestAnimationFrame(() => findInputRef.current?.focus());
        } else if (e.key === "0") {
          e.preventDefault();
          setZoom(1.0);
        } else if (k === "t") {
          e.preventDefault();
          handleNewTab();
        } else if (k === "w" && tabs.length > 1) {
          e.preventDefault();
          handleCloseTab(activeTabId);
        } else if (e.key === "Tab" && tabs.length > 1) {
          e.preventDefault();
          const idx = tabs.findIndex((t) => t.id === activeTabId);
          if (idx !== -1) {
            const nextIdx = (idx + (e.shiftKey ? -1 : 1) + tabs.length) % tabs.length;
            handleSelectTab(tabs[nextIdx].id);
          }
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [
    handleSaveFdx,
    handleExportPdf,
    handlePrint,
    handleUndo,
    handleRedo,
    handleNewTab,
    handleCloseTab,
    handleSelectTab,
    tabs,
    activeTabId,
  ]);

  const activeRevId = doc?.revisions.active ? doc.revisions.active_set_id : null;

  const handleUpdateParagraphText = (blockIndex: number, newText: string) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    const newRuns = applyTextEditPreservingStyles(blk.data.runs, newText, activeRevId);
    // Keep alternates[active_alternate] live-synced so direct Ctrl+S never drifts!
    let nextAlternates = blk.data.alternates;
    if (blk.data.alternates && blk.data.alternates.length > 0) {
      const idx = blk.data.active_alternate ?? 0;
      if (idx >= 0 && idx < blk.data.alternates.length) {
        nextAlternates = [...blk.data.alternates];
        nextAlternates[idx] = newText;
      }
    }
    const updatedPara: Paragraph = {
      ...blk.data,
      revision_id: activeRevId ?? blk.data.revision_id,
      runs: newRuns,
      alternates: nextAlternates,
    };
    blocks[blockIndex] = { kind: "Paragraph", data: updatedPara };
    repaginateParagraphDelta(
      { ...doc, blocks },
      blockIndex,
      newRuns,
      null,
      updatedPara.revision_id,
      true
    );
  };

  const handleToggleStyle = (
    blockIndex: number,
    prop: "bold" | "italic" | "underline",
    selStart: number,
    selEnd: number
  ) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    const newRuns = toggleRunStyle(blk.data.runs, prop, selStart, selEnd, activeRevId);
    const revId = activeRevId ?? blk.data.revision_id;
    blocks[blockIndex] = {
      kind: "Paragraph",
      data: {
        ...blk.data,
        revision_id: revId,
        runs: newRuns,
      },
    };
    repaginateParagraphDelta({ ...doc, blocks }, blockIndex, newRuns, null, revId, false);
  };

  const handlePasteBlocks = (blockIndex: number, parsed: ParsedPasteBlock[]) => {
    if (!doc || parsed.length === 0) return;
    const blocks = [...doc.blocks];
    const cur = blocks[blockIndex];
    const isCurrentEmpty =
      cur?.kind === "Paragraph" && paragraphPlainText(cur.data).trim().length === 0;
    const created: ContentBlock[] = parsed.map((p) => ({
      kind: "Paragraph",
      data: makeParagraph(p.element_type, p.text, activeRevId),
    }));
    if (isCurrentEmpty) {
      blocks.splice(blockIndex, 1, ...created);
    } else {
      blocks.splice(blockIndex + 1, 0, ...created);
    }
    const targetIdx = isCurrentEmpty
      ? blockIndex + created.length - 1
      : blockIndex + created.length;
    setSelectedBlockIndex(targetIdx);
    setFocusCaretSignal({ blockIndex: targetIdx, nonce: Date.now() });
    repaginate({ ...doc, blocks }, true, false);
    setStatusMessage(`Pasted ${created.length} screenplay blocks.`);
  };

  const handleDeleteBlockRange = (startIdx: number, endIdx: number) => {
    if (!doc) return;
    const lo = Math.max(0, Math.min(startIdx, endIdx));
    const hi = Math.min(doc.blocks.length - 1, Math.max(startIdx, endIdx));
    const blocks = [...doc.blocks];
    blocks.splice(lo, hi - lo + 1);
    if (blocks.length === 0) {
      blocks.push({ kind: "Paragraph", data: makeParagraph("SceneHeading", "", activeRevId) });
    }
    const nextIdx = Math.min(lo, blocks.length - 1);
    setSelectedBlockIndex(nextIdx);
    repaginate({ ...doc, blocks }, true, false);
    setStatusMessage(`Deleted ${hi - lo + 1} blocks.`);
  };

  const handleMoveBlock = (blockIndex: number, delta: -1 | 1) => {
    if (!doc) return;
    const target = blockIndex + delta;
    if (target < 0 || target >= doc.blocks.length) return;
    const blocks = [...doc.blocks];
    const [moved] = blocks.splice(blockIndex, 1);
    blocks.splice(target, 0, moved);
    setSelectedBlockIndex(target);
    setFocusCaretSignal({ blockIndex: target, nonce: Date.now() });
    repaginate({ ...doc, blocks }, true, false);
  };

  const handleChangeParagraphType = (blockIndex: number, newType: ElementType) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    blocks[blockIndex] = {
      kind: "Paragraph",
      data: { ...blk.data, element_type: newType },
    };
    repaginateParagraphDelta(
      { ...doc, blocks },
      blockIndex,
      blk.data.runs,
      newType,
      blk.data.revision_id,
      false
    );
  };

  const handleInsertParagraphAfter = (
    blockIndex: number,
    elementType: ElementType,
    initialText = ""
  ) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const inserted: ContentBlock = {
      kind: "Paragraph",
      data: makeParagraph(elementType, initialText, activeRevId),
    };
    blocks.splice(blockIndex + 1, 0, inserted);
    setSelectedBlockIndex(blockIndex + 1);
    setFocusCaretSignal({ blockIndex: blockIndex + 1, caretPos: 0, nonce: Date.now() });
    repaginate({ ...doc, blocks }, true, false);
  };

  const handleSplitParagraphAt = (blockIndex: number, splitPos: number) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    const [leftRuns, rightRuns] = splitRunsAt(blk.data.runs, splitPos);
    blocks[blockIndex] = {
      kind: "Paragraph",
      data: { ...blk.data, runs: leftRuns },
    };
    const nextPara: Paragraph = {
      ...makeParagraph(blk.data.element_type, "", activeRevId),
      runs: rightRuns,
    };
    blocks.splice(blockIndex + 1, 0, { kind: "Paragraph", data: nextPara });
    setSelectedBlockIndex(blockIndex + 1);
    setFocusCaretSignal({ blockIndex: blockIndex + 1, caretPos: 0, nonce: Date.now() });
    repaginate({ ...doc, blocks }, true, false);
  };

  const handleMergeWithPrevious = (blockIndex: number) => {
    if (!doc || blockIndex <= 0) return;
    const blocks = [...doc.blocks];
    const prevBlk = blocks[blockIndex - 1];
    const curBlk = blocks[blockIndex];
    if (prevBlk?.kind !== "Paragraph" || curBlk?.kind !== "Paragraph") return;
    const mergePos = paragraphPlainText(prevBlk.data).length;
    blocks[blockIndex - 1] = {
      kind: "Paragraph",
      data: {
        ...prevBlk.data,
        runs: concatRuns(prevBlk.data.runs, curBlk.data.runs),
      },
    };
    blocks.splice(blockIndex, 1);
    setSelectedBlockIndex(blockIndex - 1);
    setFocusCaretSignal({
      blockIndex: blockIndex - 1,
      caretPos: mergePos,
      nonce: Date.now(),
    });
    repaginate({ ...doc, blocks }, true, false);
  };

  const handleDeleteParagraph = (blockIndex: number) => {
    if (!doc || doc.blocks.length <= 1) return;
    const blocks = [...doc.blocks];
    blocks.splice(blockIndex, 1);
    const prevIdx = Math.max(0, blockIndex - 1);
    const prevLen =
      blocks[prevIdx]?.kind === "Paragraph"
        ? paragraphPlainText(blocks[prevIdx].data).length
        : 0;
    setSelectedBlockIndex(prevIdx);
    setFocusCaretSignal({ blockIndex: prevIdx, caretPos: prevLen, nonce: Date.now() });
    repaginate({ ...doc, blocks }, true, false);
  };

  const handleTogglePageBreak = (blockIndex: number) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    blocks[blockIndex] = {
      kind: "Paragraph",
      data: { ...blk.data, starts_new_page: !blk.data.starts_new_page },
    };
    repaginate({ ...doc, blocks }, true, false);
  };

  const handleInsertDualDialogueAfter = (blockIndex: number) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const dual: ContentBlock = {
      kind: "DualDialogue",
      data: {
        id: crypto.randomUUID(),
        left: [
          makeParagraph("Character", "CHARACTER A", activeRevId),
          makeParagraph("Dialogue", "Speaking simultaneously on the left.", activeRevId),
        ],
        right: [
          makeParagraph("Character", "CHARACTER B", activeRevId),
          makeParagraph("Dialogue", "Speaking simultaneously on the right.", activeRevId),
        ],
      },
    };
    blocks.splice(blockIndex + 1, 0, dual);
    setSelectedBlockIndex(blockIndex + 1);
    repaginate({ ...doc, blocks }, true, false);
  };

  const handleUpdateDualDialogue = (
    blockIndex: number,
    side: "left" | "right",
    paraIdx: number,
    newText: string
  ) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "DualDialogue") return;
    const col = [...blk.data[side]];
    const target = col[paraIdx];
    if (!target) return;
    col[paraIdx] = {
      ...target,
      revision_id: activeRevId ?? target.revision_id,
      runs: applyTextEditPreservingStyles(target.runs, newText, activeRevId),
    };
    blocks[blockIndex] = {
      kind: "DualDialogue",
      data: { ...blk.data, [side]: col },
    };
    repaginate({ ...doc, blocks }, true, true);
  };

  const handleAddNote = (blockIndex: number, note: ScriptNote) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    blocks[blockIndex] = {
      kind: "Paragraph",
      data: { ...blk.data, notes: [...blk.data.notes, note] },
    };
    repaginate({ ...doc, blocks }, true, false);
  };

  const handleDeleteNote = (blockIndex: number, noteId: string) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    blocks[blockIndex] = {
      kind: "Paragraph",
      data: { ...blk.data, notes: blk.data.notes.filter((n) => n.id !== noteId) },
    };
    repaginate({ ...doc, blocks }, true, false);
  };

  const handleReorderScene = async (fromOrd: number, toOrd: number) => {
    if (!doc) return;
    setUndoStack((prev) => pushBoundedUndo(prev, { kind: "snapshot", doc }));
    setRedoStack([]);
    const res = await invoke<ReorderResult>("reorder_scene_cmd", {
      doc,
      fromSceneOrd: fromOrd,
      toSceneOrd: toOrd,
    });
    setDoc(res.bundle.document);
    setLayout(res.bundle.layout);
    setDirty(true);
    if (res.new_block_index !== null) {
      setSelectedBlockIndex(res.new_block_index);
    }
    setStatusMessage(`Moved scene #${fromOrd + 1} → #${toOrd + 1}.`);
  };

  const handleToggleOmitScene = async (blockIndex: number) => {
    if (!doc) return;
    setUndoStack((prev) => pushBoundedUndo(prev, { kind: "snapshot", doc }));
    setRedoStack([]);
    const bundle = await invoke<DocumentBundle>("toggle_omit_scene_cmd", {
      doc,
      blockIndex,
    });
    setDoc(bundle.document);
    setLayout(bundle.layout);
    setDirty(true);
  };

  const handleToggleLockPages = async () => {
    if (!doc) return;
    const nextLock = !doc.locked_pages.pages_locked;
    const bundle = await invoke<DocumentBundle>("toggle_lock_pages", {
      doc,
      lock: nextLock,
    });
    setDoc(bundle.document);
    setLayout(bundle.layout);
    setDirty(true);
    setStatusMessage(
      nextLock
        ? "Pages LOCKED — overflows will generate A-Pages (e.g. 42A) without shifting Page 43."
        : "Pages UNLOCKED — dynamic pagination restored."
    );
  };

  const handleLockScenes = async () => {
    if (!doc) return;
    const bundle = await invoke<DocumentBundle>("lock_scene_numbers", { doc });
    setDoc(bundle.document);
    setLayout(bundle.layout);
    setDirty(true);
    setStatusMessage("Scene numbers numbered & locked.");
  };

  const handleToggleRevisionMode = () => {
    if (!doc) return;
    const nextActive = !doc.revisions.active;
    repaginate({
      ...doc,
      revisions: { ...doc.revisions, active: nextActive },
    });
    setStatusMessage(
      nextActive
        ? `Revision Mode ON (${
            doc.revisions.sets.find((s) => s.id === doc.revisions.active_set_id)?.name ??
            "Rev."
          })`
        : "Revision Mode OFF"
    );
  };

  const handleOpenReports = async () => {
    if (!doc) return;
    await flushPendingDelta();
    const rep = await invoke<ProductionReports>("get_reports", { doc: null });
    setReports(rep);
  };

  const handleExportReportCsv = async (
    section: "scenes" | "characters" | "locations" | "revisions"
  ) => {
    if (!doc) return;
    const picked = await save({
      defaultPath: `${doc.title_page.title || "screenplay"}_${section}.csv`,
      filters: [{ name: "CSV Spreadsheet (.csv)", extensions: ["csv"] }],
    });
    if (!picked) return;
    try {
      const bytes = await invoke<number>("export_report_csv", {
        path: picked,
        doc: null,
        section,
      });
      setStatusMessage(`Exported ${section} report CSV (${bytes} bytes) to ${picked}`);
    } catch (err) {
      setStatusMessage(`CSV export failed: ${String(err)}`);
    }
  };

  const handleCompareDraft = async () => {
    if (!doc) return;
    const picked = await open({
      multiple: false,
      filters: [
        { name: "Previous Draft (.fdx, .fountain, .docx)", extensions: ["fdx", "fountain", "docx"] },
      ],
    });
    if (!picked || typeof picked !== "string") return;
    try {
      const report = await invoke<ScriptDiffReport>("compute_script_diff_cmd", {
        doc,
        baselinePath: picked,
      });
      setDiffState({ report, baselinePath: picked });
      setStatusMessage(
        language === "it"
          ? `Diff Visivo: +${report.added_blocks} aggiunti, -${report.deleted_blocks} eliminati, ~${report.modified_blocks} modificati.`
          : `Visual Diff: +${report.added_blocks} added, -${report.deleted_blocks} deleted, ~${report.modified_blocks} modified.`
      );
    } catch (err) {
      setStatusMessage(`Script Compare failed: ${String(err)}`);
    }
  };

  const handleExportDiffPdf = async (changesOnly: boolean) => {
    if (!doc || !diffState) return;
    const picked = await save({
      defaultPath: `${doc.title_page.title || "screenplay"}_diff.pdf`,
      filters: [{ name: "PDF Document (.pdf)", extensions: ["pdf"] }],
    });
    if (!picked) return;
    try {
      await invoke("export_diff_pdf_cmd", {
        doc,
        report: diffState.report,
        path: picked,
        changesOnly,
      });
      setStatusMessage(
        language === "it" ? `Diff PDF esportato in ${picked}` : `Diff PDF exported to ${picked}`
      );
    } catch (err) {
      setStatusMessage(`Diff PDF export failed: ${String(err)}`);
    }
  };

  const handleApplyDiffAsRevisions = async () => {
    if (!doc || !diffState) return;
    try {
      setUndoStack((prev) => pushBoundedUndo(prev, { kind: "snapshot", doc }));
      setRedoStack([]);
      if (diffState.baselinePath.toLowerCase().endsWith(".fdx")) {
        const res = await invoke<CompareResult>("compare_with_fdx", {
          doc,
          baselinePath: diffState.baselinePath,
        });
        applyBundle(res.bundle);
        setDirty(true);
        setDiffState(null);
        setStatusMessage(
          language === "it"
            ? `Revisioni applicate: ${res.changed_paragraphs} paragrafi marcati con * su ${res.revised_pages} pagine.`
            : `Revisions applied: ${res.changed_paragraphs} paragraphs marked with * across ${res.revised_pages} pages.`
        );
      } else {
        // Non-FDX baseline (.fountain / .docx): mark all inserted/modified blocks from the computed diff
        const revId = Math.max(1, doc.revisions.active_set_id);
        const changedSet = new Set<number>();
        for (const e of diffState.report.entries) {
          if ((e.kind === "inserted" || e.kind === "modified") && e.current_block_index !== null) {
            changedSet.add(e.current_block_index);
          }
        }
        const blocks = doc.blocks.map((blk, bi) => {
          if (!changedSet.has(bi) || blk.kind !== "Paragraph") return blk;
          return {
            kind: "Paragraph" as const,
            data: {
              ...blk.data,
              revision_id: revId,
              runs: blk.data.runs.map((r) => ({ ...r, revision_id: revId })),
            },
          };
        });
        repaginate({
          ...doc,
          blocks,
          revisions: { ...doc.revisions, active: true, show_page_colors: true },
        });
        setDiffState(null);
        setStatusMessage(
          language === "it"
            ? `Revisioni applicate: ${changedSet.size} blocchi marcati con *.`
            : `Revisions applied: ${changedSet.size} blocks marked with *.`
        );
      }
    } catch (err) {
      setStatusMessage(`Apply revisions failed: ${String(err)}`);
    }
  };

  const handleExportDocx = async () => {
    if (!doc) return;
    const picked = await save({
      defaultPath: `${doc.title_page.title || "screenplay"}.docx`,
      filters: [{ name: "Microsoft Word (.docx)", extensions: ["docx"] }],
    });
    if (!picked) return;
    try {
      await flushPendingDelta();
      await invoke("export_docx_cmd", { doc: null, path: picked });
      setStatusMessage(
        language === "it"
          ? `Esportato documento Word (.docx) in ${picked}`
          : `Exported Word (.docx) to ${picked}`
      );
    } catch (err) {
      setStatusMessage(`DOCX export failed: ${String(err)}`);
    }
  };

  const pushMetaUndo = (nextDoc: DocumentModel) => {
    if (!doc) return;
    const before = captureDocMeta(doc);
    const after = captureDocMeta(nextDoc);
    setUndoStack((prev) => pushBoundedUndo(prev, { kind: "meta", before, after }));
    setRedoStack([]);
  };

  const handleUpdateBeats = (beats: BeatCard[]) => {
    if (!doc) return;
    const nextDoc = { ...doc, beats };
    pushMetaUndo(nextDoc);
    setDoc(nextDoc);
    setDirty(true);
    invoke("update_doc_meta", {
      beats,
      beatConnections: null,
      beatBoardTemplate: null,
      characterHighlights: null,
      outlineGroups: null,
      bookmarks: null,
      tags: null,
    }).catch(() => {});
  };

  const handleUpdateBeatConnections = (beatConnections: BeatConnection[]) => {
    if (!doc) return;
    const nextDoc = { ...doc, beat_connections: beatConnections };
    pushMetaUndo(nextDoc);
    setDoc(nextDoc);
    setDirty(true);
    invoke("update_doc_meta", {
      beats: null,
      beatConnections,
      beatBoardTemplate: null,
      characterHighlights: null,
      outlineGroups: null,
      bookmarks: null,
      tags: null,
    }).catch(() => {});
  };

  const handleUpdateBeatTemplate = (beatBoardTemplate: BeatBoardTemplate) => {
    if (!doc) return;
    const nextDoc = { ...doc, beat_board_template: beatBoardTemplate };
    pushMetaUndo(nextDoc);
    setDoc(nextDoc);
    setDirty(true);
    invoke("update_doc_meta", {
      beats: null,
      beatConnections: null,
      beatBoardTemplate,
      characterHighlights: null,
      outlineGroups: null,
      bookmarks: null,
      tags: null,
    }).catch(() => {});
  };

  const handleSetCharacterHighlight = (character: string, colorHex: string | null) => {
    if (!doc) return;
    const nextMap = { ...(doc.character_highlights ?? {}) };
    const key = character.toUpperCase();
    if (colorHex) {
      nextMap[key] = colorHex;
    } else {
      delete nextMap[key];
    }
    const nextDoc = { ...doc, character_highlights: nextMap };
    setDoc(nextDoc);
    setDirty(true);
    invoke("update_doc_meta", {
      beats: null,
      beatConnections: null,
      beatBoardTemplate: null,
      characterHighlights: nextMap,
      outlineGroups: null,
      bookmarks: null,
      tags: null,
    }).catch(() => {});
  };

  const handleUpdateOutlineGroups = (outlineGroups: OutlineGroup[]) => {
    if (!doc) return;
    const nextDoc = { ...doc, outline_groups: outlineGroups };
    pushMetaUndo(nextDoc);
    setDoc(nextDoc);
    setDirty(true);
    invoke("update_doc_meta", {
      beats: null,
      beatConnections: null,
      beatBoardTemplate: null,
      characterHighlights: null,
      outlineGroups,
      bookmarks: null,
      tags: null,
    }).catch(() => {});
  };

  const handleUpdateBookmarks = (bookmarks: Bookmark[]) => {
    if (!doc) return;
    const nextDoc = { ...doc, bookmarks };
    pushMetaUndo(nextDoc);
    setDoc(nextDoc);
    setDirty(true);
    invoke("update_doc_meta", {
      beats: null,
      beatConnections: null,
      beatBoardTemplate: null,
      characterHighlights: null,
      outlineGroups: null,
      bookmarks,
      tags: null,
    }).catch(() => {});
  };

  const handleUpdateTags = (tags: ScriptTag[]) => {
    if (!doc) return;
    const nextDoc = { ...doc, tags };
    pushMetaUndo(nextDoc);
    setDoc(nextDoc);
    setDirty(true);
    invoke("update_doc_meta", {
      beats: null,
      beatConnections: null,
      beatBoardTemplate: null,
      characterHighlights: null,
      outlineGroups: null,
      bookmarks: null,
      tags,
    }).catch(() => {});
  };

  const handleSetSceneColor = (blockIndex: number, colorHex: string | null) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    const sp = blk.data.scene_properties ?? {
      number: null,
      title: null,
      length: null,
      page: null,
      omitted: false,
      color: null,
    };
    blocks[blockIndex] = {
      kind: "Paragraph",
      data: { ...blk.data, scene_properties: { ...sp, color: colorHex } },
    };
    setDoc({ ...doc, blocks });
    setDirty(true);
    invoke("set_scene_color_cmd", { blockIndex, color: colorHex }).catch(() => {});
  };

  const handleExportBreakdown = async (format: "csv" | "sex") => {
    if (!doc) return;
    const ext = format === "sex" ? "sex" : "csv";
    const picked = await save({
      defaultPath: `${doc.title_page.title || "screenplay"}_breakdown.${ext}`,
      filters: [
        format === "sex"
          ? { name: "Movie Magic Scheduling (.sex)", extensions: ["sex", "xml"] }
          : { name: "StudioBinder / Excel CSV (.csv)", extensions: ["csv"] },
      ],
    });
    if (!picked) return;
    try {
      const bytes = await invoke<number>("export_breakdown_file", {
        path: picked,
        doc: null,
        format,
      });
      setStatusMessage(`Exported Production Breakdown (${format.toUpperCase()}, ${bytes} bytes) to ${picked}`);
    } catch (err) {
      setStatusMessage(`Breakdown export failed: ${String(err)}`);
    }
  };

  const handleAddAlternate = (blockIndex: number) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    const curText = paragraphPlainText(blk.data);
    const alts =
      blk.data.alternates && blk.data.alternates.length > 0
        ? [...blk.data.alternates]
        : [curText];
    const activeIdx = blk.data.active_alternate ?? 0;
    alts[activeIdx] = curText;
    alts.push(curText);
    const nextIdx = alts.length - 1;
    blocks[blockIndex] = {
      kind: "Paragraph",
      data: { ...blk.data, alternates: alts, active_alternate: nextIdx },
    };
    setDoc({ ...doc, blocks });
    setDirty(true);
    invoke("set_paragraph_alternates_cmd", {
      blockIndex,
      alternates: alts,
      activeAlternate: nextIdx,
    }).catch(() => {});
    setStatusMessage(
      language === "it"
        ? `Creata battuta alternativa #${nextIdx + 1} (modifica liberamente e commuta con ◀ ▶).`
        : `Created alternate take #${nextIdx + 1} (edit freely and switch with ◀ ▶).`
    );
  };

  const handleSwitchAlternate = (blockIndex: number, altIdx: number) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph" || !blk.data.alternates?.length) return;
    const curText = paragraphPlainText(blk.data);
    const alts = [...blk.data.alternates];
    const prevIdx = blk.data.active_alternate ?? 0;
    if (prevIdx >= 0 && prevIdx < alts.length) {
      alts[prevIdx] = curText;
    }
    const targetText = alts[altIdx] ?? curText;
    const nextPara: Paragraph = {
      ...blk.data,
      alternates: alts,
      active_alternate: altIdx,
      runs: applyTextEditPreservingStyles(blk.data.runs, targetText, activeRevId),
    };
    blocks[blockIndex] = { kind: "Paragraph", data: nextPara };
    invoke("set_paragraph_alternates_cmd", {
      blockIndex,
      alternates: nextPara.alternates ?? [],
      activeAlternate: nextPara.active_alternate ?? 0,
    }).catch(() => {});
    repaginateParagraphDelta(
      { ...doc, blocks },
      blockIndex,
      nextPara.runs,
      null,
      nextPara.revision_id,
      false,
      true
    );
  };

  const handleDeleteAlternate = (blockIndex: number) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph" || !blk.data.alternates || blk.data.alternates.length <= 1) {
      return;
    }
    const alts = [...blk.data.alternates];
    const curIdx = blk.data.active_alternate ?? 0;
    alts.splice(curIdx, 1);
    const nextIdx = Math.min(curIdx, alts.length - 1);
    const nextText = alts[nextIdx] ?? "";
    const nextPara: Paragraph = {
      ...blk.data,
      alternates: alts.length <= 1 ? [] : alts,
      active_alternate: 0,
      runs: applyTextEditPreservingStyles(blk.data.runs, nextText, activeRevId),
    };
    blocks[blockIndex] = { kind: "Paragraph", data: nextPara };
    invoke("set_paragraph_alternates_cmd", {
      blockIndex,
      alternates: nextPara.alternates ?? [],
      activeAlternate: nextPara.active_alternate ?? 0,
    }).catch(() => {});
    repaginateParagraphDelta(
      { ...doc, blocks },
      blockIndex,
      nextPara.runs,
      null,
      nextPara.revision_id,
      false,
      true
    );
  };

  const handleTagSelectionForBreakdown = (blockIndex: number, selectedText: string) => {
    setSelectedBlockIndex(blockIndex);
    setPrefillTagText(selectedText);
    setInspectorTab("breakdown");
  };

  const handleAddBookmarkAtBlock = (blockIndex: number) => {
    if (!doc) return;
    const blk = doc.blocks[blockIndex];
    const label =
      blk?.kind === "Paragraph"
        ? paragraphPlainText(blk.data).slice(0, 32) || `Block #${blockIndex + 1}`
        : `Block #${blockIndex + 1}`;
    const next: Bookmark = {
      id: crypto.randomUUID(),
      label,
      block_index: blockIndex,
      paragraph_id: blockIdAt(doc, blockIndex),
      color: "#E8B94F",
    };
    handleUpdateBookmarks([...(doc.bookmarks ?? []), next]);
    setStatusMessage(
      language === "it" ? `Segnalibro "${label}" salvato.` : `Bookmarked "${label}".`
    );
  };

  const handleMergeDualDialogue = async (blockIndex: number) => {
    if (!doc) return;
    setUndoStack((prev) => pushBoundedUndo(prev, { kind: "snapshot", doc }));
    setRedoStack([]);
    const res = await invoke<ReorderResult>("merge_dual_dialogue_cmd", { doc, blockIndex });
    if (res.new_block_index !== null) {
      applyBundle(res.bundle);
      setSelectedBlockIndex(res.new_block_index);
      setDirty(true);
      setStatusMessage("Merged two adjacent dialogue blocks into Dual Dialogue.");
    } else {
      setStatusMessage("Place cursor on a dialogue block followed immediately by another speaker.");
    }
  };

  const handleSplitDualDialogue = async (blockIndex: number) => {
    if (!doc) return;
    setUndoStack((prev) => pushBoundedUndo(prev, { kind: "snapshot", doc }));
    setRedoStack([]);
    const res = await invoke<ReorderResult>("split_dual_dialogue_cmd", { doc, blockIndex });
    if (res.new_block_index !== null) {
      applyBundle(res.bundle);
      setSelectedBlockIndex(res.new_block_index);
      setDirty(true);
      setStatusMessage("Split Dual Dialogue back into sequential dialogue.");
    }
  };

  const handleRenameCharacter = async (
    oldName: string,
    newName: string,
    alsoInBody: boolean
  ) => {
    if (!doc) return;
    setUndoStack((prev) => pushBoundedUndo(prev, { kind: "snapshot", doc }));
    setRedoStack([]);
    const res = await invoke<ReplaceResult>("rename_character_cmd", {
      doc,
      oldName,
      newName,
      alsoInBody,
    });
    applyBundle(res.bundle);
    if (res.replaced_count > 0) setDirty(true);
    setStatusMessage(
      `SmartType: renamed "${oldName}" -> "${newName.toUpperCase()}" (${res.replaced_count} updates).`
    );
  };

  const handleRenameLocation = async (oldLoc: string, newLoc: string) => {
    if (!doc) return;
    setUndoStack((prev) => pushBoundedUndo(prev, { kind: "snapshot", doc }));
    setRedoStack([]);
    const res = await invoke<ReplaceResult>("rename_location_cmd", {
      doc,
      oldLoc,
      newLoc,
    });
    applyBundle(res.bundle);
    if (res.replaced_count > 0) setDirty(true);
    setStatusMessage(
      `SmartType: renamed location "${oldLoc}" -> "${newLoc.toUpperCase()}" (${res.replaced_count} scenes).`
    );
  };

  const handleDeleteTextRange = async (
    startBlock: number,
    startOffset: number,
    endBlock: number,
    endOffset: number
  ) => {
    if (!doc) return;
    setUndoStack((prev) => pushBoundedUndo(prev, { kind: "snapshot", doc }));
    setRedoStack([]);
    const res = await invoke<ReorderResult>("delete_text_range_cmd", {
      doc,
      startBlock,
      startOffset,
      endBlock,
      endOffset,
    });
    applyBundle(res.bundle);
    setDirty(true);
    if (res.new_block_index !== null) {
      setSelectedBlockIndex(res.new_block_index);
      setFocusCaretSignal({
        blockIndex: res.new_block_index,
        caretPos: startOffset,
        nonce: Date.now(),
      });
    }
  };

  const handleAddCustomDictionaryWord = async (word: string) => {
    try {
      const next = await invoke<string[]>("add_custom_dictionary_word_cmd", { word });
      setCustomDictionary(next);
      setStatusMessage(
        language === "it"
          ? `Aggiunta "${word}" al dizionario personalizzato.`
          : `Added "${word}" to custom dictionary.`
      );
    } catch {
      /* ignore */
    }
  };

  const handleRemoveCustomDictionaryWord = async (word: string) => {
    try {
      const next = await invoke<string[]>("remove_custom_dictionary_word_cmd", { word });
      setCustomDictionary(next);
    } catch {
      /* ignore */
    }
  };

  const handleReplaceSpellIssue = (
    blockIndex: number,
    start: number,
    length: number,
    replacement: string
  ) => {
    if (!doc) return;
    const blk = doc.blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    const cur = paragraphPlainText(blk.data);
    const next = cur.slice(0, start) + replacement + cur.slice(start + length);
    handleUpdateParagraphText(blockIndex, next);
  };

  const handleClearRevisions = async () => {
    if (!doc) return;
    setUndoStack((prev) => pushBoundedUndo(prev, { kind: "snapshot", doc }));
    setRedoStack([]);
    const bundle = await invoke<DocumentBundle>("clear_revisions_cmd", { doc });
    applyBundle(bundle);
    setDirty(true);
    setStatusMessage("Cleared all revision marks.");
  };

  const handleOpenBackups = async () => {
    const [rec, bks] = await Promise.all([
      invoke<string[]>("list_recent_files").catch(() => []),
      invoke<BackupEntry[]>("list_backups").catch(() => []),
    ]);
    setRecentFiles(rec);
    setBackups(bks);
    setShowBackupsModal(true);
  };

  const handleGenerateCalibration = async () => {
    const picked = await save({
      defaultPath: "pagination_test_suite.fdx",
      filters: [{ name: "Screenplay (.fdx)", extensions: ["fdx"] }],
    });
    if (!picked) return;
    try {
      const bundle = await invoke<DocumentBundle>("generate_calibration_fdx", {
        path: picked,
      });
      applyBundle(bundle);
      setFilePath(picked);
      setDirty(false);
      setSelectedBlockIndex(0);
      setStatusMessage(
        `Generated pagination test script (${bundle.layout.total_pages} pages) at ${picked}`
      );
    } catch (err) {
      setStatusMessage(`Calibration generation failed: ${String(err)}`);
    }
  };

  const handleComparePdf = async () => {
    if (!doc) return;
    const picked = await open({
      multiple: false,
      filters: [{ name: "Reference Screenplay PDF", extensions: ["pdf"] }],
    });
    if (!picked || typeof picked !== "string") return;
    try {
      const rep = await invoke<CalibrationReport>("compare_with_fd_pdf", {
        doc,
        pdfPath: picked,
      });
      setCalibrationReport(rep);
      setStatusMessage(
        `PDF Pagination Parity: ${rep.parity_percentage}% (${rep.exact_match_pages}/${Math.max(
          rep.screenplay_pages,
          rep.reference_pages
        )} pages)`
      );
    } catch (err) {
      setStatusMessage(`PDF comparison failed: ${String(err)}`);
    }
  };

  const handleSelectScene = (sc: SceneLayoutSummary) => {
    setViewMode("script");
    setSelectedBlockIndex(sc.block_index);
    setScrollToPageSignal({ pageLabel: sc.start_page, nonce: Date.now() });
    setFocusCaretSignal({ blockIndex: sc.block_index, caretPos: 0, nonce: Date.now() });
  };

  const cyclePaperTheme = () => {
    setPaperTheme((t) => (t === "white" ? "warm" : t === "warm" ? "night" : "white"));
  };

  const allSpeakingCharacters = useMemo(() => {
    if (!doc || !showPdfModal) return [];
    const s = new Set<string>();
    for (const blk of doc.blocks) {
      if (blk.kind === "Paragraph" && blk.data.element_type === "Character") {
        const base = paragraphPlainText(blk.data).split("(")[0].trim().toUpperCase();
        if (base) s.add(base);
      } else if (blk.kind === "DualDialogue") {
        for (const p of [...blk.data.left, ...blk.data.right]) {
          if (p.element_type === "Character") {
            const base = paragraphPlainText(p).split("(")[0].trim().toUpperCase();
            if (base) s.add(base);
          }
        }
      }
    }
    return Array.from(s).sort();
  }, [doc, showPdfModal]);

  if (!doc || !layout) {
    return (
      <div className="app-shell" style={{ alignItems: "center", justifyContent: "center" }}>
        Loading Screenplay Rust Engine...
      </div>
    );
  }

  const sessionDelta = currentWords - (initialWordsRef.current ?? currentWords);
  const revisedPageCount = layout.pages.filter((p) => p.has_revisions).length;
  const revisionPageCounts: Record<number, number> = {};
  for (const pg of layout.pages) {
    for (const rid of pg.revision_ids ?? []) {
      revisionPageCounts[rid] = (revisionPageCounts[rid] ?? 0) + 1;
    }
  }

  const paletteCommands: PaletteCommand[] = [
    { id: "new", label: t(language, "newScript") + " (Templates)", run: handleNew },
    {
      id: "newtab",
      label: language === "it" ? "Nuova Scheda Copione" : "New Script Tab",
      shortcut: "Ctrl+T",
      run: handleNewTab,
    },
    {
      id: "opennewtab",
      label: language === "it" ? "Apri Copione in Nuova Scheda..." : "Open Screenplay in New Tab...",
      run: handleOpenInNewTab,
    },
    { id: "open", label: t(language, "open") + " (.fdx / .docx / .rtf / .pdf / .fountain)", run: handleOpenFdx },
    { id: "save", label: t(language, "save"), shortcut: "Ctrl+S", run: () => handleSaveFdx(false) },
    { id: "saveas", label: t(language, "saveAs"), shortcut: "Ctrl+Shift+S", run: () => handleSaveFdx(true) },
    { id: "pdf", label: t(language, "exportPdf"), shortcut: "Ctrl+E", run: handleExportPdf },
    {
      id: "docx",
      label: language === "it" ? "Esporta Word (.docx)" : "Export Word (.docx)",
      run: handleExportDocx,
    },
    { id: "print", label: t(language, "print"), shortcut: "Ctrl+P", run: handlePrint },
    {
      id: "compare",
      label:
        language === "it"
          ? "Diff Visivo tra Bozze (Track Changes)"
          : "Visual Script Diff (Track Changes)",
      run: handleCompareDraft,
    },
    { id: "revmanager", label: language === "it" ? "Gestione Revision Set & Colori" : "Revision Set Manager", run: () => setShowRevisionModal(true) },
    { id: "clearrev", label: t(language, "clearRevs"), run: handleClearRevisions },
    { id: "breakdown", label: language === "it" ? "Tagging & Spoglio di Produzione" : "Tagging & Script Breakdown", run: () => setInspectorTab("breakdown") },
    { id: "bdcsv", label: "Export Breakdown CSV (StudioBinder)", run: () => handleExportBreakdown("csv") },
    { id: "bdsex", label: "Export Breakdown .sex (Movie Magic)", run: () => handleExportBreakdown("sex") },
    {
      id: "split",
      label: language === "it" ? "Vista Divisa (Split View)" : "Toggle Split View",
      run: () =>
        setSplitMode((m) =>
          m === "none" ? "script" : m === "script" ? "beats" : m === "beats" ? "cards" : "none"
        ),
    },
    { id: "title", label: t(language, "titlePage"), run: () => setShowTitleModal(true) },
    { id: "layout", label: t(language, "pageLayout"), run: () => setShowLayoutModal(true) },
    {
      id: "elements",
      label:
        language === "it"
          ? "Formato → Elementi (Margini & Stili)"
          : "Format → Elements (Margins & Styles)",
      run: () => setShowElementSettingsModal(true),
    },
    {
      id: "hf",
      label: language === "it" ? "Header & Footer dinamici" : "Dynamic Header & Footer Editor",
      run: () => setShowHeaderFooterModal(true),
    },
    {
      id: "spell",
      label:
        language === "it"
          ? "Controllo Ortografico & Dizionario"
          : "Spellcheck & Custom Dictionary",
      run: () => setShowSpellcheckModal(true),
    },
    { id: "reports", label: t(language, "reports"), run: handleOpenReports },
    { id: "smarttype", label: "SmartType Manager (Cast / Locations)", run: () => setShowSmartTypeModal(true) },
    { id: "calib", label: t(language, "calibration"), run: () => setShowCalibration(true) },
    { id: "backups", label: t(language, "backups"), run: handleOpenBackups },
    { id: "cards", label: `${t(language, "scriptView")} / ${t(language, "cardsView")}`, run: () => setViewMode((v) => (v === "script" ? "cards" : "script")) },
    { id: "focus", label: t(language, "focus"), shortcut: "F11", run: () => setFocusMode((f) => !f) },
    { id: "typewriter", label: t(language, "typewriter"), run: () => setTypewriterMode((v) => !v) },
    {
      id: "uitheme",
      label:
        uiTheme === "dark"
          ? language === "it"
            ? "Tema Chiaro (Light Mode)"
            : "Switch to Light Mode"
          : language === "it"
          ? "Tema Scuro (Dark Mode)"
          : "Switch to Dark Mode",
      run: () => setUiTheme((u) => (u === "dark" ? "light" : "dark")),
    },
    { id: "theme", label: `Paper Theme (${paperTheme})`, run: cyclePaperTheme },
    { id: "lang", label: `Language: ${language.toUpperCase()} -> ${language === "it" ? "EN" : "IT"}`, run: () => setLanguage((l) => (l === "it" ? "en" : "it")) },
  ];

  return (
    <div className={`app-shell ${focusMode ? "focus-mode" : ""}`} data-theme={uiTheme}>
      {focusMode && (
        <button
          className="exit-focus-pill"
          onClick={() => setFocusMode(false)}
          title="Exit Focus Mode (F11)"
        >
          <Minimize2 size={13} /> {t(language, "exitFocus")}
        </button>
      )}

      {/* Clean Cinema Studio Header */}
      {!focusMode && (
        <StudioHeader
          doc={doc}
          language={language}
          uiTheme={uiTheme}
          dirty={dirty}
          showNavigator={showNavigator}
          openMenu={openMenu}
          viewMode={viewMode}
          splitMode={splitMode}
          showFindBar={showFindBar}
          canUndo={undoStack.length > 0}
          canRedo={redoStack.length > 0}
          onToggleNavigator={() => setShowNavigator((v) => !v)}
          onSetOpenMenu={setOpenMenu}
          onSetViewMode={setViewMode}
          onCycleSplitMode={() => {
            setViewMode("script");
            setSplitMode((m) =>
              m === "none" ? "script" : m === "script" ? "beats" : m === "beats" ? "cards" : "none"
            );
          }}
          onSelectActiveRevisionSet={(setId) =>
            repaginate({
              ...doc,
              revisions: {
                ...doc.revisions,
                active_set_id: setId,
              },
            })
          }
          onToggleFindBar={() => {
            setShowFindBar((v) => !v);
            requestAnimationFrame(() => findInputRef.current?.focus());
          }}
          onOpenFindBar={() => {
            setShowFindBar(true);
            requestAnimationFrame(() => findInputRef.current?.focus());
          }}
          onNew={handleNew}
          onNewTab={handleNewTab}
          onOpenFdx={handleOpenFdx}
          onOpenInNewTab={handleOpenInNewTab}
          onOpenBackups={handleOpenBackups}
          onSave={handleSaveFdx}
          onExportPdf={handleExportPdf}
          onExportDocx={handleExportDocx}
          onExportFountain={handleExportFountain}
          onPrint={handlePrint}
          onUndo={handleUndo}
          onRedo={handleRedo}
          onOpenSpellcheck={() => setShowSpellcheckModal(true)}
          onOpenSmartType={() => setShowSmartTypeModal(true)}
          onOpenTitlePage={() => setShowTitleModal(true)}
          onOpenPageLayout={() => setShowLayoutModal(true)}
          onOpenElementSettings={() => setShowElementSettingsModal(true)}
          onOpenHeaderFooter={() => setShowHeaderFooterModal(true)}
          onToggleRevisionMode={handleToggleRevisionMode}
          onOpenRevisionManager={() => setShowRevisionModal(true)}
          onCompareDraft={handleCompareDraft}
          onToggleLockPages={handleToggleLockPages}
          onLockScenes={handleLockScenes}
          onOpenBreakdown={() => setInspectorTab("breakdown")}
          onOpenReports={handleOpenReports}
          onExportBreakdown={handleExportBreakdown}
          onOpenCalibration={() => setShowCalibration(true)}
          onOpenCommandPalette={() => setShowCommandPalette(true)}
          onToggleTheme={() => setUiTheme((u) => (u === "dark" ? "light" : "dark"))}
          onEnterFocusMode={() => setFocusMode(true)}
          onToggleLanguage={() => setLanguage((l) => (l === "it" ? "en" : "it"))}
        />
      )}

      {/* Multi-Document Studio Tab Bar */}
      {!focusMode && tabs.length > 0 && (
        <TabBar
          tabs={tabs.map((tab): TabBarItem => {
            const isCur = tab.id === activeTabId;
            const d = isCur ? doc : tab.doc;
            const l = isCur ? layout : tab.layout;
            const fp = isCur ? filePath : tab.filePath;
            const isDirty = isCur ? dirty : tab.dirty;
            return {
              id: tab.id,
              label: tabDisplayLabel(fp, d, language),
              filePath: fp,
              pageCount: l.total_pages,
              dirty: isDirty,
            };
          })}
          activeTabId={activeTabId}
          language={language}
          onSelectTab={handleSelectTab}
          onCloseTab={handleCloseTab}
          onNewTab={handleNewTab}
          onOpenInNewTab={handleOpenInNewTab}
        />
      )}

      {/* Find & Replace Floating Bar */}
      {showFindBar && (
        <div className="find-bar">
          <div className="find-row">
            <Search size={13} color="var(--accent)" />
            <input
              ref={findInputRef}
              className="search-input"
              style={{ width: 230 }}
              placeholder="Find in script..."
              value={searchQuery}
              onChange={(e) => {
                setSearchQuery(e.target.value);
                setSearchMatchIdx(0);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  jumpToSearchMatch(e.shiftKey ? -1 : 1);
                } else if (e.key === "Escape") {
                  setShowFindBar(false);
                }
              }}
            />
            <span style={{ fontSize: 11, color: "var(--text-muted)", minWidth: 56 }}>
              {searchQuery
                ? `${searchMatches.length === 0 ? 0 : (searchMatchIdx % searchMatches.length) + 1} / ${
                    searchMatches.length
                  }`
                : "0 / 0"}
            </span>
            <button className="btn" onClick={() => jumpToSearchMatch(-1)}>
              Prev
            </button>
            <button className="btn" onClick={() => jumpToSearchMatch(1)}>
              Next
            </button>
            <label className="checkbox-row" style={{ fontSize: 11 }}>
              <input
                type="checkbox"
                checked={caseSensitive}
                onChange={(e) => setCaseSensitive(e.target.checked)}
              />
              Aa
            </label>
            <button
              className="btn"
              onClick={() => setShowReplaceRow((r) => !r)}
            >
              {showReplaceRow ? "Hide Replace" : "Replace..."}
            </button>
            <button className="btn" onClick={() => setShowFindBar(false)}>
              <X size={13} />
            </button>
          </div>

          {showReplaceRow && (
            <div className="find-row" style={{ marginTop: 6 }}>
              <span style={{ fontSize: 11, color: "var(--text-muted)", width: 13 }}>→</span>
              <input
                className="search-input"
                style={{ width: 230 }}
                placeholder="Replace with..."
                value={replaceText}
                onChange={(e) => setReplaceText(e.target.value)}
              />
              <button
                className="btn primary"
                disabled={!searchQuery.trim()}
                onClick={handleReplaceAll}
              >
                Replace All ({searchMatches.length} blocks)
              </button>
            </div>
          )}
        </div>
      )}

      {/* Main Workspace */}
      <div className="workspace">
        {!focusMode && showNavigator && (
          <Navigator
            doc={doc}
            scenes={layout.scenes}
            language={language}
            selectedBlockIndex={selectedBlockIndex}
            onSelectScene={handleSelectScene}
            onJumpToBlock={(idx) => {
              setViewMode("script");
              jumpToBlock(idx);
            }}
            onReorderScene={handleReorderScene}
            onToggleOmitScene={handleToggleOmitScene}
            onSetSceneColor={handleSetSceneColor}
            onUpdateOutlineGroups={handleUpdateOutlineGroups}
            onUpdateBookmarks={handleUpdateBookmarks}
          />
        )}

        {viewMode === "cards" ? (
          <Suspense fallback={<div className="editor-loading" />}>
            <IndexCardsView
              doc={doc}
              layout={layout}
              onOpenSceneInScript={handleSelectScene}
              onReorderScene={handleReorderScene}
            />
          </Suspense>
        ) : viewMode === "beats" ? (
          <Suspense fallback={<div className="editor-loading" />}>
            <BeatBoardView
              doc={doc}
              layout={layout}
              language={language}
              onUpdateBeats={handleUpdateBeats}
              onUpdateBeatConnections={handleUpdateBeatConnections}
              onUpdateBeatTemplate={handleUpdateBeatTemplate}
              onOpenSceneInScript={handleSelectScene}
            />
          </Suspense>
        ) : (
          <PageEditor
            key={activeTabId || "default"}
            doc={doc}
            layout={layout}
            language={language}
            selectedBlockIndex={selectedBlockIndex}
            zoom={zoom}
            typewriterMode={typewriterMode}
            paperTheme={paperTheme}
            searchQuery={showFindBar ? searchQuery : ""}
            activeSearchBlockIndex={
              showFindBar && searchMatches.length > 0
                ? searchMatches[searchMatchIdx % searchMatches.length]
                : null
            }
            onSelectBlock={setSelectedBlockIndex}
            onUpdateParagraphText={handleUpdateParagraphText}
            onToggleStyle={handleToggleStyle}
            onChangeParagraphType={handleChangeParagraphType}
            onInsertParagraphAfter={handleInsertParagraphAfter}
            onPasteBlocks={handlePasteBlocks}
            onDeleteBlockRange={handleDeleteBlockRange}
            onMoveBlock={handleMoveBlock}
            onSplitParagraphAt={handleSplitParagraphAt}
            onMergeWithPrevious={handleMergeWithPrevious}
            onDeleteParagraph={handleDeleteParagraph}
            onTogglePageBreak={handleTogglePageBreak}
            onInsertDualDialogueAfter={handleInsertDualDialogueAfter}
            onMergeDualDialogue={handleMergeDualDialogue}
            onSplitDualDialogue={handleSplitDualDialogue}
            onUpdateDualDialogue={handleUpdateDualDialogue}
            onOpenNotesForBlock={(idx) => {
              setSelectedBlockIndex(idx);
              setInspectorTab("notes");
            }}
            spellcheckEnabled={spellcheckEnabled}
            spellcheckLanguage={spellcheckLanguage}
            customDictionary={customDictionary}
            onDeleteTextRange={handleDeleteTextRange}
            onAddCustomDictionaryWord={handleAddCustomDictionaryWord}
            onOpenSpellcheckModal={() => setShowSpellcheckModal(true)}
            onAddAlternate={handleAddAlternate}
            onSwitchAlternate={handleSwitchAlternate}
            onDeleteAlternate={handleDeleteAlternate}
            onTagSelectionForBreakdown={handleTagSelectionForBreakdown}
            onAddBookmarkAtBlock={handleAddBookmarkAtBlock}
            showTagHighlights={showTagHighlights}
            onZoomDelta={(delta) =>
              setZoom((z) => Math.max(0.6, Math.min(1.6, +(z + delta).toFixed(2))))
            }
            scrollToPageSignal={scrollToPageSignal}
            focusCaretSignal={focusCaretSignal}
          />
        )}

        {/* Split View Secondary Pane (Script Reference / Beat Board / Index Cards) */}
        {!focusMode && viewMode === "script" && splitMode !== "none" && (
          <SplitViewPane
            doc={doc}
            layout={layout}
            language={language}
            splitMode={splitMode}
            splitPageFilter={splitPageFilter}
            onChangeSplitPageFilter={setSplitPageFilter}
            onCycleSplitMode={() =>
              setSplitMode((m) =>
                m === "script" ? "beats" : m === "beats" ? "cards" : "script"
              )
            }
            onClose={() => setSplitMode("none")}
            onUpdateBeats={handleUpdateBeats}
            onUpdateBeatConnections={handleUpdateBeatConnections}
            onUpdateBeatTemplate={handleUpdateBeatTemplate}
            onOpenSceneInScript={handleSelectScene}
            onReorderScene={handleReorderScene}
            onJumpToBlock={jumpToBlock}
          />
        )}

        {!focusMode && inspectorTab !== null && (
          <InspectorPanel
            doc={doc}
            layout={layout}
            language={language}
            selectedBlockIndex={selectedBlockIndex}
            initialTab={inspectorTab}
            prefillTagText={prefillTagText}
            onClose={() => setInspectorTab(null)}
            onSelectBlock={(idx) => {
              setViewMode("script");
              jumpToBlock(idx);
            }}
            onAddNote={handleAddNote}
            onDeleteNote={handleDeleteNote}
            onUpdateParagraphText={handleUpdateParagraphText}
            onSetCharacterHighlight={handleSetCharacterHighlight}
            onUpdateTags={handleUpdateTags}
            onExportBreakdown={handleExportBreakdown}
            showTagHighlights={showTagHighlights}
            onToggleTagHighlights={setShowTagHighlights}
          />
        )}

        {/* Right Dockable Studio Tool Rail */}
        {!focusMode && (
          <RightToolRail
            language={language}
            inspectorTab={inspectorTab}
            onToggleTab={(tab) => setInspectorTab((cur) => (cur === tab ? null : tab))}
          />
        )}
      </div>

      {/* Bottom Studio Status Bar (with Paper Tint, Typewriter & Zoom Controls) */}
      {!focusMode && (
        <StatusBar
          doc={doc}
          layout={layout}
          language={language}
          statusMessage={statusMessage}
          lastBackupLabel={lastBackupLabel}
          currentWords={currentWords}
          sessionDelta={sessionDelta}
          filePath={filePath}
          typewriterMode={typewriterMode}
          paperTheme={paperTheme}
          zoom={zoom}
          onToggleTypewriter={() => setTypewriterMode((v) => !v)}
          onCyclePaperTheme={cyclePaperTheme}
          onZoomOut={() => setZoom((z) => Math.max(0.6, +(z - 0.1).toFixed(1)))}
          onZoomIn={() => setZoom((z) => Math.min(1.6, +(z + 0.1).toFixed(1)))}
        />
      )}

      <Suspense fallback={null}>
        {showTitleModal && (
          <TitlePageModal
            doc={doc}
            onChange={(next) => repaginate(next)}
            onClose={() => setShowTitleModal(false)}
          />
        )}

      {showLayoutModal && (
        <PageLayoutModal
          doc={doc}
          onChange={(next) => repaginate(next)}
          onClose={() => setShowLayoutModal(false)}
        />
      )}

      {showHeaderFooterModal && (
        <HeaderFooterModal
          doc={doc}
          language={language}
          onChange={(next) => repaginate(next)}
          onClose={() => setShowHeaderFooterModal(false)}
        />
      )}

      {showSpellcheckModal && (
        <SpellcheckModal
          doc={doc}
          language={language}
          spellcheckEnabled={spellcheckEnabled}
          spellcheckLanguage={spellcheckLanguage}
          customDictionary={customDictionary}
          onToggleEnabled={setSpellcheckEnabled}
          onChangeSpellLanguage={setSpellcheckLanguage}
          onAddDictionaryWord={handleAddCustomDictionaryWord}
          onRemoveDictionaryWord={handleRemoveCustomDictionaryWord}
          onReplaceIssue={handleReplaceSpellIssue}
          onJumpToBlock={(idx) => {
            setViewMode("script");
            jumpToBlock(idx);
          }}
          onClose={() => setShowSpellcheckModal(false)}
        />
      )}

      {reports && (
        <ReportsModal
          reports={reports}
          language={language}
          onExportCsv={handleExportReportCsv}
          onClose={() => setReports(null)}
        />
      )}

      {showPdfModal && (
        <PdfExportModal
          language={language}
          defaultWatermark={defaultWatermark}
          hasTitlePage={doc.title_page.enabled}
          revisedCount={revisedPageCount}
          revisionSets={doc.revisions.sets}
          revisionPageCounts={revisionPageCounts}
          characters={allSpeakingCharacters}
          onExport={handleExportPdfWithOptions}
          onClose={() => setShowPdfModal(false)}
        />
      )}

      {showRevisionModal && (
        <RevisionManagerModal
          doc={doc}
          language={language}
          onChange={(next) => repaginate(next)}
          onClearRevisions={handleClearRevisions}
          onClose={() => setShowRevisionModal(false)}
        />
      )}

      {showTemplateModal && (
        <TemplatePickerModal
          language={language}
          onPickTemplate={handleNewFromTemplate}
          onClose={() => setShowTemplateModal(false)}
        />
      )}

      {showSmartTypeModal && (
        <SmartTypeModal
          doc={doc}
          language={language}
          onRenameCharacter={handleRenameCharacter}
          onRenameLocation={handleRenameLocation}
          onClose={() => setShowSmartTypeModal(false)}
        />
      )}

      {showCommandPalette && (
        <CommandPaletteModal
          commands={paletteCommands}
          language={language}
          onClose={() => setShowCommandPalette(false)}
        />
      )}

      {showCalibration && (
        <CalibrationModal
          report={calibrationReport}
          onGenerateSuite={handleGenerateCalibration}
          onComparePdf={handleComparePdf}
          onClose={() => setShowCalibration(false)}
        />
      )}

      {showBackupsModal && (
        <BackupsModal
          recentFiles={recentFiles}
          backups={backups}
          language={language}
          onOpenPath={(p) =>
            guardUnsaved("ripristinare questo file", "restoring this file", () => openFromPath(p))
          }
          onClose={() => setShowBackupsModal(false)}
        />
      )}

      {showElementSettingsModal && (
        <ElementSettingsModal
          doc={doc}
          language={language}
          onChange={(next) => repaginate(next)}
          onClose={() => setShowElementSettingsModal(false)}
        />
      )}

      {diffState && (
        <DiffViewerModal
          report={diffState.report}
          language={language}
          onJumpToBlock={(idx) => {
            setViewMode("script");
            jumpToBlock(idx);
          }}
          onExportDiffPdf={handleExportDiffPdf}
          onApplyAsRevisions={handleApplyDiffAsRevisions}
          onClose={() => setDiffState(null)}
        />
      )}

      {pendingUnsavedAction && (
        <UnsavedChangesModal
          language={language}
          actionLabel={pendingUnsavedAction.label}
          onSaveAndContinue={async () => {
            const ok = await handleSaveFdx(false);
            if (ok) {
              const fn = pendingUnsavedAction.run;
              setPendingUnsavedAction(null);
              await fn();
            }
          }}
          onDiscardAndContinue={async () => {
            const fn = pendingUnsavedAction.run;
            setPendingUnsavedAction(null);
            await fn();
          }}
          onCancel={() => setPendingUnsavedAction(null)}
        />
      )}
      </Suspense>
    </div>
  );
};
