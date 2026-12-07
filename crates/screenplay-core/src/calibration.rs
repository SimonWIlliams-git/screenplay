use crate::model::*;
use crate::paginator::{paginate, LayoutDocument};
use flate2::read::ZlibDecoder;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;

/// Maximum uncompressed PDF stream size allowed during calibration/fallback PDF reading (defends against zlib bombs).
const MAX_PDF_STREAM_BYTES: u64 = 32 * 1024 * 1024;
/// Maximum cumulative uncompressed bytes decoded across all streams in a single PDF.
const MAX_PDF_TOTAL_DECOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum number of PDF streams inspected per file during calibration/fallback reading.
const MAX_PDF_STREAMS: usize = 4096;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageParityDiff {
    pub page_number: usize,
    pub screenplay_first_line: String,
    pub reference_first_line: String,
    pub screenplay_last_line: String,
    pub reference_last_line: String,
    pub first_line_matches: bool,
    pub last_line_matches: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalibrationReport {
    pub screenplay_pages: usize,
    pub reference_pages: usize,
    pub exact_match_pages: usize,
    pub page_42_matches: Option<bool>,
    pub first_drift_page: Option<usize>,
    pub parity_percentage: f64,
    pub suggestion: String,
    pub diffs: Vec<PageParityDiff>,
}

/// Generates a 46-page Final Draft 13 Calibration Test Script (`fd13_calibration_suite.fdx`)
/// designed to probe every pagination boundary up through Page 42 and beyond:
/// - Action 58/60/61-character wrapping boundaries
/// - Dialogue 35-character wrapping + Parenthetical indent
/// - Scene Heading anti-orphan checks
/// - Dialogue splitting with (MORE) / (CONT'D) & sentence boundary heuristics
/// - Automatic Character Continueds after Action
/// - Dual Dialogue blocks
/// - Landmark Scene on Page 42 ("INT. STAGE 42 LANDMARK VERIFICATION - NIGHT")
pub fn generate_fd13_calibration_script() -> Document {
    let mut doc = Document::new_us_letter_screenplay();
    doc.blocks.clear();
    doc.title_page.enabled = false;
    doc.page_layout.show_scene_numbers = true;

    doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
        ElementType::SceneHeading,
        "INT. CALIBRATION LAB - DAY",
    )));
    doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
        ElementType::Action,
        "1234567890123456789012345678901234567890123456789012345678 WRAP58",
    )));
    doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
        ElementType::Action,
        "123456789012345678901234567890123456789012345678901234567890 WRAP60",
    )));
    doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
        ElementType::Action,
        "1234567890123456789012345678901234567890123456789012345678901 WRAP61",
    )));

    for scene_i in 2..=58 {
        let heading = if scene_i == 53 {
            "INT. STAGE 42 LANDMARK VERIFICATION - NIGHT".to_string()
        } else if scene_i % 2 == 0 {
            format!("INT. PRODUCTION OFFICE {} - DAY", scene_i)
        } else {
            format!("EXT. STUDIO BACKLOT {} - NIGHT", scene_i)
        };
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            heading,
        )));

        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            format!(
                "Scene {} opens with crisp camera choreography across the soundstage. \
                 Every prop mark on the concrete floor lines up with the production schedule, \
                 and the script supervisor double-checks page counts before rolling camera.",
                scene_i
            ),
        )));

        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "DIRECTOR",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Parenthetical,
            "(checking the monitor)",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            format!(
                "Take {} needs exact pacing. When the gaffer opens page forty-two on set, \
                 every single line has to land in the exact same position as Final Draft.",
                scene_i
            ),
        )));

        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            "The Director taps the slate twice, waiting for silence across the stage.",
        )));

        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "DIRECTOR",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            "Let's keep the dialogue cadence steady. First sentence ends cleanly here. \
             Second sentence extends the speech across multiple wrapped lines so pagination \
             splits happen at true sentence boundaries. Third sentence confirms widow control \
             holds firm under every edge case. Fourth sentence finishes the monologue.",
        )));

        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "SUPERVISOR",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            format!(
                "Confirmed for scene {}. Margins, leading, and continuations are locked.",
                scene_i
            ),
        )));

        if scene_i % 6 == 0 {
            doc.blocks.push(ContentBlock::DualDialogue(DualDialogueBlock {
                id: uuid::Uuid::new_v4().to_string(),
                left: vec![
                    Paragraph::new(ElementType::Character, "DIRECTOR"),
                    Paragraph::new(
                        ElementType::Dialogue,
                        "Roll sound and mark the take right on my cue!",
                    ),
                ],
                right: vec![
                    Paragraph::new(ElementType::Character, "SUPERVISOR"),
                    Paragraph::new(
                        ElementType::Dialogue,
                        "Sound speed! Camera rolling on scene mark!",
                    ),
                ],
            }));
        }

        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            format!(
                "The dolly tracks smoothly past the lighting rig toward the exit of stage {}. \
                 Rain mist catches the backlight as the crew resets for the next setup, keeping \
                 a steady one-minute-per-page rhythm throughout the entire feature shoot.",
                scene_i
            ),
        )));

        if scene_i % 5 == 0 {
            doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
                ElementType::Transition,
                "CUT TO:",
            )));
        }
    }

    doc.refresh_smart_type();
    doc
}

