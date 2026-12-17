import {
  BeatCard,
  DocumentModel,
  LayoutDocument,
  SceneLayoutSummary,
  paragraphPlainText,
  resolveBlockIndex,
} from "./types";

export type SceneSettingKind = "INT" | "EXT" | "INT/EXT" | "OTHER";
export type SceneTimeKind = "DAY" | "NIGHT" | "DAWN_DUSK" | "OTHER";

export interface TimelineSceneItem {
  ord: number;
  scene: SceneLayoutSummary;
  startPagePos: number;
  endPagePos: number;
  durationPages: number;
  durationEighths: number;
  setting: SceneSettingKind;
  timeOfDay: SceneTimeKind;
  sceneColor: string | null;
  synopsis: string;
  cast: string[];
  dialogueWords: number;
  actionWords: number;
  dialogueRatio: number;
  noteCount: number;
  linkedBeats: BeatCard[];
}

export interface TimelineBand {
  id: string;
  kind: "act" | "sequence";
  title: string;
  color: string;
  startPagePos: number;
  endPagePos: number;
  durationPages: number;
  startSceneOrd: number;
  endSceneOrd: number;
  sceneCount: number;
  startBlockIndex: number;
}

export interface TimelineCharacterTrack {
  name: string;
  highlightColor: string | null;
  sceneOrds: number[];
  sceneCount: number;
  totalPages: number;
  firstPagePos: number;
  lastPagePos: number;
  longestGapPages: number;
}

export interface TimelinePacingStats {
  totalPages: number;
  estimatedMinutes: number;
  sceneCount: number;
  avgScenePages: number;
  dialoguePercent: number;
  actionPercent: number;
  intCount: number;
  extCount: number;
  intExtCount: number;
  dayCount: number;
  nightCount: number;
}

export interface TimelineModel {
  scenes: TimelineSceneItem[];
  acts: TimelineBand[];
  sequences: TimelineBand[];
  characters: TimelineCharacterTrack[];
  totalSpanPages: number;
  stats: TimelinePacingStats;
}

/**
 * Parses a cinema eighths string like "4/8", "1 3/8", "2", or falls back to
 * `totalLines / maxLinesPerPage` rounded to the nearest 1/8 page (minimum 1/8).
 */
export function parseLengthEighths(
  lengthEighths: string,
  totalLines: number,
  maxLinesPerPage: number
): number {
  const trimmed = lengthEighths.trim();
  if (trimmed) {
    const parts = trimmed.split(/\s+/);
    let total = 0;
    let valid = true;
    for (const part of parts) {
      if (part.includes("/")) {
        const [numStr, denStr] = part.split("/");
        const num = Number.parseInt(numStr, 10);
        const den = Number.parseInt(denStr, 10);
        if (Number.isFinite(num) && Number.isFinite(den) && den > 0 && num >= 0) {
          total += Math.round((num * 8) / den);
        } else {
          valid = false;
          break;
        }
      } else {
        const whole = Number.parseInt(part, 10);
        if (Number.isFinite(whole) && whole >= 0) {
          total += whole * 8;
        } else {
          valid = false;
          break;
        }
      }
    }
    if (valid && total > 0) return total;
  }
  const safeMax = maxLinesPerPage > 0 ? maxLinesPerPage : 54;
  return Math.max(1, Math.round((Math.max(1, totalLines) / safeMax) * 8));
}

/** Formats an integer number of eighths into cinema notation (e.g. `11` -> `"1 3/8"`). */
export function formatEighths(eighths: number): string {
  const clamped = Math.max(1, Math.round(eighths));
  const whole = Math.floor(clamped / 8);
  const rem = clamped % 8;
  if (whole === 0) return `${rem}/8`;
  if (rem === 0) return `${whole}`;
  return `${whole} ${rem}/8`;
}

