import React, { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  BREAKDOWN_CATEGORIES,
  DocumentModel,
  ElementType,
  LayoutDocument,
  Paragraph,
  PositionedLine,
  STANDARD_ELEMENTS,
  SpellIssue,
  UiLanguage,
  elementLabel,
  elementTypeKey,
  nextElementOnEnter,
  nextElementOnTab,
  paragraphPlainText,
  parseElementTypeKey,
  resolveBlockIndex,
} from "../types";
import type { ScriptContextMenuState } from "./ScriptContextMenu";
import {
  NormalizedCrossSel,
  PageLinesLayer,
  PageNotePin,
  revisionColorForPaper,
} from "./PageLinesLayer";
import { EditorFormatStrip } from "./EditorFormatStrip";
import { useSmartType } from "../hooks/useSmartType";
import {
  extractCrossSelectionText,
  normalizeCrossSelection,
  useCrossSelection,
} from "../hooks/useCrossSelection";
import { findVisualLineIndex } from "../layoutUtils";

const ScriptContextMenu = lazy(() =>
  import("./ScriptContextMenu").then((m) => ({ default: m.ScriptContextMenu }))
);

export type PaperTheme = "white" | "warm" | "night";

interface PageEditorProps {
  doc: DocumentModel;
  layout: LayoutDocument;
  language: UiLanguage;
  selectedBlockIndex: number;
  zoom: number;
  typewriterMode: boolean;
  paperTheme: PaperTheme;
  searchQuery: string;
  activeSearchBlockIndex: number | null;
  onSelectBlock: (index: number) => void;
  onUpdateParagraphText: (
    blockIndex: number,
    newText: string,
    overrideElementType?: ElementType
  ) => void;
  onToggleStyle: (
    blockIndex: number,
    prop: "bold" | "italic" | "underline",
    selStart: number,
    selEnd: number
  ) => void;
  onChangeParagraphType: (blockIndex: number, newType: ElementType) => void;
  onInsertParagraphAfter: (
    blockIndex: number,
    elementType: ElementType,
    initialText?: string
  ) => void;
  onPasteRawText: (blockIndex: number, rawText: string) => void;
  onDeleteBlockRange: (startIndex: number, endIndex: number) => void;
  onMoveBlock: (blockIndex: number, delta: -1 | 1) => void;
  onSplitParagraphAt: (blockIndex: number, splitPos: number, splitEnd?: number) => void;
  onMergeWithPrevious: (blockIndex: number) => void;
  onDeleteParagraph: (blockIndex: number) => void;
  onTogglePageBreak: (blockIndex: number) => void;
  onInsertDualDialogueAfter: (blockIndex: number) => void;
  onMergeDualDialogue: (blockIndex: number) => void;
  onSplitDualDialogue: (blockIndex: number) => void;
  onUpdateDualDialogue: (
    blockIndex: number,
    side: "left" | "right",
    paraIdx: number,
    newText: string
  ) => void;
  onOpenNotesForBlock: (blockIndex: number) => void;
  spellcheckEnabled: boolean;
  spellcheckLanguage: string;
  customDictionary: string[];
  onDeleteTextRange: (
    startBlock: number,
    startOffset: number,
    endBlock: number,
    endOffset: number
  ) => void;
  onAddCustomDictionaryWord: (word: string) => void;
  onOpenSpellcheckModal: () => void;
  onAddAlternate: (blockIndex: number) => void;
  onSwitchAlternate: (blockIndex: number, altIdx: number) => void;
  onDeleteAlternate: (blockIndex: number) => void;
  onTagSelectionForBreakdown: (blockIndex: number, selectedText: string) => void;
  onAddBookmarkAtBlock: (blockIndex: number) => void;
  showTagHighlights: boolean;
  onZoomDelta: (delta: number) => void;
  scrollToPageSignal: { pageLabel: string; nonce: number } | null;
  focusCaretSignal: { blockIndex: number; caretPos?: number; nonce: number } | null;
  tableReadBlockIndex?: number | null;
  notesVersion?: number;
}

const PT_TO_PX_BASE = 96 / 72;

function isAllCapsElement(el: ElementType): boolean {
  return (
    el === "SceneHeading" ||
    el === "Character" ||
    el === "Transition" ||
    el === "Shot"
  );
}

function autoDetectElement(current: ElementType, text: string): ElementType | null {
  if (current !== "Action") return null;
  const upper = text.toUpperCase();
  if (
    upper.startsWith("INT. ") ||
    upper.startsWith("EXT. ") ||
    upper.startsWith("INT./EXT. ") ||
    upper.startsWith("EXT./INT. ") ||
    upper.startsWith("I/E. ")
  ) {
    return "SceneHeading";
  }
  const trimmed = upper.trim();
  if (
    trimmed === "CUT TO:" ||
    trimmed === "FADE IN:" ||
    trimmed === "FADE OUT." ||
    trimmed === "DISSOLVE TO:" ||
    trimmed === "SMASH CUT TO:" ||
    trimmed === "MATCH CUT TO:"
  ) {
    return "Transition";
  }
  return null;
}

const EMPTY_NOTE_PINS: PageNotePin[] = [];
const EMPTY_TAGS_BY_BLOCK = new Map<
  number,
  { text: string; lower: string; color: string; category: string }[]
>();

