use crate::model::*;
use quick_xml::events::{BytesDecl, BytesEnd, BytesRef, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use std::io::Cursor;
use thiserror::Error;

fn resolve_xml_ref_strict(r: &BytesRef<'_>) -> Result<String, FdxError> {
    match r.resolve_char_ref() {
        Ok(Some(ch)) => return Ok(ch.to_string()),
        Ok(None) => {}
        Err(err) => {
            return Err(FdxError::Invalid(format!(
                "Invalid XML character reference '&{};': {}",
                r.as_ref(),
                err
            )))
        }
    }
    match r.as_ref() {
        "amp" => Ok("&".to_string()),
        "lt" => Ok("<".to_string()),
        "gt" => Ok(">".to_string()),
        "quot" => Ok("\"".to_string()),
        "apos" => Ok("'".to_string()),
        other => Err(FdxError::Invalid(format!(
            "Unresolved XML entity reference '&{};'",
            other
        ))),
    }
}

pub(crate) fn resolve_xml_ref(r: &BytesRef<'_>) -> Option<String> {
    resolve_xml_ref_strict(r).ok()
}

#[derive(Debug, Error)]
pub enum FdxError {
    #[error("XML parsing error: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("UTF-8 decoding error: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("XML attribute error: {0}")]
    Attr(#[from] quick_xml::events::attributes::AttrError),
    #[error("Invalid FDX structure: {0}")]
    Invalid(String),
}

fn attr_str(e: &BytesStart<'_>, key: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref() == key {
            if let Ok(v) = quick_xml::escape::unescape(&attr.value) {
                return Some(v.into_owned());
            }
        }
    }
    None
}

