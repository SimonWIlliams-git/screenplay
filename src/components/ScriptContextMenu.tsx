import React from "react";
import {
  DocumentModel,
  ElementType,
  SpellIssue,
  UiLanguage,
  elementLabel,
  elementTypeEquals,
  elementTypeKey,
  paragraphPlainText,
} from "../types";

export interface ScriptContextMenuState {
  x: number;
  y: number;
  blockIndex: number;
  caretOffset: number;
  selectionStart: number;
  selectionEnd: number;
}

interface ScriptContextMenuProps {
  contextMenu: ScriptContextMenuState;
  doc: DocumentModel;
  language: UiLanguage;
  selectedBlockIndex: number;
  selectionStart: number;
  selectionEnd: number;
  activeSpellIssues: SpellIssue[];
  hasCrossSelection: boolean;
  onClose: () => void;
  onUpdateParagraphText: (blockIndex: number, newText: string) => void;
  onAddCustomDictionaryWord: (word: string) => void;
  onCutCrossSelection: () => void;
  onCopyCrossSelection: () => void;
  onDeleteCrossSelection: () => void;
  onPasteClipboardAtBlock: (blockIndex: number) => Promise<void> | void;
  onToggleStyle: (
    blockIndex: number,
    prop: "bold" | "italic" | "underline",
    selStart: number,
    selEnd: number
  ) => void;
  onChangeParagraphType: (blockIndex: number, newType: ElementType) => void;
  onMergeDualDialogue: (blockIndex: number) => void;
  onSplitDualDialogue: (blockIndex: number) => void;
  onTogglePageBreak: (blockIndex: number) => void;
  onOpenNotesForBlock: (blockIndex: number) => void;
  onTagSelectionForBreakdown: (blockIndex: number, text: string) => void;
  onAddBookmarkAtBlock: (blockIndex: number) => void;
  onDeleteParagraph: (blockIndex: number) => void;
}

const CONTEXT_ELEMENTS: ElementType[] = [
  "SceneHeading",
  "Action",
  "Character",
  "Parenthetical",
  "Dialogue",
  "Transition",
];

