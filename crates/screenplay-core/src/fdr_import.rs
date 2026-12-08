//! Pure-Rust legacy Final Draft (`.fdr` / `.fdt`, versions 5–7) screenplay importer.
//!
//! Legacy `.fdr` files use an undocumented proprietary binary format (`FD5!`, `FD6!`, `FD7!`)
//! storing the script body either directly as a `\r`-delimited text buffer (Win1252 / MacRoman
//! or UTF-16LE) or inside zlib-compressed streams alongside binary paragraph-style and SmartType
//! tables. This importer safely extracts the primary screenplay text stream(s), filters out
//! binary metadata/SmartType/font tables, and reconstructs a structured `Document` ready for
//! editing and lossless `.fdx` or `.pdf` export.

use crate::fdx::parse_fdx;
use crate::model::{ContentBlock, Document, ElementType, Paragraph, TextRun};
use flate2::read::ZlibDecoder;
use std::io::Read;

/// Maximum total decompressed bytes extracted from embedded zlib streams (defends against bombs).
const MAX_FDR_DECOMPRESSED_TOTAL: usize = 32 * 1024 * 1024;
/// Maximum single zlib stream output.
const MAX_FDR_SINGLE_STREAM: u64 = 16 * 1024 * 1024;

/// Import a legacy Final Draft `.fdr` (or `.fdt`) binary file into a structured `Document`.
pub fn import_fdr(bytes: &[u8]) -> Result<Document, String> {
    if bytes.is_empty() {
        return Err("Empty .fdr file.".to_string());
    }

    // 1. Some renamed/converted `.fdr`/`.fdt` files are already Final Draft XML (`<FinalDraft`).
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]);
    if head.contains("<FinalDraft") || head.trim_start().starts_with("<?xml") {
        let xml = String::from_utf8_lossy(bytes);
        return parse_fdx(&xml).map_err(|e| format!("Failed to parse XML .fdr: {}", e));
    }

    // 2. Gather candidate byte buffers: raw file + any valid embedded zlib streams.
    let is_mac_encoding = detect_mac_fdr_header(bytes);
    let mut buffers: Vec<Vec<u8>> = Vec::new();
    let inflated = extract_embedded_zlib_streams(bytes);
    for buf in inflated {
        // An inflated stream itself might contain Final Draft XML!
        let probe = String::from_utf8_lossy(&buf[..buf.len().min(512)]);
        if probe.contains("<FinalDraft") {
            let xml = String::from_utf8_lossy(&buf);
            if let Ok(doc) = parse_fdx(&xml) {
                return Ok(doc);
            }
        }
        buffers.push(buf);
    }
    buffers.push(bytes.to_vec());

    // 3. Extract scored candidate screenplay text runs (both single-byte and UTF-16LE).
    let mut candidates: Vec<(i64, Vec<String>)> = Vec::new();
    for buf in &buffers {
        for run in extract_single_byte_runs(buf, is_mac_encoding) {
            if let Some(scored) = score_candidate_run(&run) {
                candidates.push(scored);
            }
        }
        for run in extract_utf16le_runs(buf) {
            if let Some(scored) = score_candidate_run(&run) {
                candidates.push(scored);
            }
        }
    }

    if candidates.is_empty() {
        return Err(
            "Could not extract readable screenplay text from this .fdr file (it may be corrupt, encrypted, or an unsupported legacy variant)."
                .to_string(),
        );
    }

    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));

    // Take the highest-scoring screenplay stream. If the script was split across multiple zlib
    // streams of comparable script-like density, keep only the best contiguous stream (avoiding
    // duplicating raw vs inflated buffers or mixing in SmartType tables).
    let best_lines = candidates
        .into_iter()
        .next()
        .map(|(_, l)| l)
        .unwrap_or_default();

    let mut doc = build_screenplay_from_lines(&best_lines);
    if doc.blocks.is_empty() {
        return Err("No screenplay paragraphs found inside .fdr file.".to_string());
    }
    doc.refresh_smart_type();
    Ok(doc)
}

fn detect_mac_fdr_header(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    let s = String::from_utf8_lossy(head);
    s.contains("Macintosh") || s.contains("MacOS") || s.contains("Courier Final Draft Mac")
}

