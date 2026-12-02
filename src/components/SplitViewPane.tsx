import React, { Suspense, lazy, useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { X } from "lucide-react";
import {
  BeatBoardTemplate,
  BeatCard,
  BeatConnection,
  DocumentModel,
  LayoutDocument,
  SceneLayoutSummary,
  UiLanguage,
} from "../types";

const BeatBoardView = lazy(() =>
  import("./BeatBoardView").then((m) => ({ default: m.BeatBoardView }))
);
const IndexCardsView = lazy(() =>
  import("./IndexCardsView").then((m) => ({ default: m.IndexCardsView }))
);

interface SplitViewPaneProps {
  doc: DocumentModel;
  layout: LayoutDocument;
  language: UiLanguage;
  splitMode: "script" | "beats" | "cards";
  splitPageFilter: string;
  onChangeSplitPageFilter: (val: string) => void;
  onCycleSplitMode: () => void;
  onClose: () => void;
  onUpdateBeats: (beats: BeatCard[]) => void;
  onUpdateBeatConnections?: (connections: BeatConnection[]) => void;
  onUpdateBeatTemplate?: (template: BeatBoardTemplate) => void;
  onOpenSceneInScript: (scene: SceneLayoutSummary) => void;
  onReorderScene: (fromSceneIdx: number, toSceneIdx: number) => void;
  onJumpToBlock: (blockIndex: number) => void;
}

export const SplitViewPane: React.FC<SplitViewPaneProps> = React.memo(({
  doc,
  layout,
  language,
  splitMode,
  splitPageFilter,
  onChangeSplitPageFilter,
  onCycleSplitMode,
  onClose,
  onUpdateBeats,
  onUpdateBeatConnections,
  onUpdateBeatTemplate,
  onOpenSceneInScript,
  onReorderScene,
  onJumpToBlock,
}) => {
  const deferredLayout = useDeferredValue(layout);
  const scriptScrollRef = useRef<HTMLDivElement | null>(null);
  const [renderedPageCount, setRenderedPageCount] = useState(14);

  const filteredPages = useMemo(
    () =>
      splitPageFilter
        ? deferredLayout.pages.filter((pg) => pg.label === splitPageFilter)
        : deferredLayout.pages,
    [deferredLayout.pages, splitPageFilter]
  );

  useEffect(() => {
    setRenderedPageCount(14);
    if (scriptScrollRef.current) {
      scriptScrollRef.current.scrollTop = 0;
    }
  }, [splitPageFilter, splitMode]);

  const handleScriptScroll = useCallback(() => {
    const sc = scriptScrollRef.current;
    if (!sc) return;
    if (sc.scrollTop + sc.clientHeight >= sc.scrollHeight - 480) {
      setRenderedPageCount((prev) =>
        prev < filteredPages.length ? Math.min(filteredPages.length, prev + 12) : prev
      );
    }
  }, [filteredPages.length]);

  const visibleSplitPages = useMemo(
    () => (splitPageFilter ? filteredPages : filteredPages.slice(0, renderedPageCount)),
    [filteredPages, splitPageFilter, renderedPageCount]
  );
  return (
    <div className="split-secondary-pane">
      <div className="split-pane-header">
        <span>
          {splitMode === "script"
            ? language === "it"
              ? "Vista Divisa — Riferimento Copione"
              : "Split View — Script Reference"
            : splitMode === "beats"
            ? "Split View — Beat Board"
            : language === "it"
            ? "Split View — Schede Scena"
            : "Split View — Index Cards"}
        </span>
        <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
          {splitMode === "script" && (
            <select
              className="select-control"
              style={{ fontSize: 11, padding: "2px 6px", maxWidth: 160 }}
              value={splitPageFilter}
              onChange={(e) => onChangeSplitPageFilter(e.target.value)}
            >
              <option value="">
                {language === "it" ? "Tutte le pagine" : "All pages"} ({layout.total_pages})
              </option>
              {layout.pages.map((pg) => (
                <option key={`${pg.index}-${pg.label}`} value={pg.label}>
                  p. {pg.label}
                </option>
              ))}
            </select>
          )}
          <button
            className="btn"
            style={{ padding: "2px 6px", fontSize: 11 }}
            onClick={onCycleSplitMode}
          >
            ⇄
          </button>
          <button
            className="btn"
            style={{ padding: "2px 6px", fontSize: 11 }}
            onClick={onClose}
          >
            <X size={12} />
          </button>
        </div>
      </div>

      {splitMode === "beats" ? (
        <Suspense fallback={null}>
          <BeatBoardView
            doc={doc}
            layout={layout}
            language={language}
            onUpdateBeats={onUpdateBeats}
            onUpdateBeatConnections={onUpdateBeatConnections}
            onUpdateBeatTemplate={onUpdateBeatTemplate}
            onOpenSceneInScript={onOpenSceneInScript}
          />
        </Suspense>
      ) : splitMode === "cards" ? (
        <Suspense fallback={null}>
          <IndexCardsView
            doc={doc}
            layout={layout}
            onOpenSceneInScript={onOpenSceneInScript}
            onReorderScene={onReorderScene}
          />
        </Suspense>
      ) : (
        <div
          className="split-script-scroll"
          ref={scriptScrollRef}
          onScroll={handleScriptScroll}
        >
          {visibleSplitPages.map((pg) => (
              <div
                key={`split-${pg.index}-${pg.label}`}
                style={{
                  marginBottom: 14,
                  contentVisibility: "auto",
                  containIntrinsicSize: "0 460px",
                }}
              >
                <div
                  style={{
                    fontSize: 10,
                    color: "var(--accent)",
                    fontWeight: 700,
                    borderBottom: "1px solid var(--border)",
                    paddingBottom: 3,
                    marginBottom: 6,
                  }}
                >
                  PAGE {pg.label}
                </div>
                {pg.lines
                  .filter(
                    (ln) =>
                      ln.kind === "Content" ||
                      ln.kind === "DualDialogueLeft" ||
                      ln.kind === "DualDialogueRight"
                  )
                  .map((ln, idx) => (
                    <div
                      key={`sp-${pg.index}-${idx}`}
                      className="split-script-block"
                      style={{
                        fontWeight: ln.element_type === "SceneHeading" ? 700 : 400,
                        paddingLeft:
                          ln.element_type === "Character"
                            ? 60
                            : ln.element_type === "Dialogue"
                            ? 30
                            : ln.element_type === "Parenthetical"
                            ? 44
                            : 6,
                        color:
                          ln.element_type === "SceneHeading"
                            ? "var(--accent)"
                            : "var(--text-main)",
                      }}
                      onClick={() => onJumpToBlock(ln.block_index)}
                      title={
                        language === "it"
                          ? "Clicca per saltare a questa riga nell'editor principale"
                          : "Click to jump to this line in main editor"
                      }
                    >
                      {ln.text}
                    </div>
                  ))}
              </div>
            ))}
          {visibleSplitPages.length < filteredPages.length && (
            <div style={{ textAlign: "center", padding: "8px 0 14px" }}>
              <button
                className="btn"
                style={{ fontSize: 11 }}
                onClick={() =>
                  setRenderedPageCount((prev) => Math.min(filteredPages.length, prev + 24))
                }
              >
                {language === "it"
                  ? `Carica altre pagine (${visibleSplitPages.length}/${filteredPages.length})`
                  : `Load more pages (${visibleSplitPages.length}/${filteredPages.length})`}
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
});
