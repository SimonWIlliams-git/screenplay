//! Universal pure-Rust PDF 1.0–2.0 text & geometry extractor for screenplay import.
//! Supports:
//! - Indirect object table + PDF 1.5+ compressed Object Streams (`/Type /ObjStm`)
//! - FlateDecode (zlib & raw deflate), ASCIIHexDecode, ASCII85Decode streams
//! - Full `/Root -> /Pages -> /Kids` page tree walking with inherited `/MediaBox` & `/Resources`
//! - Single & array `/Contents` streams + Form `/XObject` (`/Do`) recursion
//! - Per-font `/ToUnicode` CMaps (both `beginbfchar`, range `beginbfrange`, AND array `beginbfrange`),
//!   codespace byte-width detection (1-byte & 2-byte CIDs), `/Encoding /Differences` glyph maps,
//!   and WinAnsi / MacRoman fallback
//! - Complete PDF graphics & text state machine (`q`/`Q`/`cm`, `BT`/`ET`, `Tf`, `Tm`, `Td`, `TD`,
//!   `TL`, `T*`, `Tz`, `Tj`, `TJ` kerning spaces, `'`, `"`) so multi-line `BT..ET` blocks work reliably.

use crate::calibration::PdfStyledFragment;
use crate::pdf_crypto::{parse_trailer_id0, PdfDecryptor};
use flate2::read::{DeflateDecoder, ZlibDecoder};
use std::collections::HashMap;
use std::io::Read;
use std::sync::Arc;

/// Defensive parser limits against maliciously crafted PDFs (zlib bombs, deep recursion, OOM).
const MAX_PDF_STREAM_BYTES: u64 = 32 * 1024 * 1024;
const MAX_PDF_TOTAL_DECOMPRESSED_BYTES: usize = 64 * 1024 * 1024;
const MAX_PDF_PAGE_STREAM_BYTES: usize = 16 * 1024 * 1024;
const MAX_PDF_PAGE_TREE_DEPTH: usize = 64;
const MAX_PDF_TOTAL_PAGES: usize = 5000;
const MAX_PDF_CTM_STACK: usize = 256;
const MAX_PDF_XOBJECT_CALLS: usize = 1024;
const MAX_PDF_TOTAL_FRAGMENTS: usize = 500_000;
const MAX_PDF_CMAP_ENTRIES: usize = 65_536;

#[derive(Debug, Default)]
struct PdfParseBudget {
    total_decompressed_bytes: usize,
    xobject_calls: usize,
    total_fragments: usize,
}

#[derive(Debug, Clone)]
pub struct ExtractedPdfPage {
    pub width_pt: f64,
    pub height_pt: f64,
    pub fragments: Vec<PdfStyledFragment>,
}

#[derive(Debug, Clone)]
struct PdfObject {
    gen_num: u16,
    dict_bytes: Vec<u8>,
    dict_text: String,
    raw_stream: Option<Vec<u8>>,
    explicit_length: bool,
}

#[derive(Debug, Clone, Default)]
struct PdfFontInfo {
    bold: bool,
    italic: bool,
    to_unicode: HashMap<u32, String>,
    code_lengths: Vec<usize>,
    is_two_byte: bool,
    differences: HashMap<u8, char>,
    is_mac_roman: bool,
}

impl PdfFontInfo {
    fn decode_bytes(&self, raw: &[u8]) -> String {
        let mut out = String::new();
        if !self.to_unicode.is_empty() {
            let mut i = 0usize;
            while i < raw.len() {
                // Try 2-byte code first if this font uses 2-byte codespace or Identity-H
                if self.is_two_byte && i + 1 < raw.len() {
                    let code2 = ((raw[i] as u32) << 8) | (raw[i + 1] as u32);
                    if let Some(s) = self.to_unicode.get(&code2) {
                        out.push_str(s);
                        i += 2;
                        continue;
                    }
                    // If codespace allows 1-byte too, check 1-byte
                    if self.code_lengths.contains(&1) {
                        if let Some(s) = self.to_unicode.get(&(raw[i] as u32)) {
                            out.push_str(s);
                            i += 1;
                            continue;
                        }
                    }
                    // Skip unmapped 2-byte glyph gracefully
                    if code2 == 0x0020 || code2 == 0x0003 {
                        out.push(' ');
                    }
                    i += 2;
                    continue;
                }

                // 1-byte lookup
                let b = raw[i];
                if let Some(s) = self.to_unicode.get(&(b as u32)) {
                    out.push_str(s);
                } else if let Some(&ch) = self.differences.get(&b) {
                    out.push(ch);
                } else if let Some(ch) = decode_single_byte(b, self.is_mac_roman) {
                    out.push(ch);
                }
                i += 1;
            }
            return sanitize_extracted_text(&out);
        }

        // No ToUnicode stream: use /Differences + WinAnsi/MacRoman (or UTF-16BE if 2-byte CID)
        if self.is_two_byte && raw.len() >= 2 && raw.len().is_multiple_of(2) {
            let mut units = Vec::with_capacity(raw.len() / 2);
            for pair in raw.as_chunks::<2>().0 {
                let u = u16::from_be_bytes(*pair);
                if u >= 0x20 {
                    units.push(u);
                }
            }
            if !units.is_empty() {
                return sanitize_extracted_text(&String::from_utf16_lossy(&units));
            }
        }

        for &b in raw {
            if let Some(&ch) = self.differences.get(&b) {
                out.push(ch);
            } else if let Some(ch) = decode_single_byte(b, self.is_mac_roman) {
                out.push(ch);
            }
        }
        sanitize_extracted_text(&out)
    }
}

fn sanitize_extracted_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}' => out.push(' '),
            '\u{200B}' | '\u{FEFF}' | '\u{0000}'..='\u{001F}' | '\u{007F}' | '\u{FFFD}' => {}
            _ => out.push(ch),
        }
    }
    out
}

fn decode_single_byte(b: u8, mac_roman: bool) -> Option<char> {
    if (0x20..=0x7E).contains(&b) {
        return Some(b as char);
    }
    if b < 0x20 || b == 0x7F {
        return None;
    }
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
    // Windows-1252 (WinAnsi)
    Some(match b {
        0x80 => '€',
        0x82 => '‚',
        0x83 => 'ƒ',
        0x84 => '„',
        0x85 => '…',
        0x86 => '†',
        0x87 => '‡',
        0x88 => 'ˆ',
        0x89 => '‰',
        0x8A => 'Š',
        0x8B => '‹',
        0x8C => 'Œ',
        0x8E => 'Ž',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x95 => '•',
        0x96 => '–',
        0x97 => '—',
        0x98 => '˜',
        0x99 => '™',
        0x9A => 'š',
        0x9B => '›',
        0x9C => 'œ',
        0x9E => 'ž',
        0x9F => 'Ÿ',
        0xA0 => ' ',
        0xA1..=0xFF => b as char,
        _ => return None,
    })
}

/// Extract all pages with styled, positioned text fragments from any standard PDF.
pub fn extract_universal_pdf_pages(pdf_bytes: &[u8]) -> Vec<ExtractedPdfPage> {
    extract_universal_pdf_pages_checked(pdf_bytes).unwrap_or_default()
}

