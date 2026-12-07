use crate::model::*;

/// Returns the `(start_block_idx, end_block_idx_exclusive)` range belonging to the scene
/// starting at `scene_block_index` (must point to a `SceneHeading`).
pub fn scene_block_range(doc: &Document, scene_block_index: usize) -> Option<(usize, usize)> {
    let first = doc.blocks.get(scene_block_index)?;
    match first {
        ContentBlock::Paragraph(p) if p.element_type == ElementType::SceneHeading => {}
        _ => return None,
    }
    let mut end = scene_block_index + 1;
    while end < doc.blocks.len() {
        if let ContentBlock::Paragraph(p) = &doc.blocks[end] {
            if p.element_type == ElementType::SceneHeading {
                break;
            }
        }
        end += 1;
    }
    Some((scene_block_index, end))
}

/// Lists all scene start indices in document order.
pub fn all_scene_indices(doc: &Document) -> Vec<usize> {
    doc.blocks
        .iter()
        .enumerate()
        .filter_map(|(i, b)| match b {
            ContentBlock::Paragraph(p) if p.element_type == ElementType::SceneHeading => Some(i),
            _ => None,
        })
        .collect()
}

/// Move scene at 0-based `from_scene_ord` to `to_scene_ord`, relocating all of its blocks atomically.
/// Returns the new starting block index of the moved scene.
pub fn reorder_scene(
    doc: &mut Document,
    from_scene_ord: usize,
    to_scene_ord: usize,
) -> Option<usize> {
    let scene_starts = all_scene_indices(doc);
    if from_scene_ord >= scene_starts.len()
        || to_scene_ord >= scene_starts.len()
        || from_scene_ord == to_scene_ord
    {
        return scene_starts.get(from_scene_ord).copied();
    }

    // Split document into preamble (blocks before first scene) + scene chunks
    let first_scene_start = scene_starts[0];
    let mut preamble: Vec<ContentBlock> = doc.blocks.drain(0..first_scene_start).collect();

    // Recompute relative boundaries on remaining blocks
    let mut chunks: Vec<Vec<ContentBlock>> = Vec::new();
    let mut current: Vec<ContentBlock> = Vec::new();
    for blk in doc.blocks.drain(..) {
        let is_heading = matches!(
            &blk,
            ContentBlock::Paragraph(p) if p.element_type == ElementType::SceneHeading
        );
        if is_heading && !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        current.push(blk);
    }
    if !current.is_empty() {
        chunks.push(current);
    }

    if from_scene_ord >= chunks.len() || to_scene_ord >= chunks.len() {
        doc.blocks.append(&mut preamble);
        for mut c in chunks {
            doc.blocks.append(&mut c);
        }
        return None;
    }

    let moved = chunks.remove(from_scene_ord);
    chunks.insert(to_scene_ord, moved);

    let mut new_start_idx = preamble.len();
    for (idx, chunk) in chunks.iter().enumerate() {
        if idx == to_scene_ord {
            break;
        }
        new_start_idx += chunk.len();
    }

    doc.blocks.append(&mut preamble);
    for mut c in chunks {
        doc.blocks.append(&mut c);
    }

    // Remap BeatCard linked_scene_index (0-based scene ordinal) to track the moved scene
    for beat in &mut doc.beats {
        if let Some(si) = beat.linked_scene_index {
            if si == from_scene_ord {
                beat.linked_scene_index = Some(to_scene_ord);
            } else if from_scene_ord < to_scene_ord && si > from_scene_ord && si <= to_scene_ord {
                beat.linked_scene_index = Some(si - 1);
            } else if from_scene_ord > to_scene_ord && si >= to_scene_ord && si < from_scene_ord {
                beat.linked_scene_index = Some(si + 1);
            }
        }
    }

    doc.refresh_smart_type();
    Some(new_start_idx)
}

/// Toggle `OMITTED` production state on a scene heading (preserving its locked scene number).
pub fn toggle_omit_scene(doc: &mut Document, block_index: usize) -> bool {
    let Some(ContentBlock::Paragraph(p)) = doc.blocks.get_mut(block_index) else {
        return false;
    };
    if p.element_type != ElementType::SceneHeading {
        return false;
    }
    let current_txt = p.plain_text();
    let active_rev = doc.revisions.active.then_some(doc.revisions.active_set_id);
    let was_omitted = p
        .scene_properties
        .as_ref()
        .map(|s| s.omitted)
        .unwrap_or(false);

    if was_omitted {
        let orig = p
            .scene_properties
            .as_mut()
            .and_then(|sp| {
                sp.omitted = false;
                sp.title.take()
            });
        if let Some(orig_txt) = orig {
            p.set_plain_text(orig_txt, active_rev);
        }
    } else {
        let sp = p
            .scene_properties
            .get_or_insert_with(SceneProperties::default);
        sp.omitted = true;
        if !current_txt.eq_ignore_ascii_case("OMITTED") {
            sp.title = Some(current_txt);
        }
        p.set_plain_text("OMITTED".to_string(), active_rev);
    }
    true
}

