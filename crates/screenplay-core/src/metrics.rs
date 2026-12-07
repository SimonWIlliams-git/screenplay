use crate::model::{FontProfile, PageLayout, TextRun, TextStyle};
use serde::{Deserialize, Serialize};

pub const PT_PER_INCH: f64 = 72.0;

/// Deterministic character advance width in points for 12pt screenplay Courier.
pub fn char_width_pt(layout: &PageLayout, font_size_pt: f64) -> f64 {
    let base_12pt = if let Some(custom) = layout.custom_char_width_pt.filter(|v| v.is_finite()) {
        custom.clamp(2.0, 36.0)
    } else {
        match layout.font_profile {
            // Empirically calibrated against Final Draft 13 real PDF output:
            // Fits 61 chars on a 6.00" Action line (432/7.06 = 61.18) and 35 chars on a 3.50" Dialogue line (252/7.06 = 35.69).
            FontProfile::CourierFinalDraftCalibrated => 7.06,
            // Courier Prime (SIL OFL) exact em advance = 0.5996 * 12 pt.
            FontProfile::CourierPrime => 7.1952,
            // Strict 10 CPI typewriter pitch = 72 / 10 = 7.20 pt.
            FontProfile::StrictTypewriter10Cpi => 7.20,
        }
    };
    let safe_size = if font_size_pt.is_finite() {
        font_size_pt.clamp(4.0, 72.0)
    } else {
        12.0
    };
    base_12pt * (safe_size / 12.0)
}

/// Deterministic vertical line height in points for the active LineSpacingMode.
pub fn line_height_pt(layout: &PageLayout) -> f64 {
    layout.line_spacing_mode.line_height_pt()
}

/// Maximum printable body lines on a single page between top and bottom margins.
pub fn max_lines_per_page(layout: &PageLayout) -> usize {
    if let Some(ov) = layout.max_lines_override {
        return ov.clamp(20, 200);
    }
    let h = if layout.page_height_in.is_finite() {
        layout.page_height_in.clamp(3.0, 36.0)
    } else {
        11.0
    };
    let tm = if layout.top_margin_in.is_finite() {
        layout.top_margin_in.clamp(0.0, 6.0)
    } else {
        1.0
    };
    let bm = if layout.bottom_margin_in.is_finite() {
        layout.bottom_margin_in.clamp(0.0, 6.0)
    } else {
        1.0
    };
    let body_height_pt = (h - tm - bm).max(1.0) * PT_PER_INCH;
    let lh = line_height_pt(layout);
    // Standard US Letter (11" - 1" - 1" = 9" = 648 pt) / 12 pt = 54.0 lines (Final Draft Normal = 54 lines).
    ((body_height_pt / lh + 1e-6).floor() as usize).clamp(10, 200)
}

/// A styled text fragment inside a single wrapped line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WrappedSpan {
    pub text: String,
    pub style: TextStyle,
    pub revision_id: Option<u32>,
}

/// A single wrapped visual line produced from a Paragraph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WrappedLine {
    pub text: String,
    pub spans: Vec<WrappedSpan>,
    pub left_in: f64,
    pub right_in: f64,
    pub has_revision: bool,
    pub revision_id: Option<u32>,
    #[serde(default)]
    pub char_start: usize,
    #[serde(default)]
    pub char_end: usize,
}

/// Computes how many monospaced characters fit in `width_in` inches.
pub fn max_chars_for_width(layout: &PageLayout, width_in: f64, font_size_pt: f64) -> usize {
    let cw = char_width_pt(layout, font_size_pt);
    let width_pt = (width_in * PT_PER_INCH).max(cw);
    // Slight epsilon avoids floating point edge-case truncation (e.g. 59.999999 -> 60).
    ((width_pt / cw) + 1e-6).floor().max(1.0) as usize
}

#[derive(Clone, Copy)]
struct StyledChar {
    ch: char,
    style: TextStyle,
    revision_id: Option<u32>,
    /// UTF-16 code unit offset in original paragraph plain text (matches JS selection indices!).
    src_start: usize,
    src_end: usize,
}

