//! Word-level visual diff ("Track Changes") engine and Diff PDF generator for Screenplay.
//! Compares a baseline draft against the current screenplay at both paragraph and word levels,
//! producing structured diff entries (Equal, Inserted, Deleted, Modified) and a printable
//! Diff PDF with red strikethrough deletions and blue underlined insertions.

use crate::model::{ContentBlock, Document, ElementType, Paragraph};
use crate::pdf_ttf::EmbeddedCourierFamily;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use std::io::Write;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffTokenKind {
    Equal,
    Insert,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffToken {
    pub kind: DiffTokenKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffEntryKind {
    Equal,
    Inserted,
    Deleted,
    Modified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffEntry {
    pub kind: DiffEntryKind,
    pub element_type: String,
    pub baseline_element_type: Option<String>,
    pub current_block_index: Option<usize>,
    pub baseline_block_index: Option<usize>,
    pub tokens: Vec<DiffToken>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptDiffReport {
    pub baseline_label: String,
    pub added_blocks: usize,
    pub deleted_blocks: usize,
    pub modified_blocks: usize,
    pub unchanged_blocks: usize,
    pub words_added: usize,
    pub words_deleted: usize,
    pub entries: Vec<DiffEntry>,
}

#[derive(Clone)]
struct FlatPara {
    block_index: usize,
    element_type: ElementType,
    text: String,
    norm_key: String,
}

fn flatten_document(doc: &Document) -> Vec<FlatPara> {
    let mut out = Vec::new();
    let mut push_p = |block_index: usize, p: &Paragraph| {
        let text = p.plain_text();
        let trimmed = text.trim();
        let norm_key = format!("{}|{}", p.element_type.to_fdx_name(), trimmed);
        out.push(FlatPara {
            block_index,
            element_type: p.element_type.clone(),
            text,
            norm_key,
        });
    };
    for (bi, blk) in doc.blocks.iter().enumerate() {
        match blk {
            ContentBlock::Paragraph(p) => push_p(bi, p),
            ContentBlock::DualDialogue(dd) => {
                for p in &dd.left {
                    push_p(bi, p);
                }
                for p in &dd.right {
                    push_p(bi, p);
                }
            }
        }
    }
    out
}

/// Tokenize text preserving whitespace runs so word-level diffs reconstruct exact spacing.
fn tokenize_words_and_spaces(s: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let is_ws = bytes[i].is_ascii_whitespace();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() == is_ws {
            i += 1;
        }
        tokens.push(&s[start..i]);
    }
    tokens
}

fn count_words(s: &str) -> usize {
    s.split_whitespace().count()
}

/// Compute a word-level diff between `old_text` and `new_text` via LCS DP.
/// Falls back to whole-line replace only for extraordinarily long strings (>600 tokens).
pub fn diff_words(old_text: &str, new_text: &str) -> Vec<DiffToken> {
    if old_text == new_text {
        return if old_text.is_empty() {
            Vec::new()
        } else {
            vec![DiffToken {
                kind: DiffTokenKind::Equal,
                text: old_text.to_string(),
            }]
        };
    }

    let a = tokenize_words_and_spaces(old_text);
    let b = tokenize_words_and_spaces(new_text);

    if a.len() * b.len() > 250_000 {
        let mut out = Vec::new();
        if !old_text.is_empty() {
            out.push(DiffToken {
                kind: DiffTokenKind::Delete,
                text: old_text.to_string(),
            });
        }
        if !new_text.is_empty() {
            out.push(DiffToken {
                kind: DiffTokenKind::Insert,
                text: new_text.to_string(),
            });
        }
        return out;
    }

    let m = a.len();
    let n = b.len();
    let stride = n + 1;
    let mut dp = vec![0u32; (m + 1) * stride];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i * stride + j] = if a[i] == b[j] {
                dp[(i + 1) * stride + (j + 1)] + 1
            } else {
                dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
            };
        }
    }

    let mut raw: Vec<DiffToken> = Vec::new();
    let mut i = 0;
    let mut j = 0;
    while i < m && j < n {
        if a[i] == b[j] {
            push_merged_token(&mut raw, DiffTokenKind::Equal, a[i]);
            i += 1;
            j += 1;
        } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
            push_merged_token(&mut raw, DiffTokenKind::Delete, a[i]);
            i += 1;
        } else {
            push_merged_token(&mut raw, DiffTokenKind::Insert, b[j]);
            j += 1;
        }
    }
    while i < m {
        push_merged_token(&mut raw, DiffTokenKind::Delete, a[i]);
        i += 1;
    }
    while j < n {
        push_merged_token(&mut raw, DiffTokenKind::Insert, b[j]);
        j += 1;
    }
    raw
}

