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
  parseMultiLineScreenplayPaste,
  stepVisualCaretLine,
} from "../src/layoutUtils";
import { DocumentModel, ElementType, LayoutDocument, TextRun, UI_LANGUAGES, isUiLanguage, nextElementOnTab, resolveBlockIndex } from "../src/types";
import { getAllI18nDictionaries, t } from "../src/i18n";
import { buildTableReadCues, TABLE_READ_PITCH_CYCLE } from "../src/tableReadUtils";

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
    name: "layoutUtils: parses pasted multi-line screenplay text into typed blocks",
    run: () => {
      const pasted = [
        "INT. CAFFÈ ROMA - NOTTE",
        "Piove forte sui vetri appannati.",
        "MARCO",
        "(sottovoce)",
        "Non avremmo dovuto tornare qui.",
        "CUT TO:",
      ].join("\n");

      const blocks = parseMultiLineScreenplayPaste(pasted);
      assertEq(
        blocks.map((b) => b.element_type),
        ["SceneHeading", "Action", "Character", "Parenthetical", "Dialogue", "Transition"],
        "parsed element types"
      );
      assertEq(blocks[0].text, "INT. CAFFÈ ROMA - NOTTE", "slugline text");
      assertEq(blocks[4].text, "Non avremmo dovuto tornare qui.", "dialogue text");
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
      assertTrue(enKeys.length >= 100, "at least 100 i18n keys");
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
    name: "tableRead: builds cues across Dialogue, DualDialogue, Parentheticals, Action, and skips omitted scenes",
    run: () => {
      const allowedPitches = new Set([0.84, 0.93, 1, 1.06, 1.15]);
      for (const p of TABLE_READ_PITCH_CYCLE) {
        assertTrue(allowedPitches.has(p), `pitch ${p} must match TableReadBar <select> options`);
      }

      const mockDoc = {
        blocks: [
          {
            kind: "Paragraph",
            data: { id: "s1", element_type: "SceneHeading", runs: [plainRun("INT. BAR - NIGHT")] },
          },
          {
            kind: "Paragraph",
            data: { id: "c1", element_type: "Character", runs: [plainRun("José (V.O.)")] },
          },
          {
            kind: "Paragraph",
            data: { id: "p1", element_type: "Parenthetical", runs: [plainRun("(quietly)")] },
          },
          {
            kind: "Paragraph",
            data: { id: "d1", element_type: "Dialogue", runs: [plainRun("Listen closely.")] },
          },
          {
            kind: "DualDialogue",
            data: {
              id: "dual1",
              left: [
                { id: "lc", element_type: "Character", runs: [plainRun("ALICE")] },
                { id: "ld", element_type: "Dialogue", runs: [plainRun("Left line!")] },
              ],
              right: [
                { id: "rc", element_type: "Character", runs: [plainRun("BOB")] },
                { id: "rd", element_type: "Dialogue", runs: [plainRun("Right line!")] },
              ],
            },
          },
          {
            kind: "Paragraph",
            data: {
              id: "s2",
              element_type: "SceneHeading",
              scene_properties: { omitted: true },
              runs: [plainRun("EXT. OMITTED - DAY")],
            },
          },
          {
            kind: "Paragraph",
            data: { id: "c2", element_type: "Character", runs: [plainRun("GHOST")] },
          },
          {
            kind: "Paragraph",
            data: { id: "d2", element_type: "Dialogue", runs: [plainRun("Should not be read.")] },
          },
        ],
      } as unknown as DocumentModel;

      const withAll = buildTableReadCues(mockDoc, true, true);
      assertEq(
        withAll.map((c) => `${c.speaker}:${c.text}`),
        [
          "__NARRATOR__:INT. BAR - NIGHT",
          "JOSÉ:quietly",
          "JOSÉ:Listen closely.",
          "ALICE:Left line!",
          "BOB:Right line!",
        ],
        "cues with action + parentheticals and omitted scene skipped"
      );

      const dialogueOnly = buildTableReadCues(mockDoc, false, false);
      assertEq(
        dialogueOnly.map((c) => `${c.speaker}:${c.text}`),
        ["JOSÉ:Listen closely.", "ALICE:Left line!", "BOB:Right line!"],
        "dialogue-only cues skip action, sluglines, and parentheticals"
      );
    },
  },
];
