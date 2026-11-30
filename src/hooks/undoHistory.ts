import { defaultTextStyle } from "../richRuns";
import {
  DocumentModel,
  ElementType,
  LayoutDocument,
  Paragraph,
  UiLanguage,
} from "../types";

export interface ScriptTab {
  id: string;
  doc: DocumentModel;
  layout: LayoutDocument;
  filePath: string | null;
  dirty: boolean;
  selectedBlockIndex: number;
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

export function tabDisplayLabel(
  filePath: string | null,
  doc: DocumentModel,
  language: UiLanguage
): string {
  if (filePath) {
    return filePath.split(/[\\/]/).pop() || filePath;
  }
  const title = doc.title_page.title.trim();
  if (title) return title;
  return language === "it" ? "Senza titolo" : "Untitled";
}
