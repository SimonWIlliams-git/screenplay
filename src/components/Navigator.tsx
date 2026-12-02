import React, { useEffect, useMemo, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  Ban,
  Bookmark as BookmarkIcon,
  ChevronDown,
  ChevronRight,
  FolderPlus,
  Plus,
  Trash2,
} from "lucide-react";
import {
  Bookmark,
  DocumentModel,
  OutlineGroup,
  SceneLayoutSummary,
  UiLanguage,
  blockIdAt,
  paragraphPlainText,
  resolveBlockIndex,
} from "../types";
import { t } from "../i18n";

interface NavigatorProps {
  doc: DocumentModel;
  scenes: SceneLayoutSummary[];
  language: UiLanguage;
  selectedBlockIndex: number;
  onSelectScene: (scene: SceneLayoutSummary) => void;
  onJumpToBlock: (blockIndex: number) => void;
  onReorderScene: (fromOrd: number, toOrd: number) => void;
  onToggleOmitScene: (blockIndex: number) => void;
  onSetSceneColor: (blockIndex: number, colorHex: string | null) => void;
  onUpdateOutlineGroups: (groups: OutlineGroup[]) => void;
  onUpdateBookmarks: (bookmarks: Bookmark[]) => void;
}

const OUTLINE_COLORS = ["#3B82F6", "#A855F7", "#10B981", "#F59E0B", "#EF4444", "#EC4899"];

const SCENE_COLOR_OPTIONS: { hex: string; labelIt: string; labelEn: string }[] = [
  { hex: "#3B82F6", labelIt: "Blu", labelEn: "Blue" },
  { hex: "#06B6D4", labelIt: "Ciano", labelEn: "Cyan" },
  { hex: "#10B981", labelIt: "Verde", labelEn: "Green" },
  { hex: "#F59E0B", labelIt: "Ambra", labelEn: "Amber" },
  { hex: "#F97316", labelIt: "Arancione", labelEn: "Orange" },
  { hex: "#EF4444", labelIt: "Rosso", labelEn: "Red" },
  { hex: "#EC4899", labelIt: "Rosa", labelEn: "Pink" },
  { hex: "#A855F7", labelIt: "Viola", labelEn: "Purple" },
];

