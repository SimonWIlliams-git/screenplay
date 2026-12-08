import React, { useEffect, useMemo, useRef, useState } from "react";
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
import { ColorPickerDropdown, VIVID_COLOR_OPTIONS, sanitizeHexColor } from "./ColorPickerDropdown";

interface NavigatorProps {
  docRef: React.RefObject<DocumentModel | null>;
  blockCount: number;
  scenes: SceneLayoutSummary[];
  sceneColors: Record<number, string>;
  outlineGroups: OutlineGroup[];
  bookmarks: Bookmark[];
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

const DEFAULT_OUTLINE_COLOR = VIVID_COLOR_OPTIONS[7].hex; // Blue

export const Navigator: React.FC<NavigatorProps> = React.memo(({
  docRef,
  blockCount,
  scenes,
  sceneColors,
  outlineGroups,
  bookmarks,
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
  const navDragRef = useRef<{
    fromOrd: number;
    startX: number;
    startY: number;
    active: boolean;
  } | null>(null);
  const navDragOverRef = useRef<number | null>(null);
  const navDragCleanupRef = useRef<(() => void) | null>(null);
  const suppressClickRef = useRef(false);
  const onReorderSceneRef = useRef(onReorderScene);
  onReorderSceneRef.current = onReorderScene;

  useEffect(() => {
    return () => {
      navDragCleanupRef.current?.();
      navDragCleanupRef.current = null;
    };
  }, []);

  const startSceneDrag = (fromOrd: number, startX: number, startY: number) => {
    navDragCleanupRef.current?.();
    navDragRef.current = { fromOrd, startX, startY, active: false };
    let moveRaf = 0;
    let lastClientX = startX;
    let lastClientY = startY;
    const onPointerMove = (e: PointerEvent) => {
      const st = navDragRef.current;
      if (!st) return;
      if (!st.active) {
        if (Math.hypot(e.clientX - st.startX, e.clientY - st.startY) < 6) return;
        st.active = true;
        setDragFromOrd(st.fromOrd);
      }
      lastClientX = e.clientX;
      lastClientY = e.clientY;
      if (!moveRaf) {
        moveRaf = requestAnimationFrame(() => {
          moveRaf = 0;
          if (!navDragRef.current?.active) return;
          const hit = document.elementFromPoint(lastClientX, lastClientY);
          const row = hit?.closest<HTMLElement>("[data-nav-scene-ord]");
          const over = row ? parseInt(row.dataset.navSceneOrd || "", 10) : NaN;
          const nextOver = Number.isFinite(over) ? over : null;
          if (navDragOverRef.current !== nextOver) {
            navDragOverRef.current = nextOver;
            setDragOverOrd(nextOver);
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
      if (navDragCleanupRef.current === cleanup) navDragCleanupRef.current = null;
    };
    const endDrag = () => {
      const st = navDragRef.current;
      navDragRef.current = null;
      const target = navDragOverRef.current;
      navDragOverRef.current = null;
      setDragFromOrd(null);
      setDragOverOrd(null);
      cleanup();
      if (st?.active) {
        suppressClickRef.current = true;
        window.setTimeout(() => {
          suppressClickRef.current = false;
        }, 0);
        if (target !== null && target !== st.fromOrd) {
          onReorderSceneRef.current(st.fromOrd, target);
        }
      }
    };
    navDragCleanupRef.current = cleanup;
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", endDrag);
    window.addEventListener("pointercancel", endDrag);
  };
  const [newBookmarkLabel, setNewBookmarkLabel] = useState("");
  const [newGroupTitle, setNewGroupTitle] = useState("");
  const [newGroupKind, setNewGroupKind] = useState<"act" | "sequence">("act");
  const [newGroupColor, setNewGroupColor] = useState(DEFAULT_OUTLINE_COLOR);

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

  const sceneColorFor = (blockIndex: number): string | null => sceneColors[blockIndex] ?? null;

  // Build hierarchical Outline tree ONLY when the Outline tab is active!
  const outlineTree = useMemo(() => {
    if (navTab !== "outline") return [];
    const curDoc = docRef.current;
    const resolved = outlineGroups
      .map((g) => ({
        group: g,
        startIdx: curDoc
          ? resolveBlockIndex(curDoc, g.paragraph_id, g.start_block_index)
          : g.start_block_index,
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
  }, [navTab, docRef, blockCount, outlineGroups, filtered]);

  const handleAddOutlineGroup = () => {
    const curDoc = docRef.current;
    if (!curDoc) return;
    const title =
      newGroupTitle.trim() ||
      (newGroupKind === "act"
        ? `${language === "it" ? "ATTO" : "ACT"} ${outlineGroups.filter((g) => g.kind === "act").length + 1}`
        : `${language === "it" ? "Sequenza" : "Sequence"} ${
            outlineGroups.filter((g) => g.kind === "sequence").length + 1
          }`);
    // Anchor at the nearest scene start at or before selectedBlockIndex
    let anchor = selectedBlockIndex;
    for (let i = scenes.length - 1; i >= 0; i--) {
      if (scenes[i].block_index <= selectedBlockIndex) {
        anchor = scenes[i].block_index;
        break;
      }
    }

    const next: OutlineGroup = {
      id: crypto.randomUUID(),
      kind: newGroupKind,
      title,
      color: newGroupColor,
      start_block_index: anchor,
      paragraph_id: blockIdAt(curDoc, anchor),
      collapsed: false,
    };
    onUpdateOutlineGroups([...outlineGroups, next]);
    setNewGroupTitle("");
  };

  const handleAddBookmark = () => {
    const curDoc = docRef.current;
    if (!curDoc) return;
    const blk = curDoc.blocks[selectedBlockIndex];
    const fallback =
      blk?.kind === "Paragraph"
        ? paragraphPlainText(blk.data).slice(0, 32) || `Block #${selectedBlockIndex + 1}`
        : `Block #${selectedBlockIndex + 1}`;
    const bm: Bookmark = {
      id: crypto.randomUUID(),
      label: newBookmarkLabel.trim() || fallback,
      block_index: selectedBlockIndex,
      paragraph_id: blockIdAt(curDoc, selectedBlockIndex),
      color: "#71717A",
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
        data-nav-scene-ord={!isFiltered && navTab === "scenes" ? ord : undefined}
        role="button"
        tabIndex={0}
        onPointerDown={(e) => {
          if (e.button !== 0 || isFiltered || navTab !== "scenes") return;
          if ((e.target as HTMLElement | null)?.closest(".scene-item-actions")) return;
          startSceneDrag(ord, e.clientX, e.clientY);
        }}
        className={`scene-item ${isSelected ? "selected" : ""} ${
          dragOverOrd === ord && dragFromOrd !== ord ? "drag-over" : ""
        } ${sc.omitted ? "omitted" : ""}`}
        style={{
          borderLeftWidth: scColor ? 3 : undefined,
          borderLeftStyle: scColor ? "solid" : undefined,
          borderLeftColor: sanitizeHexColor(scColor) ?? undefined,
          paddingLeft: compact ? 10 : undefined,
          opacity: dragFromOrd === ord ? 0.55 : undefined,
        }}
        onClick={() => {
          if (suppressClickRef.current) return;
          onSelectScene(sc);
        }}
        onKeyDown={(e) => {
          if ((e.target as HTMLElement).closest(".scene-item-actions, button, input, select")) return;
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            onSelectScene(sc);
          }
        }}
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
                title={t(language, "moveSceneUp")}
                aria-label={t(language, "moveSceneUp")}
                disabled={ord === 0}
                onClick={() => onReorderScene(ord, ord - 1)}
              >
                <ArrowUp size={11} />
              </button>
              <button
                className="mini-icon-btn"
                title={t(language, "moveSceneDown")}
                aria-label={t(language, "moveSceneDown")}
                disabled={ord + 1 >= scenes.length}
                onClick={() => onReorderScene(ord, ord + 1)}
              >
                <ArrowDown size={11} />
              </button>
            </>
          )}
          <button
            className="mini-icon-btn"
            title={sc.omitted ? t(language, "restoreOmittedScene") : t(language, "markSceneOmitted")}
            aria-label={sc.omitted ? t(language, "restoreOmittedScene") : t(language, "markSceneOmitted")}
            onClick={() => onToggleOmitScene(sc.block_index)}
          >
            <Ban size={11} />
          </button>
          <ColorPickerDropdown
            value={scColor}
            options={VIVID_COLOR_OPTIONS}
            language={language}
            allowClear
            compact
            align="left"
            title={language === "it" ? "Scegli colore scena" : "Choose scene color"}
            onChange={(hex) => onSetSceneColor(sc.block_index, hex)}
          />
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
              title={t(language, "addBookmarkHere")}
              aria-label={t(language, "addBookmarkHere")}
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
              const curDoc = docRef.current;
              const liveIdx = curDoc
                ? resolveBlockIndex(curDoc, bm.paragraph_id, bm.block_index)
                : bm.block_index;
              const safeBmColor = sanitizeHexColor(bm.color, "#71717A")!;
              return (
                <div
                  key={bm.id}
                  role="button"
                  tabIndex={0}
                  className={`scene-item ${selectedBlockIndex === liveIdx ? "selected" : ""}`}
                  style={{ borderLeftWidth: 3, borderLeftStyle: "solid", borderLeftColor: safeBmColor }}
                  onClick={() => onJumpToBlock(liveIdx)}
                  onKeyDown={(e) => {
                    if ((e.target as HTMLElement).closest("button")) return;
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onJumpToBlock(liveIdx);
                    }
                  }}
                >
                  <div className="scene-item-top">
                    <span style={{ color: safeBmColor, fontWeight: 700, display: "flex", alignItems: "center", gap: 4 }}>
                      <BookmarkIcon size={11} /> {bm.label}
                    </span>
                    <button
                      className="mini-icon-btn"
                      onClick={(e) => {
                        e.stopPropagation();
                        onUpdateBookmarks(bookmarks.filter((b) => b.id !== bm.id));
                      }}
                      title={t(language, "deleteBookmark")}
                      aria-label={t(language, "deleteBookmark")}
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
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6 }}>
              <ColorPickerDropdown
                value={newGroupColor}
                options={VIVID_COLOR_OPTIONS}
                language={language}
                align="left"
                onChange={(hex) => {
                  if (hex) setNewGroupColor(hex);
                }}
              />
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
                  role="button"
                  tabIndex={0}
                  aria-expanded={!bucket.group.collapsed}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    padding: "5px 7px",
                    borderRadius: 6,
                    background: "var(--bg-panel-elev)",
                    borderLeftWidth: 3,
                    borderLeftStyle: "solid",
                    borderLeftColor: sanitizeHexColor(bucket.group.color, "#3B82F6")!,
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
                  onKeyDown={(e) => {
                    if ((e.target as HTMLElement).closest("button")) return;
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onUpdateOutlineGroups(
                        outlineGroups.map((og) =>
                          og.id === bucket.group!.id ? { ...og, collapsed: !og.collapsed } : og
                        )
                      );
                    }
                  }}
                >
                  <span style={{ display: "flex", alignItems: "center", gap: 5, fontSize: 11, fontWeight: 700 }}>
                    {bucket.group.collapsed ? <ChevronRight size={12} /> : <ChevronDown size={12} />}
                    <span style={{ color: sanitizeHexColor(bucket.group.color, "#3B82F6")!, textTransform: "uppercase" }}>
                      {bucket.group.title}
                    </span>
                    <span style={{ color: "var(--text-muted)", fontWeight: 400 }}>
                      ({bucket.scenes.length})
                    </span>
                  </span>
                  <button
                    className="mini-icon-btn"
                    title={t(language, "deleteFolder")}
                    aria-label={t(language, "deleteFolder")}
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
    </aside>
  );
});
