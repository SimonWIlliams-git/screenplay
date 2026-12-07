use crate::model::*;

/// Import a standard Fountain (`.fountain` / `.highland`) screenplay into a US Letter `Document`.
/// Supports multiline Title Page blocks, `/* boneyard */`, `[[notes]]` (converted to `ScriptNote`),
/// `# Section` & `= Synopsis` filtering, `#scene_number#` tags, `^` Dual Dialogue merging,
/// `===` page breaks, `>centered<`, and inline `**bold**`, `*italic*`, `_underline_` runs.
pub fn import_fountain(input: &str) -> Document {
    let mut doc = Document::new_us_letter_screenplay();
    doc.blocks.clear();

    // Strip UTF-8 BOM and `/* ... */` boneyard comments cleanly
    let clean_input = strip_fountain_boneyard(input.trim_start_matches('\u{FEFF}'));
    let lines: Vec<&str> = clean_input.lines().collect();
    let mut idx = 0;

    // Parse optional Fountain Title Page key:value block (including multiline indented values!)
    let mut saw_title_meta = false;
    let mut last_meta_key: Option<String> = None;
    while idx < lines.len() {
        let line = lines[idx];
        if line.trim().is_empty() {
            if saw_title_meta {
                idx += 1;
            }
            break;
        }
        // Multiline continuation value (starts with 3+ spaces or a tab)
        if saw_title_meta
            && (line.starts_with("   ") || line.starts_with('\t'))
            && last_meta_key.is_some()
        {
            let cont = strip_title_markdown(line.trim());
            if let Some(ref key) = last_meta_key {
                append_title_meta(&mut doc, key, &cont);
            }
            idx += 1;
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = strip_title_markdown(v.trim());
            if is_title_meta_key(&key) {
                if !saw_title_meta {
                    doc.title_page.title.clear();
                    doc.title_page.credit.clear();
                    doc.title_page.author.clear();
                    doc.title_page.source.clear();
                    doc.title_page.draft_date.clear();
                    doc.title_page.contact.clear();
                    doc.title_page.copyright.clear();
                }
                if !val.is_empty() {
                    append_title_meta(&mut doc, &key, &val);
                }
                doc.title_page.enabled = true;
                saw_title_meta = true;
                last_meta_key = Some(key);
                idx += 1;
                continue;
            }
            break;
        } else {
            break;
        }
    }

    let mut in_dialogue = false;
    let mut force_new_page = false;
    let mut dual_right_buf: Option<Vec<Paragraph>> = None;

    let flush_dual = |doc: &mut Document, buf: &mut Option<Vec<Paragraph>>| {
        if let Some(right) = buf.take() {
            if !right.is_empty() {
                if let Some(left) = pop_trailing_dialogue_group(&mut doc.blocks) {
                    doc.blocks.push(ContentBlock::DualDialogue(DualDialogueBlock {
                        id: uuid::Uuid::new_v4().to_string(),
                        left,
                        right,
                    }));
                } else {
                    for p in right {
                        doc.blocks.push(ContentBlock::Paragraph(p));
                    }
                }
            }
        }
    };

    while idx < lines.len() {
        let raw = lines[idx];
        let trimmed = raw.trim();
        idx += 1;

        if trimmed.is_empty() {
            in_dialogue = false;
            flush_dual(&mut doc, &mut dual_right_buf);
            continue;
        }

        // Page break `===`
        if trimmed.chars().all(|c| c == '=') && trimmed.len() >= 3 {
            flush_dual(&mut doc, &mut dual_right_buf);
            force_new_page = true;
            in_dialogue = false;
            continue;
        }

        // Skip Fountain `# Section` headers and `= Synopsis` lines
        if trimmed.starts_with('#') || trimmed.starts_with('=') {
            continue;
        }

        // Extract inline `[[note]]` annotations
        let (without_notes, extracted_notes) = extract_fountain_notes(trimmed);
        let text_clean = without_notes.trim();
        if text_clean.is_empty() {
            // Standalone note line attaches to the previous paragraph if one exists
            if !extracted_notes.is_empty() {
                if let Some(ContentBlock::Paragraph(prev)) = doc.blocks.last_mut() {
                    for nt in extracted_notes {
                        prev.notes.push(ScriptNote {
                            id: uuid::Uuid::new_v4().to_string(),
                            author: "Import".to_string(),
                            color: "#F59E0B".to_string(),
                            text: nt,
                        });
                    }
                }
            }
            continue;
        }

        let mut is_dual_cue = false;
        let mut scene_num: Option<String> = None;

        let mut para = if let Some(forced) = text_clean.strip_prefix('.') {
            in_dialogue = false;
            flush_dual(&mut doc, &mut dual_right_buf);
            let (body, snum) = strip_fountain_scene_number(forced.trim());
            scene_num = snum;
            build_styled_paragraph(ElementType::SceneHeading, body)
        } else if is_scene_heading(text_clean) {
            in_dialogue = false;
            flush_dual(&mut doc, &mut dual_right_buf);
            let (body, snum) = strip_fountain_scene_number(text_clean);
            scene_num = snum;
            build_styled_paragraph(ElementType::SceneHeading, body)
        } else if let Some(forced_trans) = text_clean.strip_prefix('>') {
            flush_dual(&mut doc, &mut dual_right_buf);
            if forced_trans.ends_with('<') {
                let mut p = build_styled_paragraph(
                    ElementType::Action,
                    forced_trans.trim_end_matches('<').trim(),
                );
                p.alignment_override = Some(Alignment::Center);
                p
            } else {
                in_dialogue = false;
                build_styled_paragraph(ElementType::Transition, forced_trans.trim())
            }
        } else if is_transition(text_clean) && !in_dialogue {
            in_dialogue = false;
            flush_dual(&mut doc, &mut dual_right_buf);
            build_styled_paragraph(ElementType::Transition, text_clean)
        } else if in_dialogue {
            let mut p = build_styled_paragraph(ElementType::Dialogue, text_clean);
            let plain = p.plain_text();
            let plain_trimmed = plain.trim();
            if plain_trimmed.starts_with('(') && plain_trimmed.ends_with(')') {
                p.element_type = ElementType::Parenthetical;
            }
            p
        } else if let Some(forced_char) = text_clean.strip_prefix('@') {
            in_dialogue = true;
            let fc = forced_char.trim();
            if let Some(stripped) = fc.strip_suffix('^') {
                is_dual_cue = true;
                build_styled_paragraph(ElementType::Character, stripped.trim())
            } else {
                flush_dual(&mut doc, &mut dual_right_buf);
                build_styled_paragraph(ElementType::Character, fc)
            }
        } else if is_character_cue(text_clean, lines.get(idx).copied()) {
            in_dialogue = true;
            if let Some(stripped) = text_clean.strip_suffix('^') {
                is_dual_cue = true;
                build_styled_paragraph(ElementType::Character, stripped.trim())
            } else {
                flush_dual(&mut doc, &mut dual_right_buf);
                build_styled_paragraph(ElementType::Character, text_clean)
            }
        } else {
            flush_dual(&mut doc, &mut dual_right_buf);
            build_styled_paragraph(ElementType::Action, text_clean.trim_start_matches('!'))
        };

        if let Some(sn) = scene_num {
            para.scene_properties = Some(SceneProperties {
                number: Some(sn),
                ..Default::default()
            });
        }
        for nt in extracted_notes {
            para.notes.push(ScriptNote {
                id: uuid::Uuid::new_v4().to_string(),
                author: "Import".to_string(),
                color: "#F59E0B".to_string(),
                text: nt,
            });
        }
        if force_new_page {
            para.starts_new_page = true;
            force_new_page = false;
        }

        if is_dual_cue {
            flush_dual(&mut doc, &mut dual_right_buf);
            dual_right_buf = Some(vec![para]);
        } else if let Some(ref mut buf) = dual_right_buf {
            buf.push(para);
        } else {
            doc.blocks.push(ContentBlock::Paragraph(para));
        }
    }

    flush_dual(&mut doc, &mut dual_right_buf);

    if doc.blocks.is_empty() {
        doc.blocks
            .push(ContentBlock::Paragraph(Paragraph::new(ElementType::SceneHeading, "")));
    }

    doc.refresh_smart_type();
    doc
}

