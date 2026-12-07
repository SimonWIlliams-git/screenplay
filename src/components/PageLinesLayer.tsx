import React from "react";
import { LayoutPage, PositionedLine } from "../types";
import type { PaperTheme } from "./PageEditor";

export interface PageNotePin {
  blockIndex: number;
  yPt: number;
  count: number;
  color: string;
}

export interface BlockTagMark {
  text: string;
  lower: string;
  color: string;
  category: string;
}

export interface NormalizedCrossSel {
  sb: number;
  so: number;
  eb: number;
  eo: number;
}

import { sanitizeHexColor } from "./ColorPickerDropdown";

export function revisionColorForPaper(hex: string, paperTheme: PaperTheme): string {
  const safeHex = sanitizeHexColor(hex, "#3B82F6")!;
  if (paperTheme !== "night") return safeHex;
  const clean = safeHex.slice(1);
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  // Blend dark print ink 54% toward white so it stays vivid and readable on dark night paper
  const lift = (v: number) => Math.min(255, Math.round(v + (255 - v) * 0.54));
  return `rgb(${lift(r)}, ${lift(g)}, ${lift(b)})`;
}

interface PageLinesLayerProps {
  page: LayoutPage;
  scale: number;
  pageWidthPt: number;
  pageWidthPx: number;
  headerMarginPt: number;
  footerMarginPt: number;
  fontSizePx: number;
  lineHeightPx: number;
  charWidthPx: number;
  paperTheme: PaperTheme;
  paperTextColor: string;
  sceneNumbersLeft: boolean;
  sceneNumbersRight: boolean;
  characterHighlights: Record<string, string> | undefined;
  revisionTextColors: Record<number, string> | null;
  selectedBlockOnThisPage: number | null;
  isInlineHostedOnThisPage: boolean;
  multiSelectOnThisPage: [number, number] | null;
  crossSelectionOnThisPage: NormalizedCrossSel | null;
  searchFocusOnThisPage: number | null;
  queryLower: string;
  tagsByBlock: Map<number, BlockTagMark[]>;
  notePins: PageNotePin[];
  onLineMouseDown: (e: React.MouseEvent, line: PositionedLine) => void;
  onLineClick: (e: React.MouseEvent, line: PositionedLine) => void;
  onLineContextMenu: (e: React.MouseEvent, line: PositionedLine) => void;
  onOpenNotesForBlock: (blockIndex: number) => void;
}

function areNotePinsEqual(a: PageNotePin[], b: PageNotePin[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (
      a[i].blockIndex !== b[i].blockIndex ||
      a[i].yPt !== b[i].yPt ||
      a[i].count !== b[i].count ||
      a[i].color !== b[i].color
    ) {
      return false;
    }
  }
  return true;
}

function arePageLinesLayerPropsEqual(
  prev: PageLinesLayerProps,
  next: PageLinesLayerProps
): boolean {
  const keys = Object.keys(next) as (keyof PageLinesLayerProps)[];
  for (let i = 0; i < keys.length; i++) {
    const k = keys[i];
    if (k === "notePins") {
      if (!areNotePinsEqual(prev.notePins, next.notePins)) return false;
    } else if (!Object.is(prev[k], next[k])) {
      return false;
    }
  }
  return true;
}

function renderHighlightedTextPure(
  text: string,
  blockIndex: number | undefined,
  queryLower: string,
  tagsByBlock: Map<number, BlockTagMark[]>
): React.ReactNode {
  const blockTags = blockIndex !== undefined ? tagsByBlock.get(blockIndex) : undefined;
  if (!queryLower && (!blockTags || blockTags.length === 0)) return text;

  const lower = text.toLowerCase();
  type MarkSpan = {
    start: number;
    end: number;
    kind: "search" | "tag";
    color?: string;
    title?: string;
  };
  const marks: MarkSpan[] = [];
  if (queryLower) {
    let cur = 0;
    let idx = lower.indexOf(queryLower, cur);
    while (idx !== -1) {
      marks.push({ start: idx, end: idx + queryLower.length, kind: "search" });
      cur = idx + queryLower.length;
      idx = lower.indexOf(queryLower, cur);
    }
  }
  if (blockTags) {
    for (const tg of blockTags) {
      let cur = 0;
      let idx = lower.indexOf(tg.lower, cur);
      while (idx !== -1) {
        marks.push({
          start: idx,
          end: idx + tg.lower.length,
          kind: "tag",
          color: tg.color,
          title: `[${tg.category}] ${tg.text}`,
        });
        cur = idx + tg.lower.length;
        idx = lower.indexOf(tg.lower, cur);
      }
    }
  }
  if (marks.length === 0) return text;
  marks.sort((a, b) => a.start - b.start || (a.kind === "search" ? -1 : 1));

  const parts: React.ReactNode[] = [];
  let cursor = 0;
  let key = 0;
  for (const m of marks) {
    if (m.start < cursor) continue;
    if (m.start > cursor) parts.push(text.slice(cursor, m.start));
    if (m.kind === "search") {
      parts.push(
        <mark key={key++} className="search-hit">
          {text.slice(m.start, m.end)}
        </mark>
      );
    } else {
      parts.push(
        <span
          key={key++}
          title={m.title}
          style={{
            borderBottom: `2px solid ${m.color}`,
            backgroundColor: `${m.color}22`,
            borderRadius: 2,
          }}
        >
          {text.slice(m.start, m.end)}
        </span>
      );
    }
    cursor = m.end;
  }
  if (cursor < text.length) parts.push(text.slice(cursor));
  return parts;
}

