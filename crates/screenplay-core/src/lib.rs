pub mod beat_svg;
pub mod calibration;
pub mod diff;
pub mod doc_import;
pub mod docx_export;
pub mod fdr_import;
pub mod fdx;
pub mod fountain;
pub mod metrics;
pub mod model;
pub mod ops;
pub mod osf_highland_import;
pub mod paginator;
pub mod pdf;
pub(crate) mod pdf_crypto;
pub mod pdf_import;
pub mod pdf_parser;
pub mod pdf_ttf;
pub mod reports;

#[cfg(test)]
mod tests {
    use crate::calibration::*;
    use crate::fdx::*;
    use crate::fountain::*;
    use crate::metrics::*;
    use crate::model::*;
    use crate::paginator::*;
    use crate::pdf::*;
    use crate::reports::*;

    #[test]
    fn fdx_round_trip_preserves_content_and_unknown_sections() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.preserved_xml_sections
            .push("<BeatBoard><Beat Title=\"Opening\"/></BeatBoard>".to_string());

        let xml = serialize_fdx(&doc).expect("serialize fdx");
        assert!(xml.contains("<FinalDraft"));
        assert!(xml.contains("<BeatBoard>"));

        let reparsed = parse_fdx(&xml).expect("parse fdx");
        assert_eq!(reparsed.blocks.len(), doc.blocks.len());
        assert_eq!(reparsed.preserved_xml_sections.len(), 1);
        assert_eq!(
            reparsed.page_layout.page_width_in,
            doc.page_layout.page_width_in
        );
    }

    #[test]
    fn us_letter_normal_is_54_lines_per_page() {
        let layout = PageLayout::us_letter_fd13();
        assert_eq!(max_lines_per_page(&layout), 54);
        assert_eq!(
            max_chars_for_width(
                &PageLayout {
                    font_profile: FontProfile::StrictTypewriter10Cpi,
                    ..layout.clone()
                },
                6.0,
                12.0
            ),
            60
        );
    }

    #[test]
    fn scene_heading_never_orphaned_at_bottom_of_page() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. ROOM - DAY",
        )));
        // Fill 50 lines with 25 1-line action paragraphs (each = 1 blank + 1 text = 2 lines -> 50 lines)
        for i in 0..25 {
            doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
                ElementType::Action,
                format!("Action beat number {}.", i),
            )));
        }
        // Now at line 51 of 54: add a new Scene Heading + Action.
        // Scene Heading requires space_before(2) + heading(1) + follower(3) = 6 lines -> must push to page 2!
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "EXT. ROOFTOP - NIGHT",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            "Rain lashes the parapet.",
        )));

        let layout = paginate(&doc);
        assert_eq!(layout.pages.len(), 2);
        assert_eq!(layout.pages[1].lines[0].text, "EXT. ROOFTOP - NIGHT");
    }

    #[test]
    fn dialogue_split_emits_more_and_contd() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. COURTROOM - DAY",
        )));
        for i in 0..22 {
            doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
                ElementType::Action,
                format!("Setup action line {}.", i),
            )));
        }
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "LAWYER",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            "First sentence of a long courtroom closing argument. \
             Second sentence continues the logic clearly and steadily. \
             Third sentence builds momentum toward the climax of the speech. \
             Fourth sentence hammers home the final undeniable truth. \
             Fifth sentence asks the jury to remember every single detail. \
             Sixth sentence concludes with absolute clarity.",
        )));

        let layout = paginate(&doc);
        assert!(layout.pages.len() >= 2);
        let p1_last = layout.pages[0].lines.last().unwrap();
        let p2_first = layout.pages[1].lines.first().unwrap();
        assert_eq!(p1_last.text, "(MORE)");
        assert_eq!(p2_first.text, "LAWYER (CONT'D)");
    }

    #[test]
    fn locked_pages_create_a_pages_without_moving_page_2() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. PAGE ONE - DAY",
        )));
        for i in 0..26 {
            doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
                ElementType::Action,
                format!("Original page one beat {}.", i),
            )));
        }
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. PAGE TWO LANDMARK - NIGHT",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            "This scene MUST stay on page 2.",
        )));

        let before = paginate(&doc);
        assert_eq!(before.pages.len(), 2);
        assert_eq!(before.pages[1].label, "2");

        lock_pages(&mut doc);

        // Insert 10 new action paragraphs on page 1 -> should spill onto page 1A while keeping page 2!
        for k in 0..10 {
            doc.blocks.insert(
                5,
                ContentBlock::Paragraph(Paragraph::new(
                    ElementType::Action,
                    format!("Inserted revision action {}.", k),
                )),
            );
        }

        let after = paginate(&doc);
        let labels: Vec<&str> = after.pages.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(labels, vec!["1", "1A", "2"]);
        assert_eq!(
            after.pages[2].lines[0].text,
            "INT. PAGE TWO LANDMARK - NIGHT"
        );
    }

    #[test]
    fn calibration_suite_reaches_page_42_and_self_verifies_pdf_100_percent() {
        let doc = generate_fd13_calibration_script();
        let layout = paginate(&doc);
        assert!(
            layout.total_pages >= 42,
            "Expected >= 42 pages, got {}",
            layout.total_pages
        );

        let pdf_bytes = export_pdf_from_layout(&doc, &layout);
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));

        // Self-verify our own PDF extractor & parity checker against our deterministic PDF!
        let report =
            compare_layout_with_reference_pdf(&layout, &pdf_bytes).expect("calibration comparison");
        assert_eq!(report.screenplay_pages, report.reference_pages);
        assert_eq!(report.page_42_matches, Some(true));
        assert_eq!(report.parity_percentage, 100.0);
    }

    #[test]
    fn fountain_round_trip_and_reports_work() {
        let sample = "Title: Test Movie\nAuthor: Jane Doe\n\nINT. CAFE - DAY\n\nRain falls outside.\n\nANNA\n(smiling)\nHello world!\n\nCUT TO:\n";
        let doc = import_fountain(sample);
        assert_eq!(doc.title_page.title, "Test Movie");
        let rep = generate_reports(&doc);
        assert_eq!(rep.total_scenes, 1);
        assert_eq!(rep.characters.len(), 1);
        assert_eq!(rep.characters[0].name, "ANNA");

        let exported = export_fountain(&doc);
        assert!(exported.contains("INT. CAFE - DAY"));
        assert!(exported.contains("ANNA"));
    }

    #[test]
    fn scene_reorder_and_replace_all_work() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. ALPHA - DAY",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            "Marco walks in.",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "EXT. BETA - NIGHT",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            "Marco looks up at the stars.",
        )));

        let new_idx = crate::ops::reorder_scene(&mut doc, 1, 0);
        assert_eq!(new_idx, Some(0));
        if let ContentBlock::Paragraph(p) = &doc.blocks[0] {
            assert_eq!(p.plain_text(), "EXT. BETA - NIGHT");
        } else {
            panic!("expected paragraph");
        }

        let replaced = crate::ops::replace_all_text(&mut doc, "marco", "Luca", false);
        assert_eq!(replaced, 2);
    }

    #[test]
    fn styled_text_runs_emit_full_fd13_attributes() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();
        let mut p = Paragraph::new(ElementType::Action, "");
        p.runs = vec![
            TextRun::plain("Plain "),
            TextRun {
                text: "BOLD+UNDERLINE".to_string(),
                style: TextStyle {
                    bold: true,
                    italic: false,
                    underline: true,
                    all_caps: false,
                    strikethrough: false,
                },
                font: None,
                size: None,
                color: None,
                revision_id: None,
            },
            TextRun::plain(" end."),
        ];
        doc.blocks.push(ContentBlock::Paragraph(p));

        let xml = serialize_fdx(&doc).expect("serialize");
        assert!(xml.contains("AdornmentStyle=\"0\""));
        assert!(xml.contains("Font=\"Courier Final Draft\""));
        assert!(xml.contains("Size=\"12\""));
        assert!(xml.contains("Style=\"Bold+Underline\""));

        let parsed = parse_fdx(&xml).expect("parse");
        if let ContentBlock::Paragraph(rp) = &parsed.blocks[0] {
            assert_eq!(rp.runs.len(), 3);
            assert!(rp.runs[1].style.bold);
            assert!(rp.runs[1].style.underline);
            assert_eq!(rp.runs[1].text, "BOLD+UNDERLINE");
        } else {
            panic!("expected paragraph");
        }
    }

    #[test]
    fn pdf_tc_multispan_watermark_euro_and_revised_only() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();
        let mut p1 = Paragraph::new(ElementType::SceneHeading, "INT. BANCA - GIORNO");
        p1.revision_id = Some(1);
        let mut p2 = Paragraph::new(ElementType::Action, "");
        p2.runs = vec![
            TextRun::plain("Prezzo: 100 € — "),
            TextRun {
                text: "URGENTE".to_string(),
                style: TextStyle {
                    bold: true,
                    italic: false,
                    underline: true,
                    all_caps: false,
                    strikethrough: false,
                },
                font: None,
                size: None,
                color: None,
                revision_id: Some(1),
            },
        ];
        p2.revision_id = Some(1);
        doc.blocks.push(ContentBlock::Paragraph(p1));
        doc.blocks.push(ContentBlock::Paragraph(p2));

        let layout = paginate(&doc);
        let opts = crate::pdf::PdfExportOptions {
            watermark_text: Some("CONFIDENTIAL - ROSSI".to_string()),
            revised_pages_only: true,
            include_title_page: false,
            include_character_highlights: true,
            sides_scenes: None,
            sides_character: None,
            embed_unicode_font: false,
            revision_set_id: None,
            color_revision_text: false,
        };
        let bytes = crate::pdf::export_pdf_with_options(&doc, &layout, &opts);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.len() > 400);
    }

    #[test]
    fn script_compare_and_reports_csv_work() {
        let mut v1 = Document::new_us_letter_screenplay();
        v1.blocks.clear();
        v1.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. STUDIO - DAY",
        )));
        v1.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            "Original line.",
        )));

        let mut v2 = v1.clone();
        v2.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            "Brand new production beat.",
        )));

        let changed = crate::ops::compare_with_previous_draft(&mut v2, &v1);
        assert_eq!(changed, 1);
        let rep = generate_reports(&v2);
        assert_eq!(rep.revised_pages.len(), 1);
        let csv = crate::reports::reports_to_csv(&rep, "scenes");
        assert!(csv.contains("SceneNumber,IntExt,Location"));
        assert!(csv.contains("STUDIO"));

        crate::ops::clear_all_revisions(&mut v2);
        let rep2 = generate_reports(&v2);
        assert_eq!(rep2.revised_pages.len(), 0);
    }

    #[test]
    fn pdf_import_reconstructs_screenplay_elements() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.title_page.enabled = false;
        let pdf_bytes = export_pdf(&doc);
        let imported = crate::pdf_import::import_pdf(&pdf_bytes).expect("import pdf");
        assert!(imported.blocks.len() >= 4);
        let has_scene = imported.blocks.iter().any(|b| match b {
            ContentBlock::Paragraph(p) => {
                p.element_type == ElementType::SceneHeading && p.plain_text().contains("PROJECTION")
            }
            _ => false,
        });
        let has_char = imported.blocks.iter().any(|b| match b {
            ContentBlock::Paragraph(p) => {
                p.element_type == ElementType::Character && p.plain_text().contains("ELENA")
            }
            _ => false,
        });
        assert!(has_scene, "Expected SceneHeading reconstructed from PDF");
        assert!(has_char, "Expected Character reconstructed from PDF");
    }

    #[test]
    fn beats_and_character_highlights_roundtrip_fdx_and_pdf() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.beats.push(BeatCard {
            id: "b1".into(),
            title: "Act 1 Turning Point".into(),
            body: "Elena discovers page 42 matches.".into(),
            color: "#FFF3B0".into(),
            x: 120.0,
            y: 80.0,
            width: 240.0,
            linked_scene_index: Some(0),
        });
        doc.character_highlights
            .insert("ELENA".into(), "#FFF3B0".into());

        let xml = serialize_fdx(&doc).expect("serialize");
        let parsed = parse_fdx(&xml).expect("parse");
        assert_eq!(parsed.beats.len(), 1);
        assert_eq!(parsed.beats[0].title, "Act 1 Turning Point");
        assert_eq!(
            parsed.character_highlights.get("ELENA").map(String::as_str),
            Some("#FFF3B0")
        );

        let pdf_bytes = export_pdf(&parsed);
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
    }

    #[test]
    fn layout_delta_only_emits_changed_pages() {
        let mut doc = generate_fd13_calibration_script();
        let layout1 = paginate(&doc);
        assert!(layout1.total_pages >= 42);

        // Edit a single word inside the first Action block on page 1 without changing line count
        let action_block = doc
            .blocks
            .iter_mut()
            .find_map(|b| match b {
                ContentBlock::Paragraph(p) if p.element_type == ElementType::Action => Some(p),
                _ => None,
            })
            .expect("action block");
        let run = action_block.runs.first_mut().expect("run");
        let orig = run.text.clone();
        run.text = format!("X{}", &orig[1..]);
        assert_ne!(run.text, orig);
        let layout2 = paginate(&doc);
        let delta = crate::paginator::diff_layout(Some(&layout1), &layout2);
        assert_eq!(delta.total_pages, layout1.total_pages);
        assert_eq!(
            delta.changed_pages.len(),
            1,
            "Only page 1 should be in LayoutDelta"
        );
        assert_eq!(delta.changed_pages[0].0, 0);
        assert!(
            delta.scenes.is_none(),
            "Unchanged scenes should be omitted from LayoutDelta"
        );
    }

    #[test]
    fn a_scenes_dual_merge_smarttype_rename_and_sides_pdf_work() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. CAFE - DAY",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "MARCO (V.O.)",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            "Hello there.",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "ANNA",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            "Hi Marco!",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "EXT. PARK - NIGHT",
        )));

        // Lock scenes -> 1, 2; then insert a new scene between 1 and 2 -> becomes 1A!
        number_and_lock_scenes(&mut doc);
        doc.blocks.insert(
            5,
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                "INT. HALLWAY - CONTINUOUS",
            )),
        );
        let lay_a = paginate(&doc);
        assert_eq!(lay_a.scenes[0].number, "1");
        assert_eq!(lay_a.scenes[1].number, "1A");
        assert_eq!(lay_a.scenes[2].number, "2");

        // Merge MARCO + ANNA into DualDialogue, then rename MARCO -> LUCA preserving (V.O.)
        let dd_idx = crate::ops::merge_into_dual_dialogue(&mut doc, 1).expect("merge dual");
        assert_eq!(dd_idx, 1);
        assert!(matches!(doc.blocks[1], ContentBlock::DualDialogue(_)));

        let renamed = crate::ops::rename_character(&mut doc, "MARCO", "LUCA", true);
        assert!(renamed >= 2);
        if let ContentBlock::DualDialogue(dd) = &doc.blocks[1] {
            assert_eq!(dd.left[0].plain_text(), "LUCA (V.O.)");
            assert!(dd.right[1].plain_text().contains("LUCA"));
        }

        let loc_renamed = crate::ops::rename_location(&mut doc, "CAFE", "BISTRO");
        assert_eq!(loc_renamed, 1);

        // Export Production Sides PDF filtered by scene "1A"
        let layout = paginate(&doc);
        let sides_pdf = crate::pdf::export_pdf_with_options(
            &doc,
            &layout,
            &crate::pdf::PdfExportOptions {
                sides_scenes: Some("1A".into()),
                ..Default::default()
            },
        );
        assert!(sides_pdf.starts_with(b"%PDF-1.4"));

        // Split DualDialogue back cleanly
        let split_idx = crate::ops::split_dual_dialogue(&mut doc, 1).expect("split dual");
        assert_eq!(split_idx, 1);
        assert!(matches!(doc.blocks[1], ContentBlock::Paragraph(_)));
    }

    #[test]
    fn cross_para_delete_dynamic_hf_and_unicode_ttf_pdf_work() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.title_page.title = "ODYSSEY".into();
        doc.title_page.draft_date = "2026-11-29".into();
        doc.header_and_footer.header_first_page = true;
        doc.header_and_footer.header_left_text = "{TITLE} — {REVISION}".into();
        doc.header_and_footer.header_right_text = "{DATE}  {PAGE}.".into();
        doc.header_and_footer.footer_visible = true;
        doc.header_and_footer.footer_first_page = true;
        doc.header_and_footer.footer_text = "Page {PAGE} / {REVISION}".into();

        // Add Greek, Cyrillic & Polish Unicode text to verify auto-TTF Type0 Identity-H embedding
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            "Hello world — Łódź, Αθήνα, Привет! €100.",
        )));

        let layout = paginate(&doc);
        assert_eq!(layout.pages[0].header_left, "ODYSSEY — Blue Rev.");
        assert_eq!(layout.pages[0].header_right, "2026-11-29  1.");
        assert_eq!(layout.pages[0].footer_text, "Page 1 / Blue Rev.");

        // Verify FDX DynamicLabel XML round-trip
        let fdx_xml = serialize_fdx(&doc).expect("serialize dynamic hf");
        assert!(fdx_xml.contains("<DynamicLabel Type=\"Active Revision\"/>"));
        assert!(fdx_xml.contains("<DynamicLabel Type=\"Page #\"/>"));
        assert!(fdx_xml.contains("<DynamicLabel Type=\"Last Revised\"/>"));

        // Verify TrueType Unicode PDF export embeds Type0 / Identity-H / FontFile2 / ToUnicode
        let pdf_bytes = export_pdf_with_options(
            &doc,
            &layout,
            &PdfExportOptions {
                embed_unicode_font: true,
                ..Default::default()
            },
        );
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
        let pdf_str = String::from_utf8_lossy(&pdf_bytes);
        assert!(pdf_str.contains("/Subtype /Type0"));
        assert!(pdf_str.contains("/Encoding /Identity-H"));
        assert!(pdf_str.contains("/CIDFontType2"));
        assert!(pdf_str.contains("/ToUnicode"));
        assert!(pdf_str.contains("/FontFile2"));
        assert!(pdf_str.contains("FCAREA+"));
        // Verify TrueType glyph subsetting shrinks the 817 KB cour.ttf PDF down to < 95 KB!
        assert!(
            pdf_bytes.len() < 95_000,
            "Expected subsetted Unicode PDF < 95 KB, got {} bytes",
            pdf_bytes.len()
        );

        // Verify continuous cross-paragraph character-level deletion preserves inline styles
        let mut p1 = Paragraph::new(ElementType::Action, "");
        p1.runs = vec![
            TextRun {
                text: "ALPHA ".into(),
                style: TextStyle {
                    bold: true,
                    ..Default::default()
                },
                revision_id: None,
                color: None,
                font: None,
                size: None,
            },
            TextRun::plain("BETA"),
        ];
        let p2 = Paragraph::new(ElementType::Action, "MIDDLE");
        let p3 = Paragraph::new(ElementType::Action, "GAMMA DELTA");
        doc.blocks = vec![
            ContentBlock::Paragraph(p1),
            ContentBlock::Paragraph(p2),
            ContentBlock::Paragraph(p3),
        ];
        let focused = crate::ops::delete_text_range(&mut doc, 0, 6, 2, 6);
        assert_eq!(focused, 0);
        assert_eq!(doc.blocks.len(), 1);
        if let ContentBlock::Paragraph(res) = &doc.blocks[0] {
            assert_eq!(res.plain_text(), "ALPHA DELTA");
            assert!(res.runs[0].style.bold);
            assert_eq!(res.runs[0].text, "ALPHA ");
        } else {
            panic!("expected merged paragraph");
        }
    }

    #[test]
    fn tier2_templates_breakdown_single_rev_pdf_docx_rtf_and_pdf_dual_styles_work() {
        // 1. Verify all 6 writing templates
        for tpl in [
            "feature",
            "feature_a4",
            "sitcom",
            "stageplay",
            "comic",
            "av_doc",
        ] {
            let d = Document::new_from_template(tpl);
            assert!(!d.blocks.is_empty());
            let lay = paginate(&d);
            assert!(lay.total_pages >= 1);
        }

        // 2. Verify FDX lossless round-trip for OutlineGroups, Bookmarks, Tags, SceneColor, Alternates
        let mut doc = Document::new_us_letter_screenplay();
        let pid0 = doc.block_id_at(0);
        let pid1 = doc.block_id_at(1);
        doc.outline_groups.push(OutlineGroup {
            id: "og1".into(),
            kind: "act".into(),
            title: "ACT I".into(),
            color: "#3B82F6".into(),
            start_block_index: 0,
            paragraph_id: pid0.clone(),
            collapsed: false,
        });
        doc.bookmarks.push(Bookmark {
            id: "bm1".into(),
            label: "Inciting Incident".into(),
            block_index: 1,
            paragraph_id: pid1.clone(),
            color: "#E8B94F".into(),
        });
        doc.tags.push(ScriptTag {
            id: "tg1".into(),
            block_index: 1,
            paragraph_id: pid1.clone(),
            text: "silver light".into(),
            category: "VFX".into(),
        });
        if let ContentBlock::Paragraph(p) = &mut doc.blocks[0] {
            p.scene_properties = Some(SceneProperties {
                color: Some("#A855F7".into()),
                ..Default::default()
            });
        }
        if let ContentBlock::Paragraph(p) = &mut doc.blocks[4] {
            p.alternates = vec![
                "Every page, every line break, identical across the entire crew.".into(),
                "Alternate punchier take for page 42.".into(),
            ];
            p.active_alternate = 1;
        }

        let fdx = serialize_fdx(&doc).expect("serialize tier2 meta");
        let reparsed = parse_fdx(&fdx).expect("reparse tier2 meta");
        assert_eq!(reparsed.outline_groups.len(), 1);
        assert_eq!(reparsed.outline_groups[0].title, "ACT I");
        assert_eq!(reparsed.bookmarks.len(), 1);
        assert_eq!(reparsed.tags.len(), 1);
        assert_eq!(reparsed.tags[0].category, "VFX");
        if let ContentBlock::Paragraph(p) = &reparsed.blocks[4] {
            assert_eq!(p.alternates.len(), 2);
            assert_eq!(p.active_alternate, 1);
        }

        // 3. Breakdown CSV + Movie Magic .sex XML export
        let lay = paginate(&doc);
        let csv = breakdown_to_csv(&doc, &lay);
        assert!(csv.contains("VFX,silver light"));
        assert!(csv.contains("Cast,ELENA"));
        let sex = breakdown_to_movie_magic_sex(&doc, &lay);
        assert!(sex.contains("<ScriptBreakdown"));
        assert!(sex.contains("<Category Name=\"VFX\">"));

        // 4. Single-color Revision PDF export (only Pink Rev. id=2)
        let mut rdoc = Document::new_us_letter_screenplay();
        rdoc.title_page.enabled = false;
        let mut p_pink = Paragraph::new(ElementType::Action, "Pink revision line on page 2.");
        p_pink.starts_new_page = true;
        p_pink.revision_id = Some(2);
        rdoc.blocks.push(ContentBlock::Paragraph(p_pink));
        let rlay = paginate(&rdoc);
        assert_eq!(rlay.pages.len(), 2);
        assert!(rlay.pages[1].revision_ids.contains(&2));
        let pink_pdf = export_pdf_with_options(
            &rdoc,
            &rlay,
            &PdfExportOptions {
                include_title_page: false,
                revision_set_id: Some(2),
                ..Default::default()
            },
        );
        let pink_pages = extract_pdf_page_lines(&pink_pdf).expect("extract pink pdf lines");
        assert_eq!(pink_pages.len(), 1);
        assert!(pink_pages[0]
            .iter()
            .any(|l| l.contains("Pink revision line")));

        // 5. RTF import with bold, italic & accented chars
        let rtf = br"{\rtf1\ansi {\fonttbl{\f0 Courier;}} INT. CAFF\'c8 - DAY\par \b Bold action\b0  and \i italic beat\i0 .\par ELENA\par Ciao!\par}";
        let rtf_doc = crate::doc_import::import_rtf(rtf).expect("import rtf");
        assert!(rtf_doc.blocks.len() >= 3);
        if let ContentBlock::Paragraph(p) = &rtf_doc.blocks[0] {
            assert_eq!(p.element_type, ElementType::SceneHeading);
            assert!(p.plain_text().contains("CAFFÈ"));
        }
        if let ContentBlock::Paragraph(p) = &rtf_doc.blocks[1] {
            assert!(p
                .runs
                .iter()
                .any(|r| r.style.bold && r.text.contains("Bold action")));
            assert!(p
                .runs
                .iter()
                .any(|r| r.style.italic && r.text.contains("italic beat")));
        }

        // 6. PDF import reconstructing BOTH Dual Dialogue AND Bold/Italic styles
        let mut ddoc = Document::new_us_letter_screenplay();
        ddoc.title_page.enabled = false;
        let mut styled_act = Paragraph::new(ElementType::Action, "");
        styled_act.runs = vec![
            TextRun {
                text: "SUDDENLY ".into(),
                style: TextStyle {
                    bold: true,
                    ..Default::default()
                },
                font: None,
                size: None,
                color: None,
                revision_id: None,
            },
            TextRun {
                text: "a quiet whisper.".into(),
                style: TextStyle {
                    italic: true,
                    ..Default::default()
                },
                font: None,
                size: None,
                color: None,
                revision_id: None,
            },
        ];
        ddoc.blocks.push(ContentBlock::Paragraph(styled_act));
        ddoc.blocks
            .push(ContentBlock::DualDialogue(DualDialogueBlock {
                id: "dd-pdf".into(),
                left: vec![
                    Paragraph::new(ElementType::Character, "MARCO"),
                    Paragraph::new(ElementType::Dialogue, "Don't touch the wire!"),
                ],
                right: vec![
                    Paragraph::new(ElementType::Character, "ANNA"),
                    Paragraph::new(ElementType::Dialogue, "Already cutting the red one!"),
                ],
            }));
        let pdf_buf = export_pdf(&ddoc);
        let imported_pdf = crate::pdf_import::import_pdf(&pdf_buf).expect("import styled dual pdf");
        assert!(imported_pdf
            .blocks
            .iter()
            .any(|b| matches!(b, ContentBlock::DualDialogue(_))));
        assert!(imported_pdf.blocks.iter().any(|b| match b {
            ContentBlock::Paragraph(p) =>
                p.runs.iter().any(|r| r.style.bold) && p.runs.iter().any(|r| r.style.italic),
            _ => false,
        }));
    }

    #[test]
    fn paragraph_id_anchoring_survives_insertions_and_real_docx_zip_imports() {
        // 1. Verify immutable paragraph_id anchoring survives insertions at block 0
        let mut doc = Document::new_us_letter_screenplay();
        let target_pid = doc.block_id_at(1).expect("pid");
        doc.bookmarks.push(Bookmark {
            id: "bm-stable".into(),
            label: "Key Beat".into(),
            block_index: 1,
            paragraph_id: Some(target_pid.clone()),
            color: "#E8B94F".into(),
        });
        doc.tags.push(ScriptTag {
            id: "tg-stable".into(),
            block_index: 1,
            paragraph_id: Some(target_pid.clone()),
            text: "silver light".into(),
            category: "VFX".into(),
        });

        // Insert 2 new blocks at the very top of the script!
        doc.blocks.insert(
            0,
            ContentBlock::Paragraph(Paragraph::new(ElementType::Action, "NEW OPENING 1")),
        );
        doc.blocks.insert(
            0,
            ContentBlock::Paragraph(Paragraph::new(ElementType::Action, "NEW OPENING 2")),
        );

        // Resolved live index must automatically shift from 1 -> 3!
        assert_eq!(
            doc.resolve_block_index(doc.bookmarks[0].paragraph_id.as_deref(), 1),
            3
        );
        assert_eq!(
            doc.resolve_block_index(doc.tags[0].paragraph_id.as_deref(), 1),
            3
        );

        // Serializing & reloading FDX persists the updated index (3) and re-hydrates paragraph_id cleanly!
        let fdx = serialize_fdx(&doc).expect("serialize anchored");
        let reloaded = parse_fdx(&fdx).expect("reload anchored");
        assert_eq!(reloaded.bookmarks[0].block_index, 3);
        assert_eq!(reloaded.tags[0].block_index, 3);
        assert!(reloaded.tags[0].paragraph_id.is_some());

        // 2. Build a minimal valid Stored-method ZIP archive containing `word/document.xml`
        let doc_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>INT. LAB - NIGHT</w:t></w:r></w:p>
    <w:p>
      <w:r><w:rPr><w:b/></w:rPr><w:t>FLASH!</w:t></w:r>
      <w:r><w:rPr><w:i/></w:rPr><w:t> Silent smoke rises.</w:t></w:r>
    </w:p>
    <w:p><w:r><w:t>MARCO</w:t></w:r></w:p>
    <w:p><w:r><w:t>It worked.</w:t></w:r></w:p>
  </w:body>
</w:document>"#;
        let entry_name = b"word/document.xml";
        let mut zip: Vec<u8> = Vec::new();
        // Local File Header
        zip.extend_from_slice(b"PK\x03\x04");
        zip.extend_from_slice(&20u16.to_le_bytes()); // version
        zip.extend_from_slice(&0u16.to_le_bytes()); // flags
        zip.extend_from_slice(&0u16.to_le_bytes()); // method = Stored
        zip.extend_from_slice(&0u32.to_le_bytes()); // time/date
        zip.extend_from_slice(&0u32.to_le_bytes()); // crc
        zip.extend_from_slice(&(doc_xml.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(doc_xml.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(entry_name.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes()); // extra len
        zip.extend_from_slice(entry_name);
        zip.extend_from_slice(doc_xml);

        let cd_offset = zip.len() as u32;
        // Central Directory Header
        zip.extend_from_slice(b"PK\x01\x02");
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes()); // method = Stored
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&(doc_xml.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(doc_xml.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(entry_name.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes()); // local header offset
        zip.extend_from_slice(entry_name);
        let cd_size = (zip.len() as u32) - cd_offset;

        // End of Central Directory
        zip.extend_from_slice(b"PK\x05\x06");
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&cd_size.to_le_bytes());
        zip.extend_from_slice(&cd_offset.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());

        let docx_doc = crate::doc_import::import_docx(&zip).expect("import docx zip");
        assert_eq!(docx_doc.blocks.len(), 4);
        if let ContentBlock::Paragraph(p0) = &docx_doc.blocks[0] {
            assert_eq!(p0.element_type, ElementType::SceneHeading);
        }
        if let ContentBlock::Paragraph(p1) = &docx_doc.blocks[1] {
            assert!(p1
                .runs
                .iter()
                .any(|r| r.style.bold && r.text.contains("FLASH!")));
            assert!(p1
                .runs
                .iter()
                .any(|r| r.style.italic && r.text.contains("Silent smoke")));
        }
        if let ContentBlock::Paragraph(p2) = &docx_doc.blocks[2] {
            assert_eq!(p2.element_type, ElementType::Character);
        }
        if let ContentBlock::Paragraph(p3) = &docx_doc.blocks[3] {
            assert_eq!(p3.element_type, ElementType::Dialogue);
        }
    }

    #[test]
    fn visual_diff_docx_export_and_beat_connections_work() {
        // 1. Word-level Visual Diff + Diff PDF
        let mut baseline = Document::new_us_letter_screenplay();
        baseline.blocks = vec![
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                "INT. STUDIO - DAY",
            )),
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::Action,
                "Elena opens the dusty red folder slowly.",
            )),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "ELENA")),
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::Dialogue,
                "This is old dialogue.",
            )),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Action, "Deleted beat line.")),
        ];

        let mut current = baseline.clone();
        current.blocks = vec![
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                "INT. STUDIO - DAY",
            )),
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::Action,
                "Elena opens the blue leather folder rapidly — €500, Łódź, Ωμέγα.",
            )),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "ELENA")),
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::Dialogue,
                "This is old dialogue.",
            )),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Transition, "CUT TO:")),
        ];

        let diff = crate::diff::compute_script_diff(&current, &baseline, "draft1.fdx");
        assert_eq!(diff.unchanged_blocks, 3);
        assert_eq!(diff.modified_blocks, 1);
        assert_eq!(diff.deleted_blocks, 1);
        assert_eq!(diff.added_blocks, 1);
        assert!(diff.words_added > 0 && diff.words_deleted > 0);
        let mod_entry = diff
            .entries
            .iter()
            .find(|e| e.kind == crate::diff::DiffEntryKind::Modified)
            .expect("modified entry");
        assert!(mod_entry
            .tokens
            .iter()
            .any(|t| t.kind == crate::diff::DiffTokenKind::Delete && t.text.contains("red")));
        assert!(mod_entry
            .tokens
            .iter()
            .any(|t| t.kind == crate::diff::DiffTokenKind::Insert && t.text.contains("blue")));

        let diff_pdf =
            crate::diff::export_diff_pdf(&current, &diff, false).expect("export diff pdf");
        assert!(diff_pdf.starts_with(b"%PDF-1.4"));
        assert!(diff_pdf.len() > 800 && diff_pdf.len() < 80_000);
        if crate::pdf_ttf::EmbeddedCourierFamily::load_system_courier().is_some() {
            let s = String::from_utf8_lossy(&diff_pdf);
            assert!(
                s.contains("FCDREG+"),
                "Diff PDF must embed subsetted TrueType Courier"
            );
            assert!(s.contains("/Identity-H") && s.contains("/ToUnicode"));
        }

        // 2. Pure-Rust .docx export -> re-import round-trip (with accents, styles, dual dialogue)
        let mut docx_src = Document::new_us_letter_screenplay();
        docx_src.title_page.enabled = true;
        docx_src.title_page.title = "LA CITTÀ PERDUTA".to_string();
        let mut styled_action = Paragraph::new(ElementType::Action, "");
        styled_action.runs = vec![
            TextRun {
                text: "PERCHÉ ".to_string(),
                style: TextStyle {
                    bold: true,
                    ..Default::default()
                },
                font: None,
                size: None,
                color: None,
                revision_id: None,
            },
            TextRun {
                text: "piove ancora?".to_string(),
                style: TextStyle {
                    italic: true,
                    ..Default::default()
                },
                font: None,
                size: None,
                color: None,
                revision_id: None,
            },
        ];
        docx_src.blocks = vec![
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                "INT. CAFFÈ ROMA - NOTTE",
            )),
            ContentBlock::Paragraph(styled_action),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "MARCO")),
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::Dialogue,
                "Così sia — non è finita qui.",
            )),
        ];
        let docx_bytes = crate::docx_export::export_docx_bytes(&docx_src).expect("export docx");
        assert!(docx_bytes.starts_with(b"PK\x03\x04"));
        let reimported = crate::doc_import::import_docx(&docx_bytes).expect("reimport docx");
        let joined: String = reimported
            .blocks
            .iter()
            .filter_map(|b| match b {
                ContentBlock::Paragraph(p) => Some(p.plain_text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("CAFFÈ ROMA"));
        assert!(joined.contains("PERCHÉ"));
        assert!(joined.contains("Così sia"));

        // 3. Beat Board connections & lane template FDX round-trip
        docx_src.beat_board_template = "save_the_cat".to_string();
        let b1 = BeatCard {
            id: "b-1".into(),
            title: "Opening Image".into(),
            body: "Start".into(),
            color: "#D8ECFF".into(),
            x: 40.0,
            y: 80.0,
            width: 248.0,
            linked_scene_index: Some(0),
        };
        let b2 = BeatCard {
            id: "b-2".into(),
            title: "Catalyst".into(),
            body: "Inciting".into(),
            color: "#FFF3B0".into(),
            x: 380.0,
            y: 80.0,
            width: 248.0,
            linked_scene_index: None,
        };
        docx_src.beats = vec![b1, b2];
        docx_src.beat_connections = vec![BeatConnection {
            id: "conn-1".into(),
            from_id: "b-1".into(),
            to_id: "b-2".into(),
            label: "causes".into(),
        }];
        let xml = serialize_fdx(&docx_src).expect("serialize fdx with beat links");
        assert!(xml.contains("BeatBoardConfig"));
        assert!(xml.contains("BeatLink"));
        let reparsed = parse_fdx(&xml).expect("parse fdx with beat links");
        assert_eq!(reparsed.beat_board_template, "save_the_cat");
        assert_eq!(reparsed.beat_connections.len(), 1);
        assert_eq!(reparsed.beat_connections[0].from_id, "b-1");
        assert_eq!(reparsed.beat_connections[0].to_id, "b-2");
        assert_eq!(reparsed.beat_connections[0].label, "causes");
    }

    #[test]
    fn universal_pdf_import_handles_td_bfrange_array_objstm_and_unicode_roundtrip() {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;

        let deflate = |s: &[u8]| -> Vec<u8> {
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
            enc.write_all(s).unwrap();
            enc.finish().unwrap()
        };

        // 1. Construct a real PDF 1.5 with:
        // - Single BT..ET block using Td, TD, T*, and TJ kerning spaces (no Tm!)
        // - TWO separate fonts (/F1 and /F2) with DIFFERENT ToUnicode CMaps mapping the SAME code <0001>
        // - Array-form `beginbfrange`: `<0001> <0004> [<004A> <0055> <0052> <0059>]` ("JURY")
        // - `/Page` object stored inside a compressed PDF 1.5 `/Type /ObjStm` object stream!
        let cmap_f1 = deflate(
            b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n\
1 beginbfrange\n<0001> <0004> [<004A> <0055> <0052> <0059>]\nendbfrange\n\
1 beginbfchar\n<0005> <0020>\nendbfchar\n\
endcmap end end",
        );
        let cmap_f2 = deflate(
            b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n\
1 beginbfrange\n<0001> <0004> [<004E> <004F> <0054> <0021>]\nendbfrange\n\
endcmap end end",
        );
        let page_content = deflate(
            b"BT\n\
/F3 12 Tf\n\
108 700 Td\n\
(INT. JURY ROOM - DAY) Tj\n\
0 -24 TD\n\
[(Twelve) -220 (jurors) -220 (sit) -220 (in) -220 (silence.)] TJ\n\
144 -24 Td\n\
/F1 12 Tf\n\
<0001000200030004> Tj\n\
-72 -12 Td\n\
/F2 12 Tf\n\
<0001000200030004> Tj\n\
ET\n",
        );
        let objstm_body = deflate(
            b"10 0 << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R /F2 5 0 R /F3 7 0 R >> >> /Contents 8 0 R >>",
        );

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.5\n");
        pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [10 0 R] /Count 1 >>\nendobj\n");
        pdf.extend_from_slice(
            b"3 0 obj\n<< /Type /Font /Subtype /Type0 /BaseFont /Courier /Encoding /Identity-H /ToUnicode 4 0 R >>\nendobj\n",
        );
        pdf.extend_from_slice(
            format!(
                "4 0 obj\n<< /Length {} /Filter /FlateDecode >>\nstream\n",
                cmap_f1.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&cmap_f1);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
        pdf.extend_from_slice(
            b"5 0 obj\n<< /Type /Font /Subtype /Type0 /BaseFont /Courier /Encoding /Identity-H /ToUnicode 6 0 R >>\nendobj\n",
        );
        pdf.extend_from_slice(
            format!(
                "6 0 obj\n<< /Length {} /Filter /FlateDecode >>\nstream\n",
                cmap_f2.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&cmap_f2);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
        pdf.extend_from_slice(
            b"7 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>\nendobj\n",
        );
        pdf.extend_from_slice(
            format!(
                "8 0 obj\n<< /Length {} /Filter /FlateDecode >>\nstream\n",
                page_content.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&page_content);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
        pdf.extend_from_slice(
            format!(
                "9 0 obj\n<< /Type /ObjStm /N 1 /First 5 /Length {} /Filter /FlateDecode >>\nstream\n",
                objstm_body.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&objstm_body);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
        pdf.extend_from_slice(b"trailer\n<< /Root 1 0 R >>\n%%EOF\n");

        let imported = crate::pdf_import::import_pdf(&pdf)
            .expect("import PDF 1.5 ObjStm + Td + bfrange array");
        let texts: Vec<(ElementType, String)> = imported
            .blocks
            .iter()
            .filter_map(|b| match b {
                ContentBlock::Paragraph(p) => Some((p.element_type.clone(), p.plain_text())),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts.len(),
            4,
            "expected 4 reconstructed screenplay blocks, got {:?}",
            texts
        );
        assert_eq!(
            texts[0],
            (
                ElementType::SceneHeading,
                "INT. JURY ROOM - DAY".to_string()
            )
        );
        assert_eq!(
            texts[1],
            (
                ElementType::Action,
                "Twelve jurors sit in silence.".to_string()
            )
        );
        assert_eq!(texts[2], (ElementType::Character, "JURY".to_string()));
        assert_eq!(texts[3], (ElementType::Dialogue, "NOT!".to_string()));

        // 2. Round-trip our own embedded Unicode TrueType subsetted PDF back through import_pdf!
        let mut src = Document::new_us_letter_screenplay();
        src.blocks = vec![
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                "INT. ASTRONAVE - NOTTE",
            )),
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::Action,
                "Silenzio assoluto. Luci blu.",
            )),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "HAL")),
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::Dialogue,
                "Mi dispiace Dave, temo di non poterlo fare.",
            )),
        ];
        let lay = paginate(&src);
        let opts = PdfExportOptions {
            embed_unicode_font: true,
            ..Default::default()
        };
        let pdf_bytes = export_pdf_with_options(&src, &lay, &opts);
        let roundtripped = crate::pdf_import::import_pdf(&pdf_bytes).expect("reimport unicode PDF");
        let joined: String = roundtripped
            .blocks
            .iter()
            .filter_map(|b| match b {
                ContentBlock::Paragraph(p) => Some(p.plain_text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("INT. ASTRONAVE - NOTTE"), "got: {}", joined);
        assert!(joined.contains("Mi dispiace Dave"), "got: {}", joined);
    }

    #[test]
    fn security_hardening_guards_parsers_and_csv_exports() {
        // 1. Malformed RTF with multi-byte UTF-8 right after `\'` and deep `{` nesting must NOT panic
        let mut nasty_rtf = String::from("{\\rtf1 ");
        for _ in 0..400 {
            nasty_rtf.push('{');
        }
        nasty_rtf.push_str("\\'€ INT. SAFE ROOM - DAY \\par Hello");
        for _ in 0..400 {
            nasty_rtf.push('}');
        }
        nasty_rtf.push('}');
        let rtf_doc =
            crate::doc_import::import_rtf(nasty_rtf.as_bytes()).expect("malformed rtf safe");
        assert!(!rtf_doc.blocks.is_empty());

        // 2. Malformed PDF with huge `/Length` integer overflow & deep `/Pages` tree must NOT panic
        let mut nasty_pdf = String::from(
            "%PDF-1.5\n\
             1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
             2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n",
        );
        for id in 3usize..90 {
            nasty_pdf.push_str(&format!(
                "{} 0 obj << /Type /Pages /Kids [{} 0 R] >> endobj\n",
                id,
                id + 1
            ));
        }
        nasty_pdf.push_str(
            "90 0 obj << /Length 18446744073709551615 >>\nstream\nBT (SAFE) Tj ET\nendstream\nendobj\n\
             trailer << /Root 1 0 R >>\n%%EOF\n",
        );
        let _ = crate::pdf_parser::extract_universal_pdf_pages(nasty_pdf.as_bytes());
        let _ = crate::calibration::extract_pdf_styled_pages(nasty_pdf.as_bytes());

        // 3. CSV formula injection neutralization in production reports & breakdown exports
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks = vec![
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                "INT. =HYPERLINK(\"https://evil.example\") - DAY",
            )),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "+1+1")),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Dialogue, "Test line.")),
        ];
        doc.tags.push(ScriptTag {
            id: "t-sec".into(),
            block_index: 0,
            paragraph_id: doc.block_id_at(0),
            text: "@SUM(1,1)".into(),
            category: "Props".into(),
        });
        let lay = paginate(&doc);
        let reps = crate::reports::generate_reports_from_layout(&doc, &lay);
        let char_csv = crate::reports::reports_to_csv(&reps, "characters");
        assert!(
            char_csv.contains("'+1+1"),
            "expected neutralized + formula: {}",
            char_csv
        );
        let loc_csv = crate::reports::reports_to_csv(&reps, "locations");
        assert!(
            loc_csv.contains("'=HYPERLINK"),
            "expected neutralized = formula: {}",
            loc_csv
        );
        let bd_csv = crate::reports::breakdown_to_csv(&doc, &lay);
        assert!(
            bd_csv.contains("'@SUM(1,1)"),
            "expected neutralized @ formula: {}",
            bd_csv
        );
    }

    #[test]
    fn wrap_cache_and_bundled_courier_prime_work() {
        let mut doc = generate_fd13_calibration_script();
        let mut cache = crate::paginator::PaginationWrapCache::new();
        let cached_1 = crate::paginator::paginate_with_cache(&doc, &mut cache);
        let fresh_1 = paginate(&doc);
        assert_eq!(cached_1, fresh_1);
        assert!(cache.len() > 20, "expected wrap cache to populate entries");

        // Mutate a single paragraph and verify cached repagination matches fresh pagination bit-for-bit
        if let Some(ContentBlock::Paragraph(p)) = doc.blocks.get_mut(2) {
            p.runs = vec![TextRun::plain(
                "A freshly edited action line that wraps cleanly across multiple lines inside the calibration script.",
            )];
        }
        let cached_2 = crate::paginator::paginate_with_cache(&doc, &mut cache);
        let fresh_2 = paginate(&doc);
        assert_eq!(cached_2, fresh_2);

        // Mutate page layout (A4) and verify fingerprint invalidates wrap cache automatically
        doc.page_layout.page_height_in = 11.69;
        let cached_3 = crate::paginator::paginate_with_cache(&doc, &mut cache);
        let fresh_3 = paginate(&doc);
        assert_eq!(cached_3, fresh_3);

        // Verify bundled Courier Prime (SIL OFL) loads and embeds cleanly for Latin + Euro text
        let fam = crate::pdf_ttf::EmbeddedCourierFamily::load_for_chars(
            "INT. CAFFÈ ROMA — NOTTE €50 Łódź".chars(),
        )
        .expect("bundled Courier Prime must always load cross-platform");
        assert_eq!(fam.faces[0].postscript_name, "CourierPrime");
    }

    #[test]
    fn compact_pdf16_objstm_and_top_down_ctm_import_cleanly() {
        use flate2::{write::ZlibEncoder, Compression};
        use std::io::Write;

        let compress = |raw: &[u8]| -> Vec<u8> {
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
            enc.write_all(raw).expect("compress");
            enc.finish().expect("finish")
        };

        // Compact PDF 1.6 /ObjStm (no spaces before `/` or `>>`) holding Catalog, Pages, and 2 Page dicts
        let obj1 = b"<</Type/Catalog/Pages 2 0 R>>";
        let obj2 = b"<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2/MediaBox[0 0 612 792]>>";
        let obj3 = b"<</Type/Page/Parent 2 0 R/Contents 5 0 R>>";
        let obj4 = b"<</Type/Page/Parent 2 0 R/Contents 6 0 R>>";
        let off2 = obj1.len();
        let off3 = off2 + obj2.len();
        let off4 = off3 + obj3.len();
        let header = format!("1 0 2 {} 3 {} 4 {} ", off2, off3, off4);
        let first_off = header.len();
        let mut objstm_raw = header.into_bytes();
        objstm_raw.extend_from_slice(obj1);
        objstm_raw.extend_from_slice(obj2);
        objstm_raw.extend_from_slice(obj3);
        objstm_raw.extend_from_slice(obj4);
        let objstm_z = compress(&objstm_raw);

        // Page 1: Multi-line centered Title Page (standard bottom-up coords)
        let page1_stream = b"BT 24 0 0 24 278 665 Tm /F1 1 Tf (Live) Tj ET \
            BT 24 0 0 24 299 617 Tm /F1 1 Tf (2) Tj ET \
            BT 24 0 0 24 278 569 Tm /F1 1 Tf (Tell) Tj ET \
            BT 12 0 0 12 281 425 Tm /F1 1 Tf (Written) Tj ET \
            BT 18 0 0 18 295 382 Tm /F1 1 Tf (by) Tj ET \
            BT 18 0 0 18 240 346 Tm /F1 1 Tf (Jane Doe) Tj ET";
        let page1_z = compress(page1_stream);

        // Page 2: Top-down `1 0 0 -1 0 792 cm` + `12 0 0 -12 x y Tm` (Acrobat/Quartz style)
        let page2_stream = b"q 1 0 0 -1 0 792 cm BT 12 0 0 -12 396 85 Tm /F1 1 Tf (FADE IN:) Tj ET Q \
            q 1 0 0 -1 0 792 cm BT 12 0 0 -12 108 109 Tm /F1 1 Tf (INT. ROW HOUSE - DAY) Tj ET Q \
            q 1 0 0 -1 0 792 cm BT 12 0 0 -12 108 133 Tm /F1 1 Tf (First action line at top.) Tj ET Q \
            q 1 0 0 -1 0 792 cm BT 12 0 0 -12 108 145 Tm /F1 1 Tf (Second action line below.) Tj ET Q \
            q 1 0 0 -1 0 792 cm BT 12 0 0 -12 108 205 Tm /F1 1 Tf (INT. APARTMENT - NIGHT) Tj ET Q \
            q 1 0 0 -1 0 792 cm BT 12 0 0 -12 108 229 Tm /F1 1 Tf (Bottom scene action.) Tj ET Q";
        let page2_z = compress(page2_stream);

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.6\r\n");
        pdf.extend_from_slice(
            format!(
                "10 0 obj\r<</Filter/FlateDecode/First {}/Length {}/N 4/Type/ObjStm>>stream\r\n",
                first_off,
                objstm_z.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&objstm_z);
        pdf.extend_from_slice(b"\r\nendstream\rendobj\r");
        pdf.extend_from_slice(
            format!(
                "5 0 obj\r<</Filter/FlateDecode/Length {}>>stream\r\n",
                page1_z.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&page1_z);
        pdf.extend_from_slice(b"\r\nendstream\rendobj\r");
        pdf.extend_from_slice(
            format!(
                "6 0 obj\r<</Filter/FlateDecode/Length {}>>stream\r\n",
                page2_z.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&page2_z);
        pdf.extend_from_slice(b"\r\nendstream\rendobj\rtrailer<</Root 1 0 R>>\r%%EOF\r");

        let doc = crate::pdf_import::import_pdf(&pdf).expect("import compact PDF 1.6");
        assert!(doc.title_page.enabled);
        assert_eq!(doc.title_page.title, "Live 2 Tell");
        assert_eq!(doc.title_page.author, "Jane Doe");

        let texts: Vec<String> = doc
            .blocks
            .iter()
            .filter_map(|b| match b {
                ContentBlock::Paragraph(p) => Some(p.plain_text()),
                _ => None,
            })
            .collect();
        assert_eq!(texts[0], "FADE IN:");
        assert_eq!(texts[1], "INT. ROW HOUSE - DAY");
        assert!(
            texts[2].starts_with("First action line at top.")
                && texts[2].ends_with("Second action line below."),
            "Expected top-to-bottom paragraph merge, got: {:?}",
            texts[2]
        );
        assert_eq!(texts[3], "INT. APARTMENT - NIGHT");
        assert_eq!(texts[4], "Bottom scene action.");
    }

    #[test]
    fn apply_format_template_switches_feature_to_tv_drama_and_stageplay_in_place() {
        let mut doc = Document::new_from_template("feature");
        let original_block_count = doc.blocks.len();
        let original_first_text = match &doc.blocks[0] {
            ContentBlock::Paragraph(p) => p.plain_text(),
            _ => String::new(),
        };
        let mut cache = crate::paginator::PaginationWrapCache::new();
        let lay_feature = crate::paginator::paginate_with_cache(&doc, &mut cache);
        assert!(
            !lay_feature.pages[0].lines[0].spans[0].style.bold,
            "Feature film scene headings default to non-bold"
        );

        // Switch existing script to 1-Hour TV Drama without losing text
        doc.apply_format_template("tv_drama_1hr");
        assert_eq!(doc.blocks.len(), original_block_count);
        if let ContentBlock::Paragraph(p) = &doc.blocks[0] {
            assert_eq!(p.plain_text(), original_first_text);
        }
        let lay_tv = crate::paginator::paginate_with_cache(&doc, &mut cache);
        assert!(
            lay_tv.pages[0].lines[0].spans[0].style.bold,
            "1-Hour TV Drama scene headings must immediately update to bold on repagination"
        );
        assert!(
            doc.setting_for(&ElementType::Custom("New Act".to_string()))
                .starts_new_page
        );

        // Switch to Stageplay (centered character + italic indented stage directions) and verify instant reflow
        doc.apply_format_template("stageplay");
        let lay_stage = crate::paginator::paginate_with_cache(&doc, &mut cache);
        let action_line = lay_stage.pages[0]
            .lines
            .iter()
            .find(|l| l.element_type == ElementType::Action)
            .expect("action line");
        assert!(action_line.spans[0].style.italic);
        assert!(action_line.x_pt >= 2.9 * 72.0);
    }

    #[test]
    fn legacy_fdr_import_supports_binary_zlib_utf16_and_exports_fdx_and_pdf() {
        use flate2::{write::ZlibEncoder, Compression};
        use std::io::Write;

        let script_body = "FADE IN:\r\
            INT. OLD EDITING BAY - NIGHT\r\
            Dusty reels sit beside a glowing monitor.\r\
            MARA\r\
            (softly)\r\
            We rescued the whole script from 2003.\r\
            CUT TO:\r";

        // 1. Uncompressed FD5! binary with trailing font & SmartType metadata noise
        let mut fd5 = Vec::new();
        fd5.extend_from_slice(b"FD5!\x00\x01\x00\x00\x00\x00");
        fd5.extend_from_slice(script_body.as_bytes());
        fd5.extend_from_slice(b"\x00\x00\x00Courier Final Draft\x00\x00Scene Heading\rAction\rCharacter\rParenthetical\rDialogue\rTransition\x00");

        let doc1 = crate::fdr_import::import_fdr(&fd5).expect("import uncompressed FD5!");
        assert_eq!(doc1.blocks.len(), 7);
        assert!(
            matches!(&doc1.blocks[0], ContentBlock::Paragraph(p) if p.element_type == ElementType::Transition)
        );
        assert!(
            matches!(&doc1.blocks[1], ContentBlock::Paragraph(p) if p.element_type == ElementType::SceneHeading && p.plain_text() == "INT. OLD EDITING BAY - NIGHT")
        );
        assert!(
            matches!(&doc1.blocks[3], ContentBlock::Paragraph(p) if p.element_type == ElementType::Character && p.plain_text() == "MARA")
        );
        assert!(
            matches!(&doc1.blocks[4], ContentBlock::Paragraph(p) if p.element_type == ElementType::Parenthetical)
        );
        assert!(
            matches!(&doc1.blocks[5], ContentBlock::Paragraph(p) if p.element_type == ElementType::Dialogue)
        );

        // Verify direct conversion from legacy `.fdr` to modern `.fdx` XML and `.pdf`!
        let fdx_xml = serialize_fdx(&doc1).expect("export .fdr to .fdx");
        assert!(fdx_xml.contains("INT. OLD EDITING BAY - NIGHT"));
        let pdf_bytes = export_pdf(&doc1);
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));

        // 2. Zlib-compressed FD7! binary container
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(script_body.as_bytes()).expect("compress fdr");
        let zbytes = enc.finish().expect("finish fdr");
        let mut fd7_z = Vec::new();
        fd7_z.extend_from_slice(b"FD7!\x00\x02\x00\x00");
        fd7_z.extend_from_slice(&zbytes);
        fd7_z.extend_from_slice(b"\x00\x00Courier Final Draft\x00");

        let doc2 = crate::fdr_import::import_fdr(&fd7_z).expect("import zlib FD7!");
        assert_eq!(doc2.blocks.len(), 7);

        // 3. UTF-16LE FD7! binary container
        let mut fd7_u16 = Vec::new();
        fd7_u16.extend_from_slice(b"FD7!\x00\x03\x00\x00");
        for u in script_body.encode_utf16() {
            fd7_u16.extend_from_slice(&u.to_le_bytes());
        }
        fd7_u16.extend_from_slice(b"\x00\x00\x00\x00");

        let doc3 = crate::fdr_import::import_fdr(&fd7_u16).expect("import UTF-16LE FD7!");
        assert_eq!(doc3.blocks.len(), 7);
    }

    #[test]
    fn element_spacing_double_spaced_sitcom_dialogue_is_honored() {
        let mut doc = Document::new_from_template("sitcom");
        // Append a multi-line Dialogue block (Sitcom sets Dialogue spacing = 2.0)
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "JERRY",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            "This is a multi-line sitcom dialogue block that wraps across at least three lines so we can verify double spacing in y_pt coordinates.",
        )));

        let layout = paginate(&doc);
        let lh = layout.line_height_pt;
        let dial_lines: Vec<&crate::paginator::PositionedLine> = layout
            .pages
            .iter()
            .flat_map(|p| p.lines.iter())
            .filter(|l| {
                l.kind == crate::paginator::LineKind::Content
                    && l.element_type == ElementType::Dialogue
                    && l.text.contains("multi-line")
                    || (l.kind == crate::paginator::LineKind::Content
                        && l.element_type == ElementType::Dialogue
                        && l.block_index == doc.blocks.len() - 1)
            })
            .collect();

        assert!(
            dial_lines.len() >= 3,
            "expected >= 3 wrapped lines, got {}",
            dial_lines.len()
        );
        let delta_01 = dial_lines[1].y_pt - dial_lines[0].y_pt;
        let delta_12 = dial_lines[2].y_pt - dial_lines[1].y_pt;
        assert!(
            (delta_01 - 2.0 * lh).abs() < 0.01,
            "expected double-spaced stride {:.2}, got {:.2}",
            2.0 * lh,
            delta_01
        );
        assert!(
            (delta_12 - 2.0 * lh).abs() < 0.01,
            "expected double-spaced stride {:.2}, got {:.2}",
            2.0 * lh,
            delta_12
        );

        // Switching to 1-Hour TV Drama (single-spaced Dialogue) must collapse back to 1.0 * lh
        doc.apply_format_template("tv_drama_1hr");
        let drama_layout = paginate(&doc);
        let drama_lh = drama_layout.line_height_pt;
        let drama_lines: Vec<&crate::paginator::PositionedLine> = drama_layout
            .pages
            .iter()
            .flat_map(|p| p.lines.iter())
            .filter(|l| {
                l.kind == crate::paginator::LineKind::Content
                    && l.block_index == doc.blocks.len() - 1
            })
            .collect();
        assert!(drama_lines.len() >= 3);
        let drama_delta = drama_lines[1].y_pt - drama_lines[0].y_pt;
        assert!(
            (drama_delta - drama_lh).abs() < 0.01,
            "expected single-spaced stride {:.2}, got {:.2}",
            drama_lh,
            drama_delta
        );
    }

    #[test]
    fn incremental_checkpoint_pagination_is_bit_for_bit_identical() {
        let mut doc = generate_fd13_calibration_script();
        let mut cache = PaginationWrapCache::new();

        // Warm cache & build scene-boundary checkpoints across 42+ pages
        let base_cached = paginate_with_cache(&doc, &mut cache);
        let base_fresh = paginate(&doc);
        assert_eq!(format!("{:?}", base_cached), format!("{:?}", base_fresh));

        // 1. Edit near the end of the 42-page script (resumes from late checkpoint!)
        let late_idx = doc.blocks.len() - 3;
        if let ContentBlock::Paragraph(p) = &mut doc.blocks[late_idx] {
            p.runs = vec![TextRun::plain(
                "A brand new extended action paragraph near page 42 that forces multiple extra wrapped lines and tests late checkpoint resume.",
            )];
        }
        let cached_1 = paginate_with_cache(&doc, &mut cache);
        let fresh_1 = paginate(&doc);
        assert_eq!(format!("{:?}", cached_1), format!("{:?}", fresh_1));

        // 2. Insert a brand new scene in the middle (~page 20)
        let mid_idx = doc.blocks.len() / 2;
        doc.blocks.insert(
            mid_idx,
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                "INT. CHECKPOINT LAB - NIGHT",
            )),
        );
        doc.blocks.insert(
            mid_idx + 1,
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::Action,
                "Monitors flash green as incremental pagination resumes from the exact preceding scene.",
            )),
        );
        let cached_2 = paginate_with_cache(&doc, &mut cache);
        let fresh_2 = paginate(&doc);
        assert_eq!(format!("{:?}", cached_2), format!("{:?}", fresh_2));

        // 3. Delete a block near the start (~page 2)
        doc.blocks.remove(4);
        let cached_3 = paginate_with_cache(&doc, &mut cache);
        let fresh_3 = paginate(&doc);
        assert_eq!(format!("{:?}", cached_3), format!("{:?}", fresh_3));

        // 4. Change header text (invalidates pagination fingerprint cleanly)
        doc.header_and_footer.header_left_text = "REVISED DRAFT".into();
        let cached_4 = paginate_with_cache(&doc, &mut cache);
        let fresh_4 = paginate(&doc);
        assert_eq!(format!("{:?}", cached_4), format!("{:?}", fresh_4));
    }

    #[test]
    fn colored_revision_text_and_batch_watermarked_pdfs_work() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.title_page.title = "NIGHT SHIFT".into();
        doc.revisions.active = true;
        doc.revisions.active_set_id = 2;
        doc.revisions.show_page_colors = true;
        doc.revisions.show_text_colors = true;
        doc.blocks.clear();

        let mut p_blue = Paragraph::new(ElementType::SceneHeading, "INT. STUDIO - NIGHT");
        p_blue.revision_id = Some(1); // Blue Rev (#0055AA -> 0.000 0.333 0.667)
        let mut p_pink = Paragraph::new(ElementType::Action, "A red warning lamp flickers.");
        p_pink.revision_id = Some(2); // Pink Rev (#AA1155 -> 0.667 0.067 0.333)
        let p_plain = Paragraph::new(ElementType::Action, "Unrevised line stays black.");
        doc.blocks.push(ContentBlock::Paragraph(p_blue));
        doc.blocks.push(ContentBlock::Paragraph(p_pink));
        doc.blocks.push(ContentBlock::Paragraph(p_plain));

        // 1. FDX round-trip preserves RevisionMode + ShowAllColors + ShowAllPages
        let xml = serialize_fdx(&doc).expect("serialize fdx");
        assert!(xml.contains("RevisionMode=\"Yes\""));
        assert!(xml.contains("ShowAllColors=\"Yes\""));
        let reparsed = parse_fdx(&xml).expect("reparse fdx");
        assert!(reparsed.revisions.active);
        assert_eq!(reparsed.revisions.active_set_id, 2);
        assert!(reparsed.revisions.show_text_colors);

        // 2. Colored revision text in PDF emits exact RGB ink operators and resets to black
        let layout = paginate(&doc);
        let colored_pdf = export_pdf_with_options(
            &doc,
            &layout,
            &PdfExportOptions {
                include_title_page: false,
                color_revision_text: true,
                ..PdfExportOptions::default()
            },
        );
        let colored_streams = decompress_all_pdf_streams_for_test(&colored_pdf);
        assert!(
            colored_streams.contains("0.000 0.333 0.667 rg 0.000 0.333 0.667 RG"),
            "expected Blue Rev ink RGB in PDF stream"
        );
        assert!(
            colored_streams.contains("0.667 0.067 0.333 rg 0.667 0.067 0.333 RG"),
            "expected Pink Rev ink RGB in PDF stream"
        );
        assert!(colored_streams.contains("0 0 0 rg 0 0 0 RG"));

        // When disabled, revision ink RGB operators must NOT appear
        let bw_pdf = export_pdf_with_options(
            &doc,
            &layout,
            &PdfExportOptions {
                include_title_page: false,
                color_revision_text: false,
                ..PdfExportOptions::default()
            },
        );
        let bw_streams = decompress_all_pdf_streams_for_test(&bw_pdf);
        assert!(!bw_streams.contains("0.000 0.333 0.667 rg"));
        assert!(!bw_streams.contains("0.667 0.067 0.333 rg"));

        // 3. Filename sanitization & watermark formatting safety
        assert_eq!(
            sanitize_pdf_filename_stem("../../evil:name*?.pdf"),
            "evil name .pdf"
        );
        assert_eq!(sanitize_pdf_filename_stem("CON"), "CON_copy");
        assert_eq!(
            format_batch_watermark("CONFIDENTIAL - {NAME}", "Alice", Some("2026-12-01")),
            "CONFIDENTIAL - Alice (2026-12-01)"
        );

        // 4. Batch Anti-Leak PDF export generates deduplicated individualized PDFs
        let recipients = vec![
            "Alice Director".to_string(),
            "Alice Director".to_string(),
            "Bob Producer".to_string(),
            "   ".to_string(),
        ];
        let batch = build_batch_watermarked_pdfs(
            &doc,
            &layout,
            &recipients,
            "CONFIDENTIAL - {NAME}",
            Some("2026-12-01"),
            &PdfExportOptions {
                include_title_page: false,
                color_revision_text: true,
                ..PdfExportOptions::default()
            },
        );
        assert_eq!(batch.len(), 3);
        assert_eq!(batch[0].0, "NIGHT SHIFT - Alice Director.pdf");
        assert_eq!(batch[1].0, "NIGHT SHIFT - Alice Director (2).pdf");
        assert_eq!(batch[2].0, "NIGHT SHIFT - Bob Producer.pdf");

        let alice_streams = decompress_all_pdf_streams_for_test(&batch[0].1);
        let bob_streams = decompress_all_pdf_streams_for_test(&batch[2].1);
        assert!(alice_streams.contains(r"CONFIDENTIAL - ALICE DIRECTOR \(2026-12-01\)"));
        assert!(!alice_streams.contains("BOB PRODUCER"));
        assert!(bob_streams.contains(r"CONFIDENTIAL - BOB PRODUCER \(2026-12-01\)"));
        assert!(!bob_streams.contains("ALICE DIRECTOR"));
    }

    #[test]
    fn custom_format_preset_roundtrips_and_applies_in_place() {
        let mut src = Document::new_us_letter_screenplay();
        src.page_layout = PageLayout::a4_european();
        src.page_layout.show_scene_numbers = true;
        src.mores_and_continueds.dialogue_bottom_text = "(CONTINUA)".into();
        src.mores_and_continueds.dialogue_top_text = "(SEGUE)".into();
        src.header_and_footer.header_left_text = "BOZZA A4".into();
        src.revisions.show_text_colors = false;
        if let Some(sh) = src
            .element_settings
            .iter_mut()
            .find(|s| s.element_type == ElementType::SceneHeading)
        {
            sh.style.bold = true;
        }

        let preset = src.extract_custom_preset("custom:eu-a4".into(), "Cinema Europeo A4".into());
        assert_eq!(preset.name, "Cinema Europeo A4");

        // 1. Fresh document from custom preset starts directly in A4 + Italian continueds
        let fresh = Document::new_from_custom_preset(&preset);
        assert_eq!(fresh.page_layout.preset, PaperSizePreset::A4);
        assert!(fresh.page_layout.show_scene_numbers);
        assert_eq!(
            fresh.mores_and_continueds.dialogue_bottom_text,
            "(CONTINUA)"
        );
        assert_eq!(fresh.header_and_footer.header_left_text, "BOZZA A4");
        assert!(!fresh.revisions.show_text_colors);

        // 2. Apply in-place preserves all existing script content while switching layout to A4
        let mut existing = Document::new_us_letter_screenplay();
        existing.blocks.clear();
        existing.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. PIAZZA - GIORNO",
        )));
        existing.apply_custom_preset(&preset);
        assert_eq!(existing.page_layout.preset, PaperSizePreset::A4);
        assert_eq!(existing.blocks.len(), 1);
        assert_eq!(
            match &existing.blocks[0] {
                ContentBlock::Paragraph(p) => p.plain_text(),
                _ => String::new(),
            },
            "INT. PIAZZA - GIORNO"
        );
    }

    fn build_minimal_zip_for_test(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use flate2::write::DeflateEncoder;
        use flate2::Compression;
        use std::io::Write;

        let mut out = Vec::new();
        let mut central = Vec::new();

        for (name, data) in entries {
            let local_off = out.len() as u32;
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(data).expect("deflate zip entry");
            let comp = enc.finish().expect("finish deflate");
            let name_bytes = name.as_bytes();

            // Local file header
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&20u16.to_le_bytes()); // version
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&8u16.to_le_bytes()); // deflate
            out.extend_from_slice(&0u32.to_le_bytes()); // mod time/date
            out.extend_from_slice(&0u32.to_le_bytes()); // crc32 (unused by reader)
            out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(&comp);

            // Central directory header
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&8u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra
            central.extend_from_slice(&0u16.to_le_bytes()); // comment
            central.extend_from_slice(&0u16.to_le_bytes()); // disk
            central.extend_from_slice(&0u16.to_le_bytes()); // internal attr
            central.extend_from_slice(&0u32.to_le_bytes()); // external attr
            central.extend_from_slice(&local_off.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }

        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);

        // End of Central Directory
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn fadein_and_highland_importers_parse_full_screenplay_features() {
        // 1. Fade In (.fadein ZIP containing document.xml in OSF format)
        let osf_xml = r##"<?xml version="1.0" encoding="UTF-8"?>
<document type="Open Screenplay Format document" version="40">
  <settings>
    <page size="A4" width="827" height="1169"/>
  </settings>
  <titlepage>
    <para><style basestyle="Title"/><text>MIDNIGHT EXPRESS</text></para>
    <para><style basestyle="Credit"/><text>Written by</text></para>
    <para><style basestyle="Author"/><text>Elena Rossi</text></para>
  </titlepage>
  <paragraphs>
    <para scenenumber="1A" revision="1">
      <style basestyle="Scene Heading"/>
      <text>INT. TRAIN COMPARTMENT - NIGHT</text>
    </para>
    <para>
      <style basestyle="Action"/>
      <text>Rain lashes the glass. </text>
      <text bold="1" italic="1">A briefcase</text>
      <text> slides across the floor.</text>
      <note author="Director" color="#10B981">Use low-angle lens here.</note>
    </para>
    <para><style basestyle="Character"/><text>MARCO</text></para>
    <para><style basestyle="Dialogue"/><text>Don't touch it!</text></para>
    <para dual="1"><style basestyle="Character"/><text>SARA</text></para>
    <para dual="1"><style basestyle="Dialogue"/><text>Too late!</text></para>
    <para omitted="1"><style basestyle="Scene Heading"/><text>EXT. STATION - DAY</text></para>
  </paragraphs>
</document>"##;

        let fadein_zip = build_minimal_zip_for_test(&[("document.xml", osf_xml.as_bytes())]);
        let fdoc = crate::osf_highland_import::import_fadein(&fadein_zip).expect("import .fadein");
        assert_eq!(fdoc.page_layout.preset, PaperSizePreset::A4);
        assert_eq!(fdoc.title_page.title, "MIDNIGHT EXPRESS");
        assert_eq!(fdoc.title_page.author, "Elena Rossi");
        assert!(matches!(
            &fdoc.blocks[0],
            ContentBlock::Paragraph(p)
                if p.element_type == ElementType::SceneHeading
                    && p.scene_properties.as_ref().and_then(|sp| sp.number.as_deref()) == Some("1A")
                    && p.revision_id == Some(1)
        ));
        assert!(matches!(
            &fdoc.blocks[1],
            ContentBlock::Paragraph(p)
                if p.notes.len() == 1
                    && p.notes[0].text.contains("low-angle")
                    && p.runs.iter().any(|r| r.style.bold && r.style.italic && r.text == "A briefcase")
        ));
        assert!(matches!(
            &fdoc.blocks[2],
            ContentBlock::DualDialogue(dd)
                if dd.left.len() == 2 && dd.right.len() == 2
        ));
        assert!(matches!(
            &fdoc.blocks[3],
            ContentBlock::Paragraph(p) if p.scene_properties.as_ref().map(|sp| sp.omitted).unwrap_or(false)
        ));

        // Raw .osf XML also imports directly
        let osf_direct =
            crate::osf_highland_import::import_fadein(osf_xml.as_bytes()).expect("import raw .osf");
        assert_eq!(osf_direct.blocks.len(), fdoc.blocks.len());

        // 2. Highland (.highland ZIP TextBundle with __MACOSX junk, info.json A4, text.md Fountain)
        let highland_text = concat!(
            "Title:\n",
            "    _**SOLAR DRIFT**_\n",
            "Author:\n",
            "    Alex Rivera\n",
            "\n",
            "# ACT ONE\n",
            "= Opening sequence synopsis\n",
            "/* Boneyard draft note that must not appear in script */\n",
            "INT. COCKPIT - NIGHT #12A#\n",
            "\n",
            "Warning lights flash **crimson** while *static* fills the cabin. [[Add alarm SFX]]\n",
            "\n",
            "PILOT\n",
            "Hold the thruster!\n",
            "\n",
            "COPILOT ^\n",
            "Already on it!\n"
        );
        let highland_zip = build_minimal_zip_for_test(&[
            ("__MACOSX/Script.textbundle/._text.md", b"junk"),
            (
                "Script.textbundle/info.json",
                br#"{"paperSize":"A4","version":2}"#,
            ),
            ("Script.textbundle/text.md", highland_text.as_bytes()),
        ]);

        let hdoc =
            crate::osf_highland_import::import_highland(&highland_zip).expect("import .highland");
        assert_eq!(hdoc.page_layout.preset, PaperSizePreset::A4);
        assert_eq!(hdoc.title_page.title, "SOLAR DRIFT");
        assert_eq!(hdoc.title_page.author, "Alex Rivera");
        assert!(matches!(
            &hdoc.blocks[0],
            ContentBlock::Paragraph(p)
                if p.element_type == ElementType::SceneHeading
                    && p.plain_text() == "INT. COCKPIT - NIGHT"
                    && p.scene_properties.as_ref().and_then(|sp| sp.number.as_deref()) == Some("12A")
        ));
        assert!(matches!(
            &hdoc.blocks[1],
            ContentBlock::Paragraph(p)
                if p.notes.len() == 1
                    && p.notes[0].text == "Add alarm SFX"
                    && p.runs.iter().any(|r| r.style.bold && r.text == "crimson")
                    && p.runs.iter().any(|r| r.style.italic && r.text == "static")
        ));
        assert!(matches!(
            &hdoc.blocks[2],
            ContentBlock::DualDialogue(dd)
                if dd.left.len() == 2 && dd.right.len() == 2
        ));
        // Ensure boneyard & synopsis were excluded
        let all_text: String = hdoc
            .blocks
            .iter()
            .filter_map(|b| match b {
                ContentBlock::Paragraph(p) => Some(p.plain_text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ");
        assert!(!all_text.contains("Boneyard"));
        assert!(!all_text.contains("Opening sequence synopsis"));
    }

    #[test]
    fn audit_regression_tests_cover_critical_fixes() {
        // 1. FDX ScriptNote round-trip (including multi-paragraph ScriptNote & RevisionID="0")
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();
        let mut p1 = Paragraph::new(ElementType::Action, "A tense silence fills the room.");
        p1.runs[0].style.bold = true; // serializes with RevisionID="0"
        p1.notes.push(ScriptNote {
            id: "n1".into(),
            author: "Director".into(),
            text: "Hold camera 3 seconds.".into(),
            color: "#FFE680".into(),
        });
        doc.blocks.push(ContentBlock::Paragraph(p1));
        let xml = serialize_fdx(&doc).expect("serialize FDX with ScriptNote");
        let parsed = parse_fdx(&xml).expect("parse FDX with ScriptNote");
        assert_eq!(
            parsed.blocks.len(),
            1,
            "ScriptNote must not leak orphan paragraphs"
        );
        if let ContentBlock::Paragraph(rp) = &parsed.blocks[0] {
            assert_eq!(rp.plain_text(), "A tense silence fills the room.");
            assert_eq!(rp.notes.len(), 1, "ScriptNote must survive FDX round-trip");
            assert_eq!(rp.notes[0].text, "Hold camera 3 seconds.");
            assert_eq!(
                rp.revision_id, None,
                "RevisionID=0 must not mark unrevised paragraph"
            );
            assert!(
                rp.runs.iter().all(|r| r.revision_id.is_none()),
                "RevisionID=0 must not mark unrevised styled runs"
            );
        } else {
            panic!("expected paragraph");
        }
        let layout_unrev = paginate(&parsed);
        assert!(
            !layout_unrev.pages[0].has_revisions,
            "Unrevised styled FDX paragraph must not mark page revised"
        );

        // 2. Paginator must never infinite-loop when scene_breaks_top == true and a 54-line no-sentence Dialogue exists
        let mut long_doc = Document::new_us_letter_screenplay();
        long_doc.mores_and_continueds.scene_breaks_top = true;
        long_doc.mores_and_continueds.scene_breaks_bottom = true;
        long_doc.blocks.clear();
        long_doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. HALLWAY - NIGHT",
        )));
        long_doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "MONOLOGUER",
        )));
        // 54 lines of Dialogue with zero sentence punctuation
        let no_sentence_dialogue = (0..380).map(|_| "word").collect::<Vec<_>>().join(" ");
        long_doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            no_sentence_dialogue,
        )));
        let long_layout = paginate(&long_doc);
        assert!(
            long_layout.total_pages >= 2 && long_layout.total_pages <= 10,
            "54-line dialogue with scene_breaks_top must terminate cleanly (got {} pages)",
            long_layout.total_pages
        );

        // 3. Regular Courier PDF export -> PDF import must NOT mark paragraphs italic!
        let mut plain_doc = Document::new_us_letter_screenplay();
        plain_doc.blocks.clear();
        plain_doc
            .blocks
            .push(ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                "INT. STUDIO - DAY",
            )));
        plain_doc
            .blocks
            .push(ContentBlock::Paragraph(Paragraph::new(
                ElementType::Action,
                "Regular upright action line in Courier.",
            )));
        let pdf_bytes = export_pdf(&plain_doc);
        let imported_pdf =
            crate::pdf_import::import_pdf(&pdf_bytes).expect("import plain Courier PDF");
        for blk in &imported_pdf.blocks {
            if let ContentBlock::Paragraph(p) = blk {
                assert!(
                    p.runs.iter().all(|r| !r.style.italic),
                    "Regular Courier PDF must not falsely mark runs italic: {:?}",
                    p.runs
                );
            }
        }

        // 4. Fountain export -> import keeps Action after Dialogue separated & preserves multiline contact
        let mut f_doc = Document::new_us_letter_screenplay();
        f_doc.title_page.enabled = true;
        f_doc.title_page.title = "TEST SCRIPT".into();
        f_doc.title_page.contact = "Agency Name\n123 Sunset Blvd".into();
        f_doc.blocks.clear();
        f_doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::SceneHeading,
            "INT. ROOM - DAY",
        )));
        f_doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "AL",
        )));
        f_doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            "Hello there.",
        )));
        f_doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            "Al walks across the hallway.",
        )));
        let f_txt = export_fountain(&f_doc);
        let f_rt = import_fountain(&f_txt);
        assert!(f_rt.title_page.contact.contains("123 Sunset Blvd"));
        assert!(
            matches!(
                f_rt.blocks.last(),
                Some(ContentBlock::Paragraph(p)) if p.element_type == ElementType::Action
            ),
            "Action after Dialogue must stay Action after Fountain round-trip"
        );

        // 5. rename_character respects word boundaries ("AL" -> "ALBERT" must NOT corrupt "walks")
        let mut rn_doc = f_doc.clone();
        let renamed = crate::ops::rename_character(&mut rn_doc, "AL", "ALBERT", true);
        assert!(renamed >= 2);
        if let ContentBlock::Paragraph(ap) = &rn_doc.blocks[3] {
            assert!(
                ap.plain_text().contains("ALBERT walks"),
                "Expected 'ALBERT walks', got: {}",
                ap.plain_text()
            );
        }

        // 6. LockedPages round-trips and unlock_pages clears it from serialized FDX
        let mut lp_doc = f_doc.clone();
        lock_pages(&mut lp_doc);
        let locked_xml = serialize_fdx(&lp_doc).expect("serialize locked FDX");
        assert!(locked_xml.contains("<LockedPages"));
        unlock_pages(&mut lp_doc);
        let unlocked_xml = serialize_fdx(&lp_doc).expect("serialize unlocked FDX");
        assert!(!unlocked_xml.contains("<LockedPages"));

        // 7. toggle_run_style_utf16 preserves font/size/color
        let styled_runs = vec![TextRun {
            text: "Hello world".into(),
            style: TextStyle::default(),
            font: Some("Courier Prime".into()),
            size: Some(12.0),
            color: Some("#112233".into()),
            revision_id: None,
        }];
        let toggled = crate::ops::toggle_run_style_utf16(&styled_runs, "bold", 0, 5, None);
        assert_eq!(toggled[0].font.as_deref(), Some("Courier Prime"));
        assert_eq!(toggled[0].size, Some(12.0));
        assert_eq!(toggled[0].color.as_deref(), Some("#112233"));
    }

    #[test]
    fn optimization_block_a_tail_convergence_locked_scenes_and_shared_batch_pdf() {
        // 1. Build a multi-page script (12 scenes, ~8+ pages)
        let mut doc = Document::new_us_letter_screenplay();
        doc.title_page.title = "TAIL CONVERGENCE TEST".into();
        doc.blocks.clear();
        for s in 1..=12 {
            doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                format!("INT. LOCATION {} - NIGHT", s),
            )));
            for a in 0..8 {
                doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
                    ElementType::Action,
                    format!(
                        "Scene {} action beat {}: Detective Elena scans the dimly lit corridor with deliberate focus.",
                        s, a
                    ),
                )));
            }
            doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
                ElementType::Character,
                "ELENA",
            )));
            doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
                ElementType::Dialogue,
                format!("We check sector {} before dawn.", s),
            )));
        }

        let mut cache = PaginationWrapCache::new();
        let initial = paginate_with_cache(&doc, &mut cache);
        assert!(initial.pages.len() >= 6, "Expected multi-page layout");

        // O(1) unchanged fast path must be bit-for-bit identical and share Arc<LayoutPage>
        let same_again = paginate_with_cache(&doc, &mut cache);
        assert_eq!(initial, same_again);
        assert!(std::sync::Arc::ptr_eq(
            &initial.pages[0],
            &same_again.pages[0]
        ));

        // Edit page 1 WITHOUT changing line count -> tail convergence must splice later pages
        // AND remain bit-for-bit identical to a cold `paginate(&doc)`!
        if let ContentBlock::Paragraph(p) = &mut doc.blocks[1] {
            p.runs[0].text = "Scene 1 action beat 0: Detective Elena scans the warmly lit corridor with deliberate focus.".into();
        }
        let inc_edit1 = paginate_with_cache(&doc, &mut cache);
        let cold_edit1 = paginate(&doc);
        assert_eq!(
            inc_edit1, cold_edit1,
            "Tail-converged incremental layout after page-1 edit must equal cold paginate()"
        );
        // Unchanged tail pages should reuse the exact Arc<LayoutPage> pointer!
        let last_idx = inc_edit1.pages.len() - 1;
        assert!(
            std::sync::Arc::ptr_eq(&initial.pages[last_idx], &inc_edit1.pages[last_idx]),
            "Tail page Arc should be shared across page-1 same-line-count edit"
        );
        let delta = diff_layout(Some(&initial), &inc_edit1);
        assert_eq!(
            delta.changed_pages.len(),
            1,
            "Only page 1 should appear in LayoutDelta"
        );

        // 2. scenes_locked == true with checkpoints & A-scene insertion
        let mut snum = 0usize;
        for blk in &mut doc.blocks {
            if let ContentBlock::Paragraph(p) = blk {
                if p.element_type == ElementType::SceneHeading {
                    snum += 1;
                    p.scene_properties = Some(SceneProperties {
                        number: Some(snum.to_string()),
                        ..Default::default()
                    });
                }
            }
        }
        doc.locked_pages.scenes_locked = true;
        let locked_initial = paginate_with_cache(&doc, &mut cache);
        assert_eq!(locked_initial, paginate(&doc));

        // Insert a brand-new unlocked scene between scene 1 and scene 2 -> becomes "1A"
        doc.blocks.insert(
            11,
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                "EXT. ALLEYWAY - CONTINUOUS",
            )),
        );
        let locked_after_insert = paginate_with_cache(&doc, &mut cache);
        let locked_cold = paginate(&doc);
        assert_eq!(
            locked_after_insert, locked_cold,
            "Locked-scenes incremental pagination must equal cold paginate()"
        );
        assert_eq!(locked_after_insert.scenes[1].number, "1A");

        // Now edit inside scene 1 again with scenes_locked == true (exercises tail convergence with locked scenes!)
        if let ContentBlock::Paragraph(p) = &mut doc.blocks[1] {
            p.runs[0].text = "Scene 1 action beat 0: Detective Elena scans the bright corridor with deliberate focus.".into();
        }
        assert_eq!(paginate_with_cache(&doc, &mut cache), paginate(&doc));

        // 3. Shared-stream batch watermarked PDF streaming API
        let mut streamed_names: Vec<String> = Vec::new();
        let mut streamed_pdfs: Vec<Vec<u8>> = Vec::new();
        let recipients = vec!["Alice Producer".to_string(), "Bob Director".to_string()];
        let count = crate::pdf::export_batch_watermarked_pdfs_with::<std::convert::Infallible, _>(
            &doc,
            &locked_after_insert,
            &recipients,
            "CONFIDENTIAL - {NAME}",
            Some("2026-12-02"),
            &PdfExportOptions {
                include_title_page: true,
                ..Default::default()
            },
            |name, bytes| {
                streamed_names.push(name);
                streamed_pdfs.push(bytes);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(count, 2);
        assert_eq!(
            streamed_names[0],
            "TAIL CONVERGENCE TEST - Alice Producer.pdf"
        );
        assert_eq!(
            streamed_names[1],
            "TAIL CONVERGENCE TEST - Bob Director.pdf"
        );

        let s0 = decompress_all_pdf_streams_for_test(&streamed_pdfs[0]);
        let s1 = decompress_all_pdf_streams_for_test(&streamed_pdfs[1]);
        assert!(s0.contains("CONFIDENTIAL - ALICE PRODUCER"));
        assert!(!s0.contains("BOB DIRECTOR"));
        assert!(s1.contains("CONFIDENTIAL - BOB DIRECTOR"));
        assert!(!s1.contains("ALICE PRODUCER"));
        assert!(s0.contains("INT. LOCATION 1 - NIGHT"));
        assert!(s1.contains("INT. LOCATION 1 - NIGHT"));

        // Verify pdf_parser reads /Contents [...] array pages cleanly
        let parsed = crate::pdf_parser::extract_universal_pdf_pages_checked(&streamed_pdfs[0])
            .expect("parse batch PDF");
        assert!(parsed.len() >= 6);
    }

    #[test]
    fn v030_audit_regressions_sides_unicode_abbreviations_and_pagination() {
        // 1. Abbreviation boundary check: words ending in "st." / "ms." (fast., arms., dreams.) MUST split cleanly,
        // while true abbreviations ("Mr.", "St.") stay unsplit.
        let base_doc = Document::new_us_letter_screenplay();
        let default_style = TextStyle::default();
        let runs = vec![TextRun::plain(
            "He runs fast. She opens her arms. Mr. Jones waits on St. James Street all night long until dawn arrives.",
        )];
        let split = crate::metrics::split_runs_at_sentence(
            &runs,
            &default_style,
            2.5,
            6.0,
            0.0,
            &base_doc.page_layout,
            12.0,
            None,
            1,
            1,
            1,
            false,
        );
        assert!(
            split.is_some(),
            "fast. / arms. should allow a clean sentence split within 1 available line"
        );
        let (left_lines, _rem_runs, _right_lines) = split.unwrap();
        let left_text: String = left_lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            left_text.trim_end().ends_with("arms.") || left_text.trim_end().ends_with("fast."),
            "unexpected split point: {:?}",
            left_text
        );

        let abbr_only = vec![TextRun::plain(
            "Meet Mr. Smith at St. Paul station before the midnight train departs",
        )];
        let split_abbr = crate::metrics::split_runs_at_sentence(
            &abbr_only,
            &default_style,
            2.5,
            6.0,
            0.0,
            &base_doc.page_layout,
            12.0,
            None,
            1,
            1,
            1,
            false,
        );
        assert!(
            split_abbr.is_none(),
            "true abbreviations 'Mr.' / 'St.' must not be treated as sentence ends"
        );

        // 2. Unicode speakers, filename collision avoidance, sides_scenes ∩ sides_character, & revised_pages_only in batch sides
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();
        let mut sc1 = Paragraph::new(ElementType::SceneHeading, "INT. CAFÉ — DAY");
        sc1.scene_properties
            .get_or_insert_with(Default::default)
            .number = Some("1".into());
        doc.blocks.push(ContentBlock::Paragraph(sc1));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "José (V.O.)",
        )));
        let mut d1 = Paragraph::new(ElementType::Dialogue, "Bonjour, mon ami.");
        d1.revision_id = Some(1);
        doc.blocks.push(ContentBlock::Paragraph(d1));

        let mut sc2 = Paragraph::new(ElementType::SceneHeading, "EXT. STREET – NIGHT");
        sc2.starts_new_page = true;
        sc2.scene_properties
            .get_or_insert_with(Default::default)
            .number = Some("2A".into());
        doc.blocks.push(ContentBlock::Paragraph(sc2));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "John/Doe",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            "Slash speaker.",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "John Doe",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            "Space speaker.",
        )));

        // Auto-scene numbering after "2A" must continue at "3" (not skip to "4")
        let mut sc3 = Paragraph::new(ElementType::SceneHeading, "INT. HARBOR - DAWN");
        sc3.starts_new_page = true;
        doc.blocks.push(ContentBlock::Paragraph(sc3));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Character,
            "José",
        )));
        doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Dialogue,
            "Back again on page 3.",
        )));

        doc.page_layout.show_scene_numbers = true;
        let layout = paginate(&doc);
        assert_eq!(layout.scenes.len(), 3);
        assert_eq!(layout.scenes[0].number, "1");
        assert_eq!(layout.scenes[1].number, "2A");
        assert_eq!(layout.scenes[2].number, "3");

        // Unicode speaker list must contain JOSÉ (not ASCII-mangled JOSé)
        let speakers = crate::pdf::speaking_characters_in_layout(&layout);
        assert!(
            speakers.iter().any(|s| s == "JOSÉ"),
            "expected Unicode-uppercased JOSÉ in {:?}",
            speakers
        );

        // Batch cast sides: collision-free filenames for "JOHN/DOE" vs "JOHN DOE"
        let opts = PdfExportOptions {
            embed_unicode_font: false,
            ..Default::default()
        };
        let mut emitted_names = Vec::new();
        let summaries = crate::pdf::export_batch_cast_sides_with(
            &doc,
            &layout,
            &["JOHN/DOE".to_string(), "JOHN DOE".to_string()],
            None,
            None,
            true,
            &opts,
            |filename, bytes| {
                assert!(!bytes.is_empty());
                emitted_names.push(filename);
                Ok::<(), String>(())
            },
        )
        .expect("batch cast sides collision check");
        assert_eq!(summaries.len(), 2);
        assert_ne!(
            emitted_names[0], emitted_names[1],
            "sanitized cast side filenames must never collide"
        );

        // Batch cast sides with revised_pages_only=true must ONLY export JOSÉ (page 1), skipping unrevised page 2 speakers
        let mut rev_opts = opts.clone();
        rev_opts.revised_pages_only = true;
        let rev_summaries = crate::pdf::export_batch_cast_sides_with(
            &doc,
            &layout,
            &["JOSÉ".to_string(), "JOHN DOE".to_string()],
            None,
            None,
            false,
            &rev_opts,
            |_, _| Ok::<(), String>(()),
        )
        .expect("revised cast sides");
        assert_eq!(rev_summaries.len(), 1);
        assert_eq!(rev_summaries[0].character, "JOSÉ");
        assert_eq!(rev_summaries[0].page_labels, vec!["1".to_string()]);

        // 3. Locked pages still honor manual starts_new_page when locked_page_break is None
        let mut locked_doc = doc.clone();
        locked_doc.locked_pages.pages_locked = true;
        let locked_layout = paginate(&locked_doc);
        assert!(
            locked_layout.total_pages >= 3,
            "manual starts_new_page must still start a new page when pages_locked=true"
        );

        // 4. delete_text_range clamps out-of-bounds indices safely without panicking
        let mut clamp_doc = doc.clone();
        let remaining_idx = crate::ops::delete_text_range(&mut clamp_doc, 999, 50, 0, 0);
        assert!(remaining_idx < clamp_doc.blocks.len());

        // 5. Oversized >1-page paragraph breaks across pages instead of overflowing page height
        let mut huge_doc = Document::new_us_letter_screenplay();
        huge_doc.blocks.clear();
        let huge_text =
            "This is an extraordinarily long single action paragraph without breaks. ".repeat(85);
        huge_doc.blocks.push(ContentBlock::Paragraph(Paragraph::new(
            ElementType::Action,
            huge_text,
        )));
        let huge_layout = paginate(&huge_doc);
        assert!(
            huge_layout.total_pages >= 2,
            "oversized >1-page paragraph must paginate onto >= 2 pages, got {}",
            huge_layout.total_pages
        );
    }

    #[test]
    fn ops_preserve_color_font_size_and_cross_run_replacements() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();

        let mut p = Paragraph::new(ElementType::Action, "");
        p.runs = vec![
            TextRun {
                text: "MAR".to_string(),
                style: TextStyle {
                    bold: true,
                    ..Default::default()
                },
                revision_id: None,
                color: Some("#FF0000".to_string()),
                font: Some("Courier".to_string()),
                size: Some(12.0),
            },
            TextRun {
                text: "A walks in.".to_string(),
                style: TextStyle::default(),
                revision_id: None,
                color: Some("#00FF00".to_string()),
                font: None,
                size: None,
            },
        ];
        doc.blocks.push(ContentBlock::Paragraph(p));

        let mut loc_p = Paragraph::new(ElementType::SceneHeading, "INT. BAR & BARBERSHOP - NIGHT");
        loc_p.runs[0].style.bold = true;
        loc_p.runs[0].color = Some("#112233".to_string());
        doc.blocks.push(ContentBlock::Paragraph(loc_p));

        // 1. Cross-run whole-word body rename updates "MARA" split across styled runs
        let renamed_chars = crate::ops::rename_character(&mut doc, "MARA", "ELENA", true);
        assert_eq!(renamed_chars, 1);
        match &doc.blocks[0] {
            ContentBlock::Paragraph(p) => assert_eq!(p.plain_text(), "ELENA walks in."),
            _ => panic!("expected paragraph"),
        }

        // 2. rename_location enforces whole-word matching ("BAR" -> "PUB" keeps "BARBERSHOP") and keeps styles
        let renamed_locs = crate::ops::rename_location(&mut doc, "BAR", "PUB");
        assert_eq!(renamed_locs, 1);
        match &doc.blocks[1] {
            ContentBlock::Paragraph(p) => {
                assert_eq!(p.plain_text(), "INT. PUB & BARBERSHOP - NIGHT");
                assert!(p
                    .runs
                    .iter()
                    .all(|r| r.style.bold && r.color.as_deref() == Some("#112233")));
            }
            _ => panic!("expected paragraph"),
        }

        // 3. delete_text_range across identical style/revision but distinct color/font/size does NOT coalesce runs
        let mut p_del_a = Paragraph::new(ElementType::Action, "");
        p_del_a.runs = vec![TextRun {
            text: "HelloX".to_string(),
            style: TextStyle::default(),
            revision_id: None,
            color: Some("#AA0000".to_string()),
            font: Some("Courier".to_string()),
            size: Some(12.0),
        }];
        let mut p_del_b = Paragraph::new(ElementType::Action, "");
        p_del_b.runs = vec![TextRun {
            text: "YWorld".to_string(),
            style: TextStyle::default(),
            revision_id: None,
            color: Some("#0000BB".to_string()),
            font: Some("Arial".to_string()),
            size: Some(14.0),
        }];
        let idx_a = doc.blocks.len();
        doc.blocks.push(ContentBlock::Paragraph(p_del_a));
        doc.blocks.push(ContentBlock::Paragraph(p_del_b));
        crate::ops::delete_text_range(&mut doc, idx_a, 5, idx_a + 1, 1);
        match &doc.blocks[idx_a] {
            ContentBlock::Paragraph(p) => {
                assert_eq!(p.plain_text(), "HelloWorld");
                assert_eq!(p.runs.len(), 2);
                assert_eq!(p.runs[0].color.as_deref(), Some("#AA0000"));
                assert_eq!(p.runs[1].color.as_deref(), Some("#0000BB"));
                assert_eq!(p.runs[1].font.as_deref(), Some("Arial"));
                assert_eq!(p.runs[1].size, Some(14.0));
            }
            _ => panic!("expected merged paragraph"),
        }
    }

    #[test]
    fn fountain_export_round_trips_styles_scene_numbers_center_and_notes() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();

        let mut heading = Paragraph::new(ElementType::SceneHeading, "INT. STUDIO - DAY");
        heading.scene_properties = Some(SceneProperties {
            number: Some("12A".to_string()),
            ..Default::default()
        });
        doc.blocks.push(ContentBlock::Paragraph(heading));

        let mut action = Paragraph::new(ElementType::Action, "");
        action.alignment_override = Some(Alignment::Center);
        action.runs = vec![
            TextRun::plain("She reads "),
            TextRun {
                text: "loudly".to_string(),
                style: TextStyle {
                    bold: true,
                    italic: true,
                    underline: true,
                    ..Default::default()
                },
                font: None,
                size: None,
                color: None,
                revision_id: None,
            },
        ];
        action.notes.push(ScriptNote {
            id: "n1".to_string(),
            author: "Alex".to_string(),
            color: "#F59E0B".to_string(),
            text: "Check prop".to_string(),
        });
        doc.blocks.push(ContentBlock::Paragraph(action));

        let exported = export_fountain(&doc);
        assert!(exported.contains("INT. STUDIO - DAY #12A#"));
        assert!(exported.contains("> She reads _***loudly***_ < [[Check prop]]"));

        let reimported = import_fountain(&exported);
        match &reimported.blocks[0] {
            ContentBlock::Paragraph(p) => {
                assert_eq!(
                    p.scene_properties
                        .as_ref()
                        .and_then(|s| s.number.as_deref()),
                    Some("12A")
                );
            }
            _ => panic!("expected scene heading"),
        }
        match &reimported.blocks[1] {
            ContentBlock::Paragraph(p) => {
                assert_eq!(p.alignment_override, Some(Alignment::Center));
                assert_eq!(p.notes.len(), 1);
                assert_eq!(p.notes[0].text, "Check prop");
                assert!(p.runs.iter().any(|r| r.text == "loudly"
                    && r.style.bold
                    && r.style.italic
                    && r.style.underline));
            }
            _ => panic!("expected centered action"),
        }
    }

    #[test]
    fn fountain_export_handles_styled_headings_transitions_adjacent_styles_and_notes() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();

        // Bold SceneHeading must emit forcing `.` prefix
        let mut sh = Paragraph::new(ElementType::SceneHeading, "");
        sh.runs = vec![TextRun {
            text: "INT. LAB - NIGHT".to_string(),
            style: TextStyle {
                bold: true,
                ..Default::default()
            },
            font: None,
            size: None,
            color: None,
            revision_id: None,
        }];
        doc.blocks.push(ContentBlock::Paragraph(sh));

        // Adjacent Bold + Bold-Italic, intraword underline, literal snake_case, and `]]]` in note
        let mut act = Paragraph::new(ElementType::Action, "");
        act.runs = vec![
            TextRun {
                text: "A".to_string(),
                style: TextStyle {
                    bold: true,
                    ..Default::default()
                },
                font: None,
                size: None,
                color: None,
                revision_id: None,
            },
            TextRun {
                text: "B".to_string(),
                style: TextStyle {
                    bold: true,
                    italic: true,
                    ..Default::default()
                },
                font: None,
                size: None,
                color: None,
                revision_id: None,
            },
            TextRun::plain(" pre"),
            TextRun {
                text: "fix".to_string(),
                style: TextStyle {
                    underline: true,
                    ..Default::default()
                },
                font: None,
                size: None,
                color: None,
                revision_id: None,
            },
            TextRun::plain(" foo_bar_baz"),
        ];
        act.notes.push(ScriptNote {
            id: "n2".to_string(),
            author: "Alex".to_string(),
            color: "#F59E0B".to_string(),
            text: "Use ]]] here".to_string(),
        });
        doc.blocks.push(ContentBlock::Paragraph(act));

        // Bold Transition must emit forcing `> ` prefix
        let mut tr = Paragraph::new(ElementType::Transition, "");
        tr.runs = vec![TextRun {
            text: "CUT TO:".to_string(),
            style: TextStyle {
                bold: true,
                ..Default::default()
            },
            font: None,
            size: None,
            color: None,
            revision_id: None,
        }];
        doc.blocks.push(ContentBlock::Paragraph(tr));

        let exported = export_fountain(&doc);
        assert!(
            exported.contains(".**INT. LAB - NIGHT**"),
            "exported:\n{exported}"
        );
        assert!(exported.contains("**A*B***"), "exported:\n{exported}");
        assert!(exported.contains("> **CUT TO:**"), "exported:\n{exported}");
        assert!(
            exported.contains("[[Use ] ] ] here]]"),
            "exported:\n{exported}"
        );

        let reimported = import_fountain(&exported);
        assert_eq!(reimported.blocks.len(), 3);
        match &reimported.blocks[0] {
            ContentBlock::Paragraph(p) => {
                assert_eq!(p.element_type, ElementType::SceneHeading);
                assert_eq!(p.plain_text(), "INT. LAB - NIGHT");
                assert!(p.runs.iter().all(|r| r.style.bold));
            }
            _ => panic!("expected bold scene heading"),
        }
        match &reimported.blocks[1] {
            ContentBlock::Paragraph(p) => {
                assert_eq!(p.plain_text(), "AB prefix foo_bar_baz");
                assert!(p
                    .runs
                    .iter()
                    .any(|r| r.text == "A" && r.style.bold && !r.style.italic));
                assert!(p
                    .runs
                    .iter()
                    .any(|r| r.text == "B" && r.style.bold && r.style.italic));
                assert!(p.runs.iter().any(|r| r.text == "fix" && r.style.underline));
                assert!(p
                    .runs
                    .iter()
                    .any(|r| r.text.contains("foo_bar_baz") && !r.style.underline));
                assert_eq!(p.notes.len(), 1);
                assert_eq!(p.notes[0].text, "Use ] ] ] here");
            }
            _ => panic!("expected action paragraph"),
        }
        match &reimported.blocks[2] {
            ContentBlock::Paragraph(p) => {
                assert_eq!(p.element_type, ElementType::Transition);
                assert_eq!(p.plain_text(), "CUT TO:");
                assert!(p.runs.iter().all(|r| r.style.bold));
            }
            _ => panic!("expected bold transition"),
        }
    }

    #[test]
    fn fdx_defers_screenplay_meta_before_content_and_keeps_empty_sections() {
        let xml = r##"<?xml version="1.0" encoding="UTF-8"?>
<FinalDraft DocumentType="Script" Version="5">
  <UnknownEmptyAttr Flag="Yes"/>
  <ScreenplayMeta>
    <Bookmark ID="bm1" Label="Beat 1" BlockIndex="0" Color="#FF0000"/>
    <SceneColor BlockIndex="0" Color="#112233"/>
    <Alt BlockIndex="0" Text="ALT HEADING" Active="0"/>
  </ScreenplayMeta>
  <Content>
    <Paragraph Type="Scene Heading">
      <Text>INT. ROOM - NIGHT</Text>
    </Paragraph>
  </Content>
</FinalDraft>"##;
        let doc = parse_fdx(xml).expect("parse fdx with ScreenplayMeta before Content");
        assert_eq!(doc.bookmarks.len(), 1);
        assert_eq!(doc.bookmarks[0].paragraph_id, doc.block_id_at(0));
        match &doc.blocks[0] {
            ContentBlock::Paragraph(p) => {
                assert_eq!(
                    p.scene_properties.as_ref().and_then(|s| s.color.as_deref()),
                    Some("#112233")
                );
                assert_eq!(p.alternates, vec!["ALT HEADING".to_string()]);
            }
            _ => panic!("expected paragraph"),
        }
        assert!(doc
            .preserved_xml_sections
            .iter()
            .any(|s| s.contains("UnknownEmptyAttr")));
    }

    fn read_zip_entry_text_for_test(zip_bytes: &[u8], target_name: &str) -> Option<String> {
        use flate2::read::DeflateDecoder;
        use std::io::Read;
        let mut pos = 0usize;
        while pos + 30 <= zip_bytes.len() && &zip_bytes[pos..pos + 4] == b"PK\x03\x04" {
            let method = u16::from_le_bytes([zip_bytes[pos + 8], zip_bytes[pos + 9]]);
            let comp_len = u32::from_le_bytes([
                zip_bytes[pos + 18],
                zip_bytes[pos + 19],
                zip_bytes[pos + 20],
                zip_bytes[pos + 21],
            ]) as usize;
            let name_len = u16::from_le_bytes([zip_bytes[pos + 26], zip_bytes[pos + 27]]) as usize;
            let extra_len = u16::from_le_bytes([zip_bytes[pos + 28], zip_bytes[pos + 29]]) as usize;
            let name_start = pos + 30;
            let data_start = name_start + name_len + extra_len;
            let data_end = data_start + comp_len;
            if data_end > zip_bytes.len() {
                break;
            }
            let name = std::str::from_utf8(&zip_bytes[name_start..name_start + name_len]).ok()?;
            if name == target_name {
                let raw = &zip_bytes[data_start..data_end];
                return if method == 0 {
                    Some(String::from_utf8_lossy(raw).into_owned())
                } else {
                    let mut dec = DeflateDecoder::new(raw);
                    let mut out = String::new();
                    dec.read_to_string(&mut out).ok()?;
                    Some(out)
                };
            }
            pos = data_end;
        }
        None
    }

    #[test]
    fn docx_and_fdx_preserve_courier_prime_font_profile() {
        // 1. Default profile emits Courier New in DOCX
        let default_doc = Document::new_us_letter_screenplay();
        let default_docx =
            crate::docx_export::export_docx_bytes(&default_doc).expect("default docx");
        let default_styles =
            read_zip_entry_text_for_test(&default_docx, "word/styles.xml").expect("styles.xml");
        assert!(default_styles.contains(r#"w:ascii="Courier New""#));

        // 2. Selecting Courier Prime preserves Courier Prime in DOCX styles, header, and fontTable
        let mut doc = Document::new_us_letter_screenplay();
        doc.page_layout.font_profile = FontProfile::CourierPrime;
        doc.blocks = vec![
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                "INT. EDIT BAY - NIGHT",
            )),
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::Action,
                "Courier Prime stays intact in Word and Final Draft exports.",
            )),
        ];

        let prime_docx = crate::docx_export::export_docx_bytes(&doc).expect("courier prime docx");
        let prime_styles =
            read_zip_entry_text_for_test(&prime_docx, "word/styles.xml").expect("styles.xml");
        let prime_header =
            read_zip_entry_text_for_test(&prime_docx, "word/header1.xml").expect("header1.xml");
        let prime_fonts =
            read_zip_entry_text_for_test(&prime_docx, "word/fontTable.xml").expect("fontTable.xml");
        assert!(prime_styles.contains(r#"w:ascii="Courier Prime""#));
        assert!(!prime_styles.contains(r#"w:ascii="Courier New""#));
        assert!(prime_header.contains(r#"w:ascii="Courier Prime""#));
        assert!(prime_fonts.contains(r#"w:name="Courier Prime""#));
        assert!(prime_fonts.contains(r#"w:altName w:val="Courier New""#));

        // 3. FDX round-trip preserves FontProfile::CourierPrime and Font="Courier Prime"
        let fdx_xml = serialize_fdx(&doc).expect("serialize fdx");
        assert!(fdx_xml.contains(r#"FontProfile="CourierPrime""#));
        assert!(fdx_xml.contains(r#"Font="Courier Prime""#));
        let reloaded = parse_fdx(&fdx_xml).expect("parse fdx");
        assert_eq!(reloaded.page_layout.font_profile, FontProfile::CourierPrime);

        // 4. External FDX without FontProfile attribute infers CourierPrime from Action FontSpec
        let external_fdx = fdx_xml.replace(r#" FontProfile="CourierPrime""#, "");
        let inferred = parse_fdx(&external_fdx).expect("parse external fdx");
        assert_eq!(inferred.page_layout.font_profile, FontProfile::CourierPrime);
        let inferred_docx =
            crate::docx_export::export_docx_bytes(&inferred).expect("inferred docx");
        let inferred_styles =
            read_zip_entry_text_for_test(&inferred_docx, "word/styles.xml").expect("styles.xml");
        assert!(inferred_styles.contains(r#"w:ascii="Courier Prime""#));
    }

    #[test]
    fn fountain_round_trip_protects_notes_and_styled_parentheticals() {
        let mut doc = Document::new_us_letter_screenplay();
        let mut action = Paragraph::new(ElementType::Action, "Elena opens the vault.");
        action.notes.push(ScriptNote {
            id: "n1".into(),
            author: "Writer".into(),
            text: "Check /* prop and [bracket]".into(),
            color: "#FFE680".into(),
        });
        let mut paren = Paragraph::new(ElementType::Parenthetical, "");
        paren.runs = vec![TextRun {
            text: "(quietly)".into(),
            style: TextStyle {
                bold: true,
                ..Default::default()
            },
            revision_id: None,
            font: None,
            size: None,
            color: None,
        }];
        doc.blocks = vec![
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::SceneHeading,
                "INT. VAULT - NIGHT",
            )),
            ContentBlock::Paragraph(action),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "ELENA")),
            ContentBlock::Paragraph(paren),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Dialogue, "We are in.")),
        ];

        let ftn = export_fountain(&doc);
        let reimported = import_fountain(&ftn);
        let paras: Vec<&Paragraph> = reimported
            .blocks
            .iter()
            .filter_map(|b| match b {
                ContentBlock::Paragraph(p) => Some(p),
                _ => None,
            })
            .collect();
        assert_eq!(paras.len(), 5, "boneyard in note must not truncate script");
        assert_eq!(paras[1].plain_text(), "Elena opens the vault.");
        assert_eq!(paras[1].notes.len(), 1);
        assert!(
            paras[1].notes[0].text.ends_with("[bracket]"),
            "trailing bracket in note must survive round-trip, got: {}",
            paras[1].notes[0].text
        );
        assert_eq!(
            paras[3].element_type,
            ElementType::Parenthetical,
            "styled parenthetical must stay Parenthetical"
        );
        assert!(paras[3].runs.iter().any(|r| r.style.bold));
    }

    fn decompress_all_pdf_streams_for_test(pdf_bytes: &[u8]) -> String {
        use flate2::read::ZlibDecoder;
        use std::io::Read;
        let mut out = String::new();
        let mut pos = 0usize;
        while let Some(rel) = pdf_bytes[pos..].windows(6).position(|w| w == b"stream") {
            let mut start = pos + rel + 6;
            if pdf_bytes.get(start) == Some(&b'\r') && pdf_bytes.get(start + 1) == Some(&b'\n') {
                start += 2;
            } else if matches!(pdf_bytes.get(start), Some(b'\n' | b'\r')) {
                start += 1;
            }
            if let Some(end_rel) = pdf_bytes[start..]
                .windows(9)
                .position(|w| w == b"endstream")
            {
                let raw = &pdf_bytes[start..start + end_rel];
                let mut dec = ZlibDecoder::new(raw);
                let mut buf = Vec::new();
                if dec.read_to_end(&mut buf).is_ok() {
                    out.push_str(&String::from_utf8_lossy(&buf));
                    out.push('\n');
                }
                pos = start + end_rel + 9;
            } else {
                break;
            }
        }
        out
    }
}
