import {
  DocumentModel,
  LayoutDelta,
  LayoutDocument,
  paragraphPlainText,
} from "./types";

export function countTextWords(text: string): number {
  const trimmed = text.trim();
  return trimmed ? trimmed.split(/\s+/).length : 0;
}

export function countDocWords(doc: DocumentModel): number {
  let words = 0;
  for (const b of doc.blocks) {
    if (b.kind === "Paragraph") {
      words += countTextWords(paragraphPlainText(b.data));
    } else {
      for (const p of [...b.data.left, ...b.data.right]) {
        words += countTextWords(paragraphPlainText(p));
      }
    }
  }
  return words;
}

export function applyLayoutDelta(
  prev: LayoutDocument | null,
  delta: LayoutDelta
): LayoutDocument | null {
  if (!prev) return prev;
  const nextPages = prev.pages.slice(0, delta.total_pages);
  for (const [idx, pg] of delta.changed_pages) {
    nextPages[idx] = pg;
  }
  return {
    ...prev,
    total_pages: delta.total_pages,
    estimated_minutes: delta.estimated_minutes,
    pages: nextPages,
    scenes: delta.scenes ?? prev.scenes,
  };
}

export interface VisualCaretLine {
  pageIndex: number;
  blockIndex: number;
  charStart: number;
  charEnd: number;
}

/** Build ordered flat list of visual content lines across all pages for continuous keyboard navigation. */
export function buildFlatVisualLines(layout: LayoutDocument): VisualCaretLine[] {
  const out: VisualCaretLine[] = [];
  for (const page of layout.pages) {
    for (const ln of page.lines) {
      if (ln.kind === "Content" && ln.paragraph_id !== "") {
        out.push({
          pageIndex: page.index,
          blockIndex: ln.block_index,
          charStart: ln.char_start,
          charEnd: ln.char_end,
        });
      }
    }
  }
  return out;
}

/** Find index in `flatLines` containing `(blockIndex, offset)` in O(log N). */
export function findVisualLineIndex(
  flatLines: VisualCaretLine[],
  blockIndex: number,
  offset: number
): number {
  const n = flatLines.length;
  if (n === 0) return -1;

  // Binary search for the first visual line with ln.blockIndex >= blockIndex
  let lo = 0;
  let hi = n;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (flatLines[mid].blockIndex < blockIndex) {
      lo = mid + 1;
    } else {
      hi = mid;
    }
  }

  let lastForBlock = -1;
  for (let i = lo; i < n && flatLines[i].blockIndex === blockIndex; i++) {
    lastForBlock = i;
    if (offset >= flatLines[i].charStart && offset <= flatLines[i].charEnd) {
      return i;
    }
  }
  if (lastForBlock !== -1) return lastForBlock;
  return lo < n ? lo : n - 1;
}

/** Step a caret/selection focus up (-1) or down (+1) by one visual line across paragraphs & pages. */
export function stepVisualCaretLine(
  flatLines: VisualCaretLine[],
  blockIndex: number,
  offset: number,
  dir: -1 | 1,
  preferredCol?: number
): { blockIndex: number; offset: number; col: number } | null {
  if (flatLines.length === 0) return null;
  const idx = findVisualLineIndex(flatLines, blockIndex, offset);
  if (idx < 0) return null;
  const cur = flatLines[idx];
  const col = preferredCol ?? Math.max(0, offset - cur.charStart);
  const nextIdx = idx + dir;
  if (nextIdx < 0 || nextIdx >= flatLines.length) return null;
  const next = flatLines[nextIdx];
  const targetOffset = Math.min(next.charEnd, next.charStart + col);
  return { blockIndex: next.blockIndex, offset: targetOffset, col };
}