/// Scan a binary buffer for valid RFC-1950 zlib streams (`CMF/FLG` checksum passes) and inflate safely.
fn extract_embedded_zlib_streams(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut total_bytes = 0usize;
    let mut total_work_bytes = 0usize;
    let mut inflate_attempts = 0usize;
    let mut i = 0usize;
    let len = bytes.len();

    while i + 6 < len
        && total_bytes < MAX_FDR_DECOMPRESSED_TOTAL
        && total_work_bytes < MAX_FDR_DECOMPRESSED_TOTAL
        && inflate_attempts < 256
        && out.len() < 64
    {
        let cmf = bytes[i];
        let flg = bytes[i + 1];
        // Standard deflate zlib headers: 0x78 followed by 0x01, 0x5E, 0x9C, or 0xDA
        if cmf == 0x78
            && matches!(flg, 0x01 | 0x5E | 0x9C | 0xDA)
            && ((cmf as u16) * 256 + (flg as u16)).is_multiple_of(31)
        {
            inflate_attempts += 1;
            let remaining_cap = (MAX_FDR_DECOMPRESSED_TOTAL - total_work_bytes)
                .min(MAX_FDR_SINGLE_STREAM as usize) as u64;
            let mut dec = ZlibDecoder::new(&bytes[i..]).take(remaining_cap + 1);
            let mut buf = Vec::new();
            let ok = dec.read_to_end(&mut buf).is_ok();
            let consumed = dec.into_inner().total_in() as usize;
            total_work_bytes = total_work_bytes.saturating_add(buf.len());
            if ok && buf.len() >= 32 && (buf.len() as u64) <= remaining_cap {
                total_bytes = total_bytes.saturating_add(buf.len());
                out.push(buf);
                i += consumed.max(2);
                continue;
            }
            if (buf.len() as u64) > remaining_cap {
                i += consumed.max(2);
                continue;
            }
        }
        i += 1;
    }

    out
}

/// Extract contiguous printable single-byte (Win1252 or MacRoman) text segments with `\r`/`\n` breaks.
fn extract_single_byte_runs(bytes: &[u8], mac_roman: bool) -> Vec<String> {
    let mut runs = Vec::new();
    let mut cur = String::new();

    for &b in bytes {
        if b == b'\r' || b == b'\n' || b == b'\t' || (0x20..=0x7E).contains(&b) {
            cur.push(b as char);
        } else if b >= 0x80 {
            if let Some(ch) = decode_legacy_byte(b, mac_roman) {
                cur.push(ch);
            } else {
                flush_run(&mut cur, &mut runs);
            }
        } else {
            flush_run(&mut cur, &mut runs);
        }
    }
    flush_run(&mut cur, &mut runs);
    runs
}

/// Extract contiguous printable UTF-16LE text segments (used in Final Draft 7 Windows Unicode files).
fn extract_utf16le_runs(bytes: &[u8]) -> Vec<String> {
    let mut runs = Vec::new();
    for offset in [0usize, 1usize] {
        let mut cur = String::new();
        let mut i = offset;
        while i + 1 < bytes.len() {
            let u = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
            i += 2;
            if u == 0x000D || u == 0x000A || u == 0x0009 || (0x0020..=0x007E).contains(&u) {
                cur.push(char::from_u32(u as u32).unwrap_or(' '));
            } else if matches!(
                u,
                0x00A0..=0x024F | 0x2013..=0x2026 | 0x20AC
            ) {
                if let Some(ch) = char::from_u32(u as u32) {
                    cur.push(ch);
                }
            } else {
                flush_run(&mut cur, &mut runs);
            }
        }
        flush_run(&mut cur, &mut runs);
    }
    runs
}

fn flush_run(cur: &mut String, runs: &mut Vec<String>) {
    if cur.len() >= 24 {
        runs.push(std::mem::take(cur));
    } else {
        cur.clear();
    }
}

fn decode_legacy_byte(b: u8, mac_roman: bool) -> Option<char> {
    if mac_roman {
        return Some(match b {
            0x80 => 'Ä',
            0x81 => 'Å',
            0x82 => 'Ç',
            0x83 => 'É',
            0x84 => 'Ñ',
            0x85 => 'Ö',
            0x86 => 'Ü',
            0x87 => 'á',
            0x88 => 'à',
            0x89 => 'â',
            0x8A => 'ä',
            0x8B => 'ã',
            0x8C => 'å',
            0x8D => 'ç',
            0x8E => 'é',
            0x8F => 'è',
            0x90 => 'ê',
            0x91 => 'ë',
            0x92 => 'í',
            0x93 => 'ì',
            0x94 => 'î',
            0x95 => 'ï',
            0x96 => 'ñ',
            0x97 => 'ó',
            0x98 => 'ò',
            0x99 => 'ô',
            0x9A => 'ö',
            0x9B => 'õ',
            0x9C => 'ú',
            0x9D => 'ù',
            0x9E => 'û',
            0x9F => 'ü',
            0xC9 => '…',
            0xCA => ' ',
            0xD0 => '–',
            0xD1 => '—',
            0xD2 => '“',
            0xD3 => '”',
            0xD4 => '‘',
            0xD5 => '’',
            0xDB => '€',
            _ => return None,
        });
    }
    // Windows-1252 (valid printable codepoints only — reject undefined control slots 0x81/0x8D/0x8F/0x90/0x9D)
    match b {
        0x80 => Some('€'),
        0x82 => Some('‚'),
        0x83 => Some('ƒ'),
        0x84 => Some('„'),
        0x85 => Some('…'),
        0x86 => Some('†'),
        0x87 => Some('‡'),
        0x88 => Some('ˆ'),
        0x89 => Some('‰'),
        0x8A => Some('Š'),
        0x8B => Some('‹'),
        0x8C => Some('Œ'),
        0x8E => Some('Ž'),
        0x91 => Some('‘'),
        0x92 => Some('’'),
        0x93 => Some('“'),
        0x94 => Some('”'),
        0x95 => Some('•'),
        0x96 => Some('–'),
        0x97 => Some('—'),
        0x98 => Some('˜'),
        0x99 => Some('™'),
        0x9A => Some('š'),
        0x9B => Some('›'),
        0x9C => Some('œ'),
        0x9E => Some('ž'),
        0x9F => Some('Ÿ'),
        0xA0 => Some(' '),
        0xA1..=0xFF => Some(b as char),
        _ => None,
    }
}

