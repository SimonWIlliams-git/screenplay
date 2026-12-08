use crate::metrics::PT_PER_INCH;
use crate::model::{Alignment, Document, ElementType, TextStyle};
use crate::paginator::{paginate, LayoutDocument, LayoutPage, LineKind, PositionedLine};
use crate::pdf_ttf::{needs_unicode_font, EmbeddedCourierFamily};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use std::io::Write;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfExportOptions {
    pub watermark_text: Option<String>,
    pub revised_pages_only: bool,
    pub include_title_page: bool,
    #[serde(default = "default_true")]
    pub include_character_highlights: bool,
    /// Optional Production Sides scene filter (e.g. "1, 4, 12-15, 42A").
    /// Exports ONLY pages containing those scenes while preserving original page numbers!
    #[serde(default)]
    pub sides_scenes: Option<String>,
    /// Optional Production Sides character filter (e.g. "ELENA").
    /// Exports ONLY pages where that character speaks!
    #[serde(default)]
    pub sides_character: Option<String>,
    /// Embed TrueType Courier Prime / Courier New font as PDF Type0 CIDFont (Identity-H + ToUnicode)
    /// for portable typography and full Unicode support (Greek, Cyrillic, Polish, etc.).
    /// Automatically activated if the script contains any non-WinAnsi Unicode characters!
    #[serde(default)]
    pub embed_unicode_font: bool,
    /// Optional single revision set ID filter (e.g. export ONLY Pink Rev. pages!).
    #[serde(default)]
    pub revision_set_id: Option<u32>,
    /// Render revised lines and right-margin revision marks (`*`) using their Revision Set's
    /// ink color (`RevisionSet.color_hex`) instead of black.
    #[serde(default)]
    pub color_revision_text: bool,
}

fn default_true() -> bool {
    true
}

impl Default for PdfExportOptions {
    fn default() -> Self {
        Self {
            watermark_text: None,
            revised_pages_only: false,
            include_title_page: true,
            include_character_highlights: true,
            sides_scenes: None,
            sides_character: None,
            embed_unicode_font: false,
            revision_set_id: None,
            color_revision_text: false,
        }
    }
}

#[allow(clippy::large_enum_variant)]
enum PdfTextEncoder {
    WinAnsi,
    TrueType(EmbeddedCourierFamily),
}

impl PdfTextEncoder {
    fn encode(&mut self, face_idx: usize, text: &str) -> String {
        let mut out = String::with_capacity(text.len() + 8);
        self.encode_into(face_idx, text, &mut out);
        out
    }

    fn encode_into(&mut self, face_idx: usize, text: &str, out: &mut String) {
        match self {
            Self::WinAnsi => {
                out.push('(');
                escape_pdf_winansi_into(text, out);
                out.push(')');
            }
            Self::TrueType(fam) => fam.encode_hex_into(face_idx, text, out),
        }
    }
}

fn layout_needs_unicode(doc: &Document, layout: &LayoutDocument, watermark: Option<&str>) -> bool {
    if watermark
        .map(|w| needs_unicode_font(w) || needs_unicode_font(&w.to_uppercase()))
        .unwrap_or(false)
    {
        return true;
    }
    if needs_unicode_font(&doc.title_page.title)
        || needs_unicode_font(&doc.title_page.title.to_uppercase())
        || needs_unicode_font(&doc.title_page.author)
        || needs_unicode_font(&doc.title_page.credit)
        || needs_unicode_font(&doc.title_page.source)
        || needs_unicode_font(&doc.title_page.draft_date)
        || needs_unicode_font(&doc.title_page.contact)
        || needs_unicode_font(&doc.title_page.copyright)
    {
        return true;
    }
    layout.pages.iter().any(|p| {
        needs_unicode_font(&p.header_left)
            || needs_unicode_font(&p.header_center)
            || needs_unicode_font(&p.header_right)
            || needs_unicode_font(&p.footer_text)
            || p.lines.iter().any(|l| {
                needs_unicode_font(&l.text)
                    || l.scene_number
                        .as_deref()
                        .map(needs_unicode_font)
                        .unwrap_or(false)
                    || l.revision_mark
                        .as_deref()
                        .map(needs_unicode_font)
                        .unwrap_or(false)
            })
    })
}

fn allocate_unique_pdf_filename(
    base_stem: &str,
    used_filenames: &mut std::collections::HashSet<String>,
) -> String {
    let first = format!("{base_stem}.pdf");
    if used_filenames.insert(first.to_lowercase()) {
        return first;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base_stem} ({n}).pdf");
        if used_filenames.insert(candidate.to_lowercase()) {
            return candidate;
        }
        n += 1;
    }
}

/// Render a `Document` directly into a deterministic, cinema-standard PDF 1.4 byte buffer.
/// Every single glyph is positioned from `LayoutDocument`'s exact `(x_pt, y_pt)` grid —
/// completely independent of browser/WebView/OS layout engines.
pub fn export_pdf(doc: &Document) -> Vec<u8> {
    let layout = paginate(doc);
    export_pdf_from_layout(doc, &layout)
}

pub fn export_pdf_from_layout(doc: &Document, layout: &LayoutDocument) -> Vec<u8> {
    export_pdf_with_options(doc, layout, &PdfExportOptions::default())
}

/// Format an individual recipient's anti-leak diagonal watermark string from a template
/// (e.g. `"CONFIDENTIAL — {NAME}"`) and optional date stamp.
pub fn format_batch_watermark(template: &str, recipient: &str, date_stamp: Option<&str>) -> String {
    let rec = recipient.trim();
    let tpl = template.trim();
    let mut base = if tpl.is_empty() {
        rec.to_string()
    } else if tpl.contains("{NAME}") {
        tpl.replace("{NAME}", rec)
    } else if tpl.contains("{name}") {
        tpl.replace("{name}", rec)
    } else {
        format!("{tpl} - {rec}")
    };
    if let Some(d) = date_stamp.map(str::trim).filter(|s| !s.is_empty()) {
        base.push_str(" (");
        base.push_str(d);
        base.push(')');
    }
    base
}

