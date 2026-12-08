//! Pure-Rust `.docx` (Word OpenXML ZIP) and `.rtf` (Rich Text Format) screenplay importers.
//! Zero external dependencies beyond `flate2` and `quick-xml` already in `screenplay-core`.
//! Preserves inline Bold, Italic, and Underline runs while classifying screenplay elements.

use crate::fdx::resolve_xml_ref;
use crate::model::{ContentBlock, Document, ElementType, Paragraph, TextRun, TextStyle};
use flate2::read::DeflateDecoder;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::io::Read;

/// Maximum uncompressed XML payload allowed when extracting `word/document.xml` (defends against ZIP bombs).
const MAX_DOCX_XML_BYTES: u64 = 32 * 1024 * 1024;
/// Maximum RTF `{ ... }` group nesting depth (defends against deeply nested DoS files).
const MAX_RTF_STACK_DEPTH: usize = 256;

/// Extract a file (e.g. `word/document.xml`) from a standard ZIP archive using only `flate2`.
fn extract_zip_entry(zip_bytes: &[u8], target_name: &str) -> Result<Vec<u8>, String> {
    extract_zip_entry_by(zip_bytes, |name| name.eq_ignore_ascii_case(target_name))
        .map(|(_, data)| data)
        .map_err(|_| format!("Entry '{}' not found inside .docx archive.", target_name))
}

