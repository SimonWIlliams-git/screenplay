import React from "react";
import {
  BarChart3,
  BookOpen,
  CheckCircle2,
  ChevronDown,
  Columns2,
  Command,
  FileDown,
  FilePlus2,
  FileText,
  FolderOpen,
  GitCompare,
  History,
  LayoutGrid,
  Lock,
  Maximize2,
  Moon,
  PanelLeft,
  Printer,
  Redo2,
  Save,
  Search,
  SlidersHorizontal,
  Sparkles,
  StickyNote,
  Sun,
  Tag,
  Undo2,
  Unlock,
} from "lucide-react";
import { DocumentModel, UiLanguage, UiTheme } from "../types";
import { t } from "../i18n";

export type StudioMenuKey = "file" | "edit" | "format" | "production" | null;
export type StudioViewMode = "script" | "cards" | "beats";
export type StudioSplitMode = "none" | "script" | "beats" | "cards";

interface StudioHeaderProps {
  doc: DocumentModel;
  language: UiLanguage;
  uiTheme: UiTheme;
  dirty: boolean;
  showNavigator: boolean;
  openMenu: StudioMenuKey;
  viewMode: StudioViewMode;
  splitMode: StudioSplitMode;
  showFindBar: boolean;
  canUndo: boolean;
  canRedo: boolean;
  onToggleNavigator: () => void;
  onSetOpenMenu: React.Dispatch<React.SetStateAction<StudioMenuKey>>;
  onSetViewMode: (mode: StudioViewMode) => void;
  onCycleSplitMode: () => void;
  onSelectActiveRevisionSet: (setId: number) => void;
  onToggleFindBar: () => void;
  onOpenFindBar: () => void;
  onNew: () => void;
  onNewTab: () => void;
  onOpenFdx: () => void;
  onOpenInNewTab: () => void;
  onOpenBackups: () => void;
  onSave: (saveAs: boolean) => void;
  onExportPdf: () => void;
  onExportDocx: () => void;
  onExportFountain: () => void;
  onPrint: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onOpenSpellcheck: () => void;
  onOpenSmartType: () => void;
  onOpenTitlePage: () => void;
  onOpenFormatTemplates: () => void;
  onOpenPageLayout: () => void;
  onOpenElementSettings: () => void;
  onOpenHeaderFooter: () => void;
  onToggleRevisionMode: () => void;
  onOpenRevisionManager: () => void;
  onCompareDraft: () => void;
  onToggleLockPages: () => void;
  onLockScenes: () => void;
  onOpenBreakdown: () => void;
  onOpenReports: () => void;
  onExportBreakdown: (format: "csv" | "sex") => void;
  onOpenCalibration: () => void;
  onOpenCommandPalette: () => void;
  onToggleTheme: () => void;
  onEnterFocusMode: () => void;
  onToggleLanguage: () => void;
}