/// Sanitize a script title or recipient name into a safe cross-platform filename stem
/// (immune to path traversal, forbidden Windows characters, and reserved DOS device names).
pub fn sanitize_pdf_filename_stem(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.trim().chars() {
        let mapped = match ch {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        };
        if mapped.is_whitespace() {
            if !prev_space && !cleaned.is_empty() {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(mapped);
            prev_space = false;
        }
    }
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let capped: String = trimmed.chars().take(64).collect();
    let stem = capped.trim().trim_matches('.').trim();
    if stem.is_empty() {
        return "Recipient".to_string();
    }
    let upper = stem.to_ascii_uppercase();
    let base_prefix = upper.split('.').next().unwrap_or(upper.as_str());
    let is_win_reserved = matches!(
        base_prefix,
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if is_win_reserved {
        format!("{stem}_copy")
    } else {
        stem.to_string()
    }
}

/// Stream individually watermarked PDFs one-by-one via `on_file` (Anti-Leak Batch PDF export
/// for cast, producers, and crew).
///
/// Pre-encodes and Flate-compresses all page body streams, WGA revision page-color backgrounds,
/// and embedded TrueType font subsets **once** for the entire batch, then composes each
/// recipient's PDF via PDF 1.4 `/Contents [bg? wm_id body_id]` arrays so only one ~150-byte
/// watermark stream is compressed per recipient (25×–60× faster and constant memory).
pub fn export_batch_watermarked_pdfs_with<E, F>(
    doc: &Document,
    layout: &LayoutDocument,
    recipients: &[String],
    watermark_template: &str,
    date_stamp: Option<&str>,
    base_options: &PdfExportOptions,
    mut on_file: F,
) -> Result<usize, E>
where
    F: FnMut(String, Vec<u8>) -> Result<(), E>,
{
    let title_stem = {
        let raw_title = doc.title_page.title.trim();
        if raw_title.is_empty() {
            "Screenplay".to_string()
        } else {
            sanitize_pdf_filename_stem(raw_title)
        }
    };

    let mut used_filenames: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut jobs: Vec<(String, String)> = Vec::new();

    for raw_rec in recipients {
        let rec = raw_rec.trim();
        if rec.is_empty() {
            continue;
        }
        let rec_stem = sanitize_pdf_filename_stem(rec);
        let base_stem = format!("{title_stem} - {rec_stem}");
        let filename = allocate_unique_pdf_filename(&base_stem, &mut used_filenames);
        let wm = format_batch_watermark(watermark_template, rec, date_stamp);
        jobs.push((filename, wm));
    }

    if jobs.is_empty() {
        return Ok(0);
    }

    let use_ttf = base_options.embed_unicode_font
        || layout_needs_unicode(doc, layout, None)
        || jobs
            .iter()
            .any(|(_, wm)| needs_unicode_font(wm) || needs_unicode_font(&wm.to_uppercase()));

    let mut encoder = if use_ttf {
        let title_upper = doc.title_page.title.to_uppercase();
        let tp_chars = doc
            .title_page
            .title
            .chars()
            .chain(title_upper.chars())
            .chain(doc.title_page.credit.chars())
            .chain(doc.title_page.author.chars())
            .chain(doc.title_page.source.chars())
            .chain(doc.title_page.draft_date.chars())
            .chain(doc.title_page.contact.chars())
            .chain(doc.title_page.copyright.chars());
        let wm_upper_chars: Vec<char> = jobs
            .iter()
            .flat_map(|(_, wm)| wm.to_uppercase().chars().collect::<Vec<_>>())
            .collect();
        let doc_chars = layout
            .pages
            .iter()
            .flat_map(|p| {
                p.header_left
                    .chars()
                    .chain(p.header_center.chars())
                    .chain(p.header_right.chars())
                    .chain(p.footer_text.chars())
                    .chain(p.lines.iter().flat_map(|l| {
                        l.text
                            .chars()
                            .chain(l.scene_number.as_deref().unwrap_or("").chars())
                            .chain(l.revision_mark.as_deref().unwrap_or("").chars())
                    }))
            })
            .chain(tp_chars)
            .chain(wm_upper_chars);
        match EmbeddedCourierFamily::load_for_chars(doc_chars) {
            Some(fam) => PdfTextEncoder::TrueType(fam),
            None => PdfTextEncoder::WinAnsi,
        }
    } else {
        PdfTextEncoder::WinAnsi
    };

    let sides_page_filter = compute_sides_page_indices(doc, layout, base_options);
    let is_sides = sides_page_filter.is_some();

    // Pre-build all page body streams once (without watermark or bg tint; both are layered via /Contents array)
    let mut pages_spec: Vec<(Option<String>, String)> = Vec::new();
    if base_options.include_title_page
        && doc.title_page.enabled
        && !base_options.revised_pages_only
        && base_options.revision_set_id.is_none()
        && !is_sides
    {
        pages_spec.push((
            None,
            build_title_page_stream(doc, layout, None, &mut encoder),
        ));
    }

    for (page_idx, page) in layout.pages.iter().enumerate() {
        if let Some(target_rev) = base_options.revision_set_id {
            if !page.revision_ids.contains(&target_rev) {
                continue;
            }
        } else if base_options.revised_pages_only && !page.has_revisions {
            continue;
        }
        if let Some(allowed) = &sides_page_filter {
            if !allowed.contains(&page_idx) {
                continue;
            }
        }
        let bg_hex = if page.page_color_hex != "#FFFFFF" {
            Some(page.page_color_hex.clone())
        } else {
            None
        };
        pages_spec.push((
            bg_hex,
            build_script_page_stream(
                doc,
                layout,
                page.as_ref(),
                None,
                base_options.include_character_highlights,
                base_options.color_revision_text,
                false,
                &mut encoder,
            ),
        ));
    }

    if pages_spec.is_empty() {
        if let Some(first_page) = layout.pages.first() {
            let bg_hex = if first_page.page_color_hex != "#FFFFFF" {
                Some(first_page.page_color_hex.clone())
            } else {
                None
            };
            pages_spec.push((
                bg_hex,
                build_script_page_stream(
                    doc,
                    layout,
                    first_page.as_ref(),
                    None,
                    base_options.include_character_highlights,
                    base_options.color_revision_text,
                    false,
                    &mut encoder,
                ),
            ));
        }
    }

    // Encode every recipient's watermark string BEFORE subsetting TrueType fonts so all glyphs
    // used by any recipient watermark are included in the shared Bold subset.
    let w = layout.page_width_pt;
    let h = layout.page_height_pt;
    let mut wm_streams: Vec<String> = Vec::with_capacity(jobs.len());
    for (_, wm_text) in &jobs {
        let mut s = String::new();
        let trimmed = wm_text.trim();
        if !trimmed.is_empty() {
            push_watermark(&mut s, trimmed, w, h, &mut encoder);
        }
        wm_streams.push(s);
    }

    // Build shared template PDF once (Catalog, Pages, Fonts, bg rects, compressed body streams, Page dicts)
    let mut base_pdf = PdfBuilder::new();
    let f_regular = 3usize;
    let f_bold = 4usize;
    let f_italic = 5usize;
    let f_bold_italic = 6usize;

    base_pdf.set_object(1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    base_pdf.set_object(2, Vec::new());
    install_fonts(
        &mut base_pdf,
        &encoder,
        [f_regular, f_bold, f_italic, f_bold_italic],
    );

    let mut bg_objs: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut page_content_refs: Vec<(Option<usize>, usize)> = Vec::with_capacity(pages_spec.len());

    for (bg_hex_opt, body_text) in pages_spec {
        let bg_id_opt = bg_hex_opt.and_then(|hex| {
            if let Some(&existing) = bg_objs.get(&hex) {
                return Some(existing);
            }
            let (r, g, b) = parse_hex_rgb(&hex)?;
            let bg_stream = format!(
                "q {:.3} {:.3} {:.3} rg 0 0 {:.2} {:.2} re f Q\n",
                r, g, b, w, h
            );
            let id = base_pdf.push_object(compress_pdf_stream(bg_stream.as_bytes()));
            bg_objs.insert(hex, id);
            Some(id)
        });
        let body_id = base_pdf.push_object(compress_pdf_stream(body_text.as_bytes()));
        page_content_refs.push((bg_id_opt, body_id));
    }

    // Single per-recipient watermark stream object shared by every page in that recipient's PDF
    let wm_id = base_pdf.push_object(Vec::new());

    let mut page_ids: Vec<usize> = Vec::with_capacity(page_content_refs.len());
    for (bg_id_opt, body_id) in page_content_refs {
        let contents_entry = match bg_id_opt {
            Some(bg_id) => format!("[{} 0 R {} 0 R {} 0 R]", bg_id, wm_id, body_id),
            None => format!("[{} 0 R {} 0 R]", wm_id, body_id),
        };
        let page_dict = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 {} 0 R /F2 {} 0 R /F3 {} 0 R /F4 {} 0 R >> >> /Contents {} >>",
            w, h, f_regular, f_bold, f_italic, f_bold_italic, contents_entry
        );
        page_ids.push(base_pdf.push_object(page_dict.into_bytes()));
    }

    let kids: String = page_ids
        .iter()
        .map(|id| format!("{} 0 R", id))
        .collect::<Vec<_>>()
        .join(" ");
    let pages_dict = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids,
        page_ids.len()
    );
    base_pdf.set_object(2, pages_dict.into_bytes());

    let mut written = 0usize;
    for ((filename, _), wm_stream) in jobs.into_iter().zip(wm_streams) {
        let wm_obj = compress_pdf_stream(wm_stream.as_bytes());
        let pdf_bytes = base_pdf.finish_with_override(wm_id, &wm_obj);
        on_file(filename, pdf_bytes)?;
        written += 1;
    }

    Ok(written)
}

/// Generate one individually watermarked PDF per recipient (Anti-Leak Batch PDF export for
/// cast, producers, and crew), reusing the exact pre-computed `LayoutDocument` so every copy
/// has bit-identical pagination. Returns `(filename, pdf_bytes)` pairs with deduplicated names.
pub fn build_batch_watermarked_pdfs(
    doc: &Document,
    layout: &LayoutDocument,
    recipients: &[String],
    watermark_template: &str,
    date_stamp: Option<&str>,
    base_options: &PdfExportOptions,
) -> Vec<(String, Vec<u8>)> {
    let mut results = Vec::new();
    let _ = export_batch_watermarked_pdfs_with::<std::convert::Infallible, _>(
        doc,
        layout,
        recipients,
        watermark_template,
        date_stamp,
        base_options,
        |filename, pdf_bytes| {
            results.push((filename, pdf_bytes));
            Ok(())
        },
    );
    results
}

/// Summary metadata for one actor's generated Production Sides PDF.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CastSideSummary {
    pub character: String,
    pub filename: String,
    pub page_count: usize,
    pub page_labels: Vec<String>,
}