fn is_title_meta_key(key: &str) -> bool {
    matches!(
        key,
        "title"
            | "credit"
            | "author"
            | "authors"
            | "source"
            | "draft date"
            | "date"
            | "contact"
            | "copyright"
            | "notes"
    )
}

fn append_title_meta(doc: &mut Document, key: &str, val: &str) {
    if val.is_empty() {
        return;
    }
    let append = |slot: &mut String, v: &str| {
        if !slot.is_empty() {
            slot.push(' ');
        }
        slot.push_str(v);
    };
    match key {
        "title" => append(&mut doc.title_page.title, val),
        "credit" => append(&mut doc.title_page.credit, val),
        "author" | "authors" => append(&mut doc.title_page.author, val),
        "source" => append(&mut doc.title_page.source, val),
        "draft date" | "date" => append(&mut doc.title_page.draft_date, val),
        "contact" => append(&mut doc.title_page.contact, val),
        "copyright" => append(&mut doc.title_page.copyright, val),
        _ => {}
    }
}

fn strip_title_markdown(s: &str) -> String {
    s.replace(['*', '_'], "").trim().to_string()
}

fn strip_fountain_boneyard(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while !rest.is_empty() {
        let next_boneyard = rest.find("/*");
        let next_note = rest.find("[[");
        match (next_boneyard, next_note) {
            (Some(b), Some(n)) if n < b => {
                if let Some(end_rel) = rest[n + 2..].find("]]") {
                    let end = n + 2 + end_rel + 2;
                    out.push_str(&rest[..end]);
                    rest = &rest[end..];
                } else {
                    out.push_str(&rest[..b]);
                    let after = &rest[b + 2..];
                    if let Some(end) = after.find("*/") {
                        rest = &after[end + 2..];
                    } else {
                        return out;
                    }
                }
            }
            (Some(b), _) => {
                out.push_str(&rest[..b]);
                let after = &rest[b + 2..];
                if let Some(end) = after.find("*/") {
                    rest = &after[end + 2..];
                } else {
                    return out;
                }
            }
            (None, _) => {
                out.push_str(rest);
                break;
            }
        }
    }
    out
}