export const Navigator: React.FC<NavigatorProps> = React.memo(({
  doc,
  scenes,
  language,
  selectedBlockIndex,
  onSelectScene,
  onJumpToBlock,
  onReorderScene,
  onToggleOmitScene,
  onSetSceneColor,
  onUpdateOutlineGroups,
  onUpdateBookmarks,
}) => {
  const [navTab, setNavTab] = useState<"scenes" | "outline" | "bookmarks">("scenes");
  const [query, setQuery] = useState("");
  const [dragFromOrd, setDragFromOrd] = useState<number | null>(null);
  const [dragOverOrd, setDragOverOrd] = useState<number | null>(null);
  const [newBookmarkLabel, setNewBookmarkLabel] = useState("");
  const [newGroupTitle, setNewGroupTitle] = useState("");
  const [newGroupKind, setNewGroupKind] = useState<"act" | "sequence">("act");
  const [newGroupColor, setNewGroupColor] = useState(OUTLINE_COLORS[0]);
  const [colorMenu, setColorMenu] = useState<{
    blockIndex: number;
    currentColor: string | null;
    left: number;
    top: number;
  } | null>(null);

  useEffect(() => {
    if (!colorMenu) return;
    const close = () => setColorMenu(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setColorMenu(null);
    };
    window.addEventListener("click", close);
    window.addEventListener("keydown", onKey);
    window.addEventListener("scroll", close, true);
    return () => {
      window.removeEventListener("click", close);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("scroll", close, true);
    };
  }, [colorMenu]);

  const outlineGroups = doc.outline_groups ?? [];
  const bookmarks = doc.bookmarks ?? [];

  const isFiltered = query.trim().length > 0;
  const queryLower = query.trim().toLowerCase();
  const filtered = useMemo(
    () =>
      scenes
        .map((scene, ord) => ({ scene, ord }))
        .filter(({ scene }) => {
          if (!queryLower) return true;
          return (
            scene.heading.toLowerCase().includes(queryLower) ||
            scene.number.toLowerCase().includes(queryLower) ||
            scene.start_page.toLowerCase().includes(queryLower)
          );
        }),
    [scenes, queryLower]
  );

  const sceneColorFor = (blockIndex: number): string | null => {
    const blk = doc.blocks[blockIndex];
    if (blk?.kind === "Paragraph") {
      return blk.data.scene_properties?.color ?? null;
    }
    return null;
  };

  // Build hierarchical Outline tree ONLY when the Outline tab is active!
  const outlineTree = useMemo(() => {
    if (navTab !== "outline") return [];
    const resolved = outlineGroups
      .map((g) => ({
        group: g,
        startIdx: resolveBlockIndex(doc, g.paragraph_id, g.start_block_index),
      }))
      .sort((a, b) => a.startIdx - b.startIdx);
    const items: {
      group: OutlineGroup | null;
      scenes: { scene: SceneLayoutSummary; ord: number }[];
    }[] = [];

    if (resolved.length === 0) {
      return [{ group: null, scenes: filtered }];
    }

    const beforeFirst = filtered.filter((s) => s.scene.block_index < resolved[0].startIdx);
    if (beforeFirst.length > 0) {
      items.push({ group: null, scenes: beforeFirst });
    }

    for (let i = 0; i < resolved.length; i++) {
      const { group: g, startIdx } = resolved[i];
      const nextStart = resolved[i + 1]?.startIdx ?? Number.MAX_SAFE_INTEGER;
      const members = filtered.filter(
        (s) => s.scene.block_index >= startIdx && s.scene.block_index < nextStart
      );
      items.push({ group: g, scenes: members });
    }
    return items;
  }, [navTab, doc, outlineGroups, filtered]);

  const handleAddOutlineGroup = () => {
    const title =
      newGroupTitle.trim() ||
      (newGroupKind === "act"
        ? `${language === "it" ? "ATTO" : "ACT"} ${outlineGroups.filter((g) => g.kind === "act").length + 1}`
        : `${language === "it" ? "Sequenza" : "Sequence"} ${
            outlineGroups.filter((g) => g.kind === "sequence").length + 1
          }`);
    // Anchor at the nearest scene start at or before selectedBlockIndex
    let anchor = selectedBlockIndex;
    const owningScene = [...scenes].reverse().find((s) => s.block_index <= selectedBlockIndex);
    if (owningScene) anchor = owningScene.block_index;

    const next: OutlineGroup = {
      id: crypto.randomUUID(),
      kind: newGroupKind,
      title,
      color: newGroupColor,
      start_block_index: anchor,
      paragraph_id: blockIdAt(doc, anchor),
      collapsed: false,
    };
    onUpdateOutlineGroups([...outlineGroups, next]);
    setNewGroupTitle("");
  };

  const handleAddBookmark = () => {
    const blk = doc.blocks[selectedBlockIndex];
    const fallback =
      blk?.kind === "Paragraph"
        ? paragraphPlainText(blk.data).slice(0, 32) || `Block #${selectedBlockIndex + 1}`
        : `Block #${selectedBlockIndex + 1}`;
    const bm: Bookmark = {
      id: crypto.randomUUID(),
      label: newBookmarkLabel.trim() || fallback,
      block_index: selectedBlockIndex,
      paragraph_id: blockIdAt(doc, selectedBlockIndex),
      color: "#E8B94F",
    };
    onUpdateBookmarks([...bookmarks, bm]);
    setNewBookmarkLabel("");
  };

  const renderSceneCard = (sc: SceneLayoutSummary, ord: number, compact = false) => {
    const isSelected = selectedBlockIndex === sc.block_index;
    const scColor = sceneColorFor(sc.block_index);
    return (
      <div
        key={sc.paragraph_id}
        draggable={!isFiltered && navTab === "scenes"}
        onDragStart={() => setDragFromOrd(ord)}
        onDragOver={(e) => {
          if (!isFiltered && navTab === "scenes") {
            e.preventDefault();
            setDragOverOrd(ord);
          }
        }}
        onDragLeave={() => setDragOverOrd(null)}
        onDrop={(e) => {
          e.preventDefault();
          if (dragFromOrd !== null && dragFromOrd !== ord) {
            onReorderScene(dragFromOrd, ord);
          }
          setDragFromOrd(null);
          setDragOverOrd(null);
        }}
        className={`scene-item ${isSelected ? "selected" : ""} ${
          dragOverOrd === ord ? "drag-over" : ""
        } ${sc.omitted ? "omitted" : ""}`}
        style={{
          borderLeft: scColor ? `3px solid ${scColor}` : undefined,
          paddingLeft: compact ? 10 : undefined,
        }}
        onClick={() => onSelectScene(sc)}
        title={`${sc.heading} (Page ${sc.start_page}, ${sc.length_eighths} pgs)`}
      >
        <div className="scene-item-top">
          <span className="scene-num">#{sc.number}</span>
          <span>
            p. {sc.start_page} &middot; {sc.length_eighths}
          </span>
        </div>
        <div className="scene-heading-text">{sc.heading || "(Untitled Scene Heading)"}</div>
        <div className="scene-item-actions" onClick={(e) => e.stopPropagation()}>
          {navTab === "scenes" && (
            <>
              <button
                className="mini-icon-btn"
                title="Move scene up"
                disabled={ord === 0}
                onClick={() => onReorderScene(ord, ord - 1)}
              >
                <ArrowUp size={11} />
              </button>
              <button
                className="mini-icon-btn"
                title="Move scene down"
                disabled={ord + 1 >= scenes.length}
                onClick={() => onReorderScene(ord, ord + 1)}
              >
                <ArrowDown size={11} />
              </button>
            </>
          )}
          <button
            className="mini-icon-btn"
            title={sc.omitted ? "Restore omitted scene" : "Mark scene OMITTED"}
            onClick={() => onToggleOmitScene(sc.block_index)}
          >
            <Ban size={11} />
          </button>
          <button
            className="mini-icon-btn"
            title={language === "it" ? "Scegli colore scena" : "Choose scene color"}
            onClick={(e) => {
              e.stopPropagation();
              if (colorMenu?.blockIndex === sc.block_index) {
                setColorMenu(null);
                return;
              }
              const rect = e.currentTarget.getBoundingClientRect();
              const menuHeight = 250;
              const top =
                rect.bottom + 6 + menuHeight > window.innerHeight
                  ? Math.max(8, rect.top - menuHeight - 6)
                  : rect.bottom + 6;
              const left = Math.max(8, Math.min(rect.left, window.innerWidth - 170));
              setColorMenu({
                blockIndex: sc.block_index,
                currentColor: scColor,
                left,
                top,
              });
            }}
          >
            <span
              style={{
                display: "inline-block",
                width: 8,
                height: 8,
                borderRadius: "50%",
                backgroundColor: scColor || "transparent",
                border: scColor ? `1px solid ${scColor}` : "1px solid var(--text-muted)",
              }}
            />
          </button>
        </div>
      </div>
    );
  };

  return (
    <aside className="navigator">
      <div className="navigator-header">
        <div className="navigator-title">
          <span>{t(language, "sceneNavigator")}</span>
          <span>
            {scenes.length} {t(language, "scenesCount")}
          </span>
        </div>
        <div style={{ display: "flex", gap: 4 }}>
          <button
            className={`btn ${navTab === "scenes" ? "active" : ""}`}
            style={{ flex: 1, padding: "3px 4px", fontSize: 11, justifyContent: "center" }}
            onClick={() => setNavTab("scenes")}
          >
            {language === "it" ? "Scene" : "Scenes"}
          </button>
          <button
            className={`btn ${navTab === "outline" ? "active" : ""}`}
            style={{ flex: 1, padding: "3px 4px", fontSize: 11, justifyContent: "center" }}
            onClick={() => setNavTab("outline")}
          >
            Outline
          </button>
          <button
            className={`btn ${navTab === "bookmarks" ? "active" : ""}`}
            style={{ flex: 1, padding: "3px 4px", fontSize: 11, justifyContent: "center" }}
            onClick={() => setNavTab("bookmarks")}
          >
            <BookmarkIcon size={11} /> {bookmarks.length}
          </button>
        </div>
        {navTab !== "bookmarks" && (
          <input
            className="search-input"
            type="text"
            placeholder={t(language, "filterScenes")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        )}
      </div>

      {navTab === "bookmarks" ? (
        <div className="scene-list">
          <div style={{ display: "flex", gap: 4, marginBottom: 8 }}>
            <input
              className="search-input"
              placeholder={language === "it" ? "Nome segnalibro..." : "Bookmark label..."}
              value={newBookmarkLabel}
              onChange={(e) => setNewBookmarkLabel(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleAddBookmark();
              }}
            />
            <button
              className="btn primary"
              style={{ padding: "4px 8px" }}
              onClick={handleAddBookmark}
              title={language === "it" ? "Aggiungi segnalibro qui" : "Add bookmark at current block"}
            >
              <Plus size={13} />
            </button>
          </div>
          {bookmarks.length === 0 ? (
            <div style={{ padding: 12, color: "var(--text-muted)", fontSize: 12 }}>
              {language === "it"
                ? "Nessun segnalibro. Clicca + o usa tasto destro su una riga per salvare un segnalibro."
                : "No bookmarks yet. Click + or right-click any line to bookmark it."}
            </div>
          ) : (
            bookmarks.map((bm) => {
              const liveIdx = resolveBlockIndex(doc, bm.paragraph_id, bm.block_index);
              return (
                <div
                  key={bm.id}
                  className={`scene-item ${selectedBlockIndex === liveIdx ? "selected" : ""}`}
                  style={{ borderLeft: `3px solid ${bm.color}` }}
                  onClick={() => onJumpToBlock(liveIdx)}
                >
                  <div className="scene-item-top">
                    <span style={{ color: bm.color, fontWeight: 700, display: "flex", alignItems: "center", gap: 4 }}>
                      <BookmarkIcon size={11} /> {bm.label}
                    </span>
                    <button
                      className="mini-icon-btn"
                      onClick={(e) => {
                        e.stopPropagation();
                        onUpdateBookmarks(bookmarks.filter((b) => b.id !== bm.id));
                      }}
                      title="Delete bookmark"
                    >
                      <Trash2 size={11} />
                    </button>
                  </div>
                  <div style={{ fontSize: 10, color: "var(--text-muted)" }}>
                    {language === "it" ? "Blocco" : "Block"} #{liveIdx + 1}
                  </div>
                </div>
              );
            })
          )}
        </div>
      ) : navTab === "outline" ? (
        <div className="scene-list">
          {/* Add Act / Sequence Folder Controls */}
          <div
            style={{
              padding: 8,
              borderRadius: 6,
              border: "1px solid var(--border)",
              background: "var(--bg-app)",
              marginBottom: 8,
              display: "flex",
              flexDirection: "column",
              gap: 6,
            }}
          >
            <div style={{ display: "flex", gap: 4 }}>
              <select
                className="select-control"
                style={{ fontSize: 11, padding: "2px 4px" }}
                value={newGroupKind}
                onChange={(e) => setNewGroupKind(e.target.value as "act" | "sequence")}
              >
                <option value="act">{language === "it" ? "Atto" : "Act"}</option>
                <option value="sequence">{language === "it" ? "Sequenza" : "Sequence"}</option>
              </select>
              <input
                className="search-input"
                style={{ fontSize: 11, padding: "3px 6px" }}
                placeholder={language === "it" ? "Titolo (es. ATTO I)" : "Title (e.g. ACT I)"}
                value={newGroupTitle}
                onChange={(e) => setNewGroupTitle(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") handleAddOutlineGroup();
                }}
              />
            </div>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
              <div style={{ display: "flex", gap: 4 }}>
                {OUTLINE_COLORS.map((col) => (
                  <button
                    key={col}
                    className="color-dot"
                    style={{
                      backgroundColor: col,
                      outline: newGroupColor === col ? "2px solid #fff" : "none",
                    }}
                    onClick={() => setNewGroupColor(col)}
                  />
                ))}
              </div>
              <button
                className="btn primary"
                style={{ fontSize: 11, padding: "2px 8px" }}
                onClick={handleAddOutlineGroup}
              >
                <FolderPlus size={12} /> {language === "it" ? "Crea qui" : "Add Here"}
              </button>
            </div>
          </div>

          {outlineTree.map((bucket, idx) => (
            <div key={bucket.group?.id ?? `unassigned-${idx}`} style={{ marginBottom: 6 }}>
              {bucket.group && (
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    padding: "5px 7px",
                    borderRadius: 6,
                    background: "var(--bg-panel-elev)",
                    borderLeft: `3px solid ${bucket.group.color}`,
                    marginLeft: bucket.group.kind === "sequence" ? 10 : 0,
                    marginBottom: 4,
                    cursor: "pointer",
                  }}
                  onClick={() =>
                    onUpdateOutlineGroups(
                      outlineGroups.map((og) =>
                        og.id === bucket.group!.id ? { ...og, collapsed: !og.collapsed } : og
                      )
                    )
                  }
                >
                  <span style={{ display: "flex", alignItems: "center", gap: 5, fontSize: 11, fontWeight: 700 }}>
                    {bucket.group.collapsed ? <ChevronRight size={12} /> : <ChevronDown size={12} />}
                    <span style={{ color: bucket.group.color, textTransform: "uppercase" }}>
                      {bucket.group.title}
                    </span>
                    <span style={{ color: "var(--text-muted)", fontWeight: 400 }}>
                      ({bucket.scenes.length})
                    </span>
                  </span>
                  <button
                    className="mini-icon-btn"
                    title="Delete folder"
                    onClick={(e) => {
                      e.stopPropagation();
                      onUpdateOutlineGroups(outlineGroups.filter((og) => og.id !== bucket.group!.id));
                    }}
                  >
                    <Trash2 size={11} />
                  </button>
                </div>
              )}
              {(!bucket.group || !bucket.group.collapsed) && (
                <div style={{ paddingLeft: bucket.group?.kind === "sequence" ? 14 : bucket.group ? 6 : 0 }}>
                  {bucket.scenes.map(({ scene, ord }) => renderSceneCard(scene, ord, true))}
                </div>
              )}
            </div>
          ))}
        </div>
      ) : (
        <div className="scene-list">
          {filtered.length === 0 ? (
            <div style={{ padding: 12, color: "var(--text-muted)", fontSize: 12 }}>
              {t(language, "noMatchingScenes")}
            </div>
          ) : (
            filtered.map(({ scene: sc, ord }) => renderSceneCard(sc, ord, false))
          )}
        </div>
      )}
      {colorMenu && (
        <div
          className="scene-color-dropdown"
          style={{ left: colorMenu.left, top: colorMenu.top }}
          onClick={(e) => e.stopPropagation()}
        >
          {SCENE_COLOR_OPTIONS.map((opt) => {
            const isActive = colorMenu.currentColor === opt.hex;
            return (
              <button
                key={opt.hex}
                className={`scene-color-option ${isActive ? "active" : ""}`}
                onClick={() => {
                  onSetSceneColor(colorMenu.blockIndex, opt.hex);
                  setColorMenu(null);
                }}
              >
                <span className="scene-color-swatch" style={{ backgroundColor: opt.hex }} />
                <span>{language === "it" ? opt.labelIt : opt.labelEn}</span>
              </button>
            );
          })}
          <div className="scene-color-divider" />
          <button
            className={`scene-color-option ${colorMenu.currentColor === null ? "active" : ""}`}
            onClick={() => {
              onSetSceneColor(colorMenu.blockIndex, null);
              setColorMenu(null);
            }}
          >
            <span
              className="scene-color-swatch"
              style={{ backgroundColor: "transparent", border: "1px dashed var(--text-muted)" }}
            />
            <span>{language === "it" ? "Nessun colore" : "No color"}</span>
          </button>
        </div>
      )}
    </aside>
  );
});