/// Extract all speaking characters present in a paginated `LayoutDocument`, ordered by
/// descending appearance count (leads first), then alphabetically.
/// Groups consecutive wrapped `Character` lines sharing a `paragraph_id` so multi-line
/// cues (e.g. narrow Dual Dialogue columns) are never split into bogus character names.
pub fn speaking_characters_in_layout(layout: &LayoutDocument) -> Vec<String> {
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut cur_para_id: Option<String> = None;
    let mut cur_buf = String::new();

    let flush = |counts: &mut std::collections::HashMap<String, usize>,
                 cur_para_id: &mut Option<String>,
                 cur_buf: &mut String| {
        if cur_para_id.take().is_some() {
            let name = base_speaker_name(cur_buf);
            if !name.is_empty() {
                *counts.entry(name).or_insert(0) += 1;
            }
            cur_buf.clear();
        }
    };

    for pg in &layout.pages {
        for ln in &pg.lines {
            if ln.kind == LineKind::DialogueContdHeader {
                flush(&mut counts, &mut cur_para_id, &mut cur_buf);
                let name = base_speaker_name(&ln.text);
                if !name.is_empty() {
                    *counts.entry(name).or_insert(0) += 1;
                }
                continue;
            }
            let is_char_line = matches!(
                ln.kind,
                LineKind::Content | LineKind::DualDialogueLeft | LineKind::DualDialogueRight
            ) && ln.element_type == ElementType::Character;
            if is_char_line {
                let key = format!("{}:{:?}", ln.paragraph_id, ln.kind);
                if cur_para_id.as_deref() == Some(key.as_str()) {
                    if !cur_buf.is_empty() {
                        cur_buf.push(' ');
                    }
                    cur_buf.push_str(ln.text.trim());
                } else {
                    flush(&mut counts, &mut cur_para_id, &mut cur_buf);
                    cur_para_id = Some(key);
                    cur_buf.push_str(ln.text.trim());
                }
            } else {
                flush(&mut counts, &mut cur_para_id, &mut cur_buf);
            }
        }
        flush(&mut counts, &mut cur_para_id, &mut cur_buf);
    }

    let mut list: Vec<(String, usize)> = counts.into_iter().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    list.into_iter().map(|(name, _)| name).collect()
}