/// Score a candidate text run for likelihood of being the main screenplay body rather than
/// binary metadata, font tables, or SmartType dictionaries.
fn score_candidate_run(raw: &str) -> Option<(i64, Vec<String>)> {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<String> = normalized
        .split('\n')
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !is_fdr_metadata_noise(l))
        .collect();

    if lines.is_empty() {
        return None;
    }

    let total_chars: usize = lines.iter().map(|l| l.chars().count()).sum();
    if total_chars < 20 {
        return None;
    }

    let alpha_chars: usize = lines
        .iter()
        .flat_map(|l| l.chars())
        .filter(|c| c.is_alphabetic() || *c == ' ')
        .count();
    if (alpha_chars as f64) / (total_chars as f64) < 0.60 {
        return None;
    }

    let mut score = total_chars as i64;
    score += (lines.len() as i64) * 12;

    let mut slug_hits = 0i64;
    let mut sentence_hits = 0i64;
    for l in &lines {
        let u = l.to_ascii_uppercase();
        if is_scene_heading_prefix(&u) {
            slug_hits += 1;
            score += 250;
        }
        if u == "FADE IN:" || u == "FADE OUT." || u.ends_with("TO:") {
            score += 120;
        }
        if l.contains(' ') && (l.ends_with('.') || l.ends_with('?') || l.ends_with('!')) {
            sentence_hits += 1;
            score += 25;
        }
    }

    // Strongly reject pure SmartType/element-name dumps that have many short lines but no prose
    if lines.len() >= 6 && slug_hits == 0 && sentence_hits == 0 && total_chars < 200 {
        return None;
    }

    Some((score, lines))
}

fn is_fdr_metadata_noise(line: &str) -> bool {
    let low = line.to_ascii_lowercase();
    if low == "courier final draft"
        || low == "courier new"
        || low == "courier prime"
        || low == "times new roman"
        || low == "arial"
        || low == "helvetica"
        || low.starts_with("fd5!")
        || low.starts_with("fd6!")
        || low.starts_with("fd7!")
        || low == "scene heading"
        || low == "parenthetical"
        || low == "dual dialogue"
        || low == "cast list"
        || low == "new act"
        || low == "end of act"
    {
        return true;
    }
    // Reject short non-sentence binary artifacts with weird symbol density
    let weird = line
        .chars()
        .filter(|c| matches!(c, '^' | '~' | '`' | '|' | '\\' | '{' | '}' | '@'))
        .count();
    weird >= 2 && weird * 4 > line.chars().count()
}

fn is_scene_heading_prefix(upper: &str) -> bool {
    upper.starts_with("INT. ")
        || upper.starts_with("EXT. ")
        || upper.starts_with("INT./EXT. ")
        || upper.starts_with("EXT./INT. ")
        || upper.starts_with("I/E. ")
        || upper.starts_with("EST. ")
        || upper.starts_with("INT/EXT ")
}

fn build_screenplay_from_lines(lines: &[String]) -> Document {
    let mut doc = Document::new_us_letter_screenplay();
    doc.blocks.clear();

    let mut prev_el = ElementType::Action;
    for raw in lines {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let upper = trimmed.to_uppercase();

        // Strip legacy synthetic page-break chrome so Screenplay repaginates cleanly
        if upper == "(MORE)" || upper == "(CONTINUED)" || upper.starts_with("CONTINUED:") {
            continue;
        }

        let el = classify_fdr_line(trimmed, &upper, &prev_el);
        let mut p = Paragraph::new(el.clone(), "");
        p.runs = vec![TextRun::plain(trimmed)];
        doc.blocks.push(ContentBlock::Paragraph(p));
        prev_el = el;
    }

    doc
}

fn classify_fdr_line(trimmed: &str, upper: &str, prev: &ElementType) -> ElementType {
    if is_scene_heading_prefix(upper) {
        return ElementType::SceneHeading;
    }
    if (upper.ends_with("TO:")
        || upper == "FADE IN:"
        || upper == "FADE IN -"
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
        && !trimmed.ends_with(':')
        && *prev != ElementType::Character
    {
        return ElementType::Character;
    }
    if matches!(prev, ElementType::Character | ElementType::Parenthetical) {
        return ElementType::Dialogue;
    }
    ElementType::Action
}