fn push_merged_token(out: &mut Vec<DiffToken>, kind: DiffTokenKind, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut() {
        if last.kind == kind {
            last.text.push_str(text);
            return;
        }
    }
    out.push(DiffToken {
        kind,
        text: text.to_string(),
    });
}

/// Similarity ratio [0.0..1.0] between two paragraphs based on shared lowercase words.
fn word_overlap_score(a: &str, b: &str) -> f64 {
    let mut counts = std::collections::HashMap::<String, usize>::new();
    let mut wa_len = 0usize;
    for w in a.split_whitespace() {
        wa_len += 1;
        *counts.entry(w.to_lowercase()).or_insert(0) += 1;
    }
    if wa_len == 0 {
        return 0.0;
    }
    let mut wb_len = 0usize;
    let mut shared = 0usize;
    for w in b.split_whitespace() {
        wb_len += 1;
        let lw = w.to_lowercase();
        if let Some(c) = counts.get_mut(&lw) {
            if *c > 0 {
                *c -= 1;
                shared += 1;
            }
        }
    }
    if wb_len == 0 {
        return 0.0;
    }
    (2.0 * shared as f64) / ((wa_len + wb_len) as f64)
}

/// Compute a full visual Track-Changes diff between `baseline` (old) and `current` (new).
/// Uses anchor-based LCS on exact paragraphs (scaling effortlessly to 5,000+ block feature scripts!)
/// and pairs adjacent deleted/inserted blocks inside changed hunks as `Modified` with word-level diffs.
pub fn compute_script_diff(
    current: &Document,
    baseline: &Document,
    baseline_label: impl Into<String>,
) -> ScriptDiffReport {
    let old_p = flatten_document(baseline);
    let new_p = flatten_document(current);

    let anchors = compute_paragraph_anchors(&old_p, &new_p);

    let mut entries = Vec::new();
    let mut prev_old = 0usize;
    let mut prev_new = 0usize;

    let mut all_anchors = anchors;
    all_anchors.push((old_p.len(), new_p.len()));

    for (ao, an) in all_anchors {
        // Emit changed hunk [prev_old..ao) vs [prev_new..an)
        emit_hunk(&old_p[prev_old..ao], &new_p[prev_new..an], &mut entries);

        if ao < old_p.len() && an < new_p.len() {
            let cur = &new_p[an];
            entries.push(DiffEntry {
                kind: DiffEntryKind::Equal,
                element_type: cur.element_type.to_fdx_name().to_string(),
                baseline_element_type: Some(old_p[ao].element_type.to_fdx_name().to_string()),
                current_block_index: Some(cur.block_index),
                baseline_block_index: Some(old_p[ao].block_index),
                tokens: if cur.text.is_empty() {
                    Vec::new()
                } else {
                    vec![DiffToken {
                        kind: DiffTokenKind::Equal,
                        text: cur.text.clone(),
                    }]
                },
            });
        }
        prev_old = ao + 1;
        prev_new = an + 1;
    }

    let mut added_blocks = 0usize;
    let mut deleted_blocks = 0usize;
    let mut modified_blocks = 0usize;
    let mut unchanged_blocks = 0usize;
    let mut words_added = 0usize;
    let mut words_deleted = 0usize;

    for e in &entries {
        match e.kind {
            DiffEntryKind::Equal => unchanged_blocks += 1,
            DiffEntryKind::Inserted => added_blocks += 1,
            DiffEntryKind::Deleted => deleted_blocks += 1,
            DiffEntryKind::Modified => modified_blocks += 1,
        }
        for tok in &e.tokens {
            match tok.kind {
                DiffTokenKind::Insert => words_added += count_words(&tok.text),
                DiffTokenKind::Delete => words_deleted += count_words(&tok.text),
                DiffTokenKind::Equal => {}
            }
        }
    }

    ScriptDiffReport {
        baseline_label: baseline_label.into(),
        added_blocks,
        deleted_blocks,
        modified_blocks,
        unchanged_blocks,
        words_added,
        words_deleted,
        entries,
    }
}