/// Find & replace across all paragraphs (and dual dialogue columns).
/// Returns number of replacements made.
pub fn replace_all_text(
    doc: &mut Document,
    needle: &str,
    replacement: &str,
    case_sensitive: bool,
) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let active_rev = doc.revisions.active.then_some(doc.revisions.active_set_id);
    let mut count = 0usize;

    let mut process_para = |p: &mut Paragraph| {
        count += replace_in_paragraph_runs(p, needle, replacement, case_sensitive, false, active_rev);
    };

    for block in &mut doc.blocks {
        match block {
            ContentBlock::Paragraph(p) => process_para(p),
            ContentBlock::DualDialogue(dd) => {
                for p in &mut dd.left {
                    process_para(p);
                }
                for p in &mut dd.right {
                    process_para(p);
                }
            }
        }
    }

    if count > 0 {
        doc.refresh_smart_type();
    }
    count
}

fn push_run_coalesced(out: &mut Vec<crate::model::TextRun>, run: crate::model::TextRun) {
    if run.text.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut() {
        if last.style == run.style
            && last.revision_id == run.revision_id
            && last.color == run.color
            && last.font == run.font
            && last.size == run.size
        {
            last.text.push_str(&run.text);
            return;
        }
    }
    out.push(run);
}

/// Find non-overlapping UTF-8 byte match ranges `(start, end)` in `haystack`.
/// When `whole_word` is `true`, boundary checks apply only on edges where `needle`'s
/// boundary character is itself a word character (`is_alphanumeric() || '_'`).
fn find_matches_in_str(
    haystack: &str,
    needle: &str,
    case_sensitive: bool,
    whole_word: bool,
) -> Vec<(usize, usize)> {
    if needle.is_empty() || haystack.is_empty() {
        return Vec::new();
    }
    if case_sensitive && !whole_word {
        return haystack
            .match_indices(needle)
            .map(|(start, m)| (start, start + m.len()))
            .collect();
    }

    let is_word_char = |c: char| c.is_alphanumeric() || c == '_';
    let require_left = whole_word && needle.chars().next().is_some_and(is_word_char);
    let require_right = whole_word && needle.chars().next_back().is_some_and(is_word_char);

    if haystack.is_ascii() && needle.is_ascii() {
        let hb = haystack.as_bytes();
        let nb = needle.as_bytes();
        if nb.len() > hb.len() {
            return Vec::new();
        }
        let is_ascii_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        let mut ranges = Vec::new();
        let mut i = 0usize;
        while i + nb.len() <= hb.len() {
            let matches = if case_sensitive {
                &hb[i..i + nb.len()] == nb
            } else {
                hb[i..i + nb.len()].eq_ignore_ascii_case(nb)
            };
            if matches {
                let left_ok = !require_left || i == 0 || !is_ascii_word(hb[i - 1]);
                let right_ok =
                    !require_right || i + nb.len() >= hb.len() || !is_ascii_word(hb[i + nb.len()]);
                if left_ok && right_ok {
                    ranges.push((i, i + nb.len()));
                    i += nb.len();
                    continue;
                }
            }
            i += 1;
        }
        return ranges;
    }

    let h_chars_with_bytes: Vec<(usize, char)> = haystack.char_indices().collect();
    let h_chars: Vec<char> = h_chars_with_bytes.iter().map(|&(_, c)| c).collect();
    let lower_n: Vec<char> = if case_sensitive {
        needle.chars().collect()
    } else {
        needle.to_lowercase().chars().collect()
    };
    if lower_n.is_empty() {
        return Vec::new();
    }

    let mut flat_lower: Vec<char> = Vec::with_capacity(h_chars.len());
    let mut orig_start_for_lower: Vec<usize> = Vec::with_capacity(h_chars.len());
    let mut orig_end_for_lower: Vec<usize> = Vec::with_capacity(h_chars.len());
    for (idx, &ch) in h_chars.iter().enumerate() {
        if case_sensitive {
            flat_lower.push(ch);
            orig_start_for_lower.push(idx);
            orig_end_for_lower.push(idx + 1);
        } else {
            for lc in ch.to_lowercase() {
                flat_lower.push(lc);
                orig_start_for_lower.push(idx);
                orig_end_for_lower.push(idx + 1);
            }
        }
    }

    let n_len = lower_n.len();
    let mut ranges = Vec::new();
    let mut li = 0usize;
    let mut last_match_orig_end = 0usize;

    while li + n_len <= flat_lower.len() {
        let orig_s = orig_start_for_lower[li];
        let orig_e = orig_end_for_lower[li + n_len - 1];
        let aligned = orig_s >= last_match_orig_end
            && (li == 0 || orig_start_for_lower[li - 1] != orig_s)
            && (li + n_len == flat_lower.len() || orig_start_for_lower[li + n_len] != orig_e - 1);
        if aligned && flat_lower[li..li + n_len] == lower_n[..] {
            let left_ok = !require_left || orig_s == 0 || !is_word_char(h_chars[orig_s - 1]);
            let right_ok =
                !require_right || orig_e >= h_chars.len() || !is_word_char(h_chars[orig_e]);
            if left_ok && right_ok {
                let byte_s = h_chars_with_bytes[orig_s].0;
                let byte_e = if orig_e < h_chars_with_bytes.len() {
                    h_chars_with_bytes[orig_e].0
                } else {
                    haystack.len()
                };
                ranges.push((byte_s, byte_e));
                last_match_orig_end = orig_e;
                li += n_len;
                continue;
            }
        }
        li += 1;
    }
    ranges
}