fn extract_fountain_notes(line: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(line.len());
    let mut notes = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find("[[") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find("]]") {
            let note_txt = after[..end].trim();
            if !note_txt.is_empty() {
                notes.push(note_txt.to_string());
            }
            rest = &after[end + 2..];
        } else {
            out.push_str(&rest[start..]);
            return (out, notes);
        }
    }
    out.push_str(rest);
    (out, notes)
}

fn strip_fountain_scene_number(s: &str) -> (&str, Option<String>) {
    if let Some(without_end) = s.strip_suffix('#') {
        if let Some(open) = without_end.rfind('#') {
            let num = without_end[open + 1..].trim();
            if !num.is_empty()
                && num.len() <= 12
                && num
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
            {
                return (without_end[..open].trim_end(), Some(num.to_string()));
            }
        }
    }
    (s, None)
}

fn pop_trailing_dialogue_group(blocks: &mut Vec<ContentBlock>) -> Option<Vec<Paragraph>> {
    let mut rev_group = Vec::new();
    let mut saw_character = false;
    while let Some(ContentBlock::Paragraph(p)) = blocks.last() {
        match p.element_type {
            ElementType::Dialogue | ElementType::Parenthetical => {
                if let Some(ContentBlock::Paragraph(popped)) = blocks.pop() {
                    rev_group.push(popped);
                }
            }
            ElementType::Character => {
                if let Some(ContentBlock::Paragraph(popped)) = blocks.pop() {
                    rev_group.push(popped);
                }
                saw_character = true;
                break;
            }
            _ => break,
        }
    }
    if saw_character && !rev_group.is_empty() {
        rev_group.reverse();
        Some(rev_group)
    } else {
        // Restore popped blocks if no Character header was found
        while let Some(p) = rev_group.pop() {
            blocks.push(ContentBlock::Paragraph(p));
        }
        None
    }
}