#[derive(Debug, Clone)]
pub struct PdfPositionedLine {
    pub x_in: f64,
    pub y_in: f64,
    pub text: String,
}

/// Extract normalized body lines per page from a PDF file.
/// Supports both:
/// - Standard WinAnsi literal-string PDFs (`(...) Tj`)
/// - Final Draft 13 / Microsoft Print To PDF CID-encoded `<hex>` PDFs with `/ToUnicode` CMaps.
pub fn extract_pdf_page_lines(pdf_bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    Ok(extract_pdf_positioned_pages(pdf_bytes)?
        .into_iter()
        .map(|pg| pg.into_iter().map(|l| l.text).collect())
        .collect())
}

/// Extract positioned visual body lines `(x_in, y_in, text)` per page from a PDF file.
pub fn extract_pdf_positioned_pages(
    pdf_bytes: &[u8],
) -> Result<Vec<Vec<PdfPositionedLine>>, String> {
    let (cmap, decoded_streams) = collect_pdf_text_streams(pdf_bytes)?;

    // Pass 2: Extract visual lines sorted by (y, x) from each page content stream
    let mut pages_text: Vec<Vec<PdfPositionedLine>> = Vec::new();
    for content in decoded_streams {
        let lines = extract_visual_positioned_lines(&content, &cmap);
        if !lines.is_empty() {
            pages_text.push(lines);
        }
    }

    Ok(pages_text)
}

/// Styled positioned fragment extracted from a PDF content stream (preserves Bold/Italic and exact X/Y
/// for Dual Dialogue reconstruction and inline style preservation in `pdf_import.rs`).
#[derive(Debug, Clone)]
pub struct PdfStyledFragment {
    pub x_in: f64,
    pub y_in: f64,
    pub text: String,
    pub bold: bool,
    pub italic: bool,
}

/// Inspect PDF font dictionaries (`/Font << /F1 3 0 R ... >>` + `/BaseFont /Courier-Bold`)
/// to map PDF font resource names (`/F1`, `/F2`, `/C2_0`, ...) -> `(bold, italic)`.
fn extract_pdf_font_style_map(pdf_bytes: &[u8]) -> HashMap<String, (bool, bool)> {
    let mut obj_styles: HashMap<usize, (bool, bool)> = HashMap::new();
    let mut tag_styles: HashMap<String, (bool, bool)> = HashMap::new();

    // Scan `<id> 0 obj ... /BaseFont /Name` using safe byte slices (never panics on binary streams)
    let mut pos = 0usize;
    while let Some(bf_rel) = find_subsequence(&pdf_bytes[pos..], b"/BaseFont") {
        let abs = pos + bf_rel;
        pos = abs + 9;
        let after_bytes = &pdf_bytes[pos..(pos + 80).min(pdf_bytes.len())];
        let after = String::from_utf8_lossy(after_bytes);
        let after_trim = after.trim_start();
        let name = after_trim
            .strip_prefix('/')
            .unwrap_or(after_trim)
            .split(|c: char| c.is_whitespace() || matches!(c, '/' | '>' | '<' | '[' | ']'))
            .next()
            .unwrap_or("");
        let lower = name.to_ascii_lowercase();
        let stripped = lower.split('+').next_back().unwrap_or(&lower);
        let bold = lower.contains("bold") || lower.contains("-bd") || lower.contains("courbd") || stripped == "courb";
        let italic = lower.contains("italic")
            || lower.contains("oblique")
            || lower.contains("-it")
            || stripped == "couri"
            || stripped.starts_with("couri-")
            || stripped.contains("courbi");
        let lookback_start = abs.saturating_sub(320);
        let lookback = String::from_utf8_lossy(&pdf_bytes[lookback_start..abs]);
        if let Some(obj_pos) = lookback.rfind(" 0 obj") {
            let prefix = lookback[..obj_pos].trim_end();
            if let Some(num_tok) = prefix.split_whitespace().last() {
                if let Ok(id) = num_tok.parse::<usize>() {
                    obj_styles.insert(id, (bold, italic));
                }
            }
        }
    }

    // Scan `/Font << /F1 3 0 R /F2 4 0 R ... >>`
    let mut fpos = 0usize;
    while let Some(rel) = find_subsequence(&pdf_bytes[fpos..], b"/Font") {
        let abs = fpos + rel + 5;
        fpos = abs;
        let window_bytes = &pdf_bytes[abs..(abs + 400).min(pdf_bytes.len())];
        let window = String::from_utf8_lossy(window_bytes);
        if let Some(open) = window.find("<<") {
            let close = window[open..]
                .find(">>")
                .map(|c| open + c)
                .unwrap_or(window.len());
            let dict = &window[open + 2..close];
            let tokens: Vec<&str> = dict.split_whitespace().collect();
            let mut i = 0;
            while i + 3 < tokens.len() {
                if tokens[i].starts_with('/') && tokens[i + 2] == "0" && tokens[i + 3] == "R" {
                    if let Ok(obj_id) = tokens[i + 1].parse::<usize>() {
                        if let Some(&st) = obj_styles.get(&obj_id) {
                            tag_styles.insert(tokens[i].to_string(), st);
                        }
                    }
                    i += 4;
                } else {
                    i += 1;
                }
            }
        }
    }

    tag_styles
}

