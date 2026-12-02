import React, { useState } from "react";
import { Alignment, CustomFormatPreset, DocumentModel, ElementSetting, ElementType, FontProfile, HeaderAndFooter, LineSpacingMode, PaperSizePreset, STANDARD_ELEMENTS, UiLanguage, elementLabel, elementTypeEquals, elementTypeKey } from "../../types";
import { t } from "../../i18n";

export const TitlePageModal: React.FC<{
  doc: DocumentModel;
  onChange: (doc: DocumentModel) => void;
  onClose: () => void;
}> = ({ doc, onChange, onClose }) => {
  const tp = doc.title_page;
  const update = (patch: Partial<typeof tp>) =>
    onChange({ ...doc, title_page: { ...tp, ...patch } });

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>Title Page</h2>
          <button className="btn" onClick={onClose}>
            Close
          </button>
        </div>
        <div className="modal-body">
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={tp.enabled}
              onChange={(e) => update({ enabled: e.target.checked })}
            />
            <span>Include Title Page in FDX &amp; PDF exports</span>
          </label>
          <div className="form-grid">
            <div className="field full">
              <label>Title</label>
              <input
                value={tp.title}
                onChange={(e) => update({ title: e.target.value })}
              />
            </div>
            <div className="field">
              <label>Credit</label>
              <input
                value={tp.credit}
                onChange={(e) => update({ credit: e.target.value })}
              />
            </div>
            <div className="field">
              <label>Author</label>
              <input
                value={tp.author}
                onChange={(e) => update({ author: e.target.value })}
              />
            </div>
            <div className="field full">
              <label>Source / Based On</label>
              <input
                value={tp.source}
                onChange={(e) => update({ source: e.target.value })}
              />
            </div>
            <div className="field">
              <label>Draft Date</label>
              <input
                value={tp.draft_date}
                onChange={(e) => update({ draft_date: e.target.value })}
              />
            </div>
            <div className="field">
              <label>Copyright</label>
              <input
                value={tp.copyright}
                onChange={(e) => update({ copyright: e.target.value })}
              />
            </div>
            <div className="field full">
              <label>Contact Info (Bottom Left)</label>
              <textarea
                rows={3}
                value={tp.contact}
                onChange={(e) => update({ contact: e.target.value })}
              />
            </div>
          </div>
        </div>
        <div className="modal-footer">
          <button className="btn primary" onClick={onClose}>
            Done
          </button>
        </div>
      </div>
    </div>
  );
};