/// Extract all pages with styled, positioned text fragments from any standard PDF,
/// returning a descriptive error when the PDF is password-protected or uses unsupported encryption.
pub fn extract_universal_pdf_pages_checked(
    pdf_bytes: &[u8],
) -> Result<Vec<ExtractedPdfPage>, String> {
    let mut objects = index_indirect_objects(pdf_bytes);
    resolve_indirect_stream_lengths(&mut objects);
    decrypt_encrypted_streams(pdf_bytes, &mut objects)?;
    expand_object_streams(&mut objects);

    // Pre-cache parsed font objects behind Arc so multi-page PDFs never deep-clone ToUnicode maps
    let mut font_cache: HashMap<usize, Arc<PdfFontInfo>> = HashMap::new();

    // Collect ordered page object IDs from /Root -> /Pages tree
    let mut page_ids: Vec<(usize, [f64; 4], String)> = Vec::new(); // (page_obj_id, mediabox, inherited_res)
    if let Some(root_id) = find_root_catalog_id(pdf_bytes, &objects) {
        if let Some(root_obj) = objects.get(&root_id) {
            if let Some(pages_id) = parse_ref_value(&root_obj.dict_text, "/Pages") {
                let mut visited = std::collections::HashSet::new();
                collect_pages_tree(
                    &objects,
                    pages_id,
                    [0.0, 0.0, 612.0, 792.0],
                    String::new(),
                    &mut visited,
                    &mut page_ids,
                    0,
                );
            }
        }
    }

    // Fallback: if /Root or /Pages tree wasn't resolved, collect all /Type /Page objects in ID order
    if page_ids.is_empty() {
        let mut ids: Vec<usize> = objects
            .iter()
            .filter(|(_, o)| is_page_dict(&o.dict_text))
            .map(|(&id, _)| id)
            .collect();
        ids.sort_unstable();
        ids.truncate(MAX_PDF_TOTAL_PAGES);
        for id in ids {
            let mb = objects
                .get(&id)
                .and_then(|o| parse_mediabox(&o.dict_text))
                .unwrap_or([0.0, 0.0, 612.0, 792.0]);
            page_ids.push((id, mb, String::new()));
        }
    }

    let mut budget = PdfParseBudget::default();
    let mut pages_out: Vec<ExtractedPdfPage> = Vec::new();
    for (page_id, media_box, inherited_res) in page_ids {
        if budget.total_decompressed_bytes >= MAX_PDF_TOTAL_DECOMPRESSED_BYTES
            || budget.total_fragments >= MAX_PDF_TOTAL_FRAGMENTS
        {
            break;
        }
        let Some(page_obj) = objects.get(&page_id) else {
            continue;
        };
        let mb = parse_mediabox(&page_obj.dict_text).unwrap_or(media_box);
        let page_w = (mb[2] - mb[0]).abs().max(200.0);
        let page_h = (mb[3] - mb[1]).abs().max(200.0);

        // Merge inherited + page-level /Resources cleanly (so page-level fonts override inherited ones)
        let page_res_text = resolve_resources_text(&objects, &page_obj.dict_text);
        let mut page_fonts = build_resource_font_map(&objects, &inherited_res, &mut font_cache);
        for (k, v) in build_resource_font_map(&objects, &page_res_text, &mut font_cache) {
            page_fonts.insert(k, v);
        }
        let mut page_xobjects = parse_name_ref_subdict(&inherited_res, "/XObject");
        for (k, v) in parse_name_ref_subdict(&page_res_text, "/XObject") {
            page_xobjects.insert(k, v);
        }

        // Gather content streams (single ref, inline array, or indirect array of refs!)
        let content_ids = parse_contents_refs(&objects, &page_obj.dict_text);
        let mut combined_stream = Vec::new();
        for cid in content_ids {
            if combined_stream.len() >= MAX_PDF_PAGE_STREAM_BYTES
                || budget.total_decompressed_bytes >= MAX_PDF_TOTAL_DECOMPRESSED_BYTES
            {
                break;
            }
            if let Some(cobj) = objects.get(&cid) {
                if let Some(decoded) = decode_object_stream(cobj) {
                    budget.total_decompressed_bytes = budget
                        .total_decompressed_bytes
                        .saturating_add(decoded.len());
                    if combined_stream.len().saturating_add(decoded.len())
                        > MAX_PDF_PAGE_STREAM_BYTES
                    {
                        break;
                    }
                    if !combined_stream.is_empty() {
                        combined_stream.push(b'\n');
                    }
                    combined_stream.extend_from_slice(&decoded);
                }
            }
        }
        if combined_stream.is_empty() {
            continue;
        }

        let mut frags = Vec::new();
        let mut state = TextGraphicsState::new(mb);
        interpret_content_stream(
            &combined_stream,
            &objects,
            &page_fonts,
            &page_xobjects,
            &mut font_cache,
            &mut state,
            &mut frags,
            &mut budget,
            0,
        );
        budget.total_fragments = budget.total_fragments.saturating_add(frags.len());

        // Filter obvious running header/footer page numbers & off-page artifacts
        let page_w_in = page_w / 72.0;
        let page_h_in = page_h / 72.0;
        let filtered: Vec<PdfStyledFragment> = frags
            .into_iter()
            .filter(|f| {
                if !f.x_in.is_finite() || !f.y_in.is_finite() {
                    return false;
                }
                let t = f.text.trim();
                if t.is_empty() {
                    return false;
                }
                if f.x_in < 0.35 || f.x_in > page_w_in - 0.35 {
                    return false;
                }
                if f.y_in < 0.35 || f.y_in > page_h_in - 0.25 {
                    return false;
                }
                // Strip top-right page numbers (e.g., "12.", "42A.", "p. 12")
                if f.y_in < 0.90 && f.x_in >= 5.5 && looks_like_page_num(t) {
                    return false;
                }
                // Strip bottom-centered/right page numbers
                if f.y_in > page_h_in - 0.70 && looks_like_page_num(t) {
                    return false;
                }
                true
            })
            .collect();

        if !filtered.is_empty() {
            pages_out.push(ExtractedPdfPage {
                width_pt: page_w,
                height_pt: page_h,
                fragments: filtered,
            });
        }
    }

    Ok(pages_out)
}

fn looks_like_page_num(s: &str) -> bool {
    let t = s.trim().trim_end_matches('.').trim();
    if t.is_empty() || t.len() > 8 {
        return false;
    }
    t.chars().any(|c| c.is_ascii_digit())
        && t.chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase() || c == '-')
}

/// Index all top-level indirect objects `N G obj ... endobj` in `pdf_bytes`.
fn index_indirect_objects(pdf_bytes: &[u8]) -> HashMap<usize, PdfObject> {
    let mut map = HashMap::new();
    let len = pdf_bytes.len();
    let mut pos = 0usize;

    while let Some(rel) = find_bytes(&pdf_bytes[pos..], b" obj") {
        let obj_kw = pos + rel;
        // Verify delimiter after " obj" (whitespace, '<', '[', '/', '(')
        let after_kw = obj_kw + 4;
        if after_kw < len {
            let nb = pdf_bytes[after_kw];
            if !nb.is_ascii_whitespace() && !matches!(nb, b'<' | b'[' | b'/' | b'(') {
                pos = after_kw;
                continue;
            }
        }
        // Parse `<obj_num> <gen_num>` immediately preceding ` obj`
        let lookback_start = obj_kw.saturating_sub(32);
        let head = String::from_utf8_lossy(&pdf_bytes[lookback_start..obj_kw]);
        let mut rev = head.split_whitespace().rev();
        let gen_num_opt = rev.next().and_then(|g| g.parse::<u16>().ok());
        let obj_num = rev.next().and_then(|n| n.parse::<usize>().ok());
        let (Some(id), Some(gen_num)) = (obj_num, gen_num_opt) else {
            pos = after_kw;
            continue;
        };

        // Locate body end: check for `stream` before `endobj`
        let body_start = after_kw;
        let Some(endobj_rel) = find_bytes(&pdf_bytes[body_start..], b"endobj") else {
            break;
        };
        let mut endobj_pos = body_start + endobj_rel;

        // Check if there is a `stream` keyword inside this object's dictionary
        let probe_end = endobj_pos.min(body_start + 4096);
        let stream_pos_opt = find_stream_keyword(&pdf_bytes[body_start..probe_end]);

        if let Some(s_rel) = stream_pos_opt {
            let s_abs = body_start + s_rel;
            let dict_bytes = pdf_bytes[body_start..s_abs].to_vec();
            let dict_text = String::from_utf8_lossy(&dict_bytes).into_owned();
            let mut data_start = s_abs + 6;
            if pdf_bytes.get(data_start) == Some(&b'\r')
                && pdf_bytes.get(data_start + 1) == Some(&b'\n')
            {
                data_start += 2;
            } else if pdf_bytes.get(data_start) == Some(&b'\n')
                || pdf_bytes.get(data_start) == Some(&b'\r')
            {
                data_start += 1;
            }

            let explicit_len = parse_direct_int(&dict_text, "/Length");
            let mut used_explicit_len = false;
            let (raw_stream, after_stream) = if let Some(s_end) = explicit_len
                .and_then(|slen| data_start.checked_add(slen))
                .filter(|&e| e <= len)
            {
                used_explicit_len = true;
                let probe = s_end.saturating_add(64).min(len);
                let es_end = find_bytes(&pdf_bytes[s_end..probe], b"endstream")
                    .map(|p| s_end.saturating_add(p).saturating_add(9))
                    .unwrap_or(s_end);
                (pdf_bytes[data_start..s_end].to_vec(), es_end)
            } else if let Some(es_rel) = find_bytes(&pdf_bytes[data_start..], b"endstream") {
                let s_end = data_start + es_rel;
                (
                    pdf_bytes[data_start..s_end].to_vec(),
                    s_end.saturating_add(9).min(len),
                )
            } else {
                (Vec::new(), endobj_pos)
            };

            let end_probe = after_stream.saturating_add(128).min(len);
            if let Some(real_end_rel) = find_bytes(&pdf_bytes[after_stream..end_probe], b"endobj") {
                endobj_pos = after_stream.saturating_add(real_end_rel);
            } else {
                endobj_pos = after_stream;
            }

            map.insert(
                id,
                PdfObject {
                    gen_num,
                    dict_bytes,
                    dict_text,
                    raw_stream: Some(raw_stream),
                    explicit_length: used_explicit_len,
                },
            );
            pos = endobj_pos.saturating_add(6).min(len);
        } else {
            let dict_bytes = pdf_bytes[body_start..endobj_pos].to_vec();
            let dict_text = String::from_utf8_lossy(&dict_bytes).into_owned();
            map.insert(
                id,
                PdfObject {
                    gen_num,
                    dict_bytes,
                    dict_text,
                    raw_stream: None,
                    explicit_length: false,
                },
            );
            pos = (endobj_pos + 6).min(len);
        }
    }

    map
}