fn parse_bt_font_tag(block: &str) -> Option<&str> {
    let tf_pos = block.find(" Tf")?;
    let before = &block[..tf_pos];
    let mut iter = before.split_whitespace().rev();
    let _size = iter.next()?;
    let tag = iter.next()?;
    if tag.starts_with('/') {
        Some(tag)
    } else {
        None
    }
}

/// Collect decoded PDF text streams and ToUnicode CMaps within stream-count and cumulative byte caps.
fn collect_pdf_text_streams(
    pdf_bytes: &[u8],
) -> Result<(HashMap<u16, char>, Vec<String>), String> {
    collect_pdf_text_streams_with_limits(
        pdf_bytes,
        MAX_PDF_STREAMS,
        MAX_PDF_TOTAL_DECOMPRESSED_BYTES,
    )
}

fn collect_pdf_text_streams_with_limits(
    pdf_bytes: &[u8],
    max_streams: usize,
    max_total_bytes: u64,
) -> Result<(HashMap<u16, char>, Vec<String>), String> {
    let mut cmap: HashMap<u16, char> = HashMap::new();
    let mut decoded_streams: Vec<String> = Vec::new();
    let mut cursor = 0;
    let mut stream_count = 0usize;
    let mut total_decompressed_bytes: u64 = 0;

    while let Some(stream_pos) = find_subsequence(&pdf_bytes[cursor..], b"stream") {
        let abs_word = cursor + stream_pos;
        // Skip "endstream" (which ends with "stream")!
        if abs_word >= 3 && &pdf_bytes[abs_word - 3..abs_word] == b"end" {
            cursor = abs_word + 6;
            continue;
        }
        let abs_stream = abs_word + 6;
        let data_start = if pdf_bytes.get(abs_stream) == Some(&b'\r')
            && pdf_bytes.get(abs_stream + 1) == Some(&b'\n')
        {
            abs_stream + 2
        } else if pdf_bytes.get(abs_stream) == Some(&b'\n') {
            abs_stream + 1
        } else {
            cursor = abs_stream;
            continue;
        };

        if stream_count >= max_streams {
            return Err(format!(
                "PDF exceeded maximum stream count limit ({max_streams})."
            ));
        }
        stream_count += 1;

        // Check preceding dictionary for `/Length N` so binary streams containing "endstream" never truncate
        let dict_start = abs_word.saturating_sub(400);
        let dict_slice = String::from_utf8_lossy(&pdf_bytes[dict_start..abs_word]);
        let explicit_len = parse_pdf_length(&dict_slice);

        let (raw_stream, next_cursor) = if let Some(after_data) = explicit_len
            .and_then(|len| data_start.checked_add(len))
            .filter(|&end| end <= pdf_bytes.len())
        {
            let probe = after_data.saturating_add(32).min(pdf_bytes.len());
            let end_advance = find_subsequence(&pdf_bytes[after_data..probe], b"endstream")
                .map(|p| after_data.saturating_add(p).saturating_add(9))
                .unwrap_or(after_data);
            (&pdf_bytes[data_start..after_data], end_advance)
        } else if explicit_len.is_some() {
            break;
        } else if let Some(end_rel) = find_subsequence(&pdf_bytes[data_start..], b"endstream") {
            (
                &pdf_bytes[data_start..data_start + end_rel],
                data_start.saturating_add(end_rel).saturating_add(9),
            )
        } else {
            break;
        };
        cursor = next_cursor;

        let remaining_budget = max_total_bytes.saturating_sub(total_decompressed_bytes);
        if remaining_budget == 0 {
            return Err(format!(
                "PDF exceeded maximum decompressed size limit ({} bytes).",
                max_total_bytes
            ));
        }
        let (decoded, produced) = try_zlib_decompress(raw_stream, remaining_budget);
        // Charge inflated output even for rejected streams so repeated zlib bombs cannot burn CPU unbounded.
        total_decompressed_bytes = total_decompressed_bytes.saturating_add(produced);
        if decoded.is_none() && produced > remaining_budget {
            return Err(format!(
                "PDF exceeded maximum decompressed size limit ({} bytes).",
                max_total_bytes
            ));
        }
        let decoded_bytes = match decoded {
            Some(bytes) => bytes,
            None => {
                if (raw_stream.len() as u64) > MAX_PDF_STREAM_BYTES {
                    continue;
                }
                let next_total = total_decompressed_bytes.saturating_add(raw_stream.len() as u64);
                if next_total > max_total_bytes {
                    return Err(format!(
                        "PDF exceeded maximum decompressed size limit ({} bytes).",
                        max_total_bytes
                    ));
                }
                total_decompressed_bytes = next_total;
                raw_stream.to_vec()
            }
        };
        let content = String::from_utf8_lossy(&decoded_bytes).into_owned();

        if content.contains("begincmap") {
            parse_tounicode_cmap(&content, &mut cmap);
        } else if content.contains("BT") && (content.contains("Tj") || content.contains("TJ")) {
            decoded_streams.push(content);
        }
    }

    Ok((cmap, decoded_streams))
}