export const PageLayoutModal: React.FC<{
  doc: DocumentModel;
  language: UiLanguage;
  onChange: (doc: DocumentModel) => void;
  onSaveAsPreset?: (name: string, setAsDefault: boolean) => boolean | Promise<boolean>;
  onClose: () => void;
}> = ({ doc, language, onChange, onSaveAsPreset, onClose }) => {
  const isIt = language === "it";
  const pl = doc.page_layout;
  const mc = doc.mores_and_continueds;
  const [presetName, setPresetName] = useState("");
  const [setAsDefault, setSetAsDefault] = useState(true);
  const [savedFeedback, setSavedFeedback] = useState<string | null>(null);

  const updatePl = (patch: Partial<typeof pl>) =>
    onChange({ ...doc, page_layout: { ...pl, ...patch } });
  const updateMc = (patch: Partial<typeof mc>) =>
    onChange({ ...doc, mores_and_continueds: { ...mc, ...patch } });

  const applyPreset = (preset: PaperSizePreset) => {
    if (preset === "UsLetter") {
      updatePl({ preset, page_width_in: 8.5, page_height_in: 11.0 });
    } else if (preset === "A4") {
      updatePl({ preset, page_width_in: 8.27, page_height_in: 11.69 });
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>Page Layout, Metrics &amp; Mores/Continueds</h2>
          <button className="btn" onClick={onClose}>
            Close
          </button>
        </div>
        <div className="modal-body">
          <div className="form-grid">
            <div className="field">
              <label>Paper Size</label>
              <select
                value={pl.preset}
                onChange={(e) => applyPreset(e.target.value as PaperSizePreset)}
              >
                <option value="UsLetter">US Letter (8.5&quot; × 11.0&quot; — Cinema Standard)</option>
                <option value="A4">A4 (8.27&quot; × 11.69&quot; — European)</option>
                {pl.preset === "Custom" && (
                  <option value="Custom">
                    Custom ({pl.page_width_in.toFixed(2)}&quot; × {pl.page_height_in.toFixed(2)}&quot;)
                  </option>
                )}
              </select>
            </div>
            <div className="field">
              <label>Line Density (Cinema Standard)</label>
              <select
                value={pl.line_spacing_mode}
                onChange={(e) =>
                  updatePl({ line_spacing_mode: e.target.value as LineSpacingMode })
                }
              >
                <option value="Normal">Normal (~54 lines/page)</option>
                <option value="Tight">Tight (~58 lines/page)</option>
                <option value="VeryTight">Very Tight (~64 lines/page)</option>
                <option value="Loose">Loose (~49 lines/page)</option>
              </select>
            </div>
            <div className="field">
              <label>Font Metric Profile</label>
              <select
                value={pl.font_profile}
                onChange={(e) =>
                  updatePl({ font_profile: e.target.value as FontProfile })
                }
              >
                <option value="CourierFinalDraftCalibrated">
                  Cinema Standard Courier (7.06 pt/char — Recommended)
                </option>
                <option value="CourierPrime">Courier Prime (7.1952 pt/char)</option>
                <option value="StrictTypewriter10Cpi">
                  Strict Typewriter 10 CPI (7.20 pt/char)
                </option>
              </select>
            </div>
            <div className="field">
              <label>Custom Char Width Override (pt, optional)</label>
              <input
                type="number"
                step="0.01"
                placeholder="Auto from profile (e.g. 7.15)"
                value={pl.custom_char_width_pt ?? ""}
                onChange={(e) => {
                  const raw = e.target.value.trim();
                  if (!raw) {
                    updatePl({ custom_char_width_pt: null });
                    return;
                  }
                  const parsed = parseFloat(raw);
                  if (Number.isFinite(parsed) && parsed > 0) {
                    updatePl({ custom_char_width_pt: parsed });
                  }
                }}
              />
            </div>
            <div className="field">
              <label>Max Lines Per Page Override (optional)</label>
              <input
                type="number"
                min={30}
                max={75}
                placeholder="Auto (54 for US Letter Normal)"
                value={pl.max_lines_override ?? ""}
                onChange={(e) => {
                  const raw = e.target.value.trim();
                  if (!raw) {
                    updatePl({ max_lines_override: null });
                    return;
                  }
                  const parsed = parseInt(raw, 10);
                  if (Number.isFinite(parsed) && parsed > 0) {
                    updatePl({ max_lines_override: parsed });
                  }
                }}
              />
            </div>
            <div className="field">
              <label>Dialogue Bottom / Top Tokens</label>
              <div style={{ display: "flex", gap: 6 }}>
                <input
                  value={mc.dialogue_bottom_text}
                  onChange={(e) => updateMc({ dialogue_bottom_text: e.target.value })}
                  placeholder="(MORE)"
                />
                <input
                  value={mc.dialogue_top_text}
                  onChange={(e) => updateMc({ dialogue_top_text: e.target.value })}
                  placeholder="(CONT'D)"
                />
              </div>
            </div>
          </div>

          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginBottom: 4 }}>
            <button
              className="btn"
              onClick={() =>
                onChange({
                  ...doc,
                  page_layout: {
                    ...pl,
                    preset: "UsLetter",
                    page_width_in: 8.5,
                    page_height_in: 11.0,
                  },
                  mores_and_continueds: {
                    ...mc,
                    dialogue_bottom_text: "(MORE)",
                    dialogue_top_text: "(CONT'D)",
                    character_continued_text: "(CONT'D)",
                    scene_bottom_text: "(CONTINUED)",
                    scene_top_text: "CONTINUED:",
                  },
                })
              }
            >
              US Standard (Letter + MORE/CONT&apos;D)
            </button>
            <button
              className="btn"
              onClick={() =>
                onChange({
                  ...doc,
                  page_layout: {
                    ...pl,
                    preset: "A4",
                    page_width_in: 8.27,
                    page_height_in: 11.69,
                  },
                  mores_and_continueds: {
                    ...mc,
                    dialogue_bottom_text: "(CONTINUA)",
                    dialogue_top_text: "(SEGUE)",
                    character_continued_text: "(CONT.)",
                    scene_bottom_text: "(CONTINUA)",
                    scene_top_text: "CONTINUA:",
                  },
                })
              }
            >
              Preset Italiano (A4 + CONTINUA/SEGUE)
            </button>
          </div>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={pl.break_dialogue_and_action_at_sentences}
              onChange={(e) =>
                updatePl({ break_dialogue_and_action_at_sentences: e.target.checked })
              }
            />
            <span>Break Dialogue &amp; Action at Sentence Boundaries</span>
          </label>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={mc.automatic_character_continueds}
              onChange={(e) =>
                updateMc({ automatic_character_continueds: e.target.checked })
              }
            />
            <span>Automatic Character (CONT&apos;D) after intervening Action</span>
          </label>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={mc.scene_breaks_bottom && mc.scene_breaks_top}
              onChange={(e) =>
                updateMc({
                  scene_breaks_bottom: e.target.checked,
                  scene_breaks_top: e.target.checked,
                })
              }
            />
            <span>Production Scene Breaks: (CONTINUED) / CONTINUED:</span>
          </label>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={pl.show_scene_numbers}
              onChange={(e) => updatePl({ show_scene_numbers: e.target.checked })}
            />
            <span>Show Scene Numbers in Left &amp; Right Margins</span>
          </label>
          {onSaveAsPreset && (
            <div
              style={{
                marginTop: 8,
                padding: "10px 12px",
                borderRadius: 6,
                border: "1px solid var(--border)",
                background: "var(--bg-elevated)",
                display: "flex",
                flexDirection: "column",
                gap: 8,
              }}
            >
              <div style={{ fontWeight: 700, fontSize: 12 }}>
                {isIt
                  ? "Salva questo layout come Preset riutilizzabile"
                  : "Save This Layout as a Reusable Preset"}
              </div>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  className="search-input"
                  style={{ flex: 1 }}
                  value={presetName}
                  onChange={(e) => setPresetName(e.target.value)}
                  placeholder={
                    isIt
                      ? "Es. Mio Cinema Europeo A4"
                      : "e.g. My European A4 Format"
                  }
                />
                <button
                  type="button"
                  className="btn active"
                  disabled={!presetName.trim()}
                  onClick={async () => {
                    const name = presetName.trim();
                    if (!name) return;
                    const ok = await onSaveAsPreset(name, setAsDefault);
                    if (ok) {
                      setPresetName("");
                      setSavedFeedback(
                        isIt
                          ? `Preset "${name}" salvato${setAsDefault ? " e impostato come predefinito all'avvio" : ""}!`
                          : `Preset "${name}" saved${setAsDefault ? " and set as startup default" : ""}!`
                      );
                    }
                  }}
                >
                  {isIt ? "Salva Preset" : "Save Preset"}
                </button>
              </div>
              <label className="checkbox-row" style={{ margin: 0 }}>
                <input
                  type="checkbox"
                  checked={setAsDefault}
                  onChange={(e) => setSetAsDefault(e.target.checked)}
                />
                <span style={{ fontSize: 12 }}>
                  {isIt
                    ? "Usa automaticamente all'avvio e per tutte le nuove schede"
                    : "Use automatically on startup and for all new tabs"}
                </span>
              </label>
              {savedFeedback && (
                <div style={{ fontSize: 11, color: "var(--accent)", fontWeight: 600 }}>
                  {savedFeedback}
                </div>
              )}
            </div>
          )}
        </div>
        <div className="modal-footer">
          <button className="btn primary" onClick={onClose}>
            {t(language, "applyRepaginate")}
          </button>
        </div>
      </div>
    </div>
  );
};