/// Resolve indirect `/Length N 0 R` stream lengths so encrypted streams (especially AES-128-CBC)
/// have exact ciphertext lengths with no trailing EOL bytes before `endstream`.
fn resolve_indirect_stream_lengths(objects: &mut HashMap<usize, PdfObject>) {
    let resolved: Vec<(usize, Option<usize>)> = objects
        .iter()
        .filter(|(_, o)| o.raw_stream.is_some() && !o.explicit_length)
        .map(|(&id, o)| {
            let exact = parse_ref_value(&o.dict_text, "/Length")
                .and_then(|len_id| objects.get(&len_id))
                .and_then(|len_obj| len_obj.dict_text.trim().parse::<usize>().ok());
            (id, exact)
        })
        .collect();

    for (id, exact_opt) in resolved {
        let Some(obj) = objects.get_mut(&id) else {
            continue;
        };
        let Some(ref mut raw) = obj.raw_stream else {
            continue;
        };
        if let Some(exact) = exact_opt {
            if exact <= raw.len() {
                raw.truncate(exact);
            }
        } else if raw.ends_with(b"\r\n") {
            raw.truncate(raw.len() - 2);
        } else if raw.ends_with(b"\n") || raw.ends_with(b"\r") {
            raw.truncate(raw.len() - 1);
        }
    }
}

/// Detect PDF `/Encrypt` (Standard Security Handler) and decrypt all encrypted object streams
/// in place using an empty user password (ISO 32000-1 §7.6).
fn decrypt_encrypted_streams(
    pdf_bytes: &[u8],
    objects: &mut HashMap<usize, PdfObject>,
) -> Result<(), String> {
    let Some((encrypt_dict_bytes, id0)) = locate_encrypt_and_id(pdf_bytes, objects) else {
        return Ok(());
    };

    let decryptor =
        PdfDecryptor::from_encrypt_dict(&encrypt_dict_bytes, &id0).map_err(|e| e.to_string())?;

    for (&id, obj) in objects.iter_mut() {
        if has_type(&obj.dict_text, "XRef") {
            continue;
        }
        if !decryptor.encrypt_metadata() && has_type(&obj.dict_text, "Metadata") {
            continue;
        }
        // Skip streams explicitly marked unencrypted via `/Filter /Crypt` + `/Name /Identity`
        if obj.dict_text.contains("/Crypt") && obj.dict_text.contains("/Identity") {
            continue;
        }
        if let Some(ref mut raw) = obj.raw_stream {
            if let Some(decrypted) = decryptor.decrypt_stream(id, obj.gen_num, raw) {
                *raw = decrypted;
            }
        }
    }
    Ok(())
}

/// Locate the raw `/Encrypt` dictionary bytes and trailer `ID[0]` from the last `trailer` section
/// or PDF 1.5+ `/Type /XRef` stream dictionary.
fn locate_encrypt_and_id(
    pdf_bytes: &[u8],
    objects: &HashMap<usize, PdfObject>,
) -> Option<(Vec<u8>, Vec<u8>)> {
    // 1. Scan trailing bytes (up to last 64 KiB) for `trailer << ... >>` sections from the end
    let tail_start = pdf_bytes.len().saturating_sub(65536);
    let tail_bytes = &pdf_bytes[tail_start..];
    let mut trailer_positions = Vec::new();
    let mut p = 0usize;
    while let Some(rel) = find_bytes(&tail_bytes[p..], b"trailer") {
        let abs = p + rel;
        trailer_positions.push(abs);
        p = abs + 7;
    }

    for &tpos in trailer_positions.iter().rev() {
        let slice = &tail_bytes[tpos..];
        let lossy = String::from_utf8_lossy(slice);
        let id0 = parse_trailer_id0(slice).unwrap_or_default();
        if let Some(enc_id) = parse_ref_value(&lossy, "/Encrypt") {
            if let Some(enc_obj) = objects.get(&enc_id) {
                return Some((enc_obj.dict_bytes.clone(), id0));
            }
        } else if let Some(inline_enc) = extract_raw_subdict_bytes(slice, b"/Encrypt") {
            return Some((inline_enc, id0));
        }
    }

    // 2. Check PDF 1.5+ `/Type /XRef` stream objects (highest object ID first)
    let mut xref_ids: Vec<usize> = objects
        .iter()
        .filter(|(_, o)| has_type(&o.dict_text, "XRef"))
        .map(|(&id, _)| id)
        .collect();
    xref_ids.sort_unstable();
    for xid in xref_ids.into_iter().rev() {
        let Some(xobj) = objects.get(&xid) else {
            continue;
        };
        let id0 = parse_trailer_id0(&xobj.dict_bytes).unwrap_or_default();
        if let Some(enc_id) = parse_ref_value(&xobj.dict_text, "/Encrypt") {
            if let Some(enc_obj) = objects.get(&enc_id) {
                return Some((enc_obj.dict_bytes.clone(), id0));
            }
        } else if let Some(inline_enc) = extract_raw_subdict_bytes(&xobj.dict_bytes, b"/Encrypt") {
            return Some((inline_enc, id0));
        }
    }

    None
}

fn extract_raw_subdict_bytes(buf: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let mut pos = 0usize;
    while let Some(rel) = find_bytes(&buf[pos..], key) {
        let mut i = pos + rel + key.len();
        if let Some(&b) = buf.get(i) {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                pos = i;
                continue;
            }
        }
        while i < buf.len() && buf[i].is_ascii_whitespace() {
            i += 1;
        }
        if buf.get(i) == Some(&b'<') && buf.get(i + 1) == Some(&b'<') {
            let start = i;
            let mut depth = 0i32;
            while i + 1 < buf.len() {
                if buf[i] == b'<' && buf[i + 1] == b'<' {
                    depth += 1;
                    i += 2;
                } else if buf[i] == b'>' && buf[i + 1] == b'>' {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        return Some(buf[start..i].to_vec());
                    }
                } else {
                    i += 1;
                }
            }
        }
        pos = i;
    }
    None
}

/// Decompress PDF 1.5+ `/Type /ObjStm` object streams and insert all embedded objects into `objects`.
fn expand_object_streams(objects: &mut HashMap<usize, PdfObject>) {
    let objstm_ids: Vec<usize> = objects
        .iter()
        .filter(|(_, o)| o.dict_text.contains("/ObjStm") && o.raw_stream.is_some())
        .map(|(&id, _)| id)
        .collect();

    let mut extracted: Vec<(usize, PdfObject)> = Vec::new();
    let mut total_objstm_bytes = 0usize;
    for oid in objstm_ids {
        if total_objstm_bytes >= MAX_PDF_TOTAL_DECOMPRESSED_BYTES {
            break;
        }
        let Some(obj) = objects.get(&oid) else {
            continue;
        };
        let Some(n) = parse_direct_int(&obj.dict_text, "/N") else {
            continue;
        };
        let Some(first) = parse_direct_int(&obj.dict_text, "/First") else {
            continue;
        };
        let Some(decoded) = decode_object_stream(obj) else {
            continue;
        };
        total_objstm_bytes = total_objstm_bytes.saturating_add(decoded.len());
        if first > decoded.len() {
            continue;
        }
        let header = String::from_utf8_lossy(&decoded[..first]);
        let nums: Vec<usize> = header
            .split_whitespace()
            .filter_map(|t| t.parse::<usize>().ok())
            .collect();
        let pairs_count = n.min(nums.len() / 2);
        for i in 0..pairs_count {
            let child_id = nums[i * 2];
            let Some(child_off) = first.checked_add(nums[i * 2 + 1]) else {
                continue;
            };
            let child_end = if i + 1 < pairs_count {
                first
                    .checked_add(nums[(i + 1) * 2 + 1])
                    .map(|e| e.min(decoded.len()))
                    .unwrap_or(decoded.len())
            } else {
                decoded.len()
            };
            if child_off < child_end && child_end <= decoded.len() {
                let slice = &decoded[child_off..child_end];
                let txt = String::from_utf8_lossy(slice).into_owned();
                extracted.push((
                    child_id,
                    PdfObject {
                        gen_num: 0,
                        dict_bytes: slice.to_vec(),
                        dict_text: txt,
                        raw_stream: None,
                        explicit_length: false,
                    },
                ));
            }
        }
    }

    for (id, obj) in extracted {
        objects.entry(id).or_insert(obj);
    }
}