/// Deterministic word wrapper matching Final Draft screenplay wrapping:
/// - Preserves inline styles (`Bold`, `Italic`, `Underline`, `AllCaps`) and `revision_id`
/// - Respects explicit `\n` line breaks
/// - Supports `first_indent_in` (crucial for Parenthetical `-0.10"`)
/// - Wraps at whitespace or hyphens, falling back to hard wrap for extra-long unbroken tokens.
#[allow(clippy::too_many_arguments)]
pub fn wrap_runs(
    runs: &[TextRun],
    default_style: &TextStyle,
    left_in: f64,
    right_in: f64,
    first_indent_in: f64,
    layout: &PageLayout,
    font_size_pt: f64,
    paragraph_revision_id: Option<u32>,
) -> Vec<WrappedLine> {
    let est_chars: usize = runs.iter().map(|r| r.text.len()).sum();
    let mut chars: Vec<StyledChar> = Vec::with_capacity(est_chars);
    let mut utf16_pos = 0usize;
    let eff_para_rev = paragraph_revision_id.filter(|&id| id > 0);
    for run in runs {
        let mut st = *default_style;
        st.bold |= run.style.bold;
        st.italic |= run.style.italic;
        st.underline |= run.style.underline;
        st.all_caps |= run.style.all_caps;
        st.strikethrough |= run.style.strikethrough;
        let rev = run.revision_id.filter(|&id| id > 0).or(eff_para_rev);

        if st.all_caps {
            for ch in run.text.chars() {
                let u16_len = ch.len_utf16();
                let s0 = utf16_pos;
                let s1 = utf16_pos + u16_len;
                utf16_pos = s1;
                for up in ch.to_uppercase() {
                    chars.push(StyledChar {
                        ch: up,
                        style: st,
                        revision_id: rev,
                        src_start: s0,
                        src_end: s1,
                    });
                }
            }
        } else {
            for ch in run.text.chars() {
                let u16_len = ch.len_utf16();
                let s0 = utf16_pos;
                let s1 = utf16_pos + u16_len;
                utf16_pos = s1;
                chars.push(StyledChar {
                    ch,
                    style: st,
                    revision_id: rev,
                    src_start: s0,
                    src_end: s1,
                });
            }
        }
    }

    if chars.is_empty() {
        return vec![WrappedLine {
            text: String::new(),
            spans: Vec::new(),
            left_in: left_in + first_indent_in,
            right_in,
            has_revision: eff_para_rev.is_some(),
            revision_id: eff_para_rev,
            char_start: 0,
            char_end: 0,
        }];
    }

    let mut out: Vec<WrappedLine> = Vec::new();
    let mut line_index: usize = 0;

    // Split on explicit hard newlines first (zero intermediate Vec allocation)
    for seg in chars.split(|c| c.ch == '\n') {
        if seg.is_empty() {
            let l_in = if line_index == 0 {
                left_in + first_indent_in
            } else {
                left_in
            };
            let prev_end = out.last().map(|l| l.char_end).unwrap_or(0);
            out.push(WrappedLine {
                text: String::new(),
                spans: Vec::new(),
                left_in: l_in,
                right_in,
                has_revision: eff_para_rev.is_some(),
                revision_id: eff_para_rev,
                char_start: prev_end,
                char_end: prev_end,
            });
            line_index += 1;
            continue;
        }

        let mut start = 0;
        while start < seg.len() {
            let l_in = if line_index == 0 {
                left_in + first_indent_in
            } else {
                left_in
            };
            let max_chars = max_chars_for_width(layout, (right_in - l_in).max(0.5), font_size_pt);
            let remaining = seg.len() - start;

            if remaining <= max_chars {
                out.push(build_wrapped_line(&seg[start..], l_in, right_in));
                line_index += 1;
                break;
            }

            // Final Draft 13 allows a trailing hyphen `-` to hang 1 char past `max_chars` (e.g. `set-` at col 62 or `Khan -` at col 36).
            if remaining == max_chars + 1 && seg[start + max_chars].ch == '-' {
                out.push(build_wrapped_line(&seg[start..], l_in, right_in));
                line_index += 1;
                break;
            }
            if start + max_chars < seg.len()
                && seg[start + max_chars].ch == '-'
                && (start + max_chars + 1 >= seg.len()
                    || seg[start + max_chars + 1].ch == ' '
                    || seg[start + max_chars + 1].ch.is_alphabetic())
                && seg[start + max_chars - 1].ch != '-'
            {
                let end = start + max_chars + 1;
                out.push(build_wrapped_line(&seg[start..end], l_in, right_in));
                line_index += 1;
                start = end;
                while start < seg.len() && seg[start].ch == ' ' {
                    start += 1;
                }
                continue;
            }

            // Look backward from `start + max_chars` for a space or hyphen break point
            let limit = start + max_chars;
            let mut break_at: Option<usize> = None;
            let mut skip_space = false;

            for i in (start + 1..=limit).rev() {
                let c = seg[i].ch;
                if c == ' ' || c == '\t' {
                    break_at = Some(i);
                    skip_space = true;
                    break;
                }
                // Break right AFTER a hyphen if it fits on the line
                if i < limit && seg[i - 1].ch == '-' && c != '-' {
                    break_at = Some(i);
                    skip_space = false;
                    break;
                }
            }

            let end = break_at.unwrap_or(limit);
            // Trim trailing spaces on the wrapped line
            let mut visual_end = end;
            while visual_end > start && seg[visual_end - 1].ch == ' ' {
                visual_end -= 1;
            }
            out.push(build_wrapped_line(&seg[start..visual_end], l_in, right_in));
            line_index += 1;

            start = end;
            if skip_space {
                while start < seg.len() && seg[start].ch == ' ' {
                    start += 1;
                }
            }
        }
    }

    out
}

