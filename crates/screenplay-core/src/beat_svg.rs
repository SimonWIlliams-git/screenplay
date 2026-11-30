//! Pure-Rust Beat Board SVG Exporter.
//! Renders the screenplay's Beat Board (template lanes, curved Bézier narrative arrows,
//! and color-coded Beat Cards with XML-safe text) directly in `screenplay-core` for both
//! desktop export and headless CLI/unit-tested pipelines.

use crate::model::{BeatCard, Document};
use std::collections::HashMap;
use std::fmt::Write as _;

struct LaneDef {
    title_it: &'static str,
    title_en: &'static str,
    subtitle: &'static str,
    x: f64,
    width: f64,
    accent: &'static str,
}

const THREE_ACT_LANES: &[LaneDef] = &[
    LaneDef {
        title_it: "ATTO I — Impostazione",
        title_en: "ACT I — Setup",
        subtitle: "pp. 1–25 (25%)",
        x: 20.0,
        width: 340.0,
        accent: "#3B82F6",
    },
    LaneDef {
        title_it: "ATTO II-A — Confronto",
        title_en: "ACT II-A — Fun & Games",
        subtitle: "pp. 25–55 (25%)",
        x: 380.0,
        width: 340.0,
        accent: "#10B981",
    },
    LaneDef {
        title_it: "ATTO II-B — Complicazione",
        title_en: "ACT II-B — Bad Guys Close In",
        subtitle: "pp. 55–85 (25%)",
        x: 740.0,
        width: 340.0,
        accent: "#F59E0B",
    },
    LaneDef {
        title_it: "ATTO III — Risoluzione",
        title_en: "ACT III — Resolution",
        subtitle: "pp. 85–110 (25%)",
        x: 1100.0,
        width: 340.0,
        accent: "#EF4444",
    },
];

const SAVE_THE_CAT_LANES: &[LaneDef] = &[
    LaneDef {
        title_it: "ATTO I — Tesi",
        title_en: "ACT I — Thesis",
        subtitle: "Opening → Break into Two (pp. 1–25)",
        x: 20.0,
        width: 320.0,
        accent: "#3B82F6",
    },
    LaneDef {
        title_it: "ATTO II-A — Antitesi",
        title_en: "ACT II-A — Antithesis",
        subtitle: "B Story → Midpoint (pp. 25–55)",
        x: 360.0,
        width: 320.0,
        accent: "#10B981",
    },
    LaneDef {
        title_it: "ATTO II-B — Crisi",
        title_en: "ACT II-B — Crisis",
        subtitle: "All Is Lost → Dark Night (pp. 55–85)",
        x: 700.0,
        width: 320.0,
        accent: "#F59E0B",
    },
    LaneDef {
        title_it: "ATTO III — Sintesi",
        title_en: "ACT III — Synthesis",
        subtitle: "Break into Three → Final Image (pp. 85–110)",
        x: 1040.0,
        width: 320.0,
        accent: "#8B5CF6",
    },
];

const SEQUENCE_LANES: &[LaneDef] = &[
    LaneDef {
        title_it: "SEQ. 1–2 — Status Quo & Incidente",
        title_en: "SEQ. 1–2 — Status Quo & Hook",
        subtitle: "pp. 1–30",
        x: 20.0,
        width: 320.0,
        accent: "#3B82F6",
    },
    LaneDef {
        title_it: "SEQ. 3–4 — Primo Ostacolo & Midpoint",
        title_en: "SEQ. 3–4 — Rising Action & Midpoint",
        subtitle: "pp. 30–60",
        x: 360.0,
        width: 320.0,
        accent: "#10B981",
    },
    LaneDef {
        title_it: "SEQ. 5–6 — Escalation & Punto Basso",
        title_en: "SEQ. 5–6 — Escalation & Low Point",
        subtitle: "pp. 60–90",
        x: 700.0,
        width: 320.0,
        accent: "#F59E0B",
    },
    LaneDef {
        title_it: "SEQ. 7–8 — Climax & Epilogo",
        title_en: "SEQ. 7–8 — Climax & Denouement",
        subtitle: "pp. 90–115",
        x: 1040.0,
        width: 320.0,
        accent: "#EF4444",
    },
];

fn lanes_for_template(template: &str) -> &'static [LaneDef] {
    match template {
        "three_act" => THREE_ACT_LANES,
        "save_the_cat" => SAVE_THE_CAT_LANES,
        "sequences" => SEQUENCE_LANES,
        _ => &[],
    }
}

fn escape_svg(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\r' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

fn sanitize_color(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.starts_with('#')
        && (trimmed.len() == 4 || trimmed.len() == 7 || trimmed.len() == 9)
        && trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        trimmed
    } else {
        "#FFF3B0"
    }
}