/// Replace all matches in a paragraph's `runs`, supporting cross-run matches while
/// preserving per-run styles (`style`, `color`, `font`, `size`, `revision_id`).
fn replace_in_paragraph_runs(
    p: &mut Paragraph,
    needle: &str,
    replacement: &str,
    case_sensitive: bool,
    whole_word: bool,
    active_rev: Option<u32>,
) -> usize {
    let full_text = p.plain_text();
    let matches = find_matches_in_str(&full_text, needle, case_sensitive, whole_word);
    if matches.is_empty() {
        return 0;
    }

    let mut orig_spans: Vec<(usize, usize, usize)> = Vec::with_capacity(p.runs.len());
    let mut cursor = 0usize;
    for (idx, r) in p.runs.iter().enumerate() {
        let end = cursor + r.text.len();
        orig_spans.push((cursor, end, idx));
        cursor = end;
    }

    let mut out: Vec<crate::model::TextRun> = Vec::with_capacity(p.runs.len());
    let mut pos = 0usize;
    let mut span_cursor = 0usize;

    let emit_untouched = |from: usize,
                          to: usize,
                          span_cursor: &mut usize,
                          out: &mut Vec<crate::model::TextRun>| {
        if from >= to {
            return;
        }
        while *span_cursor < orig_spans.len() && orig_spans[*span_cursor].1 <= from {
            *span_cursor += 1;
        }
        let mut i = *span_cursor;
        while i < orig_spans.len() {
            let (r_start, r_end, r_idx) = orig_spans[i];
            if r_start >= to {
                break;
            }
            let s = from.max(r_start) - r_start;
            let e = to.min(r_end) - r_start;
            if s < e {
                let src = &p.runs[r_idx];
                push_run_coalesced(
                    out,
                    crate::model::TextRun {
                        text: src.text[s..e].to_string(),
                        style: src.style,
                        revision_id: src.revision_id,
                        color: src.color.clone(),
                        font: src.font.clone(),
                        size: src.size,
                    },
                );
            }
            if r_end <= to {
                *span_cursor = i + 1;
            }
            i += 1;
        }
    };

    for &(m_start, m_end) in &matches {
        emit_untouched(pos, m_start, &mut span_cursor, &mut out);
        if !replacement.is_empty() {
            while span_cursor < orig_spans.len() && orig_spans[span_cursor].1 <= m_start {
                span_cursor += 1;
            }
            let owner_idx = orig_spans
                .get(span_cursor)
                .map(|&(_, _, idx)| idx)
                .unwrap_or(0);
            let owner = &p.runs[owner_idx];
            push_run_coalesced(
                &mut out,
                crate::model::TextRun {
                    text: replacement.to_string(),
                    style: owner.style,
                    revision_id: active_rev.or(owner.revision_id),
                    color: owner.color.clone(),
                    font: owner.font.clone(),
                    size: owner.size,
                },
            );
        }
        pos = m_end;
    }
    emit_untouched(pos, full_text.len(), &mut span_cursor, &mut out);

    if out.is_empty() {
        let base = p.runs.first();
        out.push(crate::model::TextRun {
            text: String::new(),
            style: base.map(|r| r.style).unwrap_or_default(),
            revision_id: active_rev,
            color: base.and_then(|r| r.color.clone()),
            font: base.and_then(|r| r.font.clone()),
            size: base.and_then(|r| r.size),
        });
    }

    p.runs = out;
    if let Some(rev) = active_rev {
        p.revision_id = Some(rev);
    }
    matches.len()
}

