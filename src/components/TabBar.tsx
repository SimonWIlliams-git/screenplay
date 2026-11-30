import React from "react";
import { FileText, FolderPlus, Plus, X } from "lucide-react";
import { UiLanguage } from "../types";

export interface TabBarItem {
  id: string;
  label: string;
  filePath: string | null;
  pageCount: number;
  dirty: boolean;
}

interface TabBarProps {
  tabs: TabBarItem[];
  activeTabId: string;
  language: UiLanguage;
  onSelectTab: (id: string) => void;
  onCloseTab: (id: string) => void;
  onNewTab: () => void;
  onOpenInNewTab: () => void;
}

export const TabBar: React.FC<TabBarProps> = React.memo(
  ({
    tabs,
    activeTabId,
    language,
    onSelectTab,
    onCloseTab,
    onNewTab,
    onOpenInNewTab,
  }) => {
    return (
      <div className="studio-tab-bar" role="tablist">
        <div className="studio-tabs-scroll">
          {tabs.map((tab) => {
            const isActive = tab.id === activeTabId;
            return (
              <div
                key={tab.id}
                role="tab"
                aria-selected={isActive}
                className={`studio-tab ${isActive ? "active" : ""}`}
                title={tab.filePath || tab.label}
                onClick={() => onSelectTab(tab.id)}
                onMouseDown={(e) => {
                  if (e.button === 1) {
                    e.preventDefault();
                    onCloseTab(tab.id);
                  }
                }}
              >
                <FileText size={12} className="studio-tab-icon" />
                <span className="studio-tab-label">{tab.label}</span>
                {tab.dirty && (
                  <span
                    className="studio-tab-dirty"
                    title={language === "it" ? "Modifiche non salvate" : "Unsaved changes"}
                  >
                    ●
                  </span>
                )}
                <span className="studio-tab-pages">{tab.pageCount}p</span>
                {tabs.length > 1 && (
                  <button
                    className="studio-tab-close"
                    title={language === "it" ? "Chiudi scheda (Ctrl+W)" : "Close tab (Ctrl+W)"}
                    onClick={(e) => {
                      e.stopPropagation();
                      onCloseTab(tab.id);
                    }}
                  >
                    <X size={11} />
                  </button>
                )}
              </div>
            );
          })}
        </div>

        <div className="studio-tab-actions">
          <button
            className="studio-tab-action-btn"
            onClick={onNewTab}
            title={language === "it" ? "Nuova scheda copione (Ctrl+T)" : "New script tab (Ctrl+T)"}
          >
            <Plus size={13} />
          </button>
          <button
            className="studio-tab-action-btn"
            onClick={onOpenInNewTab}
            title={
              language === "it"
                ? "Apri un altro copione in una nuova scheda..."
                : "Open another screenplay in a new tab..."
            }
          >
            <FolderPlus size={13} />
          </button>
        </div>
      </div>
    );
  }
);