/// Extract styled positioned fragments per page for rich PDF screenplay import
/// (preserves Bold/Italic runs AND separates left/right Dual Dialogue columns!).
pub fn extract_pdf_styled_pages(
    pdf_bytes: &[u8],
) -> Result<Vec<Vec<PdfStyledFragment>>, String> {
    let font_map = extract_pdf_font_style_map(pdf_bytes);
    let (cmap, decoded_streams) = collect_pdf_text_streams(pdf_bytes)?;

    let mut pages_out: Vec<Vec<PdfStyledFragment>> = Vec::new();
    for stream in decoded_streams {
        let is_top_down_96dpi = stream.contains("-0.750000") || stream.contains("-0.75 ");
        let is_top_down_72dpi =
            !is_top_down_96dpi && (stream.contains("1 0 0 -1 0 ") || stream.contains("0 -12 "));
        let mut frags: Vec<PdfStyledFragment> = Vec::new();
        let mut pos = 0;
        let mut cur_style = (false, false);

        while let Some(bt_rel) = stream[pos..].find("BT") {
            let bt_start = pos + bt_rel + 2;
            let Some(et_rel) = stream[bt_start..].find("ET") else {
                break;
            };
            let block = &stream[bt_start..bt_start + et_rel];
            pos = bt_start + et_rel + 2;

            if let Some(tag) = parse_bt_font_tag(block) {
                if let Some(&st) = font_map.get(tag) {
                    cur_style = st;
                }
            }
            let (x_raw, y_raw) = parse_tm_xy(block).unwrap_or((0.0, 0.0));
            let (x_in, y_in) = if is_top_down_96dpi {
                (x_raw * 0.75 / 72.0, y_raw * 0.75 / 72.0)
            } else if is_top_down_72dpi {
                (x_raw / 72.0, y_raw / 72.0)
            } else {
                (x_raw / 72.0, (792.0 - y_raw) / 72.0)
            };

            if y_in < 0.80 || x_in < 1.00 || x_in > 7.60 {
                continue;
            }
            let text = if !cmap.is_empty() && block.contains('<') {
                decode_hex_cid_block(block, &cmap)
            } else {
                decode_literal_string_block(block)
            };
            if text.trim().is_empty() {
                continue;
            }
            if x_in >= 6.85 && is_page_number_header(text.trim()) {
                continue;
            }
            frags.push(PdfStyledFragment {
                x_in,
                y_in,
                text,
                bold: cur_style.0,
                italic: cur_style.1,
            });
        }
        if !frags.is_empty() {
            pages_out.push(frags);
        }
    }
    Ok(pages_out)
}