/// Compare the current screenplay against a previous draft (`baseline`).
/// Any paragraph whose element type or normalized text does not exist identically
/// in the corresponding baseline neighborhood is automatically marked with the active
/// `RevisionID` (generating `*` margin marks and WGA colored pages for production!).
/// Returns the number of paragraphs marked as revised.
pub fn compare_with_previous_draft(current: &mut Document, baseline: &Document) -> usize {
    use std::collections::HashMap;

    // Build multiset counts of (element_type_name, trimmed_text) from baseline
    let mut base_counts: HashMap<(String, String), usize> = HashMap::new();
    let mut register = |p: &Paragraph| {
        let key = (
            p.element_type.to_fdx_name().to_string(),
            p.plain_text().trim().to_string(),
        );
        *base_counts.entry(key).or_insert(0) += 1;
    };
    for blk in &baseline.blocks {
        match blk {
            ContentBlock::Paragraph(p) => register(p),
            ContentBlock::DualDialogue(dd) => {
                for p in &dd.left {
                    register(p);
                }
                for p in &dd.right {
                    register(p);
                }
            }
        }
    }

    current.revisions.active = true;
    current.revisions.show_page_colors = true;
    let rev_id = current.revisions.active_set_id.max(1);
    let mut changed = 0usize;

    let mut check_para = |p: &mut Paragraph| {
        let key = (
            p.element_type.to_fdx_name().to_string(),
            p.plain_text().trim().to_string(),
        );
        if let Some(cnt) = base_counts.get_mut(&key) {
            if *cnt > 0 {
                *cnt -= 1;
                return;
            }
        }
        if !p.plain_text().trim().is_empty() {
            p.revision_id = Some(rev_id);
            for r in &mut p.runs {
                r.revision_id = Some(rev_id);
            }
            changed += 1;
        }
    };

    for blk in &mut current.blocks {
        match blk {
            ContentBlock::Paragraph(p) => check_para(p),
            ContentBlock::DualDialogue(dd) => {
                for p in &mut dd.left {
                    check_para(p);
                }
                for p in &mut dd.right {
                    check_para(p);
                }
            }
        }
    }

    changed
}

/// Clear all revision marks (`revision_id = None`) across the entire document.
pub fn clear_all_revisions(doc: &mut Document) {
    let clear_p = |p: &mut Paragraph| {
        p.revision_id = None;
        for r in &mut p.runs {
            r.revision_id = None;
        }
    };
    for blk in &mut doc.blocks {
        match blk {
            ContentBlock::Paragraph(p) => clear_p(p),
            ContentBlock::DualDialogue(dd) => {
                for p in &mut dd.left {
                    clear_p(p);
                }
                for p in &mut dd.right {
                    clear_p(p);
                }
            }
        }
    }
}

/// Find the `[start, end)` range of a dialogue group (`Character` + following `Parenthetical`/`Dialogue`)
/// containing `block_index`.
fn dialogue_group_bounds(blocks: &[ContentBlock], block_index: usize) -> Option<(usize, usize)> {
    let blk = blocks.get(block_index)?;
    let ContentBlock::Paragraph(p) = blk else {
        return None;
    };
    if !matches!(
        p.element_type,
        ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
    ) {
        return None;
    }

    // Walk backward to the Character cue
    let mut start = block_index;
    while start > 0 {
        if let ContentBlock::Paragraph(cur) = &blocks[start] {
            if cur.element_type == ElementType::Character {
                break;
            }
        }
        if let ContentBlock::Paragraph(prev) = &blocks[start - 1] {
            if matches!(
                prev.element_type,
                ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
            ) {
                start -= 1;
                if prev.element_type == ElementType::Character {
                    break;
                }
            } else {
                break;
            }
        } else {
            break;
        }
    }
    if !matches!(&blocks[start], ContentBlock::Paragraph(cp) if cp.element_type == ElementType::Character) {
        return None;
    }

    let mut end = start + 1;
    while end < blocks.len() {
        match &blocks[end] {
            ContentBlock::Paragraph(np)
                if matches!(np.element_type, ElementType::Parenthetical | ElementType::Dialogue) =>
            {
                end += 1;
            }
            _ => break,
        }
    }
    Some((start, end))
}

/// Merge the dialogue group at `block_index` together with the immediately following
/// dialogue group into a single `ContentBlock::DualDialogue` (1-click Make Dual Dialogue!).
pub fn merge_into_dual_dialogue(doc: &mut Document, block_index: usize) -> Option<usize> {
    let (s1, e1) = dialogue_group_bounds(&doc.blocks, block_index)?;
    let (s2, e2) = dialogue_group_bounds(&doc.blocks, e1)?;
    if s2 != e1 {
        return None;
    }
    let drained: Vec<ContentBlock> = doc.blocks.drain(s1..e2).collect();
    let split_at = e1 - s1;
    let mut left = Vec::new();
    let mut right = Vec::new();
    for (idx, blk) in drained.into_iter().enumerate() {
        if let ContentBlock::Paragraph(p) = blk {
            if idx < split_at {
                left.push(p);
            } else {
                right.push(p);
            }
        }
    }
    doc.blocks.insert(
        s1,
        ContentBlock::DualDialogue(DualDialogueBlock {
            id: uuid::Uuid::new_v4().to_string(),
            left,
            right,
        }),
    );
    Some(s1)
}

