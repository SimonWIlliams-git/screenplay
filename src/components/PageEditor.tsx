import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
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
  getElementSetting,
  nextElementOnEnter,
  nextElementOnTab,
  paragraphPlainText,
  parseElementTypeKey,
  resolveBlockIndex,
} from "../types";
import { t } from "../i18n";
import { ScriptContextMenu, ScriptContextMenuState } from "./ScriptContextMenu";
import {
  NormalizedCrossSel,
  PageLinesLayer,
  PageNotePin,
} from "./PageLinesLayer";
import {
  ParsedPasteBlock,
  buildFlatVisualLines,
  findVisualLineIndex,
  parseMultiLineScreenplayPaste,
  stepVisualCaretLine,
} from "../layoutUtils";

export type PaperTheme = "white" | "warm" | "night";
export type { ParsedPasteBlock };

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
  onUpdateParagraphText: (blockIndex: number, newText: string) => void;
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
  onPasteBlocks: (blockIndex: number, blocks: ParsedPasteBlock[]) => void;
  onDeleteBlockRange: (startIndex: number, endIndex: number) => void;
  onMoveBlock: (blockIndex: number, delta: -1 | 1) => void;
  onSplitParagraphAt: (blockIndex: number, splitPos: number) => void;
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
}

interface CrossSelection {
  anchorBlock: number;
  anchorOffset: number;
  focusBlock: number;
  focusOffset: number;
}

function normalizeCrossSelection(sel: CrossSelection): {
  sb: number;
  so: number;
  eb: number;
  eo: number;
} {
  if (
    sel.anchorBlock < sel.focusBlock ||
    (sel.anchorBlock === sel.focusBlock && sel.anchorOffset <= sel.focusOffset)
  ) {
    return {
      sb: sel.anchorBlock,
      so: sel.anchorOffset,
      eb: sel.focusBlock,
      eo: sel.focusOffset,
    };
  }
  return {
    sb: sel.focusBlock,
    so: sel.focusOffset,
    eb: sel.anchorBlock,
    eo: sel.anchorOffset,
  };
}

