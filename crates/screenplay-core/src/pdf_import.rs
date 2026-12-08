use crate::calibration::{extract_pdf_styled_pages, PdfStyledFragment};
use crate::model::{
    ContentBlock, Document, DualDialogueBlock, ElementType, PaperSizePreset, Paragraph, TextRun,
    TextStyle,
};
use crate::pdf_parser::extract_universal_pdf_pages_checked;

struct StyledLine {
    x_in: f64,
    y_in: f64,
    text: String,
    runs: Vec<TextRun>,
}

enum PdfRow {
    Single(StyledLine),
    Dual { left: StyledLine, right: StyledLine },
}

/// Import a screenplay PDF directly into a structured Screenplay `Document` (`.fdx`-ready!).
/// Uses exact PDF `(x_in, y_in)` coordinates + industry-standard screenplay column geometry
/// (Scene Heading, Action, Character, Parenthetical, Dialogue, Transition), automatically:
/// - Reconstructs side-by-side **Dual Dialogue** columns into native `ContentBlock::DualDialogue`
/// - Preserves **Bold** and **Italic** text runs from PDF font descriptors
/// - Strips synthetic `(MORE)` / `(CONT'D)` / `(CONTINUED)` page-break markers
/// - Merges wrapped lines cleanly (including cross-page Action paragraphs).
pub fn import_pdf(pdf_bytes: &[u8]) -> Result<Document, String> {
    let universal_pages = extract_universal_pdf_pages_checked(pdf_bytes)?;
    let is_a4 = universal_pages
        .first()
        .map(|p| p.height_pt > 820.0)
        .unwrap_or_else(|| detect_a4_mediabox(pdf_bytes));

    let mut raw_pages: Vec<Vec<PdfStyledFragment>> = if !universal_pages.is_empty() {
        universal_pages.into_iter().map(|p| p.fragments).collect()
    } else {
        extract_pdf_styled_pages(pdf_bytes)?
    };

    if raw_pages.is_empty() {
        return Err(
            "No extractable text found in this PDF (it may be scanned images without OCR, or encrypted)."
                .to_string(),
        );
    }

    // Some legacy screenplay PDFs embed a single bold font (e.g. `CourierNew,Bold`) for the
    // entire document. When 100% of fragments in a multi-block PDF are marked bold, treat it as
    // the base body font rather than inline bold emphasis on every paragraph.
    let total_frags: usize = raw_pages.iter().map(|p| p.len()).sum();
    if total_frags >= 12 && raw_pages.iter().flatten().all(|f| f.bold) {
        for frag in raw_pages.iter_mut().flatten() {
            frag.bold = false;
        }
    }

    let mut doc = Document::new_us_letter_screenplay();
    doc.blocks.clear();

    if is_a4 {
        doc.page_layout.preset = PaperSizePreset::A4;
        doc.page_layout.page_width_in = 8.27;
        doc.page_layout.page_height_in = 11.69;
    }

    // Normalize left margin dynamically if a PDF was scanned/exported with a shifted left margin
    // (e.g. Action starting at 0.85" or 1.00" instead of standard 1.50"!)
    let left_shift_in = compute_left_margin_shift(&raw_pages);
    let raw_pages: Vec<Vec<PdfStyledFragment>> = if left_shift_in.abs() > 0.05 {
        raw_pages
            .into_iter()
            .map(|page| {
                page.into_iter()
                    .map(|mut f| {
                        f.x_in += left_shift_in;
                        f
                    })
                    .collect()
            })
            .collect()
    } else {
        raw_pages
    };

    let page_h_in = if is_a4 { 11.69 } else { 11.0 };
    let repeated_margin_lines = detect_repeated_running_headers_footers(&raw_pages, page_h_in);
    let mut pending_dialogue_contd = false;

    for (page_idx, mut frags) in raw_pages.into_iter().enumerate() {
        frags.sort_by(|a, b| {
            a.y_in
                .partial_cmp(&b.y_in)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    a.x_in
                        .partial_cmp(&b.x_in)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });

        let rows: Vec<PdfRow> = group_fragments_into_rows(frags)
            .into_iter()
            .filter(|r| {
                !matches!(
                    r,
                    PdfRow::Single(l)
                        if (l.y_in < 0.85 || l.y_in > page_h_in - 0.85)
                            && repeated_margin_lines.contains(&normalize_running_margin_text(&l.text))
                )
            })
            .collect();

        // Extract Title Page cleanly (page 1 with centered title/credits and no Scene Heading)
        if page_idx == 0 && looks_like_title_page(&rows) {
            populate_title_page_from_rows(&mut doc, &rows);
            continue;
        }

        let mut prev_y: Option<f64> = None;
        let mut prev_el: Option<ElementType> = None;
        let mut inside_paren = false;
        let mut active_dual: Option<(Vec<StyledLine>, Vec<StyledLine>, f64)> = None;

        let flush_dual =
            |doc: &mut Document, active: &mut Option<(Vec<StyledLine>, Vec<StyledLine>, f64)>| {
                if let Some((left_lines, right_lines, _)) = active.take() {
                    let left = build_dual_column_paragraphs(left_lines);
                    let right = build_dual_column_paragraphs(right_lines);
                    if !left.is_empty() && !right.is_empty() {
                        doc.blocks
                            .push(ContentBlock::DualDialogue(DualDialogueBlock {
                                id: uuid::Uuid::new_v4().to_string(),
                                left,
                                right,
                            }));
                    } else {
                        for p in left.into_iter().chain(right) {
                            doc.blocks.push(ContentBlock::Paragraph(p));
                        }
                    }
                }
            };

        let mut seen_body_row_on_page = false;
        for row in rows {
            match row {
                PdfRow::Dual { left, right } => {
                    seen_body_row_on_page = true;
                    let row_y = left.y_in;
                    if let Some((_, _, last_y)) = &active_dual {
                        if (row_y - last_y).abs() > 0.45 {
                            flush_dual(&mut doc, &mut active_dual);
                        }
                    }
                    let entry = active_dual.get_or_insert_with(|| (Vec::new(), Vec::new(), row_y));
                    entry.0.push(left);
                    entry.1.push(right);
                    entry.2 = row_y;
                    prev_y = Some(row_y);
                    prev_el = Some(ElementType::Dialogue);
                    pending_dialogue_contd = false;
                    continue;
                }
                PdfRow::Single(line) => {
                    // Check if a trailing uneven Dual Dialogue line belongs to the active Dual column
                    if let Some((ref mut lvec, ref mut rvec, ref mut last_y)) = active_dual {
                        if (line.y_in - *last_y).abs() <= 0.25 {
                            if line.x_in >= 4.35 {
                                rvec.push(line);
                                *last_y = rvec.last().map(|x| x.y_in).unwrap_or(*last_y);
                                prev_y = Some(*last_y);
                                continue;
                            } else if line.x_in >= 1.40 && line.x_in < 4.20 && line.text.len() <= 34
                            {
                                lvec.push(line);
                                *last_y = lvec.last().map(|x| x.y_in).unwrap_or(*last_y);
                                prev_y = Some(*last_y);
                                continue;
                            }
                        }
                        flush_dual(&mut doc, &mut active_dual);
                    }

                    let trimmed = line.text.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let upper = trimmed.to_uppercase();

                    // Strip synthetic page-break continuations so re-pagination regenerates them cleanly
                    if upper == "(MORE)" || upper == "(CONTINUA)" {
                        pending_dialogue_contd = true;
                        continue;
                    }
                    if upper == "(CONTINUED)" || upper.starts_with("CONTINUED:") {
                        continue;
                    }

                    if !seen_body_row_on_page
                        && pending_dialogue_contd
                        && line.x_in >= 2.95
                        && (upper.ends_with("(CONT'D)") || upper.ends_with("(SEGUE)"))
                    {
                        prev_el = Some(ElementType::Dialogue);
                        prev_y = Some(line.y_in);
                        seen_body_row_on_page = true;
                        continue;
                    }

                    let is_first_body_row = !seen_body_row_on_page;
                    seen_body_row_on_page = true;

                    let dy = prev_y.map(|py| (line.y_in - py).abs()).unwrap_or(1.0);
                    let is_contiguous = dy <= 0.24;

                    let el = classify_line(
                        trimmed,
                        &upper,
                        line.x_in,
                        prev_el.as_ref(),
                        inside_paren,
                        is_contiguous,
                    );

                    inside_paren = el == ElementType::Parenthetical && !trimmed.ends_with(')');

                    let action_cross_page_merge = is_first_body_row
                        && el == ElementType::Action
                        && matches!(
                            doc.blocks.last(),
                            Some(ContentBlock::Paragraph(p))
                                if p.element_type == ElementType::Action
                                    && !p.plain_text().trim_end().ends_with(['.', '!', '?', ':'])
                        );
                    let can_merge = match (&el, doc.blocks.last()) {
                        (ElementType::Action, Some(ContentBlock::Paragraph(p)))
                            if p.element_type == ElementType::Action
                                && (is_contiguous || action_cross_page_merge) =>
                        {
                            true
                        }
                        (ElementType::Dialogue, Some(ContentBlock::Paragraph(p)))
                            if p.element_type == ElementType::Dialogue
                                && (is_contiguous || pending_dialogue_contd) =>
                        {
                            true
                        }
                        (ElementType::Parenthetical, Some(ContentBlock::Paragraph(p)))
                            if p.element_type == ElementType::Parenthetical && is_contiguous =>
                        {
                            true
                        }
                        (ElementType::SceneHeading, Some(ContentBlock::Paragraph(p)))
                            if p.element_type == ElementType::SceneHeading && is_contiguous =>
                        {
                            true
                        }
                        _ => false,
                    };

                    if can_merge {
                        if let Some(ContentBlock::Paragraph(last_p)) = doc.blocks.last_mut() {
                            append_styled_runs(&mut last_p.runs, line.runs);
                        }
                    } else {
                        let mut p = Paragraph::new(el.clone(), "");
                        p.runs = if line.runs.is_empty() {
                            vec![TextRun::plain(trimmed)]
                        } else {
                            line.runs
                        };
                        doc.blocks.push(ContentBlock::Paragraph(p));
                    }

                    pending_dialogue_contd = false;
                    prev_el = Some(el);
                    prev_y = Some(line.y_in);
                }
            }
        }
        flush_dual(&mut doc, &mut active_dual);
    }

    if doc.blocks.is_empty() {
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. LOCATION - DAY",
        )));
    }

    doc.refresh_smart_type();
    Ok(doc)
}