fn safe_card_rect(b: &BeatCard) -> (f64, f64, f64, f64) {
    let x = if b.x.is_finite() { b.x.max(0.0) } else { 0.0 };
    let y = if b.y.is_finite() { b.y.max(0.0) } else { 0.0 };
    let w = if b.width.is_finite() {
        b.width.clamp(80.0, 1200.0)
    } else {
        248.0
    };
    (x, y, w, 146.0)
}

fn compute_arrow_path(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> String {
    let (ax, ay, aw, ah) = a;
    let (bx, by, bw, bh) = b;
    let a_cx = ax + aw * 0.5;
    let a_cy = ay + ah * 0.5;
    let b_cx = bx + bw * 0.5;
    let b_cy = by + bh * 0.5;
    let dx = b_cx - a_cx;
    let dy = b_cy - a_cy;

    if dx.abs() >= dy.abs() {
        let sx = if dx >= 0.0 { ax + aw } else { ax };
        let sy = a_cy;
        let ex = if dx >= 0.0 { bx } else { bx + bw };
        let ey = b_cy;
        let curve = ((ex - sx).abs() * 0.42).max(40.0);
        let c1x = if dx >= 0.0 { sx + curve } else { sx - curve };
        let c2x = if dx >= 0.0 { ex - curve } else { ex + curve };
        format!(
            "M {:.1} {:.1} C {:.1} {:.1}, {:.1} {:.1}, {:.1} {:.1}",
            sx, sy, c1x, sy, c2x, ey, ex, ey
        )
    } else {
        let sx = a_cx;
        let sy = if dy >= 0.0 { ay + ah } else { ay };
        let ex = b_cx;
        let ey = if dy >= 0.0 { by } else { by + bh };
        let curve = ((ey - sy).abs() * 0.42).max(36.0);
        let c1y = if dy >= 0.0 { sy + curve } else { sy - curve };
        let c2y = if dy >= 0.0 { ey - curve } else { ey + curve };
        format!(
            "M {:.1} {:.1} C {:.1} {:.1}, {:.1} {:.1}, {:.1} {:.1}",
            sx, sy, sx, c1y, ex, c2y, ex, ey
        )
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

/// Export the screenplay's Beat Board to a standalone, standards-compliant SVG string.
/// `language` accepts `"it"` for Italian lane headers or `"en"` (default) for English.
pub fn export_beat_board_svg(doc: &Document, language: &str) -> String {
    let lanes = lanes_for_template(&doc.beat_board_template);
    let is_it = language.eq_ignore_ascii_case("it");

    let mut canvas_h: f64 = 960.0;
    let mut canvas_w: f64 = 1480.0;
    for ln in lanes {
        canvas_w = canvas_w.max(ln.x + ln.width + 40.0);
    }
    let mut pos_map: HashMap<&str, (f64, f64, f64, f64)> = HashMap::with_capacity(doc.beats.len());
    for b in &doc.beats {
        let rect = safe_card_rect(b);
        canvas_w = canvas_w.max(rect.0 + rect.2 + 120.0);
        canvas_h = canvas_h.max(rect.1 + 260.0);
        pos_map.insert(b.id.as_str(), rect);
    }

    let mut svg = String::with_capacity(4096 + doc.beats.len() * 512);
    let _ = writeln!(
        svg,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0}" height="{h:.0}" viewBox="0 0 {w:.0} {h:.0}">"#,
        w = canvas_w,
        h = canvas_h
    );
    svg.push_str(
        r##"<defs><marker id="sp-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0 1 L 10 5 L 0 9 z" fill="#4f6ef7"/></marker></defs>
<rect width="100%" height="100%" fill="#f8fafc"/>
"##,
    );

    // Template Lanes
    for ln in lanes {
        let title = if is_it { ln.title_it } else { ln.title_en };
        let _ = writeln!(
            svg,
            r##"<rect x="{x:.1}" y="14" width="{w:.1}" height="{lh:.1}" rx="10" fill="#ffffff" stroke="#e2e8f0" stroke-width="1.5"/>"##,
            x = ln.x,
            w = ln.width,
            lh = canvas_h - 28.0
        );
        let _ = writeln!(
            svg,
            r#"<rect x="{x:.1}" y="14" width="{w:.1}" height="48" rx="10" fill="{acc}" opacity="0.14"/>"#,
            x = ln.x,
            w = ln.width,
            acc = ln.accent
        );
        let _ = writeln!(
            svg,
            r##"<text x="{tx:.1}" y="35" font-family="Segoe UI, Arial, sans-serif" font-size="13" font-weight="700" fill="#0f172a">{title}</text>"##,
            tx = ln.x + 14.0,
            title = escape_svg(title)
        );
        let _ = writeln!(
            svg,
            r##"<text x="{tx:.1}" y="52" font-family="Segoe UI, Arial, sans-serif" font-size="10.5" fill="#475569">{sub}</text>"##,
            tx = ln.x + 14.0,
            sub = escape_svg(ln.subtitle)
        );
    }

    // Connections (Bézier arrows)
    for conn in &doc.beat_connections {
        if let (Some(&a), Some(&b)) = (
            pos_map.get(conn.from_id.as_str()),
            pos_map.get(conn.to_id.as_str()),
        ) {
            let d = compute_arrow_path(a, b);
            let _ = writeln!(
                svg,
                r##"<path d="{d}" fill="none" stroke="#4f6ef7" stroke-width="2.2" marker-end="url(#sp-arrow)"/>"##
            );
            if !conn.label.trim().is_empty() {
                let mx = (a.0 + a.2 * 0.5 + b.0 + b.2 * 0.5) * 0.5;
                let my = (a.1 + a.3 * 0.5 + b.1 + b.3 * 0.5) * 0.5 - 6.0;
                let _ = writeln!(
                    svg,
                    r##"<text x="{mx:.1}" y="{my:.1}" text-anchor="middle" font-family="Segoe UI, Arial, sans-serif" font-size="10.5" font-weight="600" fill="#334155">{lbl}</text>"##,
                    lbl = escape_svg(conn.label.trim())
                );
            }
        }
    }

    // Beat Cards
    for b in &doc.beats {
        let (bx, by, bw, bh) = safe_card_rect(b);
        let fill = sanitize_color(&b.color);
        let _ = writeln!(
            svg,
            r##"<rect x="{bx:.1}" y="{by:.1}" width="{bw:.1}" height="{bh:.1}" rx="8" fill="{fill}" stroke="#cbd5e1" stroke-width="1.2"/>"##
        );
        let _ = writeln!(
            svg,
            r##"<text x="{tx:.1}" y="{ty:.1}" font-family="Segoe UI, Arial, sans-serif" font-size="13" font-weight="700" fill="#0f172a">{title}</text>"##,
            tx = bx + 12.0,
            ty = by + 28.0,
            title = escape_svg(&truncate_chars(&b.title, 34))
        );
        for (li, line) in b.body.lines().take(4).enumerate() {
            let _ = writeln!(
                svg,
                r##"<text x="{tx:.1}" y="{ty:.1}" font-family="Segoe UI, Arial, sans-serif" font-size="11.5" fill="#334155">{body}</text>"##,
                tx = bx + 12.0,
                ty = by + 52.0 + (li as f64) * 18.0,
                body = escape_svg(&truncate_chars(line, 42))
            );
        }
    }

    svg.push_str("</svg>\n");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BeatConnection;

    #[test]
    fn beat_board_svg_exports_lanes_cards_connections_and_escapes_xml() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.beat_board_template = "three_act".to_string();
        doc.beats = vec![
            BeatCard {
                id: "b1".into(),
                title: "Opening <Image> & Hook".into(),
                body: "Line 1 \"quoted\"\nLine 2".into(),
                color: "#D8ECFF".into(),
                x: 40.0,
                y: 90.0,
                width: 260.0,
                linked_scene_index: Some(0),
            },
            BeatCard {
                id: "b2".into(),
                title: "Midpoint Turn".into(),
                body: "Stakes double.".into(),
                color: "javascript:alert(1)".into(), // must sanitize to safe hex
                x: 420.0,
                y: 120.0,
                width: 260.0,
                linked_scene_index: None,
            },
        ];
        doc.beat_connections = vec![BeatConnection {
            id: "c1".into(),
            from_id: "b1".into(),
            to_id: "b2".into(),
            label: "leads to".into(),
        }];

        let svg = export_beat_board_svg(&doc, "en");
        assert!(svg.starts_with("<?xml version=\"1.0\""));
        assert!(svg.contains("<svg "));
        assert!(svg.contains("ACT I — Setup"));
        assert!(svg.contains("Opening &lt;Image&gt; &amp; Hook"));
        assert!(svg.contains("Line 1 &quot;quoted&quot;"));
        assert!(!svg.contains("javascript:alert"));
        assert!(svg.contains(r##"fill="#FFF3B0""##));
        assert!(svg.contains("marker-end=\"url(#sp-arrow)\""));
        assert!(svg.contains("leads to"));
        assert!(svg.trim_end().ends_with("</svg>"));
    }
}