fn build_styled_paragraph(element_type: ElementType, raw: &str) -> Paragraph {
    let runs = parse_fountain_inline_runs(raw);
    let mut p = Paragraph::new(element_type, "");
    p.runs = if runs.is_empty() {
        vec![TextRun::plain(raw)]
    } else {
        runs
    };
    p
}

/// Parse Fountain inline `***bold italic***`, `**bold**`, `*italic*`, and `_underline_` into `TextRun`s.
fn parse_fountain_inline_runs(input: &str) -> Vec<TextRun> {
    if !input.contains('*') && !input.contains('_') {
        return vec![TextRun::plain(input)];
    }
    let bytes = input.as_bytes();
    let mut runs: Vec<TextRun> = Vec::new();
    let mut buf = String::new();
    let mut style = TextStyle::default();
    let mut i = 0usize;

    let flush = |buf: &mut String, style: &TextStyle, runs: &mut Vec<TextRun>| {
        if !buf.is_empty() {
            let mut r = TextRun::plain(std::mem::take(buf));
            r.style = *style;
            runs.push(r);
        }
    };

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() && matches!(bytes[i + 1], b'*' | b'_') {
            buf.push(bytes[i + 1] as char);
            i += 2;
            continue;
        }
        if bytes[i..].starts_with(b"***")
            && ((style.bold && style.italic)
                || (!style.bold && !style.italic && input[i + 3..].contains("***")))
        {
            flush(&mut buf, &style, &mut runs);
            let next = !(style.bold && style.italic);
            style.bold = next;
            style.italic = next;
            i += 3;
            continue;
        }
        if bytes[i..].starts_with(b"**") && (style.bold || input[i + 2..].contains("**")) {
            flush(&mut buf, &style, &mut runs);
            style.bold = !style.bold;
            i += 2;
            continue;
        }
        if bytes[i] == b'*' && (style.italic || input[i + 1..].contains('*')) {
            flush(&mut buf, &style, &mut runs);
            style.italic = !style.italic;
            i += 1;
            continue;
        }
        if bytes[i] == b'_'
            && (style.underline
                || input[i + 1..].find('_').is_some_and(|rel| {
                    let close = i + 1 + rel;
                    let left_boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
                    let right_boundary =
                        close + 1 >= bytes.len() || !bytes[close + 1].is_ascii_alphanumeric();
                    left_boundary || right_boundary
                }))
        {
            flush(&mut buf, &style, &mut runs);
            style.underline = !style.underline;
            i += 1;
            continue;
        }
        if let Some(ch) = input[i..].chars().next() {
            buf.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    flush(&mut buf, &style, &mut runs);
    runs
}

fn is_scene_heading(s: &str) -> bool {
    let u = s.to_ascii_uppercase();
    u.starts_with("INT.")
        || u.starts_with("EXT.")
        || u.starts_with("INT ")
        || u.starts_with("EXT ")
        || u.starts_with("INT./EXT.")
        || u.starts_with("EXT./INT.")
        || u.starts_with("I/E.")
        || u.starts_with("EST.")
}

fn is_transition(s: &str) -> bool {
    s.ends_with("TO:") && s.chars().all(|c| !c.is_lowercase())
}

fn is_character_cue(s: &str, next_line: Option<&str>) -> bool {
    let has_next_non_empty = next_line.map(|n| !n.trim().is_empty()).unwrap_or(false);
    if !has_next_non_empty {
        return false;
    }
    let has_alpha = s.chars().any(|c| c.is_alphabetic());
    has_alpha && s.chars().all(|c| !c.is_lowercase()) && !s.ends_with(':')
}

fn write_fountain_title_field(out: &mut String, key: &str, value: &str) {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return;
    }
    let mut lines = trimmed.lines();
    if let Some(first) = lines.next() {
        let rest: Vec<&str> = lines.collect();
        if rest.is_empty() {
            out.push_str(&format!("{}: {}\n", key, first));
        } else {
            out.push_str(&format!("{}:\n   {}\n", key, first));
            for l in rest {
                out.push_str(&format!("   {}\n", l));
            }
        }
    }
}