function extractCrossSelectionText(doc: DocumentModel, sel: CrossSelection): string {
  const { sb, so, eb, eo } = normalizeCrossSelection(sel);
  const parts: string[] = [];
  for (let i = sb; i <= eb; i++) {
    const blk = doc.blocks[i];
    if (!blk) continue;
    const raw =
      blk.kind === "Paragraph"
        ? paragraphPlainText(blk.data)
        : [...blk.data.left, ...blk.data.right].map(paragraphPlainText).join("\n");
    if (sb === eb) {
      parts.push(raw.slice(so, eo));
    } else if (i === sb) {
      parts.push(raw.slice(so));
    } else if (i === eb) {
      parts.push(raw.slice(0, eo));
    } else {
      parts.push(raw);
    }
  }
  return parts.join("\n\n");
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
  onPasteBlocks,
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
}) => {
  const inlineRef = useRef<HTMLTextAreaElement | null>(null);
  const pageRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const [smartIndex, setSmartIndex] = useState(0);
  const [smartDismissed, setSmartDismissed] = useState(false);
  const [multiSelectRange, setMultiSelectRange] = useState<[number, number] | null>(null);
  const [crossSelection, setCrossSelection] = useState<CrossSelection | null>(null);
  const dragAnchorRef = useRef<{
    blockIndex: number;
    offset: number;
    startX: number;
    startY: number;
    isCross: boolean;
  } | null>(null);
  const [activeSpellIssues, setActiveSpellIssues] = useState<SpellIssue[]>([]);
  const [visiblePageRange, setVisiblePageRange] = useState<[number, number]>([0, 8]);
  const [isPrinting, setIsPrinting] = useState(false);
  const [contextMenu, setContextMenu] = useState<ScriptContextMenuState | null>(null);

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

  const getCaretPointFromMouse = useCallback(
    (clientX: number, clientY: number): { blockIndex: number; offset: number } | null => {
      const els = document.elementsFromPoint(clientX, clientY);
      let lineEl: HTMLElement | null = null;
      for (const el of els) {
        if (el instanceof HTMLElement && el.dataset.blockIndex !== undefined) {
          lineEl = el;
          break;
        }
      }
      // Fallback: find nearest .script-line vertically on the page under cursor
      if (!lineEl) {
        const container = scrollContainerRef.current;
        if (!container) return null;
        const candidates = container.querySelectorAll<HTMLElement>(".script-line[data-block-index]");
        let bestDist = Infinity;
        candidates.forEach((cand) => {
          const r = cand.getBoundingClientRect();
          const dy = clientY < r.top ? r.top - clientY : clientY > r.bottom ? clientY - r.bottom : 0;
          const dx = clientX < r.left ? r.left - clientX : clientX > r.right ? clientX - r.right : 0;
          const dist = dy * 4 + dx;
          if (dist < bestDist) {
            bestDist = dist;
            lineEl = cand;
          }
        });
        if (!lineEl || bestDist > 120) return null;
      }

      const blockIndex = parseInt(lineEl.dataset.blockIndex || "-1", 10);
      if (isNaN(blockIndex) || blockIndex < 0) return null;
      const charStart = parseInt(lineEl.dataset.charStart || "0", 10);
      const lineLen = parseInt(lineEl.dataset.lineLen || "0", 10);
      const align = lineEl.dataset.align || "Left";
      const rect = lineEl.getBoundingClientRect();
      const textWidth = lineLen * charWidthPx;
      let textLeft = rect.left;
      if (align === "Right") {
        textLeft = rect.right - textWidth;
      } else if (align === "Center") {
        textLeft = rect.left + Math.max(0, (rect.width - textWidth) / 2);
      }
      const col = Math.max(
        0,
        Math.min(lineLen, Math.round((clientX - textLeft) / Math.max(charWidthPx, 1)))
      );
      return { blockIndex, offset: charStart + col };
    },
    [charWidthPx]
  );

  // Continuous cross-paragraph mouse drag selection (Word / FD13 style)
  useEffect(() => {
    const onMouseMove = (e: MouseEvent) => {
      const anchor = dragAnchorRef.current;
      if (!anchor) return;
      if ((e.buttons & 1) === 0) {
        dragAnchorRef.current = null;
        return;
      }
      const moved = Math.hypot(e.clientX - anchor.startX, e.clientY - anchor.startY);
      if (moved < 4 && !anchor.isCross) return;
      const pt = getCaretPointFromMouse(e.clientX, e.clientY);
      if (!pt) return;
      if (pt.blockIndex !== anchor.blockIndex || anchor.isCross) {
        if (!anchor.isCross) {
          anchor.isCross = true;
          inlineRef.current?.blur();
          window.getSelection()?.removeAllRanges();
        }
        e.preventDefault();
        setMultiSelectRange(null);
        setCrossSelection({
          anchorBlock: anchor.blockIndex,
          anchorOffset: anchor.offset,
          focusBlock: pt.blockIndex,
          focusOffset: pt.offset,
        });
      }
    };
    const onMouseUp = () => {
      dragAnchorRef.current = null;
    };
    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
    return () => {
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
    };
  }, [getCaretPointFromMouse]);

  const preferredColRef = useRef<number | null>(null);
  const flatVisualLines = useMemo(() => buildFlatVisualLines(layout), [layout]);

  const scrollBlockLineIntoView = useCallback((blockIdx: number) => {
    const container = scrollContainerRef.current;
    if (!container) return;
    const el = container.querySelector<HTMLElement>(`.script-line[data-block-index="${blockIdx}"]`);
    if (el) {
      el.scrollIntoView({ block: "nearest" });
    }
  }, []);

  const focusBlockAtOffset = useCallback(
    (blockIdx: number, startOffset: number, endOffset?: number, dir?: "forward" | "backward") => {
      onSelectBlock(blockIdx);
      const lo = endOffset !== undefined ? Math.min(startOffset, endOffset) : startOffset;
      const hi = endOffset !== undefined ? Math.max(startOffset, endOffset) : startOffset;
      requestAnimationFrame(() => {
        const ta = inlineRef.current;
        if (ta) {
          ta.focus();
          const len = ta.value.length;
          ta.setSelectionRange(Math.min(lo, len), Math.min(hi, len), dir ?? "forward");
        }
      });
    },
    [onSelectBlock]
  );

  // Cross-paragraph selection keyboard shortcuts + continuous Shift+Arrow extension/contraction!
  useEffect(() => {
    if (!crossSelection) return;
    const onKey = (e: KeyboardEvent) => {
      // Ignore keys typed inside inputs/modals outside the script
      const targetTag = (e.target as HTMLElement | null)?.tagName;
      if (targetTag === "INPUT" || (targetTag === "TEXTAREA" && e.target !== inlineRef.current)) {
        return;
      }

      const norm = normalizeCrossSelection(crossSelection);
      if (e.key === "Escape") {
        e.preventDefault();
        setCrossSelection(null);
        preferredColRef.current = null;
        focusBlockAtOffset(crossSelection.focusBlock, crossSelection.focusOffset);
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
        e.preventDefault();
        if (doc.blocks.length > 0) {
          const lastIdx = doc.blocks.length - 1;
          const lastBlk = doc.blocks[lastIdx];
          const lastLen =
            lastBlk.kind === "Paragraph" ? paragraphPlainText(lastBlk.data).length : 0;
          setCrossSelection({
            anchorBlock: 0,
            anchorOffset: 0,
            focusBlock: lastIdx,
            focusOffset: lastLen,
          });
        }
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c") {
        e.preventDefault();
        const txt = extractCrossSelectionText(doc, crossSelection);
        navigator.clipboard?.writeText(txt).catch(() => {});
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "x") {
        e.preventDefault();
        const txt = extractCrossSelectionText(doc, crossSelection);
        navigator.clipboard?.writeText(txt).catch(() => {});
        onDeleteTextRange(norm.sb, norm.so, norm.eb, norm.eo);
        setCrossSelection(null);
        preferredColRef.current = null;
        return;
      }
      if (e.key === "Delete" || e.key === "Backspace") {
        e.preventDefault();
        onDeleteTextRange(norm.sb, norm.so, norm.eb, norm.eo);
        setCrossSelection(null);
        preferredColRef.current = null;
        return;
      }

      // Collapse cross-selection cleanly on plain Arrow keys (without Shift)
      if (
        !e.shiftKey &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey &&
        (e.key === "ArrowUp" ||
          e.key === "ArrowDown" ||
          e.key === "ArrowLeft" ||
          e.key === "ArrowRight")
      ) {
        e.preventDefault();
        setCrossSelection(null);
        preferredColRef.current = null;
        if (e.key === "ArrowLeft" || e.key === "ArrowUp") {
          focusBlockAtOffset(norm.sb, norm.so);
        } else {
          focusBlockAtOffset(norm.eb, norm.eo);
        }
        return;
      }

      // Continuous Shift+Arrow / Shift+Home / Shift+End keyboard selection!
      if (e.shiftKey && !e.altKey) {
        const applyNextFocus = (nextBlock: number, nextOffset: number) => {
          // If focus returned back inside the starting anchor paragraph, hand off seamlessly to native textarea!
          if (nextBlock === crossSelection.anchorBlock) {
            setCrossSelection(null);
            const dir = nextOffset < crossSelection.anchorOffset ? "backward" : "forward";
            focusBlockAtOffset(nextBlock, crossSelection.anchorOffset, nextOffset, dir);
            return;
          }
          setCrossSelection({
            anchorBlock: crossSelection.anchorBlock,
            anchorOffset: crossSelection.anchorOffset,
            focusBlock: nextBlock,
            focusOffset: nextOffset,
          });
          scrollBlockLineIntoView(nextBlock);
        };

        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault();
          const dir: -1 | 1 = e.key === "ArrowDown" ? 1 : -1;
          const stepped = stepVisualCaretLine(
            flatVisualLines,
            crossSelection.focusBlock,
            crossSelection.focusOffset,
            dir,
            preferredColRef.current ?? undefined
          );
          if (stepped) {
            preferredColRef.current = stepped.col;
            applyNextFocus(stepped.blockIndex, stepped.offset);
          }
          return;
        }

        if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
          e.preventDefault();
          preferredColRef.current = null;
          const curBlk = doc.blocks[crossSelection.focusBlock];
          const curLen =
            curBlk?.kind === "Paragraph" ? paragraphPlainText(curBlk.data).length : 0;
          if (e.key === "ArrowRight") {
            if (crossSelection.focusOffset < curLen) {
              applyNextFocus(crossSelection.focusBlock, crossSelection.focusOffset + 1);
            } else {
              // Step to next Paragraph block
              for (let bi = crossSelection.focusBlock + 1; bi < doc.blocks.length; bi++) {
                if (doc.blocks[bi].kind === "Paragraph") {
                  applyNextFocus(bi, 0);
                  break;
                }
              }
            }
          } else {
            if (crossSelection.focusOffset > 0) {
              applyNextFocus(crossSelection.focusBlock, crossSelection.focusOffset - 1);
            } else {
              for (let bi = crossSelection.focusBlock - 1; bi >= 0; bi--) {
                const b = doc.blocks[bi];
                if (b.kind === "Paragraph") {
                  applyNextFocus(bi, paragraphPlainText(b.data).length);
                  break;
                }
              }
            }
          }
          return;
        }

        if (e.key === "Home" || e.key === "End") {
          e.preventDefault();
          preferredColRef.current = null;
          if (e.ctrlKey || e.metaKey) {
            if (e.key === "Home") {
              applyNextFocus(0, 0);
            } else {
              const lastIdx = doc.blocks.length - 1;
              const lastBlk = doc.blocks[lastIdx];
              const lastLen =
                lastBlk?.kind === "Paragraph" ? paragraphPlainText(lastBlk.data).length : 0;
              applyNextFocus(lastIdx, lastLen);
            }
          } else {
            const li = findVisualLineIndex(
              flatVisualLines,
              crossSelection.focusBlock,
              crossSelection.focusOffset
            );
            const vline = flatVisualLines[li];
            if (vline) {
              applyNextFocus(
                vline.blockIndex,
                e.key === "Home" ? vline.charStart : vline.charEnd
              );
            }
          }
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [
    crossSelection,
    doc,
    flatVisualLines,
    onDeleteTextRange,
    focusBlockAtOffset,
    scrollBlockLineIntoView,
  ]);

  // Viewport virtualization tracker: renders full DOM lines ONLY for visible pages (±3 buffer)
  // so 150-page screenplays scroll & edit at 60fps with minimal DOM nodes!
  const updateVisibleRange = useCallback(() => {
    const sc = scrollContainerRef.current;
    if (!sc) return;
    const stride = pageHeightPx + 28;
    if (stride <= 0) return;
    const top = Math.max(0, sc.scrollTop - 26);
    const first = Math.max(0, Math.floor(top / stride) - 3);
    const last = Math.min(
      Math.max(layout.pages.length - 1, 0),
      Math.ceil((top + sc.clientHeight) / stride) + 3
    );
    setVisiblePageRange((prev) =>
      prev[0] === first && prev[1] === last ? prev : [first, last]
    );
  }, [pageHeightPx, layout.pages.length]);

  useEffect(() => {
    updateVisibleRange();
  }, [updateVisibleRange, layout.pages.length, zoom]);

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
    if (scrollToPageSignal) {
      const el = pageRefs.current[scrollToPageSignal.pageLabel];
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
  const activeElementSetting = useMemo(
    () => (activeParagraph ? getElementSetting(doc, activeParagraph.element_type) : undefined),
    [doc, activeParagraph]
  );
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
    if (activeParagraph) {
      const ak = elementTypeKey(activeParagraph.element_type);
      if (!seen.has(ak)) {
        opts.push({
          value: ak,
          label: `${elementLabel(activeParagraph.element_type)} (Custom)`,
        });
      }
    }
    return opts;
  }, [doc.element_settings, activeParagraph]);

  // Reset SmartType popup state when switching blocks
  useEffect(() => {
    setSmartIndex(0);
    setSmartDismissed(false);
  }, [selectedBlockIndex, activeText]);

  // Live debounced native Windows Spellcheck on the active paragraph
  useEffect(() => {
    if (!spellcheckEnabled || !activeParagraph || activeText.trim().length < 2) {
      setActiveSpellIssues([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      const extraIgnore = [
        ...doc.smart_type.characters,
        ...doc.smart_type.locations,
        ...customDictionary,
      ];
      invoke<SpellIssue[]>("spellcheck_text_cmd", {
        text: activeText,
        language: spellcheckLanguage,
        extraIgnore,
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
    activeParagraph,
    activeText,
    doc.smart_type.characters,
    doc.smart_type.locations,
  ]);

  // Render active paragraph runs with exact inline bold/italic/underline/strikethrough
  // AND live spellcheck red wavy underlines synchronized 1:1 beneath the transparent textarea!
  const renderLiveRichBackdrop = useMemo(() => {
    if (!activeParagraph) return null;
    if (activeText.length === 0) {
      return (
        <span style={{ opacity: 0.35 }}>{elementLabel(activeParagraph.element_type)}</span>
      );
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
      const baseStyle: React.CSSProperties = {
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
  }, [activeParagraph, activeText, activeSpellIssues, activeElementSetting]);

  // SmartType live suggestions
  const smartSuggestions = useMemo(() => {
    if (!activeParagraph || smartDismissed) return [];
    const upper = activeText.toUpperCase();
    const trimmed = upper.trim();

    if (activeParagraph.element_type === "Character") {
      if (upper.includes("(")) {
        const prefix = upper.slice(upper.lastIndexOf("("));
        return doc.smart_type.extensions
          .filter((ext) => ext.toUpperCase().startsWith(prefix))
          .map((ext) => {
            const base = activeText.slice(0, activeText.lastIndexOf("(")).trimEnd();
            return `${base} ${ext}`;
          })
          .slice(0, 6);
      }
      if (!trimmed) return doc.smart_type.characters.slice(0, 6);
      return doc.smart_type.characters
        .filter((c) => c.startsWith(trimmed) && c !== trimmed)
        .slice(0, 6);
    }

    if (activeParagraph.element_type === "SceneHeading") {
      if (!trimmed) return doc.smart_type.scene_intros.map((i) => `${i} `).slice(0, 5);
      if (!trimmed.includes(".") && trimmed.length <= 8) {
        return doc.smart_type.scene_intros
          .filter((i) => i.startsWith(trimmed))
          .map((i) => `${i} `)
          .slice(0, 5);
      }
      if (upper.includes(" - ")) {
        const afterDash = upper.slice(upper.lastIndexOf(" - ") + 3).trim();
        const prefix = activeText.slice(0, activeText.lastIndexOf(" - ") + 3);
        return doc.smart_type.times_of_day
          .filter((t) => t.startsWith(afterDash) && t !== afterDash)
          .map((t) => `${prefix}${t}`)
          .slice(0, 6);
      }
      const introMatch = doc.smart_type.scene_intros.find((intro) =>
        upper.startsWith(`${intro} `)
      );
      if (introMatch) {
        const locPrefix = upper.slice(introMatch.length + 1).trim();
        return doc.smart_type.locations
          .filter((l) => l.startsWith(locPrefix) && l !== locPrefix)
          .map((l) => `${introMatch} ${l} - `)
          .slice(0, 6);
      }
    }

    if (activeParagraph.element_type === "Transition") {
      return doc.smart_type.transitions
        .filter((t) => t.startsWith(trimmed) && t !== trimmed)
        .slice(0, 6);
    }

    return [];
  }, [activeParagraph, activeText, doc.smart_type, smartDismissed]);

  const handleInlineChange = (val: string) => {
    if (!activeParagraph) return;
    const detected = autoDetectElement(activeParagraph.element_type, val);
    if (detected) {
      onChangeParagraphType(selectedBlockIndex, detected);
    }
    onUpdateParagraphText(selectedBlockIndex, val);
  };

  const handleInlineKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (!activeParagraph) return;
    const ta = e.currentTarget;
    const selStart = ta.selectionStart ?? 0;
    const selEnd = ta.selectionEnd ?? 0;

    // Escape dismisses SmartType popup
    if (e.key === "Escape" && smartSuggestions.length > 0) {
      e.preventDefault();
      setSmartDismissed(true);
      return;
    }

    // Navigate SmartType popup with Alt+Down / Down when popup is visible and on single line
    if (smartSuggestions.length > 0 && activeText.trim().length > 0) {
      if (e.key === "ArrowDown" && e.altKey) {
        e.preventDefault();
        setSmartIndex((i) => (i + 1) % smartSuggestions.length);
        return;
      }
      if (e.key === "ArrowUp" && e.altKey) {
        e.preventDefault();
        setSmartIndex((i) => (i - 1 + smartSuggestions.length) % smartSuggestions.length);
        return;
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
        const nextType = STANDARD_ELEMENTS[idx].key;
        onChangeParagraphType(selectedBlockIndex, nextType);
        if (nextType === "Parenthetical" && activeText.trim() === "") {
          onUpdateParagraphText(selectedBlockIndex, "()");
          requestAnimationFrame(() => ta.setSelectionRange(1, 1));
        }
        return;
      }
    }

    // Tab: accept SmartType suggestion OR smart-cycle element type
    if (e.key === "Tab") {
      e.preventDefault();
      if (smartSuggestions.length > 0 && activeText.trim().length > 0) {
        const chosen = smartSuggestions[smartIndex] ?? smartSuggestions[0];
        onUpdateParagraphText(selectedBlockIndex, chosen);
        requestAnimationFrame(() => ta.setSelectionRange(chosen.length, chosen.length));
      } else {
        const nextType = nextElementOnTab(activeParagraph.element_type);
        onChangeParagraphType(selectedBlockIndex, nextType);
        if (nextType === "Parenthetical" && activeText.trim() === "") {
          onUpdateParagraphText(selectedBlockIndex, "()");
          requestAnimationFrame(() => ta.setSelectionRange(1, 1));
        }
      }
      return;
    }

    // Enter (without Shift):
    // - On empty paragraph: smartly cycle element (Dialogue -> Action, Action -> Character, etc.)
    // - Mid-paragraph: split paragraph cleanly at caret
    // - At end: insert next logical element
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      if (activeText.trim() === "") {
        const nextType =
          activeParagraph.element_type === "Action"
            ? "Character"
            : activeParagraph.element_type === "Character"
            ? "SceneHeading"
            : "Action";
        onChangeParagraphType(selectedBlockIndex, nextType);
        return;
      }
      if (selStart < activeText.length && selStart > 0) {
        onSplitParagraphAt(selectedBlockIndex, selStart);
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
        const curLineIdx = findVisualLineIndex(flatVisualLines, selectedBlockIndex, focusOffset);
        const curLine = flatVisualLines[curLineIdx];
        const nextLine = flatVisualLines[curLineIdx + dir];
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
        const curLineIdx = findVisualLineIndex(flatVisualLines, selectedBlockIndex, selStart);
        const curLine = flatVisualLines[curLineIdx];
        const prevLine = flatVisualLines[curLineIdx - 1];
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
        const curLineIdx = findVisualLineIndex(flatVisualLines, selectedBlockIndex, selStart);
        const curLine = flatVisualLines[curLineIdx];
        const nextLine = flatVisualLines[curLineIdx + 1];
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

  // Smart multi-paragraph screenplay paste: turns pasted multi-line blocks into proper elements!
  const handleInlinePaste = (e: React.ClipboardEvent<HTMLTextAreaElement>) => {
    const pasted = e.clipboardData.getData("text/plain");
    if (!pasted || !pasted.includes("\n")) return;
    const parsed = parseMultiLineScreenplayPaste(pasted);
    if (parsed.length > 1) {
      e.preventDefault();
      onPasteBlocks(selectedBlockIndex, parsed);
    }
  };

  // Map selected block to its first positioned anchor AND total line count across ALL pages
  // (so paragraphs split across a page break expand cleanly without clipping trailing lines!)
  const activeAnchor = useMemo(() => {
    let firstPageIndex: number | null = null;
    let firstLine: LayoutDocument["pages"][0]["lines"][0] | null = null;
    let totalLines = 0;
    let pagesMatched = 0;

    for (const page of layout.pages) {
      const matching = page.lines.filter(
        (l) =>
          l.block_index === selectedBlockIndex &&
          l.kind === "Content" &&
          l.paragraph_id !== ""
      );
      if (matching.length > 0) {
        if (firstPageIndex === null) {
          firstPageIndex = page.index;
          firstLine = matching[0];
        }
        totalLines += matching.length;
        pagesMatched += 1;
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
      const leftLines = page.lines.filter(
        (l) => l.block_index === selectedBlockIndex && l.kind === "DualDialogueLeft"
      );
      const rightLines = page.lines.filter(
        (l) => l.block_index === selectedBlockIndex && l.kind === "DualDialogueRight"
      );
      if (leftLines.length > 0 || rightLines.length > 0) {
        const minY = Math.min(
          ...[...leftLines, ...rightLines].map((l) => l.y_pt)
        );
        return { pageIndex: page.index, topPt: minY };
      }
    }
    return null;
  }, [layout.pages, selectedBlockIndex, activeBlock]);

  const queryLower = searchQuery.trim().toLowerCase();

  // Map resolved block_index -> breakdown tags for live inline category highlighting on page
  const tagsByBlock = useMemo(() => {
    const map = new Map<number, { text: string; lower: string; color: string; category: string }[]>();
    if (!showTagHighlights || !doc.tags?.length) return map;
    for (const tg of doc.tags) {
      const clean = tg.text.trim();
      if (!clean) continue;
      const bi = resolveBlockIndex(doc, tg.paragraph_id, tg.block_index);
      const color =
        BREAKDOWN_CATEGORIES.find((c) => c.key === tg.category)?.color ?? "#8E24AA";
      const arr = map.get(bi) ?? [];
      arr.push({ text: clean, lower: clean.toLowerCase(), color, category: tg.category });
      map.set(bi, arr);
    }
    return map;
  }, [doc, showTagHighlights]);

  // Compute paper surface colors for White / Warm / Night paper themes
  const paperBgFor = (pageColorHex: string): string => {
    if (pageColorHex !== "#FFFFFF") return pageColorHex;
    if (paperTheme === "warm") return "#FAF6EC";
    if (paperTheme === "night") return "#1D202A";
    return "#FFFFFF";
  };
  const paperTextColor = paperTheme === "night" ? "#E6EAF3" : "#111111";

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
        dragAnchorRef.current = {
          blockIndex: line.block_index,
          offset: pt ? pt.offset : line.char_start ?? 0,
          startX: e.clientX,
          startY: e.clientY,
          isCross: false,
        };
      }
    },
    [getCaretPointFromMouse]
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
      {/* Slim Compact Format & Element Ribbon (No detached text box!) */}
      <div className="format-strip">
        {activeParagraph ? (
          <>
            <select
              className="select-control"
              value={elementTypeKey(activeParagraph.element_type)}
              onChange={(e) => {
                onChangeParagraphType(
                  selectedBlockIndex,
                  parseElementTypeKey(e.target.value)
                );
                inlineRef.current?.focus();
              }}
              style={{ minWidth: 150 }}
            >
              {availableElementOptions.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>

            <div className="fmt-buttons">
              <button
                className={`btn fmt-btn ${activeParagraph.runs.some((r) => r.style.bold) ? "active" : ""}`}
                title="Bold (Ctrl+B)"
                onMouseDown={(e) => {
                  e.preventDefault();
                  const ta = inlineRef.current;
                  onToggleStyle(
                    selectedBlockIndex,
                    "bold",
                    ta?.selectionStart ?? 0,
                    ta?.selectionEnd ?? 0
                  );
                }}
              >
                <strong>B</strong>
              </button>
              <button
                className={`btn fmt-btn ${activeParagraph.runs.some((r) => r.style.italic) ? "active" : ""}`}
                title="Italic (Ctrl+I)"
                onMouseDown={(e) => {
                  e.preventDefault();
                  const ta = inlineRef.current;
                  onToggleStyle(
                    selectedBlockIndex,
                    "italic",
                    ta?.selectionStart ?? 0,
                    ta?.selectionEnd ?? 0
                  );
                }}
              >
                <em>I</em>
              </button>
              <button
                className={`btn fmt-btn ${activeParagraph.runs.some((r) => r.style.underline) ? "active" : ""}`}
                title="Underline (Ctrl+U)"
                onMouseDown={(e) => {
                  e.preventDefault();
                  const ta = inlineRef.current;
                  onToggleStyle(
                    selectedBlockIndex,
                    "underline",
                    ta?.selectionStart ?? 0,
                    ta?.selectionEnd ?? 0
                  );
                }}
              >
                <u>U</u>
              </button>
            </div>

            <button
              className={`btn ${activeParagraph.starts_new_page ? "active" : ""}`}
              title="Toggle Forced Page Break before this paragraph (Ctrl+Enter)"
              onClick={() => onTogglePageBreak(selectedBlockIndex)}
            >
              Page Break
            </button>
            <button
              className="btn"
              title="Insert Dual Dialogue block below"
              onClick={() => onInsertDualDialogueAfter(selectedBlockIndex)}
            >
              || Dual
            </button>
            {(activeParagraph.element_type === "Character" ||
              activeParagraph.element_type === "Parenthetical" ||
              activeParagraph.element_type === "Dialogue") && (
              <button
                className="btn"
                title={
                  language === "it"
                    ? "Unisci questa battuta con la successiva in Dual Dialogue (1 click)"
                    : "Merge this dialogue with the next speaker into Dual Dialogue (1 click)"
                }
                onClick={() => onMergeDualDialogue(selectedBlockIndex)}
              >
                {language === "it" ? "Unisci Dual" : "Merge Dual"}
              </button>
            )}
            <button
              className={`btn ${activeParagraph.notes.length > 0 ? "active" : ""}`}
              title="Open ScriptNotes for this paragraph"
              onClick={() => onOpenNotesForBlock(selectedBlockIndex)}
            >
              {t(language, "notes")} ({activeParagraph.notes.length})
            </button>

            {/* FD13-style Alternate Dialogues Switcher */}
            {(activeParagraph.element_type === "Dialogue" ||
              (activeParagraph.alternates && activeParagraph.alternates.length > 0)) && (
              <div style={{ display: "inline-flex", alignItems: "center", gap: 3 }}>
                {activeParagraph.alternates && activeParagraph.alternates.length > 1 && (
                  <>
                    <button
                      className="btn"
                      style={{ padding: "2px 6px", fontSize: 11 }}
                      title={language === "it" ? "Versione alternativa precedente" : "Previous alternate take"}
                      onClick={() => {
                        const total = activeParagraph.alternates!.length;
                        const cur = activeParagraph.active_alternate ?? 0;
                        onSwitchAlternate(selectedBlockIndex, (cur - 1 + total) % total);
                      }}
                    >
                      ◀
                    </button>
                    <span style={{ fontSize: 11, fontWeight: 700, color: "var(--accent)", padding: "0 3px" }}>
                      Alt {(activeParagraph.active_alternate ?? 0) + 1}/{activeParagraph.alternates.length}
                    </span>
                    <button
                      className="btn"
                      style={{ padding: "2px 6px", fontSize: 11 }}
                      title={language === "it" ? "Versione alternativa successiva" : "Next alternate take"}
                      onClick={() => {
                        const total = activeParagraph.alternates!.length;
                        const cur = activeParagraph.active_alternate ?? 0;
                        onSwitchAlternate(selectedBlockIndex, (cur + 1) % total);
                      }}
                    >
                      ▶
                    </button>
                    <button
                      className="btn"
                      style={{ padding: "2px 5px", fontSize: 11 }}
                      title={language === "it" ? "Elimina questa alternativa" : "Delete current alternate"}
                      onClick={() => onDeleteAlternate(selectedBlockIndex)}
                    >
                      ×
                    </button>
                  </>
                )}
                <button
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  title={
                    language === "it"
                      ? "Salva una nuova battuta alternativa dentro questo blocco"
                      : "Create an alternate dialogue take inside this block"
                  }
                  onClick={() => onAddAlternate(selectedBlockIndex)}
                >
                  + Alt
                </button>
              </div>
            )}
          </>
        ) : activeBlock?.kind === "DualDialogue" ? (
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span style={{ fontSize: 12, color: "var(--accent)", fontWeight: 700 }}>
              || DUAL DIALOGUE
            </span>
            <button
              className="btn"
              onClick={() => onSplitDualDialogue(selectedBlockIndex)}
              title={
                language === "it"
                  ? "Dividi in dialoghi normali sequenziali"
                  : "Split back into normal sequential dialogue"
              }
            >
              {language === "it" ? "Dividi Dual" : "Split Dual"}
            </button>
            <button
              className="btn"
              onClick={() => onDeleteParagraph(selectedBlockIndex)}
            >
              {language === "it" ? "Elimina" : "Delete"}
            </button>
          </div>
        ) : null}

        {crossSelection ? (
          <span
            style={{
              marginLeft: "auto",
              fontSize: 11,
              color: "var(--accent)",
              fontWeight: 600,
              display: "flex",
              alignItems: "center",
              gap: 6,
            }}
          >
            {language === "it" ? "Selezione continua" : "Text selection"}
            <button
              className="btn"
              style={{ padding: "2px 7px", fontSize: 11 }}
              onClick={() => {
                const txt = extractCrossSelectionText(doc, crossSelection);
                navigator.clipboard?.writeText(txt).catch(() => {});
              }}
            >
              {language === "it" ? "Copia" : "Copy"}
            </button>
            <button
              className="btn"
              style={{ padding: "2px 7px", fontSize: 11 }}
              onClick={() => {
                const norm = normalizeCrossSelection(crossSelection);
                const txt = extractCrossSelectionText(doc, crossSelection);
                navigator.clipboard?.writeText(txt).catch(() => {});
                onDeleteTextRange(norm.sb, norm.so, norm.eb, norm.eo);
                setCrossSelection(null);
              }}
            >
              {language === "it" ? "Taglia" : "Cut"}
            </button>
            <button
              className="btn"
              style={{ padding: "2px 7px", fontSize: 11 }}
              onClick={() => setCrossSelection(null)}
            >
              Esc
            </button>
          </span>
        ) : multiSelectRange ? (
          <span
            style={{
              marginLeft: "auto",
              fontSize: 11,
              color: "var(--accent)",
              fontWeight: 600,
              display: "flex",
              alignItems: "center",
              gap: 8,
            }}
          >
            {Math.abs(multiSelectRange[1] - multiSelectRange[0]) + 1}{" "}
            {t(language, "multiSelected")}
            <button
              className="btn"
              style={{ padding: "2px 7px", fontSize: 11 }}
              onClick={() => setMultiSelectRange(null)}
            >
              Esc
            </button>
          </span>
        ) : (
          <span
            style={{
              marginLeft: "auto",
              fontSize: 11,
              color: "var(--text-muted)",
              display: "flex",
              alignItems: "center",
              gap: 8,
            }}
          >
            <button
              className={`btn ${activeSpellIssues.length > 0 ? "active" : ""}`}
              style={{ padding: "2px 8px", fontSize: 11 }}
              title={
                language === "it"
                  ? "Controllo ortografico e dizionario personalizzato"
                  : "Spellcheck & Custom Dictionary"
              }
              onClick={onOpenSpellcheckModal}
            >
              ABC {spellcheckLanguage}
              {activeSpellIssues.length > 0 ? ` (${activeSpellIssues.length})` : ""}
            </button>
            <span>{t(language, "pasteHint")}</span>
          </span>
        )}
      </div>

      {/* Exact Coordinate Rust-Paginated Cinema Pages with Viewport Virtualization */}
      <div
        className="pages-scroll"
        ref={scrollContainerRef}
        onScroll={updateVisibleRange}
      >
        {layout.pages.map((page, pagePosIdx) => {
          const isPage42 = page.label === "42";
          const bg = paperBgFor(page.page_color_hex);

          const isVirtualizedIn =
            isPrinting ||
            layout.pages.length <= 16 ||
            (pagePosIdx >= visiblePageRange[0] && pagePosIdx <= visiblePageRange[1]) ||
            activeAnchor?.pageIndex === page.index ||
            scrollToPageSignal?.pageLabel === page.label;

          if (!isVirtualizedIn) {
            return (
              <div
                key={`${page.index}-${page.label}`}
                ref={(el) => {
                  pageRefs.current[page.label] = el;
                }}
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
              </div>
            );
          }

          // Collect unique paragraphs on this page that carry ScriptNotes so we show margin note pins
          let notePinsOnPage: PageNotePin[] = EMPTY_NOTE_PINS;
          let seenNoteBlocks: Set<number> | null = null;
          let pageMinBlk = Number.MAX_SAFE_INTEGER;
          let pageMaxBlk = -1;
          for (const line of page.lines) {
            if (line.block_index < pageMinBlk) pageMinBlk = line.block_index;
            if (line.block_index > pageMaxBlk) pageMaxBlk = line.block_index;
            if (line.kind === "Content") {
              const blk = doc.blocks[line.block_index];
              if (blk?.kind === "Paragraph" && blk.data.notes.length > 0) {
                if (!seenNoteBlocks) seenNoteBlocks = new Set<number>();
                if (!seenNoteBlocks.has(line.block_index)) {
                  seenNoteBlocks.add(line.block_index);
                  if (notePinsOnPage === EMPTY_NOTE_PINS) notePinsOnPage = [];
                  notePinsOnPage.push({
                    blockIndex: line.block_index,
                    yPt: line.y_pt,
                    count: blk.data.notes.length,
                    color: blk.data.notes[0].color || "#FFE680",
                  });
                }
              }
            }
          }

          const selectedBlockOnThisPage =
            selectedBlockIndex >= pageMinBlk && selectedBlockIndex <= pageMaxBlk
              ? selectedBlockIndex
              : null;
          const isInlineHostedOnThisPage =
            selectedBlockOnThisPage !== null &&
            activeParagraph !== null &&
            activeAnchor?.pageIndex === page.index;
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

          return (
            <div
              key={`${page.index}-${page.label}`}
              ref={(el) => {
                pageRefs.current[page.label] = el;
              }}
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
                selectedBlockOnThisPage={selectedBlockOnThisPage}
                isInlineHostedOnThisPage={isInlineHostedOnThisPage}
                multiSelectOnThisPage={multiSelectOnThisPage}
                crossSelectionOnThisPage={crossSelectionOnThisPage}
                searchFocusOnThisPage={searchFocusOnThisPage}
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
                    className="inline-editor-anchor"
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
                        color: paperTextColor,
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
                      onPaste={handleInlinePaste}
                      onMouseDown={(e) => {
                        if (e.button === 0) {
                          const pt = getCaretPointFromMouse(e.clientX, e.clientY);
                          dragAnchorRef.current = {
                            blockIndex: selectedBlockIndex,
                            offset: pt && pt.blockIndex === selectedBlockIndex
                              ? pt.offset
                              : e.currentTarget.selectionStart ?? 0,
                            startX: e.clientX,
                            startY: e.clientY,
                            isCross: false,
                          };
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

                    {/* Floating SmartType Autocomplete Popup directly under active line */}
                    {smartSuggestions.length > 0 && (
                      <div className="floating-smarttype">
                        <div className="floating-smarttype-title">
                          SmartType &middot; Tab to accept &middot; Esc to hide
                        </div>
                        {smartSuggestions.map((sug, idx) => (
                          <button
                            key={sug}
                            className={`floating-smarttype-item ${
                              idx === smartIndex ? "active" : ""
                            }`}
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
                const parsed = parseMultiLineScreenplayPaste(txt);
                if (parsed.length > 1) {
                  onPasteBlocks(blockIdx, parsed);
                } else {
                  onUpdateParagraphText(blockIdx, paragraphPlainText(para) + txt);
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
      )}
    </div>
  );
};
