//! Pure-Rust `.docx` (Word OpenXML) Screenplay Exporter.
//! Zero external dependencies beyond `flate2` already in `screenplay-core`.
//! Emits a compliant Word OOXML ZIP archive honoring the document's selected font profile
//! (e.g. Courier Prime or Courier New 12pt), exact US Letter / A4 page dimensions and margins,
//! screenplay indents per ElementSetting, inline Bold / Italic / Underline / Strikethrough runs,
//! Dual Dialogue 2-column tables, Title Page, and dynamic page numbers.

use crate::model::{Alignment, ContentBlock, Document, ElementType, FontProfile, Paragraph};
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use std::io::Write;

/// Resolves the Word font family name for the exported `.docx` from the document's `FontProfile`
/// (and any explicit custom Action element font if using the calibrated Final Draft profile).
fn resolve_docx_font_name(doc: &Document) -> &str {
    match doc.page_layout.font_profile {
        FontProfile::CourierPrime => FontProfile::CourierPrime.docx_font_name(),
        FontProfile::StrictTypewriter10Cpi => FontProfile::StrictTypewriter10Cpi.docx_font_name(),
        FontProfile::CourierFinalDraftCalibrated => {
            if let Some(action_font) = doc
                .element_settings
                .iter()
                .find(|s| s.element_type == ElementType::Action)
                .map(|s| s.font.trim())
                .filter(|f| !f.is_empty() && !f.eq_ignore_ascii_case("Courier Final Draft"))
            {
                action_font
            } else {
                FontProfile::CourierFinalDraftCalibrated.docx_font_name()
            }
        }
    }
}

/// Export `doc` to valid `.docx` bytes ready to open in Microsoft Word, LibreOffice, or Google Docs.
pub fn export_docx_bytes(doc: &Document) -> Result<Vec<u8>, String> {
    let font_name = resolve_docx_font_name(doc);
    let font_xml = xml_escape(font_name);

    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>
  <Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/>
</Types>"#;

    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/>
</Relationships>"#;

    let styles_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault>
      <w:rPr>
        <w:rFonts w:ascii="{font_xml}" w:hAnsi="{font_xml}" w:cs="{font_xml}" w:eastAsia="{font_xml}"/>
        <w:sz w:val="24"/>
        <w:szCs w:val="24"/>
      </w:rPr>
    </w:rPrDefault>
    <w:pPrDefault>
      <w:pPr>
        <w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>
      </w:pPr>
    </w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
    <w:rPr>
      <w:rFonts w:ascii="{font_xml}" w:hAnsi="{font_xml}" w:cs="{font_xml}" w:eastAsia="{font_xml}"/>
      <w:sz w:val="24"/>
      <w:szCs w:val="24"/>
    </w:rPr>
  </w:style>
</w:styles>"#
    );

    let alt_name_xml = if font_name.eq_ignore_ascii_case("Courier New") {
        ""
    } else {
        "\n    <w:altName w:val=\"Courier New\"/>"
    };
    let font_table_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:font w:name="{font_xml}">{alt_name_xml}
    <w:charset w:val="00"/>
    <w:family w:val="modern"/>
    <w:pitch w:val="fixed"/>
  </w:font>
</w:fonts>"#
    );

    let header_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p>
    <w:pPr>
      <w:jc w:val="right"/>
    </w:pPr>
    <w:fldSimple w:instr=" PAGE ">
      <w:r>
        <w:rPr>
          <w:rFonts w:ascii="{font_xml}" w:hAnsi="{font_xml}" w:cs="{font_xml}"/>
          <w:sz w:val="24"/>
        </w:rPr>
        <w:t>1</w:t>
      </w:r>
    </w:fldSimple>
    <w:r>
      <w:rPr>
        <w:rFonts w:ascii="{font_xml}" w:hAnsi="{font_xml}" w:cs="{font_xml}"/>
        <w:sz w:val="24"/>
      </w:rPr>
      <w:t>.</w:t>
    </w:r>
  </w:p>