export const PageEditor: React.FC<PageEditorProps> = ({
  doc,
  layout,
  language,
  selectedBlockIndex,
  zoom,
  typewriterMode,
  paperTheme,
  searchQuery,
  activeSearchBlockIndex,
  onSelectBlock,
  onUpdateParagraphText,
  onToggleStyle,
  onChangeParagraphType,
  onInsertParagraphAfter,
  onPasteRawText,
  onDeleteBlockRange,
  onMoveBlock,
  onSplitParagraphAt,
  onMergeWithPrevious,
  onDeleteParagraph,
  onTogglePageBreak,
  onInsertDualDialogueAfter,
  onMergeDualDialogue,
  onSplitDualDialogue,
  onUpdateDualDialogue,
  onOpenNotesForBlock,
  spellcheckEnabled,
  spellcheckLanguage,
  customDictionary,
  onDeleteTextRange,
  onAddCustomDictionaryWord,
  onOpenSpellcheckModal,
  onAddAlternate,
  onSwitchAlternate,
  onDeleteAlternate,
  onTagSelectionForBreakdown,
  onAddBookmarkAtBlock,
  showTagHighlights,
  onZoomDelta,
  scrollToPageSignal,
  focusCaretSignal,
  tableReadBlockIndex = null,
  notesVersion = 0,
}) => {
  const inlineRef = useRef<HTMLTextAreaElement | null>(null);
  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const scrollRafRef = useRef<number>(0);
  const [multiSelectRange, setMultiSelectRange] = useState<[number, number] | null>(null);
  const [activeSpellIssues, setActiveSpellIssues] = useState<SpellIssue[]>([]);
  const [visiblePageRange, setVisiblePageRange] = useState<[number, number]>([0, 8]);
  const [isPrinting, setIsPrinting] = useState(false);
  const [contextMenu, setContextMenu] = useState<ScriptContextMenuState | null>(null);
  const [elementPickerOpen, setElementPickerOpen] = useState(false);
  const [elementPickerIndex, setElementPickerIndex] = useState(0);

  // Close right-click context menu on click/escape
  useEffect(() => {
    if (!contextMenu) return;
    const close = () => setContextMenu(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setContextMenu(null);
    };
    window.addEventListener("click", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("click", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [contextMenu]);

  // Disable virtualization automatically while printing (Ctrl+P) so ALL pages print!
  useEffect(() => {
    const onBeforePrint = () => setIsPrinting(true);
    const onAfterPrint = () => setIsPrinting(false);
    window.addEventListener("beforeprint", onBeforePrint);
    window.addEventListener("afterprint", onAfterPrint);
    return () => {
      window.removeEventListener("beforeprint", onBeforePrint);
      window.removeEventListener("afterprint", onAfterPrint);
    };
  }, []);

  const scale = PT_TO_PX_BASE * zoom;
  const pageWidthPx = layout.page_width_pt * scale;
  const pageHeightPx = layout.page_height_pt * scale;
  const fontSizePx = 12 * scale;
  const lineHeightPx = layout.line_height_pt * scale;
  const charWidthPx = layout.char_width_pt * scale;

  const {
    crossSelection,
    setCrossSelection,
    beginDragAnchor,
    preferredColRef,
    getFlatVisualLines,
    getCaretPointFromMouse,
    scrollBlockLineIntoView,
    focusBlockAtOffset,
  } = useCrossSelection({
    doc,
    layout,
    charWidthPx,
    inlineRef,
    scrollContainerRef,
    onSelectBlock,
    onDeleteTextRange,
    setMultiSelectRange,
  });

  // Viewport virtualization tracker: renders full DOM lines ONLY for visible pages (±2 buffer)
  // so 150-page screenplays scroll & edit at 60fps with minimal DOM nodes!
  const updateVisibleRange = useCallback(() => {
    const sc = scrollContainerRef.current;
    if (!sc) return;
    const stride = pageHeightPx + 28;
    if (stride <= 0) return;
    const top = Math.max(0, sc.scrollTop - 26);
    const first = Math.max(0, Math.floor(top / stride) - 2);
    const last = Math.min(
      Math.max(layout.pages.length - 1, 0),
      Math.ceil((top + sc.clientHeight) / stride) + 2
    );
    setVisiblePageRange((prev) =>
      prev[0] === first && prev[1] === last ? prev : [first, last]
    );
  }, [pageHeightPx, layout.pages.length]);

  const handlePagesScroll = useCallback(() => {
    if (scrollRafRef.current) return;
    scrollRafRef.current = requestAnimationFrame(() => {
      scrollRafRef.current = 0;
      updateVisibleRange();
    });
  }, [updateVisibleRange]);

  const updateVisibleRangeRef = useRef(updateVisibleRange);
  updateVisibleRangeRef.current = updateVisibleRange;

  useEffect(() => {
    updateVisibleRange();
  }, [updateVisibleRange]);

  useEffect(() => {
    const sc = scrollContainerRef.current;
    if (!sc || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => updateVisibleRangeRef.current());
    ro.observe(sc);
    return () => {
      ro.disconnect();
      if (scrollRafRef.current) {
        cancelAnimationFrame(scrollRafRef.current);
        scrollRafRef.current = 0;
      }
    };
  }, []);

  // Smooth Ctrl + Mouse Wheel zoom directly on the script canvas
  useEffect(() => {
    const sc = scrollContainerRef.current;
    if (!sc) return;
    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        onZoomDelta(e.deltaY < 0 ? 0.05 : -0.05);
      }
    };
    sc.addEventListener("wheel", onWheel, { passive: false });
    return () => sc.removeEventListener("wheel", onWheel);
  }, [onZoomDelta]);

  // Multi-block keyboard shortcuts (Ctrl+C copy / Delete / Escape clear)
  useEffect(() => {
    if (!multiSelectRange) return;
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector(".modal-backdrop")) return;
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable) &&
        !target.classList.contains("inline-page-textarea")
      ) {
        return;
      }
      const [s, en] = multiSelectRange;
      const lo = Math.min(s, en);
      const hi = Math.max(s, en);
      if (e.key === "Escape") {
        setMultiSelectRange(null);
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c") {
        const text = doc.blocks
          .slice(lo, hi + 1)
          .map((b) =>
            b.kind === "Paragraph"
              ? paragraphPlainText(b.data)
              : [...b.data.left, ...b.data.right].map(paragraphPlainText).join("\n")
          )
          .join("\n\n");
        navigator.clipboard?.writeText(text).catch(() => {});
        return;
      }
      if (e.key === "Delete") {
        e.preventDefault();
        onDeleteBlockRange(lo, hi);
        setMultiSelectRange(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [multiSelectRange, doc.blocks, onDeleteBlockRange]);

  useEffect(() => {
    if (scrollToPageSignal && scrollContainerRef.current) {
      const targetLabel = scrollToPageSignal.pageLabel;
      const escaped =
        typeof CSS !== "undefined" && typeof CSS.escape === "function"
          ? CSS.escape(targetLabel)
          : targetLabel.replace(/["\\]/g, "\\$&");
      const el = scrollContainerRef.current.querySelector<HTMLDivElement>(
        `.page-sheet[data-page-label="${escaped}"]`
      );
      if (el) {
        el.scrollIntoView({ behavior: "smooth", block: "start" });
      }
    }
  }, [scrollToPageSignal]);

  // Focus inline textarea & restore caret when requested
  useEffect(() => {
    if (!focusCaretSignal) return;
    requestAnimationFrame(() => {
      const ta = inlineRef.current;
      if (ta) {
        ta.focus();
        if (typeof focusCaretSignal.caretPos === "number") {
          const pos = Math.min(focusCaretSignal.caretPos, ta.value.length);
          ta.setSelectionRange(pos, pos);
        }
      }
    });
  }, [focusCaretSignal]);

  // Typewriter mode: keep active line gently centered vertically in the viewport
  useEffect(() => {
    if (!typewriterMode) return;
    const ta = inlineRef.current;
    if (ta) {
      ta.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }, [selectedBlockIndex, typewriterMode]);

  const activeBlock = doc.blocks[selectedBlockIndex];
  const activeParagraph: Paragraph | null =
    activeBlock?.kind === "Paragraph" ? activeBlock.data : null;
  const activeText = activeParagraph ? paragraphPlainText(activeParagraph) : "";

  // Automatically close the keyboard Element Picker whenever the user switches block or types text
  useEffect(() => {
    setElementPickerOpen(false);
  }, [selectedBlockIndex, activeText]);

  // Locate the page hosting the active Table Read block (even when virtualized off-screen on 16+ page scripts)
  const tableReadPageInfo = useMemo(() => {
    if (tableReadBlockIndex === null) return null;
    for (const pg of layout.pages) {
      if (pg.lines.some((l) => l.block_index === tableReadBlockIndex)) {
        return { pageIndex: pg.index, pageLabel: pg.label };
      }
    }
    return null;
  }, [layout.pages, tableReadBlockIndex]);

  // Auto-scroll active Table Read block smoothly into view (with page-sheet fallback if still mounting)
  const tableReadPageLabel = tableReadPageInfo?.pageLabel ?? null;
  useEffect(() => {
    if (tableReadBlockIndex === null) return;
    const container = scrollContainerRef.current;
    if (!container) return;
    const scrollNow = () => {
      const target = container.querySelector<HTMLElement>(
        `.script-line[data-block-index="${tableReadBlockIndex}"]`
      );
      if (target) {
        target.scrollIntoView({ behavior: "smooth", block: "center" });
        return true;
      }
      if (tableReadPageLabel) {
        const escaped =
          typeof CSS !== "undefined" && typeof CSS.escape === "function"
            ? CSS.escape(tableReadPageLabel)
            : tableReadPageLabel.replace(/["\\]/g, "\\$&");
        const sheet = container.querySelector<HTMLElement>(
          `.page-sheet[data-page-label="${escaped}"]`
        );
        if (sheet) {
          sheet.scrollIntoView({ behavior: "smooth", block: "center" });
        }
      }
      return false;
    };
    if (!scrollNow()) {
      const raf = requestAnimationFrame(() => {
        scrollNow();
      });
      return () => cancelAnimationFrame(raf);
    }
  }, [tableReadBlockIndex, tableReadPageLabel]);
  const activeElementTypeKey = activeParagraph
    ? elementTypeKey(activeParagraph.element_type)
    : null;
  const activeElementSetting = useMemo(() => {
    if (!activeElementTypeKey) return undefined;
    return doc.element_settings.find((s) => elementTypeKey(s.element_type) === activeElementTypeKey);
  }, [doc.element_settings, activeElementTypeKey]);
  const activeSpacing = Math.max(1, Math.min(3, activeElementSetting?.spacing ?? 1));
  const activeIsAllCaps = activeParagraph
    ? Boolean(activeElementSetting?.style.all_caps) ||
      isAllCapsElement(activeParagraph.element_type)
    : false;
  const availableElementOptions = useMemo(() => {
    const seen = new Set<string>(STANDARD_ELEMENTS.map((e) => elementTypeKey(e.key)));
    const opts: { value: string; label: string }[] = STANDARD_ELEMENTS.map((el) => ({
      value: elementTypeKey(el.key),
      label: `${el.label} (${el.shortcut})`,
    }));
    for (const es of doc.element_settings) {
      const k = elementTypeKey(es.element_type);
      if (!seen.has(k)) {
        seen.add(k);
        opts.push({ value: k, label: `${elementLabel(es.element_type)} (Custom)` });
      }
    }
    if (activeElementTypeKey && !seen.has(activeElementTypeKey)) {
      const label = activeElementTypeKey.startsWith("Custom:")
        ? activeElementTypeKey.slice(7)
        : activeElementTypeKey;
      opts.push({
        value: activeElementTypeKey,
        label: `${label} (Custom)`,
      });
    }
    return opts;
  }, [doc.element_settings, activeElementTypeKey]);

  const {
    smartIndex,
    setSmartIndex,
    setSmartDismissed,
    smartUserNavigated,
    setSmartUserNavigated,
    smartSuggestions,
  } = useSmartType(
    activeParagraph,
    activeText,
    selectedBlockIndex,
    doc.smart_type
  );

  // Live debounced native Spellcheck on the active paragraph (Rust merges SmartType + custom dictionary via cached HashSet)
  useEffect(() => {
    if (!spellcheckEnabled || !activeParagraph || activeText.trim().length < 2) {
      setActiveSpellIssues([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      invoke<SpellIssue[]>("spellcheck_text_cmd", {
        text: activeText,
        language: spellcheckLanguage,
        extraIgnore: null,
      })
        .then((issues) => {
          if (!cancelled) setActiveSpellIssues(issues);
        })
        .catch(() => {
          if (!cancelled) setActiveSpellIssues([]);
        });
    }, 180);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [
    spellcheckEnabled,
    spellcheckLanguage,
    customDictionary,
    activeParagraph?.id,
    activeText,
    doc.smart_type.characters,
    doc.smart_type.locations,
  ]);

  const paperTextColor = paperTheme === "night" ? "#E6EAF3" : "#111111";

  const revisionTextColors = useMemo<Record<number, string> | null>(() => {
    if (!doc.revisions.show_text_colors) return null;
    const map: Record<number, string> = {};
    for (const s of doc.revisions.sets) {
      map[s.id] = s.color_hex;
    }
    return map;
  }, [doc.revisions.show_text_colors, doc.revisions.sets]);

  const activeCharHighlightColor = useMemo<string | null>(() => {
    if (!activeParagraph || !doc.character_highlights) return null;
    if (
      activeParagraph.element_type !== "Character" &&
      activeParagraph.element_type !== "Parenthetical" &&
      activeParagraph.element_type !== "Dialogue"
    ) {
      return null;
    }
    let speaker = "";
    for (let i = selectedBlockIndex; i >= 0; i--) {
      const b = doc.blocks[i];
      if (!b || b.kind !== "Paragraph") break;
      if (b.data.element_type === "Character") {
        speaker = paragraphPlainText(b.data).split("(")[0].trim().toUpperCase();
        break;
      }
      if (
        b.data.element_type !== "Parenthetical" &&
        b.data.element_type !== "Dialogue"
      ) {
        break;
      }
    }
    return speaker ? doc.character_highlights[speaker] ?? null : null;
  }, [activeParagraph, doc.blocks, doc.character_highlights, selectedBlockIndex]);

  const activeInlinePaperForContrast: PaperTheme =
    activeCharHighlightColor && paperTheme === "night" ? "white" : paperTheme;

  const activeInlineInkColor = useMemo(() => {
    const baseInk =
      activeCharHighlightColor && paperTheme === "night" ? "#111111" : paperTextColor;
    if (!revisionTextColors || activeParagraph?.revision_id == null) return baseInk;
    const hex = revisionTextColors[activeParagraph.revision_id];
    return hex ? revisionColorForPaper(hex, activeInlinePaperForContrast) : baseInk;
  }, [
    revisionTextColors,
    activeParagraph?.revision_id,
    activeCharHighlightColor,
    paperTheme,
    paperTextColor,
    activeInlinePaperForContrast,
  ]);

  // Render active paragraph runs with exact inline bold/italic/underline/strikethrough,
  // per-run revision colors, AND live spellcheck red wavy underlines synchronized 1:1 beneath the transparent textarea!
  const renderLiveRichBackdrop = useMemo(() => {
    if (!activeParagraph) return null;
    if (activeText.length === 0) {
      const placeholder =
        activeParagraph.element_type === "Parenthetical"
          ? `(${elementLabel(activeParagraph.element_type)})`
          : elementLabel(activeParagraph.element_type);
      return <span style={{ opacity: 0.35 }}>{placeholder}</span>;
    }

    // Build sorted non-overlapping spellcheck intervals
    const issues = [...activeSpellIssues].sort((a, b) => a.start - b.start);
    const pieces: React.ReactNode[] = [];
    let globalPos = 0;
    let key = 0;

    for (const run of activeParagraph.runs) {
      const runStart = globalPos;
      const runEnd = runStart + run.text.length;
      globalPos = runEnd;

      const elStyle = activeElementSetting?.style;
      const isBold = Boolean(run.style.bold || elStyle?.bold);
      const isItalic = Boolean(run.style.italic || elStyle?.italic);
      const isUnderline = Boolean(run.style.underline || elStyle?.underline);
      const isStrike = Boolean(run.style.strikethrough || elStyle?.strikethrough);
      const runRevId = run.revision_id ?? activeParagraph.revision_id;
      const runRevHex =
        revisionTextColors && runRevId != null ? revisionTextColors[runRevId] : undefined;
      const runColor = runRevHex
        ? revisionColorForPaper(runRevHex, activeInlinePaperForContrast)
        : undefined;
      const baseStyle: React.CSSProperties = {
        color: runColor,
        fontWeight: isBold ? 700 : 400,
        fontStyle: isItalic ? "italic" : "normal",
        textDecoration: [
          isUnderline ? "underline" : "",
          isStrike ? "line-through" : "",
        ]
          .filter(Boolean)
          .join(" "),
      };

      // Slice run against any overlapping spelling error intervals
      let cur = runStart;
      for (const iss of issues) {
        const issStart = iss.start;
        const issEnd = iss.start + iss.length;
        if (issEnd <= cur || issStart >= runEnd) continue;
        const overlapStart = Math.max(cur, issStart);
        const overlapEnd = Math.min(runEnd, issEnd);
        if (overlapStart > cur) {
          pieces.push(
            <span key={key++} style={baseStyle}>
              {run.text.slice(cur - runStart, overlapStart - runStart)}
            </span>
          );
        }
        pieces.push(
          <span key={key++} className="spell-error-squiggle" style={baseStyle}>
            {run.text.slice(overlapStart - runStart, overlapEnd - runStart)}
          </span>
        );
        cur = overlapEnd;
      }
      if (cur < runEnd) {
        pieces.push(
          <span key={key++} style={baseStyle}>
            {run.text.slice(cur - runStart)}
          </span>
        );
      }
    }

    // Keep trailing newline height matched with textarea
    if (activeText.endsWith("\n")) {
      pieces.push("\u200b");
    }
    return pieces;
  }, [
    activeParagraph,
    activeText,
    activeSpellIssues,
    activeElementSetting,
    revisionTextColors,
    activeInlinePaperForContrast,
  ]);

  const handleInlineChange = (val: string) => {
    if (!activeParagraph) return;
    const detected = autoDetectElement(activeParagraph.element_type, val);
    onUpdateParagraphText(selectedBlockIndex, val, detected ?? undefined);
  };

  const applyElementTypeSwitch = (
    nextType: ElementType,
    ta?: HTMLTextAreaElement | null
  ) => {
    if (!activeParagraph) return;
    onChangeParagraphType(selectedBlockIndex, nextType);
    requestAnimationFrame(() => {
      (ta ?? inlineRef.current)?.focus();
    });
  };

  const handleInlineKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (!activeParagraph) return;
    const ta = e.currentTarget;
    const selStart = ta.selectionStart ?? 0;
    const selEnd = ta.selectionEnd ?? 0;
    const isEffectivelyEmpty = activeText.trim() === "";

    // 1. Keyboard Element Picker popup (opened via Enter on an empty line, Final Draft style)
    if (elementPickerOpen && availableElementOptions.length > 0) {
      const n = availableElementOptions.length;
      if (e.key === "Escape") {
        e.preventDefault();
        setElementPickerOpen(false);
        return;
      }
      if (e.key === "ArrowDown" || (e.key === "Tab" && !e.shiftKey)) {
        e.preventDefault();
        setElementPickerIndex((i) => (i + 1) % n);
        return;
      }
      if (e.key === "ArrowUp" || (e.key === "Tab" && e.shiftKey)) {
        e.preventDefault();
        setElementPickerIndex((i) => (i - 1 + n) % n);
        return;
      }
      if (e.key === "Enter") {
        e.preventDefault();
        const chosen = availableElementOptions[elementPickerIndex] ?? availableElementOptions[0];
        setElementPickerOpen(false);
        if (chosen) {
          applyElementTypeSwitch(parseElementTypeKey(chosen.value), ta);
        }
        return;
      }
      // Single-letter quick pick (S=Scene, A=Action, C=Character, P=Parenthetical, D=Dialogue, T=Transition, H=Shot, G=General)
      if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key.length === 1) {
        const quickMap: Record<string, ElementType> = {
          s: "SceneHeading",
          a: "Action",
          c: "Character",
          p: "Parenthetical",
          d: "Dialogue",
          t: "Transition",
          h: "Shot",
          g: "General",
        };
        const mapped = quickMap[e.key.toLowerCase()];
        if (mapped) {
          e.preventDefault();
          setElementPickerOpen(false);
          applyElementTypeSwitch(mapped, ta);
          return;
        }
        setElementPickerOpen(false);
      }
    }

    // 2. SmartType popup keyboard navigation:
    // - On empty lines, let ArrowUp/ArrowDown navigate paragraphs freely and Enter open the Element Picker!
    // - On non-empty lines, ArrowUp/ArrowDown select suggestions; Enter accepts unless the typed text is
    //   already an exact existing Character name (e.g. "MARCO" when "MARCO JR" also exists) and the user
    //   did not explicitly arrow into the popup.
    if (smartSuggestions.length > 0) {
      if (e.key === "Escape") {
        e.preventDefault();
        setSmartDismissed(true);
        return;
      }
      if (!isEffectivelyEmpty) {
        if (e.key === "ArrowDown" && !e.shiftKey && !e.ctrlKey && !e.metaKey) {
          e.preventDefault();
          setSmartUserNavigated(true);
          setSmartIndex((i) => (i + 1) % smartSuggestions.length);
          return;
        }
        if (e.key === "ArrowUp" && !e.shiftKey && !e.ctrlKey && !e.metaKey) {
          e.preventDefault();
          setSmartUserNavigated(true);
          setSmartIndex((i) => (i - 1 + smartSuggestions.length) % smartSuggestions.length);
          return;
        }
        const trimmedUpper = activeText.trim().toUpperCase();
        const isExactExistingCharacter =
          activeParagraph.element_type === "Character" &&
          doc.smart_type.characters.some((c) => c.toUpperCase() === trimmedUpper);
        if (
          e.key === "Enter" &&
          !e.shiftKey &&
          !e.ctrlKey &&
          !e.metaKey &&
          !e.altKey &&
          (!isExactExistingCharacter || smartUserNavigated)
        ) {
          e.preventDefault();
          const chosen = smartSuggestions[smartIndex] ?? smartSuggestions[0];
          onUpdateParagraphText(selectedBlockIndex, chosen);
          requestAnimationFrame(() => ta.setSelectionRange(chosen.length, chosen.length));
          return;
        }
      }
    }

    // Ctrl+B / Ctrl+I / Ctrl+U inline rich text formatting!
    if ((e.ctrlKey || e.metaKey) && !e.altKey) {
      const lower = e.key.toLowerCase();
      if (lower === "b") {
        e.preventDefault();
        onToggleStyle(selectedBlockIndex, "bold", selStart, selEnd);
        return;
      }
      if (lower === "i") {
        e.preventDefault();
        onToggleStyle(selectedBlockIndex, "italic", selStart, selEnd);
        return;
      }
      if (lower === "u") {
        e.preventDefault();
        onToggleStyle(selectedBlockIndex, "underline", selStart, selEnd);
        return;
      }
      // Ctrl+Enter = Toggle forced page break
      if (e.key === "Enter") {
        e.preventDefault();
        onTogglePageBreak(selectedBlockIndex);
        return;
      }
      // Ctrl+1..8 instant element type switch
      const idx = parseInt(e.key, 10) - 1;
      if (idx >= 0 && idx < STANDARD_ELEMENTS.length) {
        e.preventDefault();
        applyElementTypeSwitch(STANDARD_ELEMENTS[idx].key, ta);
        return;
      }
    }

    // Tab / Shift+Tab:
    // - When typing and SmartType has an inline completion, Tab accepts it.
    // - Otherwise (especially on empty lines!), Tab / Shift+Tab cycles cleanly across ALL elements!
    if (e.key === "Tab") {
      e.preventDefault();
      if (!e.shiftKey && smartSuggestions.length > 0 && !isEffectivelyEmpty) {
        const chosen = smartSuggestions[smartIndex] ?? smartSuggestions[0];
        onUpdateParagraphText(selectedBlockIndex, chosen);
        requestAnimationFrame(() => ta.setSelectionRange(chosen.length, chosen.length));
      } else {
        const nextType = nextElementOnTab(activeParagraph.element_type, e.shiftKey);
        applyElementTypeSwitch(nextType, ta);
      }
      return;
    }

    // Enter (without Shift):
    // - On an empty paragraph: open the keyboard Element Picker!
    // - With selection or caret before end (including position 0): delete selection & split paragraph cleanly
    // - At end (no selection): insert next logical element
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      if (isEffectivelyEmpty) {
        const curKey = elementTypeKey(activeParagraph.element_type);
        const curIdx = availableElementOptions.findIndex((o) => o.value === curKey);
        setElementPickerIndex(curIdx >= 0 ? curIdx : 0);
        setElementPickerOpen(true);
        return;
      }
      if (selStart < activeText.length || selEnd > selStart) {
        onSplitParagraphAt(selectedBlockIndex, selStart, selEnd > selStart ? selEnd : undefined);
      } else {
        onInsertParagraphAfter(
          selectedBlockIndex,
          nextElementOnEnter(activeParagraph.element_type)
        );
      }
      return;
    }

    // Backspace at position 0: delete empty paragraph OR merge with previous paragraph
    if (e.key === "Backspace" && selStart === 0 && selEnd === 0 && selectedBlockIndex > 0) {
      e.preventDefault();
      if (activeText.length === 0) {
        onDeleteParagraph(selectedBlockIndex);
      } else {
        onMergeWithPrevious(selectedBlockIndex);
      }
      return;
    }

    // Ctrl+Shift+ArrowUp / ArrowDown: move current block up or down!
    if ((e.ctrlKey || e.metaKey) && e.shiftKey) {
      if (e.key === "ArrowUp" && selectedBlockIndex > 0) {
        e.preventDefault();
        onMoveBlock(selectedBlockIndex, -1);
        return;
      }
      if (e.key === "ArrowDown" && selectedBlockIndex + 1 < doc.blocks.length) {
        e.preventDefault();
        onMoveBlock(selectedBlockIndex, 1);
        return;
      }
    }

    // Ctrl+A twice (when whole current paragraph is already selected) -> select entire script!
    if (
      (e.ctrlKey || e.metaKey) &&
      !e.altKey &&
      e.key.toLowerCase() === "a" &&
      selStart === 0 &&
      selEnd === activeText.length &&
      doc.blocks.length > 1
    ) {
      e.preventDefault();
      const lastIdx = doc.blocks.length - 1;
      const lastBlk = doc.blocks[lastIdx];
      const lastLen =
        lastBlk.kind === "Paragraph" ? paragraphPlainText(lastBlk.data).length : 0;
      ta.blur();
      setCrossSelection({
        anchorBlock: 0,
        anchorOffset: 0,
        focusBlock: lastIdx,
        focusOffset: lastLen,
      });
      return;
    }

    // Continuous Shift+Arrow selection across paragraph boundaries!
    if (e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey) {
      const isBackward = ta.selectionDirection === "backward";
      const anchorOffset = isBackward ? selEnd : selStart;
      const focusOffset = isBackward ? selStart : selEnd;

      const promoteCross = (nextBlock: number, nextOffset: number) => {
        e.preventDefault();
        ta.blur();
        setMultiSelectRange(null);
        setCrossSelection({
          anchorBlock: selectedBlockIndex,
          anchorOffset,
          focusBlock: nextBlock,
          focusOffset: nextOffset,
        });
        scrollBlockLineIntoView(nextBlock);
      };

      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        const dir: -1 | 1 = e.key === "ArrowDown" ? 1 : -1;
        const flat = getFlatVisualLines();
        const curLineIdx = findVisualLineIndex(flat, selectedBlockIndex, focusOffset);
        const curLine = flat[curLineIdx];
        const nextLine = flat[curLineIdx + dir];
        // Only cross out of the native textarea when the next visual line belongs to a DIFFERENT paragraph!
        if (curLine && nextLine && nextLine.blockIndex !== selectedBlockIndex) {
          const col = Math.max(0, focusOffset - curLine.charStart);
          preferredColRef.current = col;
          const nextOffset = Math.min(nextLine.charEnd, nextLine.charStart + col);
          promoteCross(nextLine.blockIndex, nextOffset);
          return;
        }
      } else if (e.key === "ArrowRight" && focusOffset >= activeText.length) {
        for (let bi = selectedBlockIndex + 1; bi < doc.blocks.length; bi++) {
          if (doc.blocks[bi].kind === "Paragraph") {
            preferredColRef.current = null;
            promoteCross(bi, 0);
            return;
          }
        }
      } else if (e.key === "ArrowLeft" && focusOffset <= 0) {
        for (let bi = selectedBlockIndex - 1; bi >= 0; bi--) {
          const b = doc.blocks[bi];
          if (b.kind === "Paragraph") {
            preferredColRef.current = null;
            promoteCross(bi, paragraphPlainText(b.data).length);
            return;
          }
        }
      }
    }

    // Smooth Up/Down arrow navigation across paragraphs (works from ANY column on first/last visual line!)
    if (!e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey) {
      if (e.key === "ArrowUp" && selStart === selEnd && selectedBlockIndex > 0) {
        const flat = getFlatVisualLines();
        const curLineIdx = findVisualLineIndex(flat, selectedBlockIndex, selStart);
        const curLine = flat[curLineIdx];
        const prevLine = flat[curLineIdx - 1];
        if ((curLine && prevLine && prevLine.blockIndex !== selectedBlockIndex) || selStart === 0) {
          e.preventDefault();
          const col = curLine ? Math.max(0, selStart - curLine.charStart) : 0;
          const targetBlock = prevLine ? prevLine.blockIndex : selectedBlockIndex - 1;
          const targetOffset = prevLine
            ? Math.min(prevLine.charEnd, prevLine.charStart + col)
            : 0;
          focusBlockAtOffset(targetBlock, targetOffset);
          return;
        }
      }
      if (
        e.key === "ArrowDown" &&
        selStart === selEnd &&
        selectedBlockIndex + 1 < doc.blocks.length
      ) {
        const flat = getFlatVisualLines();
        const curLineIdx = findVisualLineIndex(flat, selectedBlockIndex, selStart);
        const curLine = flat[curLineIdx];
        const nextLine = flat[curLineIdx + 1];
        if (
          (curLine && nextLine && nextLine.blockIndex !== selectedBlockIndex) ||
          selStart === activeText.length
        ) {
          e.preventDefault();
          const col = curLine ? Math.max(0, selStart - curLine.charStart) : 0;
          const targetBlock = nextLine ? nextLine.blockIndex : selectedBlockIndex + 1;
          const targetOffset = nextLine
            ? Math.min(nextLine.charEnd, nextLine.charStart + col)
            : 0;
          focusBlockAtOffset(targetBlock, targetOffset);
          return;
        }
      }
    }
  };

  // Smart multi-paragraph screenplay paste: delegated to Rust screenplay-core!
  const handleInlinePaste = (e: React.ClipboardEvent<HTMLTextAreaElement>) => {
    const pasted = e.clipboardData.getData("text/plain");
    if (!pasted || !pasted.includes("\n")) return;
    const nonEmptyLines = pasted
      .replace(/\r\n/g, "\n")
      .replace(/\r/g, "\n")
      .split("\n")
      .filter((l) => l.trim().length > 0);
    if (nonEmptyLines.length > 1) {
      e.preventDefault();
      onPasteRawText(selectedBlockIndex, pasted);
    }
  };

  // Map selected block to its first positioned anchor AND total line count in O(log P) via binary search
  const activeAnchor = useMemo(() => {
    const pages = layout.pages;
    if (pages.length === 0) return null;

    // Helper: max block_index on a page (includes DualDialogue so binary search stays monotonic!)
    const pageMaxBlock = (p: LayoutDocument["pages"][0]): number => {
      for (let i = p.lines.length - 1; i >= 0; i--) {
        const l = p.lines[i];
        if (
          (l.kind === "Content" ||
            l.kind === "DualDialogueLeft" ||
            l.kind === "DualDialogueRight") &&
          l.paragraph_id !== ""
        ) {
          return l.block_index;
        }
      }
      return -1;
    };

    // Binary search for the first page whose max block_index >= selectedBlockIndex
    let lo = 0;
    let hi = pages.length - 1;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      const maxBlk = pageMaxBlock(pages[mid]);
      if (maxBlk >= 0 && maxBlk < selectedBlockIndex) {
        lo = mid + 1;
      } else if (maxBlk === -1) {
        // Blank/synthetic-only page: scan forward linearly from lo to stay exact
        break;
      } else {
        hi = mid;
      }
    }

    let firstPageIndex: number | null = null;
    let firstLine: LayoutDocument["pages"][0]["lines"][0] | null = null;
    let totalLines = 0;
    let pagesMatched = 0;

    for (let pi = lo; pi < pages.length; pi++) {
      const page = pages[pi];
      let matchedOnPage = 0;
      let passedBlock = false;
      for (let li = 0; li < page.lines.length; li++) {
        const l = page.lines[li];
        if (l.kind !== "Content" || l.paragraph_id === "") continue;
        if (l.block_index === selectedBlockIndex) {
          if (firstPageIndex === null) {
            firstPageIndex = page.index;
            firstLine = l;
          }
          matchedOnPage++;
        } else if (l.block_index > selectedBlockIndex) {
          passedBlock = true;
          break;
        }
      }
      if (matchedOnPage > 0) {
        totalLines += matchedOnPage;
        pagesMatched += 1;
      }
      if (passedBlock || (pagesMatched > 0 && matchedOnPage === 0)) {
        break;
      }
    }

    if (firstPageIndex === null || !firstLine) return null;
    return {
      pageIndex: firstPageIndex,
      firstLine,
      lineCount: totalLines,
      spansMultiplePages: pagesMatched > 1,
    };
  }, [layout.pages, selectedBlockIndex]);

  // Map active DualDialogue block to its top-left page coordinates for direct on-page column editing
  const activeDualAnchor = useMemo(() => {
    if (activeBlock?.kind !== "DualDialogue") return null;
    for (const page of layout.pages) {
      let minY = Infinity;
      for (const l of page.lines) {
        if (
          l.block_index === selectedBlockIndex &&
          (l.kind === "DualDialogueLeft" || l.kind === "DualDialogueRight")
        ) {
          if (l.y_pt < minY) minY = l.y_pt;
        }
      }
      if (minY !== Infinity) {
        return { pageIndex: page.index, topPt: minY };
      }
    }
    return null;
  }, [layout.pages, selectedBlockIndex, activeBlock]);

  const queryLower = searchQuery.trim().toLowerCase();

  const docRef = useRef(doc);
  docRef.current = doc;

  // Map resolved block_index -> breakdown tags for live inline category highlighting on page.
  // Keyed on [doc.tags, doc.blocks.length, showTagHighlights] so ordinary typing keeps a stable
  // Map reference and memoized <PageLinesLayer> skips untouched pages!
  const tagsByBlock = useMemo(() => {
    if (!showTagHighlights || !doc.tags?.length) return EMPTY_TAGS_BY_BLOCK;
    const d = docRef.current;
    const map = new Map<number, { text: string; lower: string; color: string; category: string }[]>();
    for (const tg of doc.tags) {
      const clean = tg.text.trim();
      if (!clean) continue;
      const bi = resolveBlockIndex(d, tg.paragraph_id, tg.block_index);
      const color =
        BREAKDOWN_CATEGORIES.find((c) => c.key === tg.category)?.color ?? "#8E24AA";
      const arr = map.get(bi) ?? [];
      arr.push({ text: clean, lower: clean.toLowerCase(), color, category: tg.category });
      map.set(bi, arr);
    }
    return map;
  }, [doc.tags, doc.blocks.length, showTagHighlights]);

  // Pre-compute per-page ScriptNote pin arrays so unchanged pages receive a stable array reference!
  const notePinsCacheRef = useRef<Map<number, { page: LayoutDocument["pages"][0]; pins: PageNotePin[] }>>(
    new Map()
  );
  // Keyed on `notesVersion` (incremented only on note/structural/document changes) so ordinary typing
  // never linearly rescans all ~3,000 blocks just to rebuild ScriptNote pins!
  const noteMetaByBlock = useMemo(() => {
    const m = new Map<number, { count: number; color: string }>();
    for (let i = 0; i < doc.blocks.length; i++) {
      const blk = doc.blocks[i];
      if (blk.kind === "Paragraph" && blk.data.notes.length > 0) {
        m.set(i, {
          count: blk.data.notes.length,
          color: blk.data.notes[0].color || "#FFE680",
        });
      }
    }
    return m;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [notesVersion]);
  const noteMetaSignature = useMemo(() => {
    if (noteMetaByBlock.size === 0) return "";
    let sig = "";
    noteMetaByBlock.forEach((v, k) => {
      sig += `${k}:${v.count}:${v.color}|`;
    });
    return sig;
  }, [noteMetaByBlock]);
  const prevNoteSigRef = useRef("");
  if (prevNoteSigRef.current !== noteMetaSignature) {
    prevNoteSigRef.current = noteMetaSignature;
    notePinsCacheRef.current.clear();
  }

  const getStableNotePinsForPage = (page: LayoutDocument["pages"][0]): PageNotePin[] => {
    if (noteMetaByBlock.size === 0) return EMPTY_NOTE_PINS;
    const cached = notePinsCacheRef.current.get(page.index);
    if (cached && cached.page === page) return cached.pins;
    let pins: PageNotePin[] = EMPTY_NOTE_PINS;
    let seen: Set<number> | null = null;
    for (const line of page.lines) {
      if (line.kind !== "Content") continue;
      const info = noteMetaByBlock.get(line.block_index);
      if (info) {
        if (!seen) seen = new Set<number>();
        if (!seen.has(line.block_index)) {
          seen.add(line.block_index);
          if (pins === EMPTY_NOTE_PINS) pins = [];
          pins.push({
            blockIndex: line.block_index,
            yPt: line.y_pt,
            count: info.count,
            color: info.color,
          });
        }
      }
    }
    notePinsCacheRef.current.set(page.index, { page, pins });
    return pins;
  };

  // Compute paper surface colors for White / Warm / Night paper themes
  const paperBgFor = (pageColorHex: string): string => {
    if (pageColorHex !== "#FFFFFF") return pageColorHex;
    if (paperTheme === "warm") return "#FAF6EC";
    if (paperTheme === "night") return "#1D202A";
    return "#FFFFFF";
  };

  // Stable refs + callbacks so memoized <PageLinesLayer> skips reconciliation for untouched pages!
  const selectedBlockRef = useRef(selectedBlockIndex);
  selectedBlockRef.current = selectedBlockIndex;
  const crossSelRef = useRef(crossSelection);
  crossSelRef.current = crossSelection;

  const normalizedCrossSel = useMemo<NormalizedCrossSel | null>(
    () => (crossSelection ? normalizeCrossSelection(crossSelection) : null),
    [crossSelection]
  );

  const handleLineMouseDown = useCallback(
    (e: React.MouseEvent, line: PositionedLine) => {
      if (e.button === 0 && !e.shiftKey && line.kind === "Content") {
        const pt = getCaretPointFromMouse(e.clientX, e.clientY);
        beginDragAnchor({
          blockIndex: line.block_index,
          offset: pt ? pt.offset : line.char_start ?? 0,
          startX: e.clientX,
          startY: e.clientY,
          isCross: false,
        });
      }
    },
    [getCaretPointFromMouse, beginDragAnchor]
  );

  const handleLineClick = useCallback(
    (e: React.MouseEvent, line: PositionedLine) => {
      if (crossSelRef.current) {
        setCrossSelection(null);
      }
      if (e.shiftKey) {
        e.preventDefault();
        setMultiSelectRange([selectedBlockRef.current, line.block_index]);
      } else {
        setMultiSelectRange(null);
        const pt = getCaretPointFromMouse(e.clientX, e.clientY);
        onSelectBlock(line.block_index);
        requestAnimationFrame(() => {
          const ta = inlineRef.current;
          if (ta) {
            ta.focus();
            if (pt && pt.blockIndex === line.block_index) {
              const pos = Math.min(pt.offset, ta.value.length);
              ta.setSelectionRange(pos, pos);
            }
          }
        });
      }
    },
    [getCaretPointFromMouse, onSelectBlock]
  );

  const handleLineContextMenu = useCallback(
    (e: React.MouseEvent, line: PositionedLine) => {
      e.preventDefault();
      const pt = getCaretPointFromMouse(e.clientX, e.clientY);
      onSelectBlock(line.block_index);
      setContextMenu({
        x: e.clientX,
        y: e.clientY,
        blockIndex: line.block_index,
        caretOffset: pt ? pt.offset : line.char_start ?? 0,
      });
    },
    [getCaretPointFromMouse, onSelectBlock]
  );

  return (
    <div className="editor-column">
      <EditorFormatStrip
        doc={doc}
        language={language}
        selectedBlockIndex={selectedBlockIndex}
        activeBlock={activeBlock}
        activeParagraph={activeParagraph}
        availableElementOptions={availableElementOptions}
        inlineRef={inlineRef}
        crossSelection={crossSelection}
        multiSelectRange={multiSelectRange}
        activeSpellIssues={activeSpellIssues}
        spellcheckLanguage={spellcheckLanguage}
        onChangeParagraphType={onChangeParagraphType}
        onToggleStyle={onToggleStyle}
        onTogglePageBreak={onTogglePageBreak}
        onInsertDualDialogueAfter={onInsertDualDialogueAfter}
        onMergeDualDialogue={onMergeDualDialogue}
        onSplitDualDialogue={onSplitDualDialogue}
        onOpenNotesForBlock={onOpenNotesForBlock}
        onAddAlternate={onAddAlternate}
        onSwitchAlternate={onSwitchAlternate}
        onDeleteAlternate={onDeleteAlternate}
        onDeleteParagraph={onDeleteParagraph}
        onDeleteTextRange={onDeleteTextRange}
        onClearCrossSelection={() => setCrossSelection(null)}
        onClearMultiSelect={() => setMultiSelectRange(null)}
        onOpenSpellcheckModal={onOpenSpellcheckModal}
      />

      {/* Exact Coordinate Rust-Paginated Cinema Pages with Viewport Virtualization */}
      <div
        className="pages-scroll"
        ref={scrollContainerRef}
        onScroll={handlePagesScroll}
      >
        {layout.pages.map((page, pagePosIdx) => {
          const isPage42 = page.label === "42";
          const bg = paperBgFor(page.page_color_hex);

          const isVirtualizedIn =
            isPrinting ||
            layout.pages.length <= 6 ||
            (pagePosIdx >= visiblePageRange[0] && pagePosIdx <= visiblePageRange[1]) ||
            activeAnchor?.pageIndex === page.index ||
            activeDualAnchor?.pageIndex === page.index ||
            tableReadPageInfo?.pageIndex === page.index ||
            scrollToPageSignal?.pageLabel === page.label;

          if (!isVirtualizedIn) {
            return (
              <div
                key={`${page.index}-${page.label}`}
                data-page-label={page.label}
                className="page-sheet page-sheet-placeholder"
                style={{
                  width: pageWidthPx,
                  height: pageHeightPx,
                  backgroundColor: bg,
                  color: paperTextColor,
                }}
              >
                <div className={`page-badge-tag ${isPage42 ? "page42" : ""}`}>
                  p. {page.label}
                </div>
              </div>
            );
          }

          let pageMinBlk = Number.MAX_SAFE_INTEGER;
          let pageMaxBlk = -1;
          for (const line of page.lines) {
            if (line.block_index < pageMinBlk) pageMinBlk = line.block_index;
            if (line.block_index > pageMaxBlk) pageMaxBlk = line.block_index;
          }
          const notePinsOnPage = getStableNotePinsForPage(page);

          const selectedBlockOnThisPage =
            selectedBlockIndex >= pageMinBlk && selectedBlockIndex <= pageMaxBlk
              ? selectedBlockIndex
              : null;
          const isInlineHostedOnThisPage =
            selectedBlockOnThisPage !== null &&
            activeParagraph !== null &&
            !crossSelection &&
            activeAnchor !== null;
          const multiSelectOnThisPage =
            multiSelectRange &&
            Math.max(multiSelectRange[0], multiSelectRange[1]) >= pageMinBlk &&
            Math.min(multiSelectRange[0], multiSelectRange[1]) <= pageMaxBlk
              ? multiSelectRange
              : null;
          const crossSelectionOnThisPage =
            normalizedCrossSel &&
            normalizedCrossSel.eb >= pageMinBlk &&
            normalizedCrossSel.sb <= pageMaxBlk
              ? normalizedCrossSel
              : null;
          const searchFocusOnThisPage =
            activeSearchBlockIndex !== null &&
            activeSearchBlockIndex >= pageMinBlk &&
            activeSearchBlockIndex <= pageMaxBlk
              ? activeSearchBlockIndex
              : null;
          const tableReadBlockOnThisPage =
            tableReadBlockIndex !== null &&
            tableReadBlockIndex >= pageMinBlk &&
            tableReadBlockIndex <= pageMaxBlk
              ? tableReadBlockIndex
              : null;

          return (
            <div
              key={`${page.index}-${page.label}`}
              data-page-label={page.label}
              className="page-sheet"
              style={{
                width: pageWidthPx,
                height: pageHeightPx,
                backgroundColor: bg,
                color: paperTextColor,
              }}
            >
              <div className={`page-badge-tag ${isPage42 ? "page42" : ""}`}>
                p. {page.label}
              </div>

              <PageLinesLayer
                page={page}
                scale={scale}
                pageWidthPt={layout.page_width_pt}
                pageWidthPx={pageWidthPx}
                headerMarginPt={layout.header_margin_pt}
                footerMarginPt={layout.footer_margin_pt}
                fontSizePx={fontSizePx}
                lineHeightPx={lineHeightPx}
                charWidthPx={charWidthPx}
                paperTheme={paperTheme}
                paperTextColor={paperTextColor}
                sceneNumbersLeft={doc.page_layout.scene_numbers_left}
                sceneNumbersRight={doc.page_layout.scene_numbers_right}
                characterHighlights={doc.character_highlights}
                revisionTextColors={revisionTextColors}
                selectedBlockOnThisPage={selectedBlockOnThisPage}
                isInlineHostedOnThisPage={isInlineHostedOnThisPage}
                multiSelectOnThisPage={multiSelectOnThisPage}
                crossSelectionOnThisPage={crossSelectionOnThisPage}
                searchFocusOnThisPage={searchFocusOnThisPage}
                tableReadBlockOnThisPage={tableReadBlockOnThisPage}
                queryLower={queryLower}
                tagsByBlock={tagsByBlock}
                notePins={notePinsOnPage}
                onLineMouseDown={handleLineMouseDown}
                onLineClick={handleLineClick}
                onLineContextMenu={handleLineContextMenu}
                onOpenNotesForBlock={onOpenNotesForBlock}
              />

              {/* DIRECT ON-PAGE INLINE EDITOR OVERLAY (with Live Rich-Text + Spellcheck Backdrop + Multi-Page Support!) */}
              {activeParagraph &&
                activeAnchor &&
                activeAnchor.pageIndex === page.index &&
                !crossSelection && (
                  <div
                    className={`inline-editor-anchor ${
                      tableReadBlockIndex === selectedBlockIndex ? "table-read-active-anchor" : ""
                    }`}
                    style={{
                      left: activeAnchor.firstLine.x_pt * scale,
                      top:
                        activeAnchor.firstLine.y_pt * scale -
                        ((activeSpacing - 1) * lineHeightPx) / 2,
                      width: Math.max(activeAnchor.firstLine.width_pt * scale, 120),
                      backgroundColor: activeAnchor.spansMultiplePages ? bg : undefined,
                      boxShadow: activeAnchor.spansMultiplePages
                        ? "0 8px 26px rgba(0, 0, 0, 0.24)"
                        : undefined,
                      borderRadius: activeAnchor.spansMultiplePages ? 4 : undefined,
                      zIndex: activeAnchor.spansMultiplePages ? 35 : 15,
                    }}
                  >
                    <div
                      className="inline-rich-backdrop"
                      aria-hidden="true"
                      style={{
                        fontSize: fontSizePx,
                        lineHeight: `${lineHeightPx * activeSpacing}px`,
                        minHeight: `${Math.max(activeAnchor.lineCount, 1) * lineHeightPx * activeSpacing + 2}px`,
                        textTransform: activeIsAllCaps ? "uppercase" : "none",
                        textAlign:
                          activeAnchor.firstLine.alignment === "Right"
                            ? "right"
                            : activeAnchor.firstLine.alignment === "Center"
                            ? "center"
                            : "left",
                        color: activeInlineInkColor,
                      }}
                    >
                      {renderLiveRichBackdrop}
                    </div>
                    <textarea
                      ref={inlineRef}
                      className="inline-page-textarea rich-overlay"
                      value={activeText}
                      onChange={(e) => handleInlineChange(e.target.value)}
                      onKeyDown={handleInlineKeyDown}
                      onBlur={() => setElementPickerOpen(false)}
                      onPaste={handleInlinePaste}
                      onMouseDown={(e) => {
                        if (e.button === 0) {
                          const pt = getCaretPointFromMouse(e.clientX, e.clientY);
                          beginDragAnchor({
                            blockIndex: selectedBlockIndex,
                            offset: pt && pt.blockIndex === selectedBlockIndex
                              ? pt.offset
                              : e.currentTarget.selectionStart ?? 0,
                            startX: e.clientX,
                            startY: e.clientY,
                            isCross: false,
                          });
                        }
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        const pt = getCaretPointFromMouse(e.clientX, e.clientY);
                        setContextMenu({
                          x: e.clientX,
                          y: e.clientY,
                          blockIndex: selectedBlockIndex,
                          caretOffset:
                            pt && pt.blockIndex === selectedBlockIndex
                              ? pt.offset
                              : e.currentTarget.selectionStart ?? 0,
                        });
                      }}
                      spellCheck={false}
                      style={{
                        fontSize: fontSizePx,
                        lineHeight: `${lineHeightPx * activeSpacing}px`,
                        height: `${Math.max(activeAnchor.lineCount, 1) * lineHeightPx * activeSpacing + 2}px`,
                        fontWeight: activeElementSetting?.style.bold ? 700 : 400,
                        fontStyle: activeElementSetting?.style.italic ? "italic" : "normal",
                        textTransform: activeIsAllCaps ? "uppercase" : "none",
                        textAlign:
                          activeAnchor.firstLine.alignment === "Right"
                            ? "right"
                            : activeAnchor.firstLine.alignment === "Center"
                            ? "center"
                            : "left",
                        caretColor: paperTheme === "night" ? "#e8b94f" : "#111111",
                      }}
                    />

                    {/* Keyboard Element Picker Popup (Enter on empty line, Final Draft style) */}
                    {elementPickerOpen && availableElementOptions.length > 0 && (
                      <div className="floating-smarttype">
                        <div className="floating-smarttype-title">
                          {language === "it"
                            ? "Elemento · ↑↓ / Tab · Invio scegli · Esc"
                            : "Element · ↑↓ / Tab · Enter pick · Esc"}
                        </div>
                        {availableElementOptions.map((opt, idx) => (
                          <button
                            key={opt.value}
                            className={`floating-smarttype-item ${
                              idx === elementPickerIndex ? "active" : ""
                            }`}
                            onMouseEnter={() => setElementPickerIndex(idx)}
                            onMouseDown={(e) => {
                              e.preventDefault();
                              setElementPickerOpen(false);
                              applyElementTypeSwitch(parseElementTypeKey(opt.value));
                            }}
                          >
                            {opt.label}
                          </button>
                        ))}
                      </div>
                    )}

                    {/* Floating SmartType Autocomplete Popup directly under active line */}
                    {!elementPickerOpen && smartSuggestions.length > 0 && (
                      <div className="floating-smarttype">
                        <div className="floating-smarttype-title">
                          {activeText.trim().length > 0
                            ? "SmartType · ↑↓ · Tab / Enter · Esc"
                            : language === "it"
                            ? "SmartType · Clicca o digita · Invio elemento · Esc"
                            : "SmartType · Click or type · Enter element · Esc"}
                        </div>
                        {smartSuggestions.map((sug, idx) => (
                          <button
                            key={sug}
                            className={`floating-smarttype-item ${
                              idx === smartIndex ? "active" : ""
                            }`}
                            onMouseEnter={() => setSmartIndex(idx)}
                            onMouseDown={(e) => {
                              e.preventDefault();
                              onUpdateParagraphText(selectedBlockIndex, sug);
                              requestAnimationFrame(() => {
                                inlineRef.current?.focus();
                                inlineRef.current?.setSelectionRange(
                                  sug.length,
                                  sug.length
                                );
                              });
                            }}
                          >
                            {sug}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                )}

              {/* DIRECT ON-PAGE DUAL DIALOGUE COLUMN EDITOR */}
              {activeBlock?.kind === "DualDialogue" &&
                activeDualAnchor &&
                activeDualAnchor.pageIndex === page.index && (
                  <div
                    className="dual-inline-overlay"
                    style={{
                      left: 1.5 * 72 * scale,
                      top: activeDualAnchor.topPt * scale - 4,
                      width: 6.0 * 72 * scale,
                    }}
                    onClick={(e) => e.stopPropagation()}
                  >
                    <div className="dual-inline-col">
                      {activeBlock.data.left.map((p, idx) => (
                        <textarea
                          key={p.id}
                          className="dual-inline-input"
                          rows={p.element_type === "Character" ? 1 : 2}
                          value={paragraphPlainText(p)}
                          onChange={(e) =>
                            onUpdateDualDialogue(selectedBlockIndex, "left", idx, e.target.value)
                          }
                          style={{
                            fontSize: fontSizePx,
                            lineHeight: `${lineHeightPx}px`,
                            textAlign: p.element_type === "Character" ? "center" : "left",
                            textTransform: p.element_type === "Character" ? "uppercase" : "none",
                          }}
                        />
                      ))}
                    </div>
                    <div className="dual-inline-col">
                      {activeBlock.data.right.map((p, idx) => (
                        <textarea
                          key={p.id}
                          className="dual-inline-input"
                          rows={p.element_type === "Character" ? 1 : 2}
                          value={paragraphPlainText(p)}
                          onChange={(e) =>
                            onUpdateDualDialogue(selectedBlockIndex, "right", idx, e.target.value)
                          }
                          style={{
                            fontSize: fontSizePx,
                            lineHeight: `${lineHeightPx}px`,
                            textAlign: p.element_type === "Character" ? "center" : "left",
                            textTransform: p.element_type === "Character" ? "uppercase" : "none",
                          }}
                        />
                      ))}
                    </div>
                  </div>
                )}
            </div>
          );
        })}
      </div>

      {/* Right-Click Context Menu */}
      {contextMenu && (
        <Suspense fallback={null}>
          <ScriptContextMenu
            contextMenu={contextMenu}
            doc={doc}
            language={language}
            selectedBlockIndex={selectedBlockIndex}
            selectionStart={inlineRef.current?.selectionStart ?? 0}
            selectionEnd={inlineRef.current?.selectionEnd ?? 0}
            activeSpellIssues={activeSpellIssues}
            hasCrossSelection={!!crossSelection}
            onClose={() => setContextMenu(null)}
            onUpdateParagraphText={onUpdateParagraphText}
            onAddCustomDictionaryWord={onAddCustomDictionaryWord}
            onCutCrossSelection={() => {
              if (!crossSelection) return;
              const norm = normalizeCrossSelection(crossSelection);
              const txt = extractCrossSelectionText(doc, crossSelection);
              navigator.clipboard?.writeText(txt).catch(() => {});
              onDeleteTextRange(norm.sb, norm.so, norm.eb, norm.eo);
              setCrossSelection(null);
            }}
            onCopyCrossSelection={() => {
              if (!crossSelection) return;
              const txt = extractCrossSelectionText(doc, crossSelection);
              navigator.clipboard?.writeText(txt).catch(() => {});
            }}
            onDeleteCrossSelection={() => {
              if (!crossSelection) return;
              const norm = normalizeCrossSelection(crossSelection);
              onDeleteTextRange(norm.sb, norm.so, norm.eb, norm.eo);
              setCrossSelection(null);
            }}
            onPasteClipboardAtBlock={async (blockIdx) => {
              try {
                const blk = doc.blocks[blockIdx];
                const para = blk?.kind === "Paragraph" ? blk.data : null;
                const txt = await navigator.clipboard.readText();
                if (txt && para) {
                  const nonEmptyLines = txt
                    .replace(/\r\n/g, "\n")
                    .replace(/\r/g, "\n")
                    .split("\n")
                    .filter((l) => l.trim().length > 0);
                  if (nonEmptyLines.length > 1) {
                    onPasteRawText(blockIdx, txt);
                  } else {
                    const cur = paragraphPlainText(para);
                    const pos = Math.max(0, Math.min(contextMenu.caretOffset, cur.length));
                    onUpdateParagraphText(blockIdx, cur.slice(0, pos) + txt + cur.slice(pos));
                  }
                }
              } catch {
                /* clipboard unavailable */
              }
            }}
            onToggleStyle={onToggleStyle}
            onChangeParagraphType={onChangeParagraphType}
            onMergeDualDialogue={onMergeDualDialogue}
            onSplitDualDialogue={onSplitDualDialogue}
            onTogglePageBreak={onTogglePageBreak}
            onOpenNotesForBlock={onOpenNotesForBlock}
            onTagSelectionForBreakdown={onTagSelectionForBreakdown}
            onAddBookmarkAtBlock={onAddBookmarkAtBlock}
            onDeleteParagraph={onDeleteParagraph}
          />
        </Suspense>
      )}
    </div>
  );
};