fn group_fragments_into_rows(frags: Vec<PdfStyledFragment>) -> Vec<PdfRow> {
    let mut clustered: Vec<(f64, Vec<PdfStyledFragment>)> = Vec::new();
    let mut cluster_y = -10.0f64;

    for f in frags {
        if clustered.is_empty() || (f.y_in - cluster_y).abs() > 0.045 {
            cluster_y = f.y_in;
            clustered.push((f.y_in, vec![f]));
        } else if let Some(last) = clustered.last_mut() {
            last.1.push(f);
        }
    }

    let mut rows = Vec::new();
    for (row_y, mut row_frags) in clustered {
        row_frags.sort_by(|a, b| {
            a.x_in
                .partial_cmp(&b.x_in)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // Detect Dual Dialogue split: wide horizontal gap (>= 0.48") between left col (< 4.2")
        // and right col (>= 4.45") where right col is real dialogue/character text (not page/scene #).
        let mut split_idx: Option<usize> = None;
        for i in 1..row_frags.len() {
            let prev = &row_frags[i - 1];
            let cur = &row_frags[i];
            let prev_end = prev.x_in + (prev.text.chars().count() as f64) * 0.098;
            let gap = cur.x_in - prev_end;
            if prev.x_in < 4.15 && cur.x_in >= 4.45 && gap >= 0.48 {
                let right_txt = cur.text.trim();
                let looks_like_scene_num = right_txt.len() <= 4
                    && right_txt.chars().any(|c| c.is_ascii_digit())
                    && right_txt
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '.');
                if !looks_like_scene_num && right_txt != "*" {
                    split_idx = Some(i);
                    break;
                }
            }
        }

        if let Some(si) = split_idx {
            let right_frags = row_frags.split_off(si);
            let left_line = merge_fragments_into_line(row_y, row_frags);
            let right_line = merge_fragments_into_line(row_y, right_frags);
            if !left_line.text.is_empty() && !right_line.text.is_empty() {
                rows.push(PdfRow::Dual {
                    left: left_line,
                    right: right_line,
                });
            } else if !left_line.text.is_empty() {
                rows.push(PdfRow::Single(left_line));
            } else if !right_line.text.is_empty() {
                rows.push(PdfRow::Single(right_line));
            }
        } else {
            let single = merge_fragments_into_line(row_y, row_frags);
            if !single.text.is_empty() {
                rows.push(PdfRow::Single(single));
            }
        }
    }
    rows
}

fn merge_fragments_into_line(row_y: f64, frags: Vec<PdfStyledFragment>) -> StyledLine {
    let row_x = frags.first().map(|f| f.x_in).unwrap_or(1.5);
    let mut runs: Vec<TextRun> = Vec::new();
    let mut combined = String::new();

    for (idx, f) in frags.iter().enumerate() {
        let mut prefix_space = false;
        if idx > 0 {
            let prev = &frags[idx - 1];
            let prev_end = prev.x_in + (prev.text.chars().count() as f64) * 0.10;
            if !combined.ends_with(' ') && !f.text.starts_with(' ') && (f.x_in - prev_end) > 0.02 {
                prefix_space = true;
            }
        }
        let st = TextStyle {
            bold: f.bold,
            italic: f.italic,
            ..Default::default()
        };
        let chunk = if prefix_space {
            format!(" {}", f.text)
        } else {
            f.text.clone()
        };
        combined.push_str(&chunk);
        if let Some(last) = runs.last_mut() {
            if last.style == st {
                last.text.push_str(&chunk);
                continue;
            }
        }
        runs.push(TextRun {
            text: chunk,
            style: st,
            font: None,
            size: None,
            color: None,
            revision_id: None,
        });
    }

    // Trim leading/trailing whitespace cleanly on runs
    while let Some(first) = runs.first_mut() {
        let t = first.text.trim_start().to_string();
        if t.is_empty() {
            runs.remove(0);
        } else {
            first.text = t;
            break;
        }
    }
    while let Some(last) = runs.last_mut() {
        let t = last.text.trim_end().to_string();
        if t.is_empty() {
            runs.pop();
        } else {
            last.text = t;
            break;
        }
    }

    StyledLine {
        x_in: row_x,
        y_in: row_y,
        text: combined.trim().to_string(),
        runs,
    }
}

fn append_styled_runs(dst: &mut Vec<TextRun>, src: Vec<TextRun>) {
    if src.is_empty() {
        return;
    }
    let needs_space = dst
        .last()
        .map(|r| !r.text.ends_with('-') && !r.text.ends_with(' '))
        .unwrap_or(false);
    for (idx, mut run) in src.into_iter().enumerate() {
        if idx == 0 && needs_space && !run.text.starts_with(' ') {
            run.text.insert(0, ' ');
        }
        if let Some(last) = dst.last_mut() {
            if last.style == run.style {
                last.text.push_str(&run.text);
                continue;
            }
        }
        dst.push(run);
    }
}

fn build_dual_column_paragraphs(lines: Vec<StyledLine>) -> Vec<Paragraph> {
    let mut out: Vec<Paragraph> = Vec::new();
    for (idx, ln) in lines.into_iter().enumerate() {
        let trimmed = ln.text.trim();
        let upper = trimmed.to_uppercase();
        let el = if idx == 0
            && trimmed == upper
            && trimmed.chars().any(|c| c.is_alphabetic())
            && !trimmed.starts_with('(')
        {
            ElementType::Character
        } else if trimmed.starts_with('(') {
            ElementType::Parenthetical
        } else {
            ElementType::Dialogue
        };

        if let Some(last) = out.last_mut() {
            if last.element_type == el && el != ElementType::Character {
                append_styled_runs(&mut last.runs, ln.runs);
                continue;
            }
        }
        let mut p = Paragraph::new(el, "");
        p.runs = if ln.runs.is_empty() {
            vec![TextRun::plain(trimmed)]
        } else {
            ln.runs
        };
        out.push(p);
    }
    out
}

fn classify_line(
    trimmed: &str,
    upper: &str,
    x_in: f64,
    prev_el: Option<&ElementType>,
    inside_paren: bool,
    is_contiguous: bool,
) -> ElementType {
    if inside_paren && is_contiguous {
        return ElementType::Parenthetical;
    }

    if x_in < 2.05
        && (upper.starts_with("INT. ")
            || upper.starts_with("EXT. ")
            || upper.starts_with("INT./EXT. ")
            || upper.starts_with("EXT./INT. ")
            || upper.starts_with("I/E. ")
            || upper.starts_with("EST. ")
            || upper.starts_with("INT/EXT ")
            || upper.starts_with("INT - ")
            || upper.starts_with("EXT - "))
    {
        return ElementType::SceneHeading;
    }

    if x_in >= 4.75
        || ((upper.ends_with("TO:")
            || upper == "FADE IN:"
            || upper == "FADE OUT."
            || upper == "DISSOLVE:"
            || upper == "INTERCUT:")
            && trimmed.len() <= 32)
    {
        return ElementType::Transition;
    }

    if trimmed.starts_with('(')
        && (2.55..=3.90).contains(&x_in)
        && matches!(
            prev_el,
            Some(ElementType::Character | ElementType::Dialogue | ElementType::Parenthetical)
        )
    {
        return ElementType::Parenthetical;
    }

    if (2.95..4.75).contains(&x_in)
        && trimmed == upper
        && trimmed.chars().any(|c| c.is_alphabetic())
        && trimmed.chars().count() <= 44
        && !trimmed.starts_with('(')
    {
        return ElementType::Character;
    }

    if (2.05..3.05).contains(&x_in) {
        return ElementType::Dialogue;
    }

    ElementType::Action
}

fn normalize_running_margin_text(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// Detect running headers/footers in the top or bottom 0.85" margin that repeat verbatim across
/// 3+ pages (e.g. confidential draft footers or document titles) so they aren't misclassified as Dialogue.
fn detect_repeated_running_headers_footers(
    pages: &[Vec<PdfStyledFragment>],
    page_h_in: f64,
) -> std::collections::HashSet<String> {
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for page in pages {
        // Pre-filter to top/bottom margin band (with 0.1" row-clustering tolerance) BEFORE cloning/sorting!
        let mut sorted: Vec<PdfStyledFragment> = page
            .iter()
            .filter(|f| f.y_in < 0.95 || f.y_in > page_h_in - 0.95)
            .cloned()
            .collect();
        if sorted.is_empty() {
            continue;
        }
        sorted.sort_by(|a, b| {
            a.y_in
                .partial_cmp(&b.y_in)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    a.x_in
                        .partial_cmp(&b.x_in)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
        let mut seen_on_page = std::collections::HashSet::new();
        for row in group_fragments_into_rows(sorted) {
            if let PdfRow::Single(l) = row {
                if l.y_in < 0.85 || l.y_in > page_h_in - 0.85 {
                    let norm = normalize_running_margin_text(&l.text);
                    if norm.len() >= 6 && seen_on_page.insert(norm.clone()) {
                        *counts.entry(norm).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    counts
        .into_iter()
        .filter(|(_, c)| *c >= 3)
        .map(|(k, _)| k)
        .collect()
}

fn populate_title_page_from_rows(doc: &mut Document, rows: &[PdfRow]) {
    let lines: Vec<&str> = rows
        .iter()
        .filter_map(|r| match r {
            PdfRow::Single(l) => {
                let t = l.text.trim();
                if t.is_empty() {
                    None
                } else {
                    Some(t)
                }
            }
            PdfRow::Dual { .. } => None,
        })
        .collect();
    if lines.is_empty() {
        return;
    }
    doc.title_page.enabled = true;

    let is_credit_marker = |s: &str| {
        let low = s.to_ascii_lowercase();
        low == "by"
            || low == "written"
            || low == "written by"
            || low.starts_with("written by")
            || low.starts_with("screenplay by")
            || low.starts_with("original story")
            || low.starts_with("story by")
            || low.starts_with("teleplay by")
            || low.starts_with("a screenplay")
            || low.starts_with("based on")
            || low == "&"
            || low == "screenplay"
    };

    let first_credit = lines.iter().position(|l| is_credit_marker(l));
    let title_end = first_credit.unwrap_or(1).clamp(1, lines.len());
    doc.title_page.title = lines[..title_end].join(" ");

    if let Some(by_idx) = lines.iter().position(|l| {
        let low = l.to_ascii_lowercase();
        low == "by" || low.ends_with(" by")
    }) {
        if let Some(author) = lines.get(by_idx + 1) {
            doc.title_page.author = (*author).to_string();
        }
    } else if let Some(third) = lines.get(2) {
        doc.title_page.author = (*third).to_string();
    }
}

fn looks_like_title_page(rows: &[PdfRow]) -> bool {
    if rows.len() > 14 {
        return false;
    }
    let has_slug = rows.iter().any(|r| match r {
        PdfRow::Single(l) => {
            let u = l.text.trim().to_ascii_uppercase();
            u.starts_with("INT.") || u.starts_with("EXT.") || u.starts_with("FADE IN")
        }
        PdfRow::Dual { .. } => true,
    });
    !has_slug
        && rows.iter().any(|r| match r {
            PdfRow::Single(l) => l.y_in >= 1.5 && l.y_in <= 6.0 && l.x_in >= 2.0,
            _ => false,
        })
}

/// Detect if a PDF's body left margin is shifted (e.g. 0.85" or 1.0" on old OCR/Word PDFs)
/// and compute the horizontal offset to align it with the standard 1.50" screenplay margin.
fn compute_left_margin_shift(pages: &[Vec<PdfStyledFragment>]) -> f64 {
    let mut xs: Vec<f64> = Vec::new();
    for page in pages.iter().skip(usize::from(pages.len() > 2)).take(12) {
        for f in page {
            if f.x_in >= 0.45 && f.x_in <= 2.20 && f.text.trim().len() >= 10 {
                xs.push(f.x_in);
            }
        }
    }
    if xs.len() < 5 {
        return 0.0;
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // Take 15th percentile as the true body left margin
    let base_x = xs[(xs.len() * 15) / 100];
    if (1.30..=1.65).contains(&base_x) {
        0.0
    } else {
        (1.50 - base_x).clamp(-0.60, 0.85)
    }
}

/// Detect A4 page height anywhere in the PDF (since `/MediaBox` often lives in `/Pages` near EOF!).
fn detect_a4_mediabox(pdf_bytes: &[u8]) -> bool {
    let needle = b"/MediaBox";
    let mut cursor = 0usize;
    while let Some(rel) = pdf_bytes[cursor..]
        .windows(needle.len())
        .position(|w| w == needle)
    {
        let abs = cursor + rel;
        let end = (abs + 72).min(pdf_bytes.len());
        let slice = String::from_utf8_lossy(&pdf_bytes[abs..end]);
        if let Some(open) = slice.find('[') {
            if let Some(close_rel) = slice[open + 1..].find(']') {
                let nums: Vec<f64> = slice[open + 1..open + 1 + close_rel]
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f64>().ok())
                    .collect();
                if nums.len() == 4 && nums[3] > 820.0 {
                    return true;
                }
            }
        }
        cursor = abs + needle.len();
    }
    false
}