fn attr_f64(e: &BytesStart<'_>, key: &str) -> Option<f64> {
    attr_str(e, key)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

fn attr_u32(e: &BytesStart<'_>, key: &str) -> Option<u32> {
    attr_str(e, key).and_then(|s| s.trim().parse::<u32>().ok())
}

fn attr_bool_yes(e: &BytesStart<'_>, key: &str) -> Option<bool> {
    attr_str(e, key).map(|s| matches!(s.trim(), "Yes" | "yes" | "True" | "true" | "1"))
}

/// Captures a complete XML subtree as raw string for lossless FDX round-trip.
fn capture_raw_element(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
) -> Result<String, FdxError> {
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    writer.write_event(Event::Start(start.to_owned()))?;
    let mut depth: usize = 1;
    let mut buf = Vec::new();
    while depth > 0 {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => {
                depth += 1;
                writer.write_event(Event::Start(e.to_owned()))?;
            }
            Event::End(e) => {
                depth -= 1;
                writer.write_event(Event::End(e.to_owned()))?;
            }
            Event::Empty(e) => {
                writer.write_event(Event::Empty(e.to_owned()))?;
            }
            Event::Text(t) => {
                writer.write_event(Event::Text(t.to_owned()))?;
            }
            Event::GeneralRef(r) => {
                writer.write_event(Event::GeneralRef(r.to_owned()))?;
            }
            Event::CData(c) => {
                writer.write_event(Event::CData(c.to_owned()))?;
            }
            Event::Comment(c) => {
                writer.write_event(Event::Comment(c.to_owned()))?;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let bytes = writer.into_inner().into_inner();
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn capture_raw_empty_element(empty: &BytesStart<'_>) -> Result<String, FdxError> {
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    writer.write_event(Event::Empty(empty.to_owned()))?;
    let bytes = writer.into_inner().into_inner();
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn init_paragraph_from_attrs(start: &BytesStart<'_>) -> Paragraph {
    let ptype = attr_str(start, "Type")
        .map(|s| ElementType::from_fdx_name(&s))
        .unwrap_or(ElementType::Action);
    let mut para = Paragraph::new(ptype, "");
    para.runs.clear();
    para.starts_new_page = attr_bool_yes(start, "StartsNewPage").unwrap_or(false);
    para.alignment_override = attr_str(start, "Alignment").map(|s| Alignment::from_fdx(&s));
    para.space_before_override = attr_f64(start, "SpaceBefore");
    para.left_indent_override = attr_f64(start, "LeftIndent");
    para.right_indent_override = attr_f64(start, "RightIndent");
    para.revision_id = attr_u32(start, "RevisionID").filter(|&id| id > 0);
    if let Some(num) = attr_str(start, "Number") {
        let mut sp = para.scene_properties.unwrap_or_default();
        sp.number = Some(num);
        para.scene_properties = Some(sp);
    }
    if let Some(page) = attr_str(start, "LockedPage") {
        para.locked_page_break = Some(page);
    }
    para
}

fn skip_element(reader: &mut Reader<&[u8]>, tag: &str) -> Result<(), FdxError> {
    let mut depth = 1usize;
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) if e.name().as_ref() == tag => depth += 1,
            Event::End(e) if e.name().as_ref() == tag => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}

fn parse_paragraph(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
) -> Result<Paragraph, FdxError> {
    let mut para = init_paragraph_from_attrs(start);

    let mut buf = Vec::new();
    let mut current_run: Option<TextRun> = None;
    let mut in_script_note = false;
    let mut note_para_count: usize = 0;
    let mut current_note_text = String::new();
    let mut current_note_author = String::new();
    let mut current_note_color = "#FFE680".to_string();

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.name().as_ref() {
                "Paragraph" if in_script_note => {
                    if note_para_count > 0 && !current_note_text.ends_with('\n') {
                        current_note_text.push('\n');
                    }
                    note_para_count += 1;
                }
                "Text" if !in_script_note => {
                    let style = attr_str(&e, "Style")
                        .map(|s| TextStyle::from_fdx_style(&s))
                        .unwrap_or_default();
                    current_run = Some(TextRun {
                        text: String::new(),
                        style,
                        font: attr_str(&e, "Font"),
                        size: attr_f64(&e, "Size"),
                        color: attr_str(&e, "Color"),
                        revision_id: attr_u32(&e, "RevisionID").filter(|&id| id > 0),
                    });
                }
                "SceneProperties" if !in_script_note => {
                    let mut sp = para.scene_properties.unwrap_or_default();
                    if let Some(t) = attr_str(&e, "Title") {
                        sp.title = Some(t);
                    }
                    if let Some(l) = attr_str(&e, "Length") {
                        sp.length = Some(l);
                    }
                    if let Some(p) = attr_str(&e, "Page") {
                        sp.page = Some(p);
                    }
                    if let Some(om) = attr_bool_yes(&e, "Omitted") {
                        sp.omitted = om;
                    }
                    para.scene_properties = Some(sp);
                }
                "ScriptNote" => {
                    in_script_note = true;
                    note_para_count = 0;
                    current_note_text.clear();
                    current_note_author = attr_str(&e, "Author").unwrap_or_default();
                    current_note_color = attr_str(&e, "Color")
                        .map(|c| sanitize_hex_color(&c, "#FFE14D"))
                        .unwrap_or_else(|| "#FFE14D".to_string());
                }
                _ => {}
            },
            Event::Empty(e) => match e.name().as_ref() {
                "SceneProperties" if !in_script_note => {
                    let mut sp = para.scene_properties.unwrap_or_default();
                    if let Some(t) = attr_str(&e, "Title") {
                        sp.title = Some(t);
                    }
                    if let Some(l) = attr_str(&e, "Length") {
                        sp.length = Some(l);
                    }
                    if let Some(p) = attr_str(&e, "Page") {
                        sp.page = Some(p);
                    }
                    if let Some(om) = attr_bool_yes(&e, "Omitted") {
                        sp.omitted = om;
                    }
                    para.scene_properties = Some(sp);
                }
                "Break" => {
                    if in_script_note {
                        current_note_text.push('\n');
                    } else if let Some(run) = current_run.as_mut() {
                        run.text.push('\n');
                    } else {
                        para.runs.push(TextRun::plain("\n"));
                    }
                }
                "Text" if !in_script_note => {
                    para.runs.push(TextRun::plain(""));
                }
                _ => {}
            },
            Event::Text(t) => {
                let decoded = t.xml10_content();
                if in_script_note {
                    current_note_text.push_str(&decoded);
                } else if let Some(run) = current_run.as_mut() {
                    run.text.push_str(&decoded);
                }
            }
            Event::GeneralRef(r) => {
                let decoded = resolve_xml_ref_strict(&r)?;
                if in_script_note {
                    current_note_text.push_str(&decoded);
                } else if let Some(run) = current_run.as_mut() {
                    run.text.push_str(&decoded);
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "Text" if !in_script_note => {
                    if let Some(run) = current_run.take() {
                        para.runs.push(run);
                    }
                }
                "ScriptNote" => {
                    in_script_note = false;
                    para.notes.push(ScriptNote {
                        id: uuid::Uuid::new_v4().to_string(),
                        author: current_note_author.clone(),
                        text: current_note_text.trim().to_string(),
                        color: current_note_color.clone(),
                    });
                }
                "Paragraph" if !in_script_note => break,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }

    if para.runs.is_empty() {
        para.runs.push(TextRun::plain(""));
    }
    Ok(para)
}

fn parse_dual_dialogue(reader: &mut Reader<&[u8]>) -> Result<DualDialogueBlock, FdxError> {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut in_second = false;
    let mut buf = Vec::new();

    // In Final Draft FDX, `<DualDialogue>` wraps two `<Paragraph>` sequences:
    // the second character block starts the right column.
    let mut seen_first_character = false;

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) if e.name().as_ref() == "Paragraph" => {
                let p = parse_paragraph(reader, &e)?;
                if p.element_type == ElementType::Character {
                    if seen_first_character {
                        in_second = true;
                    } else {
                        seen_first_character = true;
                    }
                }
                if in_second {
                    right.push(p);
                } else {
                    left.push(p);
                }
            }
            Event::End(e) if e.name().as_ref() == "DualDialogue" => break,
            Event::Eof => break,
            _ => {}
        }
    }

    Ok(DualDialogueBlock {
        id: uuid::Uuid::new_v4().to_string(),
        left,
        right,
    })
}

/// Parse a Final Draft `.fdx` XML string into a `Document`.
pub fn parse_fdx(xml: &str) -> Result<Document, FdxError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut doc = Document::new_us_letter_screenplay();
    doc.blocks.clear();
    let mut parsed_settings: Vec<ElementSetting> = Vec::new();
    let mut explicit_font_profile = false;
    let mut deferred_outline_groups: Vec<OutlineGroup> = Vec::new();
    let mut deferred_bookmarks: Vec<Bookmark> = Vec::new();
    let mut deferred_tags: Vec<ScriptTag> = Vec::new();
    let mut deferred_scene_colors: Vec<(usize, String)> = Vec::new();
    let mut deferred_alts: Vec<(usize, String, Option<u32>)> = Vec::new();
    let mut buf = Vec::new();

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.name().as_ref() {
                "FinalDraft" => {
                    if let Some(v) = attr_str(&e, "Version") {
                        doc.fdx_version = v;
                    }
                    if let Some(dt) = attr_str(&e, "DocumentType") {
                        doc.document_type = dt;
                    }
                }
                "Content" => {
                    parse_content(&mut reader, &mut doc.blocks)?;
                }
                "ElementSettings" => {
                    if let Some(es) = parse_element_settings(&mut reader, &e)? {
                        parsed_settings.push(es);
                    }
                }
                "PageLayout" => {
                    if parse_page_layout(&mut reader, &e, &mut doc.page_layout)? {
                        explicit_font_profile = true;
                    }
                }
                "MoresAndContinueds" => {
                    parse_mores_and_continueds(&mut reader, &mut doc.mores_and_continueds)?;
                }
                "HeaderAndFooter" => {
                    parse_header_and_footer(&mut reader, &e, &mut doc.header_and_footer)?;
                }
                "TitlePage" => {
                    parse_title_page(&mut reader, &mut doc.title_page)?;
                }
                "Revisions" => {
                    parse_revisions(&mut reader, &e, &mut doc.revisions)?;
                }
                "LockedPages" => {
                    doc.locked_pages.pages_locked = attr_bool_yes(&e, "Locked").unwrap_or(true);
                    doc.locked_pages.scenes_locked =
                        attr_bool_yes(&e, "ScenesLocked").unwrap_or(false);
                    skip_element(&mut reader, "LockedPages")?;
                }
                "SmartType" => {
                    parse_smart_type(&mut reader, &mut doc.smart_type)?;
                }
                "ScreenplayMeta" => {
                    let mut mbuf = Vec::new();
                    loop {
                        mbuf.clear();
                        match reader.read_event_into(&mut mbuf)? {
                            Event::Empty(me) | Event::Start(me) => match me.name().as_ref() {
                                "Beat" => {
                                    doc.beats.push(BeatCard {
                                        id: attr_str(&me, "ID")
                                            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
                                        title: attr_str(&me, "Title").unwrap_or_default(),
                                        body: attr_str(&me, "Body").unwrap_or_default(),
                                        color: attr_str(&me, "Color")
                                            .map(|c| sanitize_hex_color(&c, "#FFE14D"))
                                            .unwrap_or_else(|| "#FFE14D".to_string()),
                                        x: attr_f64(&me, "X").unwrap_or(40.0).clamp(0.0, 20_000.0),
                                        y: attr_f64(&me, "Y").unwrap_or(40.0).clamp(0.0, 20_000.0),
                                        width: attr_f64(&me, "Width")
                                            .unwrap_or(240.0)
                                            .clamp(140.0, 800.0),
                                        linked_scene_index: attr_u32(&me, "SceneIndex")
                                            .map(|v| v as usize),
                                    });
                                }
                                "Highlight" => {
                                    if let (Some(ch), Some(col)) =
                                        (attr_str(&me, "Character"), attr_str(&me, "Color"))
                                    {
                                        if let Some(safe) = try_sanitize_hex_color(&col) {
                                            doc.character_highlights
                                                .insert(ch.to_ascii_uppercase(), safe);
                                        }
                                    }
                                }
                                "OutlineGroup" => {
                                    let sb = attr_u32(&me, "StartBlock").unwrap_or(0) as usize;
                                    deferred_outline_groups.push(OutlineGroup {
                                        id: attr_str(&me, "ID")
                                            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
                                        kind: attr_str(&me, "Kind")
                                            .unwrap_or_else(|| "act".to_string()),
                                        title: attr_str(&me, "Title").unwrap_or_default(),
                                        color: attr_str(&me, "Color")
                                            .map(|c| sanitize_hex_color(&c, "#3B82F6"))
                                            .unwrap_or_else(|| "#3B82F6".to_string()),
                                        start_block_index: sb,
                                        paragraph_id: Default::default(),
                                        collapsed: attr_bool_yes(&me, "Collapsed").unwrap_or(false),
                                    });
                                }
                                "Bookmark" => {
                                    let bi = attr_u32(&me, "BlockIndex").unwrap_or(0) as usize;
                                    deferred_bookmarks.push(Bookmark {
                                        id: attr_str(&me, "ID")
                                            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
                                        label: attr_str(&me, "Label").unwrap_or_default(),
                                        block_index: bi,
                                        paragraph_id: Default::default(),
                                        color: attr_str(&me, "Color")
                                            .map(|c| sanitize_hex_color(&c, "#71717A"))
                                            .unwrap_or_else(|| "#71717A".to_string()),
                                    });
                                }
                                "Tag" => {
                                    let bi = attr_u32(&me, "BlockIndex").unwrap_or(0) as usize;
                                    deferred_tags.push(ScriptTag {
                                        id: attr_str(&me, "ID")
                                            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
                                        block_index: bi,
                                        paragraph_id: Default::default(),
                                        text: attr_str(&me, "Text").unwrap_or_default(),
                                        category: attr_str(&me, "Category")
                                            .unwrap_or_else(|| "Props".to_string()),
                                    });
                                }
                                "SceneColor" => {
                                    if let (Some(bi), Some(col)) =
                                        (attr_u32(&me, "BlockIndex"), attr_str(&me, "Color"))
                                    {
                                        if let Some(safe) = try_sanitize_hex_color(&col) {
                                            deferred_scene_colors.push((bi as usize, safe));
                                        }
                                    }
                                }
                                "Alt" => {
                                    if let (Some(bi), Some(txt)) =
                                        (attr_u32(&me, "BlockIndex"), attr_str(&me, "Text"))
                                    {
                                        deferred_alts.push((
                                            bi as usize,
                                            txt,
                                            attr_u32(&me, "Active"),
                                        ));
                                    }
                                }
                                "BeatLink" => {
                                    if let (Some(from_id), Some(to_id)) =
                                        (attr_str(&me, "From"), attr_str(&me, "To"))
                                    {
                                        doc.beat_connections.push(BeatConnection {
                                            id: attr_str(&me, "ID").unwrap_or_else(|| {
                                                uuid::Uuid::new_v4().to_string()
                                            }),
                                            from_id,
                                            to_id,
                                            label: attr_str(&me, "Label").unwrap_or_default(),
                                        });
                                    }
                                }
                                "BeatBoardConfig" => {
                                    if let Some(tpl) = attr_str(&me, "Template") {
                                        doc.beat_board_template = tpl;
                                    }
                                }
                                _ => {}
                            },
                            Event::End(end) if end.name().as_ref() == "ScreenplayMeta" => break,
                            Event::Eof => break,
                            _ => {}
                        }
                    }
                }
                _ => {
                    // Lossless preservation of unknown top-level FDX sections (BeatBoard, TagData, Cast, etc.)
                    let raw = capture_raw_element(&mut reader, &e)?;
                    doc.preserved_xml_sections.push(raw);
                }
            },
            Event::Empty(e) => match e.name().as_ref() {
                "LockedPages" => {
                    doc.locked_pages.pages_locked = attr_bool_yes(&e, "Locked").unwrap_or(true);
                    doc.locked_pages.scenes_locked =
                        attr_bool_yes(&e, "ScenesLocked").unwrap_or(false);
                }
                "Content" | "ElementSettings" | "PageLayout" | "MoresAndContinueds"
                | "HeaderAndFooter" | "TitlePage" | "Revisions" | "SmartType"
                | "ScreenplayMeta" | "FinalDraft" => {}
                _ => {
                    let raw = capture_raw_empty_element(&e)?;
                    doc.preserved_xml_sections.push(raw);
                }
            },
            Event::Eof => break,
            _ => {}
        }
    }

    if !parsed_settings.is_empty() {
        // Merge parsed settings onto defaults so missing standard elements stay defined
        let mut merged = Document::default_fd13_element_settings();
        for ps in parsed_settings {
            if let Some(slot) = merged
                .iter_mut()
                .find(|m| m.element_type == ps.element_type)
            {
                *slot = ps;
            } else {
                merged.push(ps);
            }
        }
        doc.element_settings = merged;
    }

    if !explicit_font_profile {
        if let Some(action_font) = doc
            .element_settings
            .iter()
            .find(|s| s.element_type == ElementType::Action)
            .map(|s| s.font.trim())
        {
            if action_font.eq_ignore_ascii_case("Courier Prime") {
                doc.page_layout.font_profile = FontProfile::CourierPrime;
            }
        }
    }

    if doc.blocks.is_empty() {
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "",
        )));
    }

    for mut g in deferred_outline_groups {
        g.paragraph_id = doc.block_id_at(g.start_block_index);
        doc.outline_groups.push(g);
    }
    for mut bm in deferred_bookmarks {
        bm.paragraph_id = doc.block_id_at(bm.block_index);
        doc.bookmarks.push(bm);
    }
    for mut tag in deferred_tags {
        tag.paragraph_id = doc.block_id_at(tag.block_index);
        doc.tags.push(tag);
    }
    for (bi, safe) in deferred_scene_colors {
        if let Some(ContentBlock::Paragraph(p)) = doc.blocks.get_mut(bi) {
            let sp = p
                .scene_properties
                .get_or_insert_with(SceneProperties::default);
            sp.color = Some(safe);
        }
    }
    for (bi, txt, act_opt) in deferred_alts {
        if let Some(ContentBlock::Paragraph(p)) = doc.blocks.get_mut(bi) {
            p.alternates.push(txt);
            if let Some(act) = act_opt {
                p.active_alternate = act as usize;
            }
        }
    }

    // Only keep `pages_locked = true` if explicit page-lock anchors actually exist on paragraphs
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