/// Stream one Production Sides PDF per cast member via `on_file(filename, pdf_bytes)`.
///
/// - If `characters` is empty, automatically targets every speaking character in `layout`.
/// - Honors `base_options.sides_scenes` (shooting-day filter) so actors absent from those scenes
///   are cleanly skipped rather than producing empty PDFs.
/// - Preserves original screenplay page numbers (`42`, `42A`) on every exported page.
/// - Optionally applies a per-actor anti-leak watermark (`watermark_template`, e.g.
///   `"SIDES — {NAME}"`) and optionally highlights each actor's own dialogue in warm yellow.
/// - Shares pre-built & pre-compressed base page streams, deduplicated background tints, and
///   once-subsetted TrueType fonts across the entire cast (zero `doc.clone()`, 5×–15× faster!).
#[allow(clippy::too_many_arguments)]
pub fn export_batch_cast_sides_with<E, F>(
    doc: &Document,
    layout: &LayoutDocument,
    characters: &[String],
    watermark_template: Option<&str>,
    date_stamp: Option<&str>,
    highlight_actor_dialogue: bool,
    base_options: &PdfExportOptions,
    mut on_file: F,
) -> Result<Vec<CastSideSummary>, E>
where
    F: FnMut(String, Vec<u8>) -> Result<(), E>,
{
    use std::collections::{BTreeSet, HashMap, HashSet};
    use std::fmt::Write as _;

    let title_stem = {
        let raw_title = doc.title_page.title.trim();
        if raw_title.is_empty() {
            "Screenplay".to_string()
        } else {
            sanitize_pdf_filename_stem(raw_title)
        }
    };

    let raw_list: Vec<String> = if characters.is_empty() {
        speaking_characters_in_layout(layout)
    } else {
        characters.to_vec()
    };

    let mut seen_chars: HashSet<String> = HashSet::new();
    let mut target_chars: Vec<String> = Vec::new();
    for raw_char in raw_list {
        let norm_char = base_speaker_name(&raw_char);
        if !norm_char.is_empty() && seen_chars.insert(norm_char.clone()) {
            target_chars.push(norm_char);
        }
    }
    if target_chars.is_empty() {
        return Ok(Vec::new());
    }

    // Precompute optional sides_scenes block ranges once
    let scene_block_ranges: Option<Vec<(usize, usize)>> = base_options
        .sides_scenes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|raw| {
            let mut wanted: HashSet<String> = HashSet::new();
            for tok in raw.split([',', ';']) {
                let t = tok.trim().to_uppercase();
                if t.is_empty() {
                    continue;
                }
                if let Some((a, b)) = t.split_once('-') {
                    if let (Ok(start), Ok(end)) =
                        (a.trim().parse::<usize>(), b.trim().parse::<usize>())
                    {
                        let (lo, hi) = if start <= end {
                            (start, end)
                        } else {
                            (end, start)
                        };
                        for n in lo..=hi.min(lo.saturating_add(500)) {
                            wanted.insert(n.to_string());
                        }
                        continue;
                    }
                }
                wanted.insert(t);
            }
            let mut block_ranges: Vec<(usize, usize)> = Vec::new();
            for (si, sc) in layout.scenes.iter().enumerate() {
                if wanted.contains(&sc.number.to_uppercase()) {
                    let end_blk = layout
                        .scenes
                        .get(si + 1)
                        .map(|ns| ns.block_index)
                        .unwrap_or(usize::MAX);
                    block_ranges.push((sc.block_index, end_blk));
                }
            }
            block_ranges
        });

    // Single pass over revision-eligible pages:
    // 1. Resolve each line's speaker once (cached per (block_index, kind)).
    // 2. Map every requested character -> sorted page indices where they speak in matching scenes.
    // 3. When `highlight_actor_dialogue`, build compact per-(page_idx, speaker) yellow rect streams.
    let w = layout.page_width_pt;
    let h = layout.page_height_pt;
    let cw = layout.char_width_pt;
    let (hl_r, hl_g, hl_b) = parse_hex_rgb("#FDE68A").unwrap_or((0.992, 0.902, 0.541));

    let mut char_to_pages: HashMap<String, Vec<usize>> = HashMap::new();
    let mut actor_hl_streams: HashMap<(usize, String), String> = HashMap::new();

    for (pidx, pg) in layout.pages.iter().enumerate() {
        if let Some(target_rev) = base_options.revision_set_id {
            if !pg.revision_ids.contains(&target_rev) {
                continue;
            }
        } else if base_options.revised_pages_only && !pg.has_revisions {
            continue;
        }

        let mut last_key: Option<(usize, LineKind)> = None;
        let mut last_speaker: Option<String> = None;

        for ln in &pg.lines {
            let key = (ln.block_index, ln.kind.clone());
            if last_key.as_ref() != Some(&key) {
                last_speaker = resolve_line_speaker(doc, ln);
                last_key = Some(key);
            }
            let Some(speaker) = last_speaker.as_deref() else {
                continue;
            };
            if !seen_chars.contains(speaker) {
                continue;
            }

            let in_scene = match &scene_block_ranges {
                Some(ranges) => {
                    matches!(
                        ln.kind,
                        LineKind::Content
                            | LineKind::DualDialogueLeft
                            | LineKind::DualDialogueRight
                            | LineKind::DialogueContdHeader
                    ) && ranges
                        .iter()
                        .any(|&(lo, hi)| ln.block_index >= lo && ln.block_index < hi)
                }
                None => true,
            };
            if in_scene {
                let entry = char_to_pages.entry(speaker.to_string()).or_default();
                if entry.last() != Some(&pidx) {
                    entry.push(pidx);
                }
            }

            if highlight_actor_dialogue
                && matches!(
                    ln.element_type,
                    ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
                )
                && ln.kind != LineKind::DialogueMore
            {
                let baseline_y = h - ln.y_pt - 10.0;
                let text_w = ln.text.chars().count() as f64 * cw;
                let start_x = match ln.alignment {
                    Alignment::Left | Alignment::Full => ln.x_pt,
                    Alignment::Center => ln.x_pt + ((ln.width_pt - text_w) / 2.0).max(0.0),
                    Alignment::Right => ln.x_pt + (ln.width_pt - text_w).max(0.0),
                };
                let hl = actor_hl_streams
                    .entry((pidx, speaker.to_string()))
                    .or_default();
                let _ = writeln!(
                    hl,
                    "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q",
                    hl_r,
                    hl_g,
                    hl_b,
                    start_x - 3.0,
                    baseline_y - 2.5,
                    text_w.max(24.0) + 6.0,
                    layout.line_height_pt
                );
            }
        }
    }

    // Build actor jobs & collect the union of all referenced page indices
    let wm_tpl = watermark_template.map(str::trim).filter(|t| !t.is_empty());
    let mut used_filenames: HashSet<String> = HashSet::new();
    let mut actor_jobs: Vec<(String, String, Vec<usize>, Option<String>)> = Vec::new();
    let mut referenced_pages: BTreeSet<usize> = BTreeSet::new();

    for norm_char in target_chars {
        let Some(pages_for_char) = char_to_pages.remove(&norm_char) else {
            continue;
        };
        if pages_for_char.is_empty() {
            continue;
        }
        for &pidx in &pages_for_char {
            referenced_pages.insert(pidx);
        }
        let char_stem = sanitize_pdf_filename_stem(&norm_char);
        let base_stem = format!("{title_stem} - SIDES - {char_stem}");
        let filename = allocate_unique_pdf_filename(&base_stem, &mut used_filenames);
        let wm = wm_tpl.map(|tpl| format_batch_watermark(tpl, &norm_char, date_stamp));
        actor_jobs.push((norm_char, filename, pages_for_char, wm));
    }

    if actor_jobs.is_empty() {
        return Ok(Vec::new());
    }

    // Determine TrueType font requirement ONCE over only referenced pages + actor watermarks
    let use_ttf = base_options.embed_unicode_font
        || actor_jobs.iter().any(|(_, _, _, wm)| {
            wm.as_deref()
                .map(|w| needs_unicode_font(w) || needs_unicode_font(&w.to_uppercase()))
                .unwrap_or(false)
        })
        || referenced_pages.iter().any(|&pidx| {
            let p = &layout.pages[pidx];
            needs_unicode_font(&p.header_left)
                || needs_unicode_font(&p.header_center)
                || needs_unicode_font(&p.header_right)
                || needs_unicode_font(&p.footer_text)
                || p.lines.iter().any(|l| {
                    needs_unicode_font(&l.text)
                        || l.scene_number
                            .as_deref()
                            .map(needs_unicode_font)
                            .unwrap_or(false)
                        || l.revision_mark
                            .as_deref()
                            .map(needs_unicode_font)
                            .unwrap_or(false)
                })
        });

    let mut encoder = if use_ttf {
        let wm_chars: Vec<char> = actor_jobs
            .iter()
            .filter_map(|(_, _, _, wm)| wm.as_deref())
            .flat_map(|w| w.to_uppercase().chars().collect::<Vec<_>>())
            .collect();
        let page_chars = referenced_pages
            .iter()
            .flat_map(|&pidx| {
                let p = &layout.pages[pidx];
                p.header_left
                    .chars()
                    .chain(p.header_center.chars())
                    .chain(p.header_right.chars())
                    .chain(p.footer_text.chars())
                    .chain(p.lines.iter().flat_map(|l| {
                        l.text
                            .chars()
                            .chain(l.scene_number.as_deref().unwrap_or("").chars())
                            .chain(l.revision_mark.as_deref().unwrap_or("").chars())
                    }))
            })
            .chain(wm_chars);
        match EmbeddedCourierFamily::load_for_chars(page_chars) {
            Some(fam) => PdfTextEncoder::TrueType(fam),
            None => PdfTextEncoder::WinAnsi,
        }
    } else {
        PdfTextEncoder::WinAnsi
    };

    // Pre-build & compress each referenced page body stream ONCE (bg tint and per-actor yellow
    // highlight are layered cleanly via PDF /Contents [bg? hl? wm? body]).
    let include_doc_highlights =
        !highlight_actor_dialogue && base_options.include_character_highlights;
    let mut compressed_bodies: HashMap<usize, Vec<u8>> =
        HashMap::with_capacity(referenced_pages.len());
    let mut compressed_bgs: HashMap<String, Vec<u8>> = HashMap::new();

    for &pidx in &referenced_pages {
        let page = &layout.pages[pidx];
        if page.page_color_hex != "#FFFFFF" && !compressed_bgs.contains_key(&page.page_color_hex) {
            if let Some((r, g, b)) = parse_hex_rgb(&page.page_color_hex) {
                let bg_stream = format!(
                    "q {:.3} {:.3} {:.3} rg 0 0 {:.2} {:.2} re f Q\n",
                    r, g, b, w, h
                );
                compressed_bgs.insert(
                    page.page_color_hex.clone(),
                    compress_pdf_stream(bg_stream.as_bytes()),
                );
            }
        }
        let body_text = build_script_page_stream(
            doc,
            layout,
            page.as_ref(),
            None,
            include_doc_highlights,
            base_options.color_revision_text,
            false,
            &mut encoder,
        );
        compressed_bodies.insert(pidx, compress_pdf_stream(body_text.as_bytes()));
    }

    // Encode all actor watermarks BEFORE subsetting TrueType fonts so all watermark glyphs exist in the Bold subset
    let mut compressed_wms: Vec<Option<Vec<u8>>> = Vec::with_capacity(actor_jobs.len());
    for (_, _, _, wm_opt) in &actor_jobs {
        if let Some(wm_text) = wm_opt.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            let mut s = String::new();
            push_watermark(&mut s, wm_text, w, h, &mut encoder);
            compressed_wms.push(Some(compress_pdf_stream(s.as_bytes())));
        } else {
            compressed_wms.push(None);
        }
    }

    // Build shared font template objects ONCE (subsetted & compressed TrueType fonts or Base-14 Courier)
    let f_regular = 3usize;
    let f_bold = 4usize;
    let f_italic = 5usize;
    let f_bold_italic = 6usize;
    let mut font_template = PdfBuilder::new();
    font_template.set_object(1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    font_template.set_object(2, Vec::new());
    install_fonts(
        &mut font_template,
        &encoder,
        [f_regular, f_bold, f_italic, f_bold_italic],
    );

    let mut summaries: Vec<CastSideSummary> = Vec::with_capacity(actor_jobs.len());

    for ((norm_char, filename, pages_for_char, _), wm_obj_opt) in
        actor_jobs.into_iter().zip(compressed_wms)
    {
        let mut pdf = PdfBuilder {
            objects: font_template.objects.clone(),
        };
        let wm_id_opt = wm_obj_opt.map(|wm_obj| pdf.push_object(wm_obj));
        let mut bg_id_map: HashMap<&str, usize> = HashMap::new();
        let mut page_ids: Vec<usize> = Vec::with_capacity(pages_for_char.len());
        let mut page_labels: Vec<String> = Vec::with_capacity(pages_for_char.len());

        for &pidx in &pages_for_char {
            let page = &layout.pages[pidx];
            page_labels.push(page.label.clone());

            let mut layers: Vec<usize> = Vec::with_capacity(4);
            if page.page_color_hex != "#FFFFFF" {
                if let Some(&existing_bg_id) = bg_id_map.get(page.page_color_hex.as_str()) {
                    layers.push(existing_bg_id);
                } else if let Some(bg_bytes) = compressed_bgs.get(&page.page_color_hex) {
                    let bg_id = pdf.push_object(bg_bytes.clone());
                    bg_id_map.insert(page.page_color_hex.as_str(), bg_id);
                    layers.push(bg_id);
                }
            }
            if highlight_actor_dialogue {
                if let Some(hl_text) = actor_hl_streams.get(&(pidx, norm_char.clone())) {
                    if !hl_text.is_empty() {
                        layers.push(pdf.push_object(compress_pdf_stream(hl_text.as_bytes())));
                    }
                }
            }
            if let Some(wm_id) = wm_id_opt {
                layers.push(wm_id);
            }
            if let Some(body_bytes) = compressed_bodies.get(&pidx) {
                layers.push(pdf.push_object(body_bytes.clone()));
            }

            let contents_entry = if layers.len() == 1 {
                format!("{} 0 R", layers[0])
            } else {
                let joined = layers
                    .iter()
                    .map(|id| format!("{} 0 R", id))
                    .collect::<Vec<_>>()
                    .join(" ");
                format!("[{}]", joined)
            };
            let page_dict = format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 {} 0 R /F2 {} 0 R /F3 {} 0 R /F4 {} 0 R >> >> /Contents {} >>",
                w, h, f_regular, f_bold, f_italic, f_bold_italic, contents_entry
            );
            page_ids.push(pdf.push_object(page_dict.into_bytes()));
        }

        let kids: String = page_ids
            .iter()
            .map(|id| format!("{} 0 R", id))
            .collect::<Vec<_>>()
            .join(" ");
        let pages_dict = format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids,
            page_ids.len()
        );
        pdf.set_object(2, pages_dict.into_bytes());

        let pdf_bytes = pdf.finish();
        on_file(filename.clone(), pdf_bytes)?;
        summaries.push(CastSideSummary {
            character: norm_char,
            filename,
            page_count: page_labels.len(),
            page_labels,
        });
    }

    Ok(summaries)
}

