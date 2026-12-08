use crate::model::*;
use crate::paginator::{paginate, LayoutDocument};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterReportEntry {
    pub name: String,
    pub speeches: usize,
    pub words: usize,
    pub scenes: Vec<String>,
    pub dialogue_share_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationReportEntry {
    pub location: String,
    pub scene_count: usize,
    pub scenes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneReportEntry {
    pub number: String,
    pub heading: String,
    pub int_ext: String,
    pub location: String,
    pub time_of_day: String,
    pub page: String,
    pub length_eighths: String,
    pub speaking_characters: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionPageEntry {
    pub page_label: String,
    pub color_hex: String,
    pub changed_lines: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductionReports {
    pub total_pages: usize,
    pub total_scenes: usize,
    pub total_words: usize,
    pub estimated_minutes: f64,
    pub scenes: Vec<SceneReportEntry>,
    pub characters: Vec<CharacterReportEntry>,
    pub locations: Vec<LocationReportEntry>,
    pub revised_pages: Vec<RevisionPageEntry>,
}

pub fn generate_reports(doc: &Document) -> ProductionReports {
    let layout = paginate(doc);
    generate_reports_from_layout(doc, &layout)
}

pub fn generate_reports_from_layout(doc: &Document, layout: &LayoutDocument) -> ProductionReports {
    let mut char_speeches: BTreeMap<String, usize> = BTreeMap::new();
    let mut char_words: BTreeMap<String, usize> = BTreeMap::new();
    let mut char_scenes: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut scene_speakers: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();

    let mut total_words: usize = 0;
    let mut total_dialogue_words: usize = 0;
    let mut current_scene_idx: usize = 0;
    let mut current_scene_num = String::from("0");
    let mut current_speaker: Option<String> = None;

    let mut process_para = |p: &Paragraph| {
        let txt = p.plain_text();
        let wc = txt.split_whitespace().count();
        total_words += wc;

        match p.element_type {
            ElementType::SceneHeading => {
                current_scene_idx += 1;
                current_scene_num = layout
                    .scenes
                    .get(current_scene_idx.saturating_sub(1))
                    .map(|s| s.number.clone())
                    .unwrap_or_else(|| current_scene_idx.to_string());
                current_speaker = None;
            }
            ElementType::Character => {
                let name = txt.split('(').next().unwrap_or("").trim().to_uppercase();
                if !name.is_empty() {
                    *char_speeches.entry(name.clone()).or_insert(0) += 1;
                    char_scenes
                        .entry(name.clone())
                        .or_default()
                        .insert(current_scene_num.clone());
                    scene_speakers
                        .entry(current_scene_idx)
                        .or_default()
                        .insert(name.clone());
                    current_speaker = Some(name);
                }
            }
            ElementType::Dialogue => {
                total_dialogue_words += wc;
                if let Some(sp) = &current_speaker {
                    *char_words.entry(sp.clone()).or_insert(0) += wc;
                }
            }
            ElementType::Parenthetical => {}
            _ => {
                current_speaker = None;
            }
        }
    };

    for block in &doc.blocks {
        match block {
            ContentBlock::Paragraph(p) => process_para(p),
            ContentBlock::DualDialogue(dd) => {
                for p in &dd.left {
                    process_para(p);
                }
                for p in &dd.right {
                    process_para(p);
                }
            }
        }
    }

    let mut location_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut scenes_out: Vec<SceneReportEntry> = Vec::new();

    for sc in &layout.scenes {
        let (ie, loc, tod) = parse_slugline(&sc.heading);
        if !loc.is_empty() {
            location_map
                .entry(loc.clone())
                .or_default()
                .push(sc.number.clone());
        }
        let speakers = scene_speakers
            .get(&sc.index)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();

        scenes_out.push(SceneReportEntry {
            number: sc.number.clone(),
            heading: sc.heading.clone(),
            int_ext: ie,
            location: loc,
            time_of_day: tod,
            page: sc.start_page.clone(),
            length_eighths: sc.length_eighths.clone(),
            speaking_characters: speakers,
        });
    }

    let mut characters_out: Vec<CharacterReportEntry> = char_speeches
        .into_iter()
        .map(|(name, speeches)| {
            let words = *char_words.get(&name).unwrap_or(&0);
            let scenes = char_scenes
                .get(&name)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default();
            let pct = if total_dialogue_words > 0 {
                (words as f64 / total_dialogue_words as f64) * 100.0
            } else {
                0.0
            };
            CharacterReportEntry {
                name,
                speeches,
                words,
                scenes,
                dialogue_share_pct: (pct * 10.0).round() / 10.0,
            }
        })
        .collect();
    characters_out.sort_by_key(|a| std::cmp::Reverse(a.words));

    let mut locations_out: Vec<LocationReportEntry> = location_map
        .into_iter()
        .map(|(location, scenes)| LocationReportEntry {
            location,
            scene_count: scenes.len(),
            scenes,
        })
        .collect();
    locations_out.sort_by_key(|a| std::cmp::Reverse(a.scene_count));

    let revised_pages: Vec<RevisionPageEntry> = layout
        .pages
        .iter()
        .filter(|p| p.has_revisions)
        .map(|p| RevisionPageEntry {
            page_label: p.label.clone(),
            color_hex: p.page_color_hex.clone(),
            changed_lines: p.lines.iter().filter(|l| l.revision_mark.is_some()).count(),
        })
        .collect();

    ProductionReports {
        total_pages: layout.total_pages,
        total_scenes: layout.scenes.len(),
        total_words,
        estimated_minutes: (layout.estimated_minutes * 10.0).round() / 10.0,
        scenes: scenes_out,
        characters: characters_out,
        locations: locations_out,
        revised_pages,
    }
}

fn parse_slugline(heading: &str) -> (String, String, String) {
    let h = heading.trim();
    let prefixes = ["INT./EXT.", "EXT./INT.", "INT.", "EXT.", "I/E.", "EST."];
    let mut ie = String::new();
    let mut rest = h;
    for p in prefixes {
        if let Some(stripped) = h.strip_prefix(p) {
            ie = p.to_string();
            rest = stripped.trim();
            break;
        }
    }
    let (loc, tod) = if let Some((l, t)) = rest
        .rsplit_once(" - ")
        .or_else(|| rest.rsplit_once(" — "))
        .or_else(|| rest.rsplit_once(" – "))
    {
        (l.trim().to_string(), t.trim().to_string())
    } else {
        (rest.trim().to_string(), String::new())
    };
    (ie, loc, tod)
}

fn csv_escape(s: &str) -> String {
    // Neutralize Excel / LibreOffice / Google Sheets CSV formula injection (DDE, =, +, -, @)
    let first_non_ws = s.trim_start_matches([' ', '\t', '\r', '\n']).chars().next();
    let starts_formula = match first_non_ws {
        Some('=' | '+' | '@' | '|') => true,
        Some('-') => s.trim().parse::<f64>().is_err(),
        _ => s.starts_with('\t') || s.starts_with('\r'),
    };
    let safe = if starts_formula {
        format!("'{}", s)
    } else {
        s.to_string()
    };
    if safe.contains(',') || safe.contains('"') || safe.contains('\n') || safe.contains('\r') {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

/// Export a selected production report section (`scenes`, `characters`, `locations`, or `revisions`)
/// as clean UTF-8 CSV ready for Excel / Google Sheets / Movie Magic Scheduling.
pub fn reports_to_csv(reports: &ProductionReports, section: &str) -> String {
    let mut out = String::new();
    match section {
        "characters" => {
            out.push_str("Character,Speeches,Words,DialogueSharePct,Scenes\n");
            for c in &reports.characters {
                out.push_str(&format!(
                    "{},{},{},{:.1},{}\n",
                    csv_escape(&c.name),
                    c.speeches,
                    c.words,
                    c.dialogue_share_pct,
                    csv_escape(&c.scenes.join("; "))
                ));
            }
        }
        "locations" => {
            out.push_str("Location,SceneCount,Scenes\n");
            for l in &reports.locations {
                out.push_str(&format!(
                    "{},{},{}\n",
                    csv_escape(&l.location),
                    l.scene_count,
                    csv_escape(&l.scenes.join("; "))
                ));
            }
        }
        "revisions" => {
            out.push_str("Page,ColorHex,ChangedLines\n");
            for r in &reports.revised_pages {
                out.push_str(&format!(
                    "{},{},{}\n",
                    csv_escape(&r.page_label),
                    csv_escape(&r.color_hex),
                    r.changed_lines
                ));
            }
        }
        _ => {
            out.push_str(
                "SceneNumber,IntExt,Location,TimeOfDay,Page,LengthEighths,Characters,Heading\n",
            );
            for s in &reports.scenes {
                out.push_str(&format!(
                    "{},{},{},{},{},{},{},{}\n",
                    csv_escape(&s.number),
                    csv_escape(&s.int_ext),
                    csv_escape(&s.location),
                    csv_escape(&s.time_of_day),
                    csv_escape(&s.page),
                    csv_escape(&s.length_eighths),
                    csv_escape(&s.speaking_characters.join("; ")),
                    csv_escape(&s.heading)
                ));
            }
        }
    }
    out
}

/// Pre-bucket `doc.tags` by scene ordinal in O(B + T log S) instead of O(S × T × B).
fn bucket_tags_by_scene<'a>(doc: &'a Document, layout: &LayoutDocument) -> Vec<Vec<&'a ScriptTag>> {
    let mut buckets: Vec<Vec<&'a ScriptTag>> = vec![Vec::new(); layout.scenes.len()];
    if layout.scenes.is_empty() || doc.tags.is_empty() {
        return buckets;
    }
    let id_to_idx: std::collections::HashMap<&str, usize> = doc
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id(), i))
        .collect();

    for tg in &doc.tags {
        let bi = tg
            .paragraph_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .and_then(|id| id_to_idx.get(id).copied())
            .unwrap_or_else(|| tg.block_index.min(doc.blocks.len().saturating_sub(1)));
        // Find the last scene whose `block_index <= bi`
        let pos = layout.scenes.partition_point(|sc| sc.block_index <= bi);
        if pos > 0 {
            buckets[pos - 1].push(tg);
        }
    }
    buckets
}

/// Export Production Script Breakdown (Spoglio di Produzione) as CSV ready for StudioBinder / Excel.
pub fn breakdown_to_csv(doc: &Document, layout: &LayoutDocument) -> String {
    let mut out = String::from("SceneNumber,Page,LengthEighths,Heading,Category,Element\n");
    let tags_by_scene = bucket_tags_by_scene(doc, layout);
    for (si, sc) in layout.scenes.iter().enumerate() {
        let next_blk = layout
            .scenes
            .get(si + 1)
            .map(|n| n.block_index)
            .unwrap_or(usize::MAX);

        // Emit explicit Breakdown tags inside this scene
        for tg in &tags_by_scene[si] {
            out.push_str(&format!(
                "{},{},{},{},{},{}\n",
                csv_escape(&sc.number),
                csv_escape(&sc.start_page),
                csv_escape(&sc.length_eighths),
                csv_escape(&sc.heading),
                csv_escape(&tg.category),
                csv_escape(&tg.text)
            ));
        }

        // Also auto-include speaking Cast from this scene
        let mut seen_cast = std::collections::BTreeSet::new();
        for blk in doc
            .blocks
            .iter()
            .take(next_blk.min(doc.blocks.len()))
            .skip(sc.block_index)
        {
            match blk {
                ContentBlock::Paragraph(p) if p.element_type == ElementType::Character => {
                    let name = p
                        .plain_text()
                        .split('(')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_uppercase();
                    if !name.is_empty() {
                        seen_cast.insert(name);
                    }
                }
                ContentBlock::DualDialogue(dd) => {
                    for p in dd.left.iter().chain(dd.right.iter()) {
                        if p.element_type == ElementType::Character {
                            let name = p
                                .plain_text()
                                .split('(')
                                .next()
                                .unwrap_or("")
                                .trim()
                                .to_uppercase();
                            if !name.is_empty() {
                                seen_cast.insert(name);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        for actor in seen_cast {
            out.push_str(&format!(
                "{},{},{},{},Cast,{}\n",
                csv_escape(&sc.number),
                csv_escape(&sc.start_page),
                csv_escape(&sc.length_eighths),
                csv_escape(&sc.heading),
                csv_escape(&actor)
            ));
        }
    }
    out
}

/// Export Production Script Breakdown as Movie Magic Scheduling `.sex` / XML format.
pub fn breakdown_to_movie_magic_sex(doc: &Document, layout: &LayoutDocument) -> String {
    let xml_esc = |s: &str| {
        let mut out = String::with_capacity(s.len());
        for ch in s.chars() {
            match ch {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\t' | '\n' | '\r' => out.push(ch),
                c if (c as u32) < 0x20 => {}
                c => out.push(c),
            }
        }
        out
    };
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ScriptBreakdown Generator=\"Screenplay\" Format=\"MovieMagicScheduling\">\n",
    );
    out.push_str(&format!(
        "  <Title>{}</Title>\n  <Scenes>\n",
        xml_esc(&doc.title_page.title)
    ));
    let tags_by_scene = bucket_tags_by_scene(doc, layout);
    for (si, sc) in layout.scenes.iter().enumerate() {
        let next_blk = layout
            .scenes
            .get(si + 1)
            .map(|n| n.block_index)
            .unwrap_or(usize::MAX);
        let (ie, loc, tod) = parse_slugline(&sc.heading);
        out.push_str(&format!(
            "    <Scene Number=\"{}\" Page=\"{}\" Length=\"{}\" IntExt=\"{}\" Location=\"{}\" TimeOfDay=\"{}\">\n",
            xml_esc(&sc.number),
            xml_esc(&sc.start_page),
            xml_esc(&sc.length_eighths),
            xml_esc(&ie),
            xml_esc(&loc),
            xml_esc(&tod)
        ));
        let mut by_cat: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
            std::collections::BTreeMap::new();
        for tg in &tags_by_scene[si] {
            by_cat
                .entry(tg.category.clone())
                .or_default()
                .insert(tg.text.clone());
        }
        for blk in doc
            .blocks
            .iter()
            .take(next_blk.min(doc.blocks.len()))
            .skip(sc.block_index)
        {
            match blk {
                ContentBlock::Paragraph(p) => {
                    if p.element_type == ElementType::Character {
                        let name = p
                            .plain_text()
                            .split('(')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_uppercase();
                        if !name.is_empty() {
                            by_cat.entry("Cast".to_string()).or_default().insert(name);
                        }
                    }
                }
                ContentBlock::DualDialogue(dd) => {
                    for p in dd.left.iter().chain(dd.right.iter()) {
                        if p.element_type == ElementType::Character {
                            let name = p
                                .plain_text()
                                .split('(')
                                .next()
                                .unwrap_or("")
                                .trim()
                                .to_uppercase();
                            if !name.is_empty() {
                                by_cat.entry("Cast".to_string()).or_default().insert(name);
                            }
                        }
                    }
                }
            }
        }
        for (cat, elems) in by_cat {
            out.push_str(&format!("      <Category Name=\"{}\">\n", xml_esc(&cat)));
            for el in elems {
                out.push_str(&format!("        <Element>{}</Element>\n", xml_esc(&el)));
            }
            out.push_str("      </Category>\n");
        }
        out.push_str("    </Scene>\n");
    }
    out.push_str("  </Scenes>\n</ScriptBreakdown>\n");
    out
}