/// Fast Patience/LCS hybrid anchor matcher for paragraph lists of arbitrary length.
fn compute_paragraph_anchors(old_p: &[FlatPara], new_p: &[FlatPara]) -> Vec<(usize, usize)> {
    let m = old_p.len();
    let n = new_p.len();

    // Trim matching prefix & suffix first
    let mut prefix = 0usize;
    while prefix < m && prefix < n && old_p[prefix].norm_key == new_p[prefix].norm_key {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < (m - prefix)
        && suffix < (n - prefix)
        && old_p[m - 1 - suffix].norm_key == new_p[n - 1 - suffix].norm_key
    {
        suffix += 1;
    }

    let mut anchors: Vec<(usize, usize)> = (0..prefix).map(|i| (i, i)).collect();

    let om = m - prefix - suffix;
    let on = n - prefix - suffix;
    if om > 0 && on > 0 {
        if om * on <= 900_000 {
            // Exact flat 1D LCS DP on the middle slice (single allocation, cache-friendly)
            let stride = on + 1;
            let mut dp = vec![0u32; (om + 1) * stride];
            for i in (0..om).rev() {
                let key_i = old_p[prefix + i].norm_key.as_str();
                for j in (0..on).rev() {
                    dp[i * stride + j] = if key_i == new_p[prefix + j].norm_key.as_str() {
                        dp[(i + 1) * stride + (j + 1)] + 1
                    } else {
                        dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
                    };
                }
            }
            let mut i = 0;
            let mut j = 0;
            while i < om && j < on {
                if old_p[prefix + i].norm_key == new_p[prefix + j].norm_key {
                    anchors.push((prefix + i, prefix + j));
                    i += 1;
                    j += 1;
                } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
                    i += 1;
                } else {
                    j += 1;
                }
            }
        } else {
            // Patience LIS on unique lines for huge scripts (>1000 changed paragraphs)
            let mut old_pos = std::collections::HashMap::<&str, (usize, usize)>::new();
            for i in 0..om {
                let k = old_p[prefix + i].norm_key.as_str();
                old_pos
                    .entry(k)
                    .and_modify(|e| e.1 += 1)
                    .or_insert((i, 1));
            }
            let mut new_pos = std::collections::HashMap::<&str, (usize, usize)>::new();
            for j in 0..on {
                let k = new_p[prefix + j].norm_key.as_str();
                new_pos
                    .entry(k)
                    .and_modify(|e| e.1 += 1)
                    .or_insert((j, 1));
            }
            let mut pairs: Vec<(usize, usize)> = Vec::new();
            for i in 0..om {
                let k = old_p[prefix + i].norm_key.as_str();
                if let (Some(&(_, 1)), Some(&(j, 1))) = (old_pos.get(k), new_pos.get(k)) {
                    pairs.push((i, j));
                }
            }
            // LIS on j
            let mut tails: Vec<usize> = Vec::new();
            let mut tail_idx: Vec<usize> = Vec::new();
            let mut prev_link: Vec<Option<usize>> = vec![None; pairs.len()];
            for (idx, &(_, j)) in pairs.iter().enumerate() {
                let pos = tails.binary_search(&j).unwrap_or_else(|e| e);
                if pos == tails.len() {
                    tails.push(j);
                    tail_idx.push(idx);
                } else {
                    tails[pos] = j;
                    tail_idx[pos] = idx;
                }
                if pos > 0 {
                    prev_link[idx] = Some(tail_idx[pos - 1]);
                }
            }
            let mut lis = Vec::new();
            let mut cur = tail_idx.last().copied();
            while let Some(ci) = cur {
                lis.push(pairs[ci]);
                cur = prev_link[ci];
            }
            lis.reverse();
            for (i, j) in lis {
                anchors.push((prefix + i, prefix + j));
            }
        }
    }

    for k in 0..suffix {
        anchors.push((m - suffix + k, n - suffix + k));
    }
    anchors
}