pub fn export_pdf_with_options(
    doc: &Document,
    layout: &LayoutDocument,
    options: &PdfExportOptions,
) -> Vec<u8> {
    let mut pdf = PdfBuilder::new();

    // Reserve standard Font objects (IDs 3, 4, 5, 6)
    // Obj 1 = Catalog, Obj 2 = Pages, Obj 3..6 = Fonts
    let f_regular = 3usize;
    let f_bold = 4usize;
    let f_italic = 5usize;
    let f_bold_italic = 6usize;

    let mut page_streams: Vec<String> = Vec::new();
    let watermark = options
        .watermark_text
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());

    let use_ttf = options.embed_unicode_font || layout_needs_unicode(doc, layout, watermark);
    let mut encoder = if use_ttf {
        let title_upper = doc.title_page.title.to_uppercase();
        let wm_upper = watermark.map(str::to_uppercase);
        let tp_chars = doc
            .title_page
            .title
            .chars()
            .chain(title_upper.chars())
            .chain(doc.title_page.credit.chars())
            .chain(doc.title_page.author.chars())
            .chain(doc.title_page.source.chars())
            .chain(doc.title_page.draft_date.chars())
            .chain(doc.title_page.contact.chars())
            .chain(doc.title_page.copyright.chars());
        let doc_chars = layout
            .pages
            .iter()
            .flat_map(|p| {
                p.header_left
                    .chars()
                    .chain(p.header_center.chars())
                    .chain(p.header_right.chars())
                    .chain(p.footer_text.chars())
                    .chain(p.lines.iter().flat_map(|l| {
                        l.text
                            .chars()
                            .chain(l.scene_number.as_deref().unwrap_or("").chars())
                            .chain(l.revision_mark.as_deref().unwrap_or("").chars())
                    }))
            })
            .chain(tp_chars)
            .chain(watermark.into_iter().flat_map(|w| w.chars()))
            .chain(wm_upper.as_deref().into_iter().flat_map(|w| w.chars()));
        match EmbeddedCourierFamily::load_for_chars(doc_chars) {
            Some(fam) => PdfTextEncoder::TrueType(fam),
            None => PdfTextEncoder::WinAnsi,
        }
    } else {
        PdfTextEncoder::WinAnsi
    };

    let sides_page_filter = compute_sides_page_indices(doc, layout, options);
    let is_sides = sides_page_filter.is_some();

    // Optional Title Page
    if options.include_title_page
        && doc.title_page.enabled
        && !options.revised_pages_only
        && options.revision_set_id.is_none()
        && !is_sides
    {
        page_streams.push(build_title_page_stream(
            doc,
            layout,
            watermark,
            &mut encoder,
        ));
    }

    // Script pages (optionally filtered to Revised Pages Only, single Revision Color, or Production Sides!)
    for (page_idx, page) in layout.pages.iter().enumerate() {
        if let Some(target_rev) = options.revision_set_id {
            if !page.revision_ids.contains(&target_rev) {
                continue;
            }
        } else if options.revised_pages_only && !page.has_revisions {
            continue;
        }
        if let Some(allowed) = &sides_page_filter {
            if !allowed.contains(&page_idx) {
                continue;
            }
        }
        page_streams.push(build_script_page_stream(
            doc,
            layout,
            page.as_ref(),
            watermark,
            options.include_character_highlights,
            options.color_revision_text,
            true,
            &mut encoder,
        ));
    }
    // Never output a 0-page invalid PDF when revised_pages_only has no matching pages
    if page_streams.is_empty() {
        if let Some(first_page) = layout.pages.first() {
            page_streams.push(build_script_page_stream(
                doc,
                layout,
                first_page.as_ref(),
                watermark,
                options.include_character_highlights,
                options.color_revision_text,
                true,
                &mut encoder,
            ));
        }
    }

    // Build objects cleanly
    // Object 1: Catalog
    // Object 2: Pages (placeholder, filled once we know page object IDs)
    pdf.set_object(1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    pdf.set_object(2, Vec::new());

    install_fonts(
        &mut pdf,
        &encoder,
        [f_regular, f_bold, f_italic, f_bold_italic],
    );

    let mut page_ids: Vec<usize> = Vec::new();
    let w = layout.page_width_pt;
    let h = layout.page_height_pt;

    for stream_text in page_streams {
        let content_id = pdf.push_object(compress_pdf_stream(stream_text.as_bytes()));
        let page_dict = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 {} 0 R /F2 {} 0 R /F3 {} 0 R /F4 {} 0 R >> >> /Contents {} 0 R >>",
            w, h, f_regular, f_bold, f_italic, f_bold_italic, content_id
        );
        let page_id = pdf.push_object(page_dict.into_bytes());
        page_ids.push(page_id);
    }

    let kids: String = page_ids
        .iter()
        .map(|id| format!("{} 0 R", id))
        .collect::<Vec<_>>()
        .join(" ");
    let pages_dict = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids,
        page_ids.len()
    );
    pdf.set_object(2, pages_dict.into_bytes());

    pdf.finish()
}

fn compress_pdf_stream(raw: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(raw).ok();
    let compressed = encoder.finish().unwrap_or_else(|_| raw.to_vec());
    let mut content_obj = Vec::with_capacity(compressed.len() + 64);
    write!(
        &mut content_obj,
        "<< /Length {} /Filter /FlateDecode >>\nstream\n",
        compressed.len()
    )
    .ok();
    content_obj.extend_from_slice(&compressed);
    content_obj.extend_from_slice(b"\nendstream");
    content_obj
}