export const StudioHeader: React.FC<StudioHeaderProps> = React.memo(({
  doc,
  language,
  uiTheme,
  dirty,
  showNavigator,
  openMenu,
  viewMode,
  splitMode,
  showFindBar,
  canUndo,
  canRedo,
  onToggleNavigator,
  onSetOpenMenu,
  onSetViewMode,
  onCycleSplitMode,
  onSelectActiveRevisionSet,
  onToggleFindBar,
  onOpenFindBar,
  onNew,
  onNewTab,
  onOpenFdx,
  onOpenInNewTab,
  onOpenBackups,
  onSave,
  onExportPdf,
  onExportDocx,
  onExportFountain,
  onPrint,
  onUndo,
  onRedo,
  onOpenSpellcheck,
  onOpenSmartType,
  onOpenTitlePage,
  onOpenFormatTemplates,
  onOpenPageLayout,
  onOpenElementSettings,
  onOpenHeaderFooter,
  onToggleRevisionMode,
  onOpenRevisionManager,
  onCompareDraft,
  onToggleLockPages,
  onLockScenes,
  onOpenBreakdown,
  onOpenReports,
  onExportBreakdown,
  onOpenCalibration,
  onOpenCommandPalette,
  onToggleTheme,
  onEnterFocusMode,
  onToggleLanguage,
}) => {
  const runMenuAction = (fn: () => void) => {
    onSetOpenMenu(null);
    fn();
  };

  return (
    <header className="studio-header">
      {/* LEFT: Sidebar Toggle + Brand + 4 Clean Dropdown Menus */}
      <div className="header-left">
        <button
          className={`btn ${showNavigator ? "active" : ""}`}
          style={{ padding: "5px 6px" }}
          onClick={onToggleNavigator}
          title={
            language === "it"
              ? "Mostra / Nascondi Navigatore Scene & Outline"
              : "Toggle Scene & Outline Navigator"
          }
        >
          <PanelLeft size={15} />
        </button>

        <div className="brand">
          <svg
            width="22"
            height="22"
            viewBox="0 0 256 256"
            aria-hidden="true"
            style={{ flexShrink: 0, borderRadius: 5 }}
          >
            <defs>
              <linearGradient id="sp-bg" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0%" stopColor="#1B2232" />
                <stop offset="100%" stopColor="#0C1018" />
              </linearGradient>
              <linearGradient id="sp-gold" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0%" stopColor="#F7CF68" />
                <stop offset="100%" stopColor="#D49428" />
              </linearGradient>
            </defs>
            <rect x="8" y="8" width="240" height="240" rx="54" fill="url(#sp-bg)" stroke="url(#sp-gold)" strokeWidth="10" />
            <g transform="translate(56, 44) rotate(-8 72 18)">
              <rect x="0" y="0" width="144" height="30" rx="6" fill="url(#sp-gold)" />
              <polygon points="20,0 38,0 24,30 6,30" fill="#121722" />
              <polygon points="58,0 76,0 62,30 44,30" fill="#121722" />
              <polygon points="96,0 114,0 100,30 82,30" fill="#121722" />
            </g>
            <rect x="58" y="76" width="140" height="134" rx="12" fill="#F8FAFC" />
            <rect x="58" y="76" width="14" height="134" rx="4" fill="url(#sp-gold)" />
            <rect x="84" y="96" width="96" height="11" rx="4" fill="#161C28" />
            <rect x="84" y="119" width="96" height="7" rx="3" fill="#64748B" />
            <rect x="84" y="133" width="76" height="7" rx="3" fill="#64748B" />
            <rect x="110" y="152" width="44" height="9" rx="3.5" fill="#D49428" />
            <rect x="96" y="170" width="72" height="7" rx="3" fill="#334155" />
            <rect x="96" y="184" width="60" height="7" rx="3" fill="#334155" />
          </svg>
          <span>SCREENPLAY</span>
          <span className="brand-badge">STUDIO</span>
        </div>

        <nav className="menu-bar" onClick={(e) => e.stopPropagation()}>
          {/* FILE MENU */}
          <div className="menu-trigger-wrap">
            <button
              className={`menu-trigger ${openMenu === "file" ? "open" : ""}`}
              onClick={() => onSetOpenMenu((m) => (m === "file" ? null : "file"))}
            >
              File <ChevronDown size={12} />
            </button>
            {openMenu === "file" && (
              <div className="studio-dropdown">
                <button className="menu-item" onClick={() => runMenuAction(onNew)}>
                  <span className="menu-item-left">
                    <FilePlus2 size={14} />{" "}
                    {language === "it" ? "Nuovo da Template..." : "New from Template..."}
                  </span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onNewTab)}>
                  <span className="menu-item-left">
                    <FilePlus2 size={14} />{" "}
                    {language === "it" ? "Nuova Scheda Copione" : "New Script Tab"}
                  </span>
                  <span className="menu-shortcut">Ctrl+T</span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onOpenFdx)}>
                  <span className="menu-item-left">
                    <FolderOpen size={14} />{" "}
                    {language === "it"
                      ? "Apri (.fdx, .docx, .rtf, .pdf, .fountain)"
                      : "Open (.fdx, .docx, .rtf, .pdf, .fountain)"}
                  </span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onOpenInNewTab)}>
                  <span className="menu-item-left">
                    <FolderOpen size={14} />{" "}
                    {language === "it"
                      ? "Apri in Nuova Scheda..."
                      : "Open in New Tab..."}
                  </span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onOpenBackups)}>
                  <span className="menu-item-left">
                    <History size={14} /> {t(language, "backups")}
                  </span>
                </button>
                <div className="menu-sep" />
                <button className="menu-item" onClick={() => runMenuAction(() => onSave(false))}>
                  <span className="menu-item-left">
                    <Save size={14} /> {t(language, "save")}
                  </span>
                  <span className="menu-shortcut">Ctrl+S</span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(() => onSave(true))}>
                  <span className="menu-item-left">
                    <Save size={14} /> {t(language, "saveAs")}
                  </span>
                  <span className="menu-shortcut">Ctrl+Shift+S</span>
                </button>
                <div className="menu-sep" />
                <button className="menu-item" onClick={() => runMenuAction(onExportPdf)}>
                  <span className="menu-item-left">
                    <FileDown size={14} />{" "}
                    {language === "it"
                      ? "Esporta PDF / Sides / Revisioni..."
                      : "Export PDF / Sides / Revisions..."}
                  </span>
                  <span className="menu-shortcut">Ctrl+E</span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onExportDocx)}>
                  <span className="menu-item-left">
                    <FileDown size={14} />{" "}
                    {language === "it" ? "Esporta Word (.docx)" : "Export Word (.docx)"}
                  </span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onExportFountain)}>
                  <span className="menu-item-left">
                    <FileDown size={14} />{" "}
                    {language === "it" ? "Esporta .fountain" : "Export .fountain"}
                  </span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onPrint)}>
                  <span className="menu-item-left">
                    <Printer size={14} /> {t(language, "print")}
                  </span>
                  <span className="menu-shortcut">Ctrl+P</span>
                </button>
              </div>
            )}
          </div>

          {/* EDIT MENU */}
          <div className="menu-trigger-wrap">
            <button
              className={`menu-trigger ${openMenu === "edit" ? "open" : ""}`}
              onClick={() => onSetOpenMenu((m) => (m === "edit" ? null : "edit"))}
            >
              {language === "it" ? "Modifica" : "Edit"} <ChevronDown size={12} />
            </button>
            {openMenu === "edit" && (
              <div className="studio-dropdown">
                <button
                  className="menu-item"
                  disabled={!canUndo}
                  onClick={() => runMenuAction(onUndo)}
                >
                  <span className="menu-item-left">
                    <Undo2 size={14} /> {language === "it" ? "Annulla" : "Undo"}
                  </span>
                  <span className="menu-shortcut">Ctrl+Z</span>
                </button>
                <button
                  className="menu-item"
                  disabled={!canRedo}
                  onClick={() => runMenuAction(onRedo)}
                >
                  <span className="menu-item-left">
                    <Redo2 size={14} /> {language === "it" ? "Ripeti" : "Redo"}
                  </span>
                  <span className="menu-shortcut">Ctrl+Y</span>
                </button>
                <div className="menu-sep" />
                <button className="menu-item" onClick={() => runMenuAction(onOpenFindBar)}>
                  <span className="menu-item-left">
                    <Search size={14} />{" "}
                    {language === "it" ? "Trova e Sostituisci" : "Find & Replace"}
                  </span>
                  <span className="menu-shortcut">Ctrl+F</span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onOpenSpellcheck)}>
                  <span className="menu-item-left">
                    <CheckCircle2 size={14} />{" "}
                    {language === "it" ? "Ortografia & Dizionario" : "Spellcheck & Dictionary"}
                  </span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onOpenSmartType)}>
                  <span className="menu-item-left">
                    <BookOpen size={14} /> SmartType (Cast & Location)
                  </span>
                </button>
              </div>
            )}
          </div>

          {/* FORMAT MENU */}
          <div className="menu-trigger-wrap">
            <button
              className={`menu-trigger ${openMenu === "format" ? "open" : ""}`}
              onClick={() => onSetOpenMenu((m) => (m === "format" ? null : "format"))}
            >
              {language === "it" ? "Formato" : "Format"} <ChevronDown size={12} />
            </button>
            {openMenu === "format" && (
              <div className="studio-dropdown">
                <button className="menu-item" onClick={() => runMenuAction(onOpenTitlePage)}>
                  <span className="menu-item-left">
                    <FileText size={14} /> {t(language, "titlePage")}
                  </span>
                </button>
                <button
                  className="menu-item"
                  onClick={() => runMenuAction(onOpenFormatTemplates)}
                >
                  <span className="menu-item-left">
                    <Sparkles size={14} />{" "}
                    {language === "it"
                      ? "Cambia Modello / Formato (Film, TV 1h, Sitcom…)"
                      : "Switch Format Template (Feature, 1-Hr TV, Sitcom…)"}
                  </span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onOpenPageLayout)}>
                  <span className="menu-item-left">
                    <SlidersHorizontal size={14} /> {t(language, "pageLayout")} (US / A4)
                  </span>
                </button>
                <button
                  className="menu-item"
                  onClick={() => runMenuAction(onOpenElementSettings)}
                >
                  <span className="menu-item-left">
                    <SlidersHorizontal size={14} />{" "}
                    {language === "it"
                      ? "Elementi (Margini, Interlinea & Stili)"
                      : "Elements (Margins, Spacing & Styles)"}
                  </span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onOpenHeaderFooter)}>
                  <span className="menu-item-left">
                    <FileText size={14} />{" "}
                    {language === "it"
                      ? "Header & Footer Dinamici"
                      : "Dynamic Header & Footer"}
                  </span>
                </button>
              </div>
            )}
          </div>

          {/* PRODUCTION MENU */}
          <div className="menu-trigger-wrap">
            <button
              className={`menu-trigger ${openMenu === "production" ? "open" : ""}`}
              onClick={() => onSetOpenMenu((m) => (m === "production" ? null : "production"))}
            >
              {language === "it" ? "Produzione" : "Production"} <ChevronDown size={12} />
            </button>
            {openMenu === "production" && (
              <div className="studio-dropdown">
                <button className="menu-item" onClick={() => runMenuAction(onToggleRevisionMode)}>
                  <span className="menu-item-left">
                    <Sparkles size={14} />{" "}
                    {doc.revisions.active
                      ? language === "it"
                        ? "Disattiva Modalità Revisione"
                        : "Turn Revision Mode OFF"
                      : language === "it"
                      ? "Attiva Modalità Revisione"
                      : "Turn Revision Mode ON"}
                  </span>
                </button>
                <button
                  className="menu-item"
                  onClick={() => runMenuAction(onOpenRevisionManager)}
                >
                  <span className="menu-item-left">
                    <SlidersHorizontal size={14} />{" "}
                    {language === "it"
                      ? "Gestione Revision Set & Colori"
                      : "Revision Sets & Draft Colors"}
                  </span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onCompareDraft)}>
                  <span className="menu-item-left">
                    <GitCompare size={14} />{" "}
                    {language === "it"
                      ? "Confronta con Bozza (Diff Visivo)..."
                      : "Compare with Draft (Visual Diff)..."}
                  </span>
                </button>
                <div className="menu-sep" />
                <button className="menu-item" onClick={() => runMenuAction(onToggleLockPages)}>
                  <span className="menu-item-left">
                    {doc.locked_pages.pages_locked ? <Unlock size={14} /> : <Lock size={14} />}
                    {doc.locked_pages.pages_locked
                      ? language === "it"
                        ? "Sblocca Pagine"
                        : "Unlock Pages"
                      : language === "it"
                      ? "Blocca Pagine (Pagine A)"
                      : "Lock Pages (A-Pages)"}
                  </span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onLockScenes)}>
                  <span className="menu-item-left">
                    <Lock size={14} />{" "}
                    {language === "it"
                      ? "Numera & Blocca Scene (42A)"
                      : "Number & Lock Scenes (42A)"}
                  </span>
                </button>
                <div className="menu-sep" />
                <button className="menu-item" onClick={() => runMenuAction(onOpenBreakdown)}>
                  <span className="menu-item-left">
                    <Tag size={14} />{" "}
                    {language === "it"
                      ? "Spoglio di Produzione (Breakdown)"
                      : "Script Breakdown & Tagging"}
                  </span>
                </button>
                <button className="menu-item" onClick={() => runMenuAction(onOpenReports)}>
                  <span className="menu-item-left">
                    <BarChart3 size={14} /> {t(language, "reports")}
                  </span>
                </button>
                <button
                  className="menu-item"
                  onClick={() => runMenuAction(() => onExportBreakdown("csv"))}
                >
                  <span className="menu-item-left">
                    <FileDown size={14} /> Export Breakdown CSV (StudioBinder)
                  </span>
                </button>
                <button
                  className="menu-item"
                  onClick={() => runMenuAction(() => onExportBreakdown("sex"))}
                >
                  <span className="menu-item-left">
                    <FileDown size={14} /> Export Breakdown .sex (Movie Magic)
                  </span>
                </button>
                <div className="menu-sep" />
                <button className="menu-item" onClick={() => runMenuAction(onOpenCalibration)}>
                  <span className="menu-item-left">
                    <CheckCircle2 size={14} /> {t(language, "calibration")}
                  </span>
                </button>
              </div>
            )}
          </div>
        </nav>
      </div>

      {/* CENTER: Clean Segmented Workspace Switcher + Split View Pill */}
      <div className="header-center">
        <div className="view-pill-group">
          <button
            className={`view-pill ${viewMode === "script" ? "active" : ""}`}
            onClick={() => onSetViewMode("script")}
          >
            <FileText size={13} /> {t(language, "scriptView")}
          </button>
          <button
            className={`view-pill ${viewMode === "cards" ? "active" : ""}`}
            onClick={() => onSetViewMode("cards")}
          >
            <LayoutGrid size={13} /> {t(language, "cardsView")}
          </button>
          <button
            className={`view-pill ${viewMode === "beats" ? "active" : ""}`}
            onClick={() => onSetViewMode("beats")}
          >
            <StickyNote size={13} /> {t(language, "beatBoard")}
          </button>
        </div>

        <button
          className={`btn ${splitMode !== "none" ? "active" : ""}`}
          onClick={onCycleSplitMode}
          title={
            language === "it"
              ? "Vista divisa (Off → Script + Script → Script + Beat Board → Script + Schede)"
              : "Split View (Off → Script + Script → Script + Beat Board → Script + Cards)"
          }
        >
          <Columns2 size={14} />
          {splitMode === "none"
            ? "Split"
            : splitMode === "script"
            ? "Script"
            : splitMode === "beats"
            ? "Beats"
            : "Cards"}
        </button>
      </div>

      {/* RIGHT: Essential High-Frequency Actions + Dark/Light Mode */}
      <div className="header-right">
        {doc.revisions.active && (
          <select
            className="select-control"
            style={{ borderColor: "var(--danger)", fontSize: 11 }}
            value={doc.revisions.active_set_id}
            onChange={(e) => onSelectActiveRevisionSet(parseInt(e.target.value, 10))}
            title={language === "it" ? "Revisione attiva" : "Active Revision Set"}
          >
            {doc.revisions.sets.map((s) => (
              <option key={s.id} value={s.id}>
                * {s.name}
              </option>
            ))}
          </select>
        )}

        <button
          className={`btn ${showFindBar ? "active" : ""}`}
          onClick={onToggleFindBar}
          title={`${t(language, "find")} (Ctrl+F)`}
        >
          <Search size={14} />
        </button>

        <button
          className="btn"
          onClick={() => onSave(false)}
          title={`${t(language, "save")} (Ctrl+S)`}
        >
          <Save size={14} />
          <span>
            {t(language, "save")}
            {dirty ? " •" : ""}
          </span>
        </button>

        <button
          className="btn primary"
          onClick={onExportPdf}
          title={`${t(language, "exportPdf")} (Ctrl+E)`}
        >
          <FileDown size={14} /> PDF
        </button>

        <button
          className="btn"
          onClick={onOpenCommandPalette}
          title="Command Palette (Ctrl+K)"
        >
          <Command size={14} />
        </button>

        <button
          className="btn"
          onClick={onToggleTheme}
          title={
            uiTheme === "dark"
              ? language === "it"
                ? "Passa a Tema Chiaro (Light Mode)"
                : "Switch to Light Mode"
              : language === "it"
              ? "Passa a Tema Scuro (Dark Mode)"
              : "Switch to Dark Mode"
          }
        >
          {uiTheme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
        </button>

        <button
          className="btn"
          onClick={onEnterFocusMode}
          title={
            language === "it"
              ? "Modalità Focus senza distrazioni (F11)"
              : "Distraction-Free Focus Mode (F11)"
          }
        >
          <Maximize2 size={14} />
        </button>

        <button
          className="btn"
          onClick={onToggleLanguage}
          title="Switch UI Language (IT / EN)"
          style={{ fontWeight: 700, minWidth: 32, justifyContent: "center" }}
        >
          {language.toUpperCase()}
        </button>
      </div>
    </header>
  );
});