fn build_wrapped_line(slice: &[StyledChar], left_in: f64, right_in: f64) -> WrappedLine {
    let mut text = String::with_capacity(slice.len());
    let mut spans: Vec<WrappedSpan> = Vec::with_capacity(1);
    let mut line_rev: Option<u32> = None;

    for (idx, sc) in slice.iter().enumerate() {
        text.push(sc.ch);
        if let Some(id) = sc.revision_id.filter(|&id| id > 0) {
            line_rev = Some(line_rev.map_or(id, |prev| prev.max(id)));
        }
        if let Some(last) = spans.last_mut() {
            if last.style == sc.style && last.revision_id == sc.revision_id {
                last.text.push(sc.ch);
                continue;
            }
        }
        let mut span_text = String::with_capacity(slice.len() - idx);
        span_text.push(sc.ch);
        spans.push(WrappedSpan {
            text: span_text,
            style: sc.style,
            revision_id: sc.revision_id,
        });
    }

    let char_start = slice.first().map(|c| c.src_start).unwrap_or(0);
    let char_end = slice.last().map(|c| c.src_end).unwrap_or(char_start);
    WrappedLine {
        text,
        spans,
        left_in,
        right_in,
        has_revision: line_rev.is_some(),
        revision_id: line_rev,
        char_start,
        char_end,
    }
}

/// Checks if a wrapped line ends cleanly at a sentence boundary
/// (for Final Draft's `BreakDialogueAndActionAtSentences` rule).
pub fn ends_sentence(line: &str) -> bool {
    let t = line.trim_end();
    if t.is_empty() {
        return false;
    }
    let stripped = t.trim_end_matches(['"', '\'', ')', ']', '”', '’']);
    stripped.ends_with('.')
        || stripped.ends_with('!')
        || stripped.ends_with('?')
        || stripped.ends_with("--")
        || stripped.ends_with('—')
}

/// Chooses the optimal line count to keep on the current page when splitting a multi-line
/// Dialogue or Action block across a page boundary.
/// Returns `Some(split_count)` if a valid split exists respecting `min_before` and `min_after`,
/// or `None` if the whole block should move to the next page.
pub fn choose_split_point(
    lines: &[WrappedLine],
    available_lines: usize,
    min_before: usize,
    min_after: usize,
    prefer_sentences: bool,
) -> Option<usize> {
    let min_before = min_before.max(1);
    let total = lines.len();
    if total < min_before + min_after || available_lines < min_before {
        return None;
    }
    let max_on_current = available_lines.min(total - min_after);
    if max_on_current < min_before {
        return None;
    }

    if prefer_sentences {
        // Walk backwards from `max_on_current` down to `min_before` to find the latest sentence end.
        for count in (min_before..=max_on_current).rev() {
            if ends_sentence(&lines[count - 1].text) {
                return Some(count);
            }
        }
    }

    Some(max_on_current)
}

