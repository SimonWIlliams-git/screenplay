import {
  applyTextEditPreservingStyles,
  concatRuns,
  defaultTextStyle,
  splitRunsAt,
  toggleRunStyle,
} from "../src/richRuns";
import {
  applyLayoutDelta,
  buildFlatVisualLines,
  countDocWords,
  countTextWords,
  findVisualLineIndex,
  stepVisualCaretLine,
} from "../src/layoutUtils";
import { DocumentModel, ElementType, LayoutDocument, TextRun, UI_LANGUAGES, isUiLanguage, nextElementOnTab, resolveBlockIndex } from "../src/types";
import { getAllI18nDictionaries, t } from "../src/i18n";
import {
  buildTimelineModel,
  classifySceneHeading,
  formatEighths,
  formatMinutesLabel,
  parseLengthEighths,
} from "../src/timelineUtils";

function plainRun(text: string): TextRun {
  return {
    text,
    style: defaultTextStyle(),
    font: null,
    size: null,
    color: null,
    revision_id: null,
  };
}

function assertEq<T>(actual: T, expected: T, label: string): void {
  const a = JSON.stringify(actual);
  const b = JSON.stringify(expected);
  if (a !== b) {
    throw new Error(`${label}: expected ${b}, got ${a}`);
  }
}

function assertTrue(cond: unknown, label: string): asserts cond {
  if (!cond) {
    throw new Error(`Assertion failed: ${label}`);
  }
}