fn parse_pdf_length(dict: &str) -> Option<usize> {
    let idx = dict.rfind("/Length")?;
    let after = &dict[idx + 7..];
    let mut tokens = after.split_whitespace();
    let first = tokens.next()?;
    // Ignore indirect references like `/Length 13 0 R`
    if let (Some(second), Some(third)) = (tokens.next(), tokens.next()) {
        if second == "0" && third == "R" {
            return None;
        }
    }
    first.parse::<usize>().ok()
}

fn parse_tounicode_cmap(content: &str, cmap: &mut HashMap<u16, char>) {
    let bytes = content.as_bytes();
    let mut i = 0;
    let mut hex_tokens: Vec<u16> = Vec::new();

    // Parse bfchar pairs `<src> <dst>`
    let mut in_bfchar = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.contains("beginbfchar") {
            in_bfchar = true;
        }
        if trimmed.contains("endbfchar") {
            in_bfchar = false;
        }
        let _ = in_bfchar;
    }

    // Extract all `<XXXX>` pairs inside `beginbfchar`..`endbfchar`
    while let Some(pos) = content[i..].find("beginbfchar") {
        let start = i + pos + 11;
        let end = content[start..]
            .find("endbfchar")
            .map(|p| start + p)
            .unwrap_or(content.len());
        hex_tokens.clear();
        let mut j = start;
        while j < end {
            if bytes[j] == b'<' {
                if let Some(close) = content[j + 1..end].find('>') {
                    let hex_str = content[j + 1..j + 1 + close].trim();
                    if let Ok(v) = u16::from_str_radix(hex_str, 16) {
                        hex_tokens.push(v);
                    }
                    j = j + 1 + close + 1;
                    continue;
                }
            }
            j += 1;
        }
        for pair in hex_tokens.as_chunks::<2>().0 {
            if let Some(ch) = char::from_u32(pair[1] as u32) {
                cmap.insert(pair[0], ch);
            }
        }
        i = end;
    }

    // Also parse `beginbfrange` `<start> <end> <dstStart>`
    i = 0;
    while let Some(pos) = content[i..].find("beginbfrange") {
        let start = i + pos + 12;
        let end = content[start..]
            .find("endbfrange")
            .map(|p| start + p)
            .unwrap_or(content.len());
        let mut vals: Vec<u16> = Vec::new();
        let mut j = start;
        while j < end {
            if bytes[j] == b'<' {
                if let Some(close) = content[j + 1..end].find('>') {
                    let hex_str = content[j + 1..j + 1 + close].trim();
                    if let Ok(v) = u16::from_str_radix(hex_str, 16) {
                        vals.push(v);
                    }
                    j = j + 1 + close + 1;
                    continue;
                }
            }
            j += 1;
        }
        for triple in vals.as_chunks::<3>().0 {
            if cmap.len() >= 65_536 {
                break;
            }
            let (s_code, e_code, d_start) = (triple[0], triple[1], triple[2]);
            let span = e_code.saturating_sub(s_code);
            if e_code < s_code || span > 2048 {
                continue;
            }
            for offset in 0..=span {
                if cmap.len() >= 65_536 {
                    break;
                }
                if let Some(ch) = char::from_u32((d_start as u32) + (offset as u32)) {
                    cmap.insert(s_code + offset, ch);
                }
            }
        }
        i = end;
    }
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Returns `(decoded, produced_bytes)`; `produced_bytes` counts inflated output even when the
/// stream is rejected (not zlib / over budget) so callers can charge it against a cumulative cap.
fn try_zlib_decompress(data: &[u8], max_bytes: u64) -> (Option<Vec<u8>>, u64) {
    let limit = MAX_PDF_STREAM_BYTES.min(max_bytes);
    if limit == 0 {
        return (None, 0);
    }
    let trimmed = data
        .iter()
        .position(|&b| b != b'\r' && b != b'\n')
        .map(|s| &data[s..])
        .unwrap_or(data);
    let mut decoder = ZlibDecoder::new(trimmed).take(limit + 1);
    let mut out = Vec::new();
    let ok = decoder.read_to_end(&mut out).is_ok();
    let produced = out.len() as u64;
    if ok && !out.is_empty() && produced <= limit {
        (Some(out), produced)
    } else {
        (None, produced)
    }
}