/**
 * Memoized single-page content layer: because `applyLayoutDelta` preserves exact object identity
 * for unchanged pages, typing on Page 42 ONLY reconciles Page 42 and completely skips all other
 * visible pages in the viewport!
 */
export const PageLinesLayer: React.FC<PageLinesLayerProps> = React.memo(
  ({
    page,
    scale,
    pageWidthPt,
    pageWidthPx,
    headerMarginPt,
    footerMarginPt,
    fontSizePx,
    lineHeightPx,
    charWidthPx,
    paperTheme,
    paperTextColor,
    sceneNumbersLeft,
    sceneNumbersRight,
    characterHighlights,
    revisionTextColors,
    selectedBlockOnThisPage,
    isInlineHostedOnThisPage,
    multiSelectOnThisPage,
    crossSelectionOnThisPage,
    searchFocusOnThisPage,
    queryLower,
    tagsByBlock,
    notePins,
    onLineMouseDown,
    onLineClick,
    onLineContextMenu,
    onOpenNotesForBlock,
  }) => {
    let activeSpeaker = "";
    let activeDualLeft = "";
    let activeDualRight = "";
    let activeDualBlock: number | null = null;
    const multiLo = multiSelectOnThisPage
      ? Math.min(multiSelectOnThisPage[0], multiSelectOnThisPage[1])
      : -1;
    const multiHi = multiSelectOnThisPage
      ? Math.max(multiSelectOnThisPage[0], multiSelectOnThisPage[1])
      : -1;

    return (
      <>
        {/* Header */}
        {page.header_left && (
          <div
            className="page-header-left"
            style={{
              left: 1.5 * 72 * scale,
              top: headerMarginPt * scale,
              fontSize: fontSizePx,
              lineHeight: `${lineHeightPx}px`,
              color: paperTextColor,
            }}
          >
            {page.header_left}
          </div>
        )}
        {page.header_center && (
          <div
            className="page-header-center"
            style={{
              left: pageWidthPx / 2,
              top: headerMarginPt * scale,
              fontSize: fontSizePx,
              lineHeight: `${lineHeightPx}px`,
              color: paperTextColor,
            }}
          >
            {page.header_center}
          </div>
        )}
        {page.header_right && (
          <div
            className="page-header-right"
            style={{
              right: (pageWidthPt - 7.5 * 72) * scale,
              top: headerMarginPt * scale,
              fontSize: fontSizePx,
              lineHeight: `${lineHeightPx}px`,
              color: paperTextColor,
            }}
          >
            {page.header_right}
          </div>
        )}

        {/* Footer */}
        {page.footer_text && (
          <div
            className="page-footer"
            style={{
              left: 1.5 * 72 * scale,
              bottom: footerMarginPt * scale,
              fontSize: fontSizePx,
              lineHeight: `${lineHeightPx}px`,
              color: paperTextColor,
            }}
          >
            {page.footer_text}
          </div>
        )}

        {/* Exact Rust-Positioned Lines */}
        {page.lines.map((line, li) => {
          const isSynthetic =
            line.kind === "DialogueMore" ||
            line.kind === "DialogueContdHeader" ||
            line.kind === "SceneContinuedBottom" ||
            line.kind === "SceneContinuedTop";
          let lineSpeaker = "";
          if (line.kind === "DualDialogueLeft") {
            if (activeDualBlock !== line.block_index) {
              activeDualBlock = line.block_index;
              activeDualLeft = "";
              activeDualRight = "";
              activeSpeaker = "";
            }
            if (line.element_type === "Character") {
              activeDualLeft = line.text.split("(")[0].trim().toUpperCase();
            }
            lineSpeaker = activeDualLeft;
          } else if (line.kind === "DualDialogueRight") {
            if (activeDualBlock !== line.block_index) {
              activeDualBlock = line.block_index;
              activeDualLeft = "";
              activeDualRight = "";
              activeSpeaker = "";
            }
            if (line.element_type === "Character") {
              activeDualRight = line.text.split("(")[0].trim().toUpperCase();
            }
            lineSpeaker = activeDualRight;
          } else {
            activeDualBlock = null;
            if (
              line.kind === "DialogueContdHeader" ||
              (line.kind === "Content" && line.element_type === "Character")
            ) {
              activeSpeaker = line.text.split("(")[0].trim().toUpperCase();
            } else if (
              line.kind === "Content" &&
              line.element_type !== "Character" &&
              line.element_type !== "Parenthetical" &&
              line.element_type !== "Dialogue"
            ) {
              activeSpeaker = "";
            }
            lineSpeaker = activeSpeaker;
          }
          const charHighlightColor =
            lineSpeaker &&
            line.kind !== "DialogueMore" &&
            (line.element_type === "Character" ||
              line.element_type === "Parenthetical" ||
              line.element_type === "Dialogue")
              ? characterHighlights?.[lineSpeaker] ?? null
              : null;
          const isSelected =
            !isSynthetic &&
            selectedBlockOnThisPage !== null &&
            line.block_index === selectedBlockOnThisPage;
          const isMultiSelected =
            !isSynthetic &&
            multiSelectOnThisPage !== null &&
            line.block_index >= multiLo &&
            line.block_index <= multiHi;
          const isInlineHosted = isSelected && isInlineHostedOnThisPage;
          const isSearchFocus =
            !isSynthetic &&
            searchFocusOnThisPage !== null &&
            searchFocusOnThisPage === line.block_index;

          const textAlign: React.CSSProperties["textAlign"] =
            line.alignment === "Right"
              ? "right"
              : line.alignment === "Center"
              ? "center"
              : "left";

          let crossBg: { leftPx: number; widthPx: number } | null = null;
          if (crossSelectionOnThisPage && !isSynthetic && line.kind === "Content") {
            const norm = crossSelectionOnThisPage;
            if (line.block_index >= norm.sb && line.block_index <= norm.eb) {
              const lineStart = line.char_start ?? 0;
              const lineLen = line.text.length;
              const blkLo = line.block_index === norm.sb ? norm.so : 0;
              const blkHi =
                line.block_index === norm.eb ? norm.eo : Number.MAX_SAFE_INTEGER;
              const lo = Math.max(0, Math.min(lineLen, blkLo - lineStart));
              const hi = Math.max(0, Math.min(lineLen, blkHi - lineStart));
              if (
                hi > lo ||
                (lineLen === 0 && line.block_index > norm.sb && line.block_index < norm.eb)
              ) {
                const totalW = lineLen * charWidthPx;
                const baseLeft =
                  line.alignment === "Right"
                    ? Math.max(0, line.width_pt * scale - totalW)
                    : line.alignment === "Center"
                    ? Math.max(0, (line.width_pt * scale - totalW) / 2)
                    : 0;
                crossBg = {
                  leftPx: baseLeft + lo * charWidthPx,
                  widthPx: Math.max((hi - lo) * charWidthPx, charWidthPx * 0.6),
                };
              }
            }
          }

          const revInkRaw =
            revisionTextColors && line.revision_id != null
              ? revisionTextColors[line.revision_id]
              : undefined;
          const lineInkColor = revInkRaw
            ? revisionColorForPaper(revInkRaw, charHighlightColor && paperTheme === "night" ? "white" : paperTheme)
            : charHighlightColor && paperTheme === "night"
            ? "#111111"
            : paperTextColor;
          const revMarkColor = revInkRaw ? revisionColorForPaper(revInkRaw, paperTheme) : undefined;

          return (
            <React.Fragment key={`${page.index}-${li}`}>
              {line.scene_number && sceneNumbersLeft && (
                <div
                  className="margin-scene-num"
                  style={{
                    left: 0.75 * 72 * scale,
                    top: line.y_pt * scale,
                    fontSize: fontSizePx,
                    lineHeight: `${lineHeightPx}px`,
                    color: paperTextColor,
                  }}
                >
                  {line.scene_number}
                </div>
              )}
              {line.scene_number && sceneNumbersRight && (
                <div
                  className="margin-scene-num"
                  style={{
                    left: 7.75 * 72 * scale,
                    top: line.y_pt * scale,
                    fontSize: fontSizePx,
                    lineHeight: `${lineHeightPx}px`,
                    color: paperTextColor,
                  }}
                >
                  {line.scene_number}
                </div>
              )}

              <div
                className={`script-line ${isSelected ? "selected-para" : ""} ${
                  isMultiSelected ? "multi-selected-para" : ""
                } ${isSearchFocus ? "search-active-para" : ""} ${
                  isSynthetic ? "synthetic" : ""
                }`}
                data-block-index={!isSynthetic ? line.block_index : undefined}
                data-char-start={!isSynthetic ? line.char_start ?? 0 : undefined}
                data-line-len={!isSynthetic ? line.text.length : undefined}
                data-align={!isSynthetic ? line.alignment : undefined}
                style={{
                  left: line.x_pt * scale,
                  top: line.y_pt * scale,
                  width: line.width_pt * scale,
                  fontSize: fontSizePx,
                  lineHeight: `${lineHeightPx}px`,
                  height: lineHeightPx,
                  textAlign,
                  color: lineInkColor,
                  backgroundColor: charHighlightColor ?? undefined,
                  opacity: isInlineHosted ? 0.01 : 1,
                }}
                onMouseDown={!isSynthetic ? (e) => onLineMouseDown(e, line) : undefined}
                onClick={!isSynthetic ? (e) => onLineClick(e, line) : undefined}
                onContextMenu={!isSynthetic ? (e) => onLineContextMenu(e, line) : undefined}
              >
                {crossBg && (
                  <span
                    className="cross-sel-bg"
                    style={{ left: crossBg.leftPx, width: crossBg.widthPx }}
                  />
                )}
                {line.spans.length === 1 &&
                !crossBg &&
                !line.spans[0].style.bold &&
                !line.spans[0].style.italic &&
                !line.spans[0].style.underline &&
                !line.spans[0].style.strikethrough &&
                (!revisionTextColors ||
                  (line.spans[0].revision_id ?? line.revision_id) === line.revision_id)
                  ? renderHighlightedTextPure(
                      line.spans[0].text,
                      line.block_index,
                      queryLower,
                      tagsByBlock
                    )
                  : line.spans.length > 0
                  ? line.spans.map((sp, si) => {
                      const spRevId = sp.revision_id ?? line.revision_id;
                      const spRevRaw =
                        revisionTextColors && spRevId != null
                          ? revisionTextColors[spRevId]
                          : undefined;
                      const spanInk = spRevRaw
                        ? revisionColorForPaper(
                            spRevRaw,
                            charHighlightColor && paperTheme === "night" ? "white" : paperTheme
                          )
                        : undefined;
                      const textDeco =
                        sp.style.underline && sp.style.strikethrough
                          ? "underline line-through"
                          : sp.style.underline
                          ? "underline"
                          : sp.style.strikethrough
                          ? "line-through"
                          : undefined;
                      return (
                        <span
                          key={si}
                          style={{
                            position: crossBg ? "relative" : undefined,
                            zIndex: crossBg ? 1 : undefined,
                            color: spanInk,
                            fontWeight: sp.style.bold ? 700 : undefined,
                            fontStyle: sp.style.italic ? "italic" : undefined,
                            textDecoration: textDeco,
                          }}
                        >
                          {renderHighlightedTextPure(
                            sp.text,
                            line.block_index,
                            queryLower,
                            tagsByBlock
                          )}
                        </span>
                      );
                    })
                  : renderHighlightedTextPure(
                      line.text,
                      line.block_index,
                      queryLower,
                      tagsByBlock
                    )}
              </div>

              {line.revision_mark && (
                <div
                  className="margin-rev-mark"
                  style={{
                    left: 7.85 * 72 * scale,
                    top: line.y_pt * scale,
                    fontSize: fontSizePx,
                    lineHeight: `${lineHeightPx}px`,
                    color: revMarkColor,
                  }}
                >
                  {line.revision_mark}
                </div>
              )}
            </React.Fragment>
          );
        })}

        {/* ScriptNote Pins in Right Margin */}
        {notePins.map((pin) => (
          <button
            key={`note-${pin.blockIndex}`}
            className="margin-note-pin"
            style={{
              left: 8.05 * 72 * scale,
              top: pin.yPt * scale,
              backgroundColor: pin.color,
            }}
            title={`${pin.count} ScriptNote(s) — click to view/edit`}
            onClick={() => onOpenNotesForBlock(pin.blockIndex)}
          >
            {pin.count}
          </button>
        ))}
      </>
    );
  },
  arePageLinesLayerPropsEqual
);
