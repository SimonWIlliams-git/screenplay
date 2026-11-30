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
        || needs_unicode_font(&doc.title_page.contact)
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
            page,
            watermark,
            options.include_character_highlights,
            &mut encoder,
        ));
    }
    // Never output a 0-page invalid PDF when revised_pages_only has no matching pages
    if page_streams.is_empty() {
        if let Some(first_page) = layout.pages.first() {
            page_streams.push(build_script_page_stream(
                doc,
                layout,
                first_page,
                watermark,
                options.include_character_highlights,
                &mut encoder,
            ));
        }
    }

    // Build objects cleanly
    // Object 1: Catalog
    // Object 2: Pages (placeholder, filled once we know page object IDs)
    pdf.set_object(1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    pdf.set_object(2, Vec::new());

    let base14_names = [
        "Courier",
        "Courier-Bold",
        "Courier-Oblique",
        "Courier-BoldOblique",
    ];
    let font_obj_ids = [f_regular, f_bold, f_italic, f_bold_italic];

    match &encoder {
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
                let mut ff2_obj = Vec::new();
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
                let mut zc = ZlibEncoder::new(Vec::new(), Compression::default());
                zc.write_all(cmap_str.as_bytes()).ok();
                let comp_cmap = zc.finish().unwrap_or_else(|_| cmap_str.into_bytes());
                let mut cmap_obj = Vec::new();
                write!(
                    &mut cmap_obj,
                    "<< /Length {} /Filter /FlateDecode >>\nstream\n",
                    comp_cmap.len()
                )
                .ok();
                cmap_obj.extend_from_slice(&comp_cmap);
                cmap_obj.extend_from_slice(b"\nendstream");
                let cmap_id = pdf.push_object(cmap_obj);

                let type0_dict = format!(
                    "<< /Type /Font /Subtype /Type0 /BaseFont /{} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
                    subset_ps_name, cid_id, cmap_id
                );
                pdf.set_object(font_obj_ids[i], type0_dict.into_bytes());
            }
        }
    }

    let mut page_ids: Vec<usize> = Vec::new();
    let w = layout.page_width_pt;
    let h = layout.page_height_pt;

    for stream_text in page_streams {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(stream_text.as_bytes()).ok();
        let compressed = encoder.finish().unwrap_or_else(|_| stream_text.into_bytes());

        let mut content_obj = Vec::new();
        write!(
            &mut content_obj,
            "<< /Length {} /Filter /FlateDecode >>\nstream\n",
            compressed.len()
        )
        .ok();
        content_obj.extend_from_slice(&compressed);
        content_obj.extend_from_slice(b"\nendstream");

        let content_id = pdf.push_object(content_obj);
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
                ln.kind == LineKind::Content
                    && block_ranges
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
                    || (ln.kind == LineKind::Content && ln.element_type == ElementType::Character))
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

fn build_script_page_stream(
    doc: &Document,
    layout: &LayoutDocument,
    page: &LayoutPage,
    watermark: Option<&str>,
    include_character_highlights: bool,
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
    if page.page_color_hex != "#FFFFFF" {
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
    for line in &page.lines {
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
            && !active_speaker.is_empty()
            && matches!(
                line.element_type,
                ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
            )
            && line.kind != LineKind::DialogueMore
        {
            if let Some(hex) = doc.character_highlights.get(&active_speaker) {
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
    }

    s
}

fn parse_hex_rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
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
        let mut out = Vec::new();
        out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
        let mut offsets: Vec<usize> = vec![0; self.objects.len()];

        for (id, body) in self.objects.iter().enumerate().skip(1) {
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
