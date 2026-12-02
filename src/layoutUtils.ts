import {
  DocumentModel,
  ElementType,
  LayoutDelta,
  LayoutDocument,
  paragraphPlainText,
} from "./types";

export interface ParsedPasteBlock {
  element_type: ElementType;
  text: string;
}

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

/** Smart screenplay clipboard parser: turns pasted multi-line text into properly typed blocks. */
export function parseMultiLineScreenplayPaste(raw: string): ParsedPasteBlock[] {
  const lines = raw
    .replace(/\r\n/g, "\n")
    .replace(/\r/g, "\n")
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l.length > 0);

  const out: ParsedPasteBlock[] = [];
  let prevType: ElementType = "Action";

  for (const line of lines) {
    const upper = line.toUpperCase();
    let el: ElementType = "Action";

    if (
      upper.startsWith("INT. ") ||
      upper.startsWith("EXT. ") ||
      upper.startsWith("INT./EXT. ") ||
      upper.startsWith("EXT./INT. ") ||
      upper.startsWith("I/E. ") ||
      upper.startsWith("EST. ")
    ) {
      el = "SceneHeading";
    } else if (
      (upper.endsWith("TO:") ||
        upper === "FADE IN:" ||
        upper === "FADE OUT." ||
        upper === "INTERCUT:" ||
        upper === "DISSOLVE:") &&
      line.length <= 32
    ) {
      el = "Transition";
    } else if (
      line.startsWith("(") &&
      line.endsWith(")") &&
      (prevType === "Character" || prevType === "Dialogue")
    ) {
      el = "Parenthetical";
    } else if (
      line === upper &&
      line.length >= 2 &&
      line.length <= 36 &&
      /[A-Z]/.test(line) &&
      !line.endsWith(".") &&
      !line.endsWith("!") &&
      !line.endsWith("?") &&
      prevType !== "Character"
    ) {
      el = "Character";
    } else if (prevType === "Character" || prevType === "Parenthetical") {
      el = "Dialogue";
    } else {
      el = "Action";
    }

    out.push({ element_type: el, text: line });
    prevType = el;
  }
  return out;
}
