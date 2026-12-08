import React, { useDeferredValue, useEffect, useMemo, useState } from "react";
import { FileDown, Highlighter, MessageSquare, Mic, Plus, Tag, Trash2, X } from "lucide-react";
import {
  BREAKDOWN_CATEGORIES,
  DocumentModel,
  LayoutDocument,
  ScriptNote,
  ScriptTag,
  UiLanguage,
  blockIdAt,
  paragraphPlainText,
  resolveBlockIndex,
} from "../types";
import { t } from "../i18n";
import { ColorPickerDropdown, HIGHLIGHT_COLOR_OPTIONS, sanitizeHexColor } from "./ColorPickerDropdown";

interface InspectorPanelProps {
  doc: DocumentModel;
  layout: LayoutDocument;
  language: UiLanguage;
  selectedBlockIndex: number;
  initialTab: "notes" | "tuner" | "highlight" | "breakdown";
  prefillTagText?: string;
  onClose: () => void;
  onSelectBlock: (blockIndex: number) => void;
  onAddNote: (blockIndex: number, note: ScriptNote) => void;
  onDeleteNote: (blockIndex: number, noteId: string) => void;
  onUpdateParagraphText: (blockIndex: number, newText: string) => void;
  onUpdateDualDialogue?: (
    blockIndex: number,
    side: "left" | "right",
    paraIdx: number,
    newText: string
  ) => void;
  onSetCharacterHighlight: (character: string, colorHex: string | null) => void;
  onUpdateTags: (tags: ScriptTag[]) => void;
  onExportBreakdown: (format: "csv" | "sex") => void;
  showTagHighlights: boolean;
  onToggleTagHighlights: (show: boolean) => void;
}

const DEFAULT_NOTE_COLOR = HIGHLIGHT_COLOR_OPTIONS[0].hex;

