import React from "react";
import { Highlighter, MessageSquare, Mic, Tag } from "lucide-react";
import { UiLanguage } from "../types";
import { t } from "../i18n";

export type InspectorTabKey = "notes" | "tuner" | "highlight" | "breakdown" | null;

interface RightToolRailProps {
  language: UiLanguage;
  inspectorTab: InspectorTabKey;
  onToggleTab: (tab: Exclude<InspectorTabKey, null>) => void;
}

export const RightToolRail: React.FC<RightToolRailProps> = React.memo(({
  language,
  inspectorTab,
  onToggleTab,
}) => {
  return (
    <aside className="right-tool-rail">
      <button
        className={`rail-btn ${inspectorTab === "notes" ? "active" : ""}`}
        onClick={() => onToggleTab("notes")}
        title={t(language, "notes")}
      >
        <MessageSquare size={15} />
        <span>{t(language, "notes")}</span>
      </button>
      <button
        className={`rail-btn ${inspectorTab === "tuner" ? "active" : ""}`}
        onClick={() => onToggleTab("tuner")}
        title={language === "it" ? "Dialogue Tuner per personaggio" : "Dialogue Tuner"}
      >
        <Mic size={15} />
        <span>Tuner</span>
      </button>
      <button
        className={`rail-btn ${inspectorTab === "highlight" ? "active" : ""}`}
        onClick={() => onToggleTab("highlight")}
        title={t(language, "highlightTitle")}
      >
        <Highlighter size={15} />
        <span>Cast</span>
      </button>
      <button
        className={`rail-btn ${inspectorTab === "breakdown" ? "active" : ""}`}
        onClick={() => onToggleTab("breakdown")}
        title={language === "it" ? "Spoglio di Produzione (Breakdown)" : "Script Breakdown"}
      >
        <Tag size={15} />
        <span>{language === "it" ? "Tag" : "Tags"}</span>
      </button>
    </aside>
  );
});
