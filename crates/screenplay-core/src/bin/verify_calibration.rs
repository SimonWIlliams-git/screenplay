use screenplay_core::calibration::compare_with_reference_pdf;
use screenplay_core::fdx::parse_fdx;
use std::env;
use std::fs;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("Usage: verify_calibration <script.fdx> <final_draft_reference.pdf> [--page N]");
        std::process::exit(1);
    }

    let xml = fs::read_to_string(&args[1]).expect("read fdx");
    let pdf = fs::read(&args[2]).expect("read pdf");
    let doc = parse_fdx(&xml).expect("parse fdx");
    let report = compare_with_reference_pdf(&doc, &pdf).unwrap_or_else(|e| {
        eprintln!("Calibration failed: {}", e);
        std::process::exit(1);
    });

    println!("Screenplay pages: {}", report.screenplay_pages);
    println!("FD13 PDF pages:   {}", report.reference_pages);
    println!(
        "Exact parity:     {:.1}% ({} pages)",
        report.parity_percentage, report.exact_match_pages
    );
    println!("Page 42 match:    {:?}", report.page_42_matches);
    println!("First drift page: {:?}", report.first_drift_page);
    println!("Suggestion:       {}", report.suggestion);
    println!("--- First 10 differing pages ---");
    for d in report
        .diffs
        .iter()
        .filter(|d| !(d.first_line_matches && d.last_line_matches))
        .take(10)
    {
        println!(
            "Page {}: FC[first={:?} | last={:?}] vs FD13[first={:?} | last={:?}]",
            d.page_number,
            d.screenplay_first_line,
            d.screenplay_last_line,
            d.reference_first_line,
            d.reference_last_line
        );
    }

    if args.len() >= 5 && args[3] == "--page" {
        if let Ok(p) = args[4].parse::<usize>() {
            let layout = screenplay_core::paginator::paginate(&doc);
            if let Some(pg) = layout.pages.get(p.saturating_sub(1)) {
                println!(
                    "=== SCREENPLAY PAGE {} ({} lines) ===",
                    pg.label,
                    pg.lines.len()
                );
                for l in &pg.lines {
                    println!(
                        "  slot={:2} y={:5.2} {:?} | {:?}",
                        l.line_slot,
                        l.y_pt / 72.0,
                        l.element_type,
                        l.text
                    );
                }
            }
            let ref_pages = screenplay_core::calibration::extract_pdf_page_lines(&pdf)
                .unwrap_or_else(|e| {
                    eprintln!("PDF extraction failed: {}", e);
                    std::process::exit(1);
                });
            if let Some(ref_pg) = ref_pages.get(p.saturating_sub(1)) {
                println!("=== FD13 PDF PAGE {} ({} lines) ===", p, ref_pg.len());
                for (i, line) in ref_pg.iter().enumerate() {
                    println!("  [{:2}] {:?}", i, line);
                }
            }
        }
    }
}
