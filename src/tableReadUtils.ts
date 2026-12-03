import type { ContentBlock, DocumentModel, Paragraph } from "./types";

export interface VoiceCastConfig {
  voiceURI: string;
  pitch: number; // 0.7 .. 1.35
}

export interface TableReadCue {
  blockIndex: number;
  speaker: string; // "__NARRATOR__" or normalized CHARACTER name
  text: string;
  isParenthetical: boolean;
  isDialogue: boolean;
}

// Strictly aligned with the <select> pitch options in TableReadBar.tsx
export const TABLE_READ_PITCH_CYCLE = [1, 1.06, 0.93, 1.15, 0.84];

export function normalizeSpeakerName(raw: string): string {
  return raw
    .trim()
    .replace(/\s*\([^)]*\)\s*/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .toUpperCase();
}

function paragraphPlainText(p: Paragraph): string {
  return p.runs.map((r) => r.text).join("").trim();
}

export function buildTableReadCues(
  doc: DocumentModel,
  includeAction: boolean,
  includeParentheticals: boolean
): TableReadCue[] {
  const cues: TableReadCue[] = [];
  let activeSpeaker = "__NARRATOR__";
  let inOmittedScene = false;

  const pushParagraph = (blockIndex: number, p: Paragraph, speakerOverride?: string) => {
    const text = paragraphPlainText(p);
    if (p.element_type === "SceneHeading") {
      inOmittedScene = !!p.scene_properties?.omitted;
      activeSpeaker = "__NARRATOR__";
      if (!inOmittedScene && includeAction && text) {
        cues.push({
          blockIndex,
          speaker: "__NARRATOR__",
          text,
          isParenthetical: false,
          isDialogue: false,
        });
      }
      return;
    }
    if (inOmittedScene || !text) return;

    if (p.element_type === "Character") {
      activeSpeaker = normalizeSpeakerName(text) || "__NARRATOR__";
      return;
    }
    if (p.element_type === "Dialogue") {
      cues.push({
        blockIndex,
        speaker: speakerOverride ?? activeSpeaker,
        text,
        isParenthetical: false,
        isDialogue: true,
      });
      return;
    }
    if (p.element_type === "Parenthetical") {
      if (includeParentheticals) {
        const cleaned = text.replace(/^[(\s]+|[)\s]+$/g, "");
        if (cleaned) {
          cues.push({
            blockIndex,
            speaker: speakerOverride ?? activeSpeaker,
            text: cleaned,
            isParenthetical: true,
            isDialogue: false,
          });
        }
      }
      return;
    }
    // Action / Transition / Shot / General / Custom
    activeSpeaker = "__NARRATOR__";
    if (includeAction) {
      cues.push({
        blockIndex,
        speaker: "__NARRATOR__",
        text,
        isParenthetical: false,
        isDialogue: false,
      });
    }
  };

  doc.blocks.forEach((blk: ContentBlock, blockIndex: number) => {
    if (blk.kind === "Paragraph") {
      pushParagraph(blockIndex, blk.data);
    } else if (blk.kind === "DualDialogue" && !inOmittedScene) {
      let leftSpeaker = "__NARRATOR__";
      for (const p of blk.data.left) {
        if (p.element_type === "Character") {
          leftSpeaker = normalizeSpeakerName(paragraphPlainText(p)) || "__NARRATOR__";
        } else {
          pushParagraph(blockIndex, p, leftSpeaker);
        }
      }
      let rightSpeaker = "__NARRATOR__";
      for (const p of blk.data.right) {
        if (p.element_type === "Character") {
          rightSpeaker = normalizeSpeakerName(paragraphPlainText(p)) || "__NARRATOR__";
        } else {
          pushParagraph(blockIndex, p, rightSpeaker);
        }
      }
    }
  });

  return cues;
}