/// Export a `Document` to standard `.fountain` plain text.
pub fn export_fountain(doc: &Document) -> String {
    let mut out = String::new();
    if doc.title_page.enabled {
        write_fountain_title_field(&mut out, "Title", &doc.title_page.title);
        write_fountain_title_field(&mut out, "Credit", &doc.title_page.credit);
        write_fountain_title_field(&mut out, "Author", &doc.title_page.author);
        write_fountain_title_field(&mut out, "Source", &doc.title_page.source);
        write_fountain_title_field(&mut out, "Draft date", &doc.title_page.draft_date);
        write_fountain_title_field(&mut out, "Contact", &doc.title_page.contact);
        write_fountain_title_field(&mut out, "Copyright", &doc.title_page.copyright);
        out.push('\n');
    }

    let mut in_dialogue = false;
    for block in &doc.blocks {
        match block {
            ContentBlock::Paragraph(p) => {
                let stays_dialogue = matches!(
                    p.element_type,
                    ElementType::Parenthetical | ElementType::Dialogue
                );
                if in_dialogue && !stays_dialogue && !out.ends_with("\n\n") {
                    out.push('\n');
                }
                write_fountain_para(&mut out, p, false);
                in_dialogue = matches!(
                    p.element_type,
                    ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
                );
            }
            ContentBlock::DualDialogue(dd) => {
                if in_dialogue && !out.ends_with("\n\n") {
                    out.push('\n');
                }
                for p in &dd.left {
                    write_fountain_para(&mut out, p, false);
                }
                for (i, p) in dd.right.iter().enumerate() {
                    write_fountain_para(&mut out, p, i == 0 && p.element_type == ElementType::Character);
                }
                if !out.ends_with("\n\n") {
                    out.push('\n');
                }
                in_dialogue = false;
            }
        }
    }

    out
}

fn format_fountain_runs(runs: &[TextRun], uppercase: bool) -> String {
    let mut merged: Vec<(String, bool, bool, bool)> = Vec::new();
    for r in runs {
        if r.text.is_empty() {
            continue;
        }
        let b = r.style.bold;
        let i = r.style.italic;
        let u = r.style.underline;
        let chunk = if uppercase {
            r.text.to_uppercase()
        } else {
            r.text.clone()
        };
        if let Some((last_txt, lb, li, lu)) = merged.last_mut() {
            if *lb == b && *li == i && *lu == u {
                last_txt.push_str(&chunk);
                continue;
            }
        }
        merged.push((chunk, b, i, u));
    }

    let mut segments: Vec<(&str, bool, bool, bool)> = Vec::with_capacity(merged.len());
    for (txt, bold, italic, underline) in &merged {
        let (bold, italic, underline) = (*bold, *italic, *underline);
        if (!bold && !italic && !underline) || txt.trim().is_empty() {
            segments.push((txt.as_str(), false, false, false));
            continue;
        }
        let lead_len = txt.len() - txt.trim_start().len();
        let tail_start = txt.trim_end().len().max(lead_len);
        let (lead, rest) = txt.split_at(lead_len);
        let (core, trail) = rest.split_at(tail_start - lead_len);
        if !lead.is_empty() {
            segments.push((lead, false, false, false));
        }
        segments.push((core, bold, italic, underline));
        if !trail.is_empty() {
            segments.push((trail, false, false, false));
        }
    }

    // Only keep underline markers on contiguous underlined spans where at least one side
    // sits at a non-alphanumeric boundary (matching `parse_fountain_inline_runs`).
    let mut i = 0;
    while i < segments.len() {
        if !segments[i].3 {
            i += 1;
            continue;
        }
        let start = i;
        while i < segments.len() && segments[i].3 {
            i += 1;
        }
        let end = i - 1;
        let left_boundary = start == 0
            || !segments[start - 1]
                .0
                .ends_with(|c: char| c.is_ascii_alphanumeric());
        let right_boundary = end + 1 == segments.len()
            || !segments[end + 1]
                .0
                .starts_with(|c: char| c.is_ascii_alphanumeric());
        if !left_boundary && !right_boundary {
            for seg in &mut segments[start..=end] {
                seg.3 = false;
            }
        }
    }

    let transition = |out: &mut String,
                      cur_b: &mut bool,
                      cur_i: &mut bool,
                      cur_u: &mut bool,
                      want_b: bool,
                      want_i: bool,
                      want_u: bool| {
        if *cur_b && *cur_i && !want_b && !want_i {
            out.push_str("***");
            *cur_b = false;
            *cur_i = false;
        } else {
            if *cur_b && !want_b {
                out.push_str("**");
                *cur_b = false;
            }
            if *cur_i && !want_i {
                out.push('*');
                *cur_i = false;
            }
        }
        if *cur_u && !want_u {
            out.push('_');
            *cur_u = false;
        }
        if !*cur_u && want_u {
            out.push('_');
            *cur_u = true;
        }
        if !*cur_b && !*cur_i && want_b && want_i {
            out.push_str("***");
            *cur_b = true;
            *cur_i = true;
        } else {
            if !*cur_b && want_b {
                out.push_str("**");
                *cur_b = true;
            }
            if !*cur_i && want_i {
                out.push('*');
                *cur_i = true;
            }
        }
    };

    let mut out = String::new();
    let (mut cur_b, mut cur_i, mut cur_u) = (false, false, false);
    for (txt, want_b, want_i, want_u) in segments {
        transition(
            &mut out, &mut cur_b, &mut cur_i, &mut cur_u, want_b, want_i, want_u,
        );
        out.push_str(txt);
    }
    transition(
        &mut out, &mut cur_b, &mut cur_i, &mut cur_u, false, false, false,
    );
    out
}