export const InspectorPanel: React.FC<InspectorPanelProps> = React.memo(({
  doc,
  layout,
  language,
  selectedBlockIndex,
  initialTab,
  prefillTagText,
  onClose,
  onSelectBlock,
  onAddNote,
  onDeleteNote,
  onUpdateParagraphText,
  onUpdateDualDialogue,
  onSetCharacterHighlight,
  onUpdateTags,
  onExportBreakdown,
  showTagHighlights,
  onToggleTagHighlights,
}) => {
  const deferredDoc = useDeferredValue(doc);
  const deferredLayout = useDeferredValue(layout);
  const [tab, setTab] = useState<"notes" | "tuner" | "highlight" | "breakdown">(initialTab);
  const [noteText, setNoteText] = useState("");
  const [noteAuthor, setNoteAuthor] = useState("Writer");
  const [noteColor, setNoteColor] = useState(DEFAULT_NOTE_COLOR);
  const [selectedCharacter, setSelectedCharacter] = useState<string>("");
  const [tagText, setTagText] = useState(prefillTagText || "");
  const [tagCategory, setTagCategory] = useState("Props");
  const [breakdownGroupBy, setBreakdownGroupBy] = useState<"scene" | "category">("scene");

  useEffect(() => {
    setTab(initialTab);
  }, [initialTab]);

  useEffect(() => {
    if (prefillTagText) {
      setTagText(prefillTagText);
    }
  }, [prefillTagText]);

  const tags = doc.tags ?? [];
  const catColor = (cat: string) =>
    BREAKDOWN_CATEGORIES.find((c) => c.key === cat)?.color ?? "#8E24AA";

  const handleAddTag = () => {
    const clean = tagText.trim();
    if (!clean) return;
    const next: ScriptTag = {
      id: crypto.randomUUID(),
      block_index: selectedBlockIndex,
      paragraph_id: blockIdAt(doc, selectedBlockIndex),
      text: clean,
      category: tagCategory,
    };
    onUpdateTags([...tags, next]);
    setTagText("");
  };

  const sceneForBlock = (bi: number) => {
    for (let i = layout.scenes.length - 1; i >= 0; i--) {
      const sc = layout.scenes[i];
      if (sc.block_index <= bi) {
        return `#${sc.number} ${sc.heading}`;
      }
    }
    return language === "it" ? "(Apertura)" : "(Opening)";
  };

  const activeBlock = doc.blocks[selectedBlockIndex];
  const activeParagraph = activeBlock?.kind === "Paragraph" ? activeBlock.data : null;

  // Reads live `doc.blocks` (NOT deferredDoc) so newly added/deleted notes and block changes appear immediately!
  const allNotes = useMemo(() => {
    const out: { blockIndex: number; snippet: string; note: ScriptNote }[] = [];
    doc.blocks.forEach((blk, idx) => {
      if (blk.kind === "Paragraph" && blk.data.notes.length > 0) {
        const snippet = paragraphPlainText(blk.data).slice(0, 42);
        for (const n of blk.data.notes) {
          out.push({ blockIndex: idx, snippet, note: n });
        }
      }
    });
    return out;
  }, [doc.blocks]);

  // Dialogue Tuner & Cast Highlight: computed ONLY when Tuner or Cast tab is active!
  const { characters, tunerItems, speechCounts } = useMemo(() => {
    type TunerItem = {
      blockIndex: number;
      dualSide?: "left" | "right";
      dualParaIdx?: number;
      character: string;
      sceneHeading: string;
      pageLabel: string;
      text: string;
    };
    if (tab !== "tuner" && tab !== "highlight") {
      return {
        characters: [] as string[],
        tunerItems: [] as TunerItem[],
        speechCounts: new Map<string, number>(),
      };
    }

    const charSet = new Set<string>();
    const counts = new Map<string, number>();
    const items: TunerItem[] = [];

    // Build block_index -> page label map ONLY for Tuner tab (Highlight tab only needs character names!)
    const blockToPage = new Map<number, string>();
    if (tab === "tuner") {
      for (const pg of deferredLayout.pages) {
        for (const ln of pg.lines) {
          if (!blockToPage.has(ln.block_index)) {
            blockToPage.set(ln.block_index, pg.label);
          }
        }
      }
    }

    let currentScene = "(Opening)";
    let currentSpeaker = "";
    deferredDoc.blocks.forEach((blk, idx) => {
      if (blk.kind === "DualDialogue") {
        currentSpeaker = "";
        for (const sideKey of ["left", "right"] as const) {
          const side = blk.data[sideKey];
          let sideSpeaker = "";
          side.forEach((p, paraIdx) => {
            const txt = paragraphPlainText(p);
            if (p.element_type === "Character") {
              const base = txt.split("(")[0].trim().toUpperCase();
              if (base) {
                charSet.add(base);
                sideSpeaker = base;
              }
            } else if (tab === "tuner" && p.element_type === "Dialogue" && sideSpeaker) {
              counts.set(sideSpeaker, (counts.get(sideSpeaker) ?? 0) + 1);
              items.push({
                blockIndex: idx,
                dualSide: sideKey,
                dualParaIdx: paraIdx,
                character: sideSpeaker,
                sceneHeading: currentScene,
                pageLabel: blockToPage.get(idx) ?? "1",
                text: txt,
              });
            }
          });
        }
        return;
      }
      const p = blk.data;
      if (p.element_type === "SceneHeading") {
        if (tab === "tuner") currentScene = paragraphPlainText(p).toUpperCase();
        currentSpeaker = "";
      } else if (p.element_type === "Character") {
        const base = paragraphPlainText(p).split("(")[0].trim().toUpperCase();
        if (base) {
          charSet.add(base);
          currentSpeaker = base;
        }
      } else if (tab === "tuner" && p.element_type === "Dialogue" && currentSpeaker) {
        counts.set(currentSpeaker, (counts.get(currentSpeaker) ?? 0) + 1);
        items.push({
          blockIndex: idx,
          character: currentSpeaker,
          sceneHeading: currentScene,
          pageLabel: blockToPage.get(idx) ?? "1",
          text: paragraphPlainText(p),
        });
      } else if (p.element_type !== "Parenthetical") {
        currentSpeaker = "";
      }
    });

    const sortedChars = Array.from(charSet).sort();
    return { characters: sortedChars, tunerItems: items, speechCounts: counts };
  }, [tab, deferredDoc.blocks, deferredLayout.pages]);

  const activeChar = selectedCharacter || characters[0] || "";
  const filteredDialogue = useMemo(
    () => (tab === "tuner" ? tunerItems.filter((it) => it.character === activeChar) : []),
    [tab, tunerItems, activeChar]
  );

  const handleCreateNote = () => {
    if (!activeParagraph || !noteText.trim()) return;
    onAddNote(selectedBlockIndex, {
      id: crypto.randomUUID(),
      author: noteAuthor.trim() || "Writer",
      text: noteText.trim(),
      color: noteColor,
    });
    setNoteText("");
  };

  return (
    <aside className="inspector-panel">
      <div className="inspector-header">
        <div style={{ display: "flex", gap: 4 }}>
          <button
            className={`btn ${tab === "notes" ? "active" : ""}`}
            onClick={() => setTab("notes")}
          >
            <MessageSquare size={13} /> {t(language, "notes")} ({allNotes.length})
          </button>
          <button
            className={`btn ${tab === "tuner" ? "active" : ""}`}
            onClick={() => setTab("tuner")}
          >
            <Mic size={13} /> {t(language, "tuner")}
          </button>
          <button
            className={`btn ${tab === "highlight" ? "active" : ""}`}
            onClick={() => setTab("highlight")}
            title={t(language, "highlightTitle")}
          >
            <Highlighter size={13} /> {t(language, "cast")}
          </button>
          <button
            className={`btn ${tab === "breakdown" ? "active" : ""}`}
            onClick={() => setTab("breakdown")}
            title={language === "it" ? "Tagging & Spoglio di Produzione" : "Tagging & Script Breakdown"}
          >
            <Tag size={13} /> {tags.length}
          </button>
        </div>
        <button className="btn" onClick={onClose} title={t(language, "close")} aria-label={t(language, "close")}>
          <X size={14} />
        </button>
      </div>

      {tab === "breakdown" ? (
        <div className="inspector-body">
          <div className="inspector-section-title">
            {language === "it"
              ? `Tagging & Spoglio di Produzione (${tags.length})`
              : `Tagging & Script Breakdown (${tags.length})`}
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 6, marginBottom: 10 }}>
            <input
              className="search-input"
              value={tagText}
              onChange={(e) => setTagText(e.target.value)}
              placeholder={
                language === "it"
                  ? "Elemento (es. Pistola Beretta, Mercedes nera, Esplosione)..."
                  : "Element (e.g. Brass lantern, Police car, Explosion)..."
              }
              onKeyDown={(e) => {
                if (e.key === "Enter") handleAddTag();
              }}
            />
            <div style={{ display: "flex", gap: 6 }}>
              <select
                className="select-control"
                style={{ flex: 1 }}
                value={tagCategory}
                onChange={(e) => setTagCategory(e.target.value)}
              >
                {BREAKDOWN_CATEGORIES.map((c) => (
                  <option key={c.key} value={c.key}>
                    {language === "it" ? c.labelIt : c.labelEn}
                  </option>
                ))}
              </select>
              <button
                className="btn primary"
                disabled={!tagText.trim()}
                onClick={handleAddTag}
              >
                <Plus size={13} /> Tag
              </button>
            </div>
            <div style={{ fontSize: 10, color: "var(--text-muted)" }}>
              {language === "it"
                ? `Collegato a Blocco #${selectedBlockIndex + 1} (${sceneForBlock(selectedBlockIndex)})`
                : `Attached to Block #${selectedBlockIndex + 1} (${sceneForBlock(selectedBlockIndex)})`}
            </div>
          </div>

          <div style={{ display: "flex", gap: 6, marginBottom: 8 }}>
            <button
              className={`btn ${breakdownGroupBy === "scene" ? "active" : ""}`}
              style={{ flex: 1, fontSize: 11, justifyContent: "center" }}
              onClick={() => setBreakdownGroupBy("scene")}
            >
              {language === "it" ? "Per Scena" : "By Scene"}
            </button>
            <button
              className={`btn ${breakdownGroupBy === "category" ? "active" : ""}`}
              style={{ flex: 1, fontSize: 11, justifyContent: "center" }}
              onClick={() => setBreakdownGroupBy("category")}
            >
              {language === "it" ? "Per Categoria" : "By Category"}
            </button>
          </div>

          <div style={{ display: "flex", gap: 6, marginBottom: 12 }}>
            <button
              className="btn"
              style={{ flex: 1, fontSize: 11, justifyContent: "center" }}
              onClick={() => onExportBreakdown("csv")}
            >
              <FileDown size={12} /> CSV (StudioBinder)
            </button>
            <button
              className="btn"
              style={{ flex: 1, fontSize: 11, justifyContent: "center" }}
              onClick={() => onExportBreakdown("sex")}
            >
              <FileDown size={12} /> .sex (Movie Magic)
            </button>
          </div>

          <label className="checkbox-row" style={{ marginBottom: 10 }}>
            <input
              type="checkbox"
              checked={showTagHighlights}
              onChange={(e) => onToggleTagHighlights(e.target.checked)}
            />
            <span style={{ fontSize: 11 }}>
              {language === "it"
                ? "Evidenzia i Tag con colore categoria sulla pagina"
                : "Highlight tagged elements inline on script pages"}
            </span>
          </label>

          {tags.length === 0 ? (
            <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
              {language === "it"
                ? "Nessun tag ancora. Evidenzia una parola sulla pagina e usa tasto destro → Tagga per Spoglio, oppure aggiungilo qui sopra."
                : "No breakdown tags yet. Select any word on the page and right-click → Tag for Breakdown, or add one above."}
            </div>
          ) : breakdownGroupBy === "scene" ? (
            tags.map((tg) => {
              const liveIdx = resolveBlockIndex(doc, tg.paragraph_id, tg.block_index);
              return (
                <div
                  key={tg.id}
                  className="note-card clickable"
                  style={{ borderLeftColor: catColor(tg.category) }}
                  role="button"
                  tabIndex={0}
                  onClick={() => onSelectBlock(liveIdx)}
                  onKeyDown={(e) => {
                    if ((e.target as HTMLElement).closest("button")) return;
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onSelectBlock(liveIdx);
                    }
                  }}
                >
                  <div className="note-card-head">
                    <span
                      style={{
                        fontSize: 10,
                        fontWeight: 700,
                        textTransform: "uppercase",
                        color: catColor(tg.category),
                      }}
                    >
                      {tg.category}
                    </span>
                    <button
                      className="mini-icon-btn"
                      title={t(language, "deleteTag")}
                      aria-label={t(language, "deleteTag")}
                      onClick={(e) => {
                        e.stopPropagation();
                        onUpdateTags(tags.filter((x) => x.id !== tg.id));
                      }}
                    >
                      <Trash2 size={11} />
                    </button>
                  </div>
                  <div className="note-card-text" style={{ fontWeight: 600 }}>
                    {tg.text}
                  </div>
                  <div className="note-card-snippet">{sceneForBlock(liveIdx)}</div>
                </div>
              );
            })
          ) : (
            BREAKDOWN_CATEGORIES.map((cat) => {
              const items = tags.filter((t) => t.category === cat.key);
              if (items.length === 0) return null;
              return (
                <div key={cat.key} style={{ marginBottom: 10 }}>
                  <div
                    style={{
                      fontSize: 11,
                      fontWeight: 700,
                      color: cat.color,
                      marginBottom: 4,
                      textTransform: "uppercase",
                    }}
                  >
                    {language === "it" ? cat.labelIt : cat.labelEn} ({items.length})
                  </div>
                  {items.map((tg) => {
                    const liveIdx = resolveBlockIndex(doc, tg.paragraph_id, tg.block_index);
                    return (
                      <div
                        key={tg.id}
                        className="note-card clickable"
                        style={{ borderLeftColor: cat.color, padding: "5px 8px" }}
                        role="button"
                        tabIndex={0}
                        onClick={() => onSelectBlock(liveIdx)}
                        onKeyDown={(e) => {
                          if ((e.target as HTMLElement).closest("button")) return;
                          if (e.key === "Enter" || e.key === " ") {
                            e.preventDefault();
                            onSelectBlock(liveIdx);
                          }
                        }}
                      >
                        <div className="note-card-head">
                          <strong style={{ fontSize: 12 }}>{tg.text}</strong>
                          <button
                            className="mini-icon-btn"
                            title={t(language, "deleteTag")}
                      aria-label={t(language, "deleteTag")}
                            onClick={(e) => {
                              e.stopPropagation();
                              onUpdateTags(tags.filter((x) => x.id !== tg.id));
                            }}
                          >
                            <Trash2 size={11} />
                          </button>
                        </div>
                        <div className="note-card-snippet">{sceneForBlock(liveIdx)}</div>
                      </div>
                    );
                  })}
                </div>
              );
            })
          )}
        </div>
      ) : tab === "highlight" ? (
        <div className="inspector-body">
          <div className="inspector-section-title">
            {t(language, "highlightTitle")} ({Object.keys(doc.character_highlights ?? {}).length})
          </div>
          <div style={{ fontSize: 11, color: "var(--text-muted)", marginBottom: 10 }}>
            {t(language, "highlightHint")}
          </div>
          {characters.length === 0 ? (
            <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
              {t(language, "noCharactersYet")}
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              {characters.map((ch) => {
                const current = sanitizeHexColor(doc.character_highlights?.[ch]);
                return (
                  <div
                    key={ch}
                    className="note-card"
                    style={{
                      borderLeftColor: current || "var(--border)",
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 6,
                    }}
                  >
                    <strong style={{ fontSize: 12, fontFamily: "var(--script-font)" }}>{ch}</strong>
                    <ColorPickerDropdown
                      value={current}
                      options={HIGHLIGHT_COLOR_OPTIONS}
                      language={language}
                      allowClear
                      align="right"
                      title={`Highlight ${ch}`}
                      onChange={(hex) => onSetCharacterHighlight(ch, hex)}
                    />
                  </div>
                );
              })}
            </div>
          )}
        </div>
      ) : tab === "notes" ? (
        <div className="inspector-body">
          <div className="inspector-section-title">
            {t(language, "addNoteTitle")} #{selectedBlockIndex + 1}
          </div>
          <div style={{ display: "flex", gap: 6, marginBottom: 6 }}>
            <input
              className="search-input"
              style={{ flex: 1 }}
              value={noteAuthor}
              onChange={(e) => setNoteAuthor(e.target.value)}
              placeholder="Author"
            />
            <ColorPickerDropdown
              value={noteColor}
              options={HIGHLIGHT_COLOR_OPTIONS}
              language={language}
              align="right"
              onChange={(hex) => {
                if (hex) setNoteColor(hex);
              }}
            />
          </div>
          <textarea
            className="search-input"
            rows={3}
            value={noteText}
            onChange={(e) => setNoteText(e.target.value)}
            placeholder={t(language, "notePlaceholder")}
          />
          <button
            className="btn primary"
            style={{ marginTop: 6, width: "100%", justifyContent: "center" }}
            onClick={handleCreateNote}
            disabled={!activeParagraph || !noteText.trim()}
          >
            <Plus size={13} /> {t(language, "attachNote")}
          </button>

          {activeParagraph && activeParagraph.notes.length > 0 && (
            <>
              <div className="inspector-section-title" style={{ marginTop: 14 }}>
                Notes on Current Paragraph ({activeParagraph.notes.length})
              </div>
              {activeParagraph.notes.map((n) => (
                <div
                  key={n.id}
                  className="note-card"
                  style={{ borderLeftColor: n.color }}
                >
                  <div className="note-card-head">
                    <strong>{n.author || "Note"}</strong>
                    <button
                      className="mini-icon-btn"
                      title={t(language, "deleteNote")}
                      aria-label={t(language, "deleteNote")}
                      onClick={() => onDeleteNote(selectedBlockIndex, n.id)}
                    >
                      <Trash2 size={12} />
                    </button>
                  </div>
                  <div className="note-card-text">{n.text}</div>
                </div>
              ))}
            </>
          )}

          <div className="inspector-section-title" style={{ marginTop: 14 }}>
            All ScriptNotes in Document ({allNotes.length})
          </div>
          {allNotes.length === 0 ? (
            <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
              No ScriptNotes yet. Select any paragraph on the page and attach a note.
            </div>
          ) : (
            allNotes.map(({ blockIndex, snippet, note }) => (
              <div
                key={note.id}
                className="note-card clickable"
                style={{ borderLeftColor: note.color }}
                role="button"
                tabIndex={0}
                onClick={() => onSelectBlock(blockIndex)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    onSelectBlock(blockIndex);
                  }
                }}
              >
                <div className="note-card-head">
                  <strong>{note.author || "Note"}</strong>
                  <span style={{ fontSize: 10, color: "var(--text-muted)" }}>
                    Block #{blockIndex + 1}
                  </span>
                </div>
                <div className="note-card-text">{note.text}</div>
                <div className="note-card-snippet">“{snippet}...”</div>
              </div>
            ))
          )}
        </div>
      ) : (
        <div className="inspector-body">
          <div className="inspector-section-title">
            Dialogue Polish — Isolate One Character
          </div>
          <select
            className="select-control"
            style={{ width: "100%", marginBottom: 10 }}
            value={activeChar}
            onChange={(e) => setSelectedCharacter(e.target.value)}
          >
            {characters.length === 0 ? (
              <option value="">No speaking characters yet</option>
            ) : (
              characters.map((c) => (
                <option key={c} value={c}>
                  {c} ({speechCounts.get(c) ?? 0} speeches)
                </option>
              ))
            )}
          </select>

          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            {filteredDialogue.map((item) => (
              <div
                key={`${item.blockIndex}-${item.dualSide ?? "p"}-${item.dualParaIdx ?? 0}`}
                className="tuner-card"
              >
                <div
                  className="tuner-card-head"
                  role="button"
                  tabIndex={0}
                  onClick={() => onSelectBlock(item.blockIndex)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onSelectBlock(item.blockIndex);
                    }
                  }}
                  title="Jump to this line in script"
                >
                  <span className="scene-num">p. {item.pageLabel}</span>
                  <span className="tuner-scene">{item.sceneHeading}</span>
                </div>
                <textarea
                  className="search-input"
                  style={{ fontFamily: "var(--script-font)", fontSize: 12 }}
                  rows={Math.max(2, Math.ceil(item.text.length / 36))}
                  value={item.text}
                  onChange={(e) => {
                    if (item.dualSide !== undefined && item.dualParaIdx !== undefined) {
                      onUpdateDualDialogue?.(
                        item.blockIndex,
                        item.dualSide,
                        item.dualParaIdx,
                        e.target.value
                      );
                    } else {
                      onUpdateParagraphText(item.blockIndex, e.target.value);
                    }
                  }}
                />
              </div>
            ))}
          </div>
        </div>
      )}
    </aside>
  );
});
