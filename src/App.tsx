import React, { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Minimize2, Search, Upload, X } from "lucide-react";
import { Navigator } from "./components/Navigator";
import { PageEditor } from "./components/PageEditor";
import { StudioHeader } from "./components/StudioHeader";
import { RightToolRail } from "./components/RightToolRail";
import { StatusBar } from "./components/StatusBar";
import { TabBar, TabBarItem } from "./components/TabBar";
import { WelcomeHub } from "./components/WelcomeHub";
import type {
  AppUpdateInfo,
  PaletteCommand,
  UpdateProgressEvent,
} from "./components/modals/UtilityModals";
import {
  applyLayoutDelta,
  countDocWords,
  countTextWords,
} from "./layoutUtils";
import {
  ScriptTab,
  makeParagraph,
  tabDisplayLabel,
} from "./hooks/undoHistory";
import { useUserSettings } from "./hooks/useUserSettings";
import { useAutoSave } from "./hooks/useAutoSave";
import { useKeyboardShortcuts } from "./hooks/useKeyboardShortcuts";

const IndexCardsView = lazy(() =>
  import("./components/IndexCardsView").then((m) => ({ default: m.IndexCardsView }))
);
const BeatBoardView = lazy(() =>
  import("./components/BeatBoardView").then((m) => ({ default: m.BeatBoardView }))
);
const TimelineView = lazy(() =>
  import("./components/TimelineView").then((m) => ({ default: m.TimelineView }))
);
const InspectorPanel = lazy(() =>
  import("./components/InspectorPanel").then((m) => ({ default: m.InspectorPanel }))
);
const SplitViewPane = lazy(() =>
  import("./components/SplitViewPane").then((m) => ({ default: m.SplitViewPane }))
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
const UpdateModal = lazy(() =>
  import("./components/modals/UtilityModals").then((m) => ({ default: m.UpdateModal }))
);
import {
  applyTextEditPreservingStyles,
  concatRuns,
  splitRunsAt,
  toggleRunStyle,
} from "./richRuns";
import {
  BackupEntry,
  BatchCastSidesExportResult,
  BatchCastSidesRequest,
  BatchPdfExportRequest,
  BatchPdfExportResult,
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
  HistoryState,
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
  SpliceDeltaResult,
  TextRun,
  UI_LANGUAGES,
  UndoRedoDeltaResult,
  UserSettings,
  blockIdAt,
  paragraphPlainText,
} from "./types";
import { I18nKey, t } from "./i18n";

function countBlockWords(blk: ContentBlock): number {
  if (blk.kind === "Paragraph") {
    return countTextWords(paragraphPlainText(blk.data));
  }
  let total = 0;
  for (const p of blk.data.left) total += countTextWords(paragraphPlainText(p));
  for (const p of blk.data.right) total += countTextWords(paragraphPlainText(p));
  return total;
}

const IS_WINDOWS_CLIENT =
  typeof navigator !== "undefined" && /win/i.test(navigator.platform || navigator.userAgent);

function isSameFilePath(a: string, b: string): boolean {
  if (IS_WINDOWS_CLIENT) {
    return a.replace(/\//g, "\\").toLowerCase() === b.replace(/\//g, "\\").toLowerCase();
  }
  return a === b;
}

function isSupportedScriptPath(filePath: string): boolean {
  const lower = filePath.toLowerCase();
  return (
    lower.endsWith(".fdx") ||
    lower.endsWith(".fdr") ||
    lower.endsWith(".fdt") ||
    lower.endsWith(".fadein") ||
    lower.endsWith(".osf") ||
    lower.endsWith(".highland") ||
    lower.endsWith(".fountain") ||
    lower.endsWith(".pdf") ||
    lower.endsWith(".docx") ||
    lower.endsWith(".rtf")
  );
}

function resolveImportCommand(filePath: string): string {
  const lower = filePath.toLowerCase();
  if (lower.endsWith(".pdf")) return "import_pdf_file";
  if (lower.endsWith(".fdr") || lower.endsWith(".fdt")) return "import_fdr_file";
  if (lower.endsWith(".fadein") || lower.endsWith(".osf")) return "import_fadein_file";
  if (lower.endsWith(".highland")) return "import_highland_file";
  if (lower.endsWith(".fountain")) return "import_fountain_file";
  if (lower.endsWith(".docx")) return "import_docx_file";
  if (lower.endsWith(".rtf")) return "import_rtf_file";
  return "open_fdx";
}

export const App: React.FC = () => {
  const [tabs, setTabs] = useState<ScriptTab[]>([]);
  const [activeTabId, setActiveTabId] = useState<string>("");
  const [doc, setDoc] = useState<DocumentModel | null>(null);
  const [layout, setLayout] = useState<LayoutDocument | null>(null);
  const [filePath, setFilePath] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);
  const [selectedBlockIndex, setSelectedBlockIndex] = useState(0);
  const [statusMessage, setStatusMessage] = useState("Ready — US Letter (Cinema Standard)");

  // Persistent user settings, OS locale default, Dark/Light theme, and spellcheck availability
  const {
    zoom,
    setZoom,
    uiTheme,
    setUiTheme,
    typewriterMode,
    setTypewriterMode,
    paperTheme,
    setPaperTheme,
    language,
    setLanguage,
    defaultWatermark,
    setDefaultWatermark,
    spellcheckAvailable,
    spellcheckEnabled,
    setSpellcheckEnabled,
    spellcheckLanguage,
    setSpellcheckLanguage,
    customDictionary,
    setCustomDictionary,
    defaultTemplateId,
    setDefaultTemplateId,
    customPresets,
    setCustomPresets,
    showNavigator,
    setShowNavigator,
    showTagHighlights,
    setShowTagHighlights,
    inspectorTab,
    setInspectorTab,
    defaultEmbedUnicodePdf,
    setDefaultEmbedUnicodePdf,
    defaultBatchWatermarkTemplate,
    setDefaultBatchWatermarkTemplate,
  } = useUserSettings();

  // Professional Studio UX states
  const [openMenu, setOpenMenu] = useState<"file" | "edit" | "format" | "production" | null>(null);
  const [viewMode, setViewMode] = useState<"script" | "cards" | "beats" | "timeline">("script");
  const [splitMode, setSplitMode] = useState<"none" | "script" | "beats" | "cards">("none");
  const [splitPageFilter, setSplitPageFilter] = useState<string>("");
  const [focusMode, setFocusMode] = useState(false);
  const [prefillTagText, setPrefillTagText] = useState("");
  const paginationSeqRef = useRef(0);

  // Rust-backed Undo / Redo availability flags (history stacks live inside Rust TabCache!)
  const [canUndo, setCanUndo] = useState(false);
  const [canRedo, setCanRedo] = useState(false);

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
  const [templateModalMode, setTemplateModalMode] = useState<"new" | "apply" | null>(null);
  const [showPdfModal, setShowPdfModal] = useState(false);
  const [diffState, setDiffState] = useState<{
    report: ScriptDiffReport;
    baselinePath: string;
  } | null>(null);
  const [pendingUnsavedAction, setPendingUnsavedAction] = useState<{
    label: string;
    isAppClose?: boolean;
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
  const [showWelcomeHub, setShowWelcomeHub] = useState(false);
  const [isDragOver, setIsDragOver] = useState(false);
  const [showUpdateModal, setShowUpdateModal] = useState(false);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<AppUpdateInfo | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressEvent | null>(null);

  const [scrollToPageSignal, setScrollToPageSignal] = useState<{
    pageLabel: string;
    nonce: number;
  } | null>(null);
  const [focusCaretSignal, setFocusCaretSignal] = useState<{
    blockIndex: number;
    caretPos?: number;
    nonce: number;
  } | null>(null);

  // 1-frame (20 ms) coalescing queue for rapid key-repeat bursts (e.g. holding Backspace at 30 chars/sec)
  const docEditGenRef = useRef(0);
  const docOpSeqRef = useRef(0);
  const minValidSeqRef = useRef(0);
  const dualSpellChainRef = useRef<Promise<void>>(Promise.resolve());
  const tabCreateInFlightRef = useRef(false);
  const pendingDeltaRef = useRef<{
    timer: number | null;
    inFlight: Promise<void> | null;
    queue: {
      seq: number;
      tabId: string;
      nextDoc: DocumentModel;
      blockIndex: number;
      runs: TextRun[];
      elementType: ElementType | null;
      revisionId: number | null;
      coalesce: boolean;
    }[];
  }>({ timer: null, inFlight: null, queue: [] });

  const undoRedoInFlightRef = useRef(false);

  const docRef = useRef<DocumentModel | null>(doc);
  docRef.current = doc;
  // Any committed doc change counts as an edit for save-vs-edit races (covers meta handlers that
  // only call setDoc/setDirty), so a save never clears `dirty` over edits made while it was in flight.
  useEffect(() => {
    docEditGenRef.current += 1;
  }, [doc]);

  const latestRef = useRef({
    doc,
    layout,
    activeTabId,
    filePath,
    dirty,
    selectedBlockIndex,
    currentWords,
    language,
    updateInfo,
  });
  latestRef.current = {
    doc,
    layout,
    activeTabId,
    filePath,
    dirty,
    selectedBlockIndex,
    currentWords,
    language,
    updateInfo,
  };

  // Structural version counter so Navigator skips 3,000-block scans on plain typing!
  const [sceneColorsVersion, setSceneColorsVersion] = useState(0);

  // Debounced BeatBoard metadata sync queue (250ms) — flushed automatically before save/undo/tab switch!
  const pendingBeatsMetaRef = useRef<{ timer: number | null; beats: BeatCard[] | null }>({
    timer: null,
    beats: null,
  });

  const cancelPendingDelta = useCallback(() => {
    minValidSeqRef.current = paginationSeqRef.current + 1;
    const slot = pendingDeltaRef.current;
    if (slot.timer !== null) {
      window.clearTimeout(slot.timer);
      slot.timer = null;
    }
    slot.queue = [];
    const bslot = pendingBeatsMetaRef.current;
    if (bslot.timer !== null) {
      window.clearTimeout(bslot.timer);
      bslot.timer = null;
    }
    bslot.beats = null;
  }, []);

  useEffect(() => () => cancelPendingDelta(), [cancelPendingDelta]);

  const applyBundle = useCallback(
    (bundle: DocumentBundle) => {
      cancelPendingDelta();
      docOpSeqRef.current += 1;
      paginationSeqRef.current += 1;
      setDoc(bundle.document);
      setLayout(bundle.layout);
      setSceneColorsVersion((v) => v + 1);
      const totalW = countDocWords(bundle.document);
      setCurrentWords(totalW);
      if (initialWordsRef.current === null) {
        initialWordsRef.current = totalW;
      }
    },
    [cancelPendingDelta]
  );

  const repaginate = useCallback(
    async (nextDoc: DocumentModel, recordUndo = true) => {
      cancelPendingDelta();
      docEditGenRef.current += 1;
      const originTabId = latestRef.current.activeTabId;
      const seq = ++paginationSeqRef.current;
      minValidSeqRef.current = seq;
      setDoc(nextDoc);
      setSceneColorsVersion((v) => v + 1);
      setCurrentWords(countDocWords(nextDoc));
      setDirty(true);
      if (recordUndo) {
        setCanUndo(true);
        setCanRedo(false);
      }
      try {
        const bundle = await invoke<DocumentBundle>("paginate_document", {
          doc: nextDoc,
          recordUndo,
          opSeq: seq,
        });
        if (seq !== paginationSeqRef.current || originTabId !== latestRef.current.activeTabId) {
          return;
        }
        setDoc(bundle.document);
        setLayout(bundle.layout);
        setSceneColorsVersion((v) => v + 1);
      } catch (err) {
        if (seq !== paginationSeqRef.current || originTabId !== latestRef.current.activeTabId) {
          return;
        }
        setStatusMessage(`Pagination error: ${String(err)}`);
      }
    },
    [cancelPendingDelta]
  );

  const flushPendingDelta = useCallback(async () => {
    const bslot = pendingBeatsMetaRef.current;
    if (bslot.timer !== null) {
      window.clearTimeout(bslot.timer);
      bslot.timer = null;
    }
    if (bslot.beats !== null) {
      const beatsToSync = bslot.beats;
      bslot.beats = null;
      await invoke("update_doc_meta", {
        beats: beatsToSync,
        beatConnections: null,
        beatBoardTemplate: null,
        characterHighlights: null,
        outlineGroups: null,
        bookmarks: null,
        tags: null,
      }).catch(() => {});
    }

    const slot = pendingDeltaRef.current;
    if (slot.timer !== null) {
      window.clearTimeout(slot.timer);
      slot.timer = null;
    }
    // `while` (not `if`): concurrent callers awaiting the same run must not start parallel drains.
    while (slot.inFlight) {
      await slot.inFlight.catch(() => {});
    }
    if (slot.queue.length > 0) {
      const run = (async () => {
        while (slot.queue.length > 0) {
          const p = slot.queue.shift()!;
          if (p.tabId !== latestRef.current.activeTabId || p.seq < minValidSeqRef.current) {
            continue;
          }
          try {
            const delta = await invoke<LayoutDelta>("update_paragraph_delta", {
              blockIndex: p.blockIndex,
              runs: p.runs,
              elementType: p.elementType,
              revisionId: p.revisionId,
              coalesce: p.coalesce,
            });
            if (p.tabId !== latestRef.current.activeTabId || p.seq < minValidSeqRef.current) {
              continue;
            }
            setLayout((prevLayout) => applyLayoutDelta(prevLayout, delta));
          } catch {
            if (p.tabId !== latestRef.current.activeTabId || p.seq < minValidSeqRef.current) {
              continue;
            }
            // Fall back with the NEWEST queued doc for this tab so later keystrokes are not reverted.
            let newest = p;
            for (const q of slot.queue) {
              if (q.tabId === p.tabId && q.seq >= newest.seq) newest = q;
            }
            await repaginate(newest.nextDoc, false);
            break;
          }
        }
      })();
      slot.inFlight = run;
      try {
        await run;
      } finally {
        if (slot.inFlight === run) {
          slot.inFlight = null;
        }
      }
    }
  }, [repaginate]);

  // Compact structural delta sync for Enter / Split / Backspace / Delete / PageBreak / DualDialogue / Notes:
  // sends only the spliced blocks (~200 B instead of 2 MB), preserves 200 undo levels, and patches only 1-2 pages!
  const repaginateSpliceDelta = useCallback(
    async (
      nextDoc: DocumentModel,
      startIndex: number,
      removeCount: number,
      insertBlocks: ContentBlock[],
      coalesce = false
    ) => {
      const originTabId = latestRef.current.activeTabId;
      const prevDoc = docRef.current;
      if (prevDoc) {
        let removedWords = 0;
        const end = Math.min(prevDoc.blocks.length, startIndex + removeCount);
        for (let i = startIndex; i < end; i++) {
          removedWords += countBlockWords(prevDoc.blocks[i]);
        }
        let insertedWords = 0;
        for (const blk of insertBlocks) {
          insertedWords += countBlockWords(blk);
        }
        const wordDelta = insertedWords - removedWords;
        if (wordDelta !== 0) {
          setCurrentWords((w) => Math.max(0, w + wordDelta));
        }
      }
      await flushPendingDelta();
      if (originTabId !== latestRef.current.activeTabId) return;
      docEditGenRef.current += 1;
      const seq = ++paginationSeqRef.current;
      minValidSeqRef.current = seq;
      docRef.current = nextDoc;
      setDoc(nextDoc);
      setSceneColorsVersion((v) => v + 1);
      setDirty(true);
      setCanUndo(true);
      setCanRedo(false);
      try {
        const res = await invoke<SpliceDeltaResult>("splice_blocks_delta_cmd", {
          startIndex,
          removeCount,
          insertBlocks,
          coalesce,
        });
        if (seq !== paginationSeqRef.current || originTabId !== latestRef.current.activeTabId) {
          return;
        }
        setLayout((prevLayout) => applyLayoutDelta(prevLayout, res.layout_delta));
        if (res.smart_type !== null) {
          const st = res.smart_type;
          setDoc((prev) => (prev ? { ...prev, smart_type: st } : prev));
        }
        setCanUndo(res.can_undo);
        setCanRedo(res.can_redo);
      } catch {
        if (seq !== paginationSeqRef.current || originTabId !== latestRef.current.activeTabId) {
          return;
        }
        repaginate(nextDoc, false);
      }
    },
    [flushPendingDelta, repaginate]
  );

  // Ultra-fast bidirectional delta pagination + Rust-backed Delta Undo + O(1) incremental word count + 1-frame coalescing:
  // - Sends only ~100B paragraph delta to Rust (which also records coalesced Undo history in TabCache!)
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
      const curDoc = docRef.current;
      if (curDoc) {
        const prevBlk = curDoc.blocks[blockIndex];
        const nextBlk = nextDoc.blocks[blockIndex];
        if (prevBlk?.kind === "Paragraph" && nextBlk?.kind === "Paragraph") {
          const wordDelta =
            countTextWords(paragraphPlainText(nextBlk.data)) -
            countTextWords(paragraphPlainText(prevBlk.data));
          if (wordDelta !== 0) {
            setCurrentWords((w) => Math.max(0, w + wordDelta));
          }
          if (recordUndo) {
            setCanUndo(true);
            setCanRedo(false);
          }
        }
      }
      docEditGenRef.current += 1;
      const seq = ++paginationSeqRef.current;
      const tabId = latestRef.current.activeTabId;
      setDoc(nextDoc);
      setDirty(true);

      const payload = {
        seq,
        tabId,
        nextDoc,
        blockIndex,
        runs,
        elementType,
        revisionId,
        coalesce: coalesceTyping,
      };
      const slot = pendingDeltaRef.current;
      const tail = slot.queue[slot.queue.length - 1];
      if (tail && tail.blockIndex === blockIndex && tail.tabId === tabId) {
        // Keep an unsent undo boundary (coalesce=false) when merging into the queued tail.
        payload.coalesce = payload.coalesce && tail.coalesce;
        slot.queue[slot.queue.length - 1] = payload;
      } else {
        slot.queue.push(payload);
      }
      if (coalesceTyping) {
        if (slot.timer !== null) {
          window.clearTimeout(slot.timer);
        }
        slot.timer = window.setTimeout(() => {
          void flushPendingDelta();
        }, 20);
      } else {
        if (slot.timer !== null) {
          window.clearTimeout(slot.timer);
          slot.timer = null;
        }
        await flushPendingDelta();
      }
    },
    [flushPendingDelta]
  );

  // Initialize default screenplay (or open CLI startup file!) once even under React.StrictMode
  const didInitRef = useRef(false);
  useEffect(() => {
    if (didInitRef.current) return;
    didInitRef.current = true;
    invoke<string | null>("get_startup_file")
      .then((startupPath) => {
        if (startupPath) {
          const lower = startupPath.toLowerCase();
          const cmd = resolveImportCommand(startupPath);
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
                initialWords: words,
                currentWords: words,
              },
            ]);
            setActiveTabId(tabId);
            setCanUndo(false);
            setCanRedo(false);
            invoke("register_active_tab_id_cmd", { tabId }).catch(() => {});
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
              initialWords: words,
              currentWords: words,
            },
          ]);
          setActiveTabId(tabId);
          setCanUndo(false);
          setCanRedo(false);
          invoke("register_active_tab_id_cmd", { tabId }).catch(() => {});
          setShowWelcomeHub(true);
        });
      })
      .catch((err) => setStatusMessage(`Init error: ${String(err)}`));
    invoke<string[]>("list_recent_files").then(setRecentFiles).catch(() => {});
  }, [applyBundle]);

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
      !!templateModalMode ||
      showSmartTypeModal ||
      showCalibration ||
      showBackupsModal ||
      showUpdateModal ||
      showWelcomeHub ||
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
      else if (templateModalMode) setTemplateModalMode(null);
      else if (showSmartTypeModal) setShowSmartTypeModal(false);
      else if (showCalibration) setShowCalibration(false);
      else if (showBackupsModal) setShowBackupsModal(false);
      else if (showUpdateModal && !installingUpdate) setShowUpdateModal(false);
      else if (showWelcomeHub) setShowWelcomeHub(false);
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
    templateModalMode,
    showSmartTypeModal,
    showCalibration,
    showBackupsModal,
    showUpdateModal,
    showWelcomeHub,
    installingUpdate,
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

  // Sync dirty flag across ALL open tabs + native close prompt + zero-IPC 30s autosave
  const anyTabDirty = dirty || tabs.some((t) => t.id !== activeTabId && t.dirty);
  useAutoSave({
    doc,
    dirty,
    anyTabDirty,
    filePath,
    language,
    flushPendingDelta,
    onBackupSaved: setLastBackupLabel,
    onRequestClosePrompt: setPendingUnsavedAction,
  });

  const guardUnsaved = (actionKey: I18nKey, action: () => void | Promise<void>) => {
    if (!dirty) {
      action();
      return;
    }
    setPendingUnsavedAction({
      label: t(language, actionKey),
      run: action,
    });
  };

  const applyUndoRedoResult = useCallback(
    (res: UndoRedoDeltaResult, statusText: string) => {
      const p = res.patch;
      if (p.kind === "FullBundle") {
        applyBundle(p.bundle);
      } else if (p.kind === "Meta") {
        paginationSeqRef.current += 1;
        const m = p.meta;
        setDoc((prev) =>
          prev
            ? {
                ...prev,
                beats: m.beats,
                beat_connections: m.beat_connections,
                beat_board_template: m.beat_board_template,
                character_highlights: m.character_highlights,
                outline_groups: m.outline_groups,
                bookmarks: m.bookmarks,
                tags: m.tags,
              }
            : prev
        );
      } else {
        const nextSeq = ++paginationSeqRef.current;
        minValidSeqRef.current = nextSeq;
        const slot = pendingDeltaRef.current;
        if (slot.timer !== null) {
          window.clearTimeout(slot.timer);
          slot.timer = null;
        }
        slot.queue = slot.queue.filter((q) => q.seq >= nextSeq);
        const prevDoc = docRef.current;
        if (prevDoc) {
          let removedWords = 0;
          const end = Math.min(prevDoc.blocks.length, p.start_index + p.remove_count);
          for (let i = p.start_index; i < end; i++) {
            removedWords += countBlockWords(prevDoc.blocks[i]);
          }
          let insertedWords = 0;
          for (const blk of p.insert_blocks) {
            insertedWords += countBlockWords(blk);
          }
          const deltaWords = insertedWords - removedWords;
          if (deltaWords !== 0) {
            setCurrentWords((w) => Math.max(0, w + deltaWords));
          }
        }
        setDoc((prev) => {
          if (!prev) return prev;
          const nextBlocks = [...prev.blocks];
          nextBlocks.splice(p.start_index, p.remove_count, ...p.insert_blocks);
          return {
            ...prev,
            blocks: nextBlocks,
            smart_type: p.smart_type ?? prev.smart_type,
          };
        });
        setSceneColorsVersion((v) => v + 1);
        setLayout((prevLayout) => applyLayoutDelta(prevLayout, p.layout_delta));
      }
      if (res.selected_block_index !== null) {
        setSelectedBlockIndex(res.selected_block_index);
        setFocusCaretSignal({ blockIndex: res.selected_block_index, nonce: Date.now() });
      }
      setCanUndo(res.can_undo);
      setCanRedo(res.can_redo);
      setDirty(true);
      setStatusMessage(statusText);
    },
    [applyBundle]
  );

  const handleUndo = useCallback(async () => {
    if (!canUndo || !docRef.current || undoRedoInFlightRef.current) return;
    undoRedoInFlightRef.current = true;
    try {
      await flushPendingDelta();
      const res = await invoke<UndoRedoDeltaResult | null>("undo_delta_cmd");
      if (!res) {
        setCanUndo(false);
        return;
      }
      applyUndoRedoResult(res, "Undid last edit.");
    } catch (err) {
      setStatusMessage(`Undo failed: ${String(err)}`);
    } finally {
      undoRedoInFlightRef.current = false;
    }
  }, [canUndo, flushPendingDelta, applyUndoRedoResult]);

  const handleRedo = useCallback(async () => {
    if (!canRedo || !docRef.current || undoRedoInFlightRef.current) return;
    undoRedoInFlightRef.current = true;
    try {
      await flushPendingDelta();
      const res = await invoke<UndoRedoDeltaResult | null>("redo_delta_cmd");
      if (!res) {
        setCanRedo(false);
        return;
      }
      applyUndoRedoResult(res, "Redid edit.");
    } catch (err) {
      setStatusMessage(`Redo failed: ${String(err)}`);
    } finally {
      undoRedoInFlightRef.current = false;
    }
  }, [canRedo, flushPendingDelta, applyUndoRedoResult]);

  const snapshotCurrentIntoTabs = useCallback((sourceTabs: ScriptTab[]): ScriptTab[] => {
    const cur = latestRef.current;
    if (!cur.doc || !cur.layout || !cur.activeTabId) return sourceTabs;
    const exists = sourceTabs.some((t) => t.id === cur.activeTabId);
    const currentEntry: ScriptTab = {
      id: cur.activeTabId,
      doc: cur.doc,
      layout: cur.layout,
      filePath: cur.filePath,
      dirty: cur.dirty,
      selectedBlockIndex: cur.selectedBlockIndex,
      initialWords: initialWordsRef.current ?? cur.currentWords,
      currentWords: cur.currentWords,
    };
    if (!exists) return [...sourceTabs, currentEntry];
    return sourceTabs.map((t) => (t.id === cur.activeTabId ? currentEntry : t));
  }, []);

  const tabSwitchSeqRef = useRef(0);
  const tabsRef = useRef(tabs);
  tabsRef.current = tabs;

  const activateTabEntry = useCallback(
    (target: ScriptTab, nextTabs: ScriptTab[]) => {
      cancelPendingDelta();
      paginationSeqRef.current += 1;
      const switchSeq = ++tabSwitchSeqRef.current;
      setTabs(nextTabs);
      setActiveTabId(target.id);
      setDoc(target.doc);
      setLayout(target.layout);
      setSceneColorsVersion((v) => v + 1);
      setFilePath(target.filePath);
      setDirty(target.dirty);
      setSelectedBlockIndex(target.selectedBlockIndex);
      initialWordsRef.current = target.initialWords;
      setCurrentWords(target.currentWords);
      setDiffState(null);
      const anyDirty = nextTabs.some((t) => t.dirty);
      // Zero-payload O(1) Rust tab switch that returns HistoryState in 1 round-trip!
      invoke<HistoryState | null>("switch_cached_tab_with_history_cmd", {
        tabId: target.id,
        anyDirty,
      })
        .then((hist) => {
          if (switchSeq !== tabSwitchSeqRef.current) return;
          if (hist) {
            setCanUndo(hist.can_undo);
            setCanRedo(hist.can_redo);
            return;
          }
          setCanUndo(false);
          setCanRedo(false);
          return invoke("restore_cached_doc_cmd", {
            doc: target.doc,
            layout: target.layout,
            anyDirty,
            tabId: target.id,
            tabDirty: target.dirty,
          });
        })
        .catch(() => {});
    },
    [cancelPendingDelta]
  );

  const handleSelectTab = useCallback(
    async (targetId: string) => {
      if (targetId === latestRef.current.activeTabId) return;
      await dualSpellChainRef.current.catch(() => {});
      await flushPendingDelta();
      const updated = snapshotCurrentIntoTabs(tabsRef.current);
      const target = updated.find((t) => t.id === targetId);
      if (!target) return;
      activateTabEntry(target, updated);
    },
    [flushPendingDelta, snapshotCurrentIntoTabs, activateTabEntry]
  );

  const handleNewTab = useCallback(async () => {
    if (tabCreateInFlightRef.current) return;
    tabCreateInFlightRef.current = true;
    try {
      await flushPendingDelta();
      const updated = snapshotCurrentIntoTabs(tabsRef.current);
      const newTabId = crypto.randomUUID();
      const bundle = await invoke<DocumentBundle>("new_document", { tabId: newTabId });
      const words = countDocWords(bundle.document);
      const newTab: ScriptTab = {
        id: newTabId,
        doc: bundle.document,
        layout: bundle.layout,
        filePath: null,
        dirty: false,
        selectedBlockIndex: 0,
        initialWords: words,
        currentWords: words,
      };
      activateTabEntry(newTab, [...updated, newTab]);
      setStatusMessage(
        latestRef.current.language === "it" ? "Nuova scheda copione creata." : "Created new script tab."
      );
    } catch (err) {
      setStatusMessage(`New tab failed: ${String(err)}`);
    } finally {
      tabCreateInFlightRef.current = false;
    }
  }, [flushPendingDelta, snapshotCurrentIntoTabs, activateTabEntry]);

  const handleOpenInNewTab = useCallback(async () => {
    if (tabCreateInFlightRef.current) return;
    const picked = await open({
      multiple: false,
      filters: [
        {
          name: "Screenplay Files (.fdx, .fdr, .fadein, .highland, .fountain, .pdf, .docx, .rtf)",
          extensions: [
            "fdx",
            "fdr",
            "fdt",
            "fadein",
            "osf",
            "highland",
            "fountain",
            "pdf",
            "docx",
            "rtf",
          ],
        },
      ],
    });
    if (!picked || typeof picked !== "string") return;
    if (tabCreateInFlightRef.current) return;
    tabCreateInFlightRef.current = true;
    try {
      await flushPendingDelta();
      const updated = snapshotCurrentIntoTabs(tabsRef.current);
      // If already open in another tab, jump straight to it!
      const existing = updated.find((t) => t.filePath && isSameFilePath(t.filePath, picked));
      if (existing) {
        activateTabEntry(existing, updated);
        return;
      }

      const newTabId = crypto.randomUUID();
      const lower = picked.toLowerCase();
      const cmd = resolveImportCommand(picked);
      const bundle = await invoke<DocumentBundle>(cmd, { path: picked, tabId: newTabId });
      const words = countDocWords(bundle.document);
      const isFdx = lower.endsWith(".fdx");
      const newTab: ScriptTab = {
        id: newTabId,
        doc: bundle.document,
        layout: bundle.layout,
        filePath: isFdx ? picked : null,
        dirty: !isFdx,
        selectedBlockIndex: 0,
        initialWords: words,
        currentWords: words,
      };
      activateTabEntry(newTab, [...updated, newTab]);
      setStatusMessage(`Opened in new tab: ${picked} (${bundle.layout.total_pages} pages).`);
      invoke<string[]>("list_recent_files").then(setRecentFiles).catch(() => {});
    } catch (err) {
      setStatusMessage(`Open in new tab failed: ${String(err)}`);
    } finally {
      tabCreateInFlightRef.current = false;
    }
  }, [flushPendingDelta, snapshotCurrentIntoTabs, activateTabEntry]);

  const performCloseTab = useCallback(
    (tabId: string, baseTabs: ScriptTab[]) => {
      if (baseTabs.length <= 1) return;
      const idx = baseTabs.findIndex((t) => t.id === tabId);
      if (idx === -1) return;
      const remaining = baseTabs.filter((t) => t.id !== tabId);
      invoke("close_cached_tab_cmd", { tabId }).catch(() => {});
      if (tabId === latestRef.current.activeTabId) {
        const nextActive = remaining[Math.max(0, idx - 1)] ?? remaining[0];
        activateTabEntry(nextActive, remaining);
      } else {
        setTabs(remaining);
      }
    },
    [activateTabEntry]
  );

  const handleCloseTab = useCallback(
    async (tabId: string) => {
      await flushPendingDelta();
      const curActiveId = latestRef.current.activeTabId;
      const updated = snapshotCurrentIntoTabs(tabsRef.current);
      if (updated.length <= 1) return;
      const target = updated.find((t) => t.id === tabId);
      if (!target) return;
      if (target.dirty) {
        if (tabId !== curActiveId) {
          activateTabEntry(target, updated);
        }
        setPendingUnsavedAction({
          label: t(latestRef.current.language, "closingTabAction"),
          run: () => {
            const cur = tabsRef.current;
            const idx = cur.findIndex((t) => t.id === tabId);
            if (cur.length <= 1 || idx === -1) return;
            const remaining = cur.filter((t) => t.id !== tabId);
            const nextActive = remaining[Math.max(0, idx - 1)] ?? remaining[0];
            invoke("close_cached_tab_cmd", { tabId }).catch(() => {});
            if (nextActive) {
              activateTabEntry(nextActive, remaining);
            } else {
              setTabs(remaining);
            }
          },
        });
        return;
      }
      performCloseTab(tabId, updated);
    },
    [flushPendingDelta, snapshotCurrentIntoTabs, activateTabEntry, performCloseTab]
  );

  const handleNew = () => {
    setTemplateModalMode("new");
  };

  const handleNewFromTemplate = (templateId: string) => {
    guardUnsaved("creatingNewScriptAction", async () => {
      const originTabId = latestRef.current.activeTabId;
      const opSeq = ++docOpSeqRef.current;
      try {
        const bundle = await invoke<DocumentBundle>("new_document_from_template", {
          templateId,
          tabId: originTabId || null,
          opToken: opSeq,
        });
        if (originTabId !== latestRef.current.activeTabId) {
          // Rust committed the template to originTabId; keep its inactive frontend snapshot in sync.
          if (originTabId) {
            const words = countDocWords(bundle.document);
            setTabs((prev) =>
              prev.map((t) =>
                t.id === originTabId
                  ? {
                      ...t,
                      doc: bundle.document,
                      layout: bundle.layout,
                      filePath: null,
                      dirty: false,
                      selectedBlockIndex: 0,
                      initialWords: words,
                      currentWords: words,
                    }
                  : t
              )
            );
          }
          return;
        }
        if (opSeq !== docOpSeqRef.current) {
          return;
        }
        applyBundle(bundle);
        initialWordsRef.current = countDocWords(bundle.document);
        setCanUndo(false);
        setCanRedo(false);
        setFilePath(null);
        setDirty(false);
        setSelectedBlockIndex(0);
        setStatusMessage(`Created new screenplay from template "${templateId}".`);
      } catch (err) {
        setStatusMessage(`New template failed: ${String(err)}`);
      }
    });
  };

  const handleApplyFormatTemplate = async (templateId: string) => {
    if (!doc) return;
    const originTabId = latestRef.current.activeTabId;
    const opSeq = ++docOpSeqRef.current;
    await flushPendingDelta();
    if (opSeq !== docOpSeqRef.current || originTabId !== latestRef.current.activeTabId) return;
    try {
      const bundle = await invoke<DocumentBundle>("apply_format_template_cmd", {
        doc: null,
        templateId,
        tabId: originTabId || null,
        opToken: opSeq,
      });
      if (opSeq !== docOpSeqRef.current || originTabId !== latestRef.current.activeTabId) return;
      applyBundle(bundle);
      setCanUndo(true);
      setCanRedo(false);
      setDirty(true);
      setStatusMessage(
        language === "it"
          ? `Modello "${templateId}" applicato al copione corrente (${bundle.layout.total_pages} pagine).`
          : `Applied "${templateId}" format template to current script (${bundle.layout.total_pages} pages).`
      );
    } catch (err) {
      setStatusMessage(`Format template failed: ${String(err)}`);
    }
  };

  const openFromPath = async (picked: string) => {
    const originTabId = latestRef.current.activeTabId;
    const opSeq = ++docOpSeqRef.current;
    try {
      const lower = picked.toLowerCase();
      const cmd = resolveImportCommand(picked);
      const bundle = await invoke<DocumentBundle>(cmd, {
        path: picked,
        tabId: originTabId || null,
        opToken: opSeq,
      });
      if (opSeq !== docOpSeqRef.current || originTabId !== latestRef.current.activeTabId) return;
      applyBundle(bundle);
      initialWordsRef.current = countDocWords(bundle.document);
      setCanUndo(false);
      setCanRedo(false);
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

  // Native Tauri v2 OS Drag & Drop (and macOS Finder Open With) across the entire studio window
  const dropInFlightRef = useRef(false);
  const dropHandlerRef = useRef<(paths: string[]) => Promise<void>>(async () => {});
  dropHandlerRef.current = async (paths: string[]) => {
    if (dropInFlightRef.current) return;
    const valid = paths.filter(isSupportedScriptPath).slice(0, 12);
    if (valid.length === 0) {
      setStatusMessage(
        language === "it"
          ? "Formato file non supportato. Trascina .fdx, .fdr, .fadein, .osf, .highland, .fountain, .pdf, .docx o .rtf."
          : "Unsupported file format. Drop .fdx, .fdr, .fadein, .osf, .highland, .fountain, .pdf, .docx, or .rtf."
      );
      return;
    }
    dropInFlightRef.current = true;
    try {
      await flushPendingDelta();
      setShowWelcomeHub(false);

      // Only replace the current tab when it is truly clean & untitled — NEVER discard unsaved edits!
      const replaceCurrent = !dirty && !filePath;
      let workingTabs = snapshotCurrentIntoTabs(tabsRef.current);
      let lastActivatedTab: ScriptTab | null = null;
      const MAX_OPEN_TABS = 16;

      for (let i = 0; i < valid.length; i++) {
        const picked = valid[i];
        const existing = workingTabs.find((t) => t.filePath && isSameFilePath(t.filePath, picked));
        if (existing) {
          lastActivatedTab = existing;
          continue;
        }
        if (!(i === 0 && replaceCurrent && activeTabId) && workingTabs.length >= MAX_OPEN_TABS) {
          setStatusMessage(
            language === "it"
              ? `Limite massimo di ${MAX_OPEN_TABS} schede aperte raggiunto.`
              : `Maximum of ${MAX_OPEN_TABS} open tabs reached.`
          );
          break;
        }

        const lower = picked.toLowerCase();
        const cmd = resolveImportCommand(picked);
        const isFdx = lower.endsWith(".fdx");

        if (i === 0 && replaceCurrent && activeTabId) {
          try {
            const bundle = await invoke<DocumentBundle>(cmd, { path: picked, tabId: activeTabId });
            const words = countDocWords(bundle.document);
            const replacedTab: ScriptTab = {
              id: activeTabId,
              doc: bundle.document,
              layout: bundle.layout,
              filePath: isFdx ? picked : null,
              dirty: !isFdx,
              selectedBlockIndex: 0,
              initialWords: words,
              currentWords: words,
            };
            workingTabs = workingTabs.map((t) => (t.id === activeTabId ? replacedTab : t));
            if (!workingTabs.some((t) => t.id === activeTabId)) {
              workingTabs = [...workingTabs, replacedTab];
            }
            lastActivatedTab = replacedTab;
            setStatusMessage(
              `${isFdx ? "Opened" : "Imported"} ${picked} (${bundle.layout.total_pages} pages).`
            );
          } catch (err) {
            setStatusMessage(`Open failed: ${String(err)}`);
          }
        } else {
          const newTabId = crypto.randomUUID();
          try {
            const bundle = await invoke<DocumentBundle>(cmd, { path: picked, tabId: newTabId });
            const words = countDocWords(bundle.document);
            const newTab: ScriptTab = {
              id: newTabId,
              doc: bundle.document,
              layout: bundle.layout,
              filePath: isFdx ? picked : null,
              dirty: !isFdx,
              selectedBlockIndex: 0,
              initialWords: words,
              currentWords: words,
            };
            workingTabs = [...workingTabs, newTab];
            lastActivatedTab = newTab;
            setStatusMessage(`Opened in new tab: ${picked} (${bundle.layout.total_pages} pages).`);
          } catch (err) {
            setStatusMessage(`Open in new tab failed: ${String(err)}`);
          }
        }
      }

      if (lastActivatedTab) {
        tabsRef.current = workingTabs;
        activateTabEntry(lastActivatedTab, workingTabs);
        invoke<string[]>("list_recent_files").then(setRecentFiles).catch(() => {});
      }
    } finally {
      dropInFlightRef.current = false;
    }
  };

  useEffect(() => {
    let disposed = false;
    let unlistenDrop: (() => void) | null = null;
    let unlistenOsOpen: (() => void) | null = null;
    const clearDragOverlay = () => setIsDragOver(false);
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setIsDragOver(false);
    };
    window.addEventListener("blur", clearDragOverlay);
    window.addEventListener("keydown", onKeyDown);

    try {
      const webview = getCurrentWebview();
      webview
        .onDragDropEvent((event) => {
          if (disposed) return;
          if (event.payload.type === "enter" || event.payload.type === "over") {
            setIsDragOver(true);
          } else if (event.payload.type === "leave") {
            setIsDragOver(false);
          } else if (event.payload.type === "drop") {
            setIsDragOver(false);
            if (event.payload.paths && event.payload.paths.length > 0) {
              void dropHandlerRef.current(event.payload.paths);
            }
          }
        })
        .then((fn) => {
          if (disposed) {
            fn();
          } else {
            unlistenDrop = fn;
          }
        })
        .catch(() => {});

      listen<string[]>("os-open-files", (event) => {
        if (disposed) return;
        if (Array.isArray(event.payload) && event.payload.length > 0) {
          void dropHandlerRef.current(event.payload);
        }
      })
        .then((fn) => {
          if (disposed) {
            fn();
          } else {
            unlistenOsOpen = fn;
          }
        })
        .catch(() => {});
    } catch {
      // Browser preview without Tauri webview
    }
    return () => {
      disposed = true;
      window.removeEventListener("blur", clearDragOverlay);
      window.removeEventListener("keydown", onKeyDown);
      if (unlistenDrop) unlistenDrop();
      if (unlistenOsOpen) unlistenOsOpen();
    };
  }, []);

  const handleOpenFdx = () => {
    guardUnsaved("openingAnotherFileAction", async () => {
      const picked = await open({
        multiple: false,
        filters: [
          {
            name: "Screenplay Files (.fdx, .fdr, .fadein, .highland, .fountain, .pdf, .docx, .rtf)",
            extensions: [
              "fdx",
              "fdr",
              "fdt",
              "fadein",
              "osf",
              "highland",
              "fountain",
              "pdf",
              "docx",
              "rtf",
            ],
          },
          { name: "Screenplay (.fdx)", extensions: ["fdx"] },
          { name: "Fade In Pro (.fadein, .osf)", extensions: ["fadein", "osf"] },
          { name: "Highland (.highland)", extensions: ["highland"] },
          { name: "Legacy Final Draft 5–7 (.fdr, .fdt)", extensions: ["fdr", "fdt"] },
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

  const safeDefaultFilename = (rawTitle: string | undefined, suffix: string) => {
    const clean = (rawTitle || "screenplay")
      .replace(/[<>:"/\\|?*\u0000-\u001f]/g, "_")
      .replace(/\s+/g, " ")
      .trim()
      .slice(0, 80);
    return `${clean || "screenplay"}${suffix}`;
  };

  const handleSaveFdx = useCallback(
    async (forceSaveAs = false): Promise<boolean> => {
      const curDoc = latestRef.current.doc;
      if (!curDoc) return false;
      const savedTabId = latestRef.current.activeTabId;
      try {
        let target = forceSaveAs ? null : latestRef.current.filePath;
        if (!target) {
          const picked = await save({
            defaultPath: safeDefaultFilename(curDoc.title_page.title, ".fdx"),
            filters: [{ name: "Screenplay (.fdx)", extensions: ["fdx"] }],
          });
          if (!picked) return false;
          target = picked;
        }
        await dualSpellChainRef.current.catch(() => {});
        await flushPendingDelta();
        const saveEditGen = docEditGenRef.current;
        await invoke("save_fdx", {
          path: target,
          doc: null,
          tabId: savedTabId || null,
        });
        const noEditsDuringSave = docEditGenRef.current === saveEditGen;
        setTabs((prev) =>
          prev.map((t) =>
            t.id === savedTabId
              ? { ...t, filePath: target, dirty: noEditsDuringSave ? false : t.dirty }
              : t
          )
        );
        if (latestRef.current.activeTabId === savedTabId) {
          setFilePath(target);
          if (noEditsDuringSave) {
            setDirty(false);
          }
        }
        setStatusMessage(`Saved lossless .fdx to ${target}`);
        invoke<string[]>("list_recent_files").then(setRecentFiles).catch(() => {});
        return true;
      } catch (err) {
        setStatusMessage(`Save failed: ${String(err)}`);
        return false;
      }
    },
    [flushPendingDelta]
  );

  const handleExportPdfWithOptions = useCallback(
    async (options: PdfExportOptions): Promise<boolean | string> => {
      if (!doc) return false;
      if (options.watermark_text !== null) {
        setDefaultWatermark(options.watermark_text);
      }
      setDefaultEmbedUnicodePdf(options.embed_unicode_font);
      try {
        const picked = await save({
          defaultPath: safeDefaultFilename(doc.title_page.title, ".pdf"),
          filters: [{ name: "Cinema PDF (.pdf)", extensions: ["pdf"] }],
        });
        if (!picked) return false;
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
        return true;
      } catch (err) {
        const msg = typeof err === "string" ? err : String(err);
        setStatusMessage(`PDF export failed: ${msg}`);
        return msg;
      }
    },
    [doc, flushPendingDelta, setDefaultWatermark, setDefaultEmbedUnicodePdf]
  );

  const handleBatchExportPdf = useCallback(
    async (req: BatchPdfExportRequest): Promise<boolean | string> => {
      if (!doc || req.recipients.length === 0) return false;
      if (req.watermarkTemplate.trim()) {
        setDefaultBatchWatermarkTemplate(req.watermarkTemplate.trim());
      }
      setDefaultEmbedUnicodePdf(req.options.embed_unicode_font);
      try {
        const pickedDir = await open({
          directory: true,
          multiple: false,
          title:
            language === "it"
              ? "Scegli cartella per i PDF anti-leak"
              : "Choose output folder for Batch Watermarked PDFs",
        });
        if (!pickedDir || Array.isArray(pickedDir)) return false;
        await flushPendingDelta();
        const res = await invoke<BatchPdfExportResult>("export_batch_watermarked_pdfs_cmd", {
          outputDir: pickedDir,
          recipients: req.recipients,
          watermarkTemplate: req.watermarkTemplate,
          dateStamp: req.dateStamp,
          doc: null,
          options: req.options,
        });
        setStatusMessage(
          language === "it"
            ? `Esportati ${res.exportedCount} PDF anti-leak filigranati in ${res.outputDir}`
            : `Exported ${res.exportedCount} individualized anti-leak PDFs to ${res.outputDir}`
        );
        return true;
      } catch (err) {
        const msg = typeof err === "string" ? err : String(err);
        setStatusMessage(`Batch PDF export failed: ${msg}`);
        return msg;
      }
    },
    [doc, language, flushPendingDelta, setDefaultBatchWatermarkTemplate, setDefaultEmbedUnicodePdf]
  );

  const handleBatchCastSidesExport = useCallback(
    async (req: BatchCastSidesRequest): Promise<boolean | string> => {
      if (!doc || req.characters.length === 0) return false;
      setDefaultEmbedUnicodePdf(req.options.embed_unicode_font);
      try {
        const pickedDir = await open({
          directory: true,
          multiple: false,
          title:
            language === "it"
              ? "Scegli cartella per le Sides del Cast"
              : "Choose output folder for Batch Cast Sides PDFs",
        });
        if (!pickedDir || Array.isArray(pickedDir)) return false;
        await flushPendingDelta();
        const res = await invoke<BatchCastSidesExportResult>("export_batch_cast_sides_cmd", {
          outputDir: pickedDir,
          characters: req.characters,
          watermarkTemplate: req.watermarkTemplate,
          dateStamp: req.dateStamp,
          highlightActorDialogue: req.highlightActorDialogue,
          doc: null,
          options: req.options,
        });
        setStatusMessage(
          language === "it"
            ? `Esportate ${res.exportedCount} Sides PDF per il cast in ${res.outputDir}`
            : `Exported ${res.exportedCount} Cast Sides PDFs to ${res.outputDir}`
        );
        return true;
      } catch (err) {
        const msg = typeof err === "string" ? err : String(err);
        setStatusMessage(`Batch Cast Sides export failed: ${msg}`);
        return msg;
      }
    },
    [doc, language, flushPendingDelta, setDefaultEmbedUnicodePdf]
  );

  const handleSaveCurrentAsPreset = useCallback(
    async (name: string, setAsDefault: boolean): Promise<boolean> => {
      try {
        await flushPendingDelta();
        const updated = await invoke<UserSettings>("save_current_as_preset_cmd", {
          name,
          setAsDefault,
          doc: null,
        });
        if (Array.isArray(updated.custom_presets)) {
          setCustomPresets(updated.custom_presets);
        }
        if (typeof updated.default_template_id === "string") {
          setDefaultTemplateId(updated.default_template_id);
        }
        setStatusMessage(
          language === "it"
            ? `Preset "${name}" salvato${setAsDefault ? " e impostato come predefinito all'avvio" : ""}.`
            : `Saved preset "${name}"${setAsDefault ? " and set as startup default" : ""}.`
        );
        return true;
      } catch (err) {
        setStatusMessage(`Save preset failed: ${String(err)}`);
        return false;
      }
    },
    [language, flushPendingDelta, setCustomPresets, setDefaultTemplateId]
  );

  const handleDeleteCustomPreset = useCallback(
    async (presetId: string) => {
      try {
        const updated = await invoke<UserSettings>("delete_custom_preset_cmd", { presetId });
        if (Array.isArray(updated.custom_presets)) {
          setCustomPresets(updated.custom_presets);
        }
        if (typeof updated.default_template_id === "string") {
          setDefaultTemplateId(updated.default_template_id);
        }
        setStatusMessage(
          language === "it" ? "Preset personalizzato eliminato." : "Custom preset deleted."
        );
      } catch (err) {
        setStatusMessage(`Delete preset failed: ${String(err)}`);
      }
    },
    [language, setCustomPresets, setDefaultTemplateId]
  );

  const handleSetDefaultTemplate = useCallback(
    async (templateId: string) => {
      try {
        const updated = await invoke<UserSettings>("set_default_template_cmd", { templateId });
        if (typeof updated.default_template_id === "string") {
          setDefaultTemplateId(updated.default_template_id);
        }
        setStatusMessage(
          language === "it"
            ? "Modello predefinito all'avvio aggiornato! Tutte le nuove schede useranno questo formato."
            : "Startup default template updated! New scripts and tabs will use this format automatically."
        );
      } catch (err) {
        setStatusMessage(`Set default template failed: ${String(err)}`);
      }
    },
    [language, setDefaultTemplateId]
  );

  const handleExportPdf = useCallback(() => {
    setShowPdfModal(true);
  }, []);

  const handlePrint = useCallback(() => {
    window.print();
  }, []);

  const handleExportFountain = async () => {
    if (!doc) return;
    try {
      const picked = await save({
        defaultPath: safeDefaultFilename(doc.title_page.title, ".fountain"),
        filters: [{ name: "Fountain (.fountain)", extensions: ["fountain"] }],
      });
      if (!picked) return;
      await flushPendingDelta();
      await invoke("export_fountain_file", { path: picked, doc: null });
      setStatusMessage(`Exported Fountain to ${picked}`);
    } catch (err) {
      setStatusMessage(`Fountain export failed: ${String(err)}`);
    }
  };

  // Search matches across document blocks (computed in Rust screenplay-core only while Find bar is open!)
  const [searchMatches, setSearchMatches] = useState<number[]>([]);
  useEffect(() => {
    if (!showFindBar || !doc || !searchQuery.trim()) {
      setSearchMatches([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        await flushPendingDelta();
        const hits = await invoke<number[]>("search_blocks_cmd", {
          query: searchQuery,
          caseSensitive,
        });
        if (!cancelled) setSearchMatches(hits);
      } catch {
        if (!cancelled) setSearchMatches([]);
      }
    }, 50);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [showFindBar, doc, searchQuery, caseSensitive, flushPendingDelta]);

  const jumpToBlock = useCallback((blockIndex: number, caretPos?: number) => {
    setSelectedBlockIndex(blockIndex);
    const curLayout = latestRef.current.layout;
    if (curLayout) {
      for (const pg of curLayout.pages) {
        if (pg.lines.some((l) => l.block_index === blockIndex)) {
          setScrollToPageSignal({ pageLabel: pg.label, nonce: Date.now() });
          break;
        }
      }
    }
    setFocusCaretSignal({ blockIndex, caretPos, nonce: Date.now() });
  }, []);

  const jumpToSearchMatch = (delta: number) => {
    if (searchMatches.length === 0) return;
    const nextIdx =
      (searchMatchIdx + delta + searchMatches.length) % searchMatches.length;
    setSearchMatchIdx(nextIdx);
    jumpToBlock(searchMatches[nextIdx]);
  };

  const handleReplaceAll = async () => {
    if (!doc || !searchQuery.trim()) return;
    try {
      await flushPendingDelta();
      const res = await invoke<ReplaceResult>("replace_all_cmd", {
        doc: null,
        needle: searchQuery,
        replacement: replaceText,
        caseSensitive,
      });
      if (res.replaced_count > 0) {
        setCanUndo(true);
        setCanRedo(false);
        setDirty(true);
      }
      applyBundle(res.bundle);
      setStatusMessage(`Replaced ${res.replaced_count} occurrence(s) of "${searchQuery}".`);
    } catch (err) {
      setStatusMessage(`Replace All failed: ${String(err)}`);
    }
  };

  // Global keyboard shortcuts (Ctrl+S, Ctrl+E, Ctrl+Z, Ctrl+Y, Ctrl+F, Ctrl+H, Ctrl+T/W/Tab, F11)
  useKeyboardShortcuts({
    tabs,
    activeTabId,
    findInputRef,
    onToggleFocusMode: useCallback(() => setFocusMode((f) => !f), []),
    onSave: handleSaveFdx,
    onExportPdf: handleExportPdf,
    onPrint: handlePrint,
    onToggleCommandPalette: useCallback(() => setShowCommandPalette((v) => !v), []),
    onUndo: handleUndo,
    onRedo: handleRedo,
    onOpenFind: useCallback((withReplace: boolean) => {
      setShowFindBar(true);
      setShowReplaceRow(withReplace);
    }, []),
    onResetZoom: useCallback(() => setZoom(1.0), [setZoom]),
    onNewTab: handleNewTab,
    onCloseTab: handleCloseTab,
    onSelectTab: handleSelectTab,
  });

  const activeRevId = doc?.revisions.active ? doc.revisions.active_set_id : null;

  const handleUpdateParagraphText = (
    blockIndex: number,
    newText: string,
    overrideElementType?: ElementType
  ) => {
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
    const nextElementType = overrideElementType ?? blk.data.element_type;
    const updatedPara: Paragraph = {
      ...blk.data,
      element_type: nextElementType,
      revision_id: activeRevId ?? blk.data.revision_id,
      runs: newRuns,
      alternates: nextAlternates,
    };
    blocks[blockIndex] = { kind: "Paragraph", data: updatedPara };
    repaginateParagraphDelta(
      { ...doc, blocks },
      blockIndex,
      newRuns,
      overrideElementType ?? null,
      updatedPara.revision_id,
      overrideElementType === undefined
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

  const handlePasteRawText = async (blockIndex: number, rawText: string) => {
    if (!doc || !rawText.trim()) return;
    try {
      await flushPendingDelta();
      const res = await invoke<{
        bundle: DocumentBundle;
        target_block_index: number | null;
        pasted_count: number;
      }>("paste_screenplay_text_cmd", {
        doc: null,
        blockIndex,
        rawText,
      });
      if (res.pasted_count > 0) {
        setCanUndo(true);
        setCanRedo(false);
        applyBundle(res.bundle);
        setDirty(true);
        if (res.target_block_index !== null) {
          setSelectedBlockIndex(res.target_block_index);
          setFocusCaretSignal({ blockIndex: res.target_block_index, nonce: Date.now() });
        }
        setStatusMessage(`Pasted ${res.pasted_count} screenplay blocks.`);
      }
    } catch (err) {
      setStatusMessage(`Paste failed: ${String(err)}`);
    }
  };

  const handleDeleteBlockRange = (startIdx: number, endIdx: number) => {
    if (!doc) return;
    const lo = Math.max(0, Math.min(startIdx, endIdx));
    const hi = Math.min(doc.blocks.length - 1, Math.max(startIdx, endIdx));
    const removeCount = hi - lo + 1;
    const blocks = [...doc.blocks];
    blocks.splice(lo, removeCount);
    const replacement: ContentBlock[] = [];
    if (blocks.length === 0) {
      const fallback: ContentBlock = {
        kind: "Paragraph",
        data: makeParagraph("SceneHeading", "", activeRevId),
      };
      blocks.push(fallback);
      replacement.push(fallback);
    }
    const nextIdx = Math.min(lo, blocks.length - 1);
    setSelectedBlockIndex(nextIdx);
    repaginateSpliceDelta({ ...doc, blocks }, lo, removeCount, replacement, false);
    setStatusMessage(`Deleted ${removeCount} blocks.`);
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
    repaginate({ ...doc, blocks }, true);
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
    repaginateSpliceDelta({ ...doc, blocks }, blockIndex + 1, 0, [inserted], false);
  };

  const handleSplitParagraphAt = (blockIndex: number, splitPos: number, splitEnd?: number) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    const [leftRuns, afterStartRuns] = splitRunsAt(blk.data.runs, splitPos);
    const rightRuns =
      splitEnd !== undefined && splitEnd > splitPos
        ? splitRunsAt(afterStartRuns, splitEnd - splitPos)[1]
        : afterStartRuns;
    const leftBlk: ContentBlock = {
      kind: "Paragraph",
      data: { ...blk.data, runs: leftRuns },
    };
    const nextPara: Paragraph = {
      ...makeParagraph(blk.data.element_type, "", activeRevId),
      runs: rightRuns,
    };
    const rightBlk: ContentBlock = { kind: "Paragraph", data: nextPara };
    blocks.splice(blockIndex, 1, leftBlk, rightBlk);
    setSelectedBlockIndex(blockIndex + 1);
    setFocusCaretSignal({ blockIndex: blockIndex + 1, caretPos: 0, nonce: Date.now() });
    repaginateSpliceDelta({ ...doc, blocks }, blockIndex, 1, [leftBlk, rightBlk], false);
  };

  const handleMergeWithPrevious = (blockIndex: number) => {
    if (!doc || blockIndex <= 0) return;
    const blocks = [...doc.blocks];
    const prevBlk = blocks[blockIndex - 1];
    const curBlk = blocks[blockIndex];
    if (prevBlk?.kind !== "Paragraph" || curBlk?.kind !== "Paragraph") return;
    const mergePos = paragraphPlainText(prevBlk.data).length;
    const mergedBlk: ContentBlock = {
      kind: "Paragraph",
      data: {
        ...prevBlk.data,
        runs: concatRuns(prevBlk.data.runs, curBlk.data.runs),
      },
    };
    blocks.splice(blockIndex - 1, 2, mergedBlk);
    setSelectedBlockIndex(blockIndex - 1);
    setFocusCaretSignal({
      blockIndex: blockIndex - 1,
      caretPos: mergePos,
      nonce: Date.now(),
    });
    repaginateSpliceDelta({ ...doc, blocks }, blockIndex - 1, 2, [mergedBlk], false);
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
    repaginateSpliceDelta({ ...doc, blocks }, blockIndex, 1, [], false);
  };

  const handleTogglePageBreak = (blockIndex: number) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    const updatedBlk: ContentBlock = {
      kind: "Paragraph",
      data: { ...blk.data, starts_new_page: !blk.data.starts_new_page },
    };
    blocks[blockIndex] = updatedBlk;
    repaginateSpliceDelta({ ...doc, blocks }, blockIndex, 1, [updatedBlk], false);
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
    repaginateSpliceDelta({ ...doc, blocks }, blockIndex + 1, 0, [dual], false);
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
    const updatedDual: ContentBlock = {
      kind: "DualDialogue",
      data: { ...blk.data, [side]: col },
    };
    blocks[blockIndex] = updatedDual;
    repaginateSpliceDelta({ ...doc, blocks }, blockIndex, 1, [updatedDual], true);
  };

  const handleAddNote = (blockIndex: number, note: ScriptNote) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    const updatedBlk: ContentBlock = {
      kind: "Paragraph",
      data: { ...blk.data, notes: [...blk.data.notes, note] },
    };
    blocks[blockIndex] = updatedBlk;
    repaginateSpliceDelta({ ...doc, blocks }, blockIndex, 1, [updatedBlk], false);
  };

  const handleDeleteNote = (blockIndex: number, noteId: string) => {
    if (!doc) return;
    const blocks = [...doc.blocks];
    const blk = blocks[blockIndex];
    if (!blk || blk.kind !== "Paragraph") return;
    const updatedBlk: ContentBlock = {
      kind: "Paragraph",
      data: { ...blk.data, notes: blk.data.notes.filter((n) => n.id !== noteId) },
    };
    blocks[blockIndex] = updatedBlk;
    repaginateSpliceDelta({ ...doc, blocks }, blockIndex, 1, [updatedBlk], false);
  };

  const handleReorderScene = async (fromOrd: number, toOrd: number) => {
    if (!doc) return;
    try {
      await flushPendingDelta();
      const res = await invoke<ReorderResult>("reorder_scene_cmd", {
        doc: null,
        fromSceneOrd: fromOrd,
        toSceneOrd: toOrd,
      });
      setCanUndo(true);
      setCanRedo(false);
      applyBundle(res.bundle);
      setDirty(true);
      if (res.new_block_index !== null) {
        setSelectedBlockIndex(res.new_block_index);
      }
      setStatusMessage(`Moved scene #${fromOrd + 1} → #${toOrd + 1}.`);
    } catch (err) {
      setStatusMessage(`Reorder scene failed: ${String(err)}`);
    }
  };

  const handleToggleOmitScene = async (blockIndex: number) => {
    if (!doc) return;
    try {
      await flushPendingDelta();
      const bundle = await invoke<DocumentBundle>("toggle_omit_scene_cmd", {
        doc: null,
        blockIndex,
      });
      setCanUndo(true);
      setCanRedo(false);
      applyBundle(bundle);
      setDirty(true);
    } catch (err) {
      setStatusMessage(`Toggle omit scene failed: ${String(err)}`);
    }
  };

  const handleToggleLockPages = async () => {
    if (!doc) return;
    try {
      await flushPendingDelta();
      const nextLock = !doc.locked_pages.pages_locked;
      const bundle = await invoke<DocumentBundle>("toggle_lock_pages", {
        doc: null,
        lock: nextLock,
      });
      setCanUndo(true);
      setCanRedo(false);
      applyBundle(bundle);
      setDirty(true);
      setStatusMessage(
        nextLock
          ? "Pages LOCKED — overflows will generate A-Pages (e.g. 42A) without shifting Page 43."
          : "Pages UNLOCKED — dynamic pagination restored."
      );
    } catch (err) {
      setStatusMessage(`Toggle lock pages failed: ${String(err)}`);
    }
  };

  const handleLockScenes = async () => {
    if (!doc) return;
    try {
      await flushPendingDelta();
      const bundle = await invoke<DocumentBundle>("lock_scene_numbers", { doc: null });
      setCanUndo(true);
      setCanRedo(false);
      applyBundle(bundle);
      setDirty(true);
      setStatusMessage("Scene numbers numbered & locked.");
    } catch (err) {
      setStatusMessage(`Lock scene numbers failed: ${String(err)}`);
    }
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
    try {
      await flushPendingDelta();
      const rep = await invoke<ProductionReports>("get_reports", { doc: null });
      setReports(rep);
    } catch (err) {
      setStatusMessage(`Reports failed: ${String(err)}`);
    }
  };

  const handleExportReportCsv = async (
    section: "scenes" | "characters" | "locations" | "revisions"
  ) => {
    if (!doc) return;
    try {
      const picked = await save({
        defaultPath: safeDefaultFilename(doc.title_page.title, `_${section}.csv`),
        filters: [{ name: "CSV Spreadsheet (.csv)", extensions: ["csv"] }],
      });
      if (!picked) return;
      await flushPendingDelta();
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
    const originTabId = latestRef.current.activeTabId;
    const opSeq = ++docOpSeqRef.current;
    const picked = await open({
      multiple: false,
      filters: [
        { name: "Previous Draft (.fdx, .fountain, .docx)", extensions: ["fdx", "fountain", "docx"] },
      ],
    });
    if (!picked || typeof picked !== "string") return;
    if (opSeq !== docOpSeqRef.current || originTabId !== latestRef.current.activeTabId) return;
    try {
      await flushPendingDelta();
      const report = await invoke<ScriptDiffReport>("compute_script_diff_cmd", {
        doc: null,
        baselinePath: picked,
      });
      if (opSeq !== docOpSeqRef.current || originTabId !== latestRef.current.activeTabId) return;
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
    try {
      const picked = await save({
        defaultPath: safeDefaultFilename(doc.title_page.title, "_diff.pdf"),
        filters: [{ name: "PDF Document (.pdf)", extensions: ["pdf"] }],
      });
      if (!picked) return;
      await flushPendingDelta();
      await invoke("export_diff_pdf_cmd", {
        doc: null,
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
    const originTabId = latestRef.current.activeTabId;
    const opSeq = ++docOpSeqRef.current;
    try {
      await flushPendingDelta();
      if (opSeq !== docOpSeqRef.current || originTabId !== latestRef.current.activeTabId) return;
      if (diffState.baselinePath.toLowerCase().endsWith(".fdx")) {
        const res = await invoke<CompareResult>("compare_with_fdx", {
          doc: null,
          baselinePath: diffState.baselinePath,
          opToken: opSeq,
        });
        if (opSeq !== docOpSeqRef.current || originTabId !== latestRef.current.activeTabId) return;
        applyBundle(res.bundle);
        setCanUndo(true);
        setCanRedo(false);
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
    try {
      const picked = await save({
        defaultPath: safeDefaultFilename(doc.title_page.title, ".docx"),
        filters: [{ name: "Microsoft Word (.docx)", extensions: ["docx"] }],
      });
      if (!picked) return;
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

  const pushMetaUndo = () => {
    setCanUndo(true);
    setCanRedo(false);
  };

  const handleUpdateBeats = useCallback((beats: BeatCard[]) => {
    docEditGenRef.current += 1;
    pushMetaUndo();
    setDoc((prev) => (prev ? { ...prev, beats } : prev));
    setDirty(true);
    const bslot = pendingBeatsMetaRef.current;
    bslot.beats = beats;
    if (bslot.timer !== null) {
      window.clearTimeout(bslot.timer);
    }
    bslot.timer = window.setTimeout(() => {
      bslot.timer = null;
      const toSend = bslot.beats;
      bslot.beats = null;
      if (!toSend) return;
      invoke("update_doc_meta", {
        beats: toSend,
        beatConnections: null,
        beatBoardTemplate: null,
        characterHighlights: null,
        outlineGroups: null,
        bookmarks: null,
        tags: null,
      }).catch(() => {});
    }, 250);
  }, []);

  const handleUpdateBeatConnections = (beatConnections: BeatConnection[]) => {
    pushMetaUndo();
    setDoc((prev) => (prev ? { ...prev, beat_connections: beatConnections } : prev));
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
    pushMetaUndo();
    setDoc((prev) => (prev ? { ...prev, beat_board_template: beatBoardTemplate } : prev));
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
    const curDoc = docRef.current;
    if (!curDoc) return;
    const key = character.toUpperCase();
    const nextMap: Record<string, string> = { ...(curDoc.character_highlights ?? {}) };
    if (colorHex) {
      nextMap[key] = colorHex;
    } else {
      delete nextMap[key];
    }
    setDoc((prev) => (prev ? { ...prev, character_highlights: nextMap } : prev));
    pushMetaUndo();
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
    pushMetaUndo();
    setDoc((prev) => (prev ? { ...prev, outline_groups: outlineGroups } : prev));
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
    pushMetaUndo();
    setDoc((prev) => (prev ? { ...prev, bookmarks } : prev));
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
    pushMetaUndo();
    setDoc((prev) => (prev ? { ...prev, tags } : prev));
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
    setDoc((prev) => {
      if (!prev) return prev;
      const blocks = [...prev.blocks];
      const blk = blocks[blockIndex];
      if (!blk || blk.kind !== "Paragraph") return prev;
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
      return { ...prev, blocks };
    });
    pushMetaUndo();
    setSceneColorsVersion((v) => v + 1);
    setDirty(true);
    invoke("set_scene_color_cmd", { blockIndex, color: colorHex }).catch(() => {});
  };

  const handleExportBreakdown = async (format: "csv" | "sex") => {
    if (!doc) return;
    const ext = format === "sex" ? "sex" : "csv";
    try {
      const picked = await save({
        defaultPath: safeDefaultFilename(doc.title_page.title, `_breakdown.${ext}`),
        filters: [
          format === "sex"
            ? { name: "Movie Magic Scheduling (.sex)", extensions: ["sex", "xml"] }
            : { name: "StudioBinder / Excel CSV (.csv)", extensions: ["csv"] },
        ],
      });
      if (!picked) return;
      await flushPendingDelta();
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

  const handleAddAlternate = async (blockIndex: number) => {
    const originTabId = latestRef.current.activeTabId;
    await flushPendingDelta();
    if (originTabId !== latestRef.current.activeTabId) return;
    const curDoc = docRef.current;
    if (!curDoc) return;
    const blocks = [...curDoc.blocks];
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
    docEditGenRef.current += 1;
    setDoc({ ...curDoc, blocks });
    setDirty(true);
    setCanUndo(true);
    setCanRedo(false);
    try {
      await invoke("set_paragraph_alternates_cmd", {
        blockIndex,
        alternates: alts,
        activeAlternate: nextIdx,
      });
      if (originTabId !== latestRef.current.activeTabId) return;
      setStatusMessage(
        language === "it"
          ? `Creata battuta alternativa #${nextIdx + 1} (modifica liberamente e commuta con ◀ ▶).`
          : `Created alternate take #${nextIdx + 1} (edit freely and switch with ◀ ▶).`
      );
    } catch (err) {
      setStatusMessage(`Alternate take failed: ${String(err)}`);
    }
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
      active_alternate: alts.length <= 1 ? 0 : nextIdx,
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
      color: "#71717A",
    };
    handleUpdateBookmarks([...(doc.bookmarks ?? []), next]);
    setStatusMessage(
      language === "it" ? `Segnalibro "${label}" salvato.` : `Bookmarked "${label}".`
    );
  };

  const handleMergeDualDialogue = async (blockIndex: number) => {
    if (!doc) return;
    try {
      await flushPendingDelta();
      const res = await invoke<ReorderResult>("merge_dual_dialogue_cmd", { doc: null, blockIndex });
      if (res.new_block_index !== null) {
        setCanUndo(true);
        setCanRedo(false);
        applyBundle(res.bundle);
        setSelectedBlockIndex(res.new_block_index);
        setDirty(true);
        setStatusMessage("Merged two adjacent dialogue blocks into Dual Dialogue.");
      } else {
        setStatusMessage("Place cursor on a dialogue block followed immediately by another speaker.");
      }
    } catch (err) {
      setStatusMessage(`Merge Dual Dialogue failed: ${String(err)}`);
    }
  };

  const handleSplitDualDialogue = async (blockIndex: number) => {
    if (!doc) return;
    try {
      await flushPendingDelta();
      const res = await invoke<ReorderResult>("split_dual_dialogue_cmd", { doc: null, blockIndex });
      if (res.new_block_index !== null) {
        setCanUndo(true);
        setCanRedo(false);
        applyBundle(res.bundle);
        setSelectedBlockIndex(res.new_block_index);
        setDirty(true);
        setStatusMessage("Split Dual Dialogue back into sequential dialogue.");
      }
    } catch (err) {
      setStatusMessage(`Split Dual Dialogue failed: ${String(err)}`);
    }
  };

  const handleRenameCharacter = async (
    oldName: string,
    newName: string,
    alsoInBody: boolean
  ) => {
    if (!doc) return;
    try {
      await flushPendingDelta();
      const res = await invoke<ReplaceResult>("rename_character_cmd", {
        doc: null,
        oldName,
        newName,
        alsoInBody,
      });
      if (res.replaced_count > 0) {
        setCanUndo(true);
        setCanRedo(false);
        setDirty(true);
      }
      applyBundle(res.bundle);
      setStatusMessage(
        `SmartType: renamed "${oldName}" -> "${newName.toUpperCase()}" (${res.replaced_count} updates).`
      );
    } catch (err) {
      setStatusMessage(`Rename character failed: ${String(err)}`);
    }
  };

  const handleRenameLocation = async (oldLoc: string, newLoc: string) => {
    if (!doc) return;
    try {
      await flushPendingDelta();
      const res = await invoke<ReplaceResult>("rename_location_cmd", {
        doc: null,
        oldLoc,
        newLoc,
      });
      if (res.replaced_count > 0) {
        setCanUndo(true);
        setCanRedo(false);
        setDirty(true);
      }
      applyBundle(res.bundle);
      setStatusMessage(
        `SmartType: renamed location "${oldLoc}" -> "${newLoc.toUpperCase()}" (${res.replaced_count} scenes).`
      );
    } catch (err) {
      setStatusMessage(`Rename location failed: ${String(err)}`);
    }
  };

  const handleDeleteTextRange = async (
    startBlock: number,
    startOffset: number,
    endBlock: number,
    endOffset: number
  ) => {
    if (!doc) return;
    try {
      await flushPendingDelta();
      const res = await invoke<ReorderResult>("delete_text_range_cmd", {
        doc: null,
        startBlock,
        startOffset,
        endBlock,
        endOffset,
      });
      setCanUndo(true);
      setCanRedo(false);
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
    } catch (err) {
      setStatusMessage(`Delete range failed: ${String(err)}`);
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
    replacement: string,
    dualSide?: "left" | "right",
    dualParaIndex?: number
  ) => {
    const curDoc = docRef.current;
    if (!curDoc) return;
    const blk = curDoc.blocks[blockIndex];
    if (!blk) return;
    if (blk.kind === "DualDialogue" && dualSide && dualParaIndex !== undefined) {
      const originTabId = latestRef.current.activeTabId;
      dualSpellChainRef.current = dualSpellChainRef.current
        .catch(() => {})
        .then(async () => {
          await flushPendingDelta();
          if (originTabId !== latestRef.current.activeTabId) return;
          const latestDoc = docRef.current;
          if (!latestDoc) return;
          const latestBlk = latestDoc.blocks[blockIndex];
          if (!latestBlk || latestBlk.kind !== "DualDialogue") return;
          const col = [...latestBlk.data[dualSide]];
          const target = col[dualParaIndex];
          if (!target) return;
          const cur = paragraphPlainText(target);
          const next = cur.slice(0, start) + replacement + cur.slice(start + length);
          const revId = latestDoc.revisions.active ? latestDoc.revisions.active_set_id : null;
          col[dualParaIndex] = {
            ...target,
            revision_id: revId ?? target.revision_id,
            runs: applyTextEditPreservingStyles(target.runs, next, revId),
          };
          const updatedDual: ContentBlock = {
            kind: "DualDialogue",
            data: { ...latestBlk.data, [dualSide]: col },
          };
          const blocks = [...latestDoc.blocks];
          blocks[blockIndex] = updatedDual;
          await repaginateSpliceDelta({ ...latestDoc, blocks }, blockIndex, 1, [updatedDual], true);
        });
      return;
    }
    if (blk.kind !== "Paragraph") return;
    const cur = paragraphPlainText(blk.data);
    const next = cur.slice(0, start) + replacement + cur.slice(start + length);
    handleUpdateParagraphText(blockIndex, next);
  };

  const handleClearRevisions = async () => {
    if (!doc) return;
    const originTabId = latestRef.current.activeTabId;
    const opSeq = ++docOpSeqRef.current;
    try {
      await flushPendingDelta();
      if (opSeq !== docOpSeqRef.current || originTabId !== latestRef.current.activeTabId) return;
      const bundle = await invoke<DocumentBundle>("clear_revisions_cmd", {
        doc: null,
        tabId: originTabId || null,
        opToken: opSeq,
      });
      if (opSeq !== docOpSeqRef.current || originTabId !== latestRef.current.activeTabId) return;
      setCanUndo(true);
      setCanRedo(false);
      applyBundle(bundle);
      setDirty(true);
      setStatusMessage("Cleared all revision marks.");
    } catch (err) {
      setStatusMessage(`Clear revisions failed: ${String(err)}`);
    }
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

  const handleGenerateCalibration = () => {
    guardUnsaved("generatingBenchmarkAction", async () => {
        try {
          const picked = await save({
            defaultPath: "pagination_test_suite.fdx",
            filters: [{ name: "Screenplay (.fdx)", extensions: ["fdx"] }],
          });
          if (!picked) return;
          const bundle = await invoke<DocumentBundle>("generate_calibration_fdx", {
            path: picked,
          });
          applyBundle(bundle);
          initialWordsRef.current = countDocWords(bundle.document);
          setCanUndo(false);
          setCanRedo(false);
          setFilePath(picked);
          setDirty(false);
          setSelectedBlockIndex(0);
          setStatusMessage(
            `Generated pagination test script (${bundle.layout.total_pages} pages) at ${picked}`
          );
        } catch (err) {
          setStatusMessage(`Calibration generation failed: ${String(err)}`);
        }
      }
    );
  };

  const handleComparePdf = async () => {
    if (!doc) return;
    const picked = await open({
      multiple: false,
      filters: [{ name: "Reference Screenplay PDF", extensions: ["pdf"] }],
    });
    if (!picked || typeof picked !== "string") return;
    try {
      await flushPendingDelta();
      const rep = await invoke<CalibrationReport>("compare_with_fd_pdf", {
        doc: null,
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

  const handleSelectScene = useCallback((sc: SceneLayoutSummary) => {
    setViewMode("script");
    setSelectedBlockIndex(sc.block_index);
    setScrollToPageSignal({ pageLabel: sc.start_page, nonce: Date.now() });
    setFocusCaretSignal({ blockIndex: sc.block_index, caretPos: 0, nonce: Date.now() });
  }, []);

  const cyclePaperTheme = useCallback(() => {
    setPaperTheme((t) => (t === "white" ? "warm" : t === "warm" ? "night" : "white"));
  }, [setPaperTheme]);

  // Stable scene-color map for React.memo(Navigator) — only recomputes when scene colors or scene list change!
  const sceneColorsMap = useMemo(() => {
    const map: Record<number, string> = {};
    const curDoc = docRef.current;
    const scList = layout?.scenes;
    if (!curDoc || !scList) return map;
    for (const sc of scList) {
      const blk = curDoc.blocks[sc.block_index];
      const col = blk?.kind === "Paragraph" ? blk.data.scene_properties?.color : null;
      if (col) map[sc.block_index] = col;
    }
    return map;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sceneColorsVersion, layout?.scenes]);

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

  const { revisedPageCount, revisionPageCounts } = useMemo(() => {
    if (!layout || !showPdfModal) {
      return { revisedPageCount: 0, revisionPageCounts: {} as Record<number, number> };
    }
    let revTotal = 0;
    const counts: Record<number, number> = {};
    for (const pg of layout.pages) {
      if (pg.has_revisions) revTotal += 1;
      for (const rid of pg.revision_ids ?? []) {
        counts[rid] = (counts[rid] ?? 0) + 1;
      }
    }
    return { revisedPageCount: revTotal, revisionPageCounts: counts };
  }, [layout, showPdfModal]);

  const paletteCommands: PaletteCommand[] = useMemo(() => {
    if (!showCommandPalette) return [];
    return [
      { id: "new", label: t(language, "newScript") + " (Templates)", run: handleNew },
      {
        id: "switchtpl",
        label:
          language === "it"
            ? "Cambia Modello di Formattazione (Film / TV Drama / Sitcom / Teatro...)"
            : "Switch Format Template (Feature / 1-Hour TV Drama / Sitcom / Stageplay...)",
        run: () => setTemplateModalMode("apply"),
      },
      {
        id: "welcomehub",
        label: language === "it" ? "Apri Welcome Hub" : "Open Welcome Hub",
        run: () => setShowWelcomeHub(true),
      },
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
      {
        id: "open",
        label: t(language, "open") + " (.fdx / .fdr / .docx / .rtf / .pdf / .fountain)",
        run: handleOpenFdx,
      },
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
      { id: "timeline", label: `${t(language, "scriptView")} / ${t(language, "timelineTitle")}`, run: () => setViewMode((v) => (v === "timeline" ? "script" : "timeline")) },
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
      ...UI_LANGUAGES.map((item) => ({
        id: `lang-${item.code}`,
        label: `${t(language, "languageLabel")}: ${item.nativeName} (${item.shortLabel})`,
        run: () => setLanguage(item.code),
      })),
      {
        id: "updates",
        label: t(language, "checkForUpdates"),
        run: () => {
          void handleCheckForUpdates(false);
        },
      },
    ];
    // Rebuilt lazily only when Command Palette is open
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [showCommandPalette, language, uiTheme, paperTheme]);

  const checkingUpdateRef = useRef(false);
  const handleCheckForUpdates = useCallback(async (silent = false) => {
    if (!silent) {
      setShowUpdateModal(true);
      setUpdateError(null);
    }
    if (checkingUpdateRef.current) return;
    checkingUpdateRef.current = true;
    setCheckingUpdate(true);
    try {
      const info = await invoke<AppUpdateInfo>("check_for_update_cmd");
      setUpdateInfo(info);
      setUpdateError(null);
    } catch (err) {
      if (!silent) {
        setUpdateError(String(err));
      }
    } finally {
      checkingUpdateRef.current = false;
      setCheckingUpdate(false);
    }
  }, []);

  const handleInstallUpdate = useCallback(async () => {
    if (installingUpdate) return;
    setInstallingUpdate(true);
    setUpdateError(null);
    setUpdateProgress({ phase: "downloading", downloaded: 0, total: null });
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await listen<UpdateProgressEvent>("updater-progress", (ev) => {
        setUpdateProgress(ev.payload);
      });
      await invoke("install_update_cmd");
    } catch (err) {
      setUpdateError(String(err));
      setInstallingUpdate(false);
    } finally {
      if (unlisten) unlisten();
    }
  }, [installingUpdate]);

  // Silent, non-blocking background update check 4s after launch (offline-safe)
  useEffect(() => {
    const timer = window.setTimeout(() => {
      void handleCheckForUpdates(true);
    }, 4000);
    return () => window.clearTimeout(timer);
  }, [handleCheckForUpdates]);

  // Stable callbacks so React.memo on PageLinesLayer, Navigator, InspectorPanel, SplitViewPane,
  // RightToolRail, StatusBar, and TabBar actually skips untouched subtrees on every keystroke!
  const handleOpenNotesForBlock = useCallback((idx: number) => {
    setSelectedBlockIndex(idx);
    setInspectorTab("notes");
  }, []);

  const handleZoomDelta = useCallback(
    (delta: number) => {
      setZoom((z) => Math.max(0.6, Math.min(1.6, +(z + delta).toFixed(2))));
    },
    [setZoom]
  );

  const handleZoomOut = useCallback(
    () => setZoom((z) => Math.max(0.6, +(z - 0.1).toFixed(1))),
    [setZoom]
  );

  const handleZoomIn = useCallback(
    () => setZoom((z) => Math.min(1.6, +(z + 0.1).toFixed(1))),
    [setZoom]
  );

  const handleToggleTypewriter = useCallback(
    () => setTypewriterMode((v) => !v),
    [setTypewriterMode]
  );

  const handleToggleInspectorTab = useCallback(
    (tab: "notes" | "tuner" | "highlight" | "breakdown") => {
      setInspectorTab((cur) => (cur === tab ? null : tab));
    },
    [setInspectorTab]
  );

  const handleCloseInspector = useCallback(() => setInspectorTab(null), [setInspectorTab]);

  const handleOpenSpellcheckModal = useCallback(() => setShowSpellcheckModal(true), []);

  const handleCycleSplitPaneMode = useCallback(() => {
    setSplitMode((m) => (m === "script" ? "beats" : m === "beats" ? "cards" : "script"));
  }, []);

  const handleCloseSplitPane = useCallback(() => setSplitMode("none"), []);

  // Ref-bridged stable callbacks so React.memo(StudioHeader) & React.memo(Navigator) skip 100% of typing re-renders!
  const uiHandlersRef = useRef({
    handleNew,
    handleOpenFdx,
    handleOpenBackups,
    handleExportDocx,
    handleExportFountain,
    handleToggleRevisionMode,
    handleCompareDraft,
    handleToggleLockPages,
    handleLockScenes,
    handleOpenReports,
    handleExportBreakdown,
    handleCheckForUpdates,
    handleReorderScene,
    handleToggleOmitScene,
    handleSetSceneColor,
    handleUpdateOutlineGroups,
    handleUpdateBookmarks,
  });
  uiHandlersRef.current = {
    handleNew,
    handleOpenFdx,
    handleOpenBackups,
    handleExportDocx,
    handleExportFountain,
    handleToggleRevisionMode,
    handleCompareDraft,
    handleToggleLockPages,
    handleLockScenes,
    handleOpenReports,
    handleExportBreakdown,
    handleCheckForUpdates,
    handleReorderScene,
    handleToggleOmitScene,
    handleSetSceneColor,
    handleUpdateOutlineGroups,
    handleUpdateBookmarks,
  };

  const stableUi = useMemo(
    () => ({
      toggleNavigator: () => setShowNavigator((v) => !v),
      cycleSplitMode: () => {
        setViewMode("script");
        setSplitMode((m) =>
          m === "none" ? "script" : m === "script" ? "beats" : m === "beats" ? "cards" : "none"
        );
      },
      selectActiveRevisionSet: (setId: number) => {
        const curDoc = docRef.current;
        if (!curDoc) return;
        repaginate({
          ...curDoc,
          revisions: { ...curDoc.revisions, active_set_id: setId },
        });
      },
      toggleFindBar: () => {
        setShowFindBar((v) => !v);
        requestAnimationFrame(() => findInputRef.current?.focus());
      },
      openFindBar: () => {
        setShowFindBar(true);
        requestAnimationFrame(() => findInputRef.current?.focus());
      },
      onNew: () => uiHandlersRef.current.handleNew(),
      onOpenFdx: () => uiHandlersRef.current.handleOpenFdx(),
      onOpenBackups: () => void uiHandlersRef.current.handleOpenBackups(),
      onExportDocx: () => void uiHandlersRef.current.handleExportDocx(),
      onExportFountain: () => void uiHandlersRef.current.handleExportFountain(),
      openSpellcheck: () => setShowSpellcheckModal(true),
      openSmartType: () => setShowSmartTypeModal(true),
      openTitlePage: () => setShowTitleModal(true),
      openFormatTemplates: () => setTemplateModalMode("apply"),
      openPageLayout: () => setShowLayoutModal(true),
      openElementSettings: () => setShowElementSettingsModal(true),
      openHeaderFooter: () => setShowHeaderFooterModal(true),
      onToggleRevisionMode: () => uiHandlersRef.current.handleToggleRevisionMode(),
      openRevisionManager: () => setShowRevisionModal(true),
      onCompareDraft: () => void uiHandlersRef.current.handleCompareDraft(),
      onToggleLockPages: () => void uiHandlersRef.current.handleToggleLockPages(),
      onLockScenes: () => void uiHandlersRef.current.handleLockScenes(),
      openBreakdown: () => setInspectorTab("breakdown"),
      onOpenReports: () => void uiHandlersRef.current.handleOpenReports(),
      onExportBreakdown: (fmt: "csv" | "sex") => void uiHandlersRef.current.handleExportBreakdown(fmt),
      openCalibration: () => setShowCalibration(true),
      openCommandPalette: () => setShowCommandPalette(true),
      toggleTheme: () => setUiTheme((u) => (u === "dark" ? "light" : "dark")),
      enterFocusMode: () => setFocusMode(true),
      checkForUpdates: () => {
        if (latestRef.current.updateInfo?.available) {
          setShowUpdateModal(true);
        } else {
          void uiHandlersRef.current.handleCheckForUpdates(false);
        }
      },
      openWelcomeHub: () => {
        invoke<string[]>("list_recent_files").then(setRecentFiles).catch(() => {});
        setShowWelcomeHub(true);
      },
      onReorderScene: (a: number, b: number) => void uiHandlersRef.current.handleReorderScene(a, b),
      onToggleOmitScene: (bi: number) => void uiHandlersRef.current.handleToggleOmitScene(bi),
      onSetSceneColor: (bi: number, c: string | null) =>
        uiHandlersRef.current.handleSetSceneColor(bi, c),
      onUpdateOutlineGroups: (g: OutlineGroup[]) =>
        uiHandlersRef.current.handleUpdateOutlineGroups(g),
      onUpdateBookmarks: (bm: Bookmark[]) => uiHandlersRef.current.handleUpdateBookmarks(bm),
    }),
    [repaginate, setShowNavigator, setUiTheme]
  );

  const handleJumpToBlockInScript = useCallback(
    (idx: number) => {
      setViewMode("script");
      jumpToBlock(idx);
    },
    [jumpToBlock]
  );

  const activeDocTitle = doc?.title_page.title ?? "";
  const activeTotalPages = layout?.total_pages ?? 0;
  const tabBarItems = useMemo<TabBarItem[]>(() => {
    if (!doc || !layout) return [];
    return tabs.map((tab): TabBarItem => {
      const isCur = tab.id === activeTabId;
      const d = isCur ? doc : tab.doc;
      const fp = isCur ? filePath : tab.filePath;
      const isDirty = isCur ? dirty : tab.dirty;
      const pageCount = isCur ? activeTotalPages : tab.layout.total_pages;
      return {
        id: tab.id,
        label: tabDisplayLabel(fp, d, language),
        filePath: fp,
        pageCount,
        dirty: isDirty,
      };
    });
    // Recompute only when tab metadata, active title, active page count, dirty flag, or language changes
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tabs, activeTabId, activeDocTitle, activeTotalPages, filePath, dirty, language]);

  if (!doc || !layout) {
    return (
      <div className="app-shell" style={{ alignItems: "center", justifyContent: "center" }}>
        Loading Screenplay Rust Engine...
      </div>
    );
  }

  const sessionDelta = currentWords - (initialWordsRef.current ?? currentWords);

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
          revisionsActive={doc.revisions.active}
          activeRevisionSetId={doc.revisions.active_set_id}
          revisionSets={doc.revisions.sets}
          pagesLocked={doc.locked_pages.pages_locked}
          language={language}
          uiTheme={uiTheme}
          dirty={dirty}
          showNavigator={showNavigator}
          openMenu={openMenu}
          viewMode={viewMode}
          splitMode={splitMode}
          showFindBar={showFindBar}
          canUndo={canUndo}
          canRedo={canRedo}
          onToggleNavigator={stableUi.toggleNavigator}
          onSetOpenMenu={setOpenMenu}
          onSetViewMode={setViewMode}
          onCycleSplitMode={stableUi.cycleSplitMode}
          onSelectActiveRevisionSet={stableUi.selectActiveRevisionSet}
          onToggleFindBar={stableUi.toggleFindBar}
          onOpenFindBar={stableUi.openFindBar}
          onNew={stableUi.onNew}
          onNewTab={handleNewTab}
          onOpenFdx={stableUi.onOpenFdx}
          onOpenInNewTab={handleOpenInNewTab}
          onOpenBackups={stableUi.onOpenBackups}
          onSave={handleSaveFdx}
          onExportPdf={handleExportPdf}
          onExportDocx={stableUi.onExportDocx}
          onExportFountain={stableUi.onExportFountain}
          onPrint={handlePrint}
          onUndo={handleUndo}
          onRedo={handleRedo}
          onOpenSpellcheck={stableUi.openSpellcheck}
          onOpenSmartType={stableUi.openSmartType}
          onOpenTitlePage={stableUi.openTitlePage}
          onOpenFormatTemplates={stableUi.openFormatTemplates}
          onOpenPageLayout={stableUi.openPageLayout}
          onOpenElementSettings={stableUi.openElementSettings}
          onOpenHeaderFooter={stableUi.openHeaderFooter}
          onToggleRevisionMode={stableUi.onToggleRevisionMode}
          onOpenRevisionManager={stableUi.openRevisionManager}
          onCompareDraft={stableUi.onCompareDraft}
          onToggleLockPages={stableUi.onToggleLockPages}
          onLockScenes={stableUi.onLockScenes}
          onOpenBreakdown={stableUi.openBreakdown}
          onOpenReports={stableUi.onOpenReports}
          onExportBreakdown={stableUi.onExportBreakdown}
          onOpenCalibration={stableUi.openCalibration}
          onOpenCommandPalette={stableUi.openCommandPalette}
          onToggleTheme={stableUi.toggleTheme}
          onEnterFocusMode={stableUi.enterFocusMode}
          onSelectLanguage={setLanguage}
          availableUpdateVersion={updateInfo?.available && updateInfo.version ? updateInfo.version : null}
          onCheckForUpdates={stableUi.checkForUpdates}
          onOpenWelcomeHub={stableUi.openWelcomeHub}
        />
      )}

      {/* Multi-Document Studio Tab Bar */}
      {!focusMode && tabs.length > 0 && (
        <TabBar
          tabs={tabBarItems}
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
              placeholder={t(language, "findPlaceholder")}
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
              {t(language, "prev")}
            </button>
            <button className="btn" onClick={() => jumpToSearchMatch(1)}>
              {t(language, "next")}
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
              {showReplaceRow ? t(language, "hideReplace") : t(language, "replaceBtn")}
            </button>
            <button
              className="btn"
              onClick={() => setShowFindBar(false)}
              title={t(language, "close")}
              aria-label={t(language, "close")}
            >
              <X size={13} />
            </button>
          </div>

          {showReplaceRow && (
            <div className="find-row" style={{ marginTop: 6 }}>
              <span style={{ fontSize: 11, color: "var(--text-muted)", width: 13 }}>→</span>
              <input
                className="search-input"
                style={{ width: 230 }}
                placeholder={t(language, "replacePlaceholder")}
                value={replaceText}
                onChange={(e) => setReplaceText(e.target.value)}
              />
              <button
                className="btn primary"
                disabled={!searchQuery.trim()}
                onClick={handleReplaceAll}
              >
                {t(language, "replaceAll")} ({searchMatches.length})
              </button>
            </div>
          )}
        </div>
      )}

      {/* Main Workspace */}
      <div className="workspace">
        {!focusMode && showNavigator && (
          <Navigator
            docRef={docRef}
            blockCount={doc.blocks.length}
            scenes={layout.scenes}
            sceneColors={sceneColorsMap}
            outlineGroups={doc.outline_groups}
            bookmarks={doc.bookmarks}
            language={language}
            selectedBlockIndex={selectedBlockIndex}
            onSelectScene={handleSelectScene}
            onJumpToBlock={handleJumpToBlockInScript}
            onReorderScene={stableUi.onReorderScene}
            onToggleOmitScene={stableUi.onToggleOmitScene}
            onSetSceneColor={stableUi.onSetSceneColor}
            onUpdateOutlineGroups={stableUi.onUpdateOutlineGroups}
            onUpdateBookmarks={stableUi.onUpdateBookmarks}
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
              onFlushPendingDelta={flushPendingDelta}
              onStatusMessage={setStatusMessage}
            />
          </Suspense>
        ) : viewMode === "timeline" ? (
          <Suspense fallback={<div className="editor-loading" />}>
            <TimelineView
              doc={doc}
              layout={layout}
              language={language}
              selectedBlockIndex={selectedBlockIndex}
              onOpenSceneInScript={handleSelectScene}
              onReorderScene={handleReorderScene}
              onSetSceneColor={handleSetSceneColor}
              onJumpToBlock={handleJumpToBlockInScript}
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
            onPasteRawText={handlePasteRawText}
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
            onOpenNotesForBlock={handleOpenNotesForBlock}
            spellcheckEnabled={spellcheckAvailable && spellcheckEnabled && !showWelcomeHub}
            spellcheckLanguage={spellcheckLanguage}
            customDictionary={customDictionary}
            onDeleteTextRange={handleDeleteTextRange}
            onAddCustomDictionaryWord={handleAddCustomDictionaryWord}
            onOpenSpellcheckModal={handleOpenSpellcheckModal}
            onAddAlternate={handleAddAlternate}
            onSwitchAlternate={handleSwitchAlternate}
            onDeleteAlternate={handleDeleteAlternate}
            onTagSelectionForBreakdown={handleTagSelectionForBreakdown}
            onAddBookmarkAtBlock={handleAddBookmarkAtBlock}
            showTagHighlights={showTagHighlights}
            onZoomDelta={handleZoomDelta}
            scrollToPageSignal={scrollToPageSignal}
            focusCaretSignal={focusCaretSignal}
          />
        )}

        {/* Split View Secondary Pane (Script Reference / Beat Board / Index Cards) */}
        {!focusMode && viewMode === "script" && splitMode !== "none" && (
          <Suspense fallback={null}>
            <SplitViewPane
              doc={doc}
              layout={layout}
              language={language}
              splitMode={splitMode}
              splitPageFilter={splitPageFilter}
              onChangeSplitPageFilter={setSplitPageFilter}
              onCycleSplitMode={handleCycleSplitPaneMode}
              onClose={handleCloseSplitPane}
              onUpdateBeats={handleUpdateBeats}
              onUpdateBeatConnections={handleUpdateBeatConnections}
              onUpdateBeatTemplate={handleUpdateBeatTemplate}
              onOpenSceneInScript={handleSelectScene}
              onReorderScene={handleReorderScene}
              onJumpToBlock={jumpToBlock}
              onFlushPendingDelta={flushPendingDelta}
              onStatusMessage={setStatusMessage}
            />
          </Suspense>
        )}

        {!focusMode && inspectorTab !== null && (
          <Suspense fallback={null}>
            <InspectorPanel
              doc={doc}
              layout={layout}
              language={language}
              selectedBlockIndex={selectedBlockIndex}
              initialTab={inspectorTab}
              prefillTagText={prefillTagText}
              onClose={handleCloseInspector}
              onSelectBlock={handleJumpToBlockInScript}
              onAddNote={handleAddNote}
              onDeleteNote={handleDeleteNote}
              onUpdateParagraphText={handleUpdateParagraphText}
              onUpdateDualDialogue={handleUpdateDualDialogue}
              onSetCharacterHighlight={handleSetCharacterHighlight}
              onUpdateTags={handleUpdateTags}
              onExportBreakdown={handleExportBreakdown}
              showTagHighlights={showTagHighlights}
              onToggleTagHighlights={setShowTagHighlights}
            />
          </Suspense>
        )}

        {/* Right Dockable Studio Tool Rail */}
        {!focusMode && (
          <RightToolRail
            language={language}
            inspectorTab={inspectorTab}
            onToggleTab={handleToggleInspectorTab}
          />
        )}
      </div>

      {/* Bottom Studio Status Bar (with Paper Tint, Typewriter & Zoom Controls) */}
      {!focusMode && (
        <StatusBar
          pagesLocked={doc.locked_pages.pages_locked}
          paperPreset={doc.page_layout.preset}
          totalPages={layout.total_pages}
          estimatedMinutes={layout.estimated_minutes}
          language={language}
          statusMessage={statusMessage}
          lastBackupLabel={lastBackupLabel}
          currentWords={currentWords}
          sessionDelta={sessionDelta}
          filePath={filePath}
          typewriterMode={typewriterMode}
          paperTheme={paperTheme}
          zoom={zoom}
          onToggleTypewriter={handleToggleTypewriter}
          onCyclePaperTheme={cyclePaperTheme}
          onZoomOut={handleZoomOut}
          onZoomIn={handleZoomIn}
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
          language={language}
          onChange={(next) => repaginate(next)}
          onSaveAsPreset={handleSaveCurrentAsPreset}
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
          language={language}
          spellcheckAvailable={spellcheckAvailable}
          spellcheckEnabled={spellcheckEnabled}
          spellcheckLanguage={spellcheckLanguage}
          customDictionary={customDictionary}
          onToggleEnabled={setSpellcheckEnabled}
          onChangeSpellLanguage={setSpellcheckLanguage}
          onAddDictionaryWord={handleAddCustomDictionaryWord}
          onRemoveDictionaryWord={handleRemoveCustomDictionaryWord}
          onReplaceIssue={handleReplaceSpellIssue}
          onFlushPendingDelta={flushPendingDelta}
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
          defaultBatchWatermarkTemplate={defaultBatchWatermarkTemplate}
          defaultEmbedUnicodePdf={defaultEmbedUnicodePdf}
          hasTitlePage={doc.title_page.enabled}
          revisedCount={revisedPageCount}
          revisionSets={doc.revisions.sets}
          revisionPageCounts={revisionPageCounts}
          defaultColorRevisionText={doc.revisions.show_text_colors}
          characters={allSpeakingCharacters}
          onExport={handleExportPdfWithOptions}
          onBatchExport={handleBatchExportPdf}
          onBatchCastSidesExport={handleBatchCastSidesExport}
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

      {templateModalMode && (
        <TemplatePickerModal
          language={language}
          initialMode={templateModalMode}
          customPresets={customPresets}
          defaultTemplateId={defaultTemplateId}
          onPickTemplate={handleNewFromTemplate}
          onApplyFormatTemplate={handleApplyFormatTemplate}
          onSaveCurrentAsPreset={handleSaveCurrentAsPreset}
          onDeleteCustomPreset={handleDeleteCustomPreset}
          onSetDefaultTemplate={handleSetDefaultTemplate}
          onClose={() => setTemplateModalMode(null)}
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
            guardUnsaved("restoringFileAction", () => openFromPath(p))
          }
          onClose={() => setShowBackupsModal(false)}
        />
      )}

      {showUpdateModal && (
        <UpdateModal
          language={language}
          checking={checkingUpdate}
          updateInfo={updateInfo}
          error={updateError}
          hasUnsavedChanges={dirty || tabs.some((tab) => tab.id !== activeTabId && tab.dirty)}
          installing={installingUpdate}
          progress={updateProgress}
          onCheckAgain={() => void handleCheckForUpdates(false)}
          onInstall={() => void handleInstallUpdate()}
          onClose={() => setShowUpdateModal(false)}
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
            if (pendingUnsavedAction.isAppClose) {
              // Save ALL dirty tabs (active + inactive) before confirming window close!
              await dualSpellChainRef.current.catch(() => {});
              await flushPendingDelta();
              const snapshot = snapshotCurrentIntoTabs(tabs);
              for (const tab of snapshot) {
                if (!tab.dirty) continue;
                let targetPath = tab.filePath;
                if (!targetPath) {
                  const picked = await save({
                    defaultPath: safeDefaultFilename(tab.doc.title_page.title, ".fdx"),
                    filters: [{ name: "Screenplay (.fdx)", extensions: ["fdx"] }],
                  });
                  if (!picked) return; // User cancelled -> abort closing app!
                  targetPath = picked;
                }
                try {
                  await invoke("save_fdx", {
                    path: targetPath,
                    doc: tab.id === activeTabId ? null : tab.doc,
                    tabId: tab.id,
                  });
                } catch (err) {
                  setStatusMessage(`Save failed: ${String(err)}`);
                  return;
                }
              }
              setDirty(false);
              setTabs((cur) => cur.map((t) => ({ ...t, dirty: false })));
              const fn = pendingUnsavedAction.run;
              setPendingUnsavedAction(null);
              await fn();
              return;
            }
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

      {showWelcomeHub && (
        <WelcomeHub
          language={language}
          recentFiles={recentFiles}
          customPresets={customPresets}
          defaultTemplateId={defaultTemplateId}
          isDragOver={isDragOver}
          onContinueToEditor={() => setShowWelcomeHub(false)}
          onNewDefault={() => {
            setShowWelcomeHub(false);
            if (!dirty && !filePath) {
              // Startup document was already initialized by Rust's new_document using user_settings.default_template_id
              return;
            }
            handleNewFromTemplate(defaultTemplateId);
          }}
          onNewFromTemplate={(tplId) => {
            setShowWelcomeHub(false);
            handleNewFromTemplate(tplId);
          }}
          onOpenFilePicker={() => {
            setShowWelcomeHub(false);
            handleOpenFdx();
          }}
          onOpenRecentPath={(p) => {
            setShowWelcomeHub(false);
            guardUnsaved("openingFileAction", () => openFromPath(p));
          }}
          onOpenBackups={() => {
            setShowWelcomeHub(false);
            void handleOpenBackups();
          }}
        />
      )}

      {isDragOver && !showWelcomeHub && (
        <div className="drop-zone-overlay">
          <div className="drop-zone-card">
            <Upload size={34} />
            <h2>
              {language === "it"
                ? "Rilascia per aprire o importare"
                : language === "es"
                ? "Suelta para abrir o importar"
                : language === "fr"
                ? "Déposez pour ouvrir ou importer"
                : language === "de"
                ? "Loslassen zum Öffnen oder Importieren"
                : language === "pt"
                ? "Solte para abrir ou importar"
                : "Drop to Open or Import"}
            </h2>
            <p>.fdx · .fdr · .fadein · .osf · .highland · .fountain · .pdf · .docx · .rtf</p>
          </div>
        </div>
      )}
    </div>
  );
};
