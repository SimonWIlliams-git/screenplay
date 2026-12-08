import React, { useEffect, useMemo, useRef, useState } from "react";
import { DocumentModel, LayoutDocument, SceneLayoutSummary, paragraphPlainText } from "../types";

interface IndexCardsViewProps {
  doc: DocumentModel;
  layout: LayoutDocument;
  onOpenSceneInScript: (scene: SceneLayoutSummary) => void;
  onReorderScene: (fromOrd: number, toOrd: number) => void;
}

export const IndexCardsView: React.FC<IndexCardsViewProps> = React.memo(({
  doc,
  layout,
  onOpenSceneInScript,
  onReorderScene,
}) => {
  const [dragFrom, setDragFrom] = useState<number | null>(null);
  const [dragOver, setDragOver] = useState<number | null>(null);
  const dragStateRef = useRef<{
    fromOrd: number;
    startX: number;
    startY: number;
    active: boolean;
  } | null>(null);
  const dragOverRef = useRef<number | null>(null);
  const dragCleanupRef = useRef<(() => void) | null>(null);
  const onReorderRef = useRef(onReorderScene);
  onReorderRef.current = onReorderScene;

  useEffect(() => {
    return () => {
      dragCleanupRef.current?.();
      dragCleanupRef.current = null;
    };
  }, []);

  const startCardDrag = (fromOrd: number, startX: number, startY: number) => {
    dragCleanupRef.current?.();
    dragStateRef.current = { fromOrd, startX, startY, active: false };
    let moveRaf = 0;
    let lastClientX = startX;
    let lastClientY = startY;
    const onPointerMove = (e: PointerEvent) => {
      const st = dragStateRef.current;
      if (!st) return;
      if (!st.active) {
        if (Math.hypot(e.clientX - st.startX, e.clientY - st.startY) < 6) return;
        st.active = true;
        setDragFrom(st.fromOrd);
      }
      lastClientX = e.clientX;
      lastClientY = e.clientY;
      if (!moveRaf) {
        moveRaf = requestAnimationFrame(() => {
          moveRaf = 0;
          if (!dragStateRef.current?.active) return;
          const hit = document.elementFromPoint(lastClientX, lastClientY);
          const cardEl = hit?.closest<HTMLElement>("[data-index-card-ord]");
          const overOrd = cardEl ? parseInt(cardEl.dataset.indexCardOrd || "", 10) : NaN;
          const nextOver = Number.isFinite(overOrd) ? overOrd : null;
          if (dragOverRef.current !== nextOver) {
            dragOverRef.current = nextOver;
            setDragOver(nextOver);
          }
        });
      }
    };
    const cleanup = () => {
      if (moveRaf) {
        cancelAnimationFrame(moveRaf);
        moveRaf = 0;
      }
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", endDrag);
      window.removeEventListener("pointercancel", endDrag);
      if (dragCleanupRef.current === cleanup) dragCleanupRef.current = null;
    };
    const endDrag = () => {
      const st = dragStateRef.current;
      dragStateRef.current = null;
      const targetOrd = dragOverRef.current;
      dragOverRef.current = null;
      setDragFrom(null);
      setDragOver(null);
      cleanup();
      if (st?.active && targetOrd !== null && targetOrd !== st.fromOrd) {
        onReorderRef.current(st.fromOrd, targetOrd);
      }
    };
    dragCleanupRef.current = cleanup;
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", endDrag);
    window.addEventListener("pointercancel", endDrag);
  };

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

      const sceneBlk = doc.blocks[scene.block_index];
      const sceneColor =
        sceneBlk?.kind === "Paragraph" ? sceneBlk.data.scene_properties?.color ?? null : null;
      const accent = sceneColor || "var(--border)";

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
            data-index-card-ord={card.ord}
            role="button"
            tabIndex={0}
            aria-label={`${card.scene.heading || "Scene"} #${card.scene.number}`}
            onPointerDown={(e) => {
              if (e.button !== 0) return;
              startCardDrag(card.ord, e.clientX, e.clientY);
            }}
            onDoubleClick={() => onOpenSceneInScript(card.scene)}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                onOpenSceneInScript(card.scene);
              }
            }}
            className={`index-card ${dragOver === card.ord && dragFrom !== card.ord ? "drag-over" : ""}`}
            style={{
              borderTopColor: card.accent,
              opacity: dragFrom === card.ord ? 0.55 : 1,
              userSelect: "none",
            }}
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
});