/// Pair up deleted and inserted paragraphs inside a changed hunk as `Modified` when similar,
/// preserving exact order and emitting pure `Deleted` / `Inserted` entries otherwise.
fn emit_hunk(old_slice: &[FlatPara], new_slice: &[FlatPara], out: &mut Vec<DiffEntry>) {
    let mut oi = 0usize;
    let mut ni = 0usize;
    while oi < old_slice.len() && ni < new_slice.len() {
        let o = &old_slice[oi];
        let n = &new_slice[ni];
        let same_type = o.element_type == n.element_type;
        let sim = word_overlap_score(&o.text, &n.text);
        if (same_type && sim >= 0.22) || sim >= 0.45 || (old_slice.len() == 1 && new_slice.len() == 1 && same_type) {
            out.push(DiffEntry {
                kind: DiffEntryKind::Modified,
                element_type: n.element_type.to_fdx_name().to_string(),
                baseline_element_type: Some(o.element_type.to_fdx_name().to_string()),
                current_block_index: Some(n.block_index),
                baseline_block_index: Some(o.block_index),
                tokens: diff_words(&o.text, &n.text),
            });
            oi += 1;
            ni += 1;
        } else {
            // Look ahead 1 slot to see if the next new paragraph matches current old (pure insert)
            if ni + 1 < new_slice.len()
                && word_overlap_score(&o.text, &new_slice[ni + 1].text) >= 0.40
            {
                out.push(DiffEntry {
                    kind: DiffEntryKind::Inserted,
                    element_type: n.element_type.to_fdx_name().to_string(),
                    baseline_element_type: None,
                    current_block_index: Some(n.block_index),
                    baseline_block_index: None,
                    tokens: vec![DiffToken {
                        kind: DiffTokenKind::Insert,
                        text: n.text.clone(),
                    }],
                });
                ni += 1;
            } else {
                out.push(DiffEntry {
                    kind: DiffEntryKind::Deleted,
                    element_type: o.element_type.to_fdx_name().to_string(),
                    baseline_element_type: Some(o.element_type.to_fdx_name().to_string()),
                    current_block_index: None,
                    baseline_block_index: Some(o.block_index),
                    tokens: vec![DiffToken {
                        kind: DiffTokenKind::Delete,
                        text: o.text.clone(),
                    }],
                });
                oi += 1;
            }
        }
    }
    while oi < old_slice.len() {
        let o = &old_slice[oi];
        out.push(DiffEntry {
            kind: DiffEntryKind::Deleted,
            element_type: o.element_type.to_fdx_name().to_string(),
            baseline_element_type: Some(o.element_type.to_fdx_name().to_string()),
            current_block_index: None,
            baseline_block_index: Some(o.block_index),
            tokens: vec![DiffToken {
                kind: DiffTokenKind::Delete,
                text: o.text.clone(),
            }],
        });
        oi += 1;
    }
    while ni < new_slice.len() {
        let n = &new_slice[ni];
        out.push(DiffEntry {
            kind: DiffEntryKind::Inserted,
            element_type: n.element_type.to_fdx_name().to_string(),
            baseline_element_type: None,
            current_block_index: Some(n.block_index),
            baseline_block_index: None,
            tokens: vec![DiffToken {
                kind: DiffTokenKind::Insert,
                text: n.text.clone(),
            }],
        });
        ni += 1;
    }
}