/// Convert a `ContentBlock::DualDialogue` back into sequential normal dialogue paragraphs.
pub fn split_dual_dialogue(doc: &mut Document, block_index: usize) -> Option<usize> {
    if !matches!(doc.blocks.get(block_index), Some(ContentBlock::DualDialogue(_))) {
        return None;
    }
    if let ContentBlock::DualDialogue(dd) = doc.blocks.remove(block_index) {
        for (insert_at, p) in (block_index..).zip(dd.left.into_iter().chain(dd.right)) {
            doc.blocks.insert(insert_at, ContentBlock::Paragraph(p));
        }
        return Some(block_index);
    }
    None
}

/// Rename a speaking character across ALL `Character` cues (preserving extensions like `(V.O.)`
/// and `(CONT'D)`, in both normal & Dual Dialogue blocks), migrate its Character Highlight key,
/// and optionally rename mentions inside Action & Dialogue blocks!
pub fn rename_character(
    doc: &mut Document,
    old_name: &str,
    new_name: &str,
    also_in_body: bool,
) -> usize {
    let old_base = old_name.split('(').next().unwrap_or("").trim().to_uppercase();
    let new_base = new_name.split('(').next().unwrap_or("").trim().to_uppercase();
    if old_base.is_empty() || new_base.is_empty() || old_base == new_base {
        return 0;
    }

    let active_rev = if doc.revisions.active {
        Some(doc.revisions.active_set_id)
    } else {
        None
    };
    let mut count = 0usize;

    let mut process_para = |p: &mut Paragraph| {
        if p.element_type == ElementType::Character {
            let txt = p.plain_text();
            let trimmed = txt.trim();
            let cur_base = trimmed
                .split('(')
                .next()
                .unwrap_or("")
                .trim()
                .to_uppercase();
            if cur_base == old_base {
                let ext = trimmed
                    .find('(')
                    .map(|idx| format!(" {}", trimmed[idx..].trim()))
                    .unwrap_or_default();
                let replaced = format!("{}{}", new_base, ext);
                p.set_plain_text(replaced, active_rev);
                count += 1;
            }
        } else if also_in_body
            && matches!(p.element_type, ElementType::Action | ElementType::Dialogue)
        {
            count += replace_in_paragraph_runs(p, &old_base, &new_base, false, true, active_rev);
        }
    };

    for blk in &mut doc.blocks {
        match blk {
            ContentBlock::Paragraph(p) => process_para(p),
            ContentBlock::DualDialogue(dd) => {
                for p in &mut dd.left {
                    process_para(p);
                }
                for p in &mut dd.right {
                    process_para(p);
                }
            }
        }
    }

    if let Some(color) = doc.character_highlights.remove(&old_base) {
        doc.character_highlights.insert(new_base, color);
    }
    doc.refresh_smart_type();
    count
}

/// Rename a location across all `SceneHeading` sluglines (`INT. OLD LOC - DAY` -> `INT. NEW LOC - DAY`).
pub fn rename_location(doc: &mut Document, old_loc: &str, new_loc: &str) -> usize {
    let old_u = old_loc.trim().to_uppercase();
    let new_u = new_loc.trim().to_uppercase();
    if old_u.is_empty() || new_u.is_empty() || old_u == new_u {
        return 0;
    }
    let active_rev = if doc.revisions.active {
        Some(doc.revisions.active_set_id)
    } else {
        None
    };
    let mut count = 0usize;

    for blk in &mut doc.blocks {
        if let ContentBlock::Paragraph(p) = blk {
            if p.element_type == ElementType::SceneHeading {
                count += replace_in_paragraph_runs(p, &old_u, &new_u, false, true, active_rev);
            }
        }
    }
    doc.refresh_smart_type();
    count
}

