import React, { useCallback, useEffect, useRef, useState } from "react";
import { DocumentModel, LayoutDocument, paragraphPlainText } from "../types";
import {
  buildFlatVisualLines,
  findVisualLineIndex,
  stepVisualCaretLine,
  VisualCaretLine,
} from "../layoutUtils";
import { NormalizedCrossSel } from "../components/PageLinesLayer";

export interface CrossSelection {
  anchorBlock: number;
  anchorOffset: number;
  focusBlock: number;
  focusOffset: number;
}

export interface DragAnchorState {
  blockIndex: number;
  offset: number;
  startX: number;
  startY: number;
  isCross: boolean;
}

export function normalizeCrossSelection(sel: CrossSelection): NormalizedCrossSel {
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

export function extractCrossSelectionText(doc: DocumentModel, sel: CrossSelection): string {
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

interface UseCrossSelectionArgs {
  doc: DocumentModel;
  layout: LayoutDocument;
  charWidthPx: number;
  inlineRef: React.RefObject<HTMLTextAreaElement | null>;
  scrollContainerRef: React.RefObject<HTMLDivElement | null>;
  onSelectBlock: (index: number) => void;
  onDeleteTextRange: (
    startBlock: number,
    startOffset: number,
    endBlock: number,
    endOffset: number
  ) => void;
  setMultiSelectRange: React.Dispatch<React.SetStateAction<[number, number] | null>>;
}

export function useCrossSelection({
  doc,
  layout,
  charWidthPx,
  inlineRef,
  scrollContainerRef,
  onSelectBlock,
  onDeleteTextRange,
  setMultiSelectRange,
}: UseCrossSelectionArgs) {
  const [crossSelection, setCrossSelection] = useState<CrossSelection | null>(null);
  const dragAnchorRef = useRef<DragAnchorState | null>(null);
  const preferredColRef = useRef<number | null>(null);

  // Lazy per-layout flat visual lines cache: zero allocations during typing, computed on demand
  // only when the user actually navigates across lines with Arrow/Home/End!
  const flatCacheRef = useRef<{ layout: LayoutDocument | null; lines: VisualCaretLine[] }>({
    layout: null,
    lines: [],
  });
  const layoutRef = useRef(layout);
  layoutRef.current = layout;

  const getFlatVisualLines = useCallback((): VisualCaretLine[] => {
    const cur = layoutRef.current;
    if (flatCacheRef.current.layout !== cur) {
      flatCacheRef.current = { layout: cur, lines: buildFlatVisualLines(cur) };
    }
    return flatCacheRef.current.lines;
  }, []);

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
      if (!lineEl) {
        const container = scrollContainerRef.current;
        if (!container) return null;
        // Narrow layout reads to the single .page-sheet containing (or closest to) clientY (6-16x fewer DOM rects!)
        const sheets = container.querySelectorAll<HTMLElement>(".page-sheet");
        let targetSheet: HTMLElement | null = null;
        let bestSheetDy = Infinity;
        sheets.forEach((sheet) => {
          const sr = sheet.getBoundingClientRect();
          const dy = clientY < sr.top ? sr.top - clientY : clientY > sr.bottom ? clientY - sr.bottom : 0;
          if (dy < bestSheetDy) {
            bestSheetDy = dy;
            targetSheet = sheet;
          }
        });
        const scope: ParentNode = targetSheet ?? container;
        const candidates = scope.querySelectorAll<HTMLElement>(".script-line[data-block-index]");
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
    [charWidthPx, scrollContainerRef]
  );

  const dragCleanupRef = useRef<(() => void) | null>(null);
  const getCaretPointRef = useRef(getCaretPointFromMouse);
  getCaretPointRef.current = getCaretPointFromMouse;

  useEffect(() => {
    return () => {
      dragCleanupRef.current?.();
      dragCleanupRef.current = null;
    };
  }, []);

  // Attach window mousemove/mouseup listeners ONLY while a drag selection is active
  const beginDragAnchor = useCallback(
    (anchorState: DragAnchorState) => {
      dragCleanupRef.current?.();
      dragAnchorRef.current = anchorState;

      let rafId = 0;
      let pendingX = 0;
      let pendingY = 0;

      const flushDrag = () => {
        rafId = 0;
        const anchor = dragAnchorRef.current;
        if (!anchor) return;
        const pt = getCaretPointRef.current(pendingX, pendingY);
        if (!pt) return;
        if (pt.blockIndex !== anchor.blockIndex || anchor.isCross) {
          if (!anchor.isCross) {
            anchor.isCross = true;
            inlineRef.current?.blur();
            window.getSelection()?.removeAllRanges();
          }
          setMultiSelectRange(null);
          setCrossSelection((prev) => {
            if (
              prev &&
              prev.anchorBlock === anchor.blockIndex &&
              prev.anchorOffset === anchor.offset &&
              prev.focusBlock === pt.blockIndex &&
              prev.focusOffset === pt.offset
            ) {
              return prev;
            }
            return {
              anchorBlock: anchor.blockIndex,
              anchorOffset: anchor.offset,
              focusBlock: pt.blockIndex,
              focusOffset: pt.offset,
            };
          });
        }
      };

      const cleanup = () => {
        dragAnchorRef.current = null;
        if (rafId) {
          cancelAnimationFrame(rafId);
          rafId = 0;
        }
        window.removeEventListener("mousemove", onMouseMove);
        window.removeEventListener("mouseup", onMouseUp);
        if (dragCleanupRef.current === cleanup) {
          dragCleanupRef.current = null;
        }
      };

      const onMouseMove = (e: MouseEvent) => {
        const anchor = dragAnchorRef.current;
        if (!anchor) {
          cleanup();
          return;
        }
        if ((e.buttons & 1) === 0) {
          cleanup();
          return;
        }
        const moved = Math.hypot(e.clientX - anchor.startX, e.clientY - anchor.startY);
        if (moved < 4 && !anchor.isCross) return;
        if (anchor.isCross) {
          e.preventDefault();
        }
        pendingX = e.clientX;
        pendingY = e.clientY;
        if (!rafId) {
          rafId = requestAnimationFrame(flushDrag);
        }
      };

      const onMouseUp = () => {
        cleanup();
      };

      dragCleanupRef.current = cleanup;
      window.addEventListener("mousemove", onMouseMove);
      window.addEventListener("mouseup", onMouseUp);
    },
    [inlineRef, setMultiSelectRange]
  );

  const scrollBlockLineIntoView = useCallback(
    (blockIdx: number) => {
      const container = scrollContainerRef.current;
      if (!container) return;
      const el = container.querySelector<HTMLElement>(
        `.script-line[data-block-index="${blockIdx}"]`
      );
      if (el) {
        el.scrollIntoView({ block: "nearest" });
      }
    },
    [scrollContainerRef]
  );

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
    [onSelectBlock, inlineRef]
  );

  useEffect(() => {
    if (!crossSelection) return;
    const onKey = (e: KeyboardEvent) => {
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

      if (e.shiftKey && !e.altKey) {
        const applyNextFocus = (nextBlock: number, nextOffset: number) => {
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
            getFlatVisualLines(),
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
              for (let bi = crossSelection.focusBlock + 1; bi < doc.blocks.length; bi++) {
                if (doc.blocks[bi].kind === "Paragraph") {
                  applyNextFocus(bi, 0);
                  break;
                }
              }
            }
          } else if (crossSelection.focusOffset > 0) {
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
            const flat = getFlatVisualLines();
            const li = findVisualLineIndex(
              flat,
              crossSelection.focusBlock,
              crossSelection.focusOffset
            );
            const vline = flat[li];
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
    getFlatVisualLines,
    inlineRef,
    onDeleteTextRange,
    focusBlockAtOffset,
    scrollBlockLineIntoView,
  ]);

  return {
    crossSelection,
    setCrossSelection,
    dragAnchorRef,
    beginDragAnchor,
    preferredColRef,
    getFlatVisualLines,
    getCaretPointFromMouse,
    scrollBlockLineIntoView,
    focusBlockAtOffset,
  };
}