</w:hdr>"#
    );

    let document_xml = build_word_document_xml(doc);

    let entries: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/styles.xml", styles_xml.as_bytes()),
        ("word/header1.xml", header_xml.as_bytes()),
        ("word/fontTable.xml", font_table_xml.as_bytes()),
        ("word/document.xml", document_xml.as_bytes()),
    ];

    build_zip_archive(&entries)
}

fn inches_to_twips(inches: f64) -> i64 {
    (inches * 1440.0).round() as i64
}

fn pt_to_twips(pt: f64) -> i64 {
    (pt * 20.0).round() as i64
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' => out.push_str("    "),
            c if (c as u32) < 0x20 && c != '\n' && c != '\r' => {}
            c => out.push(c),
        }
    }
    out
}

fn build_word_document_xml(doc: &Document) -> String {
    let pl = &doc.page_layout;
    let page_w_tw = inches_to_twips(pl.page_width_in);
    let page_h_tw = inches_to_twips(pl.page_height_in);
    // Base document margins: 1.0 in left & right, actual top/bottom from layout.
    // Individual screenplay elements then specify left/right indents relative to this 1.0 in margin!
    let margin_left_in = 1.0;
    let margin_right_in = 1.0;
    let margin_top_tw = inches_to_twips(pl.top_margin_in);
    let margin_bot_tw = inches_to_twips(pl.bottom_margin_in);
    let margin_left_tw = inches_to_twips(margin_left_in);
    let margin_right_tw = inches_to_twips(margin_right_in);
    let header_tw = inches_to_twips(pl.header_margin_in);
    let footer_tw = inches_to_twips(pl.footer_margin_in);

    let mut xml = String::with_capacity(32 * 1024);
    xml.push_str(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
"#,
    );

    // Optional Title Page
    if doc.title_page.enabled {
        let tp = &doc.title_page;
        // Push title down ~3.5 inches (~5040 twips)
        xml.push_str(&format!(
            r#"    <w:p>
      <w:pPr><w:jc w:val="center"/><w:spacing w:before="5040" w:after="240"/></w:pPr>
      <w:r><w:rPr><w:b/><w:u w:val="single"/><w:sz w:val="28"/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r>
    </w:p>
"#,
            xml_escape(&tp.title.to_uppercase())
        ));
        if !tp.credit.trim().is_empty() {
            xml.push_str(&format!(
                r#"    <w:p>
      <w:pPr><w:jc w:val="center"/><w:spacing w:before="240" w:after="120"/></w:pPr>
      <w:r><w:t xml:space="preserve">{}</w:t></w:r>
    </w:p>
"#,
                xml_escape(tp.credit.trim())
            ));
        }
        if !tp.author.trim().is_empty() {
            xml.push_str(&format!(
                r#"    <w:p>
      <w:pPr><w:jc w:val="center"/><w:spacing w:before="120" w:after="240"/></w:pPr>
      <w:r><w:t xml:space="preserve">{}</w:t></w:r>
    </w:p>
"#,
                xml_escape(tp.author.trim())
            ));
        }
        if !tp.source.trim().is_empty() {
            xml.push_str(&format!(
                r#"    <w:p>
      <w:pPr><w:jc w:val="center"/><w:spacing w:before="240" w:after="240"/></w:pPr>
      <w:r><w:t xml:space="preserve">{}</w:t></w:r>
    </w:p>
"#,
                xml_escape(tp.source.trim())
            ));
        }
        if !tp.draft_date.trim().is_empty()
            || !tp.contact.trim().is_empty()
            || !tp.copyright.trim().is_empty()
        {
            let mut footer_lines = Vec::new();
            if !tp.draft_date.trim().is_empty() {
                footer_lines.push(tp.draft_date.trim().to_string());
            }
            for line in tp.contact.lines() {
                if !line.trim().is_empty() {
                    footer_lines.push(line.trim().to_string());
                }
            }
            for line in tp.copyright.lines() {
                if !line.trim().is_empty() {
                    footer_lines.push(line.trim().to_string());
                }
            }
            for (idx, line) in footer_lines.iter().enumerate() {
                let before = if idx == 0 { 3600 } else { 0 };
                xml.push_str(&format!(
                    r#"    <w:p>
      <w:pPr><w:ind w:left="720"/><w:spacing w:before="{}" w:after="0"/></w:pPr>
      <w:r><w:t xml:space="preserve">{}</w:t></w:r>
    </w:p>
"#,
                    before,
                    xml_escape(line)
                ));
            }
        }
        // Section break after Title Page so Script Page 1 starts cleanly at page number 1
        xml.push_str(&format!(
            r#"    <w:p>
      <w:pPr>
        <w:sectPr>
          <w:pgSz w:w="{page_w_tw}" w:h="{page_h_tw}"/>
          <w:pgMar w:top="{margin_top_tw}" w:right="{margin_right_tw}" w:bottom="{margin_bot_tw}" w:left="{margin_left_tw}" w:header="{header_tw}" w:footer="{footer_tw}" w:gutter="0"/>
        </w:sectPr>
      </w:pPr>
    </w:p>
"#
        ));
    }

    // Main screenplay blocks (skipping omitted scenes and all blocks inside them!)
    let mut in_omitted_scene = false;
    let mut wrote_any_block = false;
    for block in &doc.blocks {
        match block {
            ContentBlock::Paragraph(p) => {
                if p.element_type == ElementType::SceneHeading {
                    in_omitted_scene = p
                        .scene_properties
                        .as_ref()
                        .map(|sp| sp.omitted)
                        .unwrap_or(false);
                }
                if in_omitted_scene {
                    continue;
                }
                write_word_paragraph(
                    &mut xml,
                    doc,
                    p,
                    !wrote_any_block,
                    margin_left_in,
                    pl.page_width_in - margin_right_in,
                );
                wrote_any_block = true;
            }
            ContentBlock::DualDialogue(dd) => {
                if in_omitted_scene {
                    continue;
                }
                wrote_any_block = true;
                // Render Dual Dialogue as a borderless 2-column table sized to fit printable page width
                let printable_w_tw =
                    inches_to_twips((pl.page_width_in - margin_left_in - margin_right_in).max(2.0));
                let dual_indent_tw = inches_to_twips(0.5).min(printable_w_tw / 6);
                let tbl_w_tw = (printable_w_tw - dual_indent_tw).max(1440);
                let col_w_tw = tbl_w_tw / 2;
                xml.push_str(&format!(
                    r#"    <w:tbl>
      <w:tblPr>
        <w:tblW w:w="{tbl_w_tw}" w:type="dxa"/>
        <w:tblInd w:w="{dual_indent_tw}" w:type="dxa"/>
        <w:tblBorders>
          <w:top w:val="none"/><w:left w:val="none"/><w:bottom w:val="none"/>
          <w:right w:val="none"/><w:insideH w:val="none"/><w:insideV w:val="none"/>
        </w:tblBorders>
      </w:tblPr>
      <w:tblGrid><w:gridCol w:w="{col_w_tw}"/><w:gridCol w:w="{col_w_tw}"/></w:tblGrid>
      <w:tr>
        <w:tc>
          <w:tcPr><w:tcW w:w="{col_w_tw}" w:type="dxa"/></w:tcPr>
"#,
                ));
                if dd.left.is_empty() {
                    xml.push_str("          <w:p/>\n");
                } else {
                    for p in &dd.left {
                        write_dual_cell_paragraph(&mut xml, doc, p);
                    }
                }
                xml.push_str(&format!(
                    r#"        </w:tc>
        <w:tc>
          <w:tcPr><w:tcW w:w="{col_w_tw}" w:type="dxa"/></w:tcPr>
"#,
                ));
                if dd.right.is_empty() {
                    xml.push_str("          <w:p/>\n");
                } else {
                    for p in &dd.right {
                        write_dual_cell_paragraph(&mut xml, doc, p);
                    }
                }
                xml.push_str("        </w:tc>\n      </w:tr>\n    </w:tbl>\n");
            }
        }
    }

    // Section properties (page size, margins, header reference, suppress page 1 number if configured)
    let title_pg = if !doc.header_and_footer.header_first_page {
        "<w:titlePg/>"
    } else {
        ""
    };
    let pg_num_start = doc.header_and_footer.starting_page.max(1);

    xml.push_str(&format!(
        r#"    <w:sectPr>
      <w:headerReference w:type="default" r:id="rId2"/>
      {title_pg}
      <w:pgNumType w:start="{pg_num_start}"/>
      <w:pgSz w:w="{page_w_tw}" w:h="{page_h_tw}"/>
      <w:pgMar w:top="{margin_top_tw}" w:right="{margin_right_tw}" w:bottom="{margin_bot_tw}" w:left="{margin_left_tw}" w:header="{header_tw}" w:footer="{footer_tw}" w:gutter="0"/>
    </w:sectPr>
  </w:body>
</w:document>
"#
    ));

    xml
}