/// Slice a paragraph's `Vec<TextRun>` keeping UTF-16 range `[lo..hi)` while preserving inline styles.
fn slice_runs_utf16(runs: &[crate::model::TextRun], lo: usize, hi: usize) -> Vec<crate::model::TextRun> {
    if lo >= hi {
        return Vec::new();
    }
    let mut out: Vec<crate::model::TextRun> = Vec::new();
    let mut pos = 0usize;
    for r in runs {
        let mut kept = String::new();
        for ch in r.text.chars() {
            let len = ch.len_utf16();
            let c0 = pos;
            let c1 = pos + len;
            pos = c1;
            if c0 >= lo && c1 <= hi {
                kept.push(ch);
            }
        }
        if !kept.is_empty() {
            push_run_coalesced(
                &mut out,
                crate::model::TextRun {
                    text: kept,
                    style: r.style,
                    revision_id: r.revision_id,
                    color: r.color.clone(),
                    font: r.font.clone(),
                    size: r.size,
                },
            );
        }
    }
    out
}

/// Continuous cross-paragraph character-level delete/cut:
/// Deletes characters from `(start_block, start_utf16)` through `(end_block, end_utf16)`.
/// Merges the surviving prefix of `start_block` with the surviving suffix of `end_block`,
/// preserving inline formatting runs, and deletes all intermediate blocks!
/// Returns the resulting focused block index.
pub fn delete_text_range(
    doc: &mut Document,
    start_block: usize,
    start_utf16: usize,
    end_block: usize,
    end_utf16: usize,
) -> usize {
    if doc.blocks.is_empty() {
        return 0;
    }
    let last_idx = doc.blocks.len() - 1;
    let clamped_start = start_block.min(last_idx);
    let clamped_end = end_block.min(last_idx);
    let (sb, so, eb, eo) = if clamped_start < clamped_end
        || (clamped_start == clamped_end && start_utf16 <= end_utf16)
    {
        (clamped_start, start_utf16, clamped_end, end_utf16)
    } else {
        (clamped_end, end_utf16, clamped_start, start_utf16)
    };

    let active_rev = if doc.revisions.active {
        Some(doc.revisions.active_set_id)
    } else {
        None
    };

    if sb == eb {
        let mut needs_smart_type = false;
        if let ContentBlock::Paragraph(p) = &mut doc.blocks[sb] {
            needs_smart_type = matches!(
                p.element_type,
                ElementType::Character | ElementType::SceneHeading
            );
            let total_u16: usize = p.runs.iter().map(|r| r.text.encode_utf16().count()).sum();
            let mut merged = slice_runs_utf16(&p.runs, 0, so.min(total_u16));
            let suffix = slice_runs_utf16(&p.runs, eo.min(total_u16), total_u16);
            merged.extend(suffix);
            if merged.is_empty() {
                merged.push(crate::model::TextRun::plain(""));
            }
            p.runs = merged;
            if let Some(rev) = active_rev {
                p.revision_id = Some(rev);
            }
        }
        if needs_smart_type {
            doc.refresh_smart_type();
        }
        return sb;
    }

    // Cross-paragraph deletion: preserve prefix of sb + suffix of eb
    let suffix_runs = match &doc.blocks[eb] {
        ContentBlock::Paragraph(ep) => {
            let total_u16: usize = ep.runs.iter().map(|r| r.text.encode_utf16().count()).sum();
            slice_runs_utf16(&ep.runs, eo.min(total_u16), total_u16)
        }
        ContentBlock::DualDialogue(_) => Vec::new(),
    };

    if let ContentBlock::Paragraph(sp) = &mut doc.blocks[sb] {
        let total_u16: usize = sp.runs.iter().map(|r| r.text.encode_utf16().count()).sum();
        let mut merged = slice_runs_utf16(&sp.runs, 0, so.min(total_u16));
        for r in suffix_runs {
            push_run_coalesced(&mut merged, r);
        }
        if merged.is_empty() {
            merged.push(crate::model::TextRun::plain(""));
        }
        sp.runs = merged;
        if let Some(rev) = active_rev {
            sp.revision_id = Some(rev);
        }
        doc.blocks.drain((sb + 1)..=eb);
    } else {
        // Start block is DualDialogue: delete inclusive range and preserve surviving suffix_runs if any!
        doc.blocks.drain(sb..=eb);
        if !suffix_runs.is_empty() {
            let mut p = Paragraph::new(ElementType::Action, "");
            p.runs = suffix_runs;
            if let Some(rev) = active_rev {
                p.revision_id = Some(rev);
            }
            doc.blocks.insert(sb.min(doc.blocks.len()), ContentBlock::Paragraph(p));
        } else if doc.blocks.is_empty() {
            doc.blocks
                .push(ContentBlock::Paragraph(Paragraph::new(ElementType::Action, "")));
        }
    }

    doc.refresh_smart_type();
    sb.min(doc.blocks.len().saturating_sub(1))
}

