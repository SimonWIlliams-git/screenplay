import { defaultTextStyle } from "../richRuns";
import {
  BeatCard,
  BeatConnection,
  Bookmark,
  DocumentModel,
  ElementType,
  LayoutDocument,
  OutlineGroup,
  Paragraph,
  ScriptTag,
  UiLanguage,
} from "../types";

export const MAX_UNDO = 200;
export const MAX_SNAPSHOTS = 25;

export interface DocMetaSnapshot {
  beats: BeatCard[];
  beat_connections: BeatConnection[];
  beat_board_template: string;
  outline_groups: OutlineGroup[];
  bookmarks: Bookmark[];
  tags: ScriptTag[];
}

export type UndoEntry =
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

export interface ScriptTab {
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

export function makeParagraph(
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

export function captureDocMeta(doc: DocumentModel): DocMetaSnapshot {
  return {
    beats: doc.beats ?? [],
    beat_connections: doc.beat_connections ?? [],
    beat_board_template: doc.beat_board_template ?? "free",
    outline_groups: doc.outline_groups ?? [],
    bookmarks: doc.bookmarks ?? [],
    tags: doc.tags ?? [],
  };
}

export function pushBoundedUndo(stack: UndoEntry[], entry: UndoEntry): UndoEntry[] {
  const next = [...stack, entry];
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

export function tabDisplayLabel(
  filePath: string | null,
  doc: DocumentModel,
  language: UiLanguage
): string {
  if (filePath) {
    return filePath.split(/[\\/]/).pop() || filePath;
  }
  const title = doc.title_page.title.trim();
  if (title && title.toUpperCase() !== "UNTITLED SCREENPLAY") {
    return title;
  }
  return language === "it" ? "Senza titolo" : "Untitled";
}