fn write_word_paragraph(
    xml: &mut String,
    doc: &Document,
    p: &Paragraph,
    is_first: bool,
    margin_left_in: f64,
    right_margin_pos_in: f64,
) {
    let es = doc.setting_for_ref(&p.element_type);
    let left_in = p.left_indent_override.unwrap_or(es.left_indent_in);
    let right_in = p.right_indent_override.unwrap_or(es.right_indent_in);
    let ind_left = inches_to_twips((left_in - margin_left_in).max(0.0));
    let ind_right = inches_to_twips((right_margin_pos_in - right_in).max(0.0));
    let space_before = if is_first {
        0
    } else {
        pt_to_twips(
            p.space_before_override
                .unwrap_or(es.space_before_pt)
                .max(0.0),
        )
    };
    let line_tw = (es.spacing.max(1.0) * 240.0).round() as i64;
    let align = p.alignment_override.unwrap_or(es.alignment);
    let jc = match align {
        Alignment::Left => "left",
        Alignment::Center => "center",
        Alignment::Right => "right",
        Alignment::Full => "both",
    };

    let force_upper = es.style.all_caps
        || matches!(
            p.element_type,
            ElementType::SceneHeading | ElementType::Character | ElementType::Transition
        );
    let keep_next = matches!(
        p.element_type,
        ElementType::SceneHeading | ElementType::Character | ElementType::Parenthetical
    );

    xml.push_str("    <w:p>\n      <w:pPr>");
    if p.starts_new_page || es.starts_new_page {
        xml.push_str("<w:pageBreakBefore/>");
    }
    if keep_next {
        xml.push_str("<w:keepNext/>");
    }
    xml.push_str(&format!(
        r#"<w:spacing w:before="{}" w:after="0" w:line="{}" w:lineRule="auto"/><w:ind w:left="{}" w:right="{}"/><w:jc w:val="{}"/>"#,
        space_before, line_tw, ind_left, ind_right, jc
    ));
    xml.push_str("</w:pPr>\n");

    // Prepend scene number if present on SceneHeading
    if matches!(p.element_type, ElementType::SceneHeading) {
        if let Some(num) = p
            .scene_properties
            .as_ref()
            .and_then(|sp| sp.number.as_deref())
        {
            if !num.trim().is_empty() {
                xml.push_str(&format!(
                    "      <w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">{}  </w:t></w:r>\n",
                    xml_escape(num.trim())
                ));
            }
        }
    }

    write_runs_xml(
        xml,
        p,
        es.style.bold,
        es.style.italic,
        es.style.underline,
        force_upper,
    );
    xml.push_str("    </w:p>\n");
}

