import React from "react";
import {
  ContentBlock,
  DocumentModel,
  ElementType,
  Paragraph,
  SpellIssue,
  UiLanguage,
  elementTypeKey,
  parseElementTypeKey,
} from "../types";
import { t } from "../i18n";
import {
  CrossSelection,
  extractCrossSelectionText,
  normalizeCrossSelection,
} from "../hooks/useCrossSelection";

interface EditorFormatStripProps {
  doc: DocumentModel;
  language: UiLanguage;
  selectedBlockIndex: number;
  activeBlock: ContentBlock | undefined;
  activeParagraph: Paragraph | null;
  availableElementOptions: { value: string; label: string }[];
  inlineRef: React.RefObject<HTMLTextAreaElement | null>;
  crossSelection: CrossSelection | null;
  multiSelectRange: [number, number] | null;
  activeSpellIssues: SpellIssue[];
  spellcheckLanguage: string;
  onChangeParagraphType: (blockIndex: number, newType: ElementType) => void;
  onToggleStyle: (
    blockIndex: number,
    prop: "bold" | "italic" | "underline",
    selStart: number,
    selEnd: number
  ) => void;
  onTogglePageBreak: (blockIndex: number) => void;
  onInsertDualDialogueAfter: (blockIndex: number) => void;
  onMergeDualDialogue: (blockIndex: number) => void;
  onSplitDualDialogue: (blockIndex: number) => void;
  onOpenNotesForBlock: (blockIndex: number) => void;
  onAddAlternate: (blockIndex: number) => void;
  onSwitchAlternate: (blockIndex: number, altIdx: number) => void;
  onDeleteAlternate: (blockIndex: number) => void;
  onDeleteParagraph: (blockIndex: number) => void;
  onDeleteTextRange: (
    startBlock: number,
    startOffset: number,
    endBlock: number,
    endOffset: number
  ) => void;
  onClearCrossSelection: () => void;
  onClearMultiSelect: () => void;
  onOpenSpellcheckModal: () => void;
}

export const EditorFormatStrip: React.FC<EditorFormatStripProps> = ({
  doc,
  language,
  selectedBlockIndex,
  activeBlock,
  activeParagraph,
  availableElementOptions,
  inlineRef,
  crossSelection,
  multiSelectRange,
  activeSpellIssues,
  spellcheckLanguage,
  onChangeParagraphType,
  onToggleStyle,
  onTogglePageBreak,
  onInsertDualDialogueAfter,
  onMergeDualDialogue,
  onSplitDualDialogue,
  onOpenNotesForBlock,
  onAddAlternate,
  onSwitchAlternate,
  onDeleteAlternate,
  onDeleteParagraph,
  onDeleteTextRange,
  onClearCrossSelection,
  onClearMultiSelect,
  onOpenSpellcheckModal,
}) => {
  return (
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
              onClearCrossSelection();
            }}
          >
            {language === "it" ? "Taglia" : "Cut"}
          </button>
          <button
            className="btn"
            style={{ padding: "2px 7px", fontSize: 11 }}
            onClick={onClearCrossSelection}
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
            onClick={onClearMultiSelect}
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
  );
};
