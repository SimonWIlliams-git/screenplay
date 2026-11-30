use crate::model::*;

/// Import a standard Fountain (`.fountain`) screenplay into a US Letter Final Draft 13 `Document`.
pub fn import_fountain(input: &str) -> Document {
    let mut doc = Document::new_us_letter_screenplay();
    doc.blocks.clear();

    let lines: Vec<&str> = input.lines().collect();
    let mut idx = 0;

    // Parse optional Fountain Title Page key:value block at start of file
    let mut saw_title_meta = false;
    while idx < lines.len() {
        let line = lines[idx];
        if line.trim().is_empty() {
            if saw_title_meta {
                idx += 1;
            }
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            match key.as_str() {
                "title" => {
                    doc.title_page.title = val;
                    doc.title_page.enabled = true;
                    saw_title_meta = true;
                    idx += 1;
                    continue;
                }
                "credit" => {
                    doc.title_page.credit = val;
                    saw_title_meta = true;
                    idx += 1;
                    continue;
                }
                "author" | "authors" => {
                    doc.title_page.author = val;
                    saw_title_meta = true;
                    idx += 1;
                    continue;
                }
                "source" => {
                    doc.title_page.source = val;
                    saw_title_meta = true;
                    idx += 1;
                    continue;
                }
                "draft date" => {
                    doc.title_page.draft_date = val;
                    saw_title_meta = true;
                    idx += 1;
                    continue;
                }
                "contact" => {
                    doc.title_page.contact = val;
                    saw_title_meta = true;
                    idx += 1;
                    continue;
                }
                "copyright" => {
                    doc.title_page.copyright = val;
                    saw_title_meta = true;
                    idx += 1;
                    continue;
                }
                _ => break,
            }
        } else {
            break;
        }
    }

    let mut in_dialogue = false;
    let mut force_new_page = false;

    while idx < lines.len() {
        let raw = lines[idx];
        let trimmed = raw.trim();
        idx += 1;

        if trimmed.is_empty() {
            in_dialogue = false;
            continue;
        }

        if trimmed.chars().all(|c| c == '=') && trimmed.len() >= 3 {
            force_new_page = true;
            in_dialogue = false;
            continue;
        }

        let mut para = if let Some(forced) = trimmed.strip_prefix('.') {
            in_dialogue = false;
            Paragraph::new(ElementType::SceneHeading, forced.trim())
        } else if is_scene_heading(trimmed) {
            in_dialogue = false;
            Paragraph::new(ElementType::SceneHeading, trimmed)
        } else if let Some(forced_trans) = trimmed.strip_prefix('>') {
            if forced_trans.ends_with('<') {
                // Centered text -> General centered
                let mut p = Paragraph::new(
                    ElementType::Action,
                    forced_trans.trim_end_matches('<').trim(),
                );
                p.alignment_override = Some(Alignment::Center);
                p
            } else {
                in_dialogue = false;
                Paragraph::new(ElementType::Transition, forced_trans.trim())
            }
        } else if is_transition(trimmed) && !in_dialogue {
            in_dialogue = false;
            Paragraph::new(ElementType::Transition, trimmed)
        } else if in_dialogue {
            if trimmed.starts_with('(') && trimmed.ends_with(')') {
                Paragraph::new(ElementType::Parenthetical, trimmed)
            } else {
                Paragraph::new(ElementType::Dialogue, trimmed)
            }
        } else if let Some(forced_char) = trimmed.strip_prefix('@') {
            in_dialogue = true;
            Paragraph::new(ElementType::Character, forced_char.trim())
        } else if is_character_cue(trimmed, lines.get(idx).copied()) {
            in_dialogue = true;
            Paragraph::new(ElementType::Character, trimmed.trim_end_matches('^').trim())
        } else {
            Paragraph::new(ElementType::Action, trimmed.trim_start_matches('!'))
        };

        if force_new_page {
            para.starts_new_page = true;
            force_new_page = false;
        }

        doc.blocks.push(ContentBlock::Paragraph(para));
    }

    if doc.blocks.is_empty() {
        doc.blocks
            .push(ContentBlock::Paragraph(Paragraph::new(ElementType::SceneHeading, "")));
    }

    doc.refresh_smart_type();
    doc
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

/// Export a `Document` to standard `.fountain` plain text.
pub fn export_fountain(doc: &Document) -> String {
    let mut out = String::new();
    if doc.title_page.enabled {
        if !doc.title_page.title.is_empty() {
            out.push_str(&format!("Title: {}\n", doc.title_page.title));
        }
        if !doc.title_page.credit.is_empty() {
            out.push_str(&format!("Credit: {}\n", doc.title_page.credit));
        }
        if !doc.title_page.author.is_empty() {
            out.push_str(&format!("Author: {}\n", doc.title_page.author));
        }
        if !doc.title_page.source.is_empty() {
            out.push_str(&format!("Source: {}\n", doc.title_page.source));
        }
        if !doc.title_page.draft_date.is_empty() {
            out.push_str(&format!("Draft date: {}\n", doc.title_page.draft_date));
        }
        if !doc.title_page.contact.is_empty() {
            out.push_str(&format!("Contact: {}\n", doc.title_page.contact));
        }
        out.push('\n');
    }

    for block in &doc.blocks {
        match block {
            ContentBlock::Paragraph(p) => write_fountain_para(&mut out, p, false),
            ContentBlock::DualDialogue(dd) => {
                for p in &dd.left {
                    write_fountain_para(&mut out, p, false);
                }
                for (i, p) in dd.right.iter().enumerate() {
                    write_fountain_para(&mut out, p, i == 0 && p.element_type == ElementType::Character);
                }
            }
        }
    }

    out
}

fn write_fountain_para(out: &mut String, p: &Paragraph, dual_caret: bool) {
    if p.starts_new_page {
        out.push_str("\n===\n\n");
    }
    let txt = p.plain_text();
    match p.element_type {
        ElementType::SceneHeading => {
            out.push('\n');
            if !is_scene_heading(&txt) {
                out.push('.');
            }
            out.push_str(&txt.to_uppercase());
            out.push_str("\n\n");
        }
        ElementType::Action | ElementType::Shot | ElementType::General => {
            out.push_str(&txt);
            out.push_str("\n\n");
        }
        ElementType::Character => {
            out.push('\n');
            out.push_str(&txt.to_uppercase());
            if dual_caret {
                out.push_str(" ^");
            }
            out.push('\n');
        }
        ElementType::Parenthetical | ElementType::Dialogue => {
            out.push_str(&txt);
            out.push('\n');
        }
        ElementType::Transition => {
            out.push('\n');
            if !is_transition(&txt) {
                out.push_str("> ");
            }
            out.push_str(&txt.to_uppercase());
            out.push_str("\n\n");
        }
        ElementType::Custom(_) => {
            out.push_str(&txt);
            out.push_str("\n\n");
        }
    }
}