fn append_fountain_notes(out: &mut String, notes: &[ScriptNote]) {
    for note in notes {
        let cleaned = note.text.replace(['\r', '\n'], " ");
        let mut trimmed = cleaned.trim().to_string();
        while trimmed.contains("/*") {
            trimmed = trimmed.replace("/*", "/ *");
        }
        while trimmed.contains("]]") {
            trimmed = trimmed.replace("]]", "] ]");
        }
        if !trimmed.is_empty() {
            if trimmed.ends_with(']') {
                trimmed.push(' ');
            }
            out.push_str(" [[");
            out.push_str(&trimmed);
            out.push_str("]]");
        }
    }
}

fn write_fountain_para(out: &mut String, p: &Paragraph, dual_caret: bool) {
    if p.starts_new_page {
        out.push_str("\n===\n\n");
    }
    match p.element_type {
        ElementType::SceneHeading => {
            out.push('\n');
            let formatted = format_fountain_runs(&p.runs, true);
            if !is_scene_heading(&formatted) {
                out.push('.');
            }
            out.push_str(&formatted);
            if let Some(num) = p
                .scene_properties
                .as_ref()
                .and_then(|sp| sp.number.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                out.push_str(&format!(" #{}#", num));
            }
            append_fountain_notes(out, &p.notes);
            out.push_str("\n\n");
        }
        ElementType::Action
        | ElementType::Shot
        | ElementType::General
        | ElementType::Custom(_) => {
            let formatted = format_fountain_runs(&p.runs, false);
            if p.alignment_override == Some(Alignment::Center) && !formatted.trim().is_empty() {
                out.push_str(&format!("> {} <", formatted.trim()));
            } else {
                out.push_str(&formatted);
            }
            append_fountain_notes(out, &p.notes);
            out.push_str("\n\n");
        }
        ElementType::Character => {
            out.push('\n');
            out.push_str(&format_fountain_runs(&p.runs, true));
            if dual_caret {
                out.push_str(" ^");
            }
            append_fountain_notes(out, &p.notes);
            out.push('\n');
        }
        ElementType::Parenthetical | ElementType::Dialogue => {
            out.push_str(&format_fountain_runs(&p.runs, false));
            append_fountain_notes(out, &p.notes);
            out.push('\n');
        }
        ElementType::Transition => {
            out.push('\n');
            let formatted = format_fountain_runs(&p.runs, true);
            if !is_transition(&formatted) {
                out.push_str("> ");
            }
            out.push_str(&formatted);
            append_fountain_notes(out, &p.notes);
            out.push_str("\n\n");
        }
    }
}
