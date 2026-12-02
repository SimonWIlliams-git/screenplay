import React, { useMemo, useState } from "react";
import { DocumentModel, LayoutDocument, SceneLayoutSummary, paragraphPlainText } from "../types";

interface IndexCardsViewProps {
  doc: DocumentModel;
  layout: LayoutDocument;
  onOpenSceneInScript: (scene: SceneLayoutSummary) => void;
  onReorderScene: (fromOrd: number, toOrd: number) => void;
}

export const IndexCardsView: React.FC<IndexCardsViewProps> = ({
  doc,
  layout,
  onOpenSceneInScript,
  onReorderScene,
}) => {
  const [dragFrom, setDragFrom] = useState<number | null>(null);
  const [dragOver, setDragOver] = useState<number | null>(null);

  const cards = useMemo(() => {
    return layout.scenes.map((scene, ord) => {
      const nextBlockStart =
        ord + 1 < layout.scenes.length
          ? layout.scenes[ord + 1].block_index
          : doc.blocks.length;

      let summary = "";
      const cast = new Set<string>();
      for (let i = scene.block_index + 1; i < nextBlockStart; i++) {
        const blk = doc.blocks[i];
        if (!blk) continue;
        if (blk.kind === "DualDialogue") {
          for (const p of [...blk.data.left, ...blk.data.right]) {
            if (p.element_type === "Character") {
              const name = paragraphPlainText(p).split("(")[0].trim().toUpperCase();
              if (name) cast.add(name);
            }
          }
          continue;
        }
        const p = blk.data;
        if (p.element_type === "Action" && !summary) {
          summary = paragraphPlainText(p);
        } else if (p.element_type === "Character") {
          const name = paragraphPlainText(p).split("(")[0].trim().toUpperCase();
          if (name) cast.add(name);
        }
      }

      const isNight = scene.heading.toUpperCase().includes("NIGHT");
      const isExt = scene.heading.toUpperCase().startsWith("EXT.");
      const accent = isNight ? "#5c7cfa" : isExt ? "#4cc38a" : "#e8b94f";

      return {
        ord,
        scene,
        summary,
        cast: Array.from(cast).slice(0, 5),
        accent,
      };
    });
  }, [doc.blocks, layout.scenes]);

  return (
    <div className="index-cards-board">
      <div className="index-cards-header">
        <div>
          <strong>Index Cards / Story Outline</strong> &mdash; {cards.length} scenes &middot;{" "}
          {layout.total_pages} pages (~{layout.estimated_minutes.toFixed(1)} min)
        </div>
        <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
          Drag cards to reorder scenes &middot; Double-click a card to jump straight to that scene
        </span>
      </div>

      <div className="index-cards-grid">
        {cards.map((card) => (
          <div
            key={card.scene.paragraph_id}
            draggable
            onDragStart={() => setDragFrom(card.ord)}
            onDragOver={(e) => {
              e.preventDefault();
              setDragOver(card.ord);
            }}
            onDragLeave={() => setDragOver(null)}
            onDrop={(e) => {
              e.preventDefault();
              if (dragFrom !== null && dragFrom !== card.ord) {
                onReorderScene(dragFrom, card.ord);
              }
              setDragFrom(null);
              setDragOver(null);
            }}
            onDoubleClick={() => onOpenSceneInScript(card.scene)}
            className={`index-card ${dragOver === card.ord ? "drag-over" : ""}`}
            style={{ borderTopColor: card.accent }}
          >
            <div className="index-card-top">
              <span className="scene-num">SCENE #{card.scene.number}</span>
              <span>
                p. {card.scene.start_page} &middot; {card.scene.length_eighths}
              </span>
            </div>
            <div className="index-card-heading">{card.scene.heading}</div>
            <div className="index-card-summary">
              {card.summary || "(No action description yet)"}
            </div>
            {card.cast.length > 0 && (
              <div className="index-card-cast">
                {card.cast.map((c) => (
                  <span key={c} className="cast-chip">
                    {c}
                  </span>
                ))}
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  );
};