fn find_stream_keyword(slice: &[u8]) -> Option<usize> {
    let mut p = 0usize;
    while let Some(rel) = find_bytes(&slice[p..], b"stream") {
        let abs = p + rel;
        let before_ok = abs == 0 || slice[abs - 1].is_ascii_whitespace() || slice[abs - 1] == b'>';
        let after_ok = matches!(slice.get(abs + 6), Some(b'\r' | b'\n'));
        if before_ok && after_ok {
            return Some(abs);
        }
        p = abs + 6;
    }
    None
}

fn decode_object_stream(obj: &PdfObject) -> Option<Vec<u8>> {
    let raw = obj.raw_stream.as_ref()?;
    let dict = &obj.dict_text;

    let mut data = raw.clone();
    // Apply filters in order if listed
    let has_a85 = dict.contains("/ASCII85Decode") || dict.contains("/A85");
    let has_ahex = dict.contains("/ASCIIHexDecode") || dict.contains("/AHx");
    let has_flate = dict.contains("/FlateDecode") || dict.contains("/Fl");

    if has_ahex {
        data = decode_ascii_hex(&data);
    }
    if has_a85 {
        data = decode_ascii85(&data);
    }
    if has_flate {
        if let Some(d) = decompress_flate(&data) {
            return Some(d);
        }
    } else if !dict.contains("/Filter") {
        return Some(data);
    }
    // Fallback: try flate anyway if raw looks zlib-compressed
    if let Some(d) = decompress_flate(&data) {
        return Some(d);
    }
    Some(data)
}

fn decompress_flate(data: &[u8]) -> Option<Vec<u8>> {
    let trimmed = data
        .iter()
        .position(|&b| b != b'\r' && b != b'\n')
        .map(|s| &data[s..])
        .unwrap_or(data);
    let mut out = Vec::new();
    let mut z = ZlibDecoder::new(trimmed).take(MAX_PDF_STREAM_BYTES + 1);
    if z.read_to_end(&mut out).is_ok() && !out.is_empty() {
        if out.len() as u64 > MAX_PDF_STREAM_BYTES {
            return None;
        }
        return Some(out);
    }
    out.clear();
    let mut d = DeflateDecoder::new(trimmed).take(MAX_PDF_STREAM_BYTES + 1);
    if d.read_to_end(&mut out).is_ok() && !out.is_empty() {
        if out.len() as u64 > MAX_PDF_STREAM_BYTES {
            return None;
        }
        return Some(out);
    }
    None
}

fn decode_ascii_hex(data: &[u8]) -> Vec<u8> {
    let mut nibbles = Vec::new();
    for &b in data {
        if b == b'>' {
            break;
        }
        if let Some(v) = hex_val(b) {
            nibbles.push(v);
        }
    }
    let mut out = Vec::with_capacity(nibbles.len().div_ceil(2));
    let mut i = 0;
    while i < nibbles.len() {
        let hi = nibbles[i];
        let lo = if i + 1 < nibbles.len() {
            nibbles[i + 1]
        } else {
            0
        };
        out.push((hi << 4) | lo);
        i += 2;
    }
    out
}