fn parse_content(
    reader: &mut Reader<&[u8]>,
    blocks: &mut Vec<ContentBlock>,
) -> Result<(), FdxError> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.name().as_ref() {
                "Paragraph" => {
                    // Check if a Paragraph wraps a `<DualDialogue>` inside it (FDX 1-5 convention!)
                    let mut p = parse_paragraph_or_dual(reader, &e)?;
                    blocks.append(&mut p);
                }
                "DualDialogue" => {
                    let dd = parse_dual_dialogue(reader)?;
                    blocks.push(ContentBlock::DualDialogue(dd));
                }
                _ => {}
            },
            Event::Empty(e) if e.name().as_ref() == "Paragraph" => {
                let mut para = init_paragraph_from_attrs(&e);
                para.runs.push(TextRun::plain(""));
                blocks.push(ContentBlock::Paragraph(para));
            }
            Event::End(e) if e.name().as_ref() == "Content" => break,
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}

/// In Final Draft XML, DualDialogue can appear EITHER directly under `<Content>`
/// OR wrapped inside `<Paragraph><DualDialogue>...</DualDialogue></Paragraph>`.
fn parse_paragraph_or_dual(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
) -> Result<Vec<ContentBlock>, FdxError> {
    let mut para = init_paragraph_from_attrs(start);

    let mut out: Vec<ContentBlock> = Vec::new();
    let mut buf = Vec::new();
    let mut current_run: Option<TextRun> = None;
    let mut in_script_note = false;
    let mut note_para_count: usize = 0;
    let mut current_note_text = String::new();
    let mut current_note_author = String::new();
    let mut current_note_color = "#FFE680".to_string();
    let mut had_dual = false;

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.name().as_ref() {
                "Paragraph" if in_script_note => {
                    if note_para_count > 0 && !current_note_text.ends_with('\n') {
                        current_note_text.push('\n');
                    }
                    note_para_count += 1;
                }
                "DualDialogue" if !in_script_note => {
                    had_dual = true;
                    let dd = parse_dual_dialogue(reader)?;
                    out.push(ContentBlock::DualDialogue(dd));
                }
                "Text" if !in_script_note => {
                    let style = attr_str(&e, "Style")
                        .map(|s| TextStyle::from_fdx_style(&s))
                        .unwrap_or_default();
                    current_run = Some(TextRun {
                        text: String::new(),
                        style,
                        font: attr_str(&e, "Font"),
                        size: attr_f64(&e, "Size"),
                        color: attr_str(&e, "Color"),
                        revision_id: attr_u32(&e, "RevisionID").filter(|&id| id > 0),
                    });
                }
                "SceneProperties" if !in_script_note => {
                    let mut sp = para.scene_properties.unwrap_or_default();
                    if let Some(t) = attr_str(&e, "Title") {
                        sp.title = Some(t);
                    }
                    if let Some(l) = attr_str(&e, "Length") {
                        sp.length = Some(l);
                    }
                    if let Some(p) = attr_str(&e, "Page") {
                        sp.page = Some(p);
                    }
                    if let Some(om) = attr_bool_yes(&e, "Omitted") {
                        sp.omitted = om;
                    }
                    para.scene_properties = Some(sp);
                }
                "ScriptNote" => {
                    in_script_note = true;
                    note_para_count = 0;
                    current_note_text.clear();
                    current_note_author = attr_str(&e, "Author").unwrap_or_default();
                    current_note_color = attr_str(&e, "Color")
                        .map(|c| sanitize_hex_color(&c, "#FFE14D"))
                        .unwrap_or_else(|| "#FFE14D".to_string());
                }
                _ => {}
            },
            Event::Empty(e) => match e.name().as_ref() {
                "SceneProperties" if !in_script_note => {
                    let mut sp = para.scene_properties.unwrap_or_default();
                    if let Some(t) = attr_str(&e, "Title") {
                        sp.title = Some(t);
                    }
                    if let Some(l) = attr_str(&e, "Length") {
                        sp.length = Some(l);
                    }
                    if let Some(p) = attr_str(&e, "Page") {
                        sp.page = Some(p);
                    }
                    if let Some(om) = attr_bool_yes(&e, "Omitted") {
                        sp.omitted = om;
                    }
                    para.scene_properties = Some(sp);
                }
                "Break" => {
                    if in_script_note {
                        current_note_text.push('\n');
                    } else if let Some(run) = current_run.as_mut() {
                        run.text.push('\n');
                    } else {
                        para.runs.push(TextRun::plain("\n"));
                    }
                }
                "Text" if !in_script_note => {
                    para.runs.push(TextRun::plain(""));
                }
                _ => {}
            },
            Event::Text(t) => {
                let decoded = t.xml10_content();
                if in_script_note {
                    current_note_text.push_str(&decoded);
                } else if let Some(run) = current_run.as_mut() {
                    run.text.push_str(&decoded);
                }
            }
            Event::GeneralRef(r) => {
                let decoded = resolve_xml_ref_strict(&r)?;
                if in_script_note {
                    current_note_text.push_str(&decoded);
                } else if let Some(run) = current_run.as_mut() {
                    run.text.push_str(&decoded);
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "Text" if !in_script_note => {
                    if let Some(run) = current_run.take() {
                        para.runs.push(run);
                    }
                }
                "ScriptNote" => {
                    in_script_note = false;
                    para.notes.push(ScriptNote {
                        id: uuid::Uuid::new_v4().to_string(),
                        author: current_note_author.clone(),
                        text: current_note_text.trim().to_string(),
                        color: current_note_color.clone(),
                    });
                }
                "Paragraph" if !in_script_note => break,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }

    if !had_dual {
        if para.runs.is_empty() {
            para.runs.push(TextRun::plain(""));
        }
        out.push(ContentBlock::Paragraph(para));
    } else {
        // Real FD13 `.fdx` files can place trailing `<Text>` right after `</DualDialogue>` inside the same `<Paragraph>`!
        let has_trailing_text = para.runs.iter().any(|r| !r.text.trim().is_empty());
        if has_trailing_text {
            if let Some(first_run) = para.runs.first_mut() {
                first_run.text = first_run.text.trim_start().to_string();
            }
            out.push(ContentBlock::Paragraph(para));
        }
    }
    Ok(out)
}

fn parse_element_settings(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
) -> Result<Option<ElementSetting>, FdxError> {
    let Some(type_name) = attr_str(start, "Type") else {
        skip_element(reader, "ElementSettings")?;
        return Ok(None);
    };
    let element_type = ElementType::from_fdx_name(&type_name);
    let mut setting = Document::default_fd13_element_settings()
        .into_iter()
        .find(|s| s.element_type == element_type)
        .unwrap_or(ElementSetting {
            element_type,
            font: "Courier Final Draft".into(),
            size_pt: 12.0,
            style: TextStyle::default(),
            alignment: Alignment::Left,
            left_indent_in: 1.50,
            right_indent_in: 7.50,
            first_indent_in: 0.0,
            space_before_pt: 12.0,
            spacing: 1.0,
            starts_new_page: false,
        });

    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                "FontSpec" => {
                    if let Some(f) = attr_str(&e, "Font") {
                        setting.font = f;
                    }
                    if let Some(sz) = attr_f64(&e, "Size") {
                        setting.size_pt = sz;
                    }
                    if let Some(st) = attr_str(&e, "Style") {
                        setting.style = TextStyle::from_fdx_style(&st);
                    }
                }
                "ParagraphSpec" => {
                    if let Some(a) = attr_str(&e, "Alignment") {
                        setting.alignment = Alignment::from_fdx(&a);
                    }
                    if let Some(v) = attr_f64(&e, "LeftIndent") {
                        setting.left_indent_in = v;
                    }
                    if let Some(v) = attr_f64(&e, "RightIndent") {
                        setting.right_indent_in = v;
                    }
                    if let Some(v) = attr_f64(&e, "FirstIndent") {
                        setting.first_indent_in = v;
                    }
                    if let Some(v) = attr_f64(&e, "SpaceBefore") {
                        setting.space_before_pt = v;
                    }
                    if let Some(v) = attr_f64(&e, "Spacing") {
                        setting.spacing = v;
                    }
                    if let Some(v) = attr_bool_yes(&e, "StartsNewPage") {
                        setting.starts_new_page = v;
                    }
                }
                _ => {}
            },
            Event::End(e) if e.name().as_ref() == "ElementSettings" => break,
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(Some(setting))
}

