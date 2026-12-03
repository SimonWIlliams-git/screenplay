import React from "react";
import { AlignCenter, Lock, ZoomIn, ZoomOut } from "lucide-react";
import { PaperSizePreset, UiLanguage } from "../types";
import { PaperTheme } from "./PageEditor";
import { t } from "../i18n";

interface StatusBarProps {
  pagesLocked: boolean;
  paperPreset: PaperSizePreset;
  totalPages: number;
  estimatedMinutes: number;
  language: UiLanguage;
  statusMessage: string;
  lastBackupLabel: string;
  currentWords: number;
  sessionDelta: number;
  filePath: string | null;
  typewriterMode: boolean;
  paperTheme: PaperTheme;
  zoom: number;
  onToggleTypewriter: () => void;
  onCyclePaperTheme: () => void;
  onZoomOut: () => void;
  onZoomIn: () => void;
}

export const StatusBar: React.FC<StatusBarProps> = React.memo(({
  pagesLocked,
  paperPreset,
  totalPages,
  estimatedMinutes,
  language,
  statusMessage,
  lastBackupLabel,
  currentWords,
  sessionDelta,
  filePath,
  typewriterMode,
  paperTheme,
  zoom,
  onToggleTypewriter,
  onCyclePaperTheme,
  onZoomOut,
  onZoomIn,
}) => {
  return (
    <footer className="statusbar">
      <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
        <span>
          {statusMessage}
          {lastBackupLabel ? ` · ${lastBackupLabel}` : ""}
        </span>
        {pagesLocked && (
          <span style={{ color: "var(--accent)", fontWeight: 700 }}>
            <Lock size={10} style={{ verticalAlign: "middle" }} />{" "}
            {language === "it" ? "Pagine Bloccate" : "Pages Locked"}
          </span>
        )}
      </div>
      <div className="status-pills">
        <span className="status-pill">
          <strong>{paperPreset === "UsLetter" ? "US Letter" : "A4"}</strong>
        </span>
        <span className="status-pill">
          <strong>{totalPages}</strong> {t(language, "pagesLabel")} (~
          {estimatedMinutes.toFixed(0)} min)
        </span>
        <span className="status-pill">
          <strong>{currentWords}</strong> {t(language, "wordsLabel")}
          {sessionDelta !== 0 && (
            <span style={{ color: sessionDelta > 0 ? "var(--success)" : "var(--text-muted)" }}>
              ({sessionDelta > 0 ? `+${sessionDelta}` : sessionDelta} {t(language, "todayLabel")})
            </span>
          )}
        </span>
        {filePath && (
          <span className="status-pill" title={filePath}>
            <strong>{filePath.split(/[\\/]/).pop()}</strong>
          </span>
        )}

        <button
          className={`btn ${typewriterMode ? "active" : ""}`}
          style={{ padding: "2px 6px", fontSize: 11 }}
          onClick={onToggleTypewriter}
          title={t(language, "typewriter")}
        >
          <AlignCenter size={12} />
        </button>
        <button
          className="btn"
          style={{ padding: "2px 7px", fontSize: 11 }}
          onClick={onCyclePaperTheme}
          title={
            language === "it"
              ? "Cambia colore foglio: Carta Bianca / Avorio / Notte"
              : "Cycle paper surface: White / Warm / Night"
          }
        >
          {paperTheme === "white"
            ? language === "it"
              ? "Carta: Bianca"
              : "Paper: White"
            : paperTheme === "warm"
            ? language === "it"
              ? "Carta: Avorio"
              : "Paper: Warm"
            : language === "it"
            ? "Carta: Notte"
            : "Paper: Night"}
        </button>
        <div style={{ display: "inline-flex", alignItems: "center", gap: 2 }}>
          <button
            className="btn"
            style={{ padding: "2px 5px" }}
            onClick={onZoomOut}
            title="Zoom Out"
          >
            <ZoomOut size={12} />
          </button>
          <span
            style={{ fontSize: 11, minWidth: 34, textAlign: "center", color: "var(--text-main)" }}
          >
            {Math.round(zoom * 100)}%
          </span>
          <button
            className="btn"
            style={{ padding: "2px 5px" }}
            onClick={onZoomIn}
            title="Zoom In"
          >
            <ZoomIn size={12} />
          </button>
        </div>
      </div>
    </footer>
  );
});
