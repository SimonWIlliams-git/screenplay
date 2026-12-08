import React from "react";
import {
  Clock,
  FilePlus2,
  Film,
  FolderOpen,
  History,
  Sparkles,
  Upload,
  X,
} from "lucide-react";
import type { CustomFormatPreset, UiLanguage } from "../types";
import { ModalDialog } from "./modals/ModalDialog";

interface WelcomeCopy {
  subtitle: string;
  newScreenplay: string;
  openImport: string;
  closeTitle: string;
  dropActive: string;
  dropIdle: string;
  recentTitle: string;
  autoBackups: string;
  emptyRecent: string;
  browseFiles: string;
  templatesTitle: string;
  defaultTag: string;
  presetTag: string;
  templates: Record<string, { name: string; meta: string }>;
}

const WELCOME_COPY: Record<UiLanguage, WelcomeCopy> = {
  en: {
    subtitle: "Cinema screenwriting studio · 100% local & deterministic",
    newScreenplay: "New Screenplay",
    openImport: "Open / Import…",
    closeTitle: "Close Welcome Hub (Esc)",
    dropActive: "Drop now to open or import your screenplay!",
    dropIdle:
      "Drag & drop any script (.fdx, .fdr, .fadein, .osf, .highland, .fountain, .pdf, .docx, .rtf) anywhere to open immediately",
    recentTitle: "Recent Screenplays",
    autoBackups: "Auto-Backups",
    emptyRecent:
      "No recent screenplays yet. Pick a template on the right or open an existing file.",
    browseFiles: "Browse files…",
    templatesTitle: "Templates & Your Presets",
    defaultTag: "★ Default",
    presetTag: "Preset",
    templates: {
      feature: {
        name: "Feature Film (US Letter)",
        meta: "54 lines/pg · Hollywood standard",
      },
      feature_a4: {
        name: "European Cinema (A4)",
        meta: "ISO A4 · 210 × 297 mm",
      },
      tv_drama_1hr: {
        name: "1-Hour TV Drama",
        meta: "Teaser + Acts · Bold sluglines",
      },
      sitcom: {
        name: "Multi-Cam Sitcom",
        meta: "Double-spaced dialogue · ALL-CAPS action",
      },
      stageplay: {
        name: "Stageplay",
        meta: "Dramatists Guild · Centered cast",
      },
      comic: {
        name: "Comic / Graphic Novel",
        meta: "Page / Panel / SFX layout",
      },
    },
  },
  it: {
    subtitle: "Studio di sceneggiatura cinematografica · 100% locale e deterministico",
    newScreenplay: "Nuovo Copione",
    openImport: "Apri / Importa…",
    closeTitle: "Chiudi Welcome Hub (Esc)",
    dropActive: "Rilascia ora per aprire o importare il copione!",
    dropIdle:
      "Trascina qui qualsiasi file (.fdx, .fdr, .fadein, .osf, .highland, .fountain, .pdf, .docx, .rtf) per aprirlo subito",
    recentTitle: "Copioni Recenti",
    autoBackups: "Backup automatici",
    emptyRecent:
      "Nessun copione aperto di recente. Inizia da un modello qui a destra oppure apri un file esistente.",
    browseFiles: "Sfoglia file sul computer…",
    templatesTitle: "Modelli & I tuoi Preset",
    defaultTag: "★ Predefinito",
    presetTag: "Preset",
    templates: {
      feature: {
        name: "Lungometraggio (US Letter)",
        meta: "54 righe/pag · Standard Hollywood",
      },
      feature_a4: {
        name: "Cinema Europeo (A4)",
        meta: "ISO A4 · 210 × 297 mm",
      },
      tv_drama_1hr: {
        name: "Serie TV 1-Hour Drama",
        meta: "Teaser + Atti · Intestazioni grassetto",
      },
      sitcom: {
        name: "Sitcom Multi-Cam",
        meta: "Dialogo interlinea 2× · Azione maiuscola",
      },
      stageplay: {
        name: "Teatro / Stageplay",
        meta: "Standard teatrale · Personaggi centrati",
      },
      comic: {
        name: "Fumetto / Graphic Novel",
        meta: "Struttura Pagina / Vignetta / SFX",
      },
    },
  },
  es: {
    subtitle: "Estudio de guion cinematográfico · 100% local y determinista",
    newScreenplay: "Nuevo Guion",
    openImport: "Abrir / Importar…",
    closeTitle: "Cerrar Welcome Hub (Esc)",
    dropActive: "¡Suelta ahora para abrir o importar tu guion!",
    dropIdle:
      "Arrastra cualquier archivo (.fdx, .fdr, .fadein, .osf, .highland, .fountain, .pdf, .docx, .rtf) aquí para abrirlo al instante",
    recentTitle: "Guiones Recientes",
    autoBackups: "Copias automáticas",
    emptyRecent:
      "Aún no hay guiones recientes. Elige una plantilla a la derecha o abre un archivo existente.",
    browseFiles: "Explorar archivos…",
    templatesTitle: "Plantillas y tus Preajustes",
    defaultTag: "★ Predeterminado",
    presetTag: "Preajuste",
    templates: {
      feature: {
        name: "Largometraje (US Letter)",
        meta: "54 líneas/pág · Estándar Hollywood",
      },
      feature_a4: {
        name: "Cine Europeo (A4)",
        meta: "ISO A4 · 210 × 297 mm",
      },
      tv_drama_1hr: {
        name: "Serie TV Drama (1 h)",
        meta: "Teaser + Actos · Encabezados en negrita",
      },
      sitcom: {
        name: "Sitcom Multicámara",
        meta: "Diálogo a doble espacio · Acción en mayúsculas",
      },
      stageplay: {
        name: "Teatro / Obra",
        meta: "Formato teatral · Personajes centrados",
      },
      comic: {
        name: "Cómic / Novela Gráfica",
        meta: "Formato Página / Viñeta / SFX",
      },
    },
  },
  fr: {
    subtitle: "Studio d'écriture de scénario · 100% local et déterministe",
    newScreenplay: "Nouveau Scénario",
    openImport: "Ouvrir / Importer…",
    closeTitle: "Fermer le Welcome Hub (Échap)",
    dropActive: "Déposez maintenant pour ouvrir ou importer votre scénario !",
    dropIdle:
      "Glissez-déposez un fichier (.fdx, .fdr, .fadein, .osf, .highland, .fountain, .pdf, .docx, .rtf) n'importe où pour l'ouvrir",
    recentTitle: "Scénarios Récents",
    autoBackups: "Sauvegardes auto",
    emptyRecent:
      "Aucun scénario récent. Choisissez un modèle à droite ou ouvrez un fichier existant.",
    browseFiles: "Parcourir les fichiers…",
    templatesTitle: "Modèles et vos Préréglages",
    defaultTag: "★ Par défaut",
    presetTag: "Préréglage",
    templates: {
      feature: {
        name: "Long-métrage (US Letter)",
        meta: "54 lignes/page · Standard Hollywood",
      },
      feature_a4: {
        name: "Cinéma Européen (A4)",
        meta: "ISO A4 · 210 × 297 mm",
      },
      tv_drama_1hr: {
        name: "Série TV Drama (1 h)",
        meta: "Teaser + Actes · Titres en gras",
      },
      sitcom: {
        name: "Sitcom Multi-Caméras",
        meta: "Dialogue double interligne · Action en majuscules",
      },
      stageplay: {
        name: "Théâtre / Pièce",
        meta: "Format théâtral · Personnages centrés",
      },
      comic: {
        name: "Bande dessinée / Comics",
        meta: "Mise en page Page / Case / SFX",
      },
    },
  },
  de: {
    subtitle: "Drehbuch-Studio für Kino & TV · 100% lokal & deterministisch",
    newScreenplay: "Neues Drehbuch",
    openImport: "Öffnen / Importieren…",
    closeTitle: "Welcome Hub schließen (Esc)",
    dropActive: "Jetzt loslassen zum Öffnen oder Importieren!",
    dropIdle:
      "Beliebige Datei (.fdx, .fdr, .fadein, .osf, .highland, .fountain, .pdf, .docx, .rtf) hierher ziehen zum sofortigen Öffnen",
    recentTitle: "Zuletzt geöffnet",
    autoBackups: "Auto-Backups",
    emptyRecent:
      "Noch keine zuletzt geöffneten Drehbücher. Wähle rechts eine Vorlage oder öffne eine Datei.",
    browseFiles: "Dateien durchsuchen…",
    templatesTitle: "Vorlagen & Eigene Presets",
    defaultTag: "★ Standard",
    presetTag: "Preset",
    templates: {
      feature: {
        name: "Spielfilm (US Letter)",
        meta: "54 Zeilen/Seite · Hollywood-Standard",
      },
      feature_a4: {
        name: "Europäisches Kino (A4)",
        meta: "ISO A4 · 210 × 297 mm",
      },
      tv_drama_1hr: {
        name: "1-Stunden-TV-Drama",
        meta: "Teaser + Akte · Fette Szenenköpfe",
      },
      sitcom: {
        name: "Multi-Cam-Sitcom",
        meta: "Doppelter Dialogabstand · Großbuchstaben-Aktion",
      },
      stageplay: {
        name: "Theaterstück",
        meta: "Bühnenformat · Zentrierte Figuren",
      },
      comic: {
        name: "Comic / Graphic Novel",
        meta: "Seite / Panel / SFX-Layout",
      },
    },
  },
  pt: {
    subtitle: "Estúdio de roteiro cinematográfico · 100% local e determinístico",
    newScreenplay: "Novo Roteiro",
    openImport: "Abrir / Importar…",
    closeTitle: "Fechar Welcome Hub (Esc)",
    dropActive: "Solte agora para abrir ou importar seu roteiro!",
    dropIdle:
      "Arraste qualquer arquivo (.fdx, .fdr, .fadein, .osf, .highland, .fountain, .pdf, .docx, .rtf) para abrir imediatamente",
    recentTitle: "Roteiros Recentes",
    autoBackups: "Backups automáticos",
    emptyRecent:
      "Nenhum roteiro recente ainda. Escolha um modelo à direita ou abra um arquivo existente.",
    browseFiles: "Procurar arquivos…",
    templatesTitle: "Modelos e suas Predefinições",
    defaultTag: "★ Padrão",
    presetTag: "Predefinição",
    templates: {
      feature: {
        name: "Longa-metragem (US Letter)",
        meta: "54 linhas/pág · Padrão Hollywood",
      },
      feature_a4: {
        name: "Cinema Europeu (A4)",
        meta: "ISO A4 · 210 × 297 mm",
      },
      tv_drama_1hr: {
        name: "Série TV Drama (1 h)",
        meta: "Teaser + Atos · Cabeçalhos em negrito",
      },
      sitcom: {
        name: "Sitcom Multicâmera",
        meta: "Diálogo com espaço duplo · Ação em maiúsculas",
      },
      stageplay: {
        name: "Teatro / Peça",
        meta: "Formato teatral · Personagens centralizados",
      },
      comic: {
        name: "Quadrinhos / Graphic Novel",
        meta: "Layout Página / Quadro / SFX",
      },
    },
  },
};