/// Full-text block search across both `Paragraph` and `DualDialogue` blocks.
/// Returns sorted 0-based block indices containing `query`.
pub fn search_blocks(doc: &Document, query: &str, case_sensitive: bool) -> Vec<usize> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let ascii_needle = query.is_ascii();
    let needle_bytes = query.as_bytes();
    let needle_lower = if case_sensitive {
        String::new()
    } else {
        query.to_lowercase()
    };

    let matches_para = |p: &Paragraph| -> bool {
        if p.runs.len() == 1 {
            let txt = p.runs[0].text.as_str();
            if case_sensitive {
                return txt.contains(query);
            }
            if ascii_needle && txt.is_ascii() {
                return txt
                    .as_bytes()
                    .windows(needle_bytes.len())
                    .any(|w| w.eq_ignore_ascii_case(needle_bytes));
            }
            return txt.to_lowercase().contains(&needle_lower);
        }
        let txt = p.plain_text();
        if case_sensitive {
            txt.contains(query)
        } else if ascii_needle && txt.is_ascii() {
            txt.as_bytes()
                .windows(needle_bytes.len())
                .any(|w| w.eq_ignore_ascii_case(needle_bytes))
        } else {
            txt.to_lowercase().contains(&needle_lower)
        }
    };

    let mut hits = Vec::new();
    for (idx, blk) in doc.blocks.iter().enumerate() {
        let matched = match blk {
            ContentBlock::Paragraph(p) => matches_para(p),
            ContentBlock::DualDialogue(dd) => {
                dd.left.iter().chain(dd.right.iter()).any(matches_para)
            }
        };
        if matched {
            hits.push(idx);
        }
    }
    hits
}

/// Smart screenplay clipboard parser: turns pasted multi-line text into properly typed
/// `(ElementType, text)` blocks matching standard cinema syntax.
pub fn parse_multiline_paste(raw: &str) -> Vec<(ElementType, String)> {
    let mut out = Vec::new();
    let mut prev_type = ElementType::Action;

    for raw_line in raw.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let upper = line.to_uppercase();
        let char_len = line.chars().count();
        let el = if upper.starts_with("INT. ")
            || upper.starts_with("EXT. ")
            || upper.starts_with("INT./EXT. ")
            || upper.starts_with("EXT./INT. ")
            || upper.starts_with("I/E. ")
            || upper.starts_with("EST. ")
        {
            ElementType::SceneHeading
        } else if (upper.ends_with("TO:")
            || upper == "FADE IN:"
            || upper == "FADE OUT."
            || upper == "INTERCUT:"
            || upper == "DISSOLVE:")
            && char_len <= 32
        {
            ElementType::Transition
        } else if line.starts_with('(')
            && line.ends_with(')')
            && matches!(prev_type, ElementType::Character | ElementType::Dialogue)
        {
            ElementType::Parenthetical
        } else if line == upper
            && (2..=36).contains(&char_len)
            && line.chars().any(|c| c.is_alphabetic())
            && !line.ends_with('.')
            && !line.ends_with('!')
            && !line.ends_with('?')
            && prev_type != ElementType::Character
        {
            ElementType::Character
        } else if matches!(prev_type, ElementType::Character | ElementType::Parenthetical) {
            ElementType::Dialogue
        } else {
            ElementType::Action
        };

        out.push((el.clone(), line.to_string()));
        prev_type = el;
    }
    out
}

/// Parse and insert multi-line screenplay clipboard text at `block_index`.
/// Replaces `block_index` if it is an empty paragraph; otherwise inserts immediately after it.
/// Returns `(target_block_index, inserted_count)`.
pub fn paste_screenplay_text(
    doc: &mut Document,
    block_index: usize,
    raw: &str,
) -> Option<(usize, usize)> {
    let parsed = parse_multiline_paste(raw);
    if parsed.is_empty() {
        return None;
    }
    let active_rev = if doc.revisions.active {
        Some(doc.revisions.active_set_id)
    } else {
        None
    };

    let created: Vec<ContentBlock> = parsed
        .into_iter()
        .map(|(et, text)| {
            let mut p = Paragraph::new(et, text);
            p.revision_id = active_rev;
            if let Some(rev) = active_rev {
                for r in &mut p.runs {
                    r.revision_id = Some(rev);
                }
            }
            ContentBlock::Paragraph(p)
        })
        .collect();
    let count = created.len();

    let safe_idx = block_index.min(doc.blocks.len().saturating_sub(1));
    let is_current_empty = matches!(
        doc.blocks.get(safe_idx),
        Some(ContentBlock::Paragraph(p)) if p.plain_text().trim().is_empty()
    );

    let target_idx = if doc.blocks.is_empty() {
        doc.blocks.extend(created);
        count.saturating_sub(1)
    } else if is_current_empty {
        doc.blocks.splice(safe_idx..=safe_idx, created);
        safe_idx + count - 1
    } else {
        doc.blocks.splice((safe_idx + 1)..(safe_idx + 1), created);
        safe_idx + count
    };

    doc.refresh_smart_type();
    Some((target_idx, count))
}