export const ScriptContextMenu: React.FC<ScriptContextMenuProps> = ({
  contextMenu,
  doc,
  language,
  selectedBlockIndex,
  selectionStart,
  selectionEnd,
  activeSpellIssues,
  hasCrossSelection,
  onClose,
  onUpdateParagraphText,
  onAddCustomDictionaryWord,
  onCutCrossSelection,
  onCopyCrossSelection,
  onDeleteCrossSelection,
  onPasteClipboardAtBlock,
  onToggleStyle,
  onChangeParagraphType,
  onMergeDualDialogue,
  onSplitDualDialogue,
  onTogglePageBreak,
  onOpenNotesForBlock,
  onTagSelectionForBreakdown,
  onAddBookmarkAtBlock,
  onDeleteParagraph,
}) => {
  const blk = doc.blocks[contextMenu.blockIndex];
  const para = blk?.kind === "Paragraph" ? blk.data : null;
  const hitSpellIssue =
    contextMenu.blockIndex === selectedBlockIndex
      ? activeSpellIssues.find(
          (iss) =>
            contextMenu.caretOffset >= iss.start &&
            contextMenu.caretOffset <= iss.start + iss.length
        ) ?? null
      : null;

  return (
    <div
      className="context-menu"
      style={{
        left: Math.min(contextMenu.x, window.innerWidth - 230),
        top: Math.min(contextMenu.y, window.innerHeight - 340),
      }}
      onClick={(e) => e.stopPropagation()}
    >
      {hitSpellIssue && para && (
        <>
          <div
            style={{
              padding: "4px 10px",
              fontSize: 10,
              fontWeight: 700,
              textTransform: "uppercase",
              color: "#ef4444",
              letterSpacing: 0.5,
            }}
          >
            {language === "it" ? "Ortografia" : "Spelling"}: {hitSpellIssue.word}
          </div>
          {hitSpellIssue.suggestions.slice(0, 5).map((sug) => (
            <button
              key={sug}
              className="ctx-item"
              style={{ fontWeight: 700, color: "var(--accent)" }}
              onClick={() => {
                const cur = paragraphPlainText(para);
                const next =
                  cur.slice(0, hitSpellIssue.start) +
                  sug +
                  cur.slice(hitSpellIssue.start + hitSpellIssue.length);
                onUpdateParagraphText(contextMenu.blockIndex, next);
                onClose();
              }}
            >
              ✓ {sug}
            </button>
          ))}
          <button
            className="ctx-item"
            onClick={() => {
              onAddCustomDictionaryWord(hitSpellIssue.word);
              onClose();
            }}
          >
            +{" "}
            {language === "it"
              ? `Aggiungi "${hitSpellIssue.word}" al dizionario`
              : `Add "${hitSpellIssue.word}" to dictionary`}
          </button>
          <div className="ctx-sep" />
        </>
      )}

      {hasCrossSelection && (
        <>
          <button
            className="ctx-item"
            onClick={() => {
              onCutCrossSelection();
              onClose();
            }}
          >
            {language === "it" ? "Taglia selezione (Ctrl+X)" : "Cut selection (Ctrl+X)"}
          </button>
          <button
            className="ctx-item"
            onClick={() => {
              onCopyCrossSelection();
              onClose();
            }}
          >
            {language === "it" ? "Copia selezione (Ctrl+C)" : "Copy selection (Ctrl+C)"}
          </button>
          <button
            className="ctx-item danger"
            onClick={() => {
              onDeleteCrossSelection();
              onClose();
            }}
          >
            {language === "it" ? "Elimina selezione (Canc)" : "Delete selection (Del)"}
          </button>
          <div className="ctx-sep" />
        </>
      )}

      {para && (
        <>
          <button
            className="ctx-item"
            onClick={() => {
              navigator.clipboard?.writeText(paragraphPlainText(para)).catch(() => {});
              onClose();
            }}
          >
            {language === "it" ? "Copia paragrafo" : "Copy paragraph"}
          </button>
          <button
            className="ctx-item"
            onClick={async () => {
              await onPasteClipboardAtBlock(contextMenu.blockIndex);
              onClose();
            }}
          >
            {language === "it" ? "Incolla" : "Paste"}
          </button>
          <div className="ctx-sep" />
          <button
            className="ctx-item"
            onClick={() => {
              onToggleStyle(contextMenu.blockIndex, "bold", selectionStart, selectionEnd);
              onClose();
            }}
          >
            <strong>{language === "it" ? "Grassetto" : "Bold"}</strong> (Ctrl+B)
          </button>
          <button
            className="ctx-item"
            onClick={() => {
              onToggleStyle(contextMenu.blockIndex, "italic", selectionStart, selectionEnd);
              onClose();
            }}
          >
            <em>{language === "it" ? "Corsivo" : "Italic"}</em> (Ctrl+I)
          </button>
          <button
            className="ctx-item"
            onClick={() => {
              onToggleStyle(contextMenu.blockIndex, "underline", selectionStart, selectionEnd);
              onClose();
            }}
          >
            <u>{language === "it" ? "Sottolineato" : "Underline"}</u> (Ctrl+U)
          </button>
          <div className="ctx-sep" />
          {[
            ...CONTEXT_ELEMENTS,
            ...doc.element_settings
              .map((es) => es.element_type)
              .filter((et) => typeof et !== "string"),
          ].map((et) => (
            <button
              key={elementTypeKey(et)}
              className={`ctx-item ${elementTypeEquals(para.element_type, et) ? "active" : ""}`}
              onClick={() => {
                onChangeParagraphType(contextMenu.blockIndex, et);
                onClose();
              }}
            >
              {elementLabel(et)}
            </button>
          ))}
          <div className="ctx-sep" />
          {(para.element_type === "Character" ||
            para.element_type === "Parenthetical" ||
            para.element_type === "Dialogue") && (
            <button
              className="ctx-item"
              onClick={() => {
                onMergeDualDialogue(contextMenu.blockIndex);
                onClose();
              }}
            >
              ||{" "}
              {language === "it"
                ? "Unisci in Dual Dialogue"
                : "Merge into Dual Dialogue"}
            </button>
          )}
          <button
            className="ctx-item"
            onClick={() => {
              onTogglePageBreak(contextMenu.blockIndex);
              onClose();
            }}
          >
            {language === "it"
              ? "Interruzione pagina (Ctrl+Invio)"
              : "Toggle Page Break (Ctrl+Enter)"}
          </button>
          <button
            className="ctx-item"
            onClick={() => {
              onOpenNotesForBlock(contextMenu.blockIndex);
              onClose();
            }}
          >
            {language === "it" ? "Aggiungi / Vedi Note" : "Add / View ScriptNotes"}
          </button>
          <button
            className="ctx-item"
            onClick={() => {
              const raw = paragraphPlainText(para);
              const chosen =
                contextMenu.blockIndex === selectedBlockIndex && selectionEnd > selectionStart
                  ? raw.slice(selectionStart, selectionEnd).trim()
                  : raw.slice(0, 40).trim();
              onTagSelectionForBreakdown(contextMenu.blockIndex, chosen);
              onClose();
            }}
          >
            {language === "it"
              ? "Tagga per Spoglio (Breakdown)"
              : "Tag for Production Breakdown"}
          </button>
          <button
            className="ctx-item"
            onClick={() => {
              onAddBookmarkAtBlock(contextMenu.blockIndex);
              onClose();
            }}
          >
            {language === "it" ? "Aggiungi Segnalibro qui" : "Add Bookmark Here"}
          </button>
        </>
      )}

      {blk?.kind === "DualDialogue" && (
        <button
          className="ctx-item"
          onClick={() => {
            onSplitDualDialogue(contextMenu.blockIndex);
            onClose();
          }}
        >
          {language === "it"
            ? "Dividi Dual Dialogue in dialoghi normali"
            : "Split Dual Dialogue back to normal"}
        </button>
      )}

      <div className="ctx-sep" />
      <button
        className="ctx-item danger"
        onClick={() => {
          onDeleteParagraph(contextMenu.blockIndex);
          onClose();
        }}
      >
        {language === "it" ? "Elimina blocco" : "Delete block"}
      </button>
    </div>
  );
};
