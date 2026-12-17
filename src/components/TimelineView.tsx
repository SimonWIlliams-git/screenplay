import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Clock,
  ExternalLink,
  FileText,
  Film,
  Layers,
  Maximize2,
  MessageSquare,
  Moon,
  Search,
  Sparkles,
  Sun,
  Users,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { t } from "../i18n";
import {
  DocumentModel,
  LayoutDocument,
  SceneLayoutSummary,
  UiLanguage,
} from "../types";
import {
  ColorPickerDropdown,
  VIVID_COLOR_OPTIONS,
  sanitizeHexColor,
} from "./ColorPickerDropdown";
import {
  SceneSettingKind,
  SceneTimeKind,
  TimelineSceneItem,
  buildTimelineModel,
  formatEighths,
  formatMinutesLabel,
} from "../timelineUtils";

interface TimelineViewProps {
  doc: DocumentModel;
  layout: LayoutDocument;
  language: UiLanguage;
  selectedBlockIndex: number;
  onOpenSceneInScript: (scene: SceneLayoutSummary) => void;
  onReorderScene: (fromOrd: number, toOrd: number) => void;
  onSetSceneColor?: (blockIndex: number, colorHex: string | null) => void;
  onJumpToBlock?: (blockIndex: number) => void;
}

const MIN_PX_PER_PAGE = 20;
const MAX_PX_PER_PAGE = 140;
const DEFAULT_PX_PER_PAGE = 52;
const TRACK_LABEL_WIDTH = 156;