/// Shared pure-Rust ZIP entry extractor with 32 MB ZIP-bomb protection.
/// Returns `(matched_entry_name, uncompressed_bytes)` for the first Central Directory entry
/// satisfying `matcher`.
pub(crate) fn extract_zip_entry_by<F>(
    zip_bytes: &[u8],
    matcher: F,
) -> Result<(String, Vec<u8>), String>
where
    F: Fn(&str) -> bool,
{
    if zip_bytes.len() < 22 {
        return Err("Invalid ZIP archive (file too small).".to_string());
    }
    // Locate End-of-Central-Directory signature `PK\x05\x06`
    let search_start = zip_bytes.len().saturating_sub(65557);
    let mut eocd_pos: Option<usize> = None;
    for i in (search_start..=zip_bytes.len() - 22).rev() {
        if &zip_bytes[i..i + 4] == b"PK\x05\x06" {
            eocd_pos = Some(i);
            break;
        }
    }
    let eocd = eocd_pos.ok_or_else(|| "Invalid ZIP archive (missing EOCD).".to_string())?;
    let total_entries = u16::from_le_bytes([zip_bytes[eocd + 10], zip_bytes[eocd + 11]]) as usize;
    let cd_offset = u32::from_le_bytes([
        zip_bytes[eocd + 16],
        zip_bytes[eocd + 17],
        zip_bytes[eocd + 18],
        zip_bytes[eocd + 19],
    ]) as usize;

    let mut pos = cd_offset;
    for _ in 0..total_entries {
        let Some(hdr_end) = pos.checked_add(46) else {
            break;
        };
        if hdr_end > zip_bytes.len() || &zip_bytes[pos..pos + 4] != b"PK\x01\x02" {
            break;
        }
        let method = u16::from_le_bytes([zip_bytes[pos + 10], zip_bytes[pos + 11]]);
        let comp_size = u32::from_le_bytes([
            zip_bytes[pos + 20],
            zip_bytes[pos + 21],
            zip_bytes[pos + 22],
            zip_bytes[pos + 23],
        ]) as usize;
        let name_len = u16::from_le_bytes([zip_bytes[pos + 28], zip_bytes[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([zip_bytes[pos + 30], zip_bytes[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([zip_bytes[pos + 32], zip_bytes[pos + 33]]) as usize;
        let local_off = u32::from_le_bytes([
            zip_bytes[pos + 42],
            zip_bytes[pos + 43],
            zip_bytes[pos + 44],
            zip_bytes[pos + 45],
        ]) as usize;

        let Some(name_end) = hdr_end.checked_add(name_len) else {
            break;
        };
        if name_end > zip_bytes.len() {
            break;
        }
        let name = String::from_utf8_lossy(&zip_bytes[hdr_end..name_end]).into_owned();
        if matcher(&name) {
            let Some(local_hdr_end) = local_off.checked_add(30) else {
                return Err("Corrupt local file offset in ZIP archive.".to_string());
            };
            if local_hdr_end > zip_bytes.len()
                || &zip_bytes[local_off..local_off + 4] != b"PK\x03\x04"
            {
                return Err("Corrupt local file header in ZIP archive.".to_string());
            }
            let l_name_len =
                u16::from_le_bytes([zip_bytes[local_off + 26], zip_bytes[local_off + 27]]) as usize;
            let l_extra_len =
                u16::from_le_bytes([zip_bytes[local_off + 28], zip_bytes[local_off + 29]]) as usize;
            let Some(data_start) = local_hdr_end
                .checked_add(l_name_len)
                .and_then(|v| v.checked_add(l_extra_len))
            else {
                return Err("Corrupt local entry length in ZIP archive.".to_string());
            };
            let Some(data_end) = data_start.checked_add(comp_size) else {
                return Err("Corrupt compressed size in ZIP archive.".to_string());
            };
            if data_end > zip_bytes.len() {
                return Err("Truncated ZIP entry data.".to_string());
            }
            let compressed = &zip_bytes[data_start..data_end];
            return match method {
                0 => {
                    if compressed.len() as u64 > MAX_DOCX_XML_BYTES {
                        return Err("ZIP entry exceeds maximum allowed size (32 MB).".to_string());
                    }
                    Ok((name, compressed.to_vec()))
                }
                8 => {
                    let dec = DeflateDecoder::new(compressed);
                    let mut limited = dec.take(MAX_DOCX_XML_BYTES + 1);
                    let mut out = Vec::new();
                    limited
                        .read_to_end(&mut out)
                        .map_err(|e| format!("Failed to deflate ZIP entry '{}': {}", name, e))?;
                    if out.len() as u64 > MAX_DOCX_XML_BYTES {
                        return Err(
                            "Decompressed ZIP entry exceeds safety limit (32 MB — possible ZIP bomb)."
                                .to_string(),
                        );
                    }
                    Ok((name, out))
                }
                other => Err(format!("Unsupported ZIP compression method {}.", other)),
            };
        }

        let Some(next_pos) = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
        else {
            break;
        };
        pos = next_pos;
    }

    Err("Matching entry not found inside ZIP archive.".to_string())
}

/// Import a Word `.docx` screenplay file preserving inline Bold, Italic, and Underline runs.
pub fn import_docx(docx_bytes: &[u8]) -> Result<Document, String> {
    let xml_bytes = extract_zip_entry(docx_bytes, "word/document.xml")?;
    let xml = String::from_utf8_lossy(&xml_bytes);
    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(false);

    let mut raw_paragraphs: Vec<Vec<TextRun>> = Vec::new();
    let mut cur_runs: Vec<TextRun> = Vec::new();
    let mut in_p = false;
    let mut in_r = false;
    let mut in_rpr = false;
    let mut in_t = false;
    let mut run_style = TextStyle::default();
    let mut run_text = String::new();
    let mut buf = Vec::new();

    let flush_run = |runs: &mut Vec<TextRun>, txt: &mut String, st: &TextStyle| {
        if txt.is_empty() {
            return;
        }
        if let Some(last) = runs.last_mut() {
            if last.style == *st {
                last.text.push_str(txt);
                txt.clear();
                return;
            }
        }
        runs.push(TextRun {
            text: std::mem::take(txt),
            style: *st,
            font: None,
            size: None,
            color: None,
            revision_id: None,
        });
    };

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match local_name(e.name().as_ref()) {
                "p" => {
                    in_p = true;
                    cur_runs.clear();
                }
                "r" if in_p => {
                    in_r = true;
                    run_style = TextStyle::default();
                    run_text.clear();
                }
                "rPr" if in_r => in_rpr = true,
                "t" if in_r => in_t = true,
                "b" if in_rpr => run_style.bold = attr_not_false(&e),
                "i" if in_rpr => run_style.italic = attr_not_false(&e),
                "u" if in_rpr => run_style.underline = attr_not_none(&e),
                _ => {}
            },
            Ok(Event::Empty(e)) => match local_name(e.name().as_ref()) {
                "b" if in_rpr => run_style.bold = attr_not_false(&e),
                "i" if in_rpr => run_style.italic = attr_not_false(&e),
                "u" if in_rpr => run_style.underline = attr_not_none(&e),
                "tab" if in_r => run_text.push(' '),
                "br" | "cr" if in_r => {
                    flush_run(&mut cur_runs, &mut run_text, &run_style);
                    if !cur_runs.is_empty() {
                        raw_paragraphs.push(std::mem::take(&mut cur_runs));
                    }
                }
                _ => {}
            },
            Ok(Event::Text(t)) if in_t => {
                run_text.push_str(&t.xml10_content());
            }
            Ok(Event::GeneralRef(r)) if in_t => {
                if let Some(resolved) = resolve_xml_ref(&r) {
                    run_text.push_str(&resolved);
                }
            }
            Ok(Event::End(e)) => match local_name(e.name().as_ref()) {
                "t" => in_t = false,
                "rPr" => in_rpr = false,
                "r" => {
                    flush_run(&mut cur_runs, &mut run_text, &run_style);
                    in_r = false;
                }
                "p" => {
                    if !cur_runs.is_empty() {
                        raw_paragraphs.push(std::mem::take(&mut cur_runs));
                    }
                    in_p = false;
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("Failed parsing word/document.xml: {}", e)),
            _ => {}
        }
    }

    Ok(build_screenplay_from_styled_paragraphs(raw_paragraphs))
}

/// Import an `.rtf` (Rich Text Format) screenplay file preserving Bold, Italic, Underline,
/// accented Windows-1252 (`\'XX`) and Unicode (`\uNNNN`) characters.
pub fn import_rtf(rtf_bytes: &[u8]) -> Result<Document, String> {
    let text = String::from_utf8_lossy(rtf_bytes);
    if !text.trim_start().starts_with("{\\rtf") {
        return Err("Not a valid .rtf file (missing {\\rtf header).".to_string());
    }

    #[derive(Clone)]
    struct RtfState {
        style: TextStyle,
        skip: bool,
        uc_skip: usize,
    }

    let mut stack: Vec<RtfState> = vec![RtfState {
        style: TextStyle::default(),
        skip: false,
        uc_skip: 1,
    }];
    let mut raw_paragraphs: Vec<Vec<TextRun>> = Vec::new();
    let mut cur_runs: Vec<TextRun> = Vec::new();
    let mut cur_buf = String::new();

    let flush_run = |runs: &mut Vec<TextRun>, buf: &mut String, st: &TextStyle| {
        if buf.is_empty() {
            return;
        }
        if let Some(last) = runs.last_mut() {
            if last.style == *st {
                last.text.push_str(buf);
                buf.clear();
                return;
            }
        }
        runs.push(TextRun {
            text: std::mem::take(buf),
            style: *st,
            font: None,
            size: None,
            color: None,
            revision_id: None,
        });
    };

    let bytes = text.as_bytes();
    let mut i = 0usize;
    let mut skip_chars_after_unicode = 0usize;

    while i < bytes.len() {
        let cur = stack.last().cloned().unwrap_or(RtfState {
            style: TextStyle::default(),
            skip: false,
            uc_skip: 1,
        });
        let b = bytes[i];
        match b {
            b'{' => {
                flush_run(&mut cur_runs, &mut cur_buf, &cur.style);
                if stack.len() < MAX_RTF_STACK_DEPTH {
                    stack.push(cur);
                }
                i += 1;
            }
            b'}' => {
                flush_run(&mut cur_runs, &mut cur_buf, &cur.style);
                if stack.len() > 1 {
                    stack.pop();
                }
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                let next = bytes[i];
                if next == b'\'' && i + 2 < bytes.len() {
                    // Hex Windows-1252 escape `\'e8` -> 'è' (use raw bytes to avoid UTF-8 char-boundary panics!)
                    let hex_bytes = &bytes[i + 1..i + 3];
                    if hex_bytes[0].is_ascii_hexdigit() && hex_bytes[1].is_ascii_hexdigit() {
                        i += 3;
                        if skip_chars_after_unicode > 0 {
                            skip_chars_after_unicode -= 1;
                            continue;
                        }
                        if !cur.skip {
                            if let Ok(hex) = std::str::from_utf8(hex_bytes) {
                                if let Ok(code) = u8::from_str_radix(hex, 16) {
                                    cur_buf.push(win1252_to_char(code));
                                }
                            }
                        }
                        continue;
                    }
                    // Malformed `\'` escape with non-hex/UTF-8 bytes: advance past `'` safely
                    i += 1;
                    continue;
                }
                if next == b'*' {
                    if let Some(top) = stack.last_mut() {
                        top.skip = true;
                    }
                    i += 1;
                    continue;
                }
                if next == b'\\' || next == b'{' || next == b'}' {
                    if !cur.skip && skip_chars_after_unicode == 0 {
                        cur_buf.push(next as char);
                    } else {
                        skip_chars_after_unicode = skip_chars_after_unicode.saturating_sub(1);
                    }
                    i += 1;
                    continue;
                }
                if next == b'~' {
                    if !cur.skip {
                        cur_buf.push(' ');
                    }
                    i += 1;
                    continue;
                }
                if next == b'\n' || next == b'\r' {
                    flush_run(&mut cur_runs, &mut cur_buf, &cur.style);
                    if !cur_runs.is_empty() {
                        raw_paragraphs.push(std::mem::take(&mut cur_runs));
                    }
                    i += 1;
                    continue;
                }

                // Control word: ASCII letters + optional signed integer parameter
                let w_start = i;
                while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let word = &text[w_start..i];
                let p_start = i;
                if i < bytes.len() && (bytes[i] == b'-' || bytes[i].is_ascii_digit()) {
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                let param: Option<i32> = if i > p_start {
                    text[p_start..i].parse::<i32>().ok()
                } else {
                    None
                };
                if i < bytes.len() && bytes[i] == b' ' {
                    i += 1; // Optional delimiter space
                }

                match word {
                    "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "header"
                    | "footer" | "listtable" | "listoverridetable" => {
                        if let Some(top) = stack.last_mut() {
                            top.skip = true;
                        }
                    }
                    "uc" => {
                        if let Some(top) = stack.last_mut() {
                            top.uc_skip = param.unwrap_or(1).max(0) as usize;
                        }
                    }
                    "u" => {
                        if !cur.skip {
                            if let Some(mut code) = param {
                                if code < 0 {
                                    code += 65536;
                                }
                                if let Some(ch) = char::from_u32(code as u32) {
                                    cur_buf.push(ch);
                                }
                            }
                            skip_chars_after_unicode = cur.uc_skip;
                        }
                    }
                    "b" => {
                        flush_run(&mut cur_runs, &mut cur_buf, &cur.style);
                        if let Some(top) = stack.last_mut() {
                            top.style.bold = param != Some(0);
                        }
                    }
                    "i" => {
                        flush_run(&mut cur_runs, &mut cur_buf, &cur.style);
                        if let Some(top) = stack.last_mut() {
                            top.style.italic = param != Some(0);
                        }
                    }
                    "ul" => {
                        flush_run(&mut cur_runs, &mut cur_buf, &cur.style);
                        if let Some(top) = stack.last_mut() {
                            top.style.underline = param != Some(0);
                        }
                    }
                    "ulnone" => {
                        flush_run(&mut cur_runs, &mut cur_buf, &cur.style);
                        if let Some(top) = stack.last_mut() {
                            top.style.underline = false;
                        }
                    }
                    "plain" => {
                        flush_run(&mut cur_runs, &mut cur_buf, &cur.style);
                        if let Some(top) = stack.last_mut() {
                            top.style = TextStyle::default();
                        }
                    }
                    "par" | "line" => {
                        if !cur.skip {
                            flush_run(&mut cur_runs, &mut cur_buf, &cur.style);
                            if !cur_runs.is_empty() {
                                raw_paragraphs.push(std::mem::take(&mut cur_runs));
                            }
                        }
                    }
                    "tab" => {
                        if !cur.skip {
                            cur_buf.push(' ');
                        }
                    }
                    "emdash" => {
                        if !cur.skip {
                            cur_buf.push('\u{2014}');
                        }
                    }
                    "endash" => {
                        if !cur.skip {
                            cur_buf.push('\u{2013}');
                        }
                    }
                    "lquote" => {
                        if !cur.skip {
                            cur_buf.push('\u{2018}');
                        }
                    }
                    "rquote" => {
                        if !cur.skip {
                            cur_buf.push('\u{2019}');
                        }
                    }
                    "ldblquote" => {
                        if !cur.skip {
                            cur_buf.push('\u{201C}');
                        }
                    }
                    "rdblquote" if !cur.skip => {
                        cur_buf.push('\u{201D}');
                    }
                    _ => {}
                }
            }
            b'\r' | b'\n' => {
                i += 1;
            }
            _ => {
                // Consume UTF-8 character
                let ch = text[i..].chars().next().unwrap_or(' ');
                i += ch.len_utf8();
                if skip_chars_after_unicode > 0 {
                    skip_chars_after_unicode -= 1;
                    continue;
                }
                if !cur.skip {
                    cur_buf.push(ch);
                }
            }
        }
    }

    if let Some(top) = stack.last() {
        flush_run(&mut cur_runs, &mut cur_buf, &top.style);
    }
    if !cur_runs.is_empty() {
        raw_paragraphs.push(cur_runs);
    }

    Ok(build_screenplay_from_styled_paragraphs(raw_paragraphs))
}

fn build_screenplay_from_styled_paragraphs(raw_paragraphs: Vec<Vec<TextRun>>) -> Document {
    let mut doc = Document::new_us_letter_screenplay();
    doc.blocks.clear();

    let mut prev_el = ElementType::Action;

    for runs in raw_paragraphs {
        let plain: String = runs.iter().map(|r| r.text.as_str()).collect();
        let trimmed = plain.trim();
        if trimmed.is_empty() {
            continue;
        }
        let upper = trimmed.to_uppercase();
        let el = classify_imported_line(trimmed, &upper, &prev_el);
        let mut para = Paragraph::new(el.clone(), "");
        para.runs = trim_runs(runs);
        if para.runs.is_empty() {
            para.runs.push(TextRun::plain(trimmed));
        }
        doc.blocks.push(ContentBlock::Paragraph(para));
        prev_el = el;
    }

    if doc.blocks.is_empty() {
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. LOCATION - DAY",
        )));
    }
    doc.refresh_smart_type();
    doc
}

fn classify_imported_line(trimmed: &str, upper: &str, prev: &ElementType) -> ElementType {
    if upper.starts_with("INT. ")
        || upper.starts_with("EXT. ")
        || upper.starts_with("INT./EXT. ")
        || upper.starts_with("EXT./INT. ")
        || upper.starts_with("I/E. ")
        || upper.starts_with("EST. ")
        || upper.starts_with("INT/EXT ")
    {
        return ElementType::SceneHeading;
    }
    if (upper.ends_with("TO:")
        || upper == "FADE IN:"
        || upper == "FADE OUT."
        || upper == "DISSOLVE:"
        || upper == "INTERCUT:")
        && trimmed.len() <= 34
    {
        return ElementType::Transition;
    }
    if trimmed.starts_with('(')
        && trimmed.ends_with(')')
        && matches!(
            prev,
            ElementType::Character | ElementType::Dialogue | ElementType::Parenthetical
        )
    {
        return ElementType::Parenthetical;
    }
    if trimmed == upper
        && trimmed.len() >= 2
        && trimmed.len() <= 38
        && trimmed.chars().any(|c| c.is_alphabetic())
        && !trimmed.ends_with('.')
        && !trimmed.ends_with('!')
        && !trimmed.ends_with('?')
        && *prev != ElementType::Character
    {
        return ElementType::Character;
    }
    if matches!(prev, ElementType::Character | ElementType::Parenthetical) {
        return ElementType::Dialogue;
    }
    ElementType::Action
}

fn trim_runs(mut runs: Vec<TextRun>) -> Vec<TextRun> {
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
    runs
}

fn local_name(raw: &str) -> &str {
    match raw.rfind(':') {
        Some(idx) => &raw[idx + 1..],
        None => raw,
    }
}

fn attr_not_false(e: &quick_xml::events::BytesStart<'_>) -> bool {
    for a in e.attributes().flatten() {
        if local_name(a.key.as_ref()) == "val" {
            let v = a.value.to_lowercase();
            return v != "0" && v != "false";
        }
    }
    true
}

fn attr_not_none(e: &quick_xml::events::BytesStart<'_>) -> bool {
    for a in e.attributes().flatten() {
        if local_name(a.key.as_ref()) == "val" {
            let v = a.value.to_lowercase();
            return v != "none" && v != "0" && v != "false";
        }
    }
    true
}

fn win1252_to_char(b: u8) -> char {
    match b {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        other => other as char,
    }
}
