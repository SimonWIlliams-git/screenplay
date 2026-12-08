import React, { useEffect, useMemo, useState } from "react";
import {
  BatchCastSidesRequest,
  BatchPdfExportRequest,
  CalibrationReport,
  DocumentModel,
  PdfExportOptions,
  ProductionReports,
  RevisionSet,
  ScriptDiffReport,
  UiLanguage,
} from "../../types";
import { t } from "../../i18n";
import { ModalDialog } from "./ModalDialog";
import {
  ColorPickerDropdown,
  VIVID_COLOR_OPTIONS,
  WGA_PAGE_COLOR_OPTIONS,
  sanitizeHexColor,
} from "../ColorPickerDropdown";

export const ReportsModal: React.FC<{
  reports: ProductionReports;
  language: UiLanguage;
  onExportCsv: (section: "scenes" | "characters" | "locations" | "revisions") => void;
  onClose: () => void;
}> = ({ reports, language, onExportCsv, onClose }) => {
  const [tab, setTab] = useState<"scenes" | "characters" | "locations" | "revisions">(
    "scenes"
  );

  return (
    <ModalDialog onClose={onClose} ariaLabel={t(language, "prodReportsTitle")} style={{ width: 880 }}>
        <div className="modal-header">
          <h2>
            {t(language, "prodReportsTitle")} &mdash; {reports.total_pages}{" "}
            {t(language, "pagesLabel").toLowerCase()} &middot; {reports.total_scenes}{" "}
            {t(language, "scenesCount")} &middot; {reports.total_words}{" "}
            {t(language, "wordsLabel").toLowerCase()} &middot; ~{reports.estimated_minutes} min
          </h2>
          <div style={{ display: "flex", gap: 6 }}>
            <button className="btn primary" onClick={() => onExportCsv(tab)}>
              {t(language, "exportCsv")}
            </button>
            <button className="btn" onClick={onClose}>
              {t(language, "close")}
            </button>
          </div>
        </div>
        <div className="modal-body">
          <div className="tab-row">
            <button
              className={`btn ${tab === "scenes" ? "active" : ""}`}
              onClick={() => setTab("scenes")}
            >
              {t(language, "sceneBreakdown")} ({reports.scenes.length})
            </button>
            <button
              className={`btn ${tab === "characters" ? "active" : ""}`}
              onClick={() => setTab("characters")}
            >
              {t(language, "castCharacters")} ({reports.characters.length})
            </button>
            <button
              className={`btn ${tab === "locations" ? "active" : ""}`}
              onClick={() => setTab("locations")}
            >
              {t(language, "locations")} ({reports.locations.length})
            </button>
            <button
              className={`btn ${tab === "revisions" ? "active" : ""}`}
              onClick={() => setTab("revisions")}
            >
              {t(language, "revisedPages")} ({reports.revised_pages.length})
            </button>
          </div>

          {tab === "scenes" && (
            <table className="data-table">
              <thead>
                <tr>
                  <th>#</th>
                  <th>Page</th>
                  <th>1/8ths</th>
                  <th>I/E</th>
                  <th>Heading</th>
                  <th>Cast</th>
                </tr>
              </thead>
              <tbody>
                {reports.scenes.map((s, idx) => (
                  <tr key={`${idx}-${s.number}-${s.heading}`}>
                    <td>{s.number}</td>
                    <td>{s.page}</td>
                    <td>{s.length_eighths}</td>
                    <td>{s.int_ext}</td>
                    <td>{s.heading}</td>
                    <td>{s.speaking_characters.join(", ")}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}

          {tab === "characters" && (
            <table className="data-table">
              <thead>
                <tr>
                  <th>Character</th>
                  <th>Speeches</th>
                  <th>Words</th>
                  <th>Share</th>
                  <th>Scenes</th>
                </tr>
              </thead>
              <tbody>
                {reports.characters.map((c) => (
                  <tr key={c.name}>
                    <td>{c.name}</td>
                    <td>{c.speeches}</td>
                    <td>{c.words}</td>
                    <td>{c.dialogue_share_pct}%</td>
                    <td>{c.scenes.join(", ")}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}

          {tab === "locations" && (
            <table className="data-table">
              <thead>
                <tr>
                  <th>Location</th>
                  <th>Scene Count</th>
                  <th>Scene Numbers</th>
                </tr>
              </thead>
              <tbody>
                {reports.locations.map((l) => (
                  <tr key={l.location}>
                    <td>{l.location}</td>
                    <td>{l.scene_count}</td>
                    <td>{l.scenes.join(", ")}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}

          {tab === "revisions" && (
            <table className="data-table">
              <thead>
                <tr>
                  <th>Page</th>
                  <th>WGA Color</th>
                  <th>Changed Lines</th>
                </tr>
              </thead>
              <tbody>
                {reports.revised_pages.length === 0 ? (
                  <tr>
                    <td colSpan={3} style={{ color: "var(--text-muted)" }}>
                      No revised pages yet. Enable Revision Mode in the toolbar to track changes.
                    </td>
                  </tr>
                ) : (
                  reports.revised_pages.map((r) => (
                    <tr key={r.page_label}>
                      <td>{r.page_label}</td>
                      <td>
                        <span
                          style={{
                            display: "inline-block",
                            width: 14,
                            height: 14,
                            borderRadius: 3,
                            backgroundColor: sanitizeHexColor(r.color_hex, "#71717A")!,
                            border: "1px solid #666",
                            verticalAlign: "middle",
                            marginRight: 6,
                          }}
                        />
                        {r.color_hex}
                      </td>
                      <td>{r.changed_lines}</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          )}
        </div>
    </ModalDialog>
  );
};

export const CalibrationModal: React.FC<{
  report: CalibrationReport | null;
  onGenerateSuite: () => void;
  onComparePdf: () => void;
  onClose: () => void;
}> = ({ report, onGenerateSuite, onComparePdf, onClose }) => {
  return (
    <ModalDialog onClose={onClose} ariaLabel="PDF Pagination Verification Tool" style={{ width: 880 }}>
        <div className="modal-header">
          <h2>PDF Pagination Verification Tool</h2>
          <button className="btn" onClick={onClose}>
            Close
          </button>
        </div>
        <div className="modal-body">
          <div className="callout">
            <strong>How to verify page-by-page pagination against a reference screenplay PDF:</strong>
            <br />
            1. Open your screenplay <code>.fdx</code> (or generate a 45-page pagination benchmark
            script).
            <br />
            2. Click <em>Compare Against Reference PDF</em> below to inspect exact page-by-page
            line break parity across the entire document.
          </div>

          <div style={{ display: "flex", gap: 10 }}>
            <button className="btn primary" onClick={onGenerateSuite}>
              Generate 45-Page Pagination Benchmark .fdx
            </button>
            <button className="btn active" onClick={onComparePdf}>
              Compare Current Script Against Reference PDF...
            </button>
          </div>

          {report && (
            <>
              <div
                className={`callout ${
                  report.parity_percentage === 100 ? "ok" : "warn"
                }`}
              >
                <strong>
                  Parity: {report.parity_percentage}% ({report.exact_match_pages}/
                  {Math.max(report.screenplay_pages, report.reference_pages)} pages exact)
                </strong>{" "}
                &middot; Screenplay: <strong>{report.screenplay_pages}</strong> pgs vs
                Reference PDF: <strong>{report.reference_pages}</strong> pgs &middot; Page 42:{" "}
                <strong>
                  {report.page_42_matches === null
                    ? "N/A (<42 pgs)"
                    : report.page_42_matches
                    ? "EXACT MATCH"
                    : "DRIFT DETECTED"}
                </strong>
                <br />
                {report.suggestion}
              </div>

              <table className="data-table">
                <thead>
                  <tr>
                    <th>Page</th>
                    <th>Status</th>
                    <th>Screenplay First Line</th>
                    <th>Reference PDF First Line</th>
                  </tr>
                </thead>
                <tbody>
                  {report.diffs.slice(0, 60).map((d) => {
                    const ok = d.first_line_matches && d.last_line_matches;
                    return (
                      <tr key={d.page_number}>
                        <td>
                          <strong>{d.page_number}</strong>
                        </td>
                        <td style={{ color: ok ? "var(--success)" : "var(--danger)" }}>
                          {ok ? "MATCH" : "DIFF"}
                        </td>
                        <td style={{ fontFamily: "var(--script-font)" }}>
                          {d.screenplay_first_line}
                        </td>
                        <td style={{ fontFamily: "var(--script-font)" }}>
                          {d.reference_first_line}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </>
          )}
        </div>
    </ModalDialog>
  );
};


const CAST_SIDES_COPY: Record<
  UiLanguage,
  {
    tab: string;
    heading: (sel: number, total: number) => string;
    all: string;
    none: string;
    noChars: string;
    highlight: string;
    watermarkToggle: string;
    appendDate: (d: string) => string;
    hint: string;
    exporting: string;
    exportBtn: (n: number) => string;
  }
> = {
  en: {
    tab: "Batch Cast Sides",
    heading: (sel, total) => `Cast members to export (${sel}/${total})`,
    all: "All",
    none: "None",
    noChars: "No speaking characters detected in this script.",
    highlight: "Automatically highlight each actor's own dialogue in yellow",
    watermarkToggle: "Apply per-actor watermark",
    appendDate: (d) => `Append today's date (${d})`,
    hint: "Each actor receives only the pages where they speak (optionally intersected with the scene filter below), preserving original page numbers.",
    exporting: "Exporting Sides...",
    exportBtn: (n) => `Choose Folder & Export ${n} Sides...`,
  },
  it: {
    tab: "Sides per Cast (Batch)",
    heading: (sel, total) => `Attori da esportare (${sel}/${total})`,
    all: "Tutti",
    none: "Nessuno",
    noChars: "Nessun personaggio parlante rilevato nel copione.",
    highlight: "Evidenzia automaticamente in giallo le battute di ogni attore nel proprio PDF",
    watermarkToggle: "Applica filigrana personalizzata per attore",
    appendDate: (d) => `Includi data odierna nella filigrana (${d})`,
    hint: "Ogni attore riceve solo le pagine in cui parla (filtrabili anche per scene del piano di lavorazione qui sotto), mantenendo i numeri pagina originali.",
    exporting: "Esportazione Sides...",
    exportBtn: (n) => `Scegli Cartella ed Esporta ${n} Sides...`,
  },
  es: {
    tab: "Sides por Reparto (Lote)",
    heading: (sel, total) => `Actores a exportar (${sel}/${total})`,
    all: "Todos",
    none: "Ninguno",
    noChars: "No se detectaron personajes con diálogo en este guion.",
    highlight: "Resaltar automáticamente en amarillo los diálogos de cada actor",
    watermarkToggle: "Aplicar marca de agua por actor",
    appendDate: (d) => `Añadir fecha de hoy (${d})`,
    hint: "Cada actor recibe solo las páginas en las que habla (combinables con el filtro de escenas), manteniendo la numeración original.",
    exporting: "Exportando Sides...",
    exportBtn: (n) => `Elegir Carpeta y Exportar ${n} Sides...`,
  },
  fr: {
    tab: "Sides par Cast (Lot)",
    heading: (sel, total) => `Acteurs à exporter (${sel}/${total})`,
    all: "Tous",
    none: "Aucun",
    noChars: "Aucun personnage parlant détecté dans ce scénario.",
    highlight: "Surligner automatiquement en jaune les répliques de chaque acteur",
    watermarkToggle: "Appliquer un filigrane par acteur",
    appendDate: (d) => `Ajouter la date du jour (${d})`,
    hint: "Chaque acteur reçoit uniquement les pages où il parle (combinables avec le filtre de scènes), en conservant la pagination d'origine.",
    exporting: "Export des Sides...",
    exportBtn: (n) => `Choisir le dossier et exporter ${n} Sides...`,
  },
  de: {
    tab: "Cast-Sides (Stapel)",
    heading: (sel, total) => `Darsteller für Export (${sel}/${total})`,
    all: "Alle",
    none: "Keine",
    noChars: "Keine sprechenden Figuren in diesem Drehbuch erkannt.",
    highlight: "Dialoge jedes Darstellers automatisch gelb markieren",
    watermarkToggle: "Wasserzeichen pro Darsteller anwenden",
    appendDate: (d) => `Heutiges Datum anhängen (${d})`,
    hint: "Jeder Darsteller erhält nur die Seiten mit eigenen Dialogen (optional mit Szenenfilter), unter Beibehaltung der Original-Seitenzahlen.",
    exporting: "Sides werden exportiert...",
    exportBtn: (n) => `Ordner wählen & ${n} Sides exportieren...`,
  },
  pt: {
    tab: "Sides por Elenco (Lote)",
    heading: (sel, total) => `Atores para exportar (${sel}/${total})`,
    all: "Todos",
    none: "Nenhum",
    noChars: "Nenhum personagem com falas detectado neste roteiro.",
    highlight: "Destacar automaticamente em amarelo as falas de cada ator",
    watermarkToggle: "Aplicar marca d'água por ator",
    appendDate: (d) => `Incluir data de hoje (${d})`,
    hint: "Cada ator recebe apenas as páginas em que fala (opcionalmente com filtro de cenas), preservando a numeração original.",
    exporting: "Exportando Sides...",
    exportBtn: (n) => `Escolher Pasta e Exportar ${n} Sides...`,
  },
};

export const PdfExportModal: React.FC<{
  language: UiLanguage;
  defaultWatermark: string;
  defaultBatchWatermarkTemplate?: string;
  defaultEmbedUnicodePdf?: boolean;
  hasTitlePage: boolean;
  revisedCount: number;
  revisionSets: RevisionSet[];
  revisionPageCounts: Record<number, number>;
  defaultColorRevisionText: boolean;
  characters: string[];
  onExport: (opts: PdfExportOptions) => boolean | string | Promise<boolean | string>;
  onBatchExport: (req: BatchPdfExportRequest) => boolean | string | Promise<boolean | string>;
  onBatchCastSidesExport?: (req: BatchCastSidesRequest) => boolean | string | Promise<boolean | string>;
  onClose: () => void;
}> = ({
  language,
  defaultWatermark,
  defaultBatchWatermarkTemplate = "",
  defaultEmbedUnicodePdf = true,
  hasTitlePage,
  revisedCount,
  revisionSets,
  revisionPageCounts,
  defaultColorRevisionText,
  characters,
  onExport,
  onBatchExport,
  onBatchCastSidesExport,
  onClose,
}) => {
  const isIt = language === "it";
  const sidesCopy = CAST_SIDES_COPY[language] ?? CAST_SIDES_COPY.en;
  const [exportMode, setExportMode] = useState<"single" | "batch" | "castSides">("single");
  const [selectedCastSides, setSelectedCastSides] = useState<string[]>(() => characters);
  const [isExporting, setIsExporting] = useState(false);
  const [exportError, setExportError] = useState<string | null>(null);
  const [castSidesWmEnabled, setCastSidesWmEnabled] = useState(true);

  useEffect(() => {
    setSelectedCastSides((prev) => {
      const validSet = new Set(characters);
      const kept = prev.filter((ch) => validSet.has(ch));
      if (kept.length === 0 && prev.length === 0) return [];
      return kept.length > 0 ? kept : characters;
    });
  }, [characters]);
  const [castSidesWmTemplate, setCastSidesWmTemplate] = useState("SIDES — {NAME}");
  const [castSidesHighlightActor, setCastSidesHighlightActor] = useState(true);
  const [watermark, setWatermark] = useState(defaultWatermark);
  const [batchTemplate, setBatchTemplate] = useState(
    defaultBatchWatermarkTemplate.trim()
      ? defaultBatchWatermarkTemplate
      : defaultWatermark.trim()
      ? defaultWatermark.includes("{NAME}")
        ? defaultWatermark
        : `${defaultWatermark.trim()} - {NAME}`
      : isIt
      ? "RISERVATO — {NAME}"
      : "CONFIDENTIAL — {NAME}"
  );
  const [batchRecipientsText, setBatchRecipientsText] = useState("");
  const [batchIncludeDate, setBatchIncludeDate] = useState(true);
  const [revisedOnly, setRevisedOnly] = useState(false);
  const [revisionSetId, setRevisionSetId] = useState<number | null>(null);
  const [includeTitle, setIncludeTitle] = useState(hasTitlePage);
  const [includeHighlights, setIncludeHighlights] = useState(true);
  const [colorRevisionText, setColorRevisionText] = useState(defaultColorRevisionText);
  const [embedUnicode, setEmbedUnicode] = useState(defaultEmbedUnicodePdf);
  const [sidesScenes, setSidesScenes] = useState("");
  const [sidesCharacter, setSidesCharacter] = useState("");

  const parsedRecipients = useMemo(
    () =>
      batchRecipientsText
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line.length > 0),
    [batchRecipientsText]
  );

  const todayIso = useMemo(() => new Date().toISOString().slice(0, 10), []);
  const previewWatermark = useMemo(() => {
    const sampleName = parsedRecipients[0] || (isIt ? "MARIO ROSSI" : "JOHN DOE");
    const tpl = batchTemplate.trim();
    let base = !tpl
      ? sampleName
      : tpl.includes("{NAME}")
      ? tpl.replace(/\{NAME\}/g, sampleName)
      : tpl.includes("{name}")
      ? tpl.replace(/\{name\}/g, sampleName)
      : `${tpl} - ${sampleName}`;
    if (batchIncludeDate) base += ` (${todayIso})`;
    return base.toUpperCase();
  }, [batchTemplate, batchIncludeDate, parsedRecipients, todayIso, isIt]);

  const titleDisabled =
    revisedOnly || revisionSetId !== null || !!sidesScenes.trim() || !!sidesCharacter;
  const buildBaseOptions = (wm: string | null): PdfExportOptions => ({
    watermark_text: wm,
    revised_pages_only: revisionSetId !== null ? false : revisedOnly,
    include_title_page: titleDisabled ? false : includeTitle,
    include_character_highlights: includeHighlights,
    sides_scenes: sidesScenes.trim() || null,
    sides_character: sidesCharacter || null,
    embed_unicode_font: embedUnicode,
    revision_set_id: revisionSetId,
    color_revision_text: colorRevisionText,
  });

  return (
    <ModalDialog onClose={onClose} ariaLabel={t(language, "pdfOptionsTitle")} style={{ width: 600 }}>
        <div className="modal-header">
          <h2>{t(language, "pdfOptionsTitle")}</h2>
          <button className="btn" onClick={onClose}>
            {t(language, "cancel")}
          </button>
        </div>
        <div className="modal-body" style={{ maxHeight: "75vh", overflowY: "auto" }}>
          <div style={{ display: "flex", gap: 6, marginBottom: 4 }}>
            <button
              className={`btn ${exportMode === "single" ? "active" : ""}`}
              style={{ flex: 1, justifyContent: "center" }}
              onClick={() => setExportMode("single")}
            >
              {isIt ? "PDF Singolo" : "Single PDF"}
            </button>
            <button
              className={`btn ${exportMode === "batch" ? "active" : ""}`}
              style={{ flex: 1, justifyContent: "center" }}
              onClick={() => setExportMode("batch")}
            >
              Batch Anti-Leak
            </button>
            {onBatchCastSidesExport && (
              <button
                className={`btn ${exportMode === "castSides" ? "active" : ""}`}
                style={{ flex: 1, justifyContent: "center" }}
                onClick={() => setExportMode("castSides")}
              >
                {sidesCopy.tab}
              </button>
            )}
          </div>

          {exportMode === "single" ? (
            <div className="field">
              <label>{t(language, "watermarkLabel")}</label>
              <input
                value={watermark}
                onChange={(e) => setWatermark(e.target.value)}
                placeholder="CONFIDENTIAL — CAST COPY"
                autoFocus
              />
            </div>
          ) : exportMode === "castSides" ? (
            <div
              style={{
                display: "flex",
                flexDirection: "column",
                gap: 8,
                padding: "10px 12px",
                borderRadius: 6,
                border: "1px solid var(--border)",
                background: "var(--bg-elevated)",
              }}
            >
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 8,
                }}
              >
                <span style={{ fontSize: 12, fontWeight: 600 }}>
                  {sidesCopy.heading(selectedCastSides.length, characters.length)}
                </span>
                <div style={{ display: "flex", gap: 6 }}>
                  <button
                    type="button"
                    className="btn"
                    style={{ padding: "2px 8px", fontSize: 11 }}
                    onClick={() => setSelectedCastSides(characters)}
                  >
                    {sidesCopy.all}
                  </button>
                  <button
                    type="button"
                    className="btn"
                    style={{ padding: "2px 8px", fontSize: 11 }}
                    onClick={() => setSelectedCastSides([])}
                  >
                    {sidesCopy.none}
                  </button>
                </div>
              </div>
              {characters.length === 0 ? (
                <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
                  {sidesCopy.noChars}
                </div>
              ) : (
                <div
                  style={{
                    display: "flex",
                    flexWrap: "wrap",
                    gap: 6,
                    maxHeight: 130,
                    overflowY: "auto",
                    padding: "6px 8px",
                    borderRadius: 5,
                    border: "1px solid var(--border)",
                    background: "var(--bg-surface)",
                  }}
                >
                  {characters.map((ch) => {
                    const checked = selectedCastSides.includes(ch);
                    return (
                      <label
                        key={ch}
                        style={{
                          display: "inline-flex",
                          alignItems: "center",
                          gap: 5,
                          padding: "3px 8px",
                          borderRadius: 99,
                          fontSize: 11.5,
                          cursor: "pointer",
                          border: checked
                            ? "1px solid var(--accent)"
                            : "1px solid var(--border)",
                          background: checked ? "var(--accent-dim)" : "var(--bg-elevated)",
                        }}
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() =>
                            setSelectedCastSides((prev) =>
                              prev.includes(ch)
                                ? prev.filter((x) => x !== ch)
                                : [...prev, ch]
                            )
                          }
                        />
                        <span>{ch}</span>
                      </label>
                    );
                  })}
                </div>
              )}
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={castSidesHighlightActor}
                  onChange={(e) => setCastSidesHighlightActor(e.target.checked)}
                />
                <span>{sidesCopy.highlight}</span>
              </label>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={castSidesWmEnabled}
                  onChange={(e) => setCastSidesWmEnabled(e.target.checked)}
                />
                <span>{sidesCopy.watermarkToggle}</span>
              </label>
              {castSidesWmEnabled && (
                <>
                  <div className="field" style={{ marginBottom: 0 }}>
                    <input
                      value={castSidesWmTemplate}
                      onChange={(e) => setCastSidesWmTemplate(e.target.value)}
                      placeholder="SIDES — {NAME}"
                    />
                  </div>
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={batchIncludeDate}
                      onChange={(e) => setBatchIncludeDate(e.target.checked)}
                    />
                    <span>{sidesCopy.appendDate(todayIso)}</span>
                  </label>
                </>
              )}
              <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                {sidesCopy.hint}
              </div>
            </div>
          ) : (
            <div
              style={{
                display: "flex",
                flexDirection: "column",
                gap: 8,
                padding: "10px 12px",
                borderRadius: 6,
                border: "1px solid var(--border)",
                background: "var(--bg-elevated)",
              }}
            >
              <div className="field" style={{ marginBottom: 0 }}>
                <label>
                  {isIt
                    ? "Template Filigrana (usa {NAME} per il destinatario)"
                    : "Watermark Template (use {NAME} for each recipient)"}
                </label>
                <input
                  value={batchTemplate}
                  onChange={(e) => setBatchTemplate(e.target.value)}
                  placeholder="CONFIDENTIAL — {NAME}"
                />
              </div>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={batchIncludeDate}
                  onChange={(e) => setBatchIncludeDate(e.target.checked)}
                />
                <span>
                  {isIt
                    ? `Includi data odierna nella filigrana (${todayIso})`
                    : `Append today's date to watermark (${todayIso})`}
                </span>
              </label>
              <div
                style={{
                  fontSize: 11,
                  color: "var(--text-muted)",
                  padding: "4px 8px",
                  borderRadius: 4,
                  background: "var(--bg-surface)",
                  border: "1px dashed var(--border)",
                }}
              >
                <strong>{isIt ? "Anteprima:" : "Preview:"}</strong> {previewWatermark}
              </div>
              <div className="field" style={{ marginBottom: 0 }}>
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 8,
                    marginBottom: 4,
                  }}
                >
                  <label style={{ margin: 0 }}>
                    {isIt
                      ? `Destinatari (uno per riga — ${parsedRecipients.length} PDF)`
                      : `Recipients (one per line — ${parsedRecipients.length} PDFs)`}
                  </label>
                  <div style={{ display: "flex", gap: 6 }}>
                    {characters.length > 0 && (
                      <button
                        type="button"
                        className="btn"
                        style={{ padding: "2px 8px", fontSize: 11 }}
                        onClick={() => {
                          const existing = new Set(
                            parsedRecipients.map((r) => r.toUpperCase())
                          );
                          const merged = [...parsedRecipients];
                          for (const ch of characters) {
                            if (!existing.has(ch.toUpperCase())) {
                              merged.push(ch);
                              existing.add(ch.toUpperCase());
                            }
                          }
                          setBatchRecipientsText(merged.join("\n"));
                        }}
                      >
                        {isIt
                          ? `+ Carica Cast (${characters.length})`
                          : `+ Load Cast (${characters.length})`}
                      </button>
                    )}
                    {parsedRecipients.length > 0 && (
                      <button
                        type="button"
                        className="btn"
                        style={{ padding: "2px 8px", fontSize: 11 }}
                        onClick={() => setBatchRecipientsText("")}
                      >
                        {isIt ? "Pulisci" : "Clear"}
                      </button>
                    )}
                  </div>
                </div>
                <textarea
                  rows={5}
                  value={batchRecipientsText}
                  onChange={(e) => setBatchRecipientsText(e.target.value)}
                  placeholder={
                    isIt
                      ? "MARIO ROSSI — REGISTA\nCLARA BIANCHI — PROD. ESECUTIVO\nLUCA VERDI — DOP"
                      : "JANE DOE — DIRECTOR\nJOHN SMITH — PRODUCER\nCAST MEMBER 1"
                  }
                  style={{
                    width: "100%",
                    resize: "vertical",
                    fontFamily: "var(--script-font)",
                    fontSize: 12,
                    padding: "6px 8px",
                    borderRadius: 5,
                    border: "1px solid var(--border)",
                    background: "var(--bg-surface)",
                    color: "var(--text-main)",
                    boxSizing: "border-box",
                  }}
                />
              </div>
            </div>
          )}

          <div className="form-grid">
            <div className="field" style={exportMode === "castSides" ? { gridColumn: "1 / -1" } : undefined}>
              <label>
                {isIt
                  ? "Sides — Filtra Scene (es. 1, 4, 12-15, 42A)"
                  : "Production Sides — Scene Filter (e.g. 1, 4, 12-15, 42A)"}
              </label>
              <input
                value={sidesScenes}
                onChange={(e) => setSidesScenes(e.target.value)}
                placeholder="1, 4, 12-15"
              />
            </div>
            {exportMode !== "castSides" && (
              <div className="field">
                <label>
                  {isIt
                    ? "Sides — Filtra Personaggio (opzionale)"
                    : "Production Sides — Character Filter (optional)"}
                </label>
                <select
                  value={sidesCharacter}
                  onChange={(e) => setSidesCharacter(e.target.value)}
                >
                  <option value="">
                    {isIt ? "(Tutti i personaggi)" : "(All characters)"}
                  </option>
                  {characters.map((ch) => (
                    <option key={ch} value={ch}>
                      {ch}
                    </option>
                  ))}
                </select>
              </div>
            )}
          </div>
          {exportMode !== "castSides" && (
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={includeTitle}
                disabled={revisedOnly || revisionSetId !== null || !!sidesScenes.trim() || !!sidesCharacter}
                onChange={(e) => setIncludeTitle(e.target.checked)}
              />
              <span>{t(language, "includeTitleLabel")}</span>
            </label>
          )}
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={revisedOnly}
              disabled={revisionSetId !== null}
              onChange={(e) => setRevisedOnly(e.target.checked)}
            />
            <span>
              {t(language, "revisedOnlyLabel")} ({revisedCount})
            </span>
          </label>
          <div className="field">
            <label>
              {isIt
                ? "Esporta solo pagine di un singolo colore di revisione (opzionale)"
                : "Export ONLY pages from one revision color (optional)"}
            </label>
            <select
              value={revisionSetId ?? ""}
              onChange={(e) => {
                const v = e.target.value ? parseInt(e.target.value, 10) : null;
                setRevisionSetId(v);
              }}
            >
              <option value="">
                {isIt ? "(Nessun filtro per colore singolo)" : "(All revision colors)"}
              </option>
              {revisionSets.map((rs) => (
                <option key={rs.id} value={rs.id}>
                  {rs.name}
                  {rs.date ? ` (${rs.date})` : ""} — {revisionPageCounts[rs.id] ?? 0}{" "}
                  {isIt ? "pag." : "pgs"}
                </option>
              ))}
            </select>
          </div>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={colorRevisionText}
              onChange={(e) => setColorRevisionText(e.target.checked)}
            />
            <span>
              {isIt
                ? "Colora il testo e gli asterischi (*) delle revisioni per Revision Set (Blue, Pink, Yellow...)"
                : "Color revised text & revision marks (*) by Revision Set (Blue, Pink, Yellow...)"}
            </span>
          </label>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={includeHighlights}
              onChange={(e) => setIncludeHighlights(e.target.checked)}
            />
            <span>{t(language, "includeHighlightsLabel")}</span>
          </label>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={embedUnicode}
              onChange={(e) => setEmbedUnicode(e.target.checked)}
            />
            <span>
              {isIt
                ? "Incorpora font Courier TrueType Unicode (PDF portatile — greco, cirillico, polacco)"
                : "Embed TrueType Courier Unicode Font (portable PDF — Greek, Cyrillic, Polish)"}
            </span>
          </label>
          {exportError && (
            <div
              style={{
                padding: "8px 12px",
                borderRadius: 6,
                background: "var(--danger-bg)",
                border: "1px solid var(--danger)",
                color: "var(--danger-text)",
                fontSize: 12,
                wordBreak: "break-word",
              }}
            >
              {exportError}
            </div>
          )}
        </div>
        <div className="modal-footer">
          <button className="btn" disabled={isExporting} onClick={onClose}>
            {t(language, "cancel")}
          </button>
          {exportMode === "single" ? (
            <button
              className="btn primary"
              disabled={isExporting}
              onClick={async () => {
                setExportError(null);
                setIsExporting(true);
                try {
                  const res = await onExport(buildBaseOptions(watermark.trim() || null));
                  if (res === true) onClose();
                  else if (typeof res === "string") setExportError(res);
                } finally {
                  setIsExporting(false);
                }
              }}
            >
              {isExporting ? (isIt ? "Esportazione..." : "Exporting...") : t(language, "exportNow")}
            </button>
          ) : exportMode === "castSides" && onBatchCastSidesExport ? (
            <button
              className="btn primary"
              disabled={isExporting || selectedCastSides.length === 0}
              onClick={async () => {
                setExportError(null);
                setIsExporting(true);
                try {
                  const res = await onBatchCastSidesExport({
                    characters: selectedCastSides,
                    watermarkTemplate: castSidesWmEnabled
                      ? castSidesWmTemplate.trim() || "SIDES — {NAME}"
                      : null,
                    dateStamp: castSidesWmEnabled && batchIncludeDate ? todayIso : null,
                    highlightActorDialogue: castSidesHighlightActor,
                    options: {
                      ...buildBaseOptions(null),
                      sides_character: null,
                      include_title_page: false,
                    },
                  });
                  if (res === true) onClose();
                  else if (typeof res === "string") setExportError(res);
                } finally {
                  setIsExporting(false);
                }
              }}
            >
              {isExporting
                ? sidesCopy.exporting
                : sidesCopy.exportBtn(selectedCastSides.length)}
            </button>
          ) : (
            <button
              className="btn primary"
              disabled={isExporting || parsedRecipients.length === 0}
              onClick={async () => {
                setExportError(null);
                setIsExporting(true);
                try {
                  const res = await onBatchExport({
                    recipients: parsedRecipients,
                    watermarkTemplate: batchTemplate.trim(),
                    dateStamp: batchIncludeDate ? todayIso : null,
                    options: buildBaseOptions(null),
                  });
                  if (res === true) onClose();
                  else if (typeof res === "string") setExportError(res);
                } finally {
                  setIsExporting(false);
                }
              }}
            >
              {isExporting
                ? isIt
                  ? "Esportazione Batch..."
                  : "Exporting Batch..."
                : isIt
                ? `Scegli Cartella ed Esporta ${parsedRecipients.length} PDF...`
                : `Choose Folder & Export ${parsedRecipients.length} PDFs...`}
            </button>
          )}
        </div>
    </ModalDialog>
  );
};

export const SmartTypeModal: React.FC<{
  doc: DocumentModel;
  language: UiLanguage;
  onRenameCharacter: (oldName: string, newName: string, alsoInBody: boolean) => void;
  onRenameLocation: (oldLoc: string, newLoc: string) => void;
  onClose: () => void;
}> = ({ doc, language, onRenameCharacter, onRenameLocation, onClose }) => {
  const [tab, setTab] = useState<"characters" | "locations">("characters");
  const [selectedOld, setSelectedOld] = useState("");
  const [newName, setNewName] = useState("");
  const [alsoInBody, setAlsoInBody] = useState(true);

  const { charCounts, locCounts } = useMemo(() => {
    const cc = new Map<string, number>();
    const lc = new Map<string, number>();
    const addChar = (raw: string) => {
      const base = raw.split("(")[0].trim().toUpperCase();
      if (base) cc.set(base, (cc.get(base) ?? 0) + 1);
    };
    const addLoc = (heading: string) => {
      const h = heading.trim().toUpperCase();
      const rest = h.replace(/^(INT\.\/EXT\.|EXT\.\/INT\.|INT\.|EXT\.|I\/E\.|EST\.)\s*/i, "");
      const loc = rest.split(" - ")[0].trim();
      if (loc) lc.set(loc, (lc.get(loc) ?? 0) + 1);
    };
    for (const blk of doc.blocks) {
      if (blk.kind === "Paragraph") {
        const txt = blk.data.runs.map((r) => r.text).join("");
        if (blk.data.element_type === "Character") addChar(txt);
        else if (blk.data.element_type === "SceneHeading") addLoc(txt);
      } else {
        for (const p of [...blk.data.left, ...blk.data.right]) {
          if (p.element_type === "Character") addChar(p.runs.map((r) => r.text).join(""));
        }
      }
    }
    return {
      charCounts: Array.from(cc.entries()).sort((a, b) => b[1] - a[1]),
      locCounts: Array.from(lc.entries()).sort((a, b) => b[1] - a[1]),
    };
  }, [doc.blocks]);

  const items = tab === "characters" ? charCounts : locCounts;

  return (
    <ModalDialog onClose={onClose} ariaLabel="SmartType Manager" style={{ width: 680 }}>
        <div className="modal-header">
          <h2>
            SmartType Manager &mdash;{" "}
            {language === "it" ? "Rinomina Cast & Location" : "Rename Cast & Locations"}
          </h2>
          <button className="btn" onClick={onClose}>
            {t(language, "close")}
          </button>
        </div>
        <div className="modal-body">
          <div className="tab-row">
            <button
              className={`btn ${tab === "characters" ? "active" : ""}`}
              onClick={() => {
                setTab("characters");
                setSelectedOld("");
                setNewName("");
              }}
            >
              {t(language, "castCharacters")} ({charCounts.length})
            </button>
            <button
              className={`btn ${tab === "locations" ? "active" : ""}`}
              onClick={() => {
                setTab("locations");
                setSelectedOld("");
                setNewName("");
              }}
            >
              {t(language, "locations")} ({locCounts.length})
            </button>
          </div>

          <div className="form-grid">
            <div className="field">
              <label>
                {language === "it" ? "Seleziona da rinominare" : "Select entry to rename / merge"}
              </label>
              <select
                value={selectedOld}
                onChange={(e) => {
                  setSelectedOld(e.target.value);
                  setNewName(e.target.value);
                }}
              >
                <option value="">
                  {language === "it" ? "-- Scegli --" : "-- Select --"}
                </option>
                {items.map(([name, cnt]) => (
                  <option key={name} value={name}>
                    {name} ({cnt})
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <label>{language === "it" ? "Nuovo nome" : "New name"}</label>
              <input
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                placeholder={tab === "characters" ? "NEW CHARACTER NAME" : "NEW LOCATION"}
              />
            </div>
          </div>

          {tab === "characters" && (
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={alsoInBody}
                onChange={(e) => setAlsoInBody(e.target.checked)}
              />
              <span>
                {language === "it"
                  ? "Rinomina anche le citazioni in Azioni e Dialoghi (oltre ai Character cue e Dual Dialogue)"
                  : "Also rename mentions inside Action & Dialogue blocks (in addition to Character cues)"}
              </span>
            </label>
          )}

          <div style={{ display: "flex", justifyContent: "flex-end" }}>
            <button
              className="btn primary"
              disabled={!selectedOld || !newName.trim() || selectedOld === newName.trim().toUpperCase()}
              onClick={() => {
                if (tab === "characters") {
                  onRenameCharacter(selectedOld, newName.trim(), alsoInBody);
                } else {
                  onRenameLocation(selectedOld, newName.trim());
                }
                setSelectedOld("");
                setNewName("");
              }}
            >
              {language === "it" ? "Applica in tutto il copione" : "Rename Across Entire Script"}
            </button>
          </div>

          <table className="data-table" style={{ marginTop: 8 }}>
            <thead>
              <tr>
                <th>{tab === "characters" ? "Character" : "Location"}</th>
                <th style={{ width: 90, textAlign: "right" }}>
                  {tab === "characters" ? "Cues" : "Scenes"}
                </th>
                <th style={{ width: 90 }}></th>
              </tr>
            </thead>
            <tbody>
              {items.map(([name, cnt]) => (
                <tr key={name}>
                  <td style={{ fontFamily: "var(--script-font)" }}>{name}</td>
                  <td style={{ textAlign: "right" }}>{cnt}</td>
                  <td style={{ textAlign: "right" }}>
                    <button
                      className="btn"
                      style={{ padding: "2px 8px", fontSize: 11 }}
                      onClick={() => {
                        setSelectedOld(name);
                        setNewName(name);
                      }}
                    >
                      {language === "it" ? "Rinomina" : "Rename"}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
    </ModalDialog>
  );
};


export const RevisionManagerModal: React.FC<{
  doc: DocumentModel;
  language: UiLanguage;
  onChange: (doc: DocumentModel) => void;
  onClearRevisions: () => void;
  onClose: () => void;
}> = ({ doc, language, onChange, onClearRevisions, onClose }) => {
  const rev = doc.revisions;
  const [newName, setNewName] = useState("");
  const [newDate, setNewDate] = useState(new Date().toISOString().slice(0, 10));
  const [newTextColor, setNewTextColor] = useState("#4F46E5");
  const [newPageColor, setNewPageColor] = useState("#E8E4FF");
  const [newMark, setNewMark] = useState("*");

  const updateRev = (patch: Partial<typeof rev>) =>
    onChange({ ...doc, revisions: { ...rev, ...patch } });

  const updateSet = (id: number, patch: Partial<RevisionSet>) =>
    updateRev({
      sets: rev.sets.map((s) => (s.id === id ? { ...s, ...patch } : s)),
    });

  const handleAddSet = () => {
    const maxId = rev.sets.reduce((m, s) => Math.max(m, s.id), 0);
    const created: RevisionSet = {
      id: maxId + 1,
      name: newName.trim() || `Rev. #${maxId + 1}`,
      color_hex: newTextColor,
      page_color_hex: newPageColor,
      mark: newMark.trim() || "*",
      date: newDate.trim(),
    };
    updateRev({
      sets: [...rev.sets, created],
      active_set_id: created.id,
      active: true,
    });
    setNewName("");
  };

  return (
    <ModalDialog onClose={onClose} ariaLabel={t(language, "revisionSetsMenu")} style={{ width: 780 }}>
        <div className="modal-header">
          <h2>
            {language === "it"
              ? "Gestione Avanzata Revision Set & Colori Draft"
              : "Revision Set Manager & Draft Colors"}
          </h2>
          <button className="btn primary" onClick={onClose}>
            {t(language, "close")}
          </button>
        </div>
        <div className="modal-body">
          <div style={{ display: "flex", alignItems: "center", gap: 14, flexWrap: "wrap" }}>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={rev.active}
                onChange={(e) => updateRev({ active: e.target.checked })}
              />
              <span>
                {language === "it"
                  ? "Modalità Revisione attiva (marca modifiche con *)"
                  : "Revision Mode active (mark edits with *)"}
              </span>
            </label>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={rev.show_page_colors}
                onChange={(e) => updateRev({ show_page_colors: e.target.checked })}
              />
              <span>
                {language === "it"
                  ? "Mostra colore pagina (WGA) su schermo e PDF"
                  : "Show WGA colored pages on screen & PDF"}
              </span>
            </label>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={rev.show_text_colors}
                onChange={(e) => updateRev({ show_text_colors: e.target.checked })}
              />
              <span>
                {language === "it"
                  ? "Mostra colore testo revisioni su schermo e PDF"
                  : "Show revision text colors on screen & PDF"}
              </span>
            </label>
            <button
              className="btn"
              style={{ marginLeft: "auto" }}
              onClick={onClearRevisions}
            >
              {t(language, "clearRevs")}
            </button>
          </div>

          <div style={{ maxHeight: 300, overflowY: "auto" }}>
            <table className="data-table">
              <thead>
                <tr>
                  <th style={{ width: 52 }}>{language === "it" ? "Attivo" : "Active"}</th>
                  <th>{language === "it" ? "Nome Revision Set" : "Revision Set Name"}</th>
                  <th style={{ width: 120 }}>{language === "it" ? "Data Draft" : "Draft Date"}</th>
                  <th style={{ width: 58 }}>{language === "it" ? "Testo" : "Ink"}</th>
                  <th style={{ width: 58 }}>{language === "it" ? "Carta" : "Page"}</th>
                  <th style={{ width: 52 }}>{language === "it" ? "Segno" : "Mark"}</th>
                  <th style={{ width: 52 }}></th>
                </tr>
              </thead>
              <tbody>
                {rev.sets.map((s) => (
                  <tr key={s.id}>
                    <td style={{ textAlign: "center" }}>
                      <input
                        type="radio"
                        checked={rev.active_set_id === s.id}
                        onChange={() => updateRev({ active_set_id: s.id })}
                      />
                    </td>
                    <td>
                      <input
                        className="search-input"
                        value={s.name}
                        onChange={(e) => updateSet(s.id, { name: e.target.value })}
                      />
                    </td>
                    <td>
                      <input
                        className="search-input"
                        value={s.date}
                        placeholder="YYYY-MM-DD"
                        onChange={(e) => updateSet(s.id, { date: e.target.value })}
                      />
                    </td>
                    <td style={{ textAlign: "center" }}>
                      <ColorPickerDropdown
                        value={s.color_hex}
                        options={VIVID_COLOR_OPTIONS}
                        language={language}
                        compact
                        align="right"
                        title={language === "it" ? "Colore testo revisione" : "Revision text color"}
                        onChange={(hex) => {
                          if (hex) updateSet(s.id, { color_hex: hex });
                        }}
                      />
                    </td>
                    <td style={{ textAlign: "center" }}>
                      <ColorPickerDropdown
                        value={s.page_color_hex}
                        options={WGA_PAGE_COLOR_OPTIONS}
                        language={language}
                        compact
                        align="right"
                        title={language === "it" ? "Colore pagina WGA" : "WGA page color"}
                        onChange={(hex) => {
                          if (hex) updateSet(s.id, { page_color_hex: hex });
                        }}
                      />
                    </td>
                    <td>
                      <input
                        className="search-input"
                        style={{ textAlign: "center", width: 38 }}
                        maxLength={2}
                        value={s.mark}
                        onChange={(e) => updateSet(s.id, { mark: e.target.value || "*" })}
                      />
                    </td>
                    <td style={{ textAlign: "right" }}>
                      <button
                        className="btn"
                        disabled={rev.sets.length <= 1}
                        style={{ padding: "2px 7px", fontSize: 11 }}
                        onClick={() => {
                          const remaining = rev.sets.filter((x) => x.id !== s.id);
                          updateRev({
                            sets: remaining,
                            active_set_id:
                              rev.active_set_id === s.id
                                ? remaining[0]?.id ?? 1
                                : rev.active_set_id,
                          });
                        }}
                      >
                        &times;
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          <div
            style={{
              display: "flex",
              gap: 8,
              alignItems: "center",
              paddingTop: 8,
              borderTop: "1px solid var(--border)",
            }}
          >
            <input
              className="search-input"
              style={{ flex: 2 }}
              placeholder={
                language === "it" ? "Nuovo colore (es. 2nd Blue / Tan Rev.)" : "New set name..."
              }
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
            />
            <input
              className="search-input"
              style={{ width: 120 }}
              value={newDate}
              onChange={(e) => setNewDate(e.target.value)}
              placeholder="YYYY-MM-DD"
            />
            <ColorPickerDropdown
              value={newTextColor}
              options={VIVID_COLOR_OPTIONS}
              language={language}
              compact
              align="right"
              title={language === "it" ? "Colore testo revisione" : "Revision text color"}
              onChange={(hex) => {
                if (hex) setNewTextColor(hex);
              }}
            />
            <ColorPickerDropdown
              value={newPageColor}
              options={WGA_PAGE_COLOR_OPTIONS}
              language={language}
              compact
              align="right"
              title={language === "it" ? "Colore pagina WGA" : "WGA page color"}
              onChange={(hex) => {
                if (hex) setNewPageColor(hex);
              }}
            />
            <input
              className="search-input"
              style={{ width: 40, textAlign: "center" }}
              maxLength={2}
              value={newMark}
              onChange={(e) => setNewMark(e.target.value)}
            />
            <button className="btn primary" onClick={handleAddSet}>
              + {language === "it" ? "Aggiungi Set" : "Add Set"}
            </button>
          </div>
        </div>
    </ModalDialog>
  );
};

export const DiffViewerModal: React.FC<{
  report: ScriptDiffReport;
  language: UiLanguage;
  onJumpToBlock: (blockIndex: number) => void;
  onExportDiffPdf: (changesOnly: boolean) => void;
  onApplyAsRevisions: () => void;
  onClose: () => void;
}> = ({
  report,
  language,
  onJumpToBlock,
  onExportDiffPdf,
  onApplyAsRevisions,
  onClose,
}) => {
  const [changesOnly, setChangesOnly] = useState(true);
  const [query, setQuery] = useState("");
  const [renderLimit, setRenderLimit] = useState(120);

  // Pre-compute lowercase search haystacks once per diff report instead of re-joining tokens on every keystroke!
  const indexedEntries = useMemo(
    () =>
      report.entries.map((entry) => ({
        entry,
        textLower: entry.tokens.map((tok) => tok.text).join("").toLowerCase(),
        elLower: entry.element_type.toLowerCase(),
      })),
    [report.entries]
  );

  const visibleEntries = useMemo(() => {
    const q = query.trim().toLowerCase();
    const out: typeof report.entries = [];
    for (const item of indexedEntries) {
      if (changesOnly && item.entry.kind === "equal") continue;
      if (q && !item.textLower.includes(q) && !item.elLower.includes(q)) continue;
      out.push(item.entry);
    }
    return out;
  }, [indexedEntries, changesOnly, query]);

  useEffect(() => {
    setRenderLimit(120);
  }, [changesOnly, query, report]);

  const renderedEntries = useMemo(
    () => visibleEntries.slice(0, renderLimit),
    [visibleEntries, renderLimit]
  );

  const totalChanged = report.added_blocks + report.deleted_blocks + report.modified_blocks;

  const indentFor = (el: string) => {
    switch (el) {
      case "Character":
        return 140;
      case "Dialogue":
        return 70;
      case "Parenthetical":
        return 100;
      case "Transition":
        return 260;
      default:
        return 12;
    }
  };

  return (
    <ModalDialog
      onClose={onClose}
      ariaLabel={t(language, "compareWithDraft")}
      style={{ width: 920, maxWidth: "94vw", maxHeight: "90vh", display: "flex", flexDirection: "column" }}
    >
        <div className="modal-header">
          <div>
            <h2 style={{ margin: 0 }}>
              {language === "it" ? "Diff Visivo tra Bozze (Track Changes)" : "Visual Script Diff (Track Changes)"}
            </h2>
            <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2 }}>
              {language === "it" ? "Confronto con bozza precedente:" : "Comparing against baseline:"}{" "}
              <strong style={{ color: "var(--text-main)" }}>{report.baseline_label}</strong>
            </div>
          </div>
          <button className="btn" onClick={onClose}>
            {t(language, "close")}
          </button>
        </div>

        <div className="modal-body" style={{ display: "flex", flexDirection: "column", gap: 10, overflow: "hidden" }}>
          {/* Summary KPI strip */}
          <div style={{ display: "flex", flexWrap: "wrap", gap: 8, alignItems: "center" }}>
            <span className="diff-pill diff-pill-add">
              +{report.added_blocks} {language === "it" ? "aggiunti" : "added"}
            </span>
            <span className="diff-pill diff-pill-del">
              &minus;{report.deleted_blocks} {language === "it" ? "eliminati" : "deleted"}
            </span>
            <span className="diff-pill diff-pill-mod">
              ~{report.modified_blocks} {language === "it" ? "modificati" : "modified"}
            </span>
            <span className="diff-pill diff-pill-eq">
              {report.unchanged_blocks} {language === "it" ? "invariati" : "unchanged"}
            </span>
            <span style={{ fontSize: 11, color: "var(--text-muted)", marginLeft: "auto" }}>
              {language === "it" ? "Parole:" : "Words:"}{" "}
              <strong style={{ color: "#2563eb" }}>+{report.words_added}</strong> /{" "}
              <strong style={{ color: "#dc2626" }}>&minus;{report.words_deleted}</strong>
            </span>
          </div>

          {/* Filter controls */}
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <button
              className={`btn ${changesOnly ? "active" : ""}`}
              onClick={() => setChangesOnly(true)}
            >
              {language === "it" ? `Solo differenze (${totalChanged})` : `Changes only (${totalChanged})`}
            </button>
            <button
              className={`btn ${!changesOnly ? "active" : ""}`}
              onClick={() => setChangesOnly(false)}
            >
              {language === "it"
                ? `Tutto il copione (${report.entries.length})`
                : `Full script (${report.entries.length})`}
            </button>
            <input
              className="search-input"
              style={{ flex: 1 }}
              placeholder={language === "it" ? "Filtra per testo o elemento..." : "Filter by text or element..."}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </div>

          {/* Track Changes scroll list (windowed progressive rendering for 3,000+ block scripts) */}
          <div
            className="diff-scroll-area"
            onScroll={(e) => {
              const el = e.currentTarget;
              if (
                renderLimit < visibleEntries.length &&
                el.scrollTop + el.clientHeight >= el.scrollHeight - 400
              ) {
                setRenderLimit((prev) => Math.min(visibleEntries.length, prev + 120));
              }
            }}
          >
            {visibleEntries.length === 0 ? (
              <div style={{ padding: 28, textAlign: "center", color: "var(--text-muted)", fontSize: 13 }}>
                {totalChanged === 0
                  ? language === "it"
                    ? "Nessuna differenza trovata: le due bozze sono identiche."
                    : "No differences found: both drafts are identical."
                  : language === "it"
                  ? "Nessun blocco corrisponde al filtro."
                  : "No diff entries match your filter."}
              </div>
            ) : (
              <>
                {renderedEntries.map((entry, idx) => {
                  const clickable = entry.current_block_index !== null;
                  return (
                    <div
                      key={idx}
                      className={`diff-row diff-row-${entry.kind} ${clickable ? "clickable" : ""}`}
                      style={{ contentVisibility: "auto", containIntrinsicSize: "0 44px" }}
                      role={clickable ? "button" : undefined}
                      tabIndex={clickable ? 0 : undefined}
                      onClick={() => {
                        if (entry.current_block_index !== null) {
                          onJumpToBlock(entry.current_block_index);
                          onClose();
                        }
                      }}
                      onKeyDown={(e) => {
                        if (clickable && (e.key === "Enter" || e.key === " ") && entry.current_block_index !== null) {
                          e.preventDefault();
                          onJumpToBlock(entry.current_block_index);
                          onClose();
                        }
                      }}
                      title={
                        clickable
                          ? language === "it"
                            ? "Clicca per saltare a questo blocco nell'editor"
                            : "Click to jump to this block in the editor"
                          : undefined
                      }
                    >
                      <div className="diff-row-meta">
                        <span className="diff-el-badge">{entry.element_type}</span>
                        {entry.current_block_index !== null && (
                          <span className="diff-block-num">#{entry.current_block_index + 1}</span>
                        )}
                      </div>
                      <div
                        className="diff-row-text"
                        style={{
                          paddingLeft: indentFor(entry.element_type),
                          fontWeight: entry.element_type === "Scene Heading" ? 700 : 400,
                        }}
                      >
                        {entry.tokens.map((tok, ti) => (
                          <span key={ti} className={`diff-tok diff-tok-${tok.kind}`}>
                            {tok.text}
                          </span>
                        ))}
                      </div>
                    </div>
                  );
                })}
                {renderedEntries.length < visibleEntries.length && (
                  <div style={{ textAlign: "center", padding: "10px 0" }}>
                    <button
                      className="btn"
                      style={{ fontSize: 11 }}
                      onClick={() =>
                        setRenderLimit((prev) => Math.min(visibleEntries.length, prev + 240))
                      }
                    >
                      {language === "it"
                        ? `Mostra altri blocchi (${renderedEntries.length}/${visibleEntries.length})`
                        : `Show more blocks (${renderedEntries.length}/${visibleEntries.length})`}
                    </button>
                  </div>
                )}
              </>
            )}
          </div>

          {/* Action footer */}
          <div
            style={{
              display: "flex",
              gap: 8,
              justifyContent: "flex-end",
              paddingTop: 8,
              borderTop: "1px solid var(--border)",
            }}
          >
            <button className="btn" onClick={() => onExportDiffPdf(changesOnly)}>
              {language === "it" ? "Esporta Diff PDF" : "Export Diff PDF"}
            </button>
            <button className="btn primary" onClick={onApplyAsRevisions}>
              {language === "it"
                ? "Applica come Revisioni (*) nel Copione"
                : "Apply as Revisions (*) in Script"}
            </button>
          </div>
        </div>
    </ModalDialog>
  );
};