fn install_fonts(pdf: &mut PdfBuilder, encoder: &PdfTextEncoder, font_obj_ids: [usize; 4]) {
    let base14_names = [
        "Courier",
        "Courier-Bold",
        "Courier-Oblique",
        "Courier-BoldOblique",
    ];
    match encoder {
        PdfTextEncoder::WinAnsi => {
            for i in 0..4 {
                pdf.set_object(
                    font_obj_ids[i],
                    format!(
                        "<< /Type /Font /Subtype /Type1 /BaseFont /{} /Encoding /WinAnsiEncoding >>",
                        base14_names[i]
                    )
                    .into_bytes(),
                );
            }
        }
        PdfTextEncoder::TrueType(fam) => {
            for i in 0..4 {
                // Always embed Regular (face 0); only embed Bold/Italic/BoldItalic if actually used!
                if i > 0 && fam.used_gids[i].is_empty() {
                    pdf.set_object(
                        font_obj_ids[i],
                        format!(
                            "<< /Type /Font /Subtype /Type1 /BaseFont /{} /Encoding /WinAnsiEncoding >>",
                            base14_names[i]
                        )
                        .into_bytes(),
                    );
                    continue;
                }
                let face = &fam.faces[i];
                let subset_bytes = face.subset_for_gids(&fam.used_gids[i]);
                let subset_tag = match i {
                    0 => "FCAREA",
                    1 => "FCABLD",
                    2 => "FCAITL",
                    _ => "FCABIT",
                };
                let subset_ps_name = format!("{}+{}", subset_tag, face.postscript_name);
                let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
                z.write_all(&subset_bytes).ok();
                let comp_ttf = z.finish().unwrap_or_else(|_| subset_bytes.clone());
                let mut ff2_obj = Vec::with_capacity(comp_ttf.len() + 80);
                write!(
                    &mut ff2_obj,
                    "<< /Length {} /Length1 {} /Filter /FlateDecode >>\nstream\n",
                    comp_ttf.len(),
                    subset_bytes.len()
                )
                .ok();
                ff2_obj.extend_from_slice(&comp_ttf);
                ff2_obj.extend_from_slice(b"\nendstream");
                let ff2_id = pdf.push_object(ff2_obj);

                // FixedPitch (1) + Nonsymbolic (32) = 33 (+ Italic 64 if italic)
                let flags = 33 + if face.italic_angle != 0 { 64 } else { 0 };
                let desc_dict = format!(
                    "<< /Type /FontDescriptor /FontName /{} /Flags {} /FontBBox [{} {} {} {}] /ItalicAngle {} /Ascent {} /Descent {} /CapHeight {} /StemV {} /FontFile2 {} 0 R >>",
                    subset_ps_name,
                    flags,
                    face.bbox[0],
                    face.bbox[1],
                    face.bbox[2],
                    face.bbox[3],
                    face.italic_angle,
                    face.ascent,
                    face.descent,
                    face.ascent,
                    face.stem_v,
                    ff2_id
                );
                let desc_id = pdf.push_object(desc_dict.into_bytes());

                let cid_dict = format!(
                    "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW {} /CIDToGIDMap /Identity >>",
                    subset_ps_name, desc_id, face.default_width_1000
                );
                let cid_id = pdf.push_object(cid_dict.into_bytes());

                let cmap_str = fam.build_tounicode_cmap(i);
                let cmap_id = pdf.push_object(compress_pdf_stream(cmap_str.as_bytes()));

                let type0_dict = format!(
                    "<< /Type /Font /Subtype /Type0 /BaseFont /{} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
                    subset_ps_name, cid_id, cmap_id
                );
                pdf.set_object(font_obj_ids[i], type0_dict.into_bytes());
            }
        }
    }
}

fn font_ref_and_idx(style: &TextStyle) -> (&'static str, usize) {
    match (style.bold, style.italic) {
        (false, false) => ("/F1", 0),
        (true, false) => ("/F2", 1),
        (false, true) => ("/F3", 2),
        (true, true) => ("/F4", 3),
    }
}

fn push_watermark(s: &mut String, watermark: &str, w: f64, h: f64, enc: &mut PdfTextEncoder) {
    let wm_upper = watermark.to_uppercase();
    let len = wm_upper.chars().count().max(1) as f64;
    // Scale font size to fit nicely diagonally across the page (~32pt..54pt)
    let font_sz = (520.0 / (len * 0.62)).clamp(24.0, 52.0);
    let text_w = len * font_sz * 0.60;
    let cos = std::f64::consts::FRAC_1_SQRT_2;
    let sin = std::f64::consts::FRAC_1_SQRT_2;
    // Center the rotated watermark string at (w/2, h/2)
    let cx = w * 0.5 - (text_w * 0.5) * cos;
    let cy = h * 0.5 - (text_w * 0.5) * sin;
    let encoded = enc.encode(1, &wm_upper);
    s.push_str(&format!(
        "q 0.87 0.87 0.87 rg BT /F2 {:.1} Tf 0 Tc {:.4} {:.4} {:.4} {:.4} {:.2} {:.2} Tm {} Tj ET Q\n",
        font_sz, cos, sin, -sin, cos, cx, cy, encoded
    ));
}

fn build_title_page_stream(
    doc: &Document,
    layout: &LayoutDocument,
    watermark: Option<&str>,
    enc: &mut PdfTextEncoder,
) -> String {
    let mut s = String::new();
    let w = layout.page_width_pt;
    let h = layout.page_height_pt;
    let cw = layout.char_width_pt;
    let tc = cw - 7.20;

    if let Some(wm) = watermark {
        push_watermark(&mut s, wm, w, h, enc);
    }
    s.push_str("0 0 0 rg 0 0 0 RG\n");

    let mut draw_centered =
        |out: &mut String, text: &str, y_from_top_pt: f64, bold: bool, underline: bool| {
            if text.trim().is_empty() {
                return;
            }
            let text_w = text.chars().count() as f64 * cw;
            let x = ((w - text_w) / 2.0).max(72.0);
            let pdf_y = h - y_from_top_pt;
            let (font, fidx) = if bold { ("/F2", 1) } else { ("/F1", 0) };
            let encoded = enc.encode(fidx, text);
            out.push_str(&format!(
                "BT {} 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
                font, tc, x, pdf_y, encoded
            ));
            if underline {
                out.push_str(&format!(
                    "0.6 w {:.2} {:.2} m {:.2} {:.2} l S\n",
                    x,
                    pdf_y - 2.0,
                    x + text_w,
                    pdf_y - 2.0
                ));
            }
        };

    // Standard screenplay title page positioning (~3.5" from top)
    draw_centered(
        &mut s,
        &doc.title_page.title.to_uppercase(),
        3.6 * PT_PER_INCH,
        true,
        true,
    );
    draw_centered(
        &mut s,
        &doc.title_page.credit,
        4.15 * PT_PER_INCH,
        false,
        false,
    );
    draw_centered(
        &mut s,
        &doc.title_page.author,
        4.45 * PT_PER_INCH,
        false,
        false,
    );
    if !doc.title_page.source.trim().is_empty() {
        draw_centered(
            &mut s,
            &doc.title_page.source,
            4.95 * PT_PER_INCH,
            false,
            false,
        );
    }

    // Contact bottom-left
    let mut contact_y = h - 1.4 * PT_PER_INCH;
    for line in doc.title_page.contact.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            let encoded = enc.encode(0, trimmed);
            s.push_str(&format!(
                "BT /F1 12 Tf 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
                1.5 * PT_PER_INCH,
                h - contact_y,
                encoded
            ));
            contact_y += 12.0;
        }
    }

    // Draft date / copyright bottom-right
    let mut right_y = h - 1.4 * PT_PER_INCH;
    for extra in [&doc.title_page.draft_date, &doc.title_page.copyright] {
        let trimmed = extra.trim();
        if !trimmed.is_empty() {
            let tw = trimmed.chars().count() as f64 * cw;
            let x = (7.5 * PT_PER_INCH - tw).max(4.5 * PT_PER_INCH);
            let encoded = enc.encode(0, trimmed);
            s.push_str(&format!(
                "BT /F1 12 Tf 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
                x,
                h - right_y,
                encoded
            ));
            right_y += 12.0;
        }
    }

    s
}

fn base_speaker_name(raw: &str) -> String {
    let trimmed = raw.trim().to_uppercase();
    if let Some(idx) = trimmed.find('(') {
        trimmed[..idx].trim().to_string()
    } else {
        trimmed
    }
}

/// Resolve the full canonical speaking character name owning `line` by inspecting `doc.blocks`.
/// Correctly handles multi-line wrapped Character cues (including narrow Dual Dialogue columns),
/// cross-page Dual Dialogue continuations, and cross-page speeches with `dialogue_breaks_top = false`.
fn resolve_line_speaker(doc: &Document, line: &PositionedLine) -> Option<String> {
    if line.kind == LineKind::DialogueContdHeader {
        let s = base_speaker_name(&line.text);
        return (!s.is_empty()).then_some(s);
    }
    match line.kind {
        LineKind::DualDialogueLeft | LineKind::DualDialogueRight => {
            if let Some(crate::model::ContentBlock::DualDialogue(d)) =
                doc.blocks.get(line.block_index)
            {
                let col = if line.kind == LineKind::DualDialogueLeft {
                    &d.left
                } else {
                    &d.right
                };
                let mut cur_speaker: Option<String> = None;
                for p in col {
                    if p.element_type == ElementType::Character {
                        let s = base_speaker_name(&p.plain_text());
                        if !s.is_empty() {
                            cur_speaker = Some(s);
                        }
                    }
                    if p.id == line.paragraph_id {
                        return cur_speaker;
                    }
                }
                return cur_speaker;
            }
            None
        }
        LineKind::Content => {
            if !matches!(
                line.element_type,
                ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
            ) {
                return None;
            }
            let mut idx = line.block_index;
            loop {
                let Some(crate::model::ContentBlock::Paragraph(p)) = doc.blocks.get(idx) else {
                    return None;
                };
                if p.element_type == ElementType::Character {
                    let s = base_speaker_name(&p.plain_text());
                    return (!s.is_empty()).then_some(s);
                }
                if !matches!(
                    p.element_type,
                    ElementType::Parenthetical | ElementType::Dialogue
                ) || idx == 0
                {
                    return None;
                }
                idx -= 1;
            }
        }
        _ => None,
    }
}