fn decode_ascii85(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut group = [0u32; 5];
    let mut g_len = 0usize;
    let mut i = 0usize;
    while i < data.len() {
        let b = data[i];
        i += 1;
        if b == b'~' && data.get(i) == Some(&b'>') {
            break;
        }
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'z' && g_len == 0 {
            if out.len() + 4 > MAX_PDF_STREAM_BYTES as usize {
                break;
            }
            out.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        if (b'!'..=b'u').contains(&b) {
            group[g_len] = (b - b'!') as u32;
            g_len += 1;
            if g_len == 5 {
                if out.len() + 4 > MAX_PDF_STREAM_BYTES as usize {
                    break;
                }
                let val = group.iter().fold(0u64, |acc, &d| acc * 85 + d as u64) as u32;
                out.extend_from_slice(&val.to_be_bytes());
                g_len = 0;
            }
        }
    }
    if g_len > 1 {
        for slot in group.iter_mut().skip(g_len) {
            *slot = 84;
        }
        let val = group.iter().fold(0u64, |acc, &d| acc * 85 + d as u64) as u32;
        let bytes = val.to_be_bytes();
        out.extend_from_slice(&bytes[..(g_len - 1)]);
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn find_root_catalog_id(pdf_bytes: &[u8], objects: &HashMap<usize, PdfObject>) -> Option<usize> {
    // Check last 4096 bytes for trailer `/Root N 0 R`
    let tail_start = pdf_bytes.len().saturating_sub(8192);
    let tail = String::from_utf8_lossy(&pdf_bytes[tail_start..]);
    if let Some(id) = parse_ref_value(&tail, "/Root") {
        return Some(id);
    }
    // Check XRef stream objects for `/Root N 0 R`
    for obj in objects.values() {
        if obj.dict_text.contains("/XRef") {
            if let Some(id) = parse_ref_value(&obj.dict_text, "/Root") {
                return Some(id);
            }
        }
    }
    // Fallback: locate `/Type /Catalog` object
    for (&id, obj) in objects {
        if has_type(&obj.dict_text, "Catalog") {
            return Some(id);
        }
    }
    None
}

fn has_type(dict: &str, type_name: &str) -> bool {
    let mut pos = 0usize;
    while let Some(rel) = dict[pos..].find("/Type") {
        let after = &dict[pos + rel + 5..];
        let trimmed = after.trim_start();
        if let Some(rest) = trimmed.strip_prefix('/') {
            let tok = rest
                .split(|c: char| c.is_whitespace() || matches!(c, '/' | '>' | '<' | '[' | ']'))
                .next()
                .unwrap_or("");
            if tok == type_name {
                return true;
            }
        }
        pos += rel + 5;
    }
    false
}

fn is_page_dict(dict: &str) -> bool {
    has_type(dict, "Page")
}

fn collect_pages_tree(
    objects: &HashMap<usize, PdfObject>,
    node_id: usize,
    inherited_mb: [f64; 4],
    inherited_res: String,
    visited: &mut std::collections::HashSet<usize>,
    out: &mut Vec<(usize, [f64; 4], String)>,
    depth: usize,
) {
    if depth >= MAX_PDF_PAGE_TREE_DEPTH || out.len() >= MAX_PDF_TOTAL_PAGES {
        return;
    }
    if !visited.insert(node_id) {
        return;
    }
    let Some(obj) = objects.get(&node_id) else {
        return;
    };
    let mb = parse_mediabox(&obj.dict_text).unwrap_or(inherited_mb);
    let own_res = resolve_resources_text(objects, &obj.dict_text);
    let merged_res = if own_res.is_empty() {
        inherited_res
    } else if inherited_res.is_empty() {
        own_res
    } else {
        format!("{}\n{}", inherited_res, own_res)
    };

    if has_type(&obj.dict_text, "Pages") || obj.dict_text.contains("/Kids") {
        let kids = parse_ref_array(&obj.dict_text, "/Kids");
        for kid in kids {
            if out.len() >= MAX_PDF_TOTAL_PAGES {
                break;
            }
            collect_pages_tree(
                objects,
                kid,
                mb,
                merged_res.clone(),
                visited,
                out,
                depth + 1,
            );
        }
    } else if is_page_dict(&obj.dict_text) || obj.dict_text.contains("/Contents") {
        out.push((node_id, mb, merged_res));
    }
}

fn resolve_resources_text(objects: &HashMap<usize, PdfObject>, dict: &str) -> String {
    if let Some(res_id) = parse_ref_value(dict, "/Resources") {
        if let Some(res_obj) = objects.get(&res_id) {
            return res_obj.dict_text.clone();
        }
    }
    if let Some(sub) = extract_subdict(dict, "/Resources") {
        return sub;
    }
    String::new()
}

fn build_resource_font_map(
    objects: &HashMap<usize, PdfObject>,
    res_text: &str,
    font_cache: &mut HashMap<usize, Arc<PdfFontInfo>>,
) -> HashMap<String, Arc<PdfFontInfo>> {
    let mut out = HashMap::new();
    // Handle `/Font N 0 R` indirect font dictionary as well as inline `/Font << ... >>`
    let font_dict_str = if let Some(fid) = parse_ref_value(res_text, "/Font") {
        objects
            .get(&fid)
            .map(|o| o.dict_text.clone())
            .unwrap_or_default()
    } else {
        extract_subdict(res_text, "/Font").unwrap_or_default()
    };

    let pairs = parse_name_ref_pairs(&font_dict_str);
    for (tag, obj_id) in pairs {
        let info = font_cache
            .entry(obj_id)
            .or_insert_with(|| Arc::new(parse_font_object(objects, obj_id)))
            .clone();
        out.insert(tag, info);
    }
    out
}

fn parse_font_object(objects: &HashMap<usize, PdfObject>, obj_id: usize) -> PdfFontInfo {
    let mut info = PdfFontInfo::default();
    let Some(obj) = objects.get(&obj_id) else {
        return info;
    };
    let d = &obj.dict_text;

    if let Some(bf) = parse_name_value(d, "/BaseFont") {
        let lower = bf.to_ascii_lowercase();
        let stripped = lower.split('+').next_back().unwrap_or(&lower);
        info.bold = lower.contains("bold")
            || lower.contains("-bd")
            || lower.contains("courbd")
            || stripped == "courb";
        info.italic = lower.contains("italic")
            || lower.contains("oblique")
            || lower.contains("-it")
            || stripped == "couri"
            || stripped.starts_with("couri-")
            || stripped.contains("courbi");
    }

    let is_type0 = d.contains("/Type0") || d.contains("/Identity-H") || d.contains("/Identity-V");
    if is_type0 {
        info.is_two_byte = true;
    }

    if let Some(enc_name) = parse_name_value(d, "/Encoding") {
        if enc_name == "MacRomanEncoding" {
            info.is_mac_roman = true;
        }
    }

    // Parse /Encoding << /BaseEncoding ... /Differences [...] >> (inline or indirect)
    let enc_text = if let Some(eid) = parse_ref_value(d, "/Encoding") {
        objects.get(&eid).map(|o| o.dict_text.clone())
    } else {
        extract_subdict(d, "/Encoding")
    };
    if let Some(et) = enc_text {
        if et.contains("/MacRomanEncoding") {
            info.is_mac_roman = true;
        }
        parse_encoding_differences(&et, &mut info.differences);
    }

    // Parse /ToUnicode CMap stream
    if let Some(tu_id) = parse_ref_value(d, "/ToUnicode") {
        if let Some(tu_obj) = objects.get(&tu_id) {
            if let Some(decoded) = decode_object_stream(tu_obj) {
                let cmap_txt = String::from_utf8_lossy(&decoded);
                parse_full_tounicode_cmap(&cmap_txt, &mut info);
            }
        }
    }

    info
}

/// Complete PDF `/ToUnicode` CMap parser:
/// - `begincodespacerange` (detects 1-byte vs 2-byte character codes)
/// - `beginbfchar` (`<src> <dst>`, including UTF-16BE multi-char ligatures)
/// - `beginbfrange` (BOTH `<start> <end> <dstStart>` AND array form `<start> <end> [<d1> <d2> ...]`)!
fn parse_full_tounicode_cmap(content: &str, info: &mut PdfFontInfo) {
    // 1. Codespace ranges -> determine byte widths (1 vs 2)
    let mut pos = 0usize;
    while let Some(rel) = content[pos..].find("begincodespacerange") {
        let start = pos + rel + 19;
        let end = content[start..]
            .find("endcodespacerange")
            .map(|p| start + p)
            .unwrap_or(content.len());
        let toks = extract_hex_strings(&content[start..end]);
        for pair in toks.as_chunks::<2>().0 {
            let byte_len = pair[0].len().div_ceil(2);
            if !info.code_lengths.contains(&byte_len) {
                info.code_lengths.push(byte_len);
            }
        }
        pos = end;
    }
    if info.code_lengths.contains(&2) {
        info.is_two_byte = true;
    } else if info.code_lengths == vec![1] {
        info.is_two_byte = false;
    }

    // 2. bfchar pairs `<src> <dst>`
    pos = 0;
    while let Some(rel) = content[pos..].find("beginbfchar") {
        let start = pos + rel + 11;
        let end = content[start..]
            .find("endbfchar")
            .map(|p| start + p)
            .unwrap_or(content.len());
        let toks = extract_hex_strings(&content[start..end]);
        for pair in toks.as_chunks::<2>().0 {
            if let Ok(src) = u32::from_str_radix(&pair[0], 16) {
                if let Some(dst) = decode_utf16be_hex(&pair[1]) {
                    info.to_unicode.insert(src, dst);
                }
            }
        }
        pos = end;
    }

    // 3. bfrange (handles BOTH `<lo> <hi> <dst>` AND `<lo> <hi> [<d0> <d1> ...]`)!
    pos = 0;
    while let Some(rel) = content[pos..].find("beginbfrange") {
        let start = pos + rel + 12;
        let end = content[start..]
            .find("endbfrange")
            .map(|p| start + p)
            .unwrap_or(content.len());
        let section = &content[start..end];
        let bytes = section.as_bytes();
        let mut i = 0usize;

        while i < bytes.len() && info.to_unicode.len() < MAX_PDF_CMAP_ENTRIES {
            let Some((lo_hex, next1)) = next_hex_token(section, i) else {
                break;
            };
            let Some((hi_hex, next2)) = next_hex_token(section, next1) else {
                break;
            };
            i = next2;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let Ok(lo) = u32::from_str_radix(&lo_hex, 16) else {
                continue;
            };
            let Ok(hi) = u32::from_str_radix(&hi_hex, 16) else {
                continue;
            };
            if hi < lo || (hi - lo) > 2048 {
                continue;
            }

            if i < bytes.len() && bytes[i] == b'[' {
                // Array form: `<lo> <hi> [<d0> <d1> ...]`
                let arr_start = i + 1;
                let arr_end = section[arr_start..]
                    .find(']')
                    .map(|p| arr_start + p)
                    .unwrap_or(bytes.len());
                let arr_toks = extract_hex_strings(&section[arr_start..arr_end]);
                for (offset, dst_hex) in arr_toks.iter().enumerate() {
                    if info.to_unicode.len() >= MAX_PDF_CMAP_ENTRIES {
                        break;
                    }
                    let Some(code) = lo.checked_add(offset as u32) else {
                        break;
                    };
                    if code > hi {
                        break;
                    }
                    if let Some(dst) = decode_utf16be_hex(dst_hex) {
                        info.to_unicode.insert(code, dst);
                    }
                }
                i = (arr_end + 1).min(bytes.len());
            } else if let Some((dst_hex, next3)) = next_hex_token(section, i) {
                // Range form: `<lo> <hi> <dstStart>`
                if let Ok(dst_base) = u32::from_str_radix(&dst_hex, 16) {
                    for offset in 0..=(hi - lo) {
                        if info.to_unicode.len() >= MAX_PDF_CMAP_ENTRIES {
                            break;
                        }
                        if let (Some(src), Some(cp)) =
                            (lo.checked_add(offset), dst_base.checked_add(offset))
                        {
                            if let Some(ch) = char::from_u32(cp) {
                                info.to_unicode.insert(src, ch.to_string());
                            }
                        }
                    }
                }
                i = next3;
            } else {
                break;
            }
        }
        pos = end;
    }
}

fn next_hex_token(s: &str, mut i: usize) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    while i < bytes.len() && bytes[i] != b'<' {
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }
    let start = i + 1;
    let close = s[start..].find('>')? + start;
    let hex: String = s[start..close]
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    Some((hex, close + 1))
}

fn extract_hex_strings(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while let Some((hex, next)) = next_hex_token(s, i) {
        if !hex.is_empty() {
            out.push(hex);
        }
        i = next;
    }
    out
}

fn decode_utf16be_hex(hex: &str) -> Option<String> {
    if hex.is_empty() {
        return None;
    }
    if hex.len() <= 4 {
        let v = u32::from_str_radix(hex, 16).ok()?;
        return char::from_u32(v).map(|c| c.to_string());
    }
    let mut units = Vec::new();
    let mut j = 0;
    while j + 4 <= hex.len() {
        if let Ok(u) = u16::from_str_radix(&hex[j..j + 4], 16) {
            units.push(u);
        }
        j += 4;
    }
    if units.is_empty() {
        None
    } else {
        Some(String::from_utf16_lossy(&units))
    }
}

fn parse_encoding_differences(enc_dict: &str, out: &mut HashMap<u8, char>) {
    let Some(pos) = enc_dict.find("/Differences") else {
        return;
    };
    let rest = &enc_dict[pos + 12..];
    let Some(open) = rest.find('[') else {
        return;
    };
    let Some(close) = rest[open..].find(']') else {
        return;
    };
    let inner = &rest[open + 1..open + close];
    let mut cur_code: u16 = 0;
    for tok in inner.split_whitespace() {
        if let Some(name) = tok.strip_prefix('/') {
            if cur_code <= 255 {
                if let Some(ch) = adobe_glyph_name_to_char(name) {
                    out.insert(cur_code as u8, ch);
                }
            }
            cur_code = cur_code.saturating_add(1);
        } else if let Ok(n) = tok.parse::<u16>() {
            cur_code = n;
        }
    }
}

fn adobe_glyph_name_to_char(name: &str) -> Option<char> {
    if name.len() == 1 {
        return name.chars().next();
    }
    if let Some(hex) = name.strip_prefix("uni") {
        if hex.len() == 4 {
            if let Ok(v) = u32::from_str_radix(hex, 16) {
                return char::from_u32(v);
            }
        }
    }
    Some(match name {
        "space" | "nbspace" => ' ',
        "exclam" => '!',
        "quotedbl" => '"',
        "numbersign" => '#',
        "dollar" => '$',
        "percent" => '%',
        "ampersand" => '&',
        "quotesingle" | "quoteright" => '\'',
        "quoteleft" => '‘',
        "quotedblleft" => '“',
        "quotedblright" => '”',
        "parenleft" => '(',
        "parenright" => ')',
        "asterisk" => '*',
        "plus" => '+',
        "comma" => ',',
        "hyphen" | "minus" => '-',
        "period" => '.',
        "slash" => '/',
        "zero" => '0',
        "one" => '1',
        "two" => '2',
        "three" => '3',
        "four" => '4',
        "five" => '5',
        "six" => '6',
        "seven" => '7',
        "eight" => '8',
        "nine" => '9',
        "colon" => ':',
        "semicolon" => ';',
        "less" => '<',
        "equal" => '=',
        "greater" => '>',
        "question" => '?',
        "at" => '@',
        "bracketleft" => '[',
        "backslash" => '\\',
        "bracketright" => ']',
        "underscore" => '_',
        "endash" => '–',
        "emdash" => '—',
        "ellipsis" => '…',
        "Euro" => '€',
        "agrave" => 'à',
        "aacute" => 'á',
        "egrave" => 'è',
        "eacute" => 'é',
        "igrave" => 'ì',
        "iacute" => 'í',
        "ograve" => 'ò',
        "oacute" => 'ó',
        "ugrave" => 'ù',
        "uacute" => 'ú',
        "Agrave" => 'À',
        "Egrave" => 'È',
        "Eacute" => 'É',
        _ => return None,
    })
}

// =========================================================================
// PDF Content Stream Tokenizer & Graphics/Text State Machine
// =========================================================================

#[derive(Debug, Clone)]
enum PdfTok {
    Num(f64),
    Name(String),
    Str(Vec<u8>),
    Array(Vec<PdfTok>),
    Op(String),
}

struct TextGraphicsState {
    media_box: [f64; 4],
    ctm: [f64; 6],
    ctm_stack: Vec<[f64; 6]>,
    tm: [f64; 6],
    tlm: [f64; 6],
    tl: f64,
    font_size: f64,
    tz: f64,
    cur_font_tag: String,
}

impl TextGraphicsState {
    fn new(media_box: [f64; 4]) -> Self {
        Self {
            media_box,
            ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            ctm_stack: Vec::new(),
            tm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            tlm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            tl: 12.0,
            font_size: 12.0,
            tz: 1.0,
            cur_font_tag: String::new(),
        }
    }

    fn current_xy_in(&self) -> (f64, f64) {
        let m = mul_matrix(self.tm, self.ctm);
        let x_pt = m[4];
        let y_pt = m[5];
        let x_in = (x_pt - self.media_box[0]) / 72.0;
        let y_in = (self.media_box[3] - y_pt) / 72.0;
        (x_in, y_in)
    }

    fn effective_char_advance_tx(&self) -> f64 {
        // Courier 12pt = 7.2pt (~0.6 * font_size) in text space
        self.font_size.abs().max(6.0) * 0.60 * self.tz
    }
}

fn mul_matrix(a: [f64; 6], b: [f64; 6]) -> [f64; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

#[allow(clippy::too_many_arguments)]
fn interpret_content_stream(
    stream: &[u8],
    objects: &HashMap<usize, PdfObject>,
    fonts: &HashMap<String, Arc<PdfFontInfo>>,
    xobjects: &HashMap<String, usize>,
    font_cache: &mut HashMap<usize, Arc<PdfFontInfo>>,
    st: &mut TextGraphicsState,
    frags: &mut Vec<PdfStyledFragment>,
    budget: &mut PdfParseBudget,
    depth: usize,
) {
    if depth > 6
        || budget.total_decompressed_bytes >= MAX_PDF_TOTAL_DECOMPRESSED_BYTES
        || budget.total_fragments.saturating_add(frags.len()) >= MAX_PDF_TOTAL_FRAGMENTS
    {
        return;
    }
    let tokens = tokenize_content_stream(stream);
    let mut operands: Vec<PdfTok> = Vec::new();
    let default_font = PdfFontInfo::default();

    for tok in tokens {
        match tok {
            PdfTok::Op(op) => {
                match op.as_str() {
                    "q" => {
                        if st.ctm_stack.len() < MAX_PDF_CTM_STACK {
                            st.ctm_stack.push(st.ctm);
                        }
                    }
                    "Q" => {
                        if let Some(prev) = st.ctm_stack.pop() {
                            st.ctm = prev;
                        }
                    }
                    "cm" => {
                        if let Some(m) = last_6_nums(&operands) {
                            st.ctm = mul_matrix(m, st.ctm);
                        }
                    }
                    "BT" => {
                        st.tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                        st.tlm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                    }
                    "ET" => {}
                    "Tf" => {
                        if operands.len() >= 2 {
                            if let PdfTok::Num(sz) = operands[operands.len() - 1] {
                                st.font_size = sz;
                            }
                            if let PdfTok::Name(ref n) = operands[operands.len() - 2] {
                                st.cur_font_tag = n.clone();
                            }
                        }
                    }
                    "Tz" => {
                        if let Some(PdfTok::Num(v)) = operands.last() {
                            st.tz = (*v / 100.0).clamp(0.2, 4.0);
                        }
                    }
                    "TL" => {
                        if let Some(PdfTok::Num(v)) = operands.last() {
                            st.tl = *v;
                        }
                    }
                    "Tm" => {
                        if let Some(m) = last_6_nums(&operands) {
                            st.tm = m;
                            st.tlm = m;
                        }
                    }
                    "Td" => {
                        if let Some((tx, ty)) = last_2_nums(&operands) {
                            let tr = [1.0, 0.0, 0.0, 1.0, tx, ty];
                            st.tlm = mul_matrix(tr, st.tlm);
                            st.tm = st.tlm;
                        }
                    }
                    "TD" => {
                        if let Some((tx, ty)) = last_2_nums(&operands) {
                            st.tl = -ty;
                            let tr = [1.0, 0.0, 0.0, 1.0, tx, ty];
                            st.tlm = mul_matrix(tr, st.tlm);
                            st.tm = st.tlm;
                        }
                    }
                    "T*" => {
                        let tr = [1.0, 0.0, 0.0, 1.0, 0.0, -st.tl];
                        st.tlm = mul_matrix(tr, st.tlm);
                        st.tm = st.tlm;
                    }
                    "Tj" => {
                        if let Some(PdfTok::Str(bytes)) = operands.last() {
                            let font = fonts
                                .get(&st.cur_font_tag)
                                .map(Arc::as_ref)
                                .unwrap_or(&default_font);
                            let text = font.decode_bytes(bytes);
                            emit_fragment(st, font, text, frags);
                        }
                    }
                    "'" | "\"" => {
                        let tr = [1.0, 0.0, 0.0, 1.0, 0.0, -st.tl];
                        st.tlm = mul_matrix(tr, st.tlm);
                        st.tm = st.tlm;
                        if let Some(PdfTok::Str(bytes)) = operands.last() {
                            let font = fonts
                                .get(&st.cur_font_tag)
                                .map(Arc::as_ref)
                                .unwrap_or(&default_font);
                            let text = font.decode_bytes(bytes);
                            emit_fragment(st, font, text, frags);
                        }
                    }
                    "TJ" => {
                        if let Some(PdfTok::Array(items)) = operands.last() {
                            let font = fonts
                                .get(&st.cur_font_tag)
                                .map(Arc::as_ref)
                                .unwrap_or(&default_font);
                            let (x_in, y_in) = st.current_xy_in();
                            let mut combined = String::new();
                            let mut extra_adv = 0.0f64;
                            for item in items {
                                match item {
                                    PdfTok::Str(bytes) => {
                                        combined.push_str(&font.decode_bytes(bytes));
                                    }
                                    PdfTok::Num(adj) => {
                                        // Negative TJ adjustment shifts right; <= -160 thousandths em ≈ word space
                                        if *adj <= -160.0
                                            && !combined.is_empty()
                                            && !combined.ends_with(' ')
                                        {
                                            combined.push(' ');
                                        }
                                        extra_adv += (-adj / 1000.0) * st.font_size.abs() * st.tz;
                                    }
                                    _ => {}
                                }
                            }
                            if !combined.trim().is_empty() {
                                frags.push(PdfStyledFragment {
                                    x_in,
                                    y_in,
                                    text: combined.clone(),
                                    bold: font.bold,
                                    italic: font.italic,
                                });
                            }
                            let char_adv = (combined.chars().count() as f64)
                                * st.effective_char_advance_tx()
                                + extra_adv;
                            st.tm = mul_matrix([1.0, 0.0, 0.0, 1.0, char_adv, 0.0], st.tm);
                        }
                    }
                    "Do" if budget.xobject_calls < MAX_PDF_XOBJECT_CALLS
                        && budget.total_decompressed_bytes < MAX_PDF_TOTAL_DECOMPRESSED_BYTES =>
                    {
                        if let Some(PdfTok::Name(xname)) = operands.last() {
                            if let Some(&xid) = xobjects.get(xname) {
                                if let Some(xobj) = objects.get(&xid) {
                                    if xobj.dict_text.contains("/Form") {
                                        budget.xobject_calls += 1;
                                        if let Some(decoded) = decode_object_stream(xobj) {
                                            budget.total_decompressed_bytes = budget
                                                .total_decompressed_bytes
                                                .saturating_add(decoded.len());
                                            let saved_ctm = st.ctm;
                                            if let Some(fm) =
                                                parse_matrix_array(&xobj.dict_text, "/Matrix")
                                            {
                                                st.ctm = mul_matrix(fm, st.ctm);
                                            }
                                            let xres =
                                                resolve_resources_text(objects, &xobj.dict_text);
                                            let mut merged_fonts = fonts.clone();
                                            for (k, v) in
                                                build_resource_font_map(objects, &xres, font_cache)
                                            {
                                                merged_fonts.insert(k, v);
                                            }
                                            let child_xobjs =
                                                parse_name_ref_subdict(&xres, "/XObject");
                                            interpret_content_stream(
                                                &decoded,
                                                objects,
                                                &merged_fonts,
                                                &child_xobjs,
                                                font_cache,
                                                st,
                                                frags,
                                                budget,
                                                depth + 1,
                                            );
                                            st.ctm = saved_ctm;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
                operands.clear();
            }
            other => operands.push(other),
        }
    }
}

fn emit_fragment(
    st: &mut TextGraphicsState,
    font: &PdfFontInfo,
    text: String,
    frags: &mut Vec<PdfStyledFragment>,
) {
    let (x_in, y_in) = st.current_xy_in();
    let chars = text.chars().count();
    if !text.trim().is_empty() {
        frags.push(PdfStyledFragment {
            x_in,
            y_in,
            text,
            bold: font.bold,
            italic: font.italic,
        });
    }
    let adv = (chars as f64) * st.effective_char_advance_tx();
    st.tm = mul_matrix([1.0, 0.0, 0.0, 1.0, adv, 0.0], st.tm);
}

fn last_2_nums(ops: &[PdfTok]) -> Option<(f64, f64)> {
    if ops.len() < 2 {
        return None;
    }
    match (&ops[ops.len() - 2], &ops[ops.len() - 1]) {
        (PdfTok::Num(a), PdfTok::Num(b)) => Some((*a, *b)),
        _ => None,
    }
}

fn last_6_nums(ops: &[PdfTok]) -> Option<[f64; 6]> {
    if ops.len() < 6 {
        return None;
    }
    let s = &ops[ops.len() - 6..];
    let mut out = [0.0; 6];
    for (i, t) in s.iter().enumerate() {
        if let PdfTok::Num(v) = t {
            out[i] = *v;
        } else {
            return None;
        }
    }
    Some(out)
}

fn tokenize_content_stream(data: &[u8]) -> Vec<PdfTok> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let len = data.len();

    while i < len {
        let b = data[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Comment
        if b == b'%' {
            while i < len && data[i] != b'\n' && data[i] != b'\r' {
                i += 1;
            }
            continue;
        }
        // Literal string (...)
        if b == b'(' {
            let (s, next) = parse_pdf_literal_bytes(data, i);
            out.push(PdfTok::Str(s));
            i = next;
            continue;
        }
        // Dictionary << ... >> (skip inline dicts cleanly)
        if b == b'<' && data.get(i + 1) == Some(&b'<') {
            i += 2;
            let mut depth = 1usize;
            while i + 1 < len && depth > 0 {
                if data[i] == b'<' && data[i + 1] == b'<' {
                    depth += 1;
                    i += 2;
                } else if data[i] == b'>' && data[i + 1] == b'>' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // Hex string <...>
        if b == b'<' {
            let (s, next) = parse_pdf_hex_bytes(data, i);
            out.push(PdfTok::Str(s));
            i = next;
            continue;
        }
        // Array [...]
        if b == b'[' {
            let (arr, next) = parse_pdf_array(data, i);
            out.push(PdfTok::Array(arr));
            i = next;
            continue;
        }
        // Name /Foo
        if b == b'/' {
            let start = i;
            i += 1;
            while i < len && !is_pdf_delim(data[i]) {
                i += 1;
            }
            let name = String::from_utf8_lossy(&data[start..i]).into_owned();
            out.push(PdfTok::Name(name));
            continue;
        }
        // Number or Operator
        let start = i;
        while i < len && !is_pdf_delim(data[i]) {
            i += 1;
        }
        if i == start {
            i += 1;
            continue;
        }
        let word = String::from_utf8_lossy(&data[start..i]);
        if let Some(n) = word.parse::<f64>().ok().filter(|v| v.is_finite()) {
            out.push(PdfTok::Num(n));
        } else {
            out.push(PdfTok::Op(word.into_owned()));
        }
    }

    out
}

fn is_pdf_delim(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(
            b,
            b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
        )
}

fn parse_pdf_literal_bytes(data: &[u8], start: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    let mut i = start + 1;
    let mut depth = 1usize;
    while i < data.len() && depth > 0 {
        match data[i] {
            b'\\' if i + 1 < data.len() => {
                i += 1;
                match data[i] {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0C),
                    b'(' | b')' | b'\\' => out.push(data[i]),
                    b'\r' => {
                        if data.get(i + 1) == Some(&b'\n') {
                            i += 1;
                        }
                    }
                    b'\n' => {}
                    c if (b'0'..=b'7').contains(&c) => {
                        let mut val = (c - b'0') as u16;
                        for _ in 0..2 {
                            if i + 1 < data.len() && (b'0'..=b'7').contains(&data[i + 1]) {
                                i += 1;
                                val = val * 8 + (data[i] - b'0') as u16;
                            } else {
                                break;
                            }
                        }
                        out.push((val & 0xFF) as u8);
                    }
                    other => out.push(other),
                }
            }
            b'(' => {
                depth += 1;
                out.push(b'(');
            }
            b')' => {
                depth -= 1;
                if depth > 0 {
                    out.push(b')');
                }
            }
            other => out.push(other),
        }
        i += 1;
    }
    (out, i)
}

fn parse_pdf_hex_bytes(data: &[u8], start: usize) -> (Vec<u8>, usize) {
    let mut i = start + 1;
    let mut nibbles = Vec::new();
    while i < data.len() && data[i] != b'>' {
        if let Some(v) = hex_val(data[i]) {
            nibbles.push(v);
        }
        i += 1;
    }
    if i < data.len() && data[i] == b'>' {
        i += 1;
    }
    let mut out = Vec::with_capacity(nibbles.len().div_ceil(2));
    let mut j = 0;
    while j < nibbles.len() {
        let hi = nibbles[j];
        let lo = if j + 1 < nibbles.len() {
            nibbles[j + 1]
        } else {
            0
        };
        out.push((hi << 4) | lo);
        j += 2;
    }
    (out, i)
}

fn parse_pdf_array(data: &[u8], start: usize) -> (Vec<PdfTok>, usize) {
    let mut items = Vec::new();
    let mut i = start + 1;
    while i < data.len() {
        let b = data[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b']' {
            i += 1;
            break;
        }
        if b == b'(' {
            let (s, next) = parse_pdf_literal_bytes(data, i);
            items.push(PdfTok::Str(s));
            i = next;
        } else if b == b'<' {
            let (s, next) = parse_pdf_hex_bytes(data, i);
            items.push(PdfTok::Str(s));
            i = next;
        } else {
            let w_start = i;
            while i < data.len() && !is_pdf_delim(data[i]) {
                i += 1;
            }
            if i == w_start {
                i += 1;
                continue;
            }
            let word = String::from_utf8_lossy(&data[w_start..i]);
            if let Ok(n) = word.parse::<f64>() {
                if n.is_finite() {
                    items.push(PdfTok::Num(n));
                }
            }
        }
    }
    (items, i)
}

// =========================================================================
// Lightweight PDF Dictionary Helpers
// =========================================================================

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn find_exact_key(dict: &str, key: &str) -> Option<usize> {
    let mut pos = 0usize;
    while let Some(rel) = dict[pos..].find(key) {
        let abs = pos + rel;
        let after_idx = abs + key.len();
        let next_ch = dict[after_idx..].chars().next();
        if !next_ch
            .map(|c| c.is_ascii_alphanumeric() || c == '_')
            .unwrap_or(false)
        {
            return Some(abs);
        }
        pos = after_idx;
    }
    None
}

fn next_pdf_scalar_tokens(s: &str, max_tokens: usize) -> Vec<&str> {
    let mut out = Vec::with_capacity(max_tokens);
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && out.len() < max_tokens {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if matches!(
            b,
            b'/' | b'<' | b'>' | b'[' | b']' | b'(' | b')' | b'{' | b'}' | b'%'
        ) {
            break;
        }
        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && !matches!(
                bytes[i],
                b'/' | b'<' | b'>' | b'[' | b']' | b'(' | b')' | b'{' | b'}' | b'%'
            )
        {
            i += 1;
        }
        out.push(&s[start..i]);
    }
    out
}

fn parse_direct_int(dict: &str, key: &str) -> Option<usize> {
    let idx = find_exact_key(dict, key)?;
    let after = &dict[idx + key.len()..];
    let toks = next_pdf_scalar_tokens(after, 3);
    let first = *toks.first()?;
    if toks.len() >= 3 && toks[1].chars().all(|c| c.is_ascii_digit()) && toks[2] == "R" {
        return None;
    }
    first.parse::<usize>().ok()
}

fn parse_ref_value(dict: &str, key: &str) -> Option<usize> {
    let mut pos = 0usize;
    while let Some(rel) = dict[pos..].find(key) {
        let after_idx = pos + rel + key.len();
        let next_ch = dict[after_idx..].chars().next();
        if next_ch
            .map(|c| c.is_ascii_alphanumeric() || c == '_')
            .unwrap_or(false)
        {
            pos = after_idx;
            continue;
        }
        let after = &dict[after_idx..];
        let toks = next_pdf_scalar_tokens(after, 3);
        if toks.len() == 3 && toks[1].chars().all(|ch| ch.is_ascii_digit()) && toks[2] == "R" {
            if let Ok(id) = toks[0].parse::<usize>() {
                return Some(id);
            }
        }
        pos = after_idx;
    }
    None
}

fn parse_name_value(dict: &str, key: &str) -> Option<String> {
    let idx = find_exact_key(dict, key)?;
    let after = dict[idx + key.len()..].trim_start();
    let rest = after.strip_prefix('/')?;
    let name = rest
        .split(|c: char| c.is_whitespace() || matches!(c, '/' | '>' | '<' | '[' | ']'))
        .next()?;
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

fn parse_ref_array_raw(text: &str) -> Vec<usize> {
    let Some(open) = text.find('[') else {
        return Vec::new();
    };
    let Some(close) = text[open..].find(']') else {
        return Vec::new();
    };
    let inner = &text[open + 1..open + close];
    let toks: Vec<&str> = inner.split_whitespace().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 2 < toks.len() {
        if toks[i + 2] == "R" && toks[i + 1].chars().all(|c| c.is_ascii_digit()) {
            if let Ok(id) = toks[i].parse::<usize>() {
                out.push(id);
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    out
}

fn parse_ref_array(dict: &str, key: &str) -> Vec<usize> {
    let Some(idx) = find_exact_key(dict, key) else {
        return Vec::new();
    };
    let rest = dict[idx + key.len()..].trim_start();
    if !rest.starts_with('[') {
        return Vec::new();
    }
    parse_ref_array_raw(rest)
}

fn parse_contents_refs(objects: &HashMap<usize, PdfObject>, dict: &str) -> Vec<usize> {
    let arr = parse_ref_array(dict, "/Contents");
    if !arr.is_empty() {
        return arr;
    }
    if let Some(single) = parse_ref_value(dict, "/Contents") {
        // Handle indirect array object: `12 0 obj [13 0 R 14 0 R] endobj`
        if let Some(obj) = objects.get(&single) {
            if obj.raw_stream.is_none() && obj.dict_text.trim_start().starts_with('[') {
                let indirect_arr = parse_ref_array_raw(&obj.dict_text);
                if !indirect_arr.is_empty() {
                    return indirect_arr;
                }
            }
        }
        return vec![single];
    }
    Vec::new()
}

fn parse_mediabox(dict: &str) -> Option<[f64; 4]> {
    let idx = dict.find("/MediaBox")?;
    let rest = &dict[idx + 9..];
    let open = rest.find('[')?;
    let close = rest[open..].find(']')?;
    let nums: Vec<f64> = rest[open + 1..open + close]
        .split_whitespace()
        .filter_map(|t| t.parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect();
    if nums.len() == 4 {
        Some([
            nums[0].min(nums[2]),
            nums[1].min(nums[3]),
            nums[0].max(nums[2]),
            nums[1].max(nums[3]),
        ])
    } else {
        None
    }
}

fn parse_matrix_array(dict: &str, key: &str) -> Option<[f64; 6]> {
    let idx = dict.find(key)?;
    let rest = &dict[idx + key.len()..];
    let open = rest.find('[')?;
    let close = rest[open..].find(']')?;
    let nums: Vec<f64> = rest[open + 1..open + close]
        .split_whitespace()
        .filter_map(|t| t.parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect();
    if nums.len() == 6 {
        Some([nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]])
    } else {
        None
    }
}

fn extract_subdict(dict: &str, key: &str) -> Option<String> {
    let idx = find_exact_key(dict, key)?;
    let rest = dict[idx + key.len()..].trim_start();
    if !rest.starts_with("<<") {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut i = 2usize;
    let mut depth = 1usize;
    while i + 1 < bytes.len() && depth > 0 {
        if bytes[i] == b'<' && bytes[i + 1] == b'<' {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'>' && bytes[i + 1] == b'>' {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    if depth == 0 && rest.is_char_boundary(i) {
        Some(rest[..i].to_string())
    } else {
        Some(rest.to_string())
    }
}

fn parse_name_ref_subdict(dict: &str, key: &str) -> HashMap<String, usize> {
    let Some(sub) = extract_subdict(dict, key) else {
        return HashMap::new();
    };
    parse_name_ref_pairs(&sub).into_iter().collect()
}

fn parse_name_ref_pairs(dict_str: &str) -> Vec<(String, usize)> {
    // Normalize delimiters so `/F1 10 0 R/F2 11 0 R` splits cleanly into tokens!
    let cleaned = dict_str
        .replace("<<", " ")
        .replace(">>", " ")
        .replace('/', " /");
    let toks: Vec<&str> = cleaned.split_whitespace().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < toks.len() {
        if toks[i].starts_with('/')
            && toks[i + 2].chars().all(|c| c.is_ascii_digit())
            && toks[i + 3] == "R"
        {
            if let Ok(id) = toks[i + 1].parse::<usize>() {
                out.push((toks[i].to_string(), id));
            }
            i += 4;
        } else {
            i += 1;
        }
    }
    out
}
