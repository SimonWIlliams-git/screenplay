//! Pure-Rust importers for **Fade In Pro (`.fadein` / `.osf`)** and **Highland 2 / Pro (`.highland`)**.
//!
//! - `.fadein` is a ZIP archive containing `document.xml` in Open Screenplay Format (OSF XML);
//!   raw uncompressed `.osf` XML files are also accepted directly.
//! - `.highland` is a ZIP-compressed TextBundle package containing `text.fountain` or `text.md`
//!   (at archive root or inside a `*.textbundle/` subfolder) plus optional `info.json`.
//!
//! Zero external dependencies beyond `flate2` and `quick-xml` already in `screenplay-core`.

use crate::doc_import::extract_zip_entry_by;
use crate::fdx::resolve_xml_ref;
use crate::fountain::import_fountain;
use crate::model::{
    Alignment, ContentBlock, Document, DualDialogueBlock, ElementType, PageLayout, Paragraph,
    SceneProperties, ScriptNote, TextRun, TextStyle,
};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

/// Import a **Highland 2 / Highland Pro** `.highland` file (ZIP TextBundle containing Fountain/Markdown).
pub fn import_highland(bytes: &[u8]) -> Result<Document, String> {
    if bytes.is_empty() {
        return Err("Empty .highland file.".to_string());
    }

    let is_zip = bytes.len() >= 4 && &bytes[..4] == b"PK\x03\x04";
    if !is_zip {
        // Fallback: allow plain UTF-8 Fountain saved with `.highland` extension
        let text = String::from_utf8_lossy(bytes);
        if text.trim().is_empty() {
            return Err("Invalid .highland file (not a ZIP archive or readable text).".to_string());
        }
        return Ok(import_fountain(&text));
    }

    // Priority 1: `text.fountain` or `*.fountain` (ignoring `__MACOSX/` resource forks)
    // Priority 2: `text.md` or `*.md`
    // Priority 3: `text.txt` or `*.txt`
    let (_, raw_script) = extract_zip_entry_by(bytes, |name| {
        !is_macos_junk(name) && basename_lower(name) == "text.fountain"
    })
    .or_else(|_| {
        extract_zip_entry_by(bytes, |name| {
            !is_macos_junk(name) && basename_lower(name).ends_with(".fountain")
        })
    })
    .or_else(|_| {
        extract_zip_entry_by(bytes, |name| {
            !is_macos_junk(name) && basename_lower(name) == "text.md"
        })
    })
    .or_else(|_| {
        extract_zip_entry_by(bytes, |name| {
            !is_macos_junk(name) && basename_lower(name).ends_with(".md")
        })
    })
    .or_else(|_| {
        extract_zip_entry_by(bytes, |name| {
            !is_macos_junk(name) && basename_lower(name).ends_with(".txt")
        })
    })
    .map_err(|_| {
        "No screenplay text file (text.fountain / text.md) found inside .highland archive."
            .to_string()
    })?;

    let text = String::from_utf8_lossy(&raw_script);
    let mut doc = import_fountain(&text);

    // Optional: detect A4 paper size from `info.json` or `resources.json` inside the bundle
    if let Ok((_, info_bytes)) = extract_zip_entry_by(bytes, |name| {
        !is_macos_junk(name) && basename_lower(name) == "info.json"
    }) {
        let info_lower = String::from_utf8_lossy(&info_bytes).to_ascii_lowercase();
        if info_lower.contains("\"a4\"") || info_lower.contains("a4paper") {
            doc.page_layout = PageLayout::a4_european();
        }
    }

    Ok(doc)
}