/// Compute the set of 0-based page indices to include for Production Sides export
/// (by scene numbers like `"1, 4, 12-15, 42A"` and/or speaking character name).
/// When BOTH filters are provided, requires the character's speech to belong to one of the
/// matched scene block ranges (preventing false positives when two scenes share a page).
fn compute_sides_page_indices(
    doc: &Document,
    layout: &LayoutDocument,
    options: &PdfExportOptions,
) -> Option<std::collections::HashSet<usize>> {
    use std::collections::HashSet;

    let scene_str = options
        .sides_scenes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let char_str = options
        .sides_character
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if scene_str.is_none() && char_str.is_none() {
        return None;
    }

    let scene_block_ranges: Option<Vec<(usize, usize)>> = scene_str.map(|raw| {
        let mut wanted: HashSet<String> = HashSet::new();
        for tok in raw.split([',', ';']) {
            let t = tok.trim().to_uppercase();
            if t.is_empty() {
                continue;
            }
            if let Some((a, b)) = t.split_once('-') {
                if let (Ok(start), Ok(end)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>())
                {
                    let (lo, hi) = if start <= end {
                        (start, end)
                    } else {
                        (end, start)
                    };
                    for n in lo..=hi.min(lo.saturating_add(500)) {
                        wanted.insert(n.to_string());
                    }
                    continue;
                }
            }
            wanted.insert(t);
        }

        // Collect block ranges [start_block, next_scene_block) for every matching scene
        let mut block_ranges: Vec<(usize, usize)> = Vec::new();
        for (si, sc) in layout.scenes.iter().enumerate() {
            if wanted.contains(&sc.number.to_uppercase()) {
                let end_blk = layout
                    .scenes
                    .get(si + 1)
                    .map(|ns| ns.block_index)
                    .unwrap_or(usize::MAX);
                block_ranges.push((sc.block_index, end_blk));
            }
        }
        block_ranges
    });

    let target_char = char_str.map(base_speaker_name);
    let mut pages = HashSet::new();

    for (pidx, pg) in layout.pages.iter().enumerate() {
        let hit = pg.lines.iter().any(|ln| {
            let in_scene = match &scene_block_ranges {
                Some(ranges) => {
                    matches!(
                        ln.kind,
                        LineKind::Content
                            | LineKind::DualDialogueLeft
                            | LineKind::DualDialogueRight
                            | LineKind::DialogueContdHeader
                    ) && ranges
                        .iter()
                        .any(|&(lo, hi)| ln.block_index >= lo && ln.block_index < hi)
                }
                None => true,
            };
            if !in_scene {
                return false;
            }
            match &target_char {
                Some(target) => resolve_line_speaker(doc, ln).as_deref() == Some(target.as_str()),
                None => matches!(
                    ln.kind,
                    LineKind::Content | LineKind::DualDialogueLeft | LineKind::DualDialogueRight
                ),
            }
        });
        if hit {
            pages.insert(pidx);
        }
    }

    Some(pages)
}

#[allow(clippy::too_many_arguments)]
fn build_script_page_stream(
    doc: &Document,
    layout: &LayoutDocument,
    page: &LayoutPage,
    watermark: Option<&str>,
    include_character_highlights: bool,
    color_revision_text: bool,
    emit_bg: bool,
    enc: &mut PdfTextEncoder,
) -> String {
    use std::fmt::Write as _;

    let mut s = String::with_capacity(page.lines.len() * 96 + 256);
    let w = layout.page_width_pt;
    let h = layout.page_height_pt;
    let cw = layout.char_width_pt;
    // PDF Base-14 /Courier and TrueType Courier (DW 600) at 12pt advance 7.20 pt/char.
    // Applying exact `Tc = cw - 7.20` aligns multi-span styled lines to 0.001pt with zero overlap!
    let tc = cw - 7.20;

    // Optional WGA colored revision page tint
    if emit_bg && page.page_color_hex != "#FFFFFF" {
        if let Some((r, g, b)) = parse_hex_rgb(&page.page_color_hex) {
            let _ = writeln!(
                s,
                "q {:.3} {:.3} {:.3} rg 0 0 {:.2} {:.2} re f Q",
                r, g, b, w, h
            );
        }
    }

    if let Some(wm) = watermark {
        push_watermark(&mut s, wm, w, h, enc);
    }

    s.push_str("0 0 0 rg 0 0 0 RG\n");

    // Header (left / center / right)
    if !page.header_left.is_empty()
        || !page.header_center.is_empty()
        || !page.header_right.is_empty()
    {
        let hy = h - layout.header_margin_pt - 10.0;
        if !page.header_left.is_empty() {
            let _ = write!(
                s,
                "BT /F1 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm ",
                tc,
                1.50 * PT_PER_INCH,
                hy
            );
            enc.encode_into(0, &page.header_left, &mut s);
            s.push_str(" Tj ET\n");
        }
        if !page.header_center.is_empty() {
            let tw = page.header_center.chars().count() as f64 * cw;
            let cx = ((w - tw) / 2.0).max(1.50 * PT_PER_INCH);
            let _ = write!(
                s,
                "BT /F1 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm ",
                tc, cx, hy
            );
            enc.encode_into(0, &page.header_center, &mut s);
            s.push_str(" Tj ET\n");
        }
        if !page.header_right.is_empty() {
            let tw = page.header_right.chars().count() as f64 * cw;
            let rx = (7.50 * PT_PER_INCH - tw).max(1.50 * PT_PER_INCH);
            let _ = write!(
                s,
                "BT /F1 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm ",
                tc, rx, hy
            );
            enc.encode_into(0, &page.header_right, &mut s);
            s.push_str(" Tj ET\n");
        }
    }

    // Footer
    if !page.footer_text.is_empty() {
        let fy = layout.footer_margin_pt;
        let _ = write!(
            s,
            "BT /F1 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm ",
            tc,
            1.50 * PT_PER_INCH,
            fy
        );
        enc.encode_into(0, &page.footer_text, &mut s);
        s.push_str(" Tj ET\n");
    }

    // Body lines positioned at exact (x_pt, y_pt)
    let want_highlights = include_character_highlights && !doc.character_highlights.is_empty();
    let mut cached_speaker_key: Option<(usize, LineKind)> = None;
    let mut cached_speaker: Option<String> = None;

    for line in &page.lines {
        let line_speaker: &str = if want_highlights {
            let key = (line.block_index, line.kind.clone());
            if cached_speaker_key.as_ref() != Some(&key) {
                cached_speaker = resolve_line_speaker(doc, line);
                cached_speaker_key = Some(key);
            }
            cached_speaker.as_deref().unwrap_or("")
        } else {
            ""
        };

        let baseline_y = h - line.y_pt - 10.0;
        let line_char_count = line.text.chars().count() as f64;
        let text_w = line_char_count * cw;

        let start_x = match line.alignment {
            Alignment::Left | Alignment::Full => line.x_pt,
            Alignment::Center => line.x_pt + ((line.width_pt - text_w) / 2.0).max(0.0),
            Alignment::Right => line.x_pt + (line.width_pt - text_w).max(0.0),
        };

        // Optional Table-Read Character Highlighting backdrop behind Character/Parenthetical/Dialogue
        if want_highlights
            && !line_speaker.is_empty()
            && matches!(
                line.element_type,
                ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
            )
            && line.kind != LineKind::DialogueMore
        {
            if let Some(hex) = doc.character_highlights.get(line_speaker) {
                if let Some((r, g, b)) = parse_hex_rgb(hex) {
                    let _ = writeln!(
                        s,
                        "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q",
                        r,
                        g,
                        b,
                        start_x - 3.0,
                        baseline_y - 2.5,
                        text_w.max(24.0) + 6.0,
                        layout.line_height_pt
                    );
                }
            }
        }

        // Scene numbers in left & right margins
        if let Some(sc_num) = &line.scene_number {
            if doc.page_layout.scene_numbers_left {
                let _ = write!(
                    s,
                    "BT /F1 12 Tf 1 0 0 1 {:.2} {:.2} Tm ",
                    0.75 * PT_PER_INCH,
                    baseline_y
                );
                enc.encode_into(0, sc_num, &mut s);
                s.push_str(" Tj ET\n");
            }
            if doc.page_layout.scene_numbers_right {
                let _ = write!(
                    s,
                    "BT /F1 12 Tf 1 0 0 1 {:.2} {:.2} Tm ",
                    7.75 * PT_PER_INCH,
                    baseline_y
                );
                enc.encode_into(0, sc_num, &mut s);
                s.push_str(" Tj ET\n");
            }
        }

        // Optional colored ink for revised lines (e.g., Blue/Pink/Yellow/Green shooting drafts)
        let rev_ink_rgb = if color_revision_text {
            line.revision_id.and_then(|rid| {
                doc.revisions
                    .sets
                    .iter()
                    .find(|set| set.id == rid)
                    .and_then(|set| parse_hex_rgb(&set.color_hex))
            })
        } else {
            None
        };
        if let Some((r, g, b)) = rev_ink_rgb {
            let _ = writeln!(
                s,
                "{:.3} {:.3} {:.3} rg {:.3} {:.3} {:.3} RG",
                r, g, b, r, g, b
            );
        }

        // Draw styled spans sequentially with exact monospaced advance (synchronized via Tc)
        let mut cursor_x = start_x;
        if line.spans.is_empty() && !line.text.is_empty() {
            let _ = write!(
                s,
                "BT /F1 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm ",
                tc, cursor_x, baseline_y
            );
            enc.encode_into(0, &line.text, &mut s);
            s.push_str(" Tj ET\n");
        } else {
            for span in &line.spans {
                if span.text.is_empty() {
                    continue;
                }
                let (f, fidx) = font_ref_and_idx(&span.style);
                let span_w = span.text.chars().count() as f64 * cw;
                let _ = write!(
                    s,
                    "BT {} 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm ",
                    f, tc, cursor_x, baseline_y
                );
                enc.encode_into(fidx, &span.text, &mut s);
                s.push_str(" Tj ET\n");
                if span.style.underline {
                    let _ = writeln!(
                        s,
                        "0.5 w {:.2} {:.2} m {:.2} {:.2} l S",
                        cursor_x,
                        baseline_y - 1.8,
                        cursor_x + span_w,
                        baseline_y - 1.8
                    );
                }
                if span.style.strikethrough {
                    let _ = writeln!(
                        s,
                        "0.5 w {:.2} {:.2} m {:.2} {:.2} l S",
                        cursor_x,
                        baseline_y + 3.5,
                        cursor_x + span_w,
                        baseline_y + 3.5
                    );
                }
                cursor_x += span_w;
            }
        }

        // Revision asterisk in right margin (7.85")
        if let Some(mark) = &line.revision_mark {
            let _ = write!(
                s,
                "BT /F1 12 Tf 1 0 0 1 {:.2} {:.2} Tm ",
                7.85 * PT_PER_INCH,
                baseline_y
            );
            enc.encode_into(0, mark, &mut s);
            s.push_str(" Tj ET\n");
        }

        if rev_ink_rgb.is_some() {
            s.push_str("0 0 0 rg 0 0 0 RG\n");
        }
    }

    s
}

