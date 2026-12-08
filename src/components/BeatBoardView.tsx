import React, { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import {
  ArrowUpRight,
  Download,
  Layers,
  Link2,
  Plus,
  Sparkles,
  Trash2,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import {
  BeatBoardTemplate,
  BeatCard,
  BeatConnection,
  DocumentModel,
  LayoutDocument,
  SceneLayoutSummary,
  UiLanguage,
} from "../types";
import { t } from "../i18n";
import { ColorPickerDropdown, HIGHLIGHT_COLOR_OPTIONS, sanitizeHexColor } from "./ColorPickerDropdown";

function clampFinite(val: number, min: number, max: number, fallback: number): number {
  return Number.isFinite(val) ? Math.max(min, Math.min(max, val)) : fallback;
}

interface BeatBoardViewProps {
  doc: DocumentModel;
  layout: LayoutDocument;
  language: UiLanguage;
  onUpdateBeats: (beats: BeatCard[]) => void;
  onUpdateBeatConnections?: (connections: BeatConnection[]) => void;
  onUpdateBeatTemplate?: (template: BeatBoardTemplate) => void;
  onOpenSceneInScript: (scene: SceneLayoutSummary) => void;
  onFlushPendingDelta?: () => Promise<void>;
  onStatusMessage?: (msg: string) => void;
}

const BEAT_COLORS = HIGHLIGHT_COLOR_OPTIONS.map((o) => o.hex);

interface LaneDef {
  titleIt: string;
  titleEn: string;
  subtitle: string;
  x: number;
  width: number;
  accent: string;
}

const LANE_PRESETS: Record<BeatBoardTemplate, LaneDef[]> = {
  free: [],
  three_act: [
    { titleIt: "ATTO I — Impostazione", titleEn: "ACT I — Setup", subtitle: "pp. 1–25 (25%)", x: 20, width: 340, accent: "#3B82F6" },
    { titleIt: "ATTO II-A — Confronto", titleEn: "ACT II-A — Fun & Games", subtitle: "pp. 25–55 (25%)", x: 380, width: 340, accent: "#10B981" },
    { titleIt: "ATTO II-B — Complicazione", titleEn: "ACT II-B — Bad Guys Close In", subtitle: "pp. 55–85 (25%)", x: 740, width: 340, accent: "#F59E0B" },
    { titleIt: "ATTO III — Risoluzione", titleEn: "ACT III — Resolution", subtitle: "pp. 85–110 (25%)", x: 1100, width: 340, accent: "#EF4444" },
  ],
  save_the_cat: [
    { titleIt: "ATTO I — Tesi", titleEn: "ACT I — Thesis", subtitle: "Opening → Break into Two (pp. 1–25)", x: 20, width: 320, accent: "#3B82F6" },
    { titleIt: "ATTO II-A — Antitesi", titleEn: "ACT II-A — Antithesis", subtitle: "B Story → Midpoint (pp. 25–55)", x: 360, width: 320, accent: "#10B981" },
    { titleIt: "ATTO II-B — Crisi", titleEn: "ACT II-B — Crisis", subtitle: "All Is Lost → Dark Night (pp. 55–85)", x: 700, width: 320, accent: "#F59E0B" },
    { titleIt: "ATTO III — Sintesi", titleEn: "ACT III — Synthesis", subtitle: "Break into Three → Final Image (pp. 85–110)", x: 1040, width: 320, accent: "#8B5CF6" },
  ],
  sequences: [
    { titleIt: "SEQ. 1–2 — Status Quo & Incidente", titleEn: "SEQ. 1–2 — Status Quo & Hook", subtitle: "pp. 1–30", x: 20, width: 320, accent: "#3B82F6" },
    { titleIt: "SEQ. 3–4 — Primo Ostacolo & Midpoint", titleEn: "SEQ. 3–4 — Rising Action & Midpoint", subtitle: "pp. 30–60", x: 360, width: 320, accent: "#10B981" },
    { titleIt: "SEQ. 5–6 — Escalation & Punto Basso", titleEn: "SEQ. 5–6 — Escalation & Low Point", subtitle: "pp. 60–90", x: 700, width: 320, accent: "#F59E0B" },
    { titleIt: "SEQ. 7–8 — Climax & Epilogo", titleEn: "SEQ. 7–8 — Climax & Denouement", subtitle: "pp. 90–115", x: 1040, width: 320, accent: "#EF4444" },
  ],
};

function buildTemplateBeats(
  template: BeatBoardTemplate,
  language: UiLanguage
): { beats: BeatCard[]; connections: BeatConnection[] } {
  const specs: { lane: number; titleIt: string; titleEn: string; bodyIt: string; bodyEn: string; color: string }[] =
    template === "save_the_cat"
      ? [
          { lane: 0, titleIt: "1. Immagine d'Apertura", titleEn: "1. Opening Image", bodyIt: "Fotografia visiva del mondo 'prima'.", bodyEn: "Visual snapshot of the 'before' world.", color: "#D8ECFF" },
          { lane: 0, titleIt: "2. Tema Dichiarato", titleEn: "2. Theme Stated", bodyIt: "Qualcuno anticipa la domanda morale del film.", bodyEn: "Someone hints at the story's central truth.", color: "#D8ECFF" },
          { lane: 0, titleIt: "3. Setup", titleEn: "3. Set-Up", bodyIt: "Mondo ordinario, difetto del protagonista e posta in gioco.", bodyEn: "Ordinary world, hero's flaw, and stakes.", color: "#D8ECFF" },
          { lane: 0, titleIt: "4. Catalizzatore", titleEn: "4. Catalyst", bodyIt: "Incidente scatenante (p. 12) che rompe lo status quo.", bodyEn: "Inciting incident (p. 12) disrupting the status quo.", color: "#FFF3B0" },
          { lane: 0, titleIt: "5. Dibattito", titleEn: "5. Debate", bodyIt: "Esitazione e domanda: accetterà la sfida?", bodyEn: "Hesitation and question: should the hero act?", color: "#FFF3B0" },
          { lane: 0, titleIt: "6. Ingresso nell'Atto II", titleEn: "6. Break into Two", bodyIt: "Il protagonista compie la scelta irreversibile (p. 25).", bodyEn: "Protagonist makes the active leap into Act II (p. 25).", color: "#FFF3B0" },
          { lane: 1, titleIt: "7. Storia B", titleEn: "7. B Story", bodyIt: "Relazione/mentore che porta il tema emotivo.", bodyEn: "Relationship/mentor carrying the thematic heart.", color: "#D4F5DD" },
          { lane: 1, titleIt: "8. Promessa della Premessa", titleEn: "8. Fun and Games", bodyIt: "Il cuore del genere: le scene iconiche del trailer.", bodyEn: "The promise of the premise in full motion.", color: "#D4F5DD" },
          { lane: 1, titleIt: "9. Midpoint (p. 55)", titleEn: "9. Midpoint (p. 55)", bodyIt: "Falsa vittoria o falsa sconfitta; la posta raddoppia.", bodyEn: "False victory or false defeat; stakes double.", color: "#FFE5CC" },
          { lane: 2, titleIt: "10. I Cattivi Stringono", titleEn: "10. Bad Guys Close In", bodyIt: "Pressione esterna e fratture interne al team.", bodyEn: "External pressure and internal cracks converge.", color: "#FFE0EB" },
          { lane: 2, titleIt: "11. Tutto è Perduto (p. 75)", titleEn: "11. All Is Lost (p. 75)", bodyIt: "Sconfitta più profonda / 'soffio di morte'.", bodyEn: "Lowest point / whiff of death.", color: "#FFE0EB" },
          { lane: 2, titleIt: "12. Notte Oscura dell'Anima", titleEn: "12. Dark Night of the Soul", bodyIt: "Elaborazione emotiva prima della svolta finale.", bodyEn: "Emotional reckoning before the final realization.", color: "#EDE0FF" },
          { lane: 3, titleIt: "13. Ingresso nell'Atto III (p. 85)", titleEn: "13. Break into Three (p. 85)", bodyIt: "Storia A + Storia B si fondono nella soluzione.", bodyEn: "A Story + B Story synthesize into the solution.", color: "#EDE0FF" },
          { lane: 3, titleIt: "14. Finale", titleEn: "14. Finale", bodyIt: "Climax trasformativo in cui l'eroe dimostra il cambiamento.", bodyEn: "Transformative climax proving the hero has changed.", color: "#FFF3B0" },
          { lane: 3, titleIt: "15. Immagine Finale", titleEn: "15. Final Image", bodyIt: "Specchio visivo dell'Immagine d'Apertura nel mondo 'dopo'.", bodyEn: "Visual mirror of Opening Image in the 'after' world.", color: "#FFF3B0" },
        ]
      : template === "sequences"
      ? [
          { lane: 0, titleIt: "Seq 1: Mondo Ordinario", titleEn: "Seq 1: Ordinary World", bodyIt: "Presentazione protagonista, desiderio e difetto.", bodyEn: "Introduce protagonist, want, and flaw.", color: "#D8ECFF" },
          { lane: 0, titleIt: "Seq 2: Incidente & Dilemma", titleEn: "Seq 2: Predicament & Lock-In", bodyIt: "Evento scatenante e scelta verso l'Atto II.", bodyEn: "Inciting incident and commitment to Act II.", color: "#D8ECFF" },
          { lane: 1, titleIt: "Seq 3: Prima Tensione", titleEn: "Seq 3: First Tension", bodyIt: "Primi tentativi nel mondo nuovo.", bodyEn: "First attempts to solve the central problem.", color: "#D4F5DD" },
          { lane: 1, titleIt: "Seq 4: Prima Culminazione", titleEn: "Seq 4: First Culmination (Midpoint)", bodyIt: "Rivelazione o ribaltamento a metà film.", bodyEn: "Major revelation or reversal at midpoint.", color: "#D4F5DD" },
          { lane: 2, titleIt: "Seq 5: Sottotrama & Nuove Tensioni", titleEn: "Seq 5: Rising Complications", bodyIt: "Conseguenze del Midpoint, tensione crescente.", bodyEn: "Fallout from midpoint, escalating stakes.", color: "#FFE5CC" },
          { lane: 2, titleIt: "Seq 6: Culminazione Principale", titleEn: "Seq 6: Main Culmination (Low Point)", bodyIt: "Crisi massima alla fine dell'Atto II.", bodyEn: "Deepest crisis at Act II curtain.", color: "#FFE0EB" },
          { lane: 3, titleIt: "Seq 7: Colpo di Scena & Corsa", titleEn: "Seq 7: Twist & Race to Climax", bodyIt: "Nuova consapevolezza e scontro inevitabile.", bodyEn: "New truth and final push toward climax.", color: "#EDE0FF" },
          { lane: 3, titleIt: "Seq 8: Risoluzione", titleEn: "Seq 8: Resolution", bodyIt: "Climax definitivo e nuovo equilibrio.", bodyEn: "Definitive climax and new equilibrium.", color: "#FFF3B0" },
        ]
      : [
          { lane: 0, titleIt: "Incidente Scatenante", titleEn: "Inciting Incident", bodyIt: "L'evento che mette in moto la storia (p. 10–15).", bodyEn: "Event that launches the story (pp. 10–15).", color: "#D8ECFF" },
          { lane: 0, titleIt: "Plot Point 1", titleEn: "Plot Point 1", bodyIt: "Punto di non ritorno verso l'Atto II (p. 25).", bodyEn: "Point of no return into Act II (p. 25).", color: "#FFF3B0" },
          { lane: 1, titleIt: "Midpoint", titleEn: "Midpoint", bodyIt: "Ribaltamento centrale a p. 55.", bodyEn: "Central shift at page 55.", color: "#D4F5DD" },
          { lane: 2, titleIt: "Crisi / Plot Point 2", titleEn: "Crisis / Plot Point 2", bodyIt: "Momento più buio prima del finale (p. 85).", bodyEn: "Darkest moment before Act III (p. 85).", color: "#FFE0EB" },
          { lane: 3, titleIt: "Climax & Epilogo", titleEn: "Climax & Resolution", bodyIt: "Resa dei conti finale e chiusura arco.", bodyEn: "Final showdown and arc resolution.", color: "#EDE0FF" },
        ];

  const lanes = LANE_PRESETS[template];
  const laneCounts: Record<number, number> = {};
  const beats: BeatCard[] = specs.map((sp) => {
    const laneDef = lanes[sp.lane] ?? { x: 24 + sp.lane * 340, width: 320 };
    const idxInLane = laneCounts[sp.lane] ?? 0;
    laneCounts[sp.lane] = idxInLane + 1;
    return {
      id: crypto.randomUUID(),
      title: language === "it" ? sp.titleIt : sp.titleEn,
      body: language === "it" ? sp.bodyIt : sp.bodyEn,
      color: sp.color,
      x: laneDef.x + 22,
      y: 86 + idxInLane * 182,
      width: laneDef.width - 44,
      linked_scene_index: null,
    };
  });

  const connections: BeatConnection[] = [];
  for (let i = 0; i + 1 < beats.length; i++) {
    connections.push({
      id: crypto.randomUUID(),
      from_id: beats[i].id,
      to_id: beats[i + 1].id,
      label: "",
    });
  }
  return { beats, connections };
}

export const BeatBoardView: React.FC<BeatBoardViewProps> = React.memo(({
  doc,
  layout,
  language,
  onUpdateBeats,
  onUpdateBeatConnections,
  onUpdateBeatTemplate,
  onOpenSceneInScript,
  onFlushPendingDelta,
  onStatusMessage,
}) => {
  const boardRef = useRef<HTMLDivElement | null>(null);
  const [dragging, setDragging] = useState<{
    id: string;
    offsetX: number;
    offsetY: number;
    x: number;
    y: number;
  } | null>(null);
  const [connectingFromId, setConnectingFromId] = useState<string | null>(null);
  const [boardZoom, setBoardZoom] = useState(1.0);

  const beats = doc.beats ?? [];
  const connections = doc.beat_connections ?? [];
  const activeTemplate: BeatBoardTemplate =
    (doc.beat_board_template as BeatBoardTemplate) || "free";
  const lanes = LANE_PRESETS[activeTemplate] ?? [];

  const setConnections = (next: BeatConnection[]) => {
    onUpdateBeatConnections?.(next);
  };

  const addBeatAt = (
    x: number,
    y: number,
    title = language === "it" ? "Nuovo Beat" : "New Beat",
    body = "",
    linked: number | null = null
  ) => {
    const next: BeatCard = {
      id: crypto.randomUUID(),
      title,
      body,
      color: BEAT_COLORS[beats.length % BEAT_COLORS.length],
      x: Math.max(16, Math.round(x)),
      y: Math.max(lanes.length > 0 ? 78 : 16, Math.round(y)),
      width: 248,
      linked_scene_index: linked,
    };
    onUpdateBeats([...beats, next]);
  };

  const dragRafRef = useRef<number>(0);
  const pendingDragCoordsRef = useRef<{ x: number; y: number } | null>(null);
  const boardRectRef = useRef<DOMRect | null>(null);

  useEffect(() => {
    return () => {
      if (dragRafRef.current) {
        cancelAnimationFrame(dragRafRef.current);
        dragRafRef.current = 0;
      }
    };
  }, []);

  const syncFromScenes = () => {
    const cols = Math.max(1, lanes.length || 4);
    const colW = lanes.length > 0 ? lanes[0].width + 20 : 276;
    const rowH = 186;
    const topY = lanes.length > 0 ? 86 : 28;
    const colCounts = new Array<number>(cols).fill(0);
    const totalScenes = Math.max(1, layout.scenes.length);
    const generated: BeatCard[] = layout.scenes.map((sc, idx) => {
      const col =
        lanes.length > 0
          ? Math.min(cols - 1, Math.floor((idx * cols) / totalScenes))
          : idx % cols;
      const laneX = lanes[col] ? lanes[col].x + 22 : 28 + col * colW;
      const rowInCol = colCounts[col]++;
      return {
        id: crypto.randomUUID(),
        title: `${sc.number || idx + 1}. ${sc.heading}`,
        body: `p. ${sc.start_page} · ${sc.length_eighths} pgs`,
        color: BEAT_COLORS[col % BEAT_COLORS.length],
        x: laneX,
        y: topY + rowInCol * rowH,
        width: lanes[col] ? lanes[col].width - 44 : 252,
        linked_scene_index: idx,
      };
    });
    onUpdateBeats(generated);
    setConnections([]);
  };

  const applyTemplatePreset = (tpl: BeatBoardTemplate) => {
    onUpdateBeatTemplate?.(tpl);
  };

  const generateTemplateCards = () => {
    const tpl: BeatBoardTemplate = activeTemplate === "free" ? "three_act" : activeTemplate;
    if (activeTemplate === "free") {
      onUpdateBeatTemplate?.(tpl);
    }
    const built = buildTemplateBeats(tpl, language);
    onUpdateBeats(built.beats);
    setConnections(built.connections);
  };

  const updateBeat = (id: string, patch: Partial<BeatCard>) => {
    onUpdateBeats(beats.map((b) => (b.id === id ? { ...b, ...patch } : b)));
  };

  const deleteBeat = (id: string) => {
    onUpdateBeats(beats.filter((b) => b.id !== id));
    if (connections.some((c) => c.from_id === id || c.to_id === id)) {
      setConnections(connections.filter((c) => c.from_id !== id && c.to_id !== id));
    }
    if (connectingFromId === id) setConnectingFromId(null);
  };

  const handleConnectClick = (beatId: string) => {
    if (!connectingFromId) {
      setConnectingFromId(beatId);
      return;
    }
    if (connectingFromId === beatId) {
      setConnectingFromId(null);
      return;
    }
    const exists = connections.some(
      (c) => c.from_id === connectingFromId && c.to_id === beatId
    );
    if (!exists) {
      setConnections([
        ...connections,
        {
          id: crypto.randomUUID(),
          from_id: connectingFromId,
          to_id: beatId,
          label: "",
        },
      ]);
    }
    setConnectingFromId(null);
  };

  const deleteConnection = (connId: string) => {
    setConnections(connections.filter((c) => c.id !== connId));
  };

  const dragStateRef = useRef(dragging);
  dragStateRef.current = dragging;
  const updateBeatRef = useRef(updateBeat);
  updateBeatRef.current = updateBeat;
  const activeDragId = dragging?.id ?? null;

  useEffect(() => {
    if (!activeDragId) return;
    const onPointerMove = (e: PointerEvent) => {
      const drag = dragStateRef.current;
      if (!drag || !boardRef.current) return;
      const rect = boardRectRef.current ?? boardRef.current.getBoundingClientRect();
      const curX = (e.clientX - rect.left + boardRef.current.scrollLeft) / boardZoom;
      const curY = (e.clientY - rect.top + boardRef.current.scrollTop) / boardZoom;
      const nx = clampFinite(Math.round(curX - drag.offsetX), 8, 20000, 16);
      const ny = clampFinite(Math.round(curY - drag.offsetY), 8, 20000, 16);
      pendingDragCoordsRef.current = { x: nx, y: ny };
      if (!dragRafRef.current) {
        dragRafRef.current = requestAnimationFrame(() => {
          dragRafRef.current = 0;
          const coords = pendingDragCoordsRef.current;
          if (!coords) return;
          setDragging((prev) =>
            prev && (prev.x !== coords.x || prev.y !== coords.y)
              ? { ...prev, x: coords.x, y: coords.y }
              : prev
          );
        });
      }
    };
    const commitDrag = () => {
      boardRectRef.current = null;
      if (dragRafRef.current) {
        cancelAnimationFrame(dragRafRef.current);
        dragRafRef.current = 0;
      }
      const drag = dragStateRef.current;
      if (!drag) return;
      const finalCoords = pendingDragCoordsRef.current ?? { x: drag.x, y: drag.y };
      pendingDragCoordsRef.current = null;
      updateBeatRef.current(drag.id, { x: finalCoords.x, y: finalCoords.y });
      setDragging(null);
    };
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", commitDrag);
    window.addEventListener("pointercancel", commitDrag);
    window.addEventListener("blur", commitDrag);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", commitDrag);
      window.removeEventListener("pointercancel", commitDrag);
      window.removeEventListener("blur", commitDrag);
      if (dragRafRef.current) {
        cancelAnimationFrame(dragRafRef.current);
        dragRafRef.current = 0;
      }
    };
  }, [activeDragId, boardZoom]);

  const handleBoardDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (e.target !== boardRef.current && !(e.target as HTMLElement).dataset.boardBg) return;
    if (!boardRef.current) return;
    const rect = boardRef.current.getBoundingClientRect();
    const x = (e.clientX - rect.left + boardRef.current.scrollLeft) / boardZoom - 120;
    const y = (e.clientY - rect.top + boardRef.current.scrollTop) / boardZoom - 40;
    addBeatAt(x, y);
  };

  const canvasHeight = Math.max(
    960,
    beats.reduce((m, b) => Math.max(m, clampFinite(b.y, 0, 20000, 40) + 260), 960)
  );
  const canvasWidth = Math.max(
    1480,
    lanes.reduce((m, ln) => Math.max(m, ln.x + ln.width + 40), 1480),
    beats.reduce(
      (m, b) =>
        Math.max(m, clampFinite(b.x, 0, 20000, 40) + clampFinite(b.width, 140, 800, 240) + 120),
      1480
    )
  );

  // Compute live anchor positions (reflecting active drag smoothly!)
  const livePosMap = useMemo(() => {
    const map = new Map<string, { x: number; y: number; w: number; h: number }>();
    for (const b of beats) {
      const x = dragging?.id === b.id ? dragging.x : clampFinite(b.x, 0, 20000, 40);
      const y = dragging?.id === b.id ? dragging.y : clampFinite(b.y, 0, 20000, 40);
      const w = clampFinite(b.width, 140, 800, 240);
      map.set(b.id, { x, y, w, h: 146 });
    }
    return map;
  }, [beats, dragging]);

  const computeArrowPath = (fromId: string, toId: string) => {
    const a = livePosMap.get(fromId);
    const b = livePosMap.get(toId);
    if (!a || !b) return null;
    const aCx = a.x + a.w / 2;
    const aCy = a.y + a.h / 2;
    const bCx = b.x + b.w / 2;
    const bCy = b.y + b.h / 2;
    const dx = bCx - aCx;
    const dy = bCy - aCy;

    let sx = aCx;
    let sy = aCy;
    let ex = bCx;
    let ey = bCy;
    if (Math.abs(dx) >= Math.abs(dy)) {
      sx = dx >= 0 ? a.x + a.w : a.x;
      ex = dx >= 0 ? b.x : b.x + b.w;
      const curve = Math.max(40, Math.abs(ex - sx) * 0.42);
      const c1x = dx >= 0 ? sx + curve : sx - curve;
      const c2x = dx >= 0 ? ex - curve : ex + curve;
      return `M ${sx} ${sy} C ${c1x} ${sy}, ${c2x} ${ey}, ${ex} ${ey}`;
    } else {
      sy = dy >= 0 ? a.y + a.h : a.y;
      ey = dy >= 0 ? b.y : b.y + b.h;
      const curve = Math.max(36, Math.abs(ey - sy) * 0.42);
      const c1y = dy >= 0 ? sy + curve : sy - curve;
      const c2y = dy >= 0 ? ey - curve : ey + curve;
      return `M ${sx} ${sy} C ${sx} ${c1y}, ${ex} ${c2y}, ${ex} ${ey}`;
    }
  };

  const handleExportSvg = async () => {
    const safeName = `${(doc.title_page.title || "beat_board").replace(/[^a-zA-Z0-9_-]+/g, "_")}_beats.svg`;
    const picked = await save({
      defaultPath: safeName,
      filters: [{ name: "Scalable Vector Graphics (.svg)", extensions: ["svg"] }],
    });
    if (!picked) return;
    try {
      if (onFlushPendingDelta) {
        await onFlushPendingDelta();
      }
      await invoke<number>("export_beat_board_svg_cmd", {
        doc: null,
        path: picked,
        language,
      });
      onStatusMessage?.(
        language === "it" ? `Beat Board SVG esportato in ${picked}` : `Exported Beat Board SVG to ${picked}`
      );
    } catch (err) {
      console.error("Beat Board SVG export failed:", err);
      onStatusMessage?.(`Beat Board SVG export failed: ${String(err)}`);
    }
  };

  return (
    <div className="beat-board-shell">
      <div className="format-strip" style={{ flexWrap: "wrap", gap: 6 }}>
        <button
          className="btn primary"
          onClick={() =>
            addBeatAt(
              40 + (beats.length % 4) * 268,
              (lanes.length > 0 ? 86 : 40) + Math.floor(beats.length / 4) * 180
            )
          }
        >
          <Plus size={14} /> {t(language, "newBeat")}
        </button>

        <select
          className="select-control"
          value={activeTemplate}
          onChange={(e) => applyTemplatePreset(e.target.value as BeatBoardTemplate)}
          title={t(language, "beatLanesTitle")}
          style={{ fontSize: 12 }}
        >
          <option value="free">{t(language, "lanesFreeform")}</option>
          <option value="three_act">{t(language, "lanesThreeAct")}</option>
          <option value="save_the_cat">{t(language, "lanesSaveTheCat")}</option>
          <option value="sequences">{t(language, "lanesEightSequences")}</option>
        </select>

        <button
          className="btn"
          onClick={generateTemplateCards}
          title={t(language, "fillStructureTitle")}
        >
          <Sparkles size={13} /> {t(language, "fillStructure")}
        </button>

        <button className="btn" onClick={syncFromScenes} title={t(language, "syncFromScenes")}>
          <Layers size={14} /> {t(language, "syncFromScenes")} ({layout.scenes.length})
        </button>

        <button
          className="btn"
          onClick={handleExportSvg}
          title={language === "it" ? "Esporta Beat Board in vettoriale (.svg)" : "Export Beat Board (.svg)"}
        >
          <Download size={13} /> SVG
        </button>

        <div style={{ display: "inline-flex", alignItems: "center", gap: 2, marginLeft: "auto" }}>
          {connectingFromId && (
            <span
              style={{
                fontSize: 11,
                color: "var(--accent)",
                fontWeight: 700,
                marginRight: 8,
              }}
            >
              {language === "it"
                ? "Seleziona il beat di destinazione per la freccia (o clicca qui per annullare)"
                : "Click destination beat for arrow (click again to cancel)"}
            </span>
          )}
          <button
            className="btn"
            style={{ padding: "3px 6px" }}
            onClick={() => setBoardZoom((z) => Math.max(0.5, +(z - 0.1).toFixed(1)))}
            title="Zoom Out"
          >
            <ZoomOut size={13} />
          </button>
          <span style={{ fontSize: 11, minWidth: 36, textAlign: "center", color: "var(--text-main)" }}>
            {Math.round(boardZoom * 100)}%
          </span>
          <button
            className="btn"
            style={{ padding: "3px 6px" }}
            onClick={() => setBoardZoom((z) => Math.min(1.4, +(z + 0.1).toFixed(1)))}
            title="Zoom In"
          >
            <ZoomIn size={13} />
          </button>
        </div>
      </div>

      <div
        ref={boardRef}
        className="beat-board-canvas"
        onDoubleClick={handleBoardDoubleClick}
      >
        <div
          data-board-bg="1"
          style={{
            position: "relative",
            width: canvasWidth * boardZoom,
            height: canvasHeight * boardZoom,
          }}
        >
          <div
            data-board-bg="1"
            style={{
              position: "relative",
              width: canvasWidth,
              height: canvasHeight,
              transform: `scale(${boardZoom})`,
              transformOrigin: "top left",
            }}
          >
            {/* Structural Lanes Background */}
            {lanes.map((ln, idx) => (
              <div
                key={idx}
                data-board-bg="1"
                className="beat-lane"
                style={{
                  left: ln.x,
                  top: 14,
                  width: ln.width,
                  height: canvasHeight - 28,
                }}
              >
                <div
                  className="beat-lane-header"
                  style={{ borderTop: `3px solid ${ln.accent}` }}
                >
                  <div className="beat-lane-title">
                    {language === "it" ? ln.titleIt : ln.titleEn}
                  </div>
                  <div className="beat-lane-sub">{ln.subtitle}</div>
                </div>
              </div>
            ))}

            {/* SVG Arrow Connections Layer */}
            <svg
              className="beat-arrows-svg"
              width={canvasWidth}
              height={canvasHeight}
              viewBox={`0 0 ${canvasWidth} ${canvasHeight}`}
            >
              <defs>
                <marker
                  id="beat-arrowhead"
                  viewBox="0 0 10 10"
                  refX="8"
                  refY="5"
                  markerWidth="7"
                  markerHeight="7"
                  orient="auto-start-reverse"
                >
                  <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
                </marker>
              </defs>
              {connections.map((conn) => {
                const d = computeArrowPath(conn.from_id, conn.to_id);
                if (!d) return null;
                return (
                  <g key={conn.id}>
                    <path
                      d={d}
                      fill="none"
                      stroke="transparent"
                      strokeWidth={14}
                      style={{ cursor: "pointer", pointerEvents: "stroke" }}
                      onClick={(e) => {
                        e.stopPropagation();
                        deleteConnection(conn.id);
                      }}
                    >
                      <title>
                        {language === "it"
                          ? "Clicca per rimuovere questa freccia"
                          : "Click to remove connection"}
                      </title>
                    </path>
                    <path
                      d={d}
                      fill="none"
                      stroke="var(--accent)"
                      strokeWidth={2.2}
                      strokeDasharray={connectingFromId ? "5 3" : undefined}
                      markerEnd="url(#beat-arrowhead)"
                      style={{ pointerEvents: "none" }}
                    />
                  </g>
                );
              })}
            </svg>

            {beats.length === 0 && (
              <div className="beat-empty-hint">
                <h3>{t(language, "beatEmptyTitle")}</h3>
                <p>{t(language, "beatEmptyBody")}</p>
              </div>
            )}

            {beats.map((b) => {
              const linkedScene =
                b.linked_scene_index !== null ? layout.scenes[b.linked_scene_index] : undefined;
              const isDraggingThis = dragging?.id === b.id;
              const isConnectSource = connectingFromId === b.id;
              const cardX = isDraggingThis ? dragging.x : clampFinite(b.x, 0, 20000, 40);
              const cardY = isDraggingThis ? dragging.y : clampFinite(b.y, 0, 20000, 40);
              const cardW = clampFinite(b.width, 140, 800, 240);
              const safeCardColor = sanitizeHexColor(b.color, "#FFE14D")!;
              return (
                <div
                  key={b.id}
                  className={`beat-card ${isDraggingThis ? "dragging" : ""} ${
                    isConnectSource ? "connect-source" : ""
                  } ${connectingFromId && !isConnectSource ? "connect-target" : ""}`}
                  style={{
                    left: cardX,
                    top: cardY,
                    width: cardW,
                    backgroundColor: safeCardColor,
                  }}
                  onClick={(e) => {
                    if (connectingFromId && connectingFromId !== b.id) {
                      e.stopPropagation();
                      handleConnectClick(b.id);
                    }
                  }}
                >
                  <div
                    className="beat-card-dragbar"
                    onPointerDown={(e) => {
                      if ((e.target as HTMLElement | null)?.closest("button")) return;
                      if (!boardRef.current || connectingFromId) return;
                      const rect = boardRef.current.getBoundingClientRect();
                      boardRectRef.current = rect;
                      const curX = (e.clientX - rect.left + boardRef.current.scrollLeft) / boardZoom;
                      const curY = (e.clientY - rect.top + boardRef.current.scrollTop) / boardZoom;
                      setDragging({
                        id: b.id,
                        offsetX: curX - cardX,
                        offsetY: curY - cardY,
                        x: cardX,
                        y: cardY,
                      });
                    }}
                  >
                    <ColorPickerDropdown
                      value={b.color}
                      options={HIGHLIGHT_COLOR_OPTIONS}
                      language={language}
                      compact
                      align="left"
                      title="Card color"
                      onChange={(hex) => {
                        if (hex) updateBeat(b.id, { color: hex });
                      }}
                    />
                    <div style={{ display: "flex", gap: 4 }}>
                      <button
                        className={`beat-icon-btn ${isConnectSource ? "active-link" : ""}`}
                        title={
                          language === "it"
                            ? "Collega con freccia a un altro beat"
                            : "Connect with arrow to another beat"
                        }
                        onClick={(e) => {
                          e.stopPropagation();
                          handleConnectClick(b.id);
                        }}
                      >
                        <Link2 size={13} />
                      </button>
                      {linkedScene && (
                        <button
                          className="beat-icon-btn"
                          title={`Open scene p.${linkedScene.start_page}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            onOpenSceneInScript(linkedScene);
                          }}
                        >
                          <ArrowUpRight size={13} />
                        </button>
                      )}
                      <button
                        className="beat-icon-btn"
                        title="Delete beat"
                        onClick={(e) => {
                          e.stopPropagation();
                          deleteBeat(b.id);
                        }}
                      >
                        <Trash2 size={13} />
                      </button>
                    </div>
                  </div>

                  <input
                    className="beat-card-title"
                    value={b.title}
                    onChange={(e) => updateBeat(b.id, { title: e.target.value })}
                    placeholder="Beat Title..."
                  />
                  <textarea
                    className="beat-card-body"
                    value={b.body}
                    onChange={(e) => updateBeat(b.id, { body: e.target.value })}
                    placeholder="Story beat notes, turning point, emotional arc..."
                  />
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
});