fn write_dual_cell_paragraph(xml: &mut String, doc: &Document, p: &Paragraph) {
    let es = doc.setting_for_ref(&p.element_type);
    let jc = match p.element_type {
        ElementType::Character => "center",
        _ => "left",
    };
    let ind_left = match p.element_type {
        ElementType::Parenthetical => 360,
        _ => 120,
    };
    let force_upper = es.style.all_caps || matches!(p.element_type, ElementType::Character);
    let before = if matches!(p.element_type, ElementType::Character) {
        240
    } else {
        0
    };
    xml.push_str(&format!(
        r#"          <w:p><w:pPr><w:spacing w:before="{}" w:after="0" w:line="240" w:lineRule="auto"/><w:ind w:left="{}" w:right="120"/><w:jc w:val="{}"/></w:pPr>"#,
        before, ind_left, jc
    ));
    write_runs_xml(
        xml,
        p,
        es.style.bold,
        es.style.italic,
        es.style.underline,
        force_upper,
    );
    xml.push_str("</w:p>\n");
}

fn write_runs_xml(
    xml: &mut String,
    p: &Paragraph,
    base_bold: bool,
    base_italic: bool,
    base_underline: bool,
    force_upper: bool,
) {
    for run in &p.runs {
        let bold = base_bold || run.style.bold;
        let italic = base_italic || run.style.italic;
        let underline = base_underline || run.style.underline;
        let strike = run.style.strikethrough;
        let upper = force_upper || run.style.all_caps;

        let text = if upper {
            run.text.to_uppercase()
        } else {
            run.text.clone()
        };

        let mut rpr = String::new();
        if bold {
            rpr.push_str("<w:b/>");
        }
        if italic {
            rpr.push_str("<w:i/>");
        }
        if underline {
            rpr.push_str(r#"<w:u w:val="single"/>"#);
        }
        if strike {
            rpr.push_str("<w:strike/>");
        }

        let parts: Vec<&str> = text.split('\n').collect();
        for (pi, part) in parts.iter().enumerate() {
            xml.push_str("      <w:r>");
            if !rpr.is_empty() {
                xml.push_str("<w:rPr>");
                xml.push_str(&rpr);
                xml.push_str("</w:rPr>");
            }
            if pi > 0 {
                xml.push_str("<w:br/>");
            }
            xml.push_str(&format!(
                "<w:t xml:space=\"preserve\">{}</w:t></w:r>\n",
                xml_escape(part)
            ));
        }
    }
}

/// Standard IEEE 802.3 CRC-32 for ZIP headers.
fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = Crc::new();
    crc.update(data);
    crc.sum()
}