fn parse_page_layout(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
    layout: &mut PageLayout,
) -> Result<bool, FdxError> {
    let mut explicit_font_profile = false;
    // FDX stores PageLayout margins in 72nds of an inch (points)
    if let Some(v) = attr_f64(start, "TopMargin") {
        layout.top_margin_in = v / 72.0;
    }
    if let Some(v) = attr_f64(start, "BottomMargin") {
        layout.bottom_margin_in = v / 72.0;
    }
    if let Some(v) = attr_f64(start, "HeaderMargin") {
        layout.header_margin_in = v / 72.0;
    }
    if let Some(v) = attr_f64(start, "FooterMargin") {
        layout.footer_margin_in = v / 72.0;
    }
    if let Some(v) = attr_bool_yes(start, "BreakDialogueAndActionAtSentences") {
        layout.break_dialogue_and_action_at_sentences = v;
    }
    if let Some(mode) = attr_str(start, "LineSpacing") {
        layout.line_spacing_mode = LineSpacingMode::from_fdx(&mode);
    }
    if let Some(fp) = attr_str(start, "FontProfile").and_then(|s| FontProfile::from_fdx_profile(&s))
    {
        layout.font_profile = fp;
        explicit_font_profile = true;
    }
    if let Some(v) = attr_bool_yes(start, "ShowSceneNumbers") {
        layout.show_scene_numbers = v;
    }
    if let Some(v) = attr_bool_yes(start, "SceneNumbersLeft") {
        layout.scene_numbers_left = v;
    }
    if let Some(v) = attr_bool_yes(start, "SceneNumbersRight") {
        layout.scene_numbers_right = v;
    }

    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) | Event::Empty(e) => {
                if e.name().as_ref() == "PageSize" {
                    if let Some(w) = attr_f64(&e, "Width") {
                        layout.page_width_in = w;
                    }
                    if let Some(h) = attr_f64(&e, "Height") {
                        layout.page_height_in = h;
                    }
                    if (layout.page_width_in - 8.5).abs() < 0.05
                        && (layout.page_height_in - 11.0).abs() < 0.05
                    {
                        layout.preset = PaperSizePreset::UsLetter;
                    } else if (layout.page_width_in - 8.27).abs() < 0.08
                        && (layout.page_height_in - 11.69).abs() < 0.08
                    {
                        layout.preset = PaperSizePreset::A4;
                    } else {
                        layout.preset = PaperSizePreset::Custom;
                    }
                }
            }
            Event::End(e) if e.name().as_ref() == "PageLayout" => break,
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(explicit_font_profile)
}

fn parse_mores_and_continueds(
    reader: &mut Reader<&[u8]>,
    mc: &mut MoresAndContinueds,
) -> Result<(), FdxError> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                "DialogueBreaks" => {
                    if let Some(v) = attr_bool_yes(&e, "TopOfNext") {
                        mc.dialogue_breaks_top = v;
                    }
                    if let Some(v) = attr_bool_yes(&e, "BottomOfPage") {
                        mc.dialogue_breaks_bottom = v;
                    }
                    if let Some(v) = attr_bool_yes(&e, "AutomaticCharacterContinueds") {
                        mc.automatic_character_continueds = v;
                    }
                    if let Some(s) = attr_str(&e, "DialogueTop") {
                        mc.dialogue_top_text = s;
                    }
                    if let Some(s) = attr_str(&e, "DialogueBottom") {
                        mc.dialogue_bottom_text = s;
                    }
                    if let Some(s) = attr_str(&e, "DialogueCont") {
                        mc.character_continued_text = s;
                    }
                }
                "SceneBreaks" => {
                    if let Some(v) = attr_bool_yes(&e, "SceneTopOfNext") {
                        mc.scene_breaks_top = v;
                    }
                    if let Some(v) = attr_bool_yes(&e, "SceneBottomOfPage") {
                        mc.scene_breaks_bottom = v;
                    }
                    if let Some(v) = attr_bool_yes(&e, "ContinuedNumber") {
                        mc.scene_continued_number = v;
                    }
                    if let Some(s) = attr_str(&e, "SceneTop") {
                        mc.scene_top_text = s;
                    }
                    if let Some(s) = attr_str(&e, "SceneBottom") {
                        mc.scene_bottom_text = s;
                    }
                }
                _ => {}
            },
            Event::End(e) if e.name().as_ref() == "MoresAndContinueds" => break,
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}