/// True Final Draft 13 `BreakDialogueAndActionAtSentences` mid-line sentence splitter.
/// Given a paragraph's runs and `available_lines` on the current page:
/// wraps the runs, inspects up to `available_lines` lines, finds the latest sentence boundary
/// (`. `, `! `, `? `, or end of line ending in `.`/`!`/`?`) inside those lines (respecting `min_before`),
/// splits the raw `TextRun`s cleanly right after that sentence punctuation, and re-wraps the left & right parts!
fn is_common_abbreviation(chars: &[char]) -> bool {
    if chars.len() < 2 || chars.len() > 3 || !chars.iter().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let mut buf = [0u8; 3];
    for (i, &c) in chars.iter().enumerate() {
        buf[i] = (c as u8).to_ascii_uppercase();
    }
    matches!(
        &buf[..chars.len()],
        b"MR" | b"MRS" | b"MS" | b"DR" | b"ST" | b"SR" | b"JR"
    )
}

#[allow(clippy::too_many_arguments)]
pub fn split_runs_at_sentence(
    runs: &[TextRun],
    default_style: &TextStyle,
    left_in: f64,
    right_in: f64,
    first_indent_in: f64,
    layout: &PageLayout,
    font_size_pt: f64,
    paragraph_revision_id: Option<u32>,
    available_lines: usize,
    min_before: usize,
    min_after: usize,
    allow_ellipsis: bool,
) -> Option<(Vec<WrappedLine>, Vec<TextRun>, Vec<WrappedLine>)> {
    split_runs_at_sentence_with_wrapped(
        runs,
        None,
        default_style,
        left_in,
        right_in,
        first_indent_in,
        layout,
        font_size_pt,
        paragraph_revision_id,
        available_lines,
        min_before,
        min_after,
        allow_ellipsis,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn split_runs_at_sentence_with_wrapped(
    runs: &[TextRun],
    prewrapped: Option<&[WrappedLine]>,
    default_style: &TextStyle,
    left_in: f64,
    right_in: f64,
    first_indent_in: f64,
    layout: &PageLayout,
    font_size_pt: f64,
    paragraph_revision_id: Option<u32>,
    available_lines: usize,
    min_before: usize,
    min_after: usize,
    allow_ellipsis: bool,
) -> Option<(Vec<WrappedLine>, Vec<TextRun>, Vec<WrappedLine>)> {
    let min_before = min_before.max(1);
    if available_lines < min_before {
        return None;
    }

    // Reuse caller's already-wrapped lines whenever available to avoid redundant full re-wrapping
    let owned_wrapped;
    let wrapped: &[WrappedLine] = match prewrapped {
        Some(w) => w,
        None => {
            owned_wrapped = wrap_runs(
                runs,
                default_style,
                left_in,
                right_in,
                first_indent_in,
                layout,
                font_size_pt,
                paragraph_revision_id,
            );
            &owned_wrapped
        }
    };
    if wrapped.len() <= available_lines {
        return None;
    }

    // Flatten runs into plain characters so we can map character offsets accurately
    let total_bytes: usize = runs.iter().map(|r| r.text.len()).sum();
    let mut chars: Vec<char> = Vec::with_capacity(total_bytes);
    for r in runs {
        chars.extend(r.text.chars());
    }
    if chars.is_empty() {
        return None;
    }

    // Compute approximate character boundary corresponding to the end of `available_lines`
    let mut line_char_ends: Vec<usize> = Vec::with_capacity(wrapped.len());
    let mut pos = 0usize;
    for wl in wrapped {
        while pos < chars.len() && (chars[pos] == ' ' || chars[pos] == '\t' || chars[pos] == '\n') {
            pos += 1;
        }
        let wl_len = wl.text.chars().count();
        pos = (pos + wl_len).min(chars.len());
        line_char_ends.push(pos);
    }

    let min_char_end = if min_before <= 1 {
        1
    } else {
        line_char_ends
            .get(min_before - 2)
            .copied()
            .unwrap_or(1)
            .max(1)
    };
    let max_lines_before = available_lines.min(wrapped.len().saturating_sub(min_after));
    if max_lines_before < min_before {
        return None;
    }
    let max_char_end = *line_char_ends.get(max_lines_before - 1)?;
    let first_alnum = chars.iter().position(|c| c.is_alphanumeric());

    // Scan backward from `max_char_end` down to `min_char_end`, trying each sentence boundary
    // until one satisfies BOTH `left_wrapped.len() in min_before..=available_lines` AND `right_wrapped.len() >= min_after`!
    for idx in (min_char_end..=max_char_end).rev() {
        if idx == 0 || idx >= chars.len() {
            continue;
        }
        if chars[idx] != ' ' && chars[idx] != '\n' {
            continue;
        }
        let mut prev = idx - 1;
        while prev > 0 && matches!(chars[prev], '"' | '\'' | ')' | ']' | '”' | '’') {
            prev -= 1;
        }
        let punct = chars[prev];
        if !matches!(punct, '.' | '!' | '?' | ';') {
            continue;
        }
        // Never split on leading ellipsis/punctuation before any real word
        if first_alnum.is_none_or(|fa| fa >= prev) {
            continue;
        }
        // Avoid splitting after common abbreviations like "Mr.", "Mrs.", "Dr.", "St."
        // Require a word boundary before the abbreviation so words ending in -st./-ms.
        // ("fast.", "last.", "just.", "arms.", "dreams.") still split cleanly!
        if punct == '.' {
            let mut tok_start = prev;
            while tok_start > 0 && chars[tok_start - 1].is_alphabetic() {
                tok_start -= 1;
            }
            if is_common_abbreviation(&chars[tok_start..prev]) {
                continue;
            }
        }
        if punct == '.'
            && prev > 0
            && chars[prev - 1] == '.'
            && (!allow_ellipsis || chars.get(prev + 1) == Some(&'.'))
        {
            continue;
        }
        let next_non_ws = chars[idx + 1..].iter().find(|&&c| c != ' ' && c != '\t');
        if matches!(next_non_ws, Some('\u{2013}' | '\u{2014}'))
            || (punct == '.' && next_non_ws == Some(&'-'))
        {
            continue;
        }

        let (left_runs, mut right_runs) = slice_runs_at_char(runs, idx);
        trim_leading_whitespace_runs(&mut right_runs);
        if right_runs.iter().all(|r| r.text.trim().is_empty()) {
            continue;
        }

        let left_wrapped = wrap_runs(
            &left_runs,
            default_style,
            left_in,
            right_in,
            first_indent_in,
            layout,
            font_size_pt,
            paragraph_revision_id,
        );
        if left_wrapped.len() < min_before {
            break;
        }
        if left_wrapped.len() > available_lines {
            continue;
        }

        let right_wrapped = wrap_runs(
            &right_runs,
            default_style,
            left_in,
            right_in,
            first_indent_in,
            layout,
            font_size_pt,
            paragraph_revision_id,
        );
        if right_wrapped.len() < min_after {
            continue;
        }

        return Some((left_wrapped, right_runs, right_wrapped));
    }

    None
}

fn slice_runs_at_char(runs: &[TextRun], char_idx: usize) -> (Vec<TextRun>, Vec<TextRun>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut remaining = char_idx;

    for run in runs {
        let len = run.text.chars().count();
        if remaining == 0 {
            right.push(run.clone());
        } else if len <= remaining {
            left.push(run.clone());
            remaining -= len;
        } else {
            let byte_pos = run
                .text
                .char_indices()
                .nth(remaining)
                .map(|(b, _)| b)
                .unwrap_or(run.text.len());
            let mut l = run.clone();
            l.text = run.text[..byte_pos].to_string();
            let mut r = run.clone();
            r.text = run.text[byte_pos..].to_string();
            if !l.text.is_empty() {
                left.push(l);
            }
            if !r.text.is_empty() {
                right.push(r);
            }
            remaining = 0;
        }
    }
    (left, right)
}

fn trim_leading_whitespace_runs(runs: &mut Vec<TextRun>) {
    for run in runs.iter_mut() {
        let trimmed = run.text.trim_start();
        if trimmed.len() != run.text.len() {
            run.text = trimmed.to_string();
        }
        if !run.text.is_empty() {
            break;
        }
    }
    runs.retain(|r| !r.text.is_empty());
}