/// Toggle inline style (`"bold"`, `"italic"`, `"underline"`, `"strikethrough"`) across UTF-16
/// code-unit range `[start_utf16, end_utf16)` (or the entire paragraph if `start == end`).
pub fn toggle_run_style_utf16(
    runs: &[TextRun],
    prop: &str,
    start_utf16: usize,
    end_utf16: usize,
    active_rev_id: Option<u32>,
) -> Vec<TextRun> {
    struct StyleCell {
        ch: char,
        style: TextStyle,
        font: Option<String>,
        size: Option<f64>,
        color: Option<String>,
        rev: Option<u32>,
    }
    let mut cells: Vec<StyleCell> = Vec::new();
    let mut u16_offsets: Vec<usize> = Vec::new();
    let mut pos = 0usize;
    for r in runs {
        for ch in r.text.chars() {
            u16_offsets.push(pos);
            pos += ch.len_utf16();
            cells.push(StyleCell {
                ch,
                style: r.style,
                font: r.font.clone(),
                size: r.size,
                color: r.color.clone(),
                rev: r.revision_id,
            });
        }
    }
    if cells.is_empty() {
        return vec![TextRun::plain("")];
    }

    let (lo_u16, hi_u16) = if start_utf16 == end_utf16 {
        (0, pos)
    } else if start_utf16 < end_utf16 {
        (start_utf16.min(pos), end_utf16.min(pos))
    } else {
        (end_utf16.min(pos), start_utf16.min(pos))
    };

    let get_prop = |s: &TextStyle| -> bool {
        match prop {
            "bold" => s.bold,
            "italic" => s.italic,
            "underline" => s.underline,
            "strikethrough" => s.strikethrough,
            _ => false,
        }
    };
    let set_prop = |s: &mut TextStyle, val: bool| match prop {
        "bold" => s.bold = val,
        "italic" => s.italic = val,
        "underline" => s.underline = val,
        "strikethrough" => s.strikethrough = val,
        _ => {}
    };

    let mut any_in_range = false;
    let mut all_already_set = true;
    for (i, cell) in cells.iter().enumerate() {
        let u = u16_offsets[i];
        if u >= lo_u16 && u < hi_u16 {
            any_in_range = true;
            if !get_prop(&cell.style) {
                all_already_set = false;
            }
        }
    }
    let next_val = if any_in_range { !all_already_set } else { true };

    for (i, cell) in cells.iter_mut().enumerate() {
        let u = u16_offsets[i];
        if u >= lo_u16 && u < hi_u16 {
            set_prop(&mut cell.style, next_val);
            if let Some(rid) = active_rev_id {
                cell.rev = Some(rid);
            }
        }
    }

    // Coalesce adjacent runs sharing identical style, font, size, color & revision_id
    let mut out: Vec<TextRun> = Vec::new();
    for cell in cells {
        if let Some(last) = out.last_mut() {
            if last.style == cell.style
                && last.revision_id == cell.rev
                && last.font == cell.font
                && last.size == cell.size
                && last.color == cell.color
            {
                last.text.push(cell.ch);
                continue;
            }
        }
        out.push(TextRun {
            text: cell.ch.to_string(),
            style: cell.style,
            font: cell.font,
            size: cell.size,
            color: cell.color,
            revision_id: cell.rev,
        });
    }
    if out.is_empty() {
        out.push(TextRun::plain(""));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_blocks_paste_and_toggle_run_style_work() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();
        let paste = "INT. COFFEE SHOP - DAY\nElena enters.\nELENA\n(whispering)\nWe have to leave now.\nCUT TO:";
        let (target, count) = paste_screenplay_text(&mut doc, 0, paste).expect("paste");
        assert_eq!(count, 6);
        assert_eq!(target, 5);

        let hits = search_blocks(&doc, "elena", false);
        assert_eq!(hits.len(), 2);
        let cs_hits = search_blocks(&doc, "ELENA", true);
        assert_eq!(cs_hits.len(), 1);

        let runs = vec![TextRun::plain("Hello world")];
        let bolded = toggle_run_style_utf16(&runs, "bold", 6, 11, None);
        assert_eq!(bolded.len(), 2);
        assert!(!bolded[0].style.bold);
        assert_eq!(bolded[0].text, "Hello ");
        assert!(bolded[1].style.bold);
        assert_eq!(bolded[1].text, "world");

        // Toggle off coalesces back into a single plain run
        let unbolded = toggle_run_style_utf16(&bolded, "bold", 6, 11, None);
        assert_eq!(unbolded.len(), 1);
        assert!(!unbolded[0].style.bold);
        assert_eq!(unbolded[0].text, "Hello world");
    }
}
