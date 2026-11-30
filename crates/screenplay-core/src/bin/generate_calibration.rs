use screenplay_core::calibration::generate_fd13_calibration_script;
use screenplay_core::fdx::serialize_fdx;
use screenplay_core::paginator::paginate;
use screenplay_core::pdf::export_pdf_from_layout;
use std::fs;
use std::path::Path;

fn main() {
    let out_dir = Path::new("calibration");
    fs::create_dir_all(out_dir).expect("create calibration dir");

    let doc = generate_fd13_calibration_script();
    let layout = paginate(&doc);

    let fdx_xml = serialize_fdx(&doc).expect("serialize fdx");
    let fdx_path = out_dir.join("fd13_calibration_suite.fdx");
    fs::write(&fdx_path, fdx_xml).expect("write fdx");

    let pdf_bytes = export_pdf_from_layout(&doc, &layout);
    let pdf_path = out_dir.join("fd13_calibration_suite_screenplay.pdf");
    fs::write(&pdf_path, pdf_bytes).expect("write pdf");

    println!(
        "Generated {} ({} pages, {} scenes, {} lines/page) and {}",
        fdx_path.display(),
        layout.total_pages,
        layout.scenes.len(),
        layout.max_lines_per_page,
        pdf_path.display()
    );
    if let Some(p42) = layout.pages.get(41) {
        println!(
            "Page 42 first line: {:?}",
            p42.lines.first().map(|l| &l.text)
        );
        println!(
            "Page 42 last line:  {:?}",
            p42.lines.last().map(|l| &l.text)
        );
    }
}