/// Import a **Fade In Pro** `.fadein` ZIP archive or raw Open Screenplay Format (`.osf`) XML file.
pub fn import_fadein(bytes: &[u8]) -> Result<Document, String> {
    if bytes.is_empty() {
        return Err("Empty .fadein file.".to_string());
    }

    let xml_bytes = if bytes.len() >= 4 && &bytes[..4] == b"PK\x03\x04" {
        let (_, data) = extract_zip_entry_by(bytes, |name| {
            !is_macos_junk(name) && basename_lower(name) == "document.xml"
        })
        .or_else(|_| {
            extract_zip_entry_by(bytes, |name| {
                !is_macos_junk(name) && basename_lower(name).ends_with(".xml")
            })
        })
        .map_err(|_| "No document.xml found inside .fadein archive.".to_string())?;
        data
    } else {
        bytes.to_vec()
    };

    let xml_str = String::from_utf8_lossy(&xml_bytes);
    let xml_trimmed = xml_str.trim_start_matches('\u{FEFF}').trim_start();
    if !xml_trimmed.starts_with('<') {
        return Err("Invalid .fadein / .osf file (expected ZIP archive or OSF XML).".to_string());
    }

    parse_osf_xml(xml_trimmed)
}

fn is_macos_junk(entry_name: &str) -> bool {
    let lower = entry_name.to_ascii_lowercase();
    lower.starts_with("__macosx/")
        || lower.contains("/__macosx/")
        || basename_lower(entry_name).starts_with("._")
}

fn basename_lower(entry_name: &str) -> String {
    entry_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(entry_name)
        .to_ascii_lowercase()
}

fn attr_val(e: &BytesStart<'_>, name: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref().eq_ignore_ascii_case(name) {
            return Some(
                attr.normalized_value(XmlVersion::Implicit1_0)
                    .unwrap_or_default()
                    .into_owned(),
            );
        }
    }
    None
}

fn attr_truthy(e: &BytesStart<'_>, names: &[&str]) -> bool {
    for &n in names {
        if let Some(v) = attr_val(e, n) {
            let lv = v.trim().to_ascii_lowercase();
            if matches!(lv.as_str(), "1" | "true" | "yes" | "on") {
                return true;
            }
        }
    }
    false
}

fn map_osf_style_to_element(style_name: &str) -> ElementType {
    match style_name.trim().to_ascii_lowercase().as_str() {
        "scene heading" | "sceneheading" | "slugline" | "slug" => ElementType::SceneHeading,
        "action" | "general" | "description" | "normal" | "normal text" => ElementType::Action,
        "character" | "character name" => ElementType::Character,
        "dialogue" | "dialog" => ElementType::Dialogue,
        "parenthetical" | "wryly" => ElementType::Parenthetical,
        "transition" => ElementType::Transition,
        "shot" => ElementType::Shot,
        "lyric" | "lyrics" => ElementType::Custom("Lyrics".to_string()),
        "new act" | "act" | "act break" | "act start" => ElementType::Custom("New Act".to_string()),
        "end of act" | "act end" => ElementType::Custom("End of Act".to_string()),
        _ => ElementType::Action,
    }
}

fn apply_inline_style_attrs(e: &BytesStart<'_>, base: &TextStyle) -> TextStyle {
    let mut st = *base;
    if attr_truthy(e, &["b", "bold"]) {
        st.bold = true;
    }
    if attr_truthy(e, &["i", "italic", "italics"]) {
        st.italic = true;
    }
    if attr_truthy(e, &["u", "underline"]) {
        st.underline = true;
    }
    if attr_truthy(e, &["s", "strike", "strikethrough", "strikeout"]) {
        st.strikethrough = true;
    }
    if let Some(style_str) = attr_val(e, "style") {
        let ls = style_str.to_ascii_lowercase();
        if ls.contains("bold") {
            st.bold = true;
        }
        if ls.contains("italic") {
            st.italic = true;
        }
        if ls.contains("underline") {
            st.underline = true;
        }
        if ls.contains("strike") {
            st.strikethrough = true;
        }
    }
    st
}

#[derive(Default)]
struct OsfParaBuilder {
    element_type: Option<ElementType>,
    is_synopsis: bool,
    runs: Vec<TextRun>,
    notes: Vec<ScriptNote>,
    scene_number: Option<String>,
    scene_color: Option<String>,
    omitted: bool,
    starts_new_page: bool,
    alignment_override: Option<Alignment>,
    revision_id: Option<u32>,
    dual_col: u8, // 0 = normal, 1 = left dual, 2 = right dual
}