/** Formats fractional pages (1 page ≈ 1 minute) as `M:SS` or `H:MM:SS`. */
export function formatMinutesLabel(minutesFloat: number): string {
  const totalSec = Math.max(0, Math.round(minutesFloat * 60));
  const hours = Math.floor(totalSec / 3600);
  const mins = Math.floor((totalSec % 3600) / 60);
  const secs = totalSec % 60;
  if (hours > 0) {
    return `${hours}:${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
  }
  return `${mins}:${String(secs).padStart(2, "0")}`;
}

/** Classifies a scene slugline into INT / EXT / INT-EXT and DAY / NIGHT / DAWN-DUSK (multilingual). */
export function classifySceneHeading(heading: string): {
  setting: SceneSettingKind;
  timeOfDay: SceneTimeKind;
} {
  const upper = heading.trim().toUpperCase();
  let setting: SceneSettingKind = "OTHER";
  if (/^(INT\.?\/EXT\.?|EXT\.?\/INT\.?|I\/E\.?)(\s|\.)/.test(upper)) {
    setting = "INT/EXT";
  } else if (/^INT(\.|\s|$)/.test(upper)) {
    setting = "INT";
  } else if (/^EXT(\.|\s|$)/.test(upper)) {
    setting = "EXT";
  }

  let timeOfDay: SceneTimeKind = "OTHER";
  const tail = upper.includes("-") ? upper.slice(upper.lastIndexOf("-") + 1) : upper;
  if (
    /\b(DAWN|DUSK|SUNSET|SUNRISE|TWILIGHT|MAGIC HOUR|ALBA|TRAMONTO|CREPUSCOLO|AMANECER|ATARDECER|AUBE|CRÉPUSCULE|DÄMMERUNG|AMANHECER|ENTARDECER)\b/.test(
      tail
    )
  ) {
    timeOfDay = "DAWN_DUSK";
  } else if (/\b(NIGHT|EVENING|MIDNIGHT|NOTTE|SERA|NOCHE|NUIT|SOIR|NACHT|ABEND|NOITE)\b/.test(tail)) {
    timeOfDay = "NIGHT";
  } else if (
    /\b(DAY|MORNING|AFTERNOON|NOON|LATER|CONTINUOUS|SAME|GIORNO|MATTINA|POMERIGGIO|DÍA|DIA|MAÑANA|JOUR|MATIN|TAG|MORGEN|MANHÃ|TARDE)\b/.test(
      tail
    )
  ) {
    timeOfDay = "DAY";
  }

  return { setting, timeOfDay };
}

function countWordsSimple(text: string): number {
  const trimmed = text.trim();
  if (!trimmed) return 0;
  return trimmed.split(/\s+/).length;
}

function normalizeCharacterCue(raw: string): string {
  return raw
    .split("(")[0]
    .replace(/\s+/g, " ")
    .trim()
    .toUpperCase();
}

/** Builds a complete, pure NLE timeline model from the current document and Rust pagination layout. */
export function buildTimelineModel(doc: DocumentModel, layout: LayoutDocument): TimelineModel {
  const visibleScenes = layout.scenes.filter((s) => !s.omitted);
  const maxLines = layout.max_lines_per_page > 0 ? layout.max_lines_per_page : 54;

  // Map linked beats by original scene ordinal in layout.scenes
  const beatsBySceneOrd = new Map<number, BeatCard[]>();
  for (const beat of doc.beats) {
    if (beat.linked_scene_index !== null && beat.linked_scene_index >= 0) {
      const list = beatsBySceneOrd.get(beat.linked_scene_index) ?? [];
      list.push(beat);
      beatsBySceneOrd.set(beat.linked_scene_index, list);
    }
  }

  // Build scene lookup from layout.scenes ordinal so beats and drag-reorder map cleanly
  const sceneOrdMap = new Map<string, number>();
  layout.scenes.forEach((s, idx) => {
    sceneOrdMap.set(s.paragraph_id, idx);
  });

  const scenes: TimelineSceneItem[] = [];
  let cursorPages = 0;
  let totalDialogueWords = 0;
  let totalActionWords = 0;
  let intCount = 0;
  let extCount = 0;
  let intExtCount = 0;
  let dayCount = 0;
  let nightCount = 0;

  const charSceneMap = new Map<
    string,
    { sceneOrds: number[]; totalPages: number; firstPagePos: number; lastPagePos: number; prevEndPage: number; longestGap: number }
  >();

  for (let i = 0; i < visibleScenes.length; i++) {
    const sc = visibleScenes[i];
    const ord = sceneOrdMap.get(sc.paragraph_id) ?? i;
    const nextBlockStart =
      ord + 1 < layout.scenes.length ? layout.scenes[ord + 1].block_index : doc.blocks.length;

    const durationEighths = parseLengthEighths(sc.length_eighths, sc.total_lines, maxLines);
    const durationPages = durationEighths / 8;
    const startPagePos = cursorPages;
    const endPagePos = cursorPages + durationPages;
    cursorPages = endPagePos;

    const { setting, timeOfDay } = classifySceneHeading(sc.heading);
    if (setting === "INT") intCount += 1;
    else if (setting === "EXT") extCount += 1;
    else if (setting === "INT/EXT") intExtCount += 1;
    if (timeOfDay === "DAY") dayCount += 1;
    else if (timeOfDay === "NIGHT") nightCount += 1;

    let synopsis = "";
    const castSet = new Set<string>();
    let dialogueWords = 0;
    let actionWords = 0;
    let noteCount = 0;

    const sceneBlk = doc.blocks[sc.block_index];
    const sceneColor =
      sceneBlk?.kind === "Paragraph" ? sceneBlk.data.scene_properties?.color ?? null : null;
    if (sceneBlk?.kind === "Paragraph") {
      noteCount += sceneBlk.data.notes.length;
    }

    for (let bi = sc.block_index + 1; bi < nextBlockStart; bi++) {
      const blk = doc.blocks[bi];
      if (!blk) continue;
      if (blk.kind === "DualDialogue") {
        for (const p of [...blk.data.left, ...blk.data.right]) {
          noteCount += p.notes.length;
          const txt = paragraphPlainText(p);
          if (p.element_type === "Character") {
            const name = normalizeCharacterCue(txt);
            if (name) castSet.add(name);
          } else if (p.element_type === "Dialogue" || p.element_type === "Parenthetical") {
            dialogueWords += countWordsSimple(txt);
          }
        }
        continue;
      }
      const p = blk.data;
      noteCount += p.notes.length;
      const txt = paragraphPlainText(p);
      if (p.element_type === "Character") {
        const name = normalizeCharacterCue(txt);
        if (name) castSet.add(name);
      } else if (p.element_type === "Dialogue" || p.element_type === "Parenthetical") {
        dialogueWords += countWordsSimple(txt);
      } else if (p.element_type === "Action" || p.element_type === "Shot" || p.element_type === "General") {
        if (!synopsis && txt.trim()) {
          synopsis = txt.trim();
        }
        actionWords += countWordsSimple(txt);
      }
    }

    totalDialogueWords += dialogueWords;
    totalActionWords += actionWords;
    const totalSceneWords = dialogueWords + actionWords;
    const dialogueRatio = totalSceneWords > 0 ? dialogueWords / totalSceneWords : 0;

    const cast = Array.from(castSet);
    for (const name of cast) {
      const existing = charSceneMap.get(name);
      if (!existing) {
        charSceneMap.set(name, {
          sceneOrds: [ord],
          totalPages: durationPages,
          firstPagePos: startPagePos,
          lastPagePos: endPagePos,
          prevEndPage: endPagePos,
          longestGap: 0,
        });
      } else {
        const gap = Math.max(0, startPagePos - existing.prevEndPage);
        if (gap > existing.longestGap) existing.longestGap = gap;
        existing.sceneOrds.push(ord);
        existing.totalPages += durationPages;
        existing.lastPagePos = endPagePos;
        existing.prevEndPage = endPagePos;
      }
    }

    scenes.push({
      ord,
      scene: sc,
      startPagePos,
      endPagePos,
      durationPages,
      durationEighths,
      setting,
      timeOfDay,
      sceneColor,
      synopsis,
      cast,
      dialogueWords,
      actionWords,
      dialogueRatio,
      noteCount,
      linkedBeats: beatsBySceneOrd.get(ord) ?? [],
    });
  }

  const totalSpanPages = Math.max(cursorPages, layout.total_pages || 1);

  // Build Acts & Sequences bands from doc.outline_groups
  const buildBands = (kind: "act" | "sequence"): TimelineBand[] => {
    if (scenes.length === 0) return [];
    const groups = doc.outline_groups
      .filter((g) => g.kind === kind)
      .map((g) => ({
        group: g,
        resolvedBlock: resolveBlockIndex(doc, g.paragraph_id, g.start_block_index),
      }))
      .sort((a, b) => a.resolvedBlock - b.resolvedBlock);

    if (groups.length === 0) return [];

    const bands: TimelineBand[] = [];
    for (let gi = 0; gi < groups.length; gi++) {
      const cur = groups[gi];
      const nextBlock = gi + 1 < groups.length ? groups[gi + 1].resolvedBlock : doc.blocks.length;
      const memberScenes = scenes.filter(
        (s) => s.scene.block_index >= cur.resolvedBlock && s.scene.block_index < nextBlock
      );
      if (memberScenes.length === 0) continue;
      const first = memberScenes[0];
      const last = memberScenes[memberScenes.length - 1];
      bands.push({
        id: cur.group.id,
        kind,
        title: cur.group.title,
        color: cur.group.color,
        startPagePos: first.startPagePos,
        endPagePos: last.endPagePos,
        durationPages: Math.max(0.125, last.endPagePos - first.startPagePos),
        startSceneOrd: first.ord,
        endSceneOrd: last.ord,
        sceneCount: memberScenes.length,
        startBlockIndex: cur.resolvedBlock,
      });
    }
    return bands;
  };

  const acts = buildBands("act");
  const sequences = buildBands("sequence");

  // Case-insensitive lookup for character_highlights
  const highlightLookup = new Map<string, string>();
  for (const [k, v] of Object.entries(doc.character_highlights || {})) {
    highlightLookup.set(k.trim().toUpperCase(), v);
  }

  const characters: TimelineCharacterTrack[] = Array.from(charSceneMap.entries())
    .map(([name, info]) => ({
      name,
      highlightColor: highlightLookup.get(name) ?? null,
      sceneOrds: info.sceneOrds,
      sceneCount: info.sceneOrds.length,
      totalPages: info.totalPages,
      firstPagePos: info.firstPagePos,
      lastPagePos: info.lastPagePos,
      longestGapPages: info.longestGap,
    }))
    .sort((a, b) => b.sceneCount - a.sceneCount || b.totalPages - a.totalPages || a.name.localeCompare(b.name));

  const totalWords = totalDialogueWords + totalActionWords;
  const dialoguePercent = totalWords > 0 ? Math.round((totalDialogueWords / totalWords) * 100) : 0;
  const actionPercent = totalWords > 0 ? 100 - dialoguePercent : 0;

  return {
    scenes,
    acts,
    sequences,
    characters,
    totalSpanPages,
    stats: {
      totalPages: layout.total_pages,
      estimatedMinutes: layout.estimated_minutes,
      sceneCount: scenes.length,
      avgScenePages: scenes.length > 0 ? cursorPages / scenes.length : 0,
      dialoguePercent,
      actionPercent,
      intCount,
      extCount,
      intExtCount,
      dayCount,
      nightCount,
    },
  };
}