/// Extract visual text lines with exact `(x_in, y_in)` coordinates from a PDF page content stream.
fn extract_visual_positioned_lines(
    stream: &str,
    cmap: &HashMap<u16, char>,
) -> Vec<PdfPositionedLine> {
    // Detect Microsoft Print To PDF flipped Y-axis transform (`0.75 0 0 -0.75 0 H cm`)
    let is_top_down_96dpi = stream.contains("-0.750000") || stream.contains("-0.75 ");

    // Collect fragments as (y_in, x_in, text) and cluster consecutive fragments within 0.04" vertically
    // so superscript/baseline offsets like `DIRECTOR` (1.118") + `(CONT'D)` (1.132") never split across buckets!
    let mut frags: Vec<(f64, f64, String)> = Vec::new();

    let mut pos = 0;
    while let Some(bt_rel) = stream[pos..].find("BT") {
        let bt_start = pos + bt_rel + 2;
        let Some(et_rel) = stream[bt_start..].find("ET") else {
            break;
        };
        let block = &stream[bt_start..bt_start + et_rel];
        pos = bt_start + et_rel + 2;

        let (x_raw, y_raw) = parse_tm_xy(block).unwrap_or((0.0, 0.0));
        let (x_in, y_in) = if is_top_down_96dpi {
            (x_raw * 0.75 / 72.0, y_raw * 0.75 / 72.0)
        } else {
            // Standard bottom-up PDF coordinates (US Letter 792 pt)
            (x_raw / 72.0, (792.0 - y_raw) / 72.0)
        };

        // Ignore page number headers (top 0.80") and margin scene numbers (x < 1.0" or x > 7.6",
        // or right-side A4 scene numbers at x >= 7.10" like "5", "P8", "P18", "13").
        if y_in < 0.80 || x_in < 1.00 || x_in > 7.60 {
            continue;
        }

        let text = if !cmap.is_empty() && block.contains('<') {
            decode_hex_cid_block(block, cmap)
        } else {
            decode_literal_string_block(block)
        };

        if text.trim().is_empty() {
            continue;
        }
        if x_in >= 6.85 && is_page_number_header(text.trim()) {
            continue;
        }

        frags.push((y_in, x_in, text));
    }

    frags.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut clustered: Vec<(f64, Vec<(f64, String)>)> = Vec::new();
    let mut cluster_y: f64 = -10.0;
    for (y_in, x_in, text) in frags {
        if clustered.is_empty() || (y_in - cluster_y).abs() > 0.04 {
            clustered.push((y_in, vec![(x_in, text)]));
            cluster_y = y_in;
        } else if let Some(last) = clustered.last_mut() {
            last.1.push((x_in, text));
        }
    }

    let mut lines: Vec<PdfPositionedLine> = Vec::new();
    for (row_y, mut row_frags) in clustered {
        row_frags.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let row_x = row_frags.first().map(|f| f.0).unwrap_or(1.5);
        let mut combined = String::new();
        for (idx, (x_in, frag)) in row_frags.iter().enumerate() {
            if idx > 0 {
                let prev_end =
                    row_frags[idx - 1].0 + (row_frags[idx - 1].1.chars().count() as f64) * 0.10;
                if !combined.ends_with(' ')
                    && !frag.starts_with(' ')
                    && (*x_in - prev_end) > 0.02
                {
                    combined.push(' ');
                }
            }
            combined.push_str(frag);
        }
        let cleaned = combined.trim().to_string();
        if !cleaned.is_empty() && !is_page_number_header(&cleaned) {
            lines.push(PdfPositionedLine {
                x_in: row_x,
                y_in: row_y,
                text: cleaned,
            });
        }
    }

    lines
}

fn parse_tm_xy(block: &str) -> Option<(f64, f64)> {
    let tm_pos = block.find(" Tm")?;
    let before = &block[..tm_pos];
    let nums: Vec<f64> = before
        .split_whitespace()
        .rev()
        .take(6)
        .filter_map(|t| t.parse::<f64>().ok())
        .collect();
    if nums.len() >= 2 {
        // Reversed: nums[0] = y, nums[1] = x
        Some((nums[1], nums[0]))
    } else {
        None
    }
}

fn decode_hex_cid_block(block: &str, cmap: &HashMap<u16, char>) -> String {
    let mut out = String::new();
    let bytes = block.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            i += 1;
            let start = i;
            while i < bytes.len() && bytes[i] != b'>' {
                i += 1;
            }
            let hex: String = block[start..i]
                .chars()
                .filter(|c| c.is_ascii_hexdigit())
                .collect();
            let mut j = 0;
            while j + 4 <= hex.len() {
                if let Ok(code) = u16::from_str_radix(&hex[j..j + 4], 16) {
                    if let Some(&ch) = cmap.get(&code) {
                        out.push(ch);
                    }
                }
                j += 4;
            }
        }
        i += 1;
    }
    out
}