fn parse_osf_xml(xml: &str) -> Result<Document, String> {
    let mut doc = Document::new_us_letter_screenplay();
    doc.blocks.clear();

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut in_paragraphs = false;
    let mut in_titlepage = false;
    let mut in_para = false;
    let mut in_text = false;
    let mut in_note = false;
    let mut cur_note_text = String::new();
    let mut cur_note_color = String::from("#F59E0B");
    let mut cur_note_author = String::from("Fade In");
    let mut cur_para = OsfParaBuilder::default();
    let mut text_style_stack: Vec<TextStyle> = Vec::new();
    let mut title_lines: Vec<(String, bool, String)> = Vec::new(); // (style_name, is_centered, text)
    let mut cur_title_style = String::new();
    let mut cur_title_centered = false;
    let mut cur_title_text = String::new();

    // Dual dialogue state: collects consecutive dual-flagged paragraphs (zero-alloc ASCII CI scan)
    let contains_ascii_ci = |haystack: &[u8], needle: &[u8]| -> bool {
        haystack
            .windows(needle.len())
            .any(|w| w.eq_ignore_ascii_case(needle))
    };
    let xml_bytes = xml.as_bytes();
    let uses_two_column_dual = contains_ascii_ci(xml_bytes, b"dual=\"2\"")
        || contains_ascii_ci(xml_bytes, b"dual='2'")
        || contains_ascii_ci(xml_bytes, b"dualdialogue=\"2\"")
        || contains_ascii_ci(xml_bytes, b"dual=\"right\"");
    let mut pending_dual_right: Option<Vec<Paragraph>> = None;

    let flush_dual = |doc: &mut Document, pending: &mut Option<Vec<Paragraph>>| {
        if let Some(right) = pending.take() {
            if !right.is_empty() {
                if let Some(left) = pop_trailing_dialogue_group(&mut doc.blocks) {
                    doc.blocks
                        .push(ContentBlock::DualDialogue(DualDialogueBlock {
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

    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = e.name().as_ref().to_ascii_lowercase();
                match tag.as_str() {
                    "page" | "pagesize" | "settings" => {
                        apply_osf_settings(&e, &mut doc);
                    }
                    "paragraphs" => {
                        in_paragraphs = true;
                    }
                    "titlepage" => {
                        in_titlepage = true;
                    }
                    "para" if in_note => {
                        if !cur_note_text.is_empty() && !cur_note_text.ends_with('\n') {
                            cur_note_text.push('\n');
                        }
                    }
                    "para" if in_paragraphs && !in_note => {
                        in_para = true;
                        cur_para = init_para_from_attrs(&e);
                    }
                    "para" if in_titlepage => {
                        in_para = true;
                        cur_title_style = attr_val(&e, "basestyle")
                            .or_else(|| attr_val(&e, "style"))
                            .unwrap_or_default();
                        cur_title_centered = attr_val(&e, "align")
                            .map(|a| a.eq_ignore_ascii_case("center"))
                            .unwrap_or(false);
                        cur_title_text.clear();
                    }
                    "style" if in_para && in_paragraphs => {
                        apply_style_tag(&e, &mut cur_para);
                    }
                    "style" if in_para && in_titlepage => {
                        if let Some(bs) = attr_val(&e, "basestyle").or_else(|| attr_val(&e, "name"))
                        {
                            cur_title_style = bs;
                        }
                        if attr_val(&e, "align")
                            .map(|a| a.eq_ignore_ascii_case("center"))
                            .unwrap_or(false)
                        {
                            cur_title_centered = true;
                        }
                    }
                    "text" if in_para && in_paragraphs => {
                        in_text = true;
                        let st = apply_inline_style_attrs(&e, &TextStyle::default());
                        text_style_stack.clear();
                        text_style_stack.push(st);
                        if cur_para.revision_id.is_none() {
                            if let Some(rev) = attr_val(&e, "revision")
                                .or_else(|| attr_val(&e, "rev"))
                                .and_then(|v| v.parse::<u32>().ok())
                            {
                                if rev > 0 {
                                    cur_para.revision_id = Some(rev);
                                }
                            }
                        }
                    }
                    "text" if in_para && in_titlepage => {
                        in_text = true;
                    }
                    "b" | "bold" if in_text && in_paragraphs => {
                        let mut st = text_style_stack.last().cloned().unwrap_or_default();
                        st.bold = true;
                        text_style_stack.push(st);
                    }
                    "i" | "italic" if in_text && in_paragraphs => {
                        let mut st = text_style_stack.last().cloned().unwrap_or_default();
                        st.italic = true;
                        text_style_stack.push(st);
                    }
                    "u" | "underline" if in_text && in_paragraphs => {
                        let mut st = text_style_stack.last().cloned().unwrap_or_default();
                        st.underline = true;
                        text_style_stack.push(st);
                    }
                    "s" | "strike" | "strikethrough" if in_text && in_paragraphs => {
                        let mut st = text_style_stack.last().cloned().unwrap_or_default();
                        st.strikethrough = true;
                        text_style_stack.push(st);
                    }
                    "note" if in_para && in_paragraphs => {
                        in_note = true;
                        cur_note_text.clear();
                        cur_note_color = attr_val(&e, "color")
                            .map(|c| c.trim().to_string())
                            .filter(|c| is_valid_hex_color(c))
                            .unwrap_or_else(|| "#F59E0B".to_string());
                        cur_note_author = attr_val(&e, "author")
                            .filter(|a| !a.trim().is_empty())
                            .unwrap_or_else(|| "Fade In".to_string());
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = e.name().as_ref().to_ascii_lowercase();
                match tag.as_str() {
                    "page" | "pagesize" | "settings" => {
                        apply_osf_settings(&e, &mut doc);
                    }
                    "style" if in_para && in_paragraphs => {
                        apply_style_tag(&e, &mut cur_para);
                    }
                    "style" if in_para && in_titlepage => {
                        if let Some(bs) = attr_val(&e, "basestyle").or_else(|| attr_val(&e, "name"))
                        {
                            cur_title_style = bs;
                        }
                        if attr_val(&e, "align")
                            .map(|a| a.eq_ignore_ascii_case("center"))
                            .unwrap_or(false)
                        {
                            cur_title_centered = true;
                        }
                    }
                    "br" if in_text && in_paragraphs => {
                        let st = text_style_stack.last().cloned().unwrap_or_default();
                        push_merged_run(&mut cur_para.runs, "\n", st);
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                let decoded = e.xml10_content();
                if in_note {
                    cur_note_text.push_str(&decoded);
                } else if in_text && in_paragraphs {
                    let st = text_style_stack.last().cloned().unwrap_or_default();
                    push_merged_run(&mut cur_para.runs, &decoded, st);
                } else if in_text && in_titlepage {
                    cur_title_text.push_str(&decoded);
                }
            }
            Ok(Event::GeneralRef(r)) => {
                if let Some(decoded) = resolve_xml_ref(&r) {
                    if in_note {
                        cur_note_text.push_str(&decoded);
                    } else if in_text && in_paragraphs {
                        let st = text_style_stack.last().cloned().unwrap_or_default();
                        push_merged_run(&mut cur_para.runs, &decoded, st);
                    } else if in_text && in_titlepage {
                        cur_title_text.push_str(&decoded);
                    }
                }
            }
            Ok(Event::CData(e)) => {
                let decoded = e.as_ref();
                if in_note {
                    cur_note_text.push_str(decoded);
                } else if in_text && in_paragraphs {
                    let st = text_style_stack.last().cloned().unwrap_or_default();
                    push_merged_run(&mut cur_para.runs, decoded, st);
                } else if in_text && in_titlepage {
                    cur_title_text.push_str(decoded);
                }
            }
            Ok(Event::End(e)) => {
                let tag = e.name().as_ref().to_ascii_lowercase();
                match tag.as_str() {
                    "paragraphs" => {
                        flush_dual(&mut doc, &mut pending_dual_right);
                        in_paragraphs = false;
                    }
                    "titlepage" => {
                        in_titlepage = false;
                    }
                    "note" if in_note => {
                        in_note = false;
                        let nt = cur_note_text.trim();
                        if !nt.is_empty() {
                            cur_para.notes.push(ScriptNote {
                                id: uuid::Uuid::new_v4().to_string(),
                                author: cur_note_author.clone(),
                                color: cur_note_color.clone(),
                                text: nt.to_string(),
                            });
                        }
                    }
                    "b" | "bold" | "i" | "italic" | "u" | "underline" | "s" | "strike"
                    | "strikethrough"
                        if in_text && in_paragraphs =>
                    {
                        if text_style_stack.len() > 1 {
                            text_style_stack.pop();
                        }
                    }
                    "text" => {
                        in_text = false;
                        text_style_stack.clear();
                    }
                    "para" if in_para && in_titlepage => {
                        in_para = false;
                        let t = cur_title_text.trim();
                        if !t.is_empty() {
                            title_lines.push((
                                cur_title_style.clone(),
                                cur_title_centered,
                                t.to_string(),
                            ));
                        }
                    }
                    "para" if in_para && in_paragraphs && !in_note => {
                        in_para = false;
                        if !cur_para.is_synopsis {
                            let el = cur_para.element_type.take().unwrap_or(ElementType::Action);
                            let mut p = Paragraph::new(el.clone(), "");
                            if !cur_para.runs.is_empty() {
                                p.runs = std::mem::take(&mut cur_para.runs);
                            }
                            p.notes = std::mem::take(&mut cur_para.notes);
                            if cur_para.scene_number.is_some()
                                || cur_para.scene_color.is_some()
                                || cur_para.omitted
                            {
                                p.scene_properties = Some(SceneProperties {
                                    number: cur_para.scene_number.take(),
                                    color: cur_para.scene_color.take(),
                                    omitted: cur_para.omitted,
                                    ..Default::default()
                                });
                            }
                            p.starts_new_page = cur_para.starts_new_page;
                            p.alignment_override = cur_para.alignment_override.take();
                            p.revision_id = cur_para.revision_id.take();

                            // Group dual-dialogue right-column paragraphs cleanly:
                            // - Two-column OSF (`dual="1"` left, `dual="2"` right): only `dual="2"` is right column.
                            // - Single-flag OSF (only `dual="1"` on right column): `dual="1"` following dialogue is right column.
                            let is_dual_right = (cur_para.dual_col == 2
                                || (!uses_two_column_dual && cur_para.dual_col == 1))
                                && matches!(
                                    el,
                                    ElementType::Character
                                        | ElementType::Parenthetical
                                        | ElementType::Dialogue
                                )
                                && (pending_dual_right.is_some()
                                    || trailing_is_dialogue(&doc.blocks));

                            if is_dual_right {
                                if el == ElementType::Character && pending_dual_right.is_some() {
                                    flush_dual(&mut doc, &mut pending_dual_right);
                                }
                                pending_dual_right.get_or_insert_with(Vec::new).push(p);
                            } else {
                                flush_dual(&mut doc, &mut pending_dual_right);
                                doc.blocks.push(ContentBlock::Paragraph(p));
                            }
                        }
                        cur_para = OsfParaBuilder::default();
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("Failed to parse Fade In / OSF XML: {}", e)),
            _ => {}
        }
    }

    flush_dual(&mut doc, &mut pending_dual_right);
    populate_osf_title_page(&mut doc, &title_lines);

    if doc.blocks.is_empty() {
        return Err("No screenplay paragraphs found in .fadein / .osf file.".to_string());
    }

    // Never keep `pages_locked = true` without explicit per-paragraph page anchors
    // (otherwise every overflow page would be labeled 1A, 1B, 1C...).
    let has_page_anchors = doc.blocks.iter().any(|b| match b {
        ContentBlock::Paragraph(p) => p.locked_page_break.is_some(),
        _ => false,
    });
    if !has_page_anchors {
        doc.locked_pages.pages_locked = false;
    }

    doc.refresh_smart_type();
    Ok(doc)
}

fn apply_osf_settings(e: &BytesStart<'_>, doc: &mut Document) {
    let apply_a4_dims = |doc: &mut Document| {
        let a4 = PageLayout::a4_european();
        doc.page_layout.preset = a4.preset;
        doc.page_layout.page_width_in = a4.page_width_in;
        doc.page_layout.page_height_in = a4.page_height_in;
    };
    if let Some(sz) = attr_val(e, "size").or_else(|| attr_val(e, "papersize")) {
        if sz.to_ascii_lowercase().contains("a4") {
            apply_a4_dims(doc);
        }
    }
    if let Some(h_str) = attr_val(e, "page_height").or_else(|| attr_val(e, "height")) {
        if let Ok(h) = h_str.parse::<f64>() {
            // A4 height: 2970 (0.1mm in Fade In v50), 11.69 in, 1169 (0.01 in), 842 pt, or 297 mm
            if (2900.0..=3050.0).contains(&h)
                || (11.4..=12.0).contains(&h)
                || (1140.0..=1200.0).contains(&h)
                || (825.0..=860.0).contains(&h)
                || (290.0..=305.0).contains(&h)
            {
                apply_a4_dims(doc);
            }
        }
    }
    if let Some(val) = attr_val(e, "break_on_sentences") {
        doc.page_layout.break_dialogue_and_action_at_sentences = matches!(
            val.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes"
        );
    }
    if let Some(val) = attr_val(e, "more_text") {
        let t = val.trim();
        if !t.is_empty() {
            doc.mores_and_continueds.dialogue_bottom_text = t.to_string();
        }
    }
    if let Some(val) = attr_val(e, "cont_text") {
        let t = val.trim();
        if !t.is_empty() {
            doc.mores_and_continueds.dialogue_top_text = t.to_string();
        }
    }
    if let Some(val) = attr_val(e, "scenes_continue") {
        let on = matches!(
            val.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes"
        );
        doc.mores_and_continueds.scene_breaks_bottom = on;
        doc.mores_and_continueds.scene_breaks_top = on;
    }
    if let Some(val) = attr_val(e, "pages_locked") {
        doc.locked_pages.pages_locked = matches!(
            val.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes"
        );
    }
}

fn init_para_from_attrs(e: &BytesStart<'_>) -> OsfParaBuilder {
    let mut b = OsfParaBuilder::default();
    if let Some(bs) = attr_val(e, "basestyle").or_else(|| attr_val(e, "style")) {
        let lower = bs.trim().to_ascii_lowercase();
        if lower == "synopsis" {
            b.is_synopsis = true;
        } else {
            b.element_type = Some(map_osf_style_to_element(&bs));
        }
    }
    if let Some(sn) = attr_val(e, "scenenumber").or_else(|| attr_val(e, "number")) {
        let t = sn.trim();
        if !t.is_empty() {
            b.scene_number = Some(t.to_string());
        }
    }
    if let Some(col) = attr_val(e, "color").or_else(|| attr_val(e, "scenecolor")) {
        let t = col.trim();
        if is_valid_hex_color(t) {
            b.scene_color = Some(t.to_string());
        }
    }
    b.omitted = attr_truthy(e, &["omitted", "omit"]);
    b.starts_new_page = attr_truthy(e, &["pagebreak", "break", "startnewpage"]);
    if let Some(al) = attr_val(e, "align").or_else(|| attr_val(e, "alignment")) {
        match al.trim().to_ascii_lowercase().as_str() {
            "center" | "centre" => b.alignment_override = Some(Alignment::Center),
            "right" => b.alignment_override = Some(Alignment::Right),
            _ => {}
        }
    }
    if let Some(rev) = attr_val(e, "revision")
        .or_else(|| attr_val(e, "rev"))
        .and_then(|v| v.parse::<u32>().ok())
    {
        if rev > 0 {
            b.revision_id = Some(rev);
        }
    }
    if let Some(dual) = attr_val(e, "dual").or_else(|| attr_val(e, "dualdialogue")) {
        b.dual_col = parse_dual_attr(&dual);
    }
    b
}

fn is_valid_hex_color(s: &str) -> bool {
    let t = s.trim();
    t.len() == 7 && t.starts_with('#') && t[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn apply_style_tag(e: &BytesStart<'_>, b: &mut OsfParaBuilder) {
    if let Some(bs) = attr_val(e, "basestyle")
        .or_else(|| attr_val(e, "baseStyleName"))
        .or_else(|| attr_val(e, "name"))
    {
        let lower = bs.trim().to_ascii_lowercase();
        if lower == "synopsis" {
            b.is_synopsis = true;
        } else {
            b.element_type = Some(map_osf_style_to_element(&bs));
        }
    }
    if let Some(al) = attr_val(e, "align").or_else(|| attr_val(e, "alignment")) {
        match al.trim().to_ascii_lowercase().as_str() {
            "center" | "centre" => b.alignment_override = Some(Alignment::Center),
            "right" => b.alignment_override = Some(Alignment::Right),
            _ => {}
        }
    }
    if let Some(dual) = attr_val(e, "dual").or_else(|| attr_val(e, "dualdialogue")) {
        let col = parse_dual_attr(&dual);
        if col > 0 {
            b.dual_col = col;
        }
    }
    if attr_truthy(e, &["pagebreak", "break"]) {
        b.starts_new_page = true;
    }
}

fn parse_dual_attr(val: &str) -> u8 {
    match val.trim().to_ascii_lowercase().as_str() {
        "2" | "right" => 2,
        "1" | "true" | "yes" | "left" => 1,
        _ => 0,
    }
}

fn push_merged_run(runs: &mut Vec<TextRun>, text: &str, style: TextStyle) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = runs.last_mut() {
        if last.style == style {
            last.text.push_str(text);
            return;
        }
    }
    let mut r = TextRun::plain(text);
    r.style = style;
    runs.push(r);
}

fn trailing_is_dialogue(blocks: &[ContentBlock]) -> bool {
    matches!(
        blocks.last(),
        Some(ContentBlock::Paragraph(p))
            if matches!(
                p.element_type,
                ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
            )
    )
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
        while let Some(p) = rev_group.pop() {
            blocks.push(ContentBlock::Paragraph(p));
        }
        None
    }
}

fn populate_osf_title_page(doc: &mut Document, lines: &[(String, bool, String)]) {
    if lines.is_empty() {
        return;
    }
    doc.title_page.enabled = true;
    doc.title_page.title.clear();
    doc.title_page.credit.clear();
    doc.title_page.author.clear();
    doc.title_page.source.clear();
    doc.title_page.draft_date.clear();
    doc.title_page.contact.clear();
    doc.title_page.copyright.clear();

    let mut centered_idx = 0usize;
    for (style, is_centered, txt) in lines {
        let ls = style.to_ascii_lowercase();
        let lt = txt.to_ascii_lowercase();
        if ls.contains("title") {
            append_line(&mut doc.title_page.title, txt);
        } else if ls.contains("credit") {
            append_line(&mut doc.title_page.credit, txt);
        } else if ls.contains("author") {
            append_line(&mut doc.title_page.author, txt);
        } else if ls.contains("source") {
            append_line(&mut doc.title_page.source, txt);
        } else if ls.contains("date") || ls.contains("draft") {
            append_line(&mut doc.title_page.draft_date, txt);
        } else if ls.contains("copyright") {
            append_line(&mut doc.title_page.copyright, txt);
        } else if ls.contains("contact") {
            append_line(&mut doc.title_page.contact, txt);
        } else if *is_centered {
            // Fade In v50 titlepage uses `basestyle="Normal Text" align="center"` for Title/Credit/Author
            match centered_idx {
                0 => append_line(&mut doc.title_page.title, txt),
                1 if txt.len() <= 28 => append_line(&mut doc.title_page.credit, txt),
                1 | 2 => append_line(&mut doc.title_page.author, txt),
                _ => append_line(&mut doc.title_page.source, txt),
            }
            centered_idx += 1;
        } else if lt.starts_with("copyright") || lt.starts_with('©') {
            append_line(&mut doc.title_page.copyright, txt);
        } else if lt.contains("draft") && doc.title_page.draft_date.is_empty() {
            append_line(&mut doc.title_page.draft_date, &txt.replace('\n', " "));
        } else {
            append_line(&mut doc.title_page.contact, &txt.replace('\n', " "));
        }
    }
}

fn append_line(slot: &mut String, txt: &str) {
    if !slot.is_empty() {
        slot.push(' ');
    }
    slot.push_str(txt);
}
