import { TextRun, TextStyle } from "./types";

export function defaultTextStyle(): TextStyle {
  return {
    bold: false,
    italic: false,
    underline: false,
    all_caps: false,
    strikethrough: false,
  };
}

function stylesEqual(a: TextStyle, b: TextStyle): boolean {
  return (
    a.bold === b.bold &&
    a.italic === b.italic &&
    a.underline === b.underline &&
    a.all_caps === b.all_caps &&
    a.strikethrough === b.strikethrough
  );
}

/** Merge adjacent runs that share identical style & revision_id. */
export function normalizeRuns(runs: TextRun[]): TextRun[] {
  const out: TextRun[] = [];
  for (const r of runs) {
    if (r.text.length === 0) continue;
    const prev = out[out.length - 1];
    if (
      prev &&
      stylesEqual(prev.style, r.style) &&
      prev.revision_id === r.revision_id &&
      prev.font === r.font &&
      prev.size === r.size &&
      prev.color === r.color
    ) {
      prev.text += r.text;
    } else {
      out.push({ ...r, style: { ...r.style } });
    }
  }
  if (out.length === 0) {
    out.push({
      text: "",
      style: defaultTextStyle(),
      font: null,
      size: null,
      color: null,
      revision_id: null,
    });
  }
  return out;
}

interface CharCell {
  ch: string;
  style: TextStyle;
  font: string | null;
  size: number | null;
  color: string | null;
  revision_id: number | null;
}

function runsToCells(runs: TextRun[]): CharCell[] {
  const cells: CharCell[] = [];
  for (const r of runs) {
    for (const ch of r.text) {
      cells.push({
        ch,
        style: { ...r.style },
        font: r.font ?? null,
        size: r.size ?? null,
        color: r.color ?? null,
        revision_id: r.revision_id,
      });
    }
  }
  return cells;
}

function cellsToRuns(cells: CharCell[]): TextRun[] {
  const runs: TextRun[] = cells.map((c) => ({
    text: c.ch,
    style: c.style,
    font: c.font,
    size: c.size,
    color: c.color,
    revision_id: c.revision_id,
  }));
  return normalizeRuns(runs);
}

/**
 * Update text while preserving existing inline styles (Bold/Italic/Underline) on untouched prefix & suffix!
 */
export function applyTextEditPreservingStyles(
  oldRuns: TextRun[],
  newText: string,
  activeRevId: number | null
): TextRun[] {
  // O(1) fast path: >95% of screenplay paragraphs have a single uniform TextRun
  if (
    oldRuns.length === 1 &&
    (activeRevId === null || oldRuns[0].revision_id === activeRevId)
  ) {
    return oldRuns[0].text === newText ? oldRuns : [{ ...oldRuns[0], text: newText }];
  }

  const oldCells = runsToCells(oldRuns);
  const oldStr = oldCells.map((c) => c.ch).join("");
  if (oldStr === newText) return oldRuns;

  const newChars = Array.from(newText);
  let prefix = 0;
  while (
    prefix < oldCells.length &&
    prefix < newChars.length &&
    oldCells[prefix].ch === newChars[prefix]
  ) {
    prefix++;
  }

  let oldSuffix = oldCells.length;
  let newSuffix = newChars.length;
  while (
    oldSuffix > prefix &&
    newSuffix > prefix &&
    oldCells[oldSuffix - 1].ch === newChars[newSuffix - 1]
  ) {
    oldSuffix--;
    newSuffix--;
  }

  const inheritCell = prefix > 0 ? oldCells[prefix - 1] : oldCells[0];
  const inheritStyle = inheritCell ? { ...inheritCell.style } : defaultTextStyle();

  const inserted: CharCell[] = newChars.slice(prefix, newSuffix).map((ch) => ({
    ch,
    style: { ...inheritStyle },
    font: inheritCell?.font ?? null,
    size: inheritCell?.size ?? null,
    color: inheritCell?.color ?? null,
    revision_id: activeRevId,
  }));

  const merged = [
    ...oldCells.slice(0, prefix),
    ...inserted,
    ...oldCells.slice(oldSuffix),
  ];

  // If revision mode is active, mark newly inserted/edited characters
  if (activeRevId !== null && inserted.length === 0 && merged.length > 0) {
    const markIdx = Math.min(prefix, merged.length - 1);
    merged[markIdx] = { ...merged[markIdx], revision_id: activeRevId };
  }

  return cellsToRuns(merged);
}

/**
 * Toggle Bold, Italic, or Underline on `[start, end)` selection (or entire paragraph if start === end).
 */
export function toggleRunStyle(
  runs: TextRun[],
  prop: "bold" | "italic" | "underline",
  start: number,
  end: number,
  activeRevId: number | null
): TextRun[] {
  const cells = runsToCells(runs);
  if (cells.length === 0) return runs;

  const s = start === end ? 0 : Math.max(0, Math.min(start, cells.length));
  const e = start === end ? cells.length : Math.max(s, Math.min(end, cells.length));
  if (s >= e) return runs;

  const allOn = cells.slice(s, e).every((c) => c.style[prop]);
  const targetVal = !allOn;
  for (let i = s; i < e; i++) {
    cells[i] = {
      ...cells[i],
      style: { ...cells[i].style, [prop]: targetVal },
      revision_id: activeRevId ?? cells[i].revision_id,
    };
  }
  return cellsToRuns(cells);
}

/** Split runs at character index `pos` into `(before, after)`. */
export function splitRunsAt(runs: TextRun[], pos: number): [TextRun[], TextRun[]] {
  const cells = runsToCells(runs);
  const clamped = Math.max(0, Math.min(pos, cells.length));
  return [cellsToRuns(cells.slice(0, clamped)), cellsToRuns(cells.slice(clamped))];
}

/** Merge two run arrays cleanly. */
export function concatRuns(a: TextRun[], b: TextRun[]): TextRun[] {
  return normalizeRuns([...a, ...b]);
}