/// Pure-Rust DEFLATE ZIP archive builder (compatible with Microsoft Word, LibreOffice, macOS, Windows).
fn build_zip_archive(entries: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut central_dir = Vec::new();

    for &(name, data) in entries {
        let crc = crc32_ieee(data);
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
        enc.write_all(data)
            .map_err(|e| format!("ZIP deflate write error: {}", e))?;
        let compressed = enc
            .finish()
            .map_err(|e| format!("ZIP deflate finish error: {}", e))?;

        let local_offset = out.len() as u32;
        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len() as u16;
        let comp_len = compressed.len() as u32;
        let uncomp_len = data.len() as u32;

        // Local File Header (PK\x03\x04)
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed: 2.0
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&8u16.to_le_bytes()); // compression: 8 = DEFLATE
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_len.to_le_bytes());
        out.extend_from_slice(&uncomp_len.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&compressed);

        // Central Directory Entry (PK\x01\x02)
        central_dir.extend_from_slice(b"PK\x01\x02");
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // flags
        central_dir.extend_from_slice(&8u16.to_le_bytes()); // method: DEFLATE
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // mod date
        central_dir.extend_from_slice(&crc.to_le_bytes());
        central_dir.extend_from_slice(&comp_len.to_le_bytes());
        central_dir.extend_from_slice(&uncomp_len.to_le_bytes());
        central_dir.extend_from_slice(&name_len.to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central_dir.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central_dir.extend_from_slice(&local_offset.to_le_bytes());
        central_dir.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central_dir.len() as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&central_dir);

    // End of Central Directory Record (PK\x05\x06)
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&0u16.to_le_bytes()); // disk num
    out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len

    Ok(out)
}