fn parse_hex_rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let h = hex.trim().trim_start_matches('#');
    if !h.is_ascii() || h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()? as f64 / 255.0;
    let g = u8::from_str_radix(&h[2..4], 16).ok()? as f64 / 255.0;
    let b = u8::from_str_radix(&h[4..6], 16).ok()? as f64 / 255.0;
    Some((r, g, b))
}

/// Encode UTF-8 string into WinAnsi (Windows-1252) PDF literal string with escaping directly into `out`.
fn escape_pdf_winansi_into(input: &str, out: &mut String) {
    use std::fmt::Write as _;
    out.reserve(input.len() + 4);
    for ch in input.chars() {
        let byte: u8 = match ch {
            ' '..='~' => ch as u8,
            '\u{20AC}' => 0x80, // €
            '\u{201A}' => 0x82, // ‚
            '\u{0192}' => 0x83, // ƒ
            '\u{201E}' => 0x84, // „
            '\u{2026}' => 0x85, // …
            '\u{2020}' => 0x86, // †
            '\u{2021}' => 0x87, // ‡
            '\u{02C6}' => 0x88, // ˆ
            '\u{2030}' => 0x89, // ‰
            '\u{0160}' => 0x8A, // Š
            '\u{2039}' => 0x8B, // ‹
            '\u{0152}' => 0x8C, // Œ
            '\u{017D}' => 0x8E, // Ž
            '\u{2018}' => 0x91, // ‘
            '\u{2019}' => 0x92, // ’
            '\u{201C}' => 0x93, // “
            '\u{201D}' => 0x94, // ”
            '\u{2022}' => 0x95, // •
            '\u{2013}' => 0x96, // –
            '\u{2014}' => 0x97, // —
            '\u{02DC}' => 0x98, // ˜
            '\u{2122}' => 0x99, // ™
            '\u{0161}' => 0x9A, // š
            '\u{203A}' => 0x9B, // ›
            '\u{0153}' => 0x9C, // œ
            '\u{017E}' => 0x9E, // ž
            '\u{0178}' => 0x9F, // Ÿ
            '\u{00A0}'..='\u{00FF}' => ch as u8,
            _ => b'?',
        };
        match byte {
            b'\\' => out.push_str("\\\\"),
            b'(' => out.push_str("\\("),
            b')' => out.push_str("\\)"),
            0x20..=0x7E => out.push(byte as char),
            other => {
                let _ = write!(out, "\\{:03o}", other);
            }
        }
    }
}

struct PdfBuilder {
    objects: Vec<Vec<u8>>,
}

impl PdfBuilder {
    fn new() -> Self {
        Self {
            objects: vec![Vec::new(); 7], // 1-indexed; slot 0 unused
        }
    }

    fn set_object(&mut self, id: usize, body: Vec<u8>) {
        if id >= self.objects.len() {
            self.objects.resize(id + 1, Vec::new());
        }
        self.objects[id] = body;
    }

    fn push_object(&mut self, body: Vec<u8>) -> usize {
        let id = self.objects.len();
        self.objects.push(body);
        id
    }

    fn finish(self) -> Vec<u8> {
        self.serialize_with_override(None)
    }

    fn finish_with_override(&self, override_id: usize, override_body: &[u8]) -> Vec<u8> {
        self.serialize_with_override(Some((override_id, override_body)))
    }

    fn serialize_with_override(&self, override_obj: Option<(usize, &[u8])>) -> Vec<u8> {
        let base_bytes: usize = self.objects.iter().skip(1).map(|b| b.len() + 24).sum();
        let extra = override_obj.map(|(_, b)| b.len()).unwrap_or(0);
        let mut out = Vec::with_capacity(base_bytes + extra + self.objects.len() * 24 + 128);
        out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
        let mut offsets: Vec<usize> = vec![0; self.objects.len()];

        for (id, stored_body) in self.objects.iter().enumerate().skip(1) {
            let body = match override_obj {
                Some((oid, ob)) if oid == id => ob,
                _ => stored_body.as_slice(),
            };
            offsets[id] = out.len();
            writeln!(&mut out, "{} 0 obj", id).ok();
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }

        let xref_offset = out.len();
        write!(
            &mut out,
            "xref\n0 {}\n0000000000 65535 f \n",
            self.objects.len()
        )
        .ok();
        for off in offsets.iter().skip(1) {
            writeln!(&mut out, "{:010} 00000 n ", off).ok();
        }
        write!(
            &mut out,
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            self.objects.len(),
            xref_offset
        )
        .ok();
        out
    }
}
