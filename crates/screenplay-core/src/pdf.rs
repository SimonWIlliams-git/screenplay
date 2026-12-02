use crate::metrics::PT_PER_INCH;
use crate::model::{Alignment, Document, ElementType, TextStyle};
use crate::paginator::{paginate, LayoutDocument, LayoutPage, LineKind};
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
        match self {
            Self::WinAnsi => format!("({})", escape_pdf_winansi(text)),
            Self::TrueType(fam) => fam.encode_hex(face_idx, text),
        }
    }
}

fn layout_needs_unicode(doc: &Document, layout: &LayoutDocument, watermark: Option<&str>) -> bool {
    if watermark.map(needs_unicode_font).unwrap_or(false) {
        return true;
    }
    if needs_unicode_font(&doc.title_page.title)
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
            || p.lines.iter().any(|l| needs_unicode_font(&l.text))
    })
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
pub fn format_batch_watermark(
    template: &str,
    recipient: &str,
    date_stamp: Option<&str>,
) -> String {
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
    let is_win_reserved = matches!(
        upper.as_str(),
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

    let mut used_names: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut jobs: Vec<(String, String)> = Vec::new();

    for raw_rec in recipients {
        let rec = raw_rec.trim();
        if rec.is_empty() {
            continue;
        }
        let rec_stem = sanitize_pdf_filename_stem(rec);
        let base_stem = format!("{title_stem} - {rec_stem}");
        let key = base_stem.to_ascii_lowercase();
        let count = used_names.entry(key).or_insert(0);
        *count += 1;
        let filename = if *count == 1 {
            format!("{base_stem}.pdf")
        } else {
            format!("{base_stem} ({count}).pdf")
        };
        let wm = format_batch_watermark(watermark_template, rec, date_stamp);
        jobs.push((filename, wm));
    }

    if jobs.is_empty() {
        return Ok(0);
    }

    let use_ttf = base_options.embed_unicode_font
        || layout_needs_unicode(doc, layout, None)
        || jobs.iter().any(|(_, wm)| needs_unicode_font(wm));

    let mut encoder = if use_ttf {
        let tp_chars = doc
            .title_page
            .title
            .chars()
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
                    .chain(p.lines.iter().flat_map(|l| l.text.chars()))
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

    let sides_page_filter = compute_sides_page_indices(layout, base_options);
    let is_sides = sides_page_filter.is_some();

    // Pre-build all page body streams once (without watermark or bg tint; both are layered via /Contents array)
    let mut pages_spec: Vec<(Option<String>, String)> = Vec::new();
    if base_options.include_title_page
        && doc.title_page.enabled
        && !base_options.revised_pages_only
        && base_options.revision_set_id.is_none()
        && !is_sides
    {
        pages_spec.push((None, build_title_page_stream(doc, layout, None, &mut encoder)));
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
    install_fonts(&mut base_pdf, &encoder, [f_regular, f_bold, f_italic, f_bold_italic]);

    let mut bg_objs: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut page_content_refs: Vec<(Option<usize>, usize)> = Vec::with_capacity(pages_spec.len());

    for (bg_hex_opt, body_text) in pages_spec {
        let bg_id_opt = bg_hex_opt.and_then(|hex| {
            if let Some(&existing) = bg_objs.get(&hex) {
                return Some(existing);
            }
            let (r, g, b) = parse_hex_rgb(&hex)?;
            let bg_stream = format!("q {:.3} {:.3} {:.3} rg 0 0 {:.2} {:.2} re f Q\n", r, g, b, w, h);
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
        let tp_chars = doc
            .title_page
            .title
            .chars()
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
                    .chain(p.lines.iter().flat_map(|l| l.text.chars()))
            })
            .chain(tp_chars)
            .chain(watermark.into_iter().flat_map(|w| w.chars()));
        match EmbeddedCourierFamily::load_for_chars(doc_chars) {
            Some(fam) => PdfTextEncoder::TrueType(fam),
            None => PdfTextEncoder::WinAnsi,
        }
    } else {
        PdfTextEncoder::WinAnsi
    };

    let sides_page_filter = compute_sides_page_indices(layout, options);
    let is_sides = sides_page_filter.is_some();

    // Optional Title Page
    if options.include_title_page
        && doc.title_page.enabled
        && !options.revised_pages_only
        && options.revision_set_id.is_none()
        && !is_sides
    {
        page_streams.push(build_title_page_stream(doc, layout, watermark, &mut encoder));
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

    install_fonts(&mut pdf, &encoder, [f_regular, f_bold, f_italic, f_bold_italic]);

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

fn push_watermark(
    s: &mut String,
    watermark: &str,
    w: f64,
    h: f64,
    enc: &mut PdfTextEncoder,
) {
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

    let mut draw_centered = |out: &mut String, text: &str, y_from_top_pt: f64, bold: bool, underline: bool| {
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
    draw_centered(&mut s, &doc.title_page.title.to_uppercase(), 3.6 * PT_PER_INCH, true, true);
    draw_centered(&mut s, &doc.title_page.credit, 4.15 * PT_PER_INCH, false, false);
    draw_centered(&mut s, &doc.title_page.author, 4.45 * PT_PER_INCH, false, false);
    if !doc.title_page.source.trim().is_empty() {
        draw_centered(&mut s, &doc.title_page.source, 4.95 * PT_PER_INCH, false, false);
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
    let trimmed = raw.trim().to_ascii_uppercase();
    if let Some(idx) = trimmed.find('(') {
        trimmed[..idx].trim().to_string()
    } else {
        trimmed
    }
}

/// Compute the set of 0-based page indices to include for Production Sides export
/// (by scene numbers like `"1, 4, 12-15, 42A"` and/or speaking character name).
fn compute_sides_page_indices(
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

    let scene_pages: Option<HashSet<usize>> = scene_str.map(|raw| {
        let mut wanted: HashSet<String> = HashSet::new();
        for tok in raw.split([',', ';']) {
            let t = tok.trim().to_ascii_uppercase();
            if t.is_empty() {
                continue;
            }
            if let Some((a, b)) = t.split_once('-') {
                if let (Ok(start), Ok(end)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>())
                {
                    let (lo, hi) = if start <= end { (start, end) } else { (end, start) };
                    for n in lo..=hi.min(lo + 500) {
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
            if wanted.contains(&sc.number.to_ascii_uppercase()) {
                let end_blk = layout
                    .scenes
                    .get(si + 1)
                    .map(|ns| ns.block_index)
                    .unwrap_or(usize::MAX);
                block_ranges.push((sc.block_index, end_blk));
            }
        }

        let mut pages = HashSet::new();
        for (pidx, pg) in layout.pages.iter().enumerate() {
            let hit = pg.lines.iter().any(|ln| {
                matches!(
                    ln.kind,
                    LineKind::Content | LineKind::DualDialogueLeft | LineKind::DualDialogueRight
                ) && block_ranges
                    .iter()
                    .any(|&(lo, hi)| ln.block_index >= lo && ln.block_index < hi)
            });
            if hit {
                pages.insert(pidx);
            }
        }
        pages
    });

    let char_pages: Option<HashSet<usize>> = char_str.map(|raw| {
        let target = base_speaker_name(raw);
        let mut pages = HashSet::new();
        for (pidx, pg) in layout.pages.iter().enumerate() {
            let hit = pg.lines.iter().any(|ln| {
                (ln.kind == LineKind::DialogueContdHeader
                    || (matches!(
                        ln.kind,
                        LineKind::Content | LineKind::DualDialogueLeft | LineKind::DualDialogueRight
                    ) && ln.element_type == ElementType::Character))
                    && base_speaker_name(&ln.text) == target
            });
            if hit {
                pages.insert(pidx);
            }
        }
        pages
    });

    match (scene_pages, char_pages) {
        (Some(sp), Some(cp)) => Some(sp.intersection(&cp).copied().collect()),
        (Some(sp), None) => Some(sp),
        (None, Some(cp)) => Some(cp),
        (None, None) => None,
    }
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
    let mut s = String::new();
    let w = layout.page_width_pt;
    let h = layout.page_height_pt;
    let cw = layout.char_width_pt;
    // PDF Base-14 /Courier and TrueType Courier (DW 600) at 12pt advance 7.20 pt/char.
    // Applying exact `Tc = cw - 7.20` aligns multi-span styled lines to 0.001pt with zero overlap!
    let tc = cw - 7.20;

    // Optional WGA colored revision page tint
    if emit_bg && page.page_color_hex != "#FFFFFF" {
        if let Some((r, g, b)) = parse_hex_rgb(&page.page_color_hex) {
            s.push_str(&format!(
                "q {:.3} {:.3} {:.3} rg 0 0 {:.2} {:.2} re f Q\n",
                r, g, b, w, h
            ));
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
            let encoded = enc.encode(0, &page.header_left);
            s.push_str(&format!(
                "BT /F1 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
                tc,
                1.50 * PT_PER_INCH,
                hy,
                encoded
            ));
        }
        if !page.header_center.is_empty() {
            let tw = page.header_center.chars().count() as f64 * cw;
            let cx = ((w - tw) / 2.0).max(1.50 * PT_PER_INCH);
            let encoded = enc.encode(0, &page.header_center);
            s.push_str(&format!(
                "BT /F1 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
                tc, cx, hy, encoded
            ));
        }
        if !page.header_right.is_empty() {
            let tw = page.header_right.chars().count() as f64 * cw;
            let rx = (7.50 * PT_PER_INCH - tw).max(1.50 * PT_PER_INCH);
            let encoded = enc.encode(0, &page.header_right);
            s.push_str(&format!(
                "BT /F1 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
                tc, rx, hy, encoded
            ));
        }
    }

    // Footer
    if !page.footer_text.is_empty() {
        let fy = layout.footer_margin_pt;
        let encoded = enc.encode(0, &page.footer_text);
        s.push_str(&format!(
            "BT /F1 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
            tc,
            1.50 * PT_PER_INCH,
            fy,
            encoded
        ));
    }

    // Body lines positioned at exact (x_pt, y_pt)
    let mut active_speaker = String::new();
    let mut active_dual_left = String::new();
    let mut active_dual_right = String::new();
    let mut active_dual_block: Option<usize> = None;
    for line in &page.lines {
        let line_speaker: &str = match line.kind {
            LineKind::DualDialogueLeft => {
                if active_dual_block != Some(line.block_index) {
                    active_dual_block = Some(line.block_index);
                    active_dual_left.clear();
                    active_dual_right.clear();
                    active_speaker.clear();
                }
                if line.element_type == ElementType::Character {
                    active_dual_left = base_speaker_name(&line.text);
                }
                &active_dual_left
            }
            LineKind::DualDialogueRight => {
                if active_dual_block != Some(line.block_index) {
                    active_dual_block = Some(line.block_index);
                    active_dual_left.clear();
                    active_dual_right.clear();
                    active_speaker.clear();
                }
                if line.element_type == ElementType::Character {
                    active_dual_right = base_speaker_name(&line.text);
                }
                &active_dual_right
            }
            _ => {
                active_dual_block = None;
                if line.kind == LineKind::DialogueContdHeader
                    || (line.kind == LineKind::Content && line.element_type == ElementType::Character)
                {
                    active_speaker = base_speaker_name(&line.text);
                } else if !matches!(
                    line.element_type,
                    ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
                ) && line.kind == LineKind::Content
                {
                    active_speaker.clear();
                }
                &active_speaker
            }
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
        if include_character_highlights
            && !doc.character_highlights.is_empty()
            && !line_speaker.is_empty()
            && matches!(
                line.element_type,
                ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
            )
            && line.kind != LineKind::DialogueMore
        {
            if let Some(hex) = doc.character_highlights.get(line_speaker) {
                if let Some((r, g, b)) = parse_hex_rgb(hex) {
                    s.push_str(&format!(
                        "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                        r,
                        g,
                        b,
                        start_x - 3.0,
                        baseline_y - 2.5,
                        text_w.max(24.0) + 6.0,
                        layout.line_height_pt
                    ));
                }
            }
        }

        // Scene numbers in left & right margins
        if let Some(sc_num) = &line.scene_number {
            if doc.page_layout.scene_numbers_left {
                let encoded = enc.encode(0, sc_num);
                s.push_str(&format!(
                    "BT /F1 12 Tf 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
                    0.75 * PT_PER_INCH,
                    baseline_y,
                    encoded
                ));
            }
            if doc.page_layout.scene_numbers_right {
                let encoded = enc.encode(0, sc_num);
                s.push_str(&format!(
                    "BT /F1 12 Tf 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
                    7.75 * PT_PER_INCH,
                    baseline_y,
                    encoded
                ));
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
            s.push_str(&format!(
                "{:.3} {:.3} {:.3} rg {:.3} {:.3} {:.3} RG\n",
                r, g, b, r, g, b
            ));
        }

        // Draw styled spans sequentially with exact monospaced advance (synchronized via Tc)
        let mut cursor_x = start_x;
        if line.spans.is_empty() && !line.text.is_empty() {
            let encoded = enc.encode(0, &line.text);
            s.push_str(&format!(
                "BT /F1 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
                tc, cursor_x, baseline_y, encoded
            ));
        } else {
            for span in &line.spans {
                if span.text.is_empty() {
                    continue;
                }
                let (f, fidx) = font_ref_and_idx(&span.style);
                let span_w = span.text.chars().count() as f64 * cw;
                let encoded = enc.encode(fidx, &span.text);
                s.push_str(&format!(
                    "BT {} 12 Tf {:.3} Tc 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
                    f, tc, cursor_x, baseline_y, encoded
                ));
                if span.style.underline {
                    s.push_str(&format!(
                        "0.5 w {:.2} {:.2} m {:.2} {:.2} l S\n",
                        cursor_x,
                        baseline_y - 1.8,
                        cursor_x + span_w,
                        baseline_y - 1.8
                    ));
                }
                if span.style.strikethrough {
                    s.push_str(&format!(
                        "0.5 w {:.2} {:.2} m {:.2} {:.2} l S\n",
                        cursor_x,
                        baseline_y + 3.5,
                        cursor_x + span_w,
                        baseline_y + 3.5
                    ));
                }
                cursor_x += span_w;
            }
        }

        // Revision asterisk in right margin (7.85")
        if let Some(mark) = &line.revision_mark {
            let encoded = enc.encode(0, mark);
            s.push_str(&format!(
                "BT /F1 12 Tf 1 0 0 1 {:.2} {:.2} Tm {} Tj ET\n",
                7.85 * PT_PER_INCH,
                baseline_y,
                encoded
            ));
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

/// Encode UTF-8 string into WinAnsi (Windows-1252) PDF literal string with escaping.
fn escape_pdf_winansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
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
            other => out.push_str(&format!("\\{:03o}", other)),
        }
    }
    out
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
        write!(&mut out, "xref\n0 {}\n0000000000 65535 f \n", self.objects.len()).ok();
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