fn decode_literal_string_block(block: &str) -> String {
    let mut out = String::new();
    let bytes = block.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            i += 1;
            let mut paren_depth = 1;
            while i < bytes.len() && paren_depth > 0 {
                match bytes[i] {
                    b'\\' if i + 1 < bytes.len() => {
                        i += 1;
                        match bytes[i] {
                            b'n' => out.push('\n'),
                            b'r' => out.push('\r'),
                            b't' => out.push('\t'),
                            b'(' | b')' | b'\\' => out.push(bytes[i] as char),
                            c if (b'0'..=b'7').contains(&c) => {
                                let mut val = (c - b'0') as u32;
                                for _ in 0..2 {
                                    if i + 1 < bytes.len()
                                        && (b'0'..=b'7').contains(&bytes[i + 1])
                                    {
                                        i += 1;
                                        val = val * 8 + (bytes[i] - b'0') as u32;
                                    }
                                }
                                if let Some(ch) = char::from_u32(val) {
                                    out.push(ch);
                                }
                            }
                            other => out.push(other as char),
                        }
                    }
                    b'(' => {
                        paren_depth += 1;
                        out.push('(');
                    }
                    b')' => {
                        paren_depth -= 1;
                        if paren_depth > 0 {
                            out.push(')');
                        }
                    }
                    other => out.push(other as char),
                }
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out
}

fn is_page_number_header(s: &str) -> bool {
    let t = s.trim().trim_end_matches('.');
    !t.is_empty()
        && t.len() <= 4
        && t.chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
        && t.chars().any(|c| c.is_ascii_digit())
}

fn normalize_for_compare(s: &str) -> String {
    let unified = s
        .replace(['\u{2019}', '\u{2018}'], "'")
        .replace(['\u{201C}', '\u{201D}'], "\"")
        .replace(" ' ", "'")
        .replace(" ’ ", "'");
    unified
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_uppercase()
}

/// Compare Screenplay's pagination against a reference PDF exported from Final Draft 13.
pub fn compare_with_reference_pdf(
    doc: &Document,
    reference_pdf: &[u8],
) -> Result<CalibrationReport, String> {
    let layout = paginate(doc);
    compare_layout_with_reference_pdf(&layout, reference_pdf)
}

pub fn compare_layout_with_reference_pdf(
    layout: &LayoutDocument,
    reference_pdf: &[u8],
) -> Result<CalibrationReport, String> {
    let ref_pages = extract_pdf_page_lines(reference_pdf)?;
    let max_pages = layout.pages.len().max(ref_pages.len());

    let mut diffs = Vec::new();
    let mut exact_match_pages = 0usize;
    let mut first_drift_page: Option<usize> = None;
    let mut page_42_matches: Option<bool> = None;

    for idx in 0..max_pages {
        let pnum = idx + 1;
        let fc_first = layout
            .pages
            .get(idx)
            .map(|p| {
                let Some(min_y) = p.lines.iter().map(|l| l.y_pt).reduce(f64::min) else {
                    return String::new();
                };
                let mut same: Vec<_> = p
                    .lines
                    .iter()
                    .filter(|l| (l.y_pt - min_y).abs() < 3.0)
                    .collect();
                same.sort_by(|a, b| a.x_pt.partial_cmp(&b.x_pt).unwrap_or(std::cmp::Ordering::Equal));
                same.into_iter()
                    .map(|l| l.text.trim())
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let fc_last = layout
            .pages
            .get(idx)
            .map(|p| {
                let Some(max_y) = p.lines.iter().map(|l| l.y_pt).reduce(f64::max) else {
                    return String::new();
                };
                let mut same: Vec<_> = p
                    .lines
                    .iter()
                    .filter(|l| (l.y_pt - max_y).abs() < 3.0)
                    .collect();
                same.sort_by(|a, b| a.x_pt.partial_cmp(&b.x_pt).unwrap_or(std::cmp::Ordering::Equal));
                same.into_iter()
                    .map(|l| l.text.trim())
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();

        let ref_first = ref_pages
            .get(idx)
            .and_then(|p| p.first())
            .cloned()
            .unwrap_or_default();
        let ref_last = ref_pages
            .get(idx)
            .and_then(|p| p.last())
            .cloned()
            .unwrap_or_default();

        let first_ok = !fc_first.is_empty()
            && normalize_for_compare(&fc_first) == normalize_for_compare(&ref_first);
        let last_ok = !fc_last.is_empty()
            && normalize_for_compare(&fc_last) == normalize_for_compare(&ref_last);

        if first_ok && last_ok {
            exact_match_pages += 1;
        } else if first_drift_page.is_none() {
            first_drift_page = Some(pnum);
        }

        if pnum == 42 {
            page_42_matches = Some(first_ok && last_ok);
        }

        diffs.push(PageParityDiff {
            page_number: pnum,
            screenplay_first_line: fc_first,
            reference_first_line: ref_first,
            screenplay_last_line: fc_last,
            reference_last_line: ref_last,
            first_line_matches: first_ok,
            last_line_matches: last_ok,
        });
    }

    let parity_percentage = if max_pages > 0 {
        ((exact_match_pages as f64 / max_pages as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };

    let suggestion = if ref_pages.is_empty() {
        "No readable text streams found in the reference PDF (it may be scanned images). Export a text-based screenplay PDF.".to_string()
    } else if exact_match_pages == max_pages {
        "100% page-for-page parity achieved! Every single page matches the reference PDF.".to_string()
    } else if layout.pages.len() > ref_pages.len() {
        format!(
            "Screenplay produced {} pages vs {} in the reference PDF (first drift on page {}). Try decreasing char_width_pt slightly (e.g. 7.04 pt) or setting max_lines_override to 55.",
            layout.pages.len(),
            ref_pages.len(),
            first_drift_page.unwrap_or(1)
        )
    } else if layout.pages.len() < ref_pages.len() {
        format!(
            "Screenplay produced {} pages vs {} in the reference PDF (first drift on page {}). Try increasing char_width_pt slightly (e.g. 7.12 pt) or checking SpaceBefore / line count (54 lines).",
            layout.pages.len(),
            ref_pages.len(),
            first_drift_page.unwrap_or(1)
        )
    } else {
        format!(
            "Total page count matches ({} pages)! Minor boundary shift on page {}. Check orphan/widow or sentence-break rules on that page.",
            layout.pages.len(),
            first_drift_page.unwrap_or(1)
        )
    };

    Ok(CalibrationReport {
        screenplay_pages: layout.pages.len(),
        reference_pages: ref_pages.len(),
        exact_match_pages,
        page_42_matches,
        first_drift_page,
        parity_percentage,
        suggestion,
        diffs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(data).unwrap();
        enc.finish().unwrap()
    }

    #[test]
    fn zlib_rejected_streams_still_report_inflated_bytes() {
        let bomb = zlib(&vec![b'A'; 10_000]);
        let (decoded, produced) = try_zlib_decompress(&bomb, 1024);
        assert!(decoded.is_none(), "over-budget stream must be rejected");
        assert_eq!(produced, 1025, "rejected stream must still charge inflated work");

        let ok = zlib(b"BT (HELLO) Tj ET");
        let (decoded, produced) = try_zlib_decompress(&ok, 1024);
        assert_eq!(decoded.as_deref(), Some(&b"BT (HELLO) Tj ET"[..]));
        assert_eq!(produced, 16);
    }

    #[test]
    fn collect_pdf_text_streams_reports_limit_exhaustion() {
        let s1 = zlib(b"BT (PAGE ONE) Tj ET");
        let big = zlib(&vec![b'X'; 4096]);
        let s2 = zlib(b"BT (PAGE TWO) Tj ET");
        let mut pdf = Vec::new();
        for payload in [&s1, &big, &s2] {
            pdf.extend_from_slice(format!("<< /Length {} >>\nstream\n", payload.len()).as_bytes());
            pdf.extend_from_slice(payload);
            pdf.extend_from_slice(b"\nendstream\n");
        }
        // Within limits succeeds and extracts both text streams
        let (_, streams) =
            collect_pdf_text_streams_with_limits(&pdf, 10, 16_384).expect("within limits");
        assert_eq!(streams.len(), 2);

        // Stream-count cap exhausted -> Err instead of partial streams
        let err = collect_pdf_text_streams_with_limits(&pdf, 2, 16_384).unwrap_err();
        assert!(err.contains("stream count"), "unexpected err: {err}");

        // Cumulative byte budget exhausted -> Err instead of partial streams
        let err = collect_pdf_text_streams_with_limits(&pdf, 10, 2048).unwrap_err();
        assert!(err.contains("decompressed size"), "unexpected err: {err}");
    }
}