/// Export a clean Track-Changes Diff PDF (red strikethrough for deletions, blue underline for
/// insertions, dark gray for unchanged text) with embedded subsetted TrueType Unicode Courier
/// (falling back to built-in Type1 Courier if system TTF fonts are unavailable).
pub fn export_diff_pdf(
    doc: &Document,
    report: &ScriptDiffReport,
    changes_only: bool,
) -> Result<Vec<u8>, String> {
    let page_w = doc.page_layout.page_width_in * 72.0;
    let page_h = doc.page_layout.page_height_in * 72.0;
    let left_margin = 72.0;
    let right_margin = 60.0;
    let top_margin = 60.0;
    let bottom_margin = 54.0;
    let font_size = 10.0;
    let char_w = 6.0; // Courier 10pt = 6pt per glyph
    let line_h = 13.5;

    use std::fmt::Write as _;

    let filtered: Vec<&DiffEntry> = report
        .entries
        .iter()
        .filter(|e| !changes_only || e.kind != DiffEntryKind::Equal)
        .collect();

    let diff_chars = doc
        .title_page
        .title
        .chars()
        .chain(report.baseline_label.chars())
        .chain(
            filtered
                .iter()
                .flat_map(|e| e.tokens.iter().flat_map(|t| t.text.chars())),
        );
    let mut ttf_family = EmbeddedCourierFamily::load_for_chars(diff_chars);

    let mut page_streams: Vec<String> = Vec::new();
    let mut cur_stream = String::with_capacity(4096);
    let mut cur_y = page_h - top_margin;
    let mut page_num = 1usize;

    let encode_pdf_str = |fam: &mut Option<EmbeddedCourierFamily>, face_idx: usize, text: &str| {
        if let Some(f) = fam.as_mut() {
            f.encode_hex(face_idx, text)
        } else {
            format!("({})", pdf_escape_winansi(text))
        }
    };

    let start_page = |stream: &mut String,
                      pnum: usize,
                      y_out: &mut f64,
                      fam: &mut Option<EmbeddedCourierFamily>| {
        stream.clear();
        let title_str = if doc.title_page.title.trim().is_empty() {
            "Screenplay Diff"
        } else {
            doc.title_page.title.trim()
        };
        let header = format!(
            "SCREENPLAY TRACK CHANGES  |  {}  vs  {}  |  +{} / -{} / ~{} blocks   p.{}",
            title_str,
            report.baseline_label,
            report.added_blocks,
            report.deleted_blocks,
            report.modified_blocks,
            pnum
        );
        let enc_header = encode_pdf_str(fam, 1, &header);
        let _ = writeln!(
            stream,
            "0.42 0.45 0.50 rg BT /F2 8.5 Tf {:.2} {:.2} Td {} Tj ET",
            left_margin,
            page_h - 36.0,
            enc_header
        );
        let _ = writeln!(
            stream,
            "0.82 0.84 0.88 RG 0.6 w {:.2} {:.2} m {:.2} {:.2} l S",
            left_margin,
            page_h - 42.0,
            page_w - right_margin,
            page_h - 42.0
        );
        *y_out = page_h - top_margin;
    };

    start_page(&mut cur_stream, page_num, &mut cur_y, &mut ttf_family);

    for entry in filtered {
        let indent_extra = match entry.element_type.as_str() {
            "Character" => 130.0,
            "Dialogue" => 65.0,
            "Parenthetical" => 95.0,
            "Transition" => 260.0,
            _ => 0.0,
        };
        let x_start = left_margin + indent_extra;
        let max_chars = (((page_w - right_margin - x_start).max(120.0)) / char_w).floor() as usize;

        // Flatten tokens into wrapped visual lines of `(DiffTokenKind, String)` segments
        let mut lines: Vec<Vec<(DiffTokenKind, String)>> = vec![Vec::new()];
        let mut cur_len = 0usize;

        for tok in &entry.tokens {
            for (nl_idx, raw_part) in tok.text.split('\n').enumerate() {
                if nl_idx > 0 {
                    lines.push(Vec::new());
                    cur_len = 0;
                }
                for piece in tokenize_words_and_spaces(raw_part) {
                    let piece_len = piece.chars().count();
                    if cur_len > 0 && cur_len + piece_len > max_chars && !piece.trim().is_empty() {
                        lines.push(Vec::new());
                        cur_len = 0;
                    }
                    let trimmed_piece = if cur_len == 0 {
                        piece.trim_start()
                    } else {
                        piece
                    };
                    if trimmed_piece.is_empty() {
                        continue;
                    }
                    if let Some(line) = lines.last_mut() {
                        if let Some(last_seg) = line.last_mut() {
                            if last_seg.0 == tok.kind {
                                last_seg.1.push_str(trimmed_piece);
                            } else {
                                line.push((tok.kind.clone(), trimmed_piece.to_string()));
                            }
                        } else {
                            line.push((tok.kind.clone(), trimmed_piece.to_string()));
                        }
                        cur_len += trimmed_piece.chars().count();
                    }
                }
            }
        }

        let bar_color = match entry.kind {
            DiffEntryKind::Inserted => Some("0.10 0.45 0.85"),
            DiffEntryKind::Deleted => Some("0.82 0.16 0.18"),
            DiffEntryKind::Modified => Some("0.85 0.52 0.08"),
            DiffEntryKind::Equal => None,
        };

        let page_usable_h = (page_h - top_margin - bottom_margin).max(line_h * 2.0);
        let need_h = (lines.len() as f64) * line_h + 6.0;
        if need_h <= page_usable_h && cur_y - need_h < bottom_margin {
            page_streams.push(std::mem::take(&mut cur_stream));
            cur_stream.reserve(4096);
            page_num += 1;
            start_page(&mut cur_stream, page_num, &mut cur_y, &mut ttf_family);
        }

        let is_bold_el = entry.element_type == "Scene Heading";
        let face_idx = if is_bold_el { 1 } else { 0 };
        let font_name = if is_bold_el { "/F2" } else { "/F1" };

        for segs in &lines {
            if cur_y - line_h < bottom_margin {
                page_streams.push(std::mem::take(&mut cur_stream));
                cur_stream.reserve(4096);
                page_num += 1;
                start_page(&mut cur_stream, page_num, &mut cur_y, &mut ttf_family);
            }
            if let Some(col) = bar_color {
                let _ = writeln!(
                    cur_stream,
                    "{} RG 2.0 w {:.2} {:.2} m {:.2} {:.2} l S",
                    col,
                    left_margin - 12.0,
                    cur_y + 9.0,
                    left_margin - 12.0,
                    cur_y - 3.5
                );
            }
            let mut x = x_start;
            for (kind, txt) in segs {
                let w = (txt.chars().count() as f64) * char_w;
                let (rgb_fill, rgb_stroke) = match kind {
                    DiffTokenKind::Equal => ("0.15 0.17 0.22", None),
                    DiffTokenKind::Insert => ("0.08 0.36 0.78", Some(("0.08 0.36 0.78", -1.8))),
                    DiffTokenKind::Delete => ("0.78 0.14 0.16", Some(("0.78 0.14 0.16", 3.2))),
                };
                let enc_txt = encode_pdf_str(&mut ttf_family, face_idx, txt);
                let _ = writeln!(
                    cur_stream,
                    "{} rg BT {} {:.1} Tf {:.2} {:.2} Td {} Tj ET",
                    rgb_fill, font_name, font_size, x, cur_y, enc_txt
                );
                if let Some((stroke_col, dy)) = rgb_stroke {
                    let _ = writeln!(
                        cur_stream,
                        "{} RG 0.75 w {:.2} {:.2} m {:.2} {:.2} l S",
                        stroke_col,
                        x,
                        cur_y + dy,
                        x + w,
                        cur_y + dy
                    );
                }
                x += w;
            }
            cur_y -= line_h;
        }
        cur_y -= 5.0;
    }

    page_streams.push(cur_stream);

    // Assemble PDF 1.4 with subsetted TrueType Unicode fonts (F1/F2) or WinAnsi Type1 fallback
    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: Vec<usize> = vec![0];

    let write_obj = |id: usize, body: &[u8], out: &mut Vec<u8>, offs: &mut Vec<usize>| {
        while offs.len() <= id {
            offs.push(0);
        }
        offs[id] = out.len();
        out.extend_from_slice(format!("{} 0 obj\n", id).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };

    let deflate_bytes = |raw: &[u8]| -> Result<Vec<u8>, String> {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(raw)
            .map_err(|e| format!("PDF stream write failed: {}", e))?;
        enc.finish()
            .map_err(|e| format!("PDF stream finish failed: {}", e))
    };

    let num_pages = page_streams.len();
    let first_page_id: usize = if ttf_family.is_some() { 13 } else { 5 };
    let page_kids: Vec<String> = (0..num_pages)
        .map(|i| format!("{} 0 R", first_page_id + i * 2))
        .collect();
    write_obj(1, b"<< /Type /Catalog /Pages 2 0 R >>", &mut pdf, &mut offsets);
    write_obj(
        2,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            page_kids.join(" "),
            num_pages
        )
        .as_bytes(),
        &mut pdf,
        &mut offsets,
    );

    let font_res_dict: String;
    if let Some(fam) = &ttf_family {
        // Embed Regular (face 0 -> obj 3..7) and Bold (face 1 -> obj 8..12) with TrueType glyph subsetting!
        let subset_tags = ["FCDREG", "FCDBLD"];
        let mut type0_ids = [0usize; 2];
        for i in 0..2 {
            let base_id = 3 + i * 5;
            let type0_id = base_id;
            let cid_id = base_id + 1;
            let desc_id = base_id + 2;
            let stream_id = base_id + 3;
            let tounicode_id = base_id + 4;
            type0_ids[i] = type0_id;

            let face = &fam.faces[i];
            let ps_name = format!("{}+{}", subset_tags[i], face.postscript_name);
            let subset_ttf = face.subset_for_gids(&fam.used_gids[i]);
            let comp_ttf = deflate_bytes(&subset_ttf)?;
            let cmap_str = fam.build_tounicode_cmap(i);
            let comp_cmap = deflate_bytes(cmap_str.as_bytes())?;

            write_obj(
                type0_id,
                format!(
                    "<< /Type /Font /Subtype /Type0 /BaseFont /{} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
                    ps_name, cid_id, tounicode_id
                )
                .as_bytes(),
                &mut pdf,
                &mut offsets,
            );
            write_obj(
                cid_id,
                format!(
                    "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW {} /CIDToGIDMap /Identity >>",
                    ps_name, desc_id, face.default_width_1000
                )
                .as_bytes(),
                &mut pdf,
                &mut offsets,
            );
            write_obj(
                desc_id,
                format!(
                    "<< /Type /FontDescriptor /FontName /{} /Flags 33 /FontBBox [{} {} {} {}] /ItalicAngle {} /Ascent {} /Descent {} /CapHeight {} /StemV {} /FontFile2 {} 0 R >>",
                    ps_name,
                    face.bbox[0],
                    face.bbox[1],
                    face.bbox[2],
                    face.bbox[3],
                    face.italic_angle,
                    face.ascent,
                    face.descent,
                    face.ascent,
                    face.stem_v,
                    stream_id
                )
                .as_bytes(),
                &mut pdf,
                &mut offsets,
            );
            let mut ttf_body = Vec::new();
            ttf_body.extend_from_slice(
                format!(
                    "<< /Length {} /Length1 {} /Filter /FlateDecode >>\nstream\n",
                    comp_ttf.len(),
                    subset_ttf.len()
                )
                .as_bytes(),
            );
            ttf_body.extend_from_slice(&comp_ttf);
            ttf_body.extend_from_slice(b"\nendstream");
            write_obj(stream_id, &ttf_body, &mut pdf, &mut offsets);

            let mut cmap_body = Vec::new();
            cmap_body.extend_from_slice(
                format!(
                    "<< /Length {} /Filter /FlateDecode >>\nstream\n",
                    comp_cmap.len()
                )
                .as_bytes(),
            );
            cmap_body.extend_from_slice(&comp_cmap);
            cmap_body.extend_from_slice(b"\nendstream");
            write_obj(tounicode_id, &cmap_body, &mut pdf, &mut offsets);
        }
        font_res_dict = format!("/F1 {} 0 R /F2 {} 0 R", type0_ids[0], type0_ids[1]);
    } else {
        write_obj(
            3,
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>",
            &mut pdf,
            &mut offsets,
        );
        write_obj(
            4,
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold /Encoding /WinAnsiEncoding >>",
            &mut pdf,
            &mut offsets,
        );
        font_res_dict = "/F1 3 0 R /F2 4 0 R".to_string();
    }

    for (i, stream_text) in page_streams.iter().enumerate() {
        let page_id = first_page_id + i * 2;
        let content_id = page_id + 1;
        write_obj(
            page_id,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << {} >> >> /Contents {} 0 R >>",
                page_w, page_h, font_res_dict, content_id
            )
            .as_bytes(),
            &mut pdf,
            &mut offsets,
        );
        let compressed = deflate_bytes(stream_text.as_bytes())?;

        let mut body = Vec::new();
        body.extend_from_slice(
            format!(
                "<< /Length {} /Filter /FlateDecode >>\nstream\n",
                compressed.len()
            )
            .as_bytes(),
        );
        body.extend_from_slice(&compressed);
        body.extend_from_slice(b"\nendstream");
        write_obj(content_id, &body, &mut pdf, &mut offsets);
    }

    let xref_offset = pdf.len();
    let total_objs = offsets.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", total_objs).as_bytes());
    for off in offsets.iter().skip(1) {
        pdf.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            total_objs, xref_offset
        )
        .as_bytes(),
    );
    Ok(pdf)
}

fn pdf_escape_winansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let b: u8 = match ch {
            '\\' => {
                out.push_str("\\\\");
                continue;
            }
            '(' => {
                out.push_str("\\(");
                continue;
            }
            ')' => {
                out.push_str("\\)");
                continue;
            }
            '€' => 0x80,
            '—' => 0x97,
            '–' => 0x96,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '…' => 0x85,
            c if (c as u32) >= 0x20 && (c as u32) <= 0xFF => c as u8,
            _ => b'?',
        };
        if b < 0x80 {
            out.push(b as char);
        } else {
            out.push_str(&format!("\\{:03o}", b));
        }
    }
    out
}