export const TimelineView: React.FC<TimelineViewProps> = React.memo(({
  doc,
  layout,
  language,
  selectedBlockIndex,
  onOpenSceneInScript,
  onReorderScene,
  onSetSceneColor,
  onJumpToBlock,
}) => {
  const model = useMemo(() => buildTimelineModel(doc, layout), [doc, layout]);

  const [pxPerPage, setPxPerPage] = useState<number>(DEFAULT_PX_PER_PAGE);
  const [rulerUnit, setRulerUnit] = useState<"pages" | "minutes">("pages");
  const [showActGuides, setShowActGuides] = useState<boolean>(true);
  const [showAllCharacters, setShowAllCharacters] = useState<boolean>(false);
  const [settingFilter, setSettingFilter] = useState<"ALL" | SceneSettingKind>("ALL");
  const [timeFilter, setTimeFilter] = useState<"ALL" | SceneTimeKind>("ALL");
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [focusedCharacter, setFocusedCharacter] = useState<string | null>(null);
  const [selectedSceneOrd, setSelectedSceneOrd] = useState<number | null>(null);

  // Drag-to-reorder scene clips (rAF-coalesced window pointer listeners)
  const [dragFromOrd, setDragFromOrd] = useState<number | null>(null);
  const [dragOverOrd, setDragOverOrd] = useState<number | null>(null);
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

  const scrollAreaRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    return () => {
      dragCleanupRef.current?.();
      dragCleanupRef.current = null;
    };
  }, []);

  // Keep focused character valid if renamed/removed
  useEffect(() => {
    if (focusedCharacter && !model.characters.some((c) => c.name === focusedCharacter)) {
      setFocusedCharacter(null);
    }
  }, [focusedCharacter, model.characters]);

  // Identify current playhead scene from selectedBlockIndex in editor
  const activeEditorScene = useMemo<TimelineSceneItem | null>(() => {
    let found: TimelineSceneItem | null = null;
    for (const item of model.scenes) {
      if (item.scene.block_index <= selectedBlockIndex) {
        found = item;
      } else {
        break;
      }
    }
    return found ?? model.scenes[0] ?? null;
  }, [model.scenes, selectedBlockIndex]);

  const selectedScene = useMemo<TimelineSceneItem | null>(() => {
    if (selectedSceneOrd !== null) {
      const exact = model.scenes.find((s) => s.ord === selectedSceneOrd);
      if (exact) return exact;
    }
    return activeEditorScene;
  }, [model.scenes, selectedSceneOrd, activeEditorScene]);

  const normalizedQuery = searchQuery.trim().toLowerCase();

  const matchesSceneFilter = useCallback(
    (item: TimelineSceneItem): boolean => {
      if (settingFilter !== "ALL" && item.setting !== settingFilter) return false;
      if (timeFilter !== "ALL" && item.timeOfDay !== timeFilter) return false;
      if (focusedCharacter && !item.cast.includes(focusedCharacter)) return false;
      if (normalizedQuery) {
        const hay = `${item.scene.number} ${item.scene.heading} ${item.synopsis} ${item.cast.join(" ")}`.toLowerCase();
        if (!hay.includes(normalizedQuery)) return false;
      }
      return true;
    },
    [settingFilter, timeFilter, focusedCharacter, normalizedQuery]
  );

  const hasActiveFilter =
    settingFilter !== "ALL" ||
    timeFilter !== "ALL" ||
    focusedCharacter !== null ||
    normalizedQuery.length > 0;

  const matchingSceneCount = useMemo(() => {
    if (!hasActiveFilter) return model.scenes.length;
    let count = 0;
    for (const s of model.scenes) {
      if (matchesSceneFilter(s)) count += 1;
    }
    return count;
  }, [hasActiveFilter, model.scenes, matchesSceneFilter]);

  const fitToViewport = useCallback(() => {
    const el = scrollAreaRef.current;
    if (!el) return;
    const avail = Math.max(320, el.clientWidth - TRACK_LABEL_WIDTH - 48);
    const ideal = Math.floor(avail / Math.max(1, model.totalSpanPages));
    setPxPerPage(Math.max(MIN_PX_PER_PAGE, Math.min(MAX_PX_PER_PAGE, ideal)));
  }, [model.totalSpanPages]);

  const handleTrackWheel = useCallback((e: React.WheelEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      const delta = e.deltaY < 0 ? 8 : -8;
      setPxPerPage((prev) => Math.max(MIN_PX_PER_PAGE, Math.min(MAX_PX_PER_PAGE, prev + delta)));
    }
  }, []);

  const startClipDrag = (fromOrd: number, startX: number, startY: number) => {
    dragCleanupRef.current?.();
    dragStateRef.current = { fromOrd, startX, startY, active: false };
    let moveRaf = 0;
    let lastX = startX;
    let lastY = startY;

    const onPointerMove = (e: PointerEvent) => {
      const st = dragStateRef.current;
      if (!st) return;
      if (!st.active) {
        if (Math.hypot(e.clientX - st.startX, e.clientY - st.startY) < 6) return;
        st.active = true;
        setDragFromOrd(st.fromOrd);
      }
      lastX = e.clientX;
      lastY = e.clientY;
      if (!moveRaf) {
        moveRaf = requestAnimationFrame(() => {
          moveRaf = 0;
          if (!dragStateRef.current?.active) return;
          const hit = document.elementFromPoint(lastX, lastY);
          const clipEl = hit?.closest<HTMLElement>("[data-timeline-scene-ord]");
          const overOrd = clipEl ? Number.parseInt(clipEl.dataset.timelineSceneOrd || "", 10) : NaN;
          const nextOver = Number.isFinite(overOrd) ? overOrd : null;
          if (dragOverRef.current !== nextOver) {
            dragOverRef.current = nextOver;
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
      if (dragCleanupRef.current === cleanup) dragCleanupRef.current = null;
    };

    const endDrag = () => {
      const st = dragStateRef.current;
      dragStateRef.current = null;
      const targetOrd = dragOverRef.current;
      dragOverRef.current = null;
      setDragFromOrd(null);
      setDragOverOrd(null);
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

  const timelineWidthPx = Math.max(640, Math.ceil(model.totalSpanPages * pxPerPage) + 64);

  // Adaptive ruler tick interval based on zoom level
  const tickStep = useMemo(() => {
    if (pxPerPage >= 72) return 1;
    if (pxPerPage >= 34) return 2;
    return 5;
  }, [pxPerPage]);

  const rulerTicks = useMemo(() => {
    const ticks: number[] = [];
    const maxTick = Math.ceil(model.totalSpanPages);
    for (let p = 0; p <= maxTick; p += tickStep) {
      ticks.push(p);
    }
    return ticks;
  }, [model.totalSpanPages, tickStep]);

  const beatMarkers = useMemo(() => {
    const out: { beat: DocumentModel["beats"][number]; sceneItem: TimelineSceneItem; xPx: number }[] = [];
    for (const item of model.scenes) {
      if (item.linkedBeats.length === 0) continue;
      const baseX = item.startPagePos * pxPerPage;
      item.linkedBeats.forEach((beat, idx) => {
        out.push({
          beat,
          sceneItem: item,
          xPx: baseX + idx * 14,
        });
      });
    }
    return out;
  }, [model.scenes, pxPerPage]);

  const visibleCharacters = useMemo(() => {
    if (showAllCharacters) return model.characters;
    return model.characters.slice(0, 6);
  }, [model.characters, showAllCharacters]);

  const sceneByOrd = useMemo(() => {
    const map = new Map<number, TimelineSceneItem>();
    for (const s of model.scenes) map.set(s.ord, s);
    return map;
  }, [model.scenes]);

  const playheadX = activeEditorScene ? activeEditorScene.startPagePos * pxPerPage : 0;

  return (
    <div className="timeline-workspace">
      {/* TOP CONTROL BAR */}
      <div className="timeline-toolbar">
        <div className="timeline-toolbar-left">
          <div className="timeline-title-row">
            <Film size={15} />
            <strong>{t(language, "timelineTitle")}</strong>
            <span className="timeline-meta-pill">
              {model.stats.sceneCount} {t(language, "timelineScenes")}
            </span>
            <span className="timeline-meta-pill">
              {model.stats.totalPages} {t(language, "timelinePages")} · ~{Math.round(model.stats.estimatedMinutes)} {t(language, "timelineMin")}
            </span>
            <span className="timeline-meta-pill">
              {t(language, "timelineAvgScene")}: {model.stats.avgScenePages.toFixed(1)}p
            </span>
            <span
              className="timeline-meta-pill"
              title={`${t(language, "timelineDialogue")} ${model.stats.dialoguePercent}% / ${t(language, "timelineAction")} ${model.stats.actionPercent}%`}
            >
              {t(language, "timelineDialogueShort")} {model.stats.dialoguePercent}% · {t(language, "timelineActionShort")} {model.stats.actionPercent}%
            </span>
          </div>
        </div>

        <div className="timeline-toolbar-right">
          {/* Search input */}
          <div className="timeline-search-box">
            <Search size={12} />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder={t(language, "timelineSearchPlaceholder")}
              aria-label={t(language, "timelineSearchPlaceholder")}
            />
            {searchQuery && (
              <button
                type="button"
                className="timeline-icon-clear"
                onClick={() => setSearchQuery("")}
                aria-label={t(language, "close")}
              >
                <X size={11} />
              </button>
            )}
          </div>

          {/* INT/EXT & DAY/NIGHT compact filter chips */}
          <div className="timeline-filter-group">
            {(["ALL", "INT", "EXT"] as const).map((kind) => (
              <button
                key={kind}
                type="button"
                className={`timeline-chip ${settingFilter === kind ? "active" : ""}`}
                onClick={() => setSettingFilter(kind)}
              >
                {kind === "ALL" ? t(language, "timelineAll") : kind}
              </button>
            ))}
          </div>

          <div className="timeline-filter-group">
            <button
              type="button"
              className={`timeline-chip ${timeFilter === "DAY" ? "active" : ""}`}
              onClick={() => setTimeFilter((v) => (v === "DAY" ? "ALL" : "DAY"))}
              title={t(language, "timelineDay")}
            >
              <Sun size={11} /> {t(language, "timelineDay")}
            </button>
            <button
              type="button"
              className={`timeline-chip ${timeFilter === "NIGHT" ? "active" : ""}`}
              onClick={() => setTimeFilter((v) => (v === "NIGHT" ? "ALL" : "NIGHT"))}
              title={t(language, "timelineNight")}
            >
              <Moon size={11} /> {t(language, "timelineNight")}
            </button>
          </div>

          {/* 3-Act Guides toggle */}
          <button
            type="button"
            className={`timeline-chip ${showActGuides ? "active" : ""}`}
            onClick={() => setShowActGuides((v) => !v)}
            title={t(language, "timelineActGuidesTooltip")}
          >
            <Layers size={11} /> {t(language, "timelineActGuides")}
          </button>

          {/* Ruler unit toggle */}
          <div className="timeline-filter-group">
            <button
              type="button"
              className={`timeline-chip ${rulerUnit === "pages" ? "active" : ""}`}
              onClick={() => setRulerUnit("pages")}
            >
              <FileText size={11} /> {t(language, "timelineUnitPages")}
            </button>
            <button
              type="button"
              className={`timeline-chip ${rulerUnit === "minutes" ? "active" : ""}`}
              onClick={() => setRulerUnit("minutes")}
            >
              <Clock size={11} /> {t(language, "timelineUnitMinutes")}
            </button>
          </div>

          {/* Zoom Controls */}
          <div className="timeline-zoom-group">
            <button
              type="button"
              className="timeline-chip"
              onClick={() => setPxPerPage((p) => Math.max(MIN_PX_PER_PAGE, p - 10))}
              title={t(language, "timelineZoomOut")}
              aria-label={t(language, "timelineZoomOut")}
            >
              <ZoomOut size={12} />
            </button>
            <input
              type="range"
              min={MIN_PX_PER_PAGE}
              max={MAX_PX_PER_PAGE}
              value={pxPerPage}
              onChange={(e) => setPxPerPage(Number(e.target.value))}
              className="timeline-zoom-slider"
              aria-label={t(language, "timelineZoom")}
            />
            <button
              type="button"
              className="timeline-chip"
              onClick={() => setPxPerPage((p) => Math.min(MAX_PX_PER_PAGE, p + 10))}
              title={t(language, "timelineZoomIn")}
              aria-label={t(language, "timelineZoomIn")}
            >
              <ZoomIn size={12} />
            </button>
            <button
              type="button"
              className="timeline-chip"
              onClick={fitToViewport}
              title={t(language, "timelineZoomFit")}
            >
              <Maximize2 size={11} /> {t(language, "timelineZoomFit")}
            </button>
          </div>
        </div>
      </div>

      {/* Active filter banner */}
      {hasActiveFilter && (
        <div className="timeline-filter-banner">
          <span>
            {matchingSceneCount} / {model.scenes.length} {t(language, "timelineMatchingScenes")}
            {focusedCharacter ? ` · ${t(language, "timelineCharacterFocus")}: ${focusedCharacter}` : ""}
          </span>
          <button
            type="button"
            className="timeline-chip"
            onClick={() => {
              setSettingFilter("ALL");
              setTimeFilter("ALL");
              setSearchQuery("");
              setFocusedCharacter(null);
            }}
          >
            <X size={11} /> {t(language, "timelineClearFilters")}
          </button>
        </div>
      )}

      {/* MAIN MULTI-TRACK TIMELINE CANVAS */}
      {model.scenes.length === 0 ? (
        <div className="timeline-empty">
          <Film size={28} />
          <p>{t(language, "timelineEmpty")}</p>
        </div>
      ) : (
        <div
          ref={scrollAreaRef}
          className="timeline-scroll-area"
          onWheel={handleTrackWheel}
        >
          <div className="timeline-canvas" style={{ width: TRACK_LABEL_WIDTH + timelineWidthPx }}>
            {/* RULER ROW */}
            <div className="timeline-row timeline-ruler-row">
              <div className="timeline-track-label timeline-ruler-label">
                <span>{rulerUnit === "pages" ? t(language, "timelineRulerPages") : t(language, "timelineRulerTime")}</span>
              </div>
              <div className="timeline-track-lane timeline-ruler-lane" style={{ width: timelineWidthPx }}>
                {rulerTicks.map((p) => (
                  <div
                    key={p}
                    className="timeline-ruler-tick"
                    style={{ left: p * pxPerPage }}
                  >
                    <span className="timeline-ruler-tick-label">
                      {rulerUnit === "pages" ? `p.${p + 1}` : formatMinutesLabel(p)}
                    </span>
                  </div>
                ))}
                {showActGuides && (
                  <>
                    <div
                      className="timeline-guide-tag"
                      style={{ left: model.totalSpanPages * 0.25 * pxPerPage }}
                    >
                      ACT I / II (25%)
                    </div>
                    <div
                      className="timeline-guide-tag"
                      style={{ left: model.totalSpanPages * 0.5 * pxPerPage }}
                    >
                      MIDPOINT (50%)
                    </div>
                    <div
                      className="timeline-guide-tag"
                      style={{ left: model.totalSpanPages * 0.75 * pxPerPage }}
                    >
                      ACT II / III (75%)
                    </div>
                  </>
                )}
              </div>
            </div>

            {/* TRACKS WRAPPER WITH OVERLAY GUIDES + PLAYHEAD */}
            <div className="timeline-tracks-body">
              {/* Vertical 3-Act guide lines + Playhead */}
              <div
                className="timeline-guides-overlay"
                style={{ left: TRACK_LABEL_WIDTH, width: timelineWidthPx }}
              >
                {showActGuides && (
                  <>
                    <div
                      className="timeline-guide-line"
                      style={{ left: model.totalSpanPages * 0.25 * pxPerPage }}
                    />
                    <div
                      className="timeline-guide-line midpoint"
                      style={{ left: model.totalSpanPages * 0.5 * pxPerPage }}
                    />
                    <div
                      className="timeline-guide-line"
                      style={{ left: model.totalSpanPages * 0.75 * pxPerPage }}
                    />
                  </>
                )}
                {activeEditorScene && (
                  <div
                    className="timeline-playhead"
                    style={{ left: playheadX }}
                    title={`Playhead: #${activeEditorScene.scene.number} ${activeEditorScene.scene.heading}`}
                  />
                )}
              </div>

              {/* ACTS TRACK (if outline acts exist) */}
              {model.acts.length > 0 && (
                <div className="timeline-row timeline-band-row">
                  <div className="timeline-track-label">
                    <Layers size={12} />
                    <span>{t(language, "timelineTrackActs")}</span>
                  </div>
                  <div className="timeline-track-lane" style={{ width: timelineWidthPx }}>
                    {model.acts.map((band) => {
                      const safeColor = sanitizeHexColor(band.color, "#64748B") ?? "#64748B";
                      const left = band.startPagePos * pxPerPage;
                      const width = Math.max(36, band.durationPages * pxPerPage - 2);
                      return (
                        <button
                          key={band.id}
                          type="button"
                          className="timeline-band-clip"
                          style={{
                            left,
                            width,
                            borderTopColor: safeColor,
                          }}
                          onClick={() => setSelectedSceneOrd(band.startSceneOrd)}
                          onDoubleClick={() => onJumpToBlock?.(band.startBlockIndex)}
                          title={`${band.title} · ${band.sceneCount} ${t(language, "timelineScenes")} · ${band.durationPages.toFixed(1)}p`}
                        >
                          <span className="timeline-band-dot" style={{ background: safeColor }} />
                          <span className="timeline-band-title">{band.title}</span>
                          <span className="timeline-band-dur">{band.durationPages.toFixed(1)}p</span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              {/* SEQUENCES TRACK (if outline sequences exist) */}
              {model.sequences.length > 0 && (
                <div className="timeline-row timeline-band-row">
                  <div className="timeline-track-label">
                    <Layers size={12} />
                    <span>{t(language, "timelineTrackSequences")}</span>
                  </div>
                  <div className="timeline-track-lane" style={{ width: timelineWidthPx }}>
                    {model.sequences.map((band) => {
                      const safeColor = sanitizeHexColor(band.color, "#64748B") ?? "#64748B";
                      const left = band.startPagePos * pxPerPage;
                      const width = Math.max(32, band.durationPages * pxPerPage - 2);
                      return (
                        <button
                          key={band.id}
                          type="button"
                          className="timeline-band-clip sequence"
                          style={{
                            left,
                            width,
                            borderTopColor: safeColor,
                          }}
                          onClick={() => setSelectedSceneOrd(band.startSceneOrd)}
                          onDoubleClick={() => onJumpToBlock?.(band.startBlockIndex)}
                          title={`${band.title} · ${band.sceneCount} ${t(language, "timelineScenes")} · ${band.durationPages.toFixed(1)}p`}
                        >
                          <span className="timeline-band-dot" style={{ background: safeColor }} />
                          <span className="timeline-band-title">{band.title}</span>
                          <span className="timeline-band-dur">{band.durationPages.toFixed(1)}p</span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              {/* BEATS TRACK (if scene-linked beats exist) */}
              {beatMarkers.length > 0 && (
                <div className="timeline-row timeline-beats-row">
                  <div className="timeline-track-label">
                    <Sparkles size={12} />
                    <span>{t(language, "timelineTrackBeats")}</span>
                  </div>
                  <div className="timeline-track-lane" style={{ width: timelineWidthPx }}>
                    {beatMarkers.map(({ beat, sceneItem, xPx }) => {
                      const safeColor = sanitizeHexColor(beat.color, "#94A3B8") ?? "#94A3B8";
                      return (
                        <button
                          key={beat.id}
                          type="button"
                          className="timeline-beat-marker"
                          style={{ left: xPx }}
                          onClick={() => setSelectedSceneOrd(sceneItem.ord)}
                          onDoubleClick={() => onOpenSceneInScript(sceneItem.scene)}
                          title={`${beat.title}${beat.body ? ` — ${beat.body}` : ""} (#${sceneItem.scene.number} ${sceneItem.scene.heading})`}
                        >
                          <span className="timeline-beat-diamond" style={{ background: safeColor }} />
                          <span className="timeline-beat-label">{beat.title}</span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              {/* PRIMARY SCENES TRACK */}
              <div className="timeline-row timeline-scenes-row">
                <div className="timeline-track-label">
                  <Film size={12} />
                  <div className="timeline-track-label-stack">
                    <span>{t(language, "timelineTrackScenes")}</span>
                    <small>{t(language, "timelineDragHint")}</small>
                  </div>
                </div>
                <div className="timeline-track-lane timeline-scenes-lane" style={{ width: timelineWidthPx }}>
                  {model.scenes.map((item) => {
                    const left = item.startPagePos * pxPerPage;
                    const width = Math.max(22, item.durationPages * pxPerPage - 2);
                    const matched = matchesSceneFilter(item);
                    const isSelected = selectedScene?.ord === item.ord;
                    const isDragging = dragFromOrd === item.ord;
                    const isDragOver = dragOverOrd === item.ord && dragFromOrd !== item.ord;
                    const accentColor = item.sceneColor
                      ? sanitizeHexColor(item.sceneColor, "var(--border)")
                      : null;
                    const showCompactHeading = width >= 54;
                    const showMetaRow = width >= 88;
                    const dialoguePct = Math.round(item.dialogueRatio * 100);

                    return (
                      <div
                        key={item.scene.paragraph_id}
                        data-timeline-scene-ord={item.ord}
                        role="button"
                        tabIndex={0}
                        className={`timeline-scene-clip${isSelected ? " selected" : ""}${!matched ? " dimmed" : ""}${isDragging ? " dragging" : ""}${isDragOver ? " drag-over" : ""}`}
                        style={{
                          left,
                          width,
                          borderTopColor: accentColor ?? undefined,
                        }}
                        onPointerDown={(e) => {
                          if (e.button !== 0) return;
                          startClipDrag(item.ord, e.clientX, e.clientY);
                        }}
                        onClick={() => setSelectedSceneOrd(item.ord)}
                        onDoubleClick={() => onOpenSceneInScript(item.scene)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" || e.key === " ") {
                            e.preventDefault();
                            onOpenSceneInScript(item.scene);
                          }
                        }}
                        title={`#${item.scene.number} ${item.scene.heading}\n${t(language, "timelinePages")}: p.${item.scene.start_page} (${formatEighths(item.durationEighths)} pgs) · ${t(language, "timelineDialogueShort")} ${dialoguePct}%${item.cast.length > 0 ? `\nCast: ${item.cast.join(", ")}` : ""}`}
                      >
                        <div className="timeline-scene-clip-top">
                          <span className="timeline-scene-num">#{item.scene.number}</span>
                          {showMetaRow && (
                            <span className="timeline-scene-len">
                              {formatEighths(item.durationEighths)}
                            </span>
                          )}
                        </div>
                        {showCompactHeading && (
                          <div className="timeline-scene-heading">
                            {item.scene.heading || t(language, "timelineUntitledScene")}
                          </div>
                        )}
                        {showMetaRow && (
                          <div className="timeline-scene-badges">
                            {item.setting !== "OTHER" && (
                              <span className="timeline-mini-tag">{item.setting}</span>
                            )}
                            {item.timeOfDay === "NIGHT" && (
                              <span className="timeline-mini-tag">N</span>
                            )}
                            {item.timeOfDay === "DAY" && (
                              <span className="timeline-mini-tag">D</span>
                            )}
                            {item.noteCount > 0 && (
                              <span className="timeline-mini-tag">
                                <MessageSquare size={9} /> {item.noteCount}
                              </span>
                            )}
                          </div>
                        )}
                        {/* Dialogue vs Action micro pacing bar along clip bottom */}
                        <div className="timeline-pacing-bar" aria-hidden="true">
                          <div
                            className="timeline-pacing-bar-dialogue"
                            style={{ width: `${dialoguePct}%` }}
                          />
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>

              {/* CHARACTER PRESENCE TRACKS */}
              {model.characters.length > 0 && (
                <>
                  <div className="timeline-section-divider">
                    <div className="timeline-track-label timeline-section-divider-label">
                      <Users size={12} />
                      <span>
                        {t(language, "timelineTrackCharacters")} ({model.characters.length})
                      </span>
                      {model.characters.length > 6 && (
                        <button
                          type="button"
                          className="timeline-link-btn"
                          onClick={() => setShowAllCharacters((v) => !v)}
                        >
                          {showAllCharacters
                            ? t(language, "timelineShowLess")
                            : `+${model.characters.length - 6}`}
                        </button>
                      )}
                    </div>
                    <div className="timeline-section-divider-line" style={{ width: timelineWidthPx }} />
                  </div>

                  {visibleCharacters.map((charTrack) => {
                    const isFocused = focusedCharacter === charTrack.name;
                    const safeColor = charTrack.highlightColor
                      ? sanitizeHexColor(charTrack.highlightColor, "#71717A")
                      : null;
                    return (
                      <div
                        key={charTrack.name}
                        className={`timeline-row timeline-char-row${isFocused ? " focused" : ""}`}
                      >
                        <button
                          type="button"
                          className="timeline-track-label timeline-char-label-btn"
                          onClick={() =>
                            setFocusedCharacter((prev) =>
                              prev === charTrack.name ? null : charTrack.name
                            )
                          }
                          title={`${charTrack.name} · ${charTrack.sceneCount} ${t(language, "timelineScenes")} · ${charTrack.totalPages.toFixed(1)}p${charTrack.longestGapPages >= 5 ? ` · ${t(language, "timelineMaxGap")}: ${charTrack.longestGapPages.toFixed(1)}p` : ""}`}
                        >
                          <span
                            className="timeline-char-swatch"
                            style={{
                              background: safeColor ?? "var(--text-muted)",
                            }}
                          />
                          <span className="timeline-char-name">{charTrack.name}</span>
                          <span className="timeline-char-count">{charTrack.sceneCount}</span>
                        </button>
                        <div className="timeline-track-lane timeline-char-lane" style={{ width: timelineWidthPx }}>
                          {charTrack.sceneOrds.map((ord) => {
                            const sceneItem = sceneByOrd.get(ord);
                            if (!sceneItem) return null;
                            const left = sceneItem.startPagePos * pxPerPage;
                            const width = Math.max(8, sceneItem.durationPages * pxPerPage - 2);
                            const dimmed = hasActiveFilter && !matchesSceneFilter(sceneItem);
                            return (
                              <button
                                key={`${charTrack.name}-${ord}`}
                                type="button"
                                className={`timeline-char-segment${dimmed ? " dimmed" : ""}${selectedScene?.ord === ord ? " selected" : ""}`}
                                style={{
                                  left,
                                  width,
                                  background: safeColor ?? "var(--accent)",
                                }}
                                onClick={() => setSelectedSceneOrd(ord)}
                                onDoubleClick={() => onOpenSceneInScript(sceneItem.scene)}
                                title={`${charTrack.name} — #${sceneItem.scene.number} ${sceneItem.scene.heading} (${formatEighths(sceneItem.durationEighths)}p)`}
                              />
                            );
                          })}
                        </div>
                      </div>
                    );
                  })}
                </>
              )}
            </div>
          </div>
        </div>
      )}

      {/* BOTTOM SELECTED SCENE INSPECTOR STRIP */}
      {selectedScene && (
        <div className="timeline-inspector-strip">
          <div className="timeline-inspector-main">
            <div className="timeline-inspector-head">
              <span className="timeline-inspector-num">#{selectedScene.scene.number}</span>
              <strong className="timeline-inspector-heading">
                {selectedScene.scene.heading || t(language, "timelineUntitledScene")}
              </strong>
              <span className="timeline-meta-pill">
                p.{selectedScene.scene.start_page} · {formatEighths(selectedScene.durationEighths)} {t(language, "timelinePages")} (~{formatMinutesLabel(selectedScene.durationPages)})
              </span>
              {selectedScene.setting !== "OTHER" && (
                <span className="timeline-meta-pill">{selectedScene.setting}</span>
              )}
              {selectedScene.timeOfDay !== "OTHER" && (
                <span className="timeline-meta-pill">
                  {selectedScene.timeOfDay === "DAY"
                    ? t(language, "timelineDay")
                    : selectedScene.timeOfDay === "NIGHT"
                    ? t(language, "timelineNight")
                    : "DAWN/DUSK"}
                </span>
              )}
              <span className="timeline-meta-pill">
                {t(language, "timelineDialogueShort")} {Math.round(selectedScene.dialogueRatio * 100)}%
              </span>
            </div>
            {selectedScene.synopsis && (
              <p className="timeline-inspector-synopsis">{selectedScene.synopsis}</p>
            )}
            <div className="timeline-inspector-chips">
              {selectedScene.cast.map((name) => {
                const isFocused = focusedCharacter === name;
                return (
                  <button
                    key={name}
                    type="button"
                    className={`timeline-chip${isFocused ? " active" : ""}`}
                    onClick={() =>
                      setFocusedCharacter((prev) => (prev === name ? null : name))
                    }
                  >
                    {name}
                  </button>
                );
              })}
              {selectedScene.linkedBeats.map((beat) => (
                <span key={beat.id} className="timeline-meta-pill">
                  <Sparkles size={10} /> {beat.title}
                </span>
              ))}
            </div>
          </div>

          <div className="timeline-inspector-actions">
            {onSetSceneColor && (
              <ColorPickerDropdown
                value={selectedScene.sceneColor}
                options={VIVID_COLOR_OPTIONS}
                language={language}
                allowClear
                compact
                align="right"
                title={t(language, "timelineSceneColor")}
                onChange={(hex) => onSetSceneColor(selectedScene.scene.block_index, hex)}
              />
            )}
            <button
              type="button"
              className="btn primary"
              onClick={() => onOpenSceneInScript(selectedScene.scene)}
            >
              <ExternalLink size={13} /> {t(language, "timelineOpenInScript")}
            </button>
          </div>
        </div>
      )}
    </div>
  );
});