fn parse_header_and_footer(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
    hf: &mut HeaderAndFooter,
) -> Result<(), FdxError> {
    if let Some(v) = attr_bool_yes(start, "HeaderVisible") {
        hf.header_visible = v;
    }
    if let Some(v) = attr_bool_yes(start, "HeaderFirstPage") {
        hf.header_first_page = v;
    }
    if let Some(v) = attr_bool_yes(start, "FooterVisible") {
        hf.footer_visible = v;
    }
    if let Some(v) = attr_bool_yes(start, "FooterFirstPage") {
        hf.footer_first_page = v;
    }
    if let Some(v) = attr_u32(start, "StartingPage") {
        hf.starting_page = v;
    }
    let has_explicit_cols = attr_str(start, "HeaderLeft").is_some()
        || attr_str(start, "HeaderCenter").is_some()
        || attr_str(start, "HeaderRight").is_some();
    if has_explicit_cols {
        hf.header_left_text = attr_str(start, "HeaderLeft").unwrap_or_default();
        hf.header_center_text = attr_str(start, "HeaderCenter").unwrap_or_default();
        hf.header_right_text = attr_str(start, "HeaderRight").unwrap_or_default();
    }
    if let Some(v) = attr_bool_yes(start, "ShowPageNumber") {
        hf.show_page_number = v;
    }

    let mut in_header = false;
    let mut in_footer = false;
    let mut hf_text_buf = String::new();
    let flush_hf_text = |hf: &mut HeaderAndFooter,
                         text_buf: &mut String,
                         in_header: bool,
                         in_footer: bool,
                         has_explicit_cols: bool| {
        let trimmed = text_buf.trim();
        if !trimmed.is_empty() && trimmed != "." {
            if in_header && !has_explicit_cols {
                if !hf.header_left_text.is_empty() {
                    hf.header_left_text.push(' ');
                }
                hf.header_left_text.push_str(trimmed);
            } else if in_footer {
                if !hf.footer_text.is_empty() {
                    hf.footer_text.push(' ');
                }
                hf.footer_text.push_str(trimmed);
            }
        }
        text_buf.clear();
    };
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => {
                flush_hf_text(
                    &mut *hf,
                    &mut hf_text_buf,
                    in_header,
                    in_footer,
                    has_explicit_cols,
                );
                match e.name().as_ref() {
                    "Header" => in_header = true,
                    "Footer" => in_footer = true,
                    _ => {}
                }
            }
            Event::Empty(e) => {
                flush_hf_text(
                    &mut *hf,
                    &mut hf_text_buf,
                    in_header,
                    in_footer,
                    has_explicit_cols,
                );
                if e.name().as_ref() == "DynamicLabel" {
                    let ty = attr_str(&e, "Type").unwrap_or_default();
                    match ty.as_str() {
                        "Page #" => {
                            if in_header {
                                hf.show_page_number = true;
                            } else if in_footer {
                                hf.footer_text.push_str("{PAGE}");
                            }
                        }
                        "Active Revision" => {
                            if in_footer {
                                if !hf.footer_text.is_empty() && !hf.footer_text.ends_with(' ') {
                                    hf.footer_text.push(' ');
                                }
                                hf.footer_text.push_str("{REVISION}");
                            } else if !has_explicit_cols {
                                if !hf.header_left_text.is_empty()
                                    && !hf.header_left_text.ends_with(' ')
                                {
                                    hf.header_left_text.push(' ');
                                }
                                hf.header_left_text.push_str("{REVISION}");
                            }
                        }
                        "Last Revised" | "Date" => {
                            if in_footer {
                                if !hf.footer_text.is_empty() && !hf.footer_text.ends_with(' ') {
                                    hf.footer_text.push(' ');
                                }
                                hf.footer_text.push_str("{DATE}");
                            } else if !has_explicit_cols {
                                if !hf.header_left_text.is_empty()
                                    && !hf.header_left_text.ends_with(' ')
                                {
                                    hf.header_left_text.push(' ');
                                }
                                hf.header_left_text.push_str("{DATE}");
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::Text(t) => {
                hf_text_buf.push_str(&t.xml10_content());
            }
            Event::GeneralRef(r) => {
                hf_text_buf.push_str(&resolve_xml_ref_strict(&r)?);
            }
            Event::End(e) => {
                flush_hf_text(
                    &mut *hf,
                    &mut hf_text_buf,
                    in_header,
                    in_footer,
                    has_explicit_cols,
                );
                match e.name().as_ref() {
                    "Header" => in_header = false,
                    "Footer" => in_footer = false,
                    "HeaderAndFooter" => break,
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}

fn parse_title_page(reader: &mut Reader<&[u8]>, tp: &mut TitlePage) -> Result<(), FdxError> {
    let mut lines: Vec<(Option<String>, String)> = Vec::new();
    let mut buf = Vec::new();
    let mut in_text = false;
    let mut current_line = String::new();
    let mut current_field: Option<String> = None;

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.name().as_ref() {
                "Text" => in_text = true,
                "Paragraph" => {
                    current_line.clear();
                    current_field = attr_str(&e, "Field");
                }
                _ => {}
            },
            Event::Text(t) if in_text => {
                current_line.push_str(&t.xml10_content());
            }
            Event::GeneralRef(r) if in_text => {
                current_line.push_str(&resolve_xml_ref_strict(&r)?);
            }
            Event::End(e) => match e.name().as_ref() {
                "Text" => in_text = false,
                "Paragraph" => {
                    let trimmed = current_line.trim().to_string();
                    if !trimmed.is_empty() {
                        lines.push((current_field.take(), trimmed));
                    } else {
                        current_field = None;
                    }
                }
                "TitlePage" => break,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }

    if !lines.is_empty() {
        tp.enabled = true;
        let has_fields = lines.iter().any(|(f, _)| f.is_some());
        if has_fields {
            tp.title.clear();
            tp.credit.clear();
            tp.author.clear();
            tp.source.clear();
            tp.draft_date.clear();
            tp.contact.clear();
            tp.copyright.clear();
            for (field, val) in lines {
                match field.as_deref() {
                    Some("Title") => tp.title = val,
                    Some("Credit") => tp.credit = val,
                    Some("Author") => tp.author = val,
                    Some("Source") => tp.source = val,
                    Some("DraftDate") => tp.draft_date = val,
                    Some("Contact") => tp.contact = val,
                    Some("Copyright") => tp.copyright = val,
                    _ => {
                        if !tp.contact.is_empty() {
                            tp.contact.push('\n');
                        }
                        tp.contact.push_str(&val);
                    }
                }
            }
        } else {
            tp.title = lines.first().map(|(_, v)| v.clone()).unwrap_or_default();
            if lines.len() >= 2 {
                tp.credit = lines[1].1.clone();
            }
            if lines.len() >= 3 {
                tp.author = lines[2].1.clone();
            }
            if lines.len() >= 4 {
                tp.contact = lines[3..]
                    .iter()
                    .map(|(_, v)| v.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
            }
        }
    }
    Ok(())
}

fn parse_revisions(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
    rev: &mut RevisionConfig,
) -> Result<(), FdxError> {
    if let Some(a) = attr_bool_yes(start, "RevisionMode") {
        rev.active = a;
    }
    if let Some(id) = attr_u32(start, "ActiveSet") {
        rev.active_set_id = id;
    }
    if let Some(sp) = attr_bool_yes(start, "ShowAllPages") {
        rev.show_page_colors = sp;
    }
    if let Some(sc) = attr_bool_yes(start, "ShowAllColors") {
        rev.show_text_colors = sc;
    }
    let mut parsed_sets = Vec::new();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "Revision" => {
                let id = attr_u32(&e, "ID").unwrap_or((parsed_sets.len() + 1) as u32);
                let name = attr_str(&e, "Name").unwrap_or_else(|| format!("Rev. {}", id));
                let mark = attr_str(&e, "Mark").unwrap_or_else(|| "*".into());
                let page_color = attr_str(&e, "PageColor").unwrap_or_else(|| "#FFFFFF".into());
                let color = attr_str(&e, "Color").unwrap_or_else(|| "#000000".into());
                let date = attr_str(&e, "Date").unwrap_or_default();
                parsed_sets.push(RevisionSet {
                    id,
                    name,
                    color_hex: normalize_fdx_color(&color),
                    page_color_hex: normalize_fdx_color(&page_color),
                    mark,
                    date,
                });
            }
            Event::End(e) if e.name().as_ref() == "Revisions" => break,
            Event::Eof => break,
            _ => {}
        }
    }
    if !parsed_sets.is_empty() {
        rev.sets = parsed_sets;
    }
    Ok(())
}

/// Validate `#RRGGBB` or FDX 16-bit `#RRRRGGGGBBBB` strictly against ASCII hex digits.
fn try_sanitize_hex_color(c: &str) -> Option<String> {
    let s = c.trim();
    let hex = s.strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if hex.len() == 12 {
        Some(format!("#{}{}{}", &hex[0..2], &hex[4..6], &hex[8..10]))
    } else if hex.len() == 6 {
        Some(format!("#{}", hex))
    } else {
        None
    }
}

fn sanitize_hex_color(c: &str, fallback: &str) -> String {
    try_sanitize_hex_color(c).unwrap_or_else(|| fallback.to_string())
}

/// FDX uses 16-bit per channel colors like `#FFFFFFFFFFFF`; convert to 8-bit `#RRGGBB`.
fn normalize_fdx_color(c: &str) -> String {
    sanitize_hex_color(c, "#FFFFFF")
}

fn to_fdx_color(c: &str) -> String {
    let s = c.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            if hex.len() == 6 {
                return format!("#{0}{0}{1}{1}{2}{2}", &hex[0..2], &hex[2..4], &hex[4..6]);
            } else if hex.len() == 12 {
                return format!("#{}", hex);
            }
        }
    }
    "#000000000000".to_string()
}

fn parse_smart_type(reader: &mut Reader<&[u8]>, st: &mut SmartTypeLists) -> Result<(), FdxError> {
    let mut section = String::new();
    let mut in_item = false;
    let mut current = String::new();
    let mut buf = Vec::new();
    let mut seen_chars: std::collections::HashSet<String> = st.characters.iter().cloned().collect();
    let mut seen_exts: std::collections::HashSet<String> = st.extensions.iter().cloned().collect();
    let mut seen_intros: std::collections::HashSet<String> =
        st.scene_intros.iter().cloned().collect();
    let mut seen_locs: std::collections::HashSet<String> = st.locations.iter().cloned().collect();
    let mut seen_times: std::collections::HashSet<String> =
        st.times_of_day.iter().cloned().collect();
    let mut seen_trans: std::collections::HashSet<String> =
        st.transitions.iter().cloned().collect();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.name().as_ref() {
                "Characters" | "Extensions" | "SceneIntros" | "Locations" | "TimesOfDay"
                | "Transitions" => {
                    section = e.name().as_ref().to_string();
                }
                "Character" | "Extension" | "SceneIntro" | "Location" | "TimeOfDay"
                | "Transition" => {
                    in_item = true;
                    current.clear();
                }
                _ => {}
            },
            Event::Text(t) if in_item => {
                current.push_str(&t.xml10_content());
            }
            Event::GeneralRef(r) if in_item => {
                current.push_str(&resolve_xml_ref_strict(&r)?);
            }
            Event::End(e) => match e.name().as_ref() {
                "Character" | "Extension" | "SceneIntro" | "Location" | "TimeOfDay"
                | "Transition" => {
                    in_item = false;
                    let val = current.trim().to_string();
                    if !val.is_empty() {
                        let target = match section.as_str() {
                            "Characters" => Some((&mut st.characters, &mut seen_chars)),
                            "Extensions" => Some((&mut st.extensions, &mut seen_exts)),
                            "SceneIntros" => Some((&mut st.scene_intros, &mut seen_intros)),
                            "Locations" => Some((&mut st.locations, &mut seen_locs)),
                            "TimesOfDay" => Some((&mut st.times_of_day, &mut seen_times)),
                            "Transitions" => Some((&mut st.transitions, &mut seen_trans)),
                            _ => None,
                        };
                        if let Some((list, seen)) = target {
                            if seen.insert(val.clone()) {
                                list.push(val);
                            }
                        }
                    }
                }
                "SmartType" => break,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}

fn resolve_fdx_font(explicit: &str, profile: FontProfile) -> &str {
    let trimmed = explicit.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("Courier Final Draft")
        || trimmed.eq_ignore_ascii_case("Courier Prime")
        || trimmed.eq_ignore_ascii_case("Courier New")
    {
        profile.fdx_font_name()
    } else {
        trimmed
    }
}

/// Serialize a `Document` into standard Final Draft 13 `.fdx` XML.
pub fn serialize_fdx(doc: &Document) -> Result<String, FdxError> {
    let mut writer = Writer::new_with_indent(Cursor::new(Vec::new()), b' ', 2);
    writer.write_event(Event::Decl(BytesDecl::new(
        "1.0",
        Some("UTF-8"),
        Some("no"),
    )))?;

    let mut root = BytesStart::new("FinalDraft");
    root.push_attribute(("DocumentType", doc.document_type.as_str()));
    root.push_attribute(("Template", "No"));
    root.push_attribute(("Version", doc.fdx_version.as_str()));
    writer.write_event(Event::Start(root))?;

    // <Content>
    writer.write_event(Event::Start(BytesStart::new("Content")))?;
    for block in &doc.blocks {
        match block {
            ContentBlock::Paragraph(p) => write_paragraph(&mut writer, doc, p)?,
            ContentBlock::DualDialogue(dd) => {
                writer.write_event(Event::Start(BytesStart::new("Paragraph")))?;
                writer.write_event(Event::Start(BytesStart::new("DualDialogue")))?;
                for p in &dd.left {
                    write_paragraph(&mut writer, doc, p)?;
                }
                for p in &dd.right {
                    write_paragraph(&mut writer, doc, p)?;
                }
                writer.write_event(Event::End(BytesEnd::new("DualDialogue")))?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
        }
    }
    writer.write_event(Event::End(BytesEnd::new("Content")))?;

    // <ElementSettings>
    for es in &doc.element_settings {
        let mut el = BytesStart::new("ElementSettings");
        el.push_attribute(("Type", es.element_type.to_fdx_name()));
        writer.write_event(Event::Start(el))?;

        let mut fs = BytesStart::new("FontSpec");
        fs.push_attribute(("AdornmentStyle", "0"));
        fs.push_attribute(("Background", "#FFFFFFFFFFFF"));
        fs.push_attribute(("Color", "#000000000000"));
        fs.push_attribute((
            "Font",
            resolve_fdx_font(&es.font, doc.page_layout.font_profile),
        ));
        fs.push_attribute(("RevisionID", "0"));
        let sz = format!("{}", es.size_pt as i32);
        fs.push_attribute(("Size", sz.as_str()));
        let st = es.style.to_fdx_style();
        fs.push_attribute(("Style", st.as_str()));
        writer.write_event(Event::Empty(fs))?;

        let mut ps = BytesStart::new("ParagraphSpec");
        ps.push_attribute(("Alignment", es.alignment.to_fdx()));
        let fi = format!("{:.2}", es.first_indent_in);
        let li = format!("{:.2}", es.left_indent_in);
        let ri = format!("{:.2}", es.right_indent_in);
        let sb = format!("{}", es.space_before_pt as i32);
        let sp = format!("{}", es.spacing);
        ps.push_attribute(("FirstIndent", fi.as_str()));
        ps.push_attribute(("Leading", "Regular"));
        ps.push_attribute(("LeftIndent", li.as_str()));
        ps.push_attribute(("RightIndent", ri.as_str()));
        ps.push_attribute(("SpaceBefore", sb.as_str()));
        ps.push_attribute(("Spacing", sp.as_str()));
        ps.push_attribute((
            "StartsNewPage",
            if es.starts_new_page { "Yes" } else { "No" },
        ));
        writer.write_event(Event::Empty(ps))?;

        writer.write_event(Event::End(BytesEnd::new("ElementSettings")))?;
    }

    // <PageLayout>
    let mut pl = BytesStart::new("PageLayout");
    pl.push_attribute(("BackgroundColor", "#FFFFFFFFFFFF"));
    let bm = format!(
        "{}",
        (doc.page_layout.bottom_margin_in * 72.0).round() as i32
    );
    let tm = format!("{}", (doc.page_layout.top_margin_in * 72.0).round() as i32);
    let hm = format!(
        "{}",
        (doc.page_layout.header_margin_in * 72.0).round() as i32
    );
    let fm = format!(
        "{}",
        (doc.page_layout.footer_margin_in * 72.0).round() as i32
    );
    pl.push_attribute(("BottomMargin", bm.as_str()));
    pl.push_attribute((
        "BreakDialogueAndActionAtSentences",
        if doc.page_layout.break_dialogue_and_action_at_sentences {
            "Yes"
        } else {
            "No"
        },
    ));
    pl.push_attribute(("DocumentLeading", "Normal"));
    pl.push_attribute(("FooterMargin", fm.as_str()));
    pl.push_attribute(("ForegroundColor", "#000000000000"));
    pl.push_attribute(("HeaderMargin", hm.as_str()));
    pl.push_attribute(("LineSpacing", doc.page_layout.line_spacing_mode.to_fdx()));
    pl.push_attribute(("FontProfile", doc.page_layout.font_profile.to_fdx_profile()));
    pl.push_attribute((
        "ShowSceneNumbers",
        if doc.page_layout.show_scene_numbers {
            "Yes"
        } else {
            "No"
        },
    ));
    pl.push_attribute((
        "SceneNumbersLeft",
        if doc.page_layout.scene_numbers_left {
            "Yes"
        } else {
            "No"
        },
    ));
    pl.push_attribute((
        "SceneNumbersRight",
        if doc.page_layout.scene_numbers_right {
            "Yes"
        } else {
            "No"
        },
    ));
    pl.push_attribute(("TopMargin", tm.as_str()));
    writer.write_event(Event::Start(pl))?;

    let mut psz = BytesStart::new("PageSize");
    let pw = format!("{:.2}", doc.page_layout.page_width_in);
    let ph = format!("{:.2}", doc.page_layout.page_height_in);
    psz.push_attribute(("Height", ph.as_str()));
    psz.push_attribute(("Width", pw.as_str()));
    writer.write_event(Event::Empty(psz))?;
    writer.write_event(Event::End(BytesEnd::new("PageLayout")))?;

    // <HeaderAndFooter>
    let mut hf = BytesStart::new("HeaderAndFooter");
    hf.push_attribute((
        "FooterFirstPage",
        if doc.header_and_footer.footer_first_page {
            "Yes"
        } else {
            "No"
        },
    ));
    hf.push_attribute((
        "FooterVisible",
        if doc.header_and_footer.footer_visible {
            "Yes"
        } else {
            "No"
        },
    ));
    hf.push_attribute((
        "HeaderFirstPage",
        if doc.header_and_footer.header_first_page {
            "Yes"
        } else {
            "No"
        },
    ));
    hf.push_attribute((
        "HeaderVisible",
        if doc.header_and_footer.header_visible {
            "Yes"
        } else {
            "No"
        },
    ));
    let spg = doc.header_and_footer.starting_page.to_string();
    hf.push_attribute(("StartingPage", spg.as_str()));
    hf.push_attribute((
        "ShowPageNumber",
        if doc.header_and_footer.show_page_number {
            "Yes"
        } else {
            "No"
        },
    ));
    if !doc.header_and_footer.header_left_text.is_empty()
        || !doc.header_and_footer.header_center_text.is_empty()
        || !doc.header_and_footer.header_right_text.is_empty()
    {
        hf.push_attribute((
            "HeaderLeft",
            doc.header_and_footer.header_left_text.as_str(),
        ));
        hf.push_attribute((
            "HeaderCenter",
            doc.header_and_footer.header_center_text.as_str(),
        ));
        hf.push_attribute((
            "HeaderRight",
            doc.header_and_footer.header_right_text.as_str(),
        ));
    }
    writer.write_event(Event::Start(hf))?;

    writer.write_event(Event::Start(BytesStart::new("Header")))?;
    let mut hp = BytesStart::new("Paragraph");
    hp.push_attribute(("Alignment", "Right"));
    writer.write_event(Event::Start(hp))?;
    if !doc.header_and_footer.header_left_text.is_empty() {
        write_hf_template_with_dynamic_labels(
            &mut writer,
            &format!("{}    ", doc.header_and_footer.header_left_text),
        )?;
    }
    if !doc.header_and_footer.header_center_text.is_empty() {
        write_hf_template_with_dynamic_labels(
            &mut writer,
            &format!("{}    ", doc.header_and_footer.header_center_text),
        )?;
    }
    if !doc.header_and_footer.header_right_text.is_empty() {
        write_hf_template_with_dynamic_labels(
            &mut writer,
            &doc.header_and_footer.header_right_text,
        )?;
    } else if doc.header_and_footer.show_page_number {
        let mut dl = BytesStart::new("DynamicLabel");
        dl.push_attribute(("Type", "Page #"));
        writer.write_event(Event::Empty(dl))?;
        writer.write_event(Event::Start(BytesStart::new("Text")))?;
        writer.write_event(Event::Text(BytesText::new(".")))?;
        writer.write_event(Event::End(BytesEnd::new("Text")))?;
    }
    writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
    writer.write_event(Event::End(BytesEnd::new("Header")))?;

    writer.write_event(Event::Start(BytesStart::new("Footer")))?;
    if !doc.header_and_footer.footer_text.is_empty() {
        writer.write_event(Event::Start(BytesStart::new("Paragraph")))?;
        write_hf_template_with_dynamic_labels(&mut writer, &doc.header_and_footer.footer_text)?;
        writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
    }
    writer.write_event(Event::End(BytesEnd::new("Footer")))?;
    writer.write_event(Event::End(BytesEnd::new("HeaderAndFooter")))?;

    // <MoresAndContinueds>
    writer.write_event(Event::Start(BytesStart::new("MoresAndContinueds")))?;
    let mut db = BytesStart::new("DialogueBreaks");
    db.push_attribute((
        "AutomaticCharacterContinueds",
        if doc.mores_and_continueds.automatic_character_continueds {
            "Yes"
        } else {
            "No"
        },
    ));
    db.push_attribute((
        "BottomOfPage",
        if doc.mores_and_continueds.dialogue_breaks_bottom {
            "Yes"
        } else {
            "No"
        },
    ));
    db.push_attribute((
        "DialogueBottom",
        doc.mores_and_continueds.dialogue_bottom_text.as_str(),
    ));
    db.push_attribute((
        "DialogueCont",
        doc.mores_and_continueds.character_continued_text.as_str(),
    ));
    db.push_attribute((
        "DialogueTop",
        doc.mores_and_continueds.dialogue_top_text.as_str(),
    ));
    db.push_attribute((
        "TopOfNext",
        if doc.mores_and_continueds.dialogue_breaks_top {
            "Yes"
        } else {
            "No"
        },
    ));
    writer.write_event(Event::Empty(db))?;

    let mut sb = BytesStart::new("SceneBreaks");
    sb.push_attribute((
        "ContinuedNumber",
        if doc.mores_and_continueds.scene_continued_number {
            "Yes"
        } else {
            "No"
        },
    ));
    sb.push_attribute((
        "SceneBottom",
        doc.mores_and_continueds.scene_bottom_text.as_str(),
    ));
    sb.push_attribute((
        "SceneBottomOfPage",
        if doc.mores_and_continueds.scene_breaks_bottom {
            "Yes"
        } else {
            "No"
        },
    ));
    sb.push_attribute(("SceneTop", doc.mores_and_continueds.scene_top_text.as_str()));
    sb.push_attribute((
        "SceneTopOfNext",
        if doc.mores_and_continueds.scene_breaks_top {
            "Yes"
        } else {
            "No"
        },
    ));
    writer.write_event(Event::Empty(sb))?;
    writer.write_event(Event::End(BytesEnd::new("MoresAndContinueds")))?;

    // <TitlePage>
    if doc.title_page.enabled {
        writer.write_event(Event::Start(BytesStart::new("TitlePage")))?;
        writer.write_event(Event::Start(BytesStart::new("Content")))?;
        for (field, line) in [
            ("Title", &doc.title_page.title),
            ("Credit", &doc.title_page.credit),
            ("Author", &doc.title_page.author),
            ("Source", &doc.title_page.source),
            ("DraftDate", &doc.title_page.draft_date),
            ("Contact", &doc.title_page.contact),
            ("Copyright", &doc.title_page.copyright),
        ] {
            if !line.trim().is_empty() {
                let mut p = BytesStart::new("Paragraph");
                p.push_attribute(("Alignment", "Center"));
                p.push_attribute(("Field", field));
                writer.write_event(Event::Start(p))?;
                writer.write_event(Event::Start(BytesStart::new("Text")))?;
                writer.write_event(Event::Text(BytesText::new(line)))?;
                writer.write_event(Event::End(BytesEnd::new("Text")))?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
        }
        writer.write_event(Event::End(BytesEnd::new("Content")))?;
        writer.write_event(Event::End(BytesEnd::new("TitlePage")))?;
    }

    // <Revisions>
    let mut revs = BytesStart::new("Revisions");
    let active_id = doc.revisions.active_set_id.to_string();
    revs.push_attribute(("ActiveSet", active_id.as_str()));
    revs.push_attribute(("Location", "7.75"));
    revs.push_attribute((
        "RevisionMode",
        if doc.revisions.active { "Yes" } else { "No" },
    ));
    revs.push_attribute((
        "ShowAllPages",
        if doc.revisions.show_page_colors {
            "Yes"
        } else {
            "No"
        },
    ));
    revs.push_attribute((
        "ShowAllColors",
        if doc.revisions.show_text_colors {
            "Yes"
        } else {
            "No"
        },
    ));
    writer.write_event(Event::Start(revs))?;
    for set in &doc.revisions.sets {
        let mut r = BytesStart::new("Revision");
        let id = set.id.to_string();
        let col = to_fdx_color(&set.color_hex);
        let pcol = to_fdx_color(&set.page_color_hex);
        r.push_attribute(("Color", col.as_str()));
        if !set.date.is_empty() {
            r.push_attribute(("Date", set.date.as_str()));
        }
        r.push_attribute(("FullRevision", "No"));
        r.push_attribute(("ID", id.as_str()));
        r.push_attribute(("Mark", set.mark.as_str()));
        r.push_attribute(("Name", set.name.as_str()));
        r.push_attribute(("PageColor", pcol.as_str()));
        writer.write_event(Event::Empty(r))?;
    }
    writer.write_event(Event::End(BytesEnd::new("Revisions")))?;

    if doc.locked_pages.pages_locked || doc.locked_pages.scenes_locked {
        let mut lp = BytesStart::new("LockedPages");
        lp.push_attribute((
            "Locked",
            if doc.locked_pages.pages_locked {
                "Yes"
            } else {
                "No"
            },
        ));
        lp.push_attribute((
            "ScenesLocked",
            if doc.locked_pages.scenes_locked {
                "Yes"
            } else {
                "No"
            },
        ));
        writer.write_event(Event::Empty(lp))?;
    }

    // <SmartType>
    writer.write_event(Event::Start(BytesStart::new("SmartType")))?;
    write_smart_list(
        &mut writer,
        "Characters",
        "Character",
        &doc.smart_type.characters,
    )?;
    write_smart_list(
        &mut writer,
        "Extensions",
        "Extension",
        &doc.smart_type.extensions,
    )?;
    write_smart_list(
        &mut writer,
        "SceneIntros",
        "SceneIntro",
        &doc.smart_type.scene_intros,
    )?;
    write_smart_list(
        &mut writer,
        "Locations",
        "Location",
        &doc.smart_type.locations,
    )?;
    write_smart_list(
        &mut writer,
        "TimesOfDay",
        "TimeOfDay",
        &doc.smart_type.times_of_day,
    )?;
    write_smart_list(
        &mut writer,
        "Transitions",
        "Transition",
        &doc.smart_type.transitions,
    )?;
    writer.write_event(Event::End(BytesEnd::new("SmartType")))?;

    // Persist Screenplay metadata cleanly as native XML (ignored safely by FD13)
    let has_para_meta = doc.blocks.iter().any(|b| match b {
        ContentBlock::Paragraph(p) => {
            !p.alternates.is_empty()
                || p.scene_properties
                    .as_ref()
                    .and_then(|sp| sp.color.as_ref())
                    .is_some()
        }
        _ => false,
    });
    if !doc.beats.is_empty()
        || !doc.beat_connections.is_empty()
        || (!doc.beat_board_template.is_empty() && doc.beat_board_template != "free")
        || !doc.character_highlights.is_empty()
        || !doc.outline_groups.is_empty()
        || !doc.bookmarks.is_empty()
        || !doc.tags.is_empty()
        || has_para_meta
    {
        writer.write_event(Event::Start(BytesStart::new("ScreenplayMeta")))?;
        if !doc.beat_board_template.is_empty() && doc.beat_board_template != "free" {
            let mut bc = BytesStart::new("BeatBoardConfig");
            bc.push_attribute(("Template", doc.beat_board_template.as_str()));
            writer.write_event(Event::Empty(bc))?;
        }
        for b in &doc.beats {
            let mut be = BytesStart::new("Beat");
            be.push_attribute(("ID", b.id.as_str()));
            be.push_attribute(("Title", b.title.as_str()));
            be.push_attribute(("Body", b.body.as_str()));
            be.push_attribute(("Color", b.color.as_str()));
            let xs = format!("{:.1}", b.x);
            let ys = format!("{:.1}", b.y);
            let ws = format!("{:.1}", b.width);
            be.push_attribute(("X", xs.as_str()));
            be.push_attribute(("Y", ys.as_str()));
            be.push_attribute(("Width", ws.as_str()));
            if let Some(si) = b.linked_scene_index {
                let sis = si.to_string();
                be.push_attribute(("SceneIndex", sis.as_str()));
            }
            writer.write_event(Event::Empty(be))?;
        }
        for lnk in &doc.beat_connections {
            let mut le = BytesStart::new("BeatLink");
            le.push_attribute(("ID", lnk.id.as_str()));
            le.push_attribute(("From", lnk.from_id.as_str()));
            le.push_attribute(("To", lnk.to_id.as_str()));
            if !lnk.label.is_empty() {
                le.push_attribute(("Label", lnk.label.as_str()));
            }
            writer.write_event(Event::Empty(le))?;
        }
        for (ch, col) in &doc.character_highlights {
            let mut he = BytesStart::new("Highlight");
            he.push_attribute(("Character", ch.as_str()));
            he.push_attribute(("Color", col.as_str()));
            writer.write_event(Event::Empty(he))?;
        }
        let block_id_map: Option<std::collections::HashMap<&str, usize>> = if !doc
            .outline_groups
            .is_empty()
            || !doc.bookmarks.is_empty()
            || !doc.tags.is_empty()
        {
            Some(
                doc.blocks
                    .iter()
                    .enumerate()
                    .map(|(i, b)| (b.id(), i))
                    .collect(),
            )
        } else {
            None
        };
        let resolve_idx = |pid: Option<&str>, fallback: usize| -> usize {
            if let Some(id) = pid.filter(|s| !s.is_empty()) {
                if let Some(map) = &block_id_map {
                    if let Some(&idx) = map.get(id) {
                        return idx;
                    }
                }
            }
            fallback.min(doc.blocks.len().saturating_sub(1))
        };
        for og in &doc.outline_groups {
            let mut e = BytesStart::new("OutlineGroup");
            e.push_attribute(("ID", og.id.as_str()));
            e.push_attribute(("Kind", og.kind.as_str()));
            e.push_attribute(("Title", og.title.as_str()));
            e.push_attribute(("Color", og.color.as_str()));
            let resolved = resolve_idx(og.paragraph_id.as_deref(), og.start_block_index);
            let sb = resolved.to_string();
            e.push_attribute(("StartBlock", sb.as_str()));
            e.push_attribute(("Collapsed", if og.collapsed { "Yes" } else { "No" }));
            writer.write_event(Event::Empty(e))?;
        }
        for bm in &doc.bookmarks {
            let mut e = BytesStart::new("Bookmark");
            e.push_attribute(("ID", bm.id.as_str()));
            e.push_attribute(("Label", bm.label.as_str()));
            let resolved = resolve_idx(bm.paragraph_id.as_deref(), bm.block_index);
            let bi = resolved.to_string();
            e.push_attribute(("BlockIndex", bi.as_str()));
            e.push_attribute(("Color", bm.color.as_str()));
            writer.write_event(Event::Empty(e))?;
        }
        for tg in &doc.tags {
            let mut e = BytesStart::new("Tag");
            e.push_attribute(("ID", tg.id.as_str()));
            let resolved = resolve_idx(tg.paragraph_id.as_deref(), tg.block_index);
            let bi = resolved.to_string();
            e.push_attribute(("BlockIndex", bi.as_str()));
            e.push_attribute(("Text", tg.text.as_str()));
            e.push_attribute(("Category", tg.category.as_str()));
            writer.write_event(Event::Empty(e))?;
        }
        for (bi, blk) in doc.blocks.iter().enumerate() {
            if let ContentBlock::Paragraph(p) = blk {
                let bi_s = bi.to_string();
                if let Some(col) = p.scene_properties.as_ref().and_then(|sp| sp.color.as_ref()) {
                    let mut e = BytesStart::new("SceneColor");
                    e.push_attribute(("BlockIndex", bi_s.as_str()));
                    e.push_attribute(("Color", col.as_str()));
                    writer.write_event(Event::Empty(e))?;
                }
                if !p.alternates.is_empty() {
                    let act_s = p.active_alternate.to_string();
                    for alt in &p.alternates {
                        let mut e = BytesStart::new("Alt");
                        e.push_attribute(("BlockIndex", bi_s.as_str()));
                        e.push_attribute(("Active", act_s.as_str()));
                        e.push_attribute(("Text", alt.as_str()));
                        writer.write_event(Event::Empty(e))?;
                    }
                }
            }
        }
        writer.write_event(Event::End(BytesEnd::new("ScreenplayMeta")))?;
    }

    // Write raw preserved sections verbatim
    let mut xml_bytes = writer.into_inner().into_inner();
    if !doc.preserved_xml_sections.is_empty() {
        for raw in &doc.preserved_xml_sections {
            xml_bytes.extend_from_slice(b"\n  ");
            xml_bytes.extend_from_slice(raw.as_bytes());
        }
    }
    xml_bytes.extend_from_slice(b"\n</FinalDraft>\n");

    Ok(String::from_utf8(xml_bytes)
        .unwrap_or_else(|e| String::from_utf8_lossy(&e.into_bytes()).into_owned()))
}

fn write_smart_list(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    group: &str,
    item: &str,
    values: &[String],
) -> Result<(), FdxError> {
    writer.write_event(Event::Start(BytesStart::new(group)))?;
    for v in values {
        writer.write_event(Event::Start(BytesStart::new(item)))?;
        writer.write_event(Event::Text(BytesText::new(v)))?;
        writer.write_event(Event::End(BytesEnd::new(item)))?;
    }
    writer.write_event(Event::End(BytesEnd::new(group)))?;
    Ok(())
}

fn write_paragraph(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    doc: &Document,
    p: &Paragraph,
) -> Result<(), FdxError> {
    let mut el = BytesStart::new("Paragraph");
    el.push_attribute(("Type", p.element_type.to_fdx_name()));
    if p.starts_new_page {
        el.push_attribute(("StartsNewPage", "Yes"));
    }
    if let Some(align) = p.alignment_override {
        el.push_attribute(("Alignment", align.to_fdx()));
    }
    if let Some(sb) = p.space_before_override {
        let s = format!("{:.2}", sb);
        el.push_attribute(("SpaceBefore", s.as_str()));
    }
    if let Some(li) = p.left_indent_override {
        let s = format!("{:.2}", li);
        el.push_attribute(("LeftIndent", s.as_str()));
    }
    if let Some(ri) = p.right_indent_override {
        let s = format!("{:.2}", ri);
        el.push_attribute(("RightIndent", s.as_str()));
    }
    if let Some(rev) = p.revision_id.filter(|&id| id > 0) {
        let rev_s = rev.to_string();
        el.push_attribute(("RevisionID", rev_s.as_str()));
    }
    if let Some(sp) = &p.scene_properties {
        if let Some(num) = &sp.number {
            el.push_attribute(("Number", num.as_str()));
        }
    }
    if let Some(lp) = &p.locked_page_break {
        el.push_attribute(("LockedPage", lp.as_str()));
    }
    writer.write_event(Event::Start(el))?;

    if let Some(sp) = &p.scene_properties {
        if sp.title.is_some() || sp.length.is_some() || sp.page.is_some() || sp.omitted {
            let mut sp_el = BytesStart::new("SceneProperties");
            if let Some(l) = &sp.length {
                sp_el.push_attribute(("Length", l.as_str()));
            }
            if sp.omitted {
                sp_el.push_attribute(("Omitted", "Yes"));
            }
            if let Some(pg) = &sp.page {
                sp_el.push_attribute(("Page", pg.as_str()));
            }
            if let Some(t) = &sp.title {
                sp_el.push_attribute(("Title", t.as_str()));
            }
            writer.write_event(Event::Empty(sp_el))?;
        }
    }

    for run in &p.runs {
        let mut t = BytesStart::new("Text");
        let has_inline_style = run.style.bold
            || run.style.italic
            || run.style.underline
            || run.style.strikethrough
            || run.style.all_caps;
        let has_override = has_inline_style
            || run.font.is_some()
            || run.size.is_some()
            || run.color.is_some()
            || run.revision_id.is_some();

        if has_override {
            // Final Draft 13 requires companion FontSpec attributes (AdornmentStyle, Background,
            // Color, Font, RevisionID, Size, Style) on styled <Text> runs so inline Bold/Italic/Underline
            // is never ignored or reset when opened in FD13.
            let setting = doc.setting_for_ref(&p.element_type);
            let mut merged_style = run.style;
            merged_style.all_caps |= setting.style.all_caps;
            let style_str = merged_style.to_fdx_style();
            let font_name = resolve_fdx_font(
                run.font.as_deref().unwrap_or(setting.font.as_str()),
                doc.page_layout.font_profile,
            );
            let sz_s = format!("{}", run.size.unwrap_or(setting.size_pt).round() as i32);
            let rev_s = run.revision_id.unwrap_or(0).to_string();
            let col_s = run
                .color
                .as_deref()
                .map(to_fdx_color)
                .unwrap_or_else(|| "#000000000000".to_string());

            t.push_attribute(("AdornmentStyle", "0"));
            t.push_attribute(("Background", "#FFFFFFFFFFFF"));
            t.push_attribute(("Color", col_s.as_str()));
            t.push_attribute(("Font", font_name));
            t.push_attribute(("RevisionID", rev_s.as_str()));
            t.push_attribute(("Size", sz_s.as_str()));
            t.push_attribute(("Style", style_str.as_str()));
        }
        writer.write_event(Event::Start(t))?;
        writer.write_event(Event::Text(BytesText::new(&run.text)))?;
        writer.write_event(Event::End(BytesEnd::new("Text")))?;
    }

    for note in &p.notes {
        let mut n = BytesStart::new("ScriptNote");
        if !note.author.is_empty() {
            n.push_attribute(("Author", note.author.as_str()));
        }
        n.push_attribute(("Color", note.color.as_str()));
        writer.write_event(Event::Start(n))?;
        writer.write_event(Event::Start(BytesStart::new("Paragraph")))?;
        writer.write_event(Event::Start(BytesStart::new("Text")))?;
        writer.write_event(Event::Text(BytesText::new(&note.text)))?;
        writer.write_event(Event::End(BytesEnd::new("Text")))?;
        writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
        writer.write_event(Event::End(BytesEnd::new("ScriptNote")))?;
    }

    writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
    Ok(())
}

/// Emit a Header/Footer template string into FD13 XML, turning `{PAGE}`, `{REVISION}`, `{DATE}`
/// into real `<DynamicLabel Type="..."/>` elements so Final Draft 13 renders them natively!
fn write_hf_template_with_dynamic_labels<W: std::io::Write>(
    writer: &mut Writer<W>,
    template: &str,
) -> Result<(), FdxError> {
    let tokens = [
        ("{PAGE}", "Page #"),
        ("{REVISION}", "Active Revision"),
        ("{DATE}", "Last Revised"),
    ];
    let mut rest = template;
    while !rest.is_empty() {
        let mut earliest: Option<(usize, &str, &str)> = None;
        for &(tok, label_type) in &tokens {
            if let Some(pos) = rest.find(tok) {
                if earliest.map(|e| pos < e.0).unwrap_or(true) {
                    earliest = Some((pos, tok, label_type));
                }
            }
        }
        match earliest {
            Some((pos, tok, label_type)) => {
                if pos > 0 {
                    writer.write_event(Event::Start(BytesStart::new("Text")))?;
                    writer.write_event(Event::Text(BytesText::new(&rest[..pos])))?;
                    writer.write_event(Event::End(BytesEnd::new("Text")))?;
                }
                let mut dl = BytesStart::new("DynamicLabel");
                dl.push_attribute(("Type", label_type));
                writer.write_event(Event::Empty(dl))?;
                rest = &rest[pos + tok.len()..];
            }
            None => {
                writer.write_event(Event::Start(BytesStart::new("Text")))?;
                writer.write_event(Event::Text(BytesText::new(rest)))?;
                writer.write_event(Event::End(BytesEnd::new("Text")))?;
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_xml_042_preserves_general_ref_entities_across_fdx_sections() {
        let fdx = r##"<?xml version="1.0" encoding="UTF-8" standalone="no" ?>
<FinalDraft DocumentType="Script" Template="No" Version="5">
  <Content>
    <Paragraph Type="Action">
      <Text>Tom &amp; Jerry &lt;1&gt; &quot;hi&quot; &apos;ok&apos; &#x2014; end</Text>
      <ScriptNote Author="Dir">Check &amp; verify &#x2014; now</ScriptNote>
    </Paragraph>
  </Content>
  <HeaderAndFooter HeaderVisible="Yes" FooterVisible="Yes">
    <Header><Paragraph><Text>Draft &amp; Notes</Text></Paragraph></Header>
    <Footer><Paragraph><Text>A &amp; B</Text></Paragraph></Footer>
  </HeaderAndFooter>
  <TitlePage>
    <Content>
      <Paragraph Field="Title"><Text>ROCK &amp; ROLL</Text></Paragraph>
    </Content>
  </TitlePage>
  <SmartType>
    <Characters><Character>A&amp;R EXEC</Character></Characters>
  </SmartType>
  <ScreenplayMeta>
    <Beat ID="b1" Title="Opening" Body="First
Second &amp; Third" Color="#FFF3B0" X="10" Y="20" Width="260" />
  </ScreenplayMeta>
  <CustomVendorData>Keep &amp; preserve &lt;tag&gt;</CustomVendorData>
</FinalDraft>"##;

        let doc = parse_fdx(fdx).expect("parse fdx with entities");
        let ContentBlock::Paragraph(p) = &doc.blocks[0] else {
            panic!("expected paragraph");
        };
        assert_eq!(p.plain_text(), "Tom & Jerry <1> \"hi\" 'ok' — end");
        assert_eq!(p.notes[0].text, "Check & verify — now");
        assert_eq!(doc.header_and_footer.header_left_text, "Draft & Notes");
        assert_eq!(doc.header_and_footer.footer_text, "A & B");
        assert_eq!(doc.title_page.title, "ROCK & ROLL");
        assert!(doc.smart_type.characters.iter().any(|c| c == "A&R EXEC"));
        assert_eq!(doc.beats.len(), 1);
        assert_eq!(doc.beats[0].body, "First\nSecond & Third");
        assert!(doc
            .preserved_xml_sections
            .iter()
            .any(|s| s.contains("Keep &amp; preserve &lt;tag&gt;")));

        let out = serialize_fdx(&doc).expect("serialize fdx");
        let reparsed = parse_fdx(&out).expect("reparse fdx");
        let ContentBlock::Paragraph(p2) = &reparsed.blocks[0] else {
            panic!("expected paragraph after round-trip");
        };
        assert_eq!(p2.plain_text(), "Tom & Jerry <1> \"hi\" 'ok' — end");
        assert_eq!(p2.notes[0].text, "Check & verify — now");

        let bad_entity = r#"<?xml version="1.0" encoding="UTF-8" ?>
<FinalDraft DocumentType="Script" Template="No" Version="5">
  <Content><Paragraph Type="Action"><Text>A&vendor;B</Text></Paragraph></Content>
</FinalDraft>"#;
        assert!(parse_fdx(bad_entity).is_err());
    }
}