const BUILTIN_TEMPLATE_IDS = [
  "feature",
  "feature_a4",
  "tv_drama_1hr",
  "sitcom",
  "stageplay",
  "comic",
] as const;

function splitFilePath(fullPath: string): { name: string; dir: string; ext: string } {
  const normalized = fullPath.replace(/\\/g, "/");
  const idx = normalized.lastIndexOf("/");
  const name = idx >= 0 ? normalized.slice(idx + 1) : normalized;
  const dir = idx > 0 ? normalized.slice(0, idx) : "";
  const dot = name.lastIndexOf(".");
  const ext = dot >= 0 ? name.slice(dot + 1).toUpperCase() : "FILE";
  return { name, dir, ext };
}

export const WelcomeHub: React.FC<{
  language: UiLanguage;
  recentFiles: string[];
  customPresets: CustomFormatPreset[];
  defaultTemplateId: string;
  isDragOver: boolean;
  onContinueToEditor: () => void;
  onNewDefault: () => void;
  onNewFromTemplate: (templateId: string) => void;
  onOpenFilePicker: () => void;
  onOpenRecentPath: (path: string) => void;
  onOpenBackups: () => void;
}> = ({
  language,
  recentFiles,
  customPresets,
  defaultTemplateId,
  isDragOver,
  onContinueToEditor,
  onNewDefault,
  onNewFromTemplate,
  onOpenFilePicker,
  onOpenRecentPath,
  onOpenBackups,
}) => {
  const copy = WELCOME_COPY[language] ?? WELCOME_COPY.en;

  return (
    <ModalDialog
      onClose={onContinueToEditor}
      ariaLabel="Screenplay Studio Welcome Hub"
      backdropClassName="welcome-hub-backdrop"
      dialogClassName="welcome-hub-card"
    >
        <div className="welcome-hub-header">
          <div className="welcome-hub-brand">
            <div className="welcome-hub-logo">
              <Film size={22} />
            </div>
            <div>
              <h1 className="welcome-hub-title">Screenplay Studio</h1>
              <p className="welcome-hub-subtitle">{copy.subtitle}</p>
            </div>
          </div>
          <div className="welcome-hub-actions">
            <button className="btn primary" onClick={onNewDefault}>
              <FilePlus2 size={15} />
              {copy.newScreenplay}
            </button>
            <button className="btn" onClick={onOpenFilePicker}>
              <FolderOpen size={15} />
              {copy.openImport}
            </button>
            <button
              className="btn"
              onClick={onContinueToEditor}
              title={copy.closeTitle}
              aria-label={copy.closeTitle}
            >
              <X size={15} />
            </button>
          </div>
        </div>

        <div className={`welcome-drop-banner ${isDragOver ? "active" : ""}`}>
          <Upload size={16} />
          <span>{isDragOver ? copy.dropActive : copy.dropIdle}</span>
        </div>

        <div className="welcome-hub-grid">
          {/* LEFT COLUMN: RECENT FILES */}
          <section className="welcome-hub-section">
            <div className="welcome-section-head">
              <span className="welcome-section-title">
                <Clock size={14} />
                {copy.recentTitle}
              </span>
              <button className="btn" style={{ fontSize: 11, padding: "2px 8px" }} onClick={onOpenBackups}>
                <History size={12} />
                {copy.autoBackups}
              </button>
            </div>

            {recentFiles.length === 0 ? (
              <div className="welcome-empty-recent">
                <p>{copy.emptyRecent}</p>
                <button className="btn" onClick={onOpenFilePicker}>
                  <FolderOpen size={14} />
                  {copy.browseFiles}
                </button>
              </div>
            ) : (
              <div className="welcome-recent-list">
                {recentFiles.slice(0, 8).map((fullPath) => {
                  const info = splitFilePath(fullPath);
                  return (
                    <button
                      key={fullPath}
                      className="welcome-recent-item"
                      onClick={() => onOpenRecentPath(fullPath)}
                      title={fullPath}
                    >
                      <span className="welcome-ext-badge">{info.ext}</span>
                      <span className="welcome-recent-meta">
                        <span className="welcome-recent-name">{info.name}</span>
                        <span className="welcome-recent-dir">{info.dir}</span>
                      </span>
                    </button>
                  );
                })}
              </div>
            )}
          </section>

          {/* RIGHT COLUMN: CUSTOM PRESETS & TEMPLATES */}
          <section className="welcome-hub-section">
            <div className="welcome-section-head">
              <span className="welcome-section-title">
                <Sparkles size={14} />
                {copy.templatesTitle}
              </span>
            </div>

            <div className="welcome-template-grid">
              {customPresets.map((preset) => {
                const isDef = defaultTemplateId === preset.id;
                return (
                  <button
                    key={preset.id}
                    className={`welcome-template-card ${isDef ? "is-default" : ""}`}
                    onClick={() => onNewFromTemplate(preset.id)}
                  >
                    <div className="welcome-template-top">
                      <span className="welcome-template-name">{preset.name}</span>
                      <span className="welcome-template-tag">
                        {isDef ? copy.defaultTag : copy.presetTag}
                      </span>
                    </div>
                    <span className="welcome-template-meta">
                      {preset.page_layout.preset === "A4" ? "ISO A4" : "US Letter"} ·{" "}
                      {preset.page_layout.line_spacing_mode}
                    </span>
                  </button>
                );
              })}

              {BUILTIN_TEMPLATE_IDS.map((tplId) => {
                const isDef = defaultTemplateId === tplId;
                const tpl = copy.templates[tplId];
                return (
                  <button
                    key={tplId}
                    className={`welcome-template-card ${isDef ? "is-default" : ""}`}
                    onClick={() => onNewFromTemplate(tplId)}
                  >
                    <div className="welcome-template-top">
                      <span className="welcome-template-name">{tpl.name}</span>
                      {isDef && (
                        <span className="welcome-template-tag">{copy.defaultTag}</span>
                      )}
                    </div>
                    <span className="welcome-template-meta">{tpl.meta}</span>
                  </button>
                );
              })}
            </div>
          </section>
        </div>
    </ModalDialog>
  );
};