export const HeaderFooterModal: React.FC<{
  doc: DocumentModel;
  language: UiLanguage;
  onChange: (doc: DocumentModel) => void;
  onClose: () => void;
}> = ({ doc, language, onChange, onClose }) => {
  const hf = doc.header_and_footer;
  const [focusedField, setFocusedField] = useState<
    "header_left_text" | "header_center_text" | "header_right_text" | "footer_text"
  >("header_left_text");

  const update = (patch: Partial<HeaderAndFooter>) =>
    onChange({ ...doc, header_and_footer: { ...hf, ...patch } });

  const insertToken = (token: string) => {
    const current = (hf[focusedField] ?? "") as string;
    const sep = current.length > 0 && !current.endsWith(" ") ? " " : "";
    update({ [focusedField]: `${current}${sep}${token}` });
  };

  const activeRev =
    doc.revisions.sets.find((s) => s.id === doc.revisions.active_set_id)?.name ?? "Blue Rev.";
  const revDate =
    doc.revisions.sets.find((s) => s.id === doc.revisions.active_set_id)?.date ||
    doc.title_page.draft_date ||
    "2026-11-29";
  const previewExpand = (tpl: string, pageNum: string) =>
    (tpl || "")
      .replace(/\{PAGE\}/g, pageNum)
      .replace(/\{REVISION\}/g, activeRev)
      .replace(/\{DATE\}/g, revDate)
      .replace(/\{TITLE\}/g, doc.title_page.title || "UNTITLED")
      .replace(/\{AUTHOR\}/g, doc.title_page.author || "Author");

  const p2Num = String((hf.starting_page || 1) + 1);
  const p2Left = hf.header_visible ? previewExpand(hf.header_left_text, p2Num) : "";
  const p2Center = hf.header_visible ? previewExpand(hf.header_center_text || "", p2Num) : "";
  const p2Right = hf.header_visible
    ? hf.header_right_text?.trim()
      ? previewExpand(hf.header_right_text, p2Num)
      : hf.show_page_number
      ? `${p2Num}.`
      : ""
    : "";
  const p2Footer = hf.footer_visible ? previewExpand(hf.footer_text, p2Num) : "";

  const tokens = [
    { tok: "{PAGE}", label: language === "it" ? "+ # Pagina" : "+ Page #" },
    { tok: "{DATE}", label: language === "it" ? "+ Data" : "+ Date" },
    { tok: "{REVISION}", label: language === "it" ? "+ Revisione" : "+ Revision" },
    { tok: "{TITLE}", label: language === "it" ? "+ Titolo" : "+ Title" },
    { tok: "{AUTHOR}", label: language === "it" ? "+ Autore" : "+ Author" },
  ];

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" style={{ width: 680 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>
            {language === "it"
              ? "Editor Visuale Header & Footer Dinamici"
              : "Visual Dynamic Header & Footer Editor"}
          </h2>
          <button className="btn primary" onClick={onClose}>
            {t(language, "close")}
          </button>
        </div>
        <div className="modal-body">
          <div
            style={{
              background: "#FFFFFF",
              color: "#111111",
              fontFamily: "var(--script-font)",
              fontSize: 12,
              padding: "14px 24px",
              borderRadius: 6,
              border: "1px solid var(--border)",
              display: "flex",
              flexDirection: "column",
              gap: 14,
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", minHeight: 16 }}>
              <span>{p2Left}</span>
              <span>{p2Center}</span>
              <span>{p2Right}</span>
            </div>
            <div
              style={{
                borderTop: "1px dashed #d4d4d8",
                borderBottom: "1px dashed #d4d4d8",
                padding: "10px 0",
                textAlign: "center",
                fontSize: 11,
                color: "#71717a",
                fontFamily: "system-ui, sans-serif",
              }}
            >
              {language === "it"
                ? `Anteprima dal vivo — Pagina ${p2Num} (esportata automaticamente in .fdx e PDF)`
                : `Live preview — Page ${p2Num} (automatically exported in .fdx & PDF)`}
            </div>
            <div style={{ minHeight: 16 }}>{p2Footer}</div>
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
            <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
              {language === "it" ? "Inserisci campo dinamico:" : "Insert dynamic label:"}
            </span>
            {tokens.map((tk) => (
              <button
                key={tk.tok}
                className="btn"
                style={{ fontSize: 11, padding: "3px 8px" }}
                onClick={() => insertToken(tk.tok)}
              >
                {tk.label}
              </button>
            ))}
          </div>

          <div className="field-grid">
            <div className="field">
              <label>{language === "it" ? "Header Sinistra" : "Header Left"}</label>
              <input
                value={hf.header_left_text}
                onFocus={() => setFocusedField("header_left_text")}
                onChange={(e) => update({ header_left_text: e.target.value })}
                placeholder="{TITLE} — {REVISION}"
              />
            </div>
            <div className="field">
              <label>{language === "it" ? "Header Centro" : "Header Center"}</label>
              <input
                value={hf.header_center_text ?? ""}
                onFocus={() => setFocusedField("header_center_text")}
                onChange={(e) => update({ header_center_text: e.target.value })}
                placeholder="{DATE}"
              />
            </div>
            <div className="field">
              <label>
                {language === "it"
                  ? "Header Destra (vuoto = {PAGE}.)"
                  : "Header Right (blank = {PAGE}.)"}
              </label>
              <input
                value={hf.header_right_text ?? ""}
                onFocus={() => setFocusedField("header_right_text")}
                onChange={(e) => update({ header_right_text: e.target.value })}
                placeholder="{PAGE}."
              />
            </div>
            <div className="field">
              <label>{language === "it" ? "Numero pagina iniziale" : "Starting Page #"}</label>
              <input
                type="number"
                min={1}
                value={hf.starting_page}
                onChange={(e) => {
                  const parsed = parseInt(e.target.value || "1", 10);
                  if (Number.isFinite(parsed)) {
                    update({ starting_page: Math.max(1, parsed) });
                  }
                }}
              />
            </div>
          </div>

          <div className="field">
            <label>{language === "it" ? "Footer (piè di pagina)" : "Footer Text"}</label>
            <input
              value={hf.footer_text}
              onFocus={() => setFocusedField("footer_text")}
              onChange={(e) => update({ footer_text: e.target.value })}
              placeholder="{TITLE} — {DATE} — {REVISION}"
            />
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={hf.header_visible}
                onChange={(e) => update({ header_visible: e.target.checked })}
              />
              <span>{language === "it" ? "Mostra Header" : "Show Header"}</span>
            </label>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={hf.header_first_page}
                onChange={(e) => update({ header_first_page: e.target.checked })}
              />
              <span>{language === "it" ? "Header su Pagina 1" : "Show Header on Page 1"}</span>
            </label>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={hf.show_page_number}
                onChange={(e) => update({ show_page_number: e.target.checked })}
              />
              <span>{language === "it" ? "Mostra numero pagina" : "Show Page Number"}</span>
            </label>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={hf.footer_visible}
                onChange={(e) => update({ footer_visible: e.target.checked })}
              />
              <span>{language === "it" ? "Mostra Footer" : "Show Footer"}</span>
            </label>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={hf.footer_first_page}
                onChange={(e) => update({ footer_first_page: e.target.checked })}
              />
              <span>{language === "it" ? "Footer su Pagina 1" : "Show Footer on Page 1"}</span>
            </label>
          </div>
        </div>
      </div>
    </div>
  );
};


export const TemplatePickerModal: React.FC<{
  language: UiLanguage;
  initialMode?: "new" | "apply";
  customPresets?: CustomFormatPreset[];
  defaultTemplateId?: string;
  onPickTemplate: (templateId: string) => void;
  onApplyFormatTemplate?: (templateId: string) => void;
  onSaveCurrentAsPreset?: (name: string, setAsDefault: boolean) => boolean | Promise<boolean>;
  onDeleteCustomPreset?: (presetId: string) => void | Promise<void>;
  onSetDefaultTemplate?: (templateId: string) => void | Promise<void>;
  onClose: () => void;
}> = ({
  language,
  initialMode = "new",
  customPresets = [],
  defaultTemplateId = "feature",
  onPickTemplate,
  onApplyFormatTemplate,
  onSaveCurrentAsPreset,
  onDeleteCustomPreset,
  onSetDefaultTemplate,
  onClose,
}) => {
  const isIt = language === "it";
  const [mode, setMode] = useState<"new" | "apply">(initialMode);
  const [newPresetName, setNewPresetName] = useState("");
  const [makeDefault, setMakeDefault] = useState(true);

  const templates = [
    {
      id: "feature",
      badge: "CINEMA US",
      titleIt: "Cinema Standard (US Letter)",
      titleEn: "Feature Film (US Letter)",
      descIt: "Formato Hollywood standard 8.5×11\", 54 righe/pagina, pronto per la produzione internazionale.",
      descEn: "Standard Hollywood 8.5×11\", 54 lines/page, production-ready cinema layout.",
    },
    {
      id: "feature_a4",
      badge: "CINEMA A4",
      titleIt: "Cinema Europeo (A4)",
      titleEn: "European Feature (A4)",
      descIt: "Formato A4 210×297 mm professionale, pronto per produzioni europee, RAI e bandi ministeriali.",
      descEn: "Professional A4 210×297 mm screenplay format for European productions.",
    },
    {
      id: "tv_drama_1hr",
      badge: "TV 1-HOUR",
      titleIt: "Dramma Televisivo (1 Ora)",
      titleEn: "1-Hour TV Drama",
      descIt: "Standard serie TV 1 ora: intestazioni in grassetto, cambi atto (TEASER / ACT ONE) con salto pagina e header episodico.",
      descEn: "Network / prestige 1-hour drama standard: bold sluglines, page-breaking Act headers (TEASER / ACT ONE), and episodic running header.",
    },
    {
      id: "sitcom",
      badge: "TV MULTI-CAM",
      titleIt: "TV Multi-Cam Sitcom",
      titleEn: "TV Multi-Cam Sitcom",
      descIt: "Intestazioni sottolineate, Azioni in maiuscolo, Dialoghi a interlinea doppia e Cold Open.",
      descEn: "Underlined sluglines, ALL-CAPS action, double-spaced dialogue, and Cold Open structure.",
    },
    {
      id: "stageplay",
      badge: "TEATRO",
      titleIt: "Teatro / Stageplay",
      titleEn: "Stageplay (Dramatists)",
      descIt: "Personaggi centrati, dialoghi a tutta larghezza e didascalie sceniche indentate in corsivo.",
      descEn: "Centered character cues, full-width dialogue, and indented italic stage directions.",
    },
    {
      id: "comic",
      badge: "FUMETTO",
      titleIt: "Fumetto / Graphic Novel",
      titleEn: "Comic Book / Graphic Novel",
      descIt: "Struttura PAGE / PANEL con didascalie (CAPTION), effetti sonori (SFX) e balloon.",
      descEn: "PAGE / PANEL structure with CAPTION, SFX, and character dialogue cues.",
    },
    {
      id: "av_doc",
      badge: "2-COL A/V",
      titleIt: "Documentario / Spot A/V (2 Colonne)",
      titleEn: "Documentary / Commercial (2-Col A/V)",
      descIt: "Script professionale a 2 colonne affiancate: VIDEO a sinistra e AUDIO/Voce fuori campo a destra.",
      descEn: "Professional side-by-side 2-column script: VIDEO on the left, AUDIO / V.O. on the right.",
    },
  ];

  const handleChoose = (id: string) => {
    if (mode === "apply" && onApplyFormatTemplate) {
      onApplyFormatTemplate(id);
    } else {
      onPickTemplate(id);
    }
    onClose();
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" style={{ width: 760 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>
            {mode === "apply"
              ? isIt
                ? "Modelli & Preset di Formattazione (Copione Corrente)"
                : "Format Templates & Custom Presets (Current Script)"
              : isIt
              ? "Nuovo Progetto — Scegli Template o Preset"
              : "New Project — Choose Template or Custom Preset"}
          </h2>
          <button className="btn" onClick={onClose}>
            {t(language, "cancel")}
          </button>
        </div>
        <div className="modal-body" style={{ maxHeight: "76vh", overflowY: "auto" }}>
          {onApplyFormatTemplate && (
            <div className="tab-row" style={{ marginBottom: 6 }}>
              <button
                className={`btn ${mode === "apply" ? "active" : ""}`}
                onClick={() => setMode("apply")}
              >
                {isIt
                  ? "Applica al copione attuale (mantieni testo)"
                  : "Apply to current script (keep text)"}
              </button>
              <button
                className={`btn ${mode === "new" ? "active" : ""}`}
                onClick={() => setMode("new")}
              >
                {isIt
                  ? "Crea nuovo copione da template"
                  : "Create new script from template"}
              </button>
            </div>
          )}
          {mode === "apply" && (
            <p style={{ margin: "0 0 8px", fontSize: 12, color: "var(--text-muted)" }}>
              {isIt
                ? "Aggiorna istantaneamente margini, stili, interlinea e formato pagina sul copione aperto senza perdere testo, note o revisioni (annullabile con Ctrl+Z)."
                : "Instantly updates margins, styles, spacing, and page layout on your open script without losing any text, notes, or revisions (undoable with Ctrl+Z)."}
            </p>
          )}

          {onSaveCurrentAsPreset && (
            <div
              style={{
                padding: "10px 12px",
                marginBottom: 12,
                borderRadius: 6,
                border: "1px solid var(--border)",
                background: "var(--bg-elevated)",
                display: "flex",
                flexDirection: "column",
                gap: 6,
              }}
            >
              <div style={{ fontSize: 12, fontWeight: 700 }}>
                {isIt
                  ? "Salva le impostazioni del copione aperto come Preset Personale"
                  : "Save Current Script Settings as a Custom Preset"}
              </div>
              <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
                <input
                  className="search-input"
                  style={{ flex: 1, minWidth: 200 }}
                  value={newPresetName}
                  onChange={(e) => setNewPresetName(e.target.value)}
                  placeholder={
                    isIt
                      ? "Nome preset (es. Cinema A4 Italiano, Serie RAI...)"
                      : "Preset name (e.g. European A4, BBC Drama...)"
                  }
                />
                <label className="checkbox-row" style={{ margin: 0 }}>
                  <input
                    type="checkbox"
                    checked={makeDefault}
                    onChange={(e) => setMakeDefault(e.target.checked)}
                  />
                  <span style={{ fontSize: 12 }}>
                    {isIt ? "Predefinito all'avvio" : "Startup default"}
                  </span>
                </label>
                <button
                  type="button"
                  className="btn primary"
                  disabled={!newPresetName.trim()}
                  onClick={async () => {
                    const trimmed = newPresetName.trim();
                    if (!trimmed) return;
                    const ok = await onSaveCurrentAsPreset(trimmed, makeDefault);
                    if (ok) {
                      setNewPresetName("");
                    }
                  }}
                >
                  + {isIt ? "Salva Preset" : "Save Preset"}
                </button>
              </div>
            </div>
          )}

          {customPresets.length > 0 && (
            <div style={{ marginBottom: 14 }}>
              <div className="inspector-section-title" style={{ marginBottom: 6 }}>
                {isIt
                  ? `I Miei Preset Salvati (${customPresets.length})`
                  : `My Saved Presets (${customPresets.length})`}
              </div>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
                {customPresets.map((preset) => {
                  const isDefault = defaultTemplateId === preset.id;
                  const paperLabel =
                    preset.page_layout.preset === "A4"
                      ? "A4"
                      : preset.page_layout.preset === "Custom"
                      ? "CUSTOM"
                      : "US LETTER";
                  return (
                    <div
                      key={preset.id}
                      style={{
                        border: isDefault
                          ? "1px solid var(--accent)"
                          : "1px solid var(--border)",
                        borderRadius: 8,
                        padding: 12,
                        background: "var(--bg-surface)",
                        display: "flex",
                        flexDirection: "column",
                        gap: 8,
                      }}
                    >
                      <div
                        style={{
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 6,
                        }}
                      >
                        <strong style={{ fontSize: 13 }}>{preset.name}</strong>
                        <span
                          style={{
                            fontSize: 10,
                            fontWeight: 700,
                            padding: "2px 6px",
                            borderRadius: 4,
                            background: "var(--accent-dim)",
                            color: "var(--accent)",
                          }}
                        >
                          {paperLabel}
                        </span>
                      </div>
                      <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
                        {preset.mores_and_continueds.dialogue_bottom_text} /{" "}
                        {preset.mores_and_continueds.dialogue_top_text}
                        {preset.page_layout.show_scene_numbers
                          ? isIt
                            ? " · Num. Scene"
                            : " · Scene #"
                          : ""}
                      </span>
                      <div style={{ display: "flex", gap: 6, alignItems: "center", marginTop: "auto" }}>
                        <button
                          type="button"
                          className="btn primary"
                          style={{ padding: "4px 10px", fontSize: 11 }}
                          onClick={() => handleChoose(preset.id)}
                        >
                          {mode === "apply"
                            ? isIt
                              ? "Applica"
                              : "Apply"
                            : isIt
                            ? "Usa Preset"
                            : "Use Preset"}
                        </button>
                        {onSetDefaultTemplate && (
                          <button
                            type="button"
                            className={`btn ${isDefault ? "active" : ""}`}
                            style={{ padding: "4px 8px", fontSize: 11 }}
                            onClick={() => onSetDefaultTemplate(preset.id)}
                          >
                            {isDefault
                              ? isIt
                                ? "★ Predefinito"
                                : "★ Default"
                              : isIt
                              ? "☆ Predefinito"
                              : "☆ Set Default"}
                          </button>
                        )}
                        {onDeleteCustomPreset && (
                          <button
                            type="button"
                            className="btn"
                            style={{ marginLeft: "auto", padding: "4px 8px", fontSize: 11 }}
                            title={isIt ? "Elimina preset" : "Delete preset"}
                            onClick={() => onDeleteCustomPreset(preset.id)}
                          >
                            &times;
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          <div className="inspector-section-title" style={{ marginBottom: 6 }}>
            {isIt ? "Modelli Standard Integrati" : "Built-in Industry Templates"}
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
            {templates.map((tpl) => {
              const isDefault = defaultTemplateId === tpl.id;
              return (
                <div
                  key={tpl.id}
                  style={{
                    border: isDefault
                      ? "1px solid var(--accent)"
                      : "1px solid var(--border)",
                    borderRadius: 8,
                    padding: 12,
                    background: "var(--bg-surface)",
                    display: "flex",
                    flexDirection: "column",
                    gap: 6,
                  }}
                >
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      width: "100%",
                      gap: 6,
                    }}
                  >
                    <strong style={{ fontSize: 13 }}>
                      {isIt ? tpl.titleIt : tpl.titleEn}
                    </strong>
                    <span
                      style={{
                        fontSize: 10,
                        fontWeight: 700,
                        padding: "2px 6px",
                        borderRadius: 4,
                        background: "var(--accent-dim)",
                        color: "var(--accent)",
                        flexShrink: 0,
                      }}
                    >
                      {tpl.badge}
                    </span>
                  </div>
                  <span style={{ fontSize: 11, color: "var(--text-muted)", lineHeight: 1.4 }}>
                    {isIt ? tpl.descIt : tpl.descEn}
                  </span>
                  <div style={{ display: "flex", gap: 6, alignItems: "center", marginTop: "auto", paddingTop: 4 }}>
                    <button
                      type="button"
                      className="btn primary"
                      style={{ padding: "4px 10px", fontSize: 11 }}
                      onClick={() => handleChoose(tpl.id)}
                    >
                      {mode === "apply"
                        ? isIt
                          ? "Applica"
                          : "Apply"
                        : isIt
                        ? "Usa Modello"
                        : "Use Template"}
                    </button>
                    {onSetDefaultTemplate && (
                      <button
                        type="button"
                        className={`btn ${isDefault ? "active" : ""}`}
                        style={{ padding: "4px 8px", fontSize: 11 }}
                        onClick={() => onSetDefaultTemplate(tpl.id)}
                      >
                        {isDefault
                          ? isIt
                            ? "★ Predefinito"
                            : "★ Default"
                          : isIt
                          ? "☆ Imposta predefinito"
                          : "☆ Set Default"}
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
};



export const ElementSettingsModal: React.FC<{
  doc: DocumentModel;
  language: UiLanguage;
  onChange: (doc: DocumentModel) => void;
  onClose: () => void;
}> = ({ doc, language, onChange, onClose }) => {
  const [selectedKey, setSelectedKey] = useState<ElementType>("SceneHeading");
  const [draftSettings, setDraftSettings] = useState<ElementSetting[]>(() =>
    doc.element_settings.map((s) => ({ ...s, style: { ...s.style } }))
  );

  const elementItems: { key: ElementType; shortcut: string }[] = [
    ...STANDARD_ELEMENTS.map((el) => ({ key: el.key, shortcut: el.shortcut })),
    ...draftSettings
      .filter((s) => typeof s.element_type !== "string")
      .map((s) => ({ key: s.element_type, shortcut: "Custom" })),
  ];

  const active =
    draftSettings.find((s) => elementTypeEquals(s.element_type, selectedKey)) ??
    draftSettings[0];

  const patchActive = (patch: Partial<ElementSetting>) => {
    setDraftSettings((prev) =>
      prev.map((s) =>
        elementTypeEquals(s.element_type, active.element_type) ? { ...s, ...patch } : s
      )
    );
  };

  const patchStyle = (patch: Partial<ElementSetting["style"]>) => {
    patchActive({ style: { ...active.style, ...patch } });
  };

  const handleResetDefaults = () => {
    const defaults: Record<string, Partial<ElementSetting>> = {
      SceneHeading: { left_indent_in: 1.5, right_indent_in: 7.5, first_indent_in: 0, space_before_pt: 24, spacing: 1, alignment: "Left", starts_new_page: false, style: { bold: false, italic: false, underline: false, all_caps: true, strikethrough: false } },
      Action: { left_indent_in: 1.5, right_indent_in: 7.5, first_indent_in: 0, space_before_pt: 12, spacing: 1, alignment: "Left", starts_new_page: false, style: { bold: false, italic: false, underline: false, all_caps: false, strikethrough: false } },
      Character: { left_indent_in: 3.5, right_indent_in: 7.25, first_indent_in: 0, space_before_pt: 12, spacing: 1, alignment: "Left", starts_new_page: false, style: { bold: false, italic: false, underline: false, all_caps: true, strikethrough: false } },
      Parenthetical: { left_indent_in: 3.0, right_indent_in: 5.5, first_indent_in: -0.1, space_before_pt: 0, spacing: 1, alignment: "Left", starts_new_page: false, style: { bold: false, italic: false, underline: false, all_caps: false, strikethrough: false } },
      Dialogue: { left_indent_in: 2.5, right_indent_in: 6.0, first_indent_in: 0, space_before_pt: 0, spacing: 1, alignment: "Left", starts_new_page: false, style: { bold: false, italic: false, underline: false, all_caps: false, strikethrough: false } },
      Transition: { left_indent_in: 5.5, right_indent_in: 7.1, first_indent_in: 0, space_before_pt: 12, spacing: 1, alignment: "Right", starts_new_page: false, style: { bold: false, italic: false, underline: false, all_caps: true, strikethrough: false } },
      Shot: { left_indent_in: 1.5, right_indent_in: 7.5, first_indent_in: 0, space_before_pt: 12, spacing: 1, alignment: "Left", starts_new_page: false, style: { bold: false, italic: false, underline: false, all_caps: true, strikethrough: false } },
      General: { left_indent_in: 1.5, right_indent_in: 7.5, first_indent_in: 0, space_before_pt: 0, spacing: 1, alignment: "Left", starts_new_page: false, style: { bold: false, italic: false, underline: false, all_caps: false, strikethrough: false } },
    };
    setDraftSettings((prev) =>
      prev.map((s) => {
        const key = typeof s.element_type === "string" ? s.element_type : "";
        const d = defaults[key];
        return d ? { ...s, ...d, style: { ...s.style, ...(d.style ?? {}) } } : s;
      })
    );
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" style={{ width: 720 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>
            {language === "it"
              ? "Formato → Elementi (Margini, Interlinea & Stili)"
              : "Format → Elements (Margins, Spacing & Styles)"}
          </h2>
          <button className="btn" onClick={onClose}>
            {t(language, "cancel")}
          </button>
        </div>
        <div className="modal-body">
          <div style={{ display: "grid", gridTemplateColumns: "185px 1fr", gap: 16 }}>
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              {elementItems.map((el) => (
                <button
                  key={elementTypeKey(el.key)}
                  className={`btn ${elementTypeEquals(selectedKey, el.key) ? "active" : ""}`}
                  style={{ justifyContent: "space-between", width: "100%" }}
                  onClick={() => setSelectedKey(el.key)}
                >
                  <span>{elementLabel(el.key)}</span>
                  <span style={{ fontSize: 10, opacity: 0.7 }}>{el.shortcut}</span>
                </button>
              ))}
            </div>

            {active && (
              <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div className="field-grid">
                  <div className="field">
                    <label>{language === "it" ? "Rientro Sinistro (in)" : "Left Indent (in)"}</label>
                    <input
                      type="number"
                      step={0.05}
                      min={0.5}
                      max={6.5}
                      value={active.left_indent_in}
                      onChange={(e) => {
                        const v = parseFloat(e.target.value);
                        if (Number.isFinite(v)) patchActive({ left_indent_in: v });
                      }}
                    />
                  </div>
                  <div className="field">
                    <label>{language === "it" ? "Margine Destro (in)" : "Right Indent (in)"}</label>
                    <input
                      type="number"
                      step={0.05}
                      min={2.0}
                      max={8.0}
                      value={active.right_indent_in}
                      onChange={(e) => {
                        const v = parseFloat(e.target.value);
                        if (Number.isFinite(v)) patchActive({ right_indent_in: v });
                      }}
                    />
                  </div>
                  <div className="field">
                    <label>{language === "it" ? "Prima Riga (in)" : "First Line Indent (in)"}</label>
                    <input
                      type="number"
                      step={0.05}
                      min={-1.0}
                      max={2.0}
                      value={active.first_indent_in}
                      onChange={(e) => {
                        const v = parseFloat(e.target.value);
                        if (Number.isFinite(v)) patchActive({ first_indent_in: v });
                      }}
                    />
                  </div>
                  <div className="field">
                    <label>{language === "it" ? "Spazio Prima (pt — 12 = 1 riga)" : "Space Before (pt — 12 = 1 line)"}</label>
                    <input
                      type="number"
                      step={6}
                      min={0}
                      max={48}
                      value={active.space_before_pt}
                      onChange={(e) => {
                        const v = parseFloat(e.target.value);
                        if (Number.isFinite(v)) patchActive({ space_before_pt: v });
                      }}
                    />
                  </div>
                  <div className="field">
                    <label>{language === "it" ? "Interlinea" : "Line Spacing"}</label>
                    <select
                      value={active.spacing}
                      onChange={(e) => {
                        const v = parseFloat(e.target.value);
                        if (Number.isFinite(v)) patchActive({ spacing: v });
                      }}
                    >
                      <option value={1}>
                        {language === "it" ? "1.0 (Singola / Standard)" : "1.0 (Single / Standard)"}
                      </option>
                      <option value={1.5}>1.5</option>
                      <option value={2}>
                        {language === "it" ? "2.0 (Doppia / Multi-Cam)" : "2.0 (Double / Multi-Cam)"}
                      </option>
                    </select>
                  </div>
                  <div className="field">
                    <label>{language === "it" ? "Allineamento" : "Alignment"}</label>
                    <select
                      value={active.alignment}
                      onChange={(e) => patchActive({ alignment: e.target.value as Alignment })}
                    >
                      <option value="Left">Left</option>
                      <option value="Center">Center</option>
                      <option value="Right">Right</option>
                      <option value="Full">Justify</option>
                    </select>
                  </div>
                </div>

                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={active.style.all_caps}
                      onChange={(e) => patchStyle({ all_caps: e.target.checked })}
                    />
                    <span>{language === "it" ? "TUTTO MAIUSCOLO" : "ALL CAPS"}</span>
                  </label>
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={active.style.bold}
                      onChange={(e) => patchStyle({ bold: e.target.checked })}
                    />
                    <span><strong>{language === "it" ? "Grassetto" : "Bold"}</strong></span>
                  </label>
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={active.style.italic}
                      onChange={(e) => patchStyle({ italic: e.target.checked })}
                    />
                    <span><em>{language === "it" ? "Corsivo" : "Italic"}</em></span>
                  </label>
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={active.style.underline}
                      onChange={(e) => patchStyle({ underline: e.target.checked })}
                    />
                    <span><u>{language === "it" ? "Sottolineato" : "Underline"}</u></span>
                  </label>
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={active.starts_new_page}
                      onChange={(e) => patchActive({ starts_new_page: e.target.checked })}
                    />
                    <span>
                      {language === "it"
                        ? "Inizia sempre su nuova pagina"
                        : "Always start on new page"}
                    </span>
                  </label>
                </div>
              </div>
            )}
          </div>
        </div>
        <div className="modal-footer" style={{ justifyContent: "space-between" }}>
          <button className="btn" onClick={handleResetDefaults}>
            {language === "it" ? "Ripristina Predefiniti Cinema" : "Reset Cinema Defaults"}
          </button>
          <div style={{ display: "flex", gap: 8 }}>
            <button className="btn" onClick={onClose}>
              {t(language, "cancel")}
            </button>
            <button
              className="btn primary"
              onClick={() => {
                onChange({ ...doc, element_settings: draftSettings });
                onClose();
              }}
            >
              {t(language, "applyRepaginate")}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