export const frontendTestCases: { name: string; run: () => void }[] = [
  {
    name: "richRuns: toggles partial Bold/Italic/Underline cleanly and coalesces on toggle off",
    run: () => {
      const base = [plainRun("Elena opens the door.")];
      const bolded = toggleRunStyle(base, "bold", 6, 11, null);
      assertEq(bolded.length, 3, "split into 3 runs");
      assertEq(bolded[0].text, "Elena ", "prefix text");
      assertEq(bolded[0].style.bold, false, "prefix not bold");
      assertEq(bolded[1].text, "opens", "middle text");
      assertEq(bolded[1].style.bold, true, "middle bold");
      assertEq(bolded[2].text, " the door.", "suffix text");
      assertEq(bolded[2].style.bold, false, "suffix not bold");

      const unbolded = toggleRunStyle(bolded, "bold", 6, 11, null);
      assertEq(unbolded.length, 1, "coalesced back to 1 run");
      assertEq(unbolded[0].text, "Elena opens the door.", "full text preserved");
      assertEq(unbolded[0].style.bold, false, "bold removed");
    },
  },
  {
    name: "richRuns: preserves inline styles when editing surrounding text",
    run: () => {
      const styled = toggleRunStyle([plainRun("Hello world today")], "italic", 6, 11, null);
      const edited = applyTextEditPreservingStyles(styled, "Ciao world today", null);
      const italicRun = edited.find((r) => r.style.italic);
      assertTrue(italicRun !== undefined, "italic run must survive prefix edit");
      assertEq(italicRun.text, "world", "italic word preserved");
      assertEq(
        edited.map((r) => r.text).join(""),
        "Ciao world today",
        "reconstructed plain text"
      );
    },
  },
  {
    name: "richRuns: splits and concatenates styled runs cleanly on Enter / Backspace",
    run: () => {
      const runs = toggleRunStyle([plainRun("First part second part")], "underline", 6, 17, null);
      const [left, right] = splitRunsAt(runs, 10);
      assertEq(left.map((r) => r.text).join(""), "First part", "left split text");
      assertEq(right.map((r) => r.text).join(""), " second part", "right split text");
      assertTrue(
        left.some((r) => r.style.underline && r.text === "part"),
        "left retains underline"
      );
      assertTrue(
        right.some((r) => r.style.underline && r.text.includes("second")),
        "right retains underline"
      );
      const merged = concatRuns(left, right);
      assertEq(merged.map((r) => r.text).join(""), "First part second part", "merged text");
    },
  },
  {
    name: "layoutUtils: counts words accurately across paragraphs and Dual Dialogue",
    run: () => {
      assertEq(countTextWords("  Uno   due\ttre  "), 3, "trimmed word count");
      assertEq(countTextWords("   "), 0, "empty word count");

      const mockDoc = {
        blocks: [
          {
            kind: "Paragraph",
            data: {
              id: "p1",
              element_type: "Action",
              runs: [plainRun("Elena corre nella pioggia.")],
            },
          },
          {
            kind: "DualDialogue",
            data: {
              id: "d1",
              left: [{ id: "l1", element_type: "Dialogue", runs: [plainRun("Ferma subito!")] }],
              right: [{ id: "r1", element_type: "Dialogue", runs: [plainRun("Non posso!")] }],
            },
          },
        ],
      } as unknown as DocumentModel;

      assertEq(countDocWords(mockDoc), 8, "doc word count including DualDialogue");
    },
  },
  {
    name: "layoutUtils: applies LayoutDelta patching only changed pages & preserving identity",
    run: () => {
      const mkPage = (index: number, label: string) => ({
        index,
        label,
        header_left: "",
        header_center: "",
        header_right: `${label}.`,
        footer_text: "",
        page_color_hex: "#FFFFFF",
        has_revisions: false,
        lines: [],
      });
      const prev: LayoutDocument = {
        page_width_pt: 612,
        page_height_pt: 792,
        top_margin_pt: 72,
        bottom_margin_pt: 72,
        header_margin_pt: 36,
        footer_margin_pt: 36,
        line_height_pt: 12,
        char_width_pt: 7.06,
        max_lines_per_page: 54,
        total_pages: 3,
        estimated_minutes: 3,
        pages: [mkPage(0, "1"), mkPage(1, "2"), mkPage(2, "3")],
        scenes: [],
      };
      const updatedP2 = { ...mkPage(1, "2"), has_revisions: true };
      const next = applyLayoutDelta(prev, {
        total_pages: 2,
        estimated_minutes: 2,
        changed_pages: [[1, updatedP2]],
        scenes: null,
      });
      assertTrue(next !== null, "next layout non-null");
      assertEq(next.total_pages, 2, "trimmed total_pages");
      assertEq(next.pages.length, 2, "trimmed pages array");
      assertTrue(next.pages[0] === prev.pages[0], "untouched page keeps object identity");
      assertEq(next.pages[1].has_revisions, true, "changed page replaced");
    },
  },
  {
    name: "types: resolves immutable UUID paragraph anchors after block insertions",
    run: () => {
      const mockDoc = {
        blocks: [
          { kind: "Paragraph", data: { id: "uuid-inserted" } },
          { kind: "Paragraph", data: { id: "uuid-inserted-2" } },
          { kind: "Paragraph", data: { id: "uuid-target" } },
        ],
      } as unknown as DocumentModel;

      assertEq(resolveBlockIndex(mockDoc, "uuid-target", 0), 2, "UUID resolved to shifted index");
      assertEq(resolveBlockIndex(mockDoc, "missing-uuid", 1), 1, "fallback index when missing");
    },
  },
  {
    name: "layoutUtils: steps Shift+Arrow visual caret across paragraphs and pages preserving column",
    run: () => {
      const mockLayout: LayoutDocument = {
        page_width_pt: 612,
        page_height_pt: 792,
        top_margin_pt: 72,
        bottom_margin_pt: 72,
        header_margin_pt: 36,
        footer_margin_pt: 36,
        line_height_pt: 12,
        char_width_pt: 7.06,
        max_lines_per_page: 54,
        total_pages: 2,
        estimated_minutes: 2,
        scenes: [],
        pages: [
          {
            index: 0,
            label: "1",
            header_left: "",
            header_center: "",
            header_right: "",
            footer_text: "",
            page_color_hex: "#FFFFFF",
            has_revisions: false,
            lines: [
              {
                paragraph_id: "p0",
                block_index: 0,
                element_type: "SceneHeading",
                kind: "Content",
                text: "INT. STUDIO - DAY",
                spans: [],
                line_slot: 0,
                x_pt: 108,
                y_pt: 72,
                width_pt: 432,
                alignment: "Left",
                scene_number: null,
                revision_mark: null,
                revision_id: null,
                char_start: 0,
                char_end: 17,
              },
              {
                paragraph_id: "p1",
                block_index: 1,
                element_type: "Action",
                kind: "Content",
                text: "First wrapped line of action",
                spans: [],
                line_slot: 2,
                x_pt: 108,
                y_pt: 96,
                width_pt: 432,
                alignment: "Left",
                scene_number: null,
                revision_mark: null,
                revision_id: null,
                char_start: 0,
                char_end: 28,
              },
            ],
          },
          {
            index: 1,
            label: "2",
            header_left: "",
            header_center: "",
            header_right: "2.",
            footer_text: "",
            page_color_hex: "#FFFFFF",
            has_revisions: false,
            lines: [
              {
                paragraph_id: "p2",
                block_index: 2,
                element_type: "Character",
                kind: "Content",
                text: "ELENA",
                spans: [],
                line_slot: 0,
                x_pt: 252,
                y_pt: 72,
                width_pt: 200,
                alignment: "Left",
                scene_number: null,
                revision_mark: null,
                revision_id: null,
                char_start: 0,
                char_end: 5,
              },
            ],
          },
        ],
      };

      const flat = buildFlatVisualLines(mockLayout);
      assertEq(flat.length, 3, "3 visual content lines across 2 pages");
      assertEq(findVisualLineIndex(flat, 0, 10), 0, "line 0 at col 10");

      // Step down from block 0 col 10 -> block 1 col 10
      const step1 = stepVisualCaretLine(flat, 0, 10, 1);
      assertTrue(step1 !== null, "step 1 down");
      assertEq(step1.blockIndex, 1, "crossed into block 1");
      assertEq(step1.offset, 10, "preserved column 10");

      // Step down across page break into short line "ELENA" (len 5) with preferredCol 10 -> clamps to 5, retains preferredCol 10
      const step2 = stepVisualCaretLine(flat, step1.blockIndex, step1.offset, 1, step1.col);
      assertTrue(step2 !== null, "step 2 down across page break");
      assertEq(step2.blockIndex, 2, "crossed into block 2 on page 2");
      assertEq(step2.offset, 5, "clamped to line end 5");
      assertEq(step2.col, 10, "kept preferred column 10");

      // Step back up to block 1 -> restores column 10!
      const stepUp = stepVisualCaretLine(flat, step2.blockIndex, step2.offset, -1, step2.col);
      assertTrue(stepUp !== null, "step back up");
      assertEq(stepUp.blockIndex, 1, "returned to block 1");
      assertEq(stepUp.offset, 10, "restored preferred column 10");
    },
  },
  {
    name: "i18n: all 6 UI languages (EN, IT, ES, FR, DE, PT) have complete non-empty translations",
    run: () => {
      const dicts = getAllI18nDictionaries();
      assertEq(UI_LANGUAGES.length, 6, "6 supported UI languages");
      const enKeys = Object.keys(dicts.en);
      assertTrue(enKeys.length >= 90, "at least 90 i18n keys");
      for (const item of UI_LANGUAGES) {
        assertTrue(isUiLanguage(item.code), `${item.code} is valid UiLanguage`);
        const langDict = dicts[item.code];
        for (const k of enKeys) {
          const val = (langDict as Record<string, string>)[k];
          assertTrue(
            typeof val === "string" && val.trim().length > 0,
            `missing/empty key ${k} in ${item.code}`
          );
        }
      }
      assertEq(t("es", "scriptView"), "Guion", "es scriptView");
      assertEq(t("fr", "scriptView"), "Scénario", "fr scriptView");
      assertEq(t("de", "scriptView"), "Drehbuch", "de scriptView");
      assertEq(t("pt", "scriptView"), "Roteiro", "pt scriptView");
    },
  },
  {
    name: "types: Tab / Shift+Tab cycles cleanly across all screenplay elements without trapping on Parenthetical/Dialogue",
    run: () => {
      const visited: ElementType[] = [];
      let cur: ElementType = "SceneHeading";
      for (let i = 0; i < 7; i++) {
        visited.push(cur);
        cur = nextElementOnTab(cur);
      }
      assertEq(
        visited,
        ["SceneHeading", "Action", "Character", "Parenthetical", "Dialogue", "Transition", "Shot"],
        "forward Tab visits every standard element in order"
      );
      assertEq(cur, "SceneHeading", "wraps back to SceneHeading after Shot");
      assertEq(nextElementOnTab("SceneHeading", true), "Shot", "Shift+Tab wraps backwards from SceneHeading");
      assertEq(nextElementOnTab("Dialogue", true), "Parenthetical", "Shift+Tab steps back from Dialogue to Parenthetical");
    },
  },
  {
    name: "richRuns: UTF-16 DOM offsets with emoji & surrogate-pair boundary safety",
    run: () => {
      // "Hi 🎬 world" -> UTF-16 length: "Hi " (3) + "🎬" (2) + " world" (6) = 11
      const sample = "Hi 🎬 world";
      const startOfWorld = sample.indexOf("world"); // 6 in UTF-16 (not 5 code points!)
      const bolded = toggleRunStyle([plainRun(sample)], "bold", startOfWorld, startOfWorld + 5, null);
      assertEq(bolded.length, 2, "prefix and bolded word after emoji");
      assertEq(bolded[0].text, "Hi 🎬 ", "emoji stays uncorrupted in prefix");
      assertEq(bolded[0].style.bold, false, "prefix unbolded");
      assertEq(bolded[1].text, "world", "exact UTF-16 word selected for bold");
      assertEq(bolded[1].style.bold, true, "target word bolded");

      // Splitting/toggling at a mid-surrogate UTF-16 offset must snap rather than split surrogate pair
      const midEmoji = 4; // inside "🎬" (3..5)
      const [before, after] = splitRunsAt(bolded, midEmoji);
      assertEq(before.map((r) => r.text).join(""), "Hi ", "split snaps left of surrogate pair");
      assertEq(after.map((r) => r.text).join(""), "🎬 world", "surrogate pair remains intact in suffix");

      // Emoji swap sharing high surrogate (🎬 0xD83C 0xDFAC -> 🎥 0xD83C 0xDFA5) must not slice surrogate
      const edited = applyTextEditPreservingStyles(bolded, "Hi 🎥 world", 7);
      assertEq(edited.map((r) => r.text).join(""), "Hi 🎥 world", "new emoji intact");
      assertEq(edited[1].text, "🎥", "replaced emoji gets revision without dangling high surrogate");
      assertEq(edited[1].revision_id, 7, "new emoji marked with active revision");
      assertEq(edited[2].text, " ", "space preserved");
      assertEq(edited[3].text, "world", "trailing styled run preserved");
      assertEq(edited[3].style.bold, true, "trailing bold preserved");

      // Deletion immediately before/after an emoji under active revision must keep surrogate pair intact
      const delBefore = applyTextEditPreservingStyles([plainRun("A🎬B")], "🎬B", 7);
      assertEq(delBefore[0].text, "🎬", "deletion before emoji marks complete surrogate pair");
      assertEq(delBefore[0].revision_id, 7, "emoji marked revised after preceding deletion");
      assertEq(delBefore[1].text, "B", "trailing character keeps original revision");
      assertEq(delBefore[1].revision_id, null, "trailing character stays unrevised");

      const delAfter = applyTextEditPreservingStyles([plainRun("🎬B")], "🎬", 7);
      assertEq(delAfter.length, 1, "deletion after emoji keeps single intact emoji run");
      assertEq(delAfter[0].text, "🎬", "complete surrogate pair preserved after trailing deletion");
      assertEq(delAfter[0].revision_id, 7, "emoji marked revised after trailing deletion");
    },
  },
  {
    name: "timelineUtils: computes eighths, INT/EXT multilingual tags, acts, beats, and character pacing gaps",
    run: () => {
      assertEq(parseLengthEighths("1 3/8", 10, 54), 11, "parses mixed cinema eighths");
      assertEq(parseLengthEighths("4/8", 10, 54), 4, "parses fractional eighths");
      assertEq(parseLengthEighths("", 54, 54), 8, "falls back to totalLines / maxLinesPerPage");
      assertEq(formatEighths(11), "1 3/8", "formats mixed eighths");
      assertEq(formatEighths(8), "1", "formats whole pages");
      assertEq(formatEighths(3), "3/8", "formats sub-page eighths");
      assertEq(formatMinutesLabel(1.5), "1:30", "formats minutes:seconds");
      assertEq(formatMinutesLabel(65), "1:05:00", "formats hours:minutes:seconds");

      assertEq(classifySceneHeading("INT. CAFFÈ ROMA - NOTTE"), { setting: "INT", timeOfDay: "NIGHT" }, "Italian INT NIGHT");
      assertEq(classifySceneHeading("EXT. ROOFTOP - DAY"), { setting: "EXT", timeOfDay: "DAY" }, "English EXT DAY");
      assertEq(classifySceneHeading("INT./EXT. CAR - ALBA"), { setting: "INT/EXT", timeOfDay: "DAWN_DUSK" }, "INT/EXT DAWN");

      const makePara = (id: string, element_type: ElementType, text: string, color?: string) => ({
        kind: "Paragraph" as const,
        data: {
          id,
          element_type,
          runs: [plainRun(text)],
          starts_new_page: false,
          alignment_override: null,
          space_before_override: null,
          left_indent_override: null,
          right_indent_override: null,
          revision_id: null,
          scene_properties: color
            ? { number: null, title: null, color, omitted: false }
            : null,
          locked_page_break: null,
          notes: [],
          alternates: [],
          active_alternate: 0,
        },
      });

      const doc = {
        blocks: [
          makePara("s1", "SceneHeading", "INT. LAB - DAY", "#3B82F6"),
          makePara("a1", "Action", "Elena checks the prototype carefully."),
          makePara("c1", "Character", "ELENA (V.O.)"),
          makePara("d1", "Dialogue", "It works on the first try."),
          makePara("s2", "SceneHeading", "EXT. STREET - NIGHT"),
          makePara("a2", "Action", "Rain pours over empty asphalt."),
          makePara("s3", "SceneHeading", "INT. ROOFTOP - NIGHT"),
          makePara("c3", "Character", "ELENA"),
          makePara("d3", "Dialogue", "Now we launch."),
        ],
        beats: [
          {
            id: "b1",
            title: "Catalyst",
            body: "Prototype ignites",
            color: "#FFE14D",
            x: 0,
            y: 0,
            width: 220,
            linked_scene_index: 0,
          },
        ],
        character_highlights: { ELENA: "#4DD9FF" },
        outline_groups: [
          {
            id: "act1",
            kind: "act" as const,
            title: "Act I",
            color: "#EF4444",
            start_block_index: 0,
            paragraph_id: "s1",
            collapsed: false,
          },
        ],
      } as unknown as DocumentModel;

      const layout = {
        max_lines_per_page: 54,
        total_pages: 4,
        estimated_minutes: 4,
        pages: [],
        scenes: [
          { index: 0, number: "1", heading: "INT. LAB - DAY", paragraph_id: "s1", block_index: 0, start_page: "1", start_line: 0, total_lines: 54, length_eighths: "1", omitted: false },
          { index: 1, number: "2", heading: "EXT. STREET - NIGHT", paragraph_id: "s2", block_index: 4, start_page: "2", start_line: 0, total_lines: 108, length_eighths: "2", omitted: false },
          { index: 2, number: "3", heading: "INT. ROOFTOP - NIGHT", paragraph_id: "s3", block_index: 6, start_page: "4", start_line: 0, total_lines: 54, length_eighths: "1", omitted: false },
        ],
      } as unknown as LayoutDocument;

      const tm = buildTimelineModel(doc, layout);
      assertEq(tm.scenes.length, 3, "includes all 3 non-omitted scenes");
      assertEq(tm.scenes[0].startPagePos, 0, "scene 1 starts at 0");
      assertEq(tm.scenes[1].startPagePos, 1, "scene 2 starts at page 1");
      assertEq(tm.scenes[2].startPagePos, 3, "scene 3 starts at page 3");
      assertEq(tm.scenes[0].linkedBeats.length, 1, "links beat to scene 0");
      assertEq(tm.scenes[0].sceneColor, "#3B82F6", "preserves scene color");
      assertEq(tm.acts.length, 1, "maps Act I band");
      assertEq(tm.acts[0].durationPages, 4, "Act I spans all 4 pages");
      assertEq(tm.characters.length, 1, "normalizes ELENA (V.O.) and ELENA into one character track");
      assertEq(tm.characters[0].name, "ELENA", "normalized uppercase character name");
      assertEq(tm.characters[0].highlightColor, "#4DD9FF", "links Cast Highlight color");
      assertEq(tm.characters[0].longestGapPages, 2, "detects 2-page gap across scene 2");
      assertEq(tm.stats.intCount, 2, "counts INT scenes");
      assertEq(tm.stats.extCount, 1, "counts EXT scenes");
      assertEq(tm.stats.nightCount, 2, "counts NIGHT scenes");
    },
  },
];
