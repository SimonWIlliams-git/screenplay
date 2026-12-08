use screenplay_core::beat_svg::export_beat_board_svg;
use screenplay_core::diff::{compute_script_diff, export_diff_pdf};
use screenplay_core::doc_import::{import_docx, import_rtf};
use screenplay_core::docx_export::export_docx_bytes;
use screenplay_core::fdr_import::import_fdr;
use screenplay_core::fdx::{parse_fdx, serialize_fdx};
use screenplay_core::fountain::{export_fountain, import_fountain};
use screenplay_core::model::{ContentBlock, Document, PageLayout};
use screenplay_core::osf_highland_import::{import_fadein, import_highland};
use screenplay_core::paginator::{paginate, LayoutDocument};
use screenplay_core::pdf::{
    export_batch_cast_sides_with, export_batch_watermarked_pdfs_with, export_pdf_with_options,
    speaking_characters_in_layout, CastSideSummary, PdfExportOptions,
};
use screenplay_core::pdf_import::import_pdf;
use screenplay_core::reports::{breakdown_to_csv, breakdown_to_movie_magic_sex};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_usage() {
    eprintln!(
        r#"screenplay-cli v{VERSION} — Headless Cinema Screenplay Pipeline Tool

USAGE:
  screenplay-cli <COMMAND> [OPTIONS]

COMMANDS:
  info <input> [--json]
      Inspect title, page count, scenes, speaking cast, words, and paper size.

  export <input> -o <output> [OPTIONS]
      Export any supported script (.fdx/.fdr/.fadein/.osf/.highland/.fountain/.docx/.rtf/.pdf)
      to .pdf, .docx, .fdx, .fountain, .csv (breakdown), .sex (Movie Magic), or .svg (Beat Board).
      Options:
        --watermark <TEXT>       Diagonal watermark text on every PDF page
        --scenes <LIST>          Production Sides scene filter (e.g. "1,4,12-15,42A")
        --character <NAME>       Production Sides character filter (e.g. "ELENA")
        --revised-only           Export revised pages only (PDF)
        --color-revisions        Render revised lines & '*' marks in revision ink color
        --no-title-page          Omit title page (PDF)
        --unicode-font           Force embedded Courier Prime TrueType font subset
        --paper <us|a4>          Override paper size before pagination

  batch-sides <input> --out-dir <DIR> [OPTIONS]
      Generate one ready-to-print Production Sides PDF per cast member.
      Options:
        --characters <CSV>       Comma-separated actor names (default: all speaking cast)
        --scenes <LIST>          Optional shooting-day scene filter (e.g. "1,4,12-15")
        --watermark-template <T> Optional per-actor watermark (e.g. "SIDES — {{NAME}}")
        --date <STAMP>           Optional date stamp appended to watermark
        --no-highlight           Disable automatic yellow highlighting of each actor's lines
        --color-revisions        Render revised lines in revision ink color
        --unicode-font           Force embedded Courier Prime TrueType font subset
        --json                   Print JSON manifest to stdout

  batch-pdf <input> --out-dir <DIR> --recipients <FILE|CSV> [OPTIONS]
      Generate individually watermarked Anti-Leak PDFs for cast, producers, and crew.
      Options:
        --recipients <FILE|CSV>  Path to newline-separated text file OR comma-separated names
        --template <TEXT>        Watermark template (default: "CONFIDENTIAL — {{NAME}}")
        --date <STAMP>           Optional date stamp
        --scenes <LIST>          Optional scene filter
        --color-revisions        Render revised lines in revision ink color
        --unicode-font           Force embedded Courier Prime TrueType font subset
        --json                   Print JSON summary to stdout

  diff <old_input> <new_input> [-o <diff.pdf>] [--json]
      Compare two drafts at word level and optionally export a visual Track Changes Diff PDF.

  check <input> [--json]
      Validate parsing & deterministic pagination invariants (exits 0 if healthy).
"#
    );
}

fn load_document(path: &Path) -> Result<Document, String> {
    let bytes =
        fs::read(path).map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let doc = match ext.as_str() {
        "fdx" => {
            let xml = String::from_utf8(bytes)
                .map_err(|e| format!("Invalid UTF-8 in FDX '{}': {}", path.display(), e))?;
            parse_fdx(&xml).map_err(|e| e.to_string())?
        }
        "fdr" | "fdt" => import_fdr(&bytes)?,
        "fadein" | "osf" => import_fadein(&bytes)?,
        "highland" => import_highland(&bytes)?,
        "fountain" | "spmd" | "txt" => {
            let text = String::from_utf8_lossy(&bytes);
            import_fountain(&text)
        }
        "docx" => import_docx(&bytes)?,
        "rtf" => import_rtf(&bytes)?,
        "pdf" => import_pdf(&bytes)?,
        other => {
            return Err(format!(
                "Unsupported input extension '.{}'. Supported: .fdx, .fdr, .fdt, .fadein, .osf, .highland, .fountain, .docx, .rtf, .pdf",
                other
            ));
        }
    };
    // All importers (`parse_fdx`, `import_fountain`, `import_pdf`, `import_fdr`, `import_docx`,
    // `import_rtf`, `import_fadein`, `import_highland`) already populate `smart_type`.
    Ok(doc)
}

fn count_words(doc: &Document) -> usize {
    doc.blocks
        .iter()
        .map(|b| match b {
            ContentBlock::Paragraph(p) => p.plain_text().split_whitespace().count(),
            ContentBlock::DualDialogue(d) => {
                d.left
                    .iter()
                    .map(|p| p.plain_text().split_whitespace().count())
                    .sum::<usize>()
                    + d.right
                        .iter()
                        .map(|p| p.plain_text().split_whitespace().count())
                        .sum::<usize>()
            }
        })
        .sum()
}

fn apply_paper_override(doc: &mut Document, paper: Option<&str>) -> Result<(), String> {
    if let Some(p) = paper {
        let target = match p.to_ascii_lowercase().as_str() {
            "us" | "letter" | "usletter" | "us-letter" => PageLayout::us_letter_fd13(),
            "a4" => PageLayout::a4_european(),
            other => {
                return Err(format!("Unknown --paper '{}'. Use 'us' or 'a4'.", other));
            }
        };
        // Only override paper size dimensions so scene numbers, margins, line spacing, and
        // sentence-break settings on the input document are preserved intact.
        doc.page_layout.preset = target.preset;
        doc.page_layout.page_width_in = target.page_width_in;
        doc.page_layout.page_height_in = target.page_height_in;
    }
    Ok(())
}

fn next_flag_value(args: &[String], i: &mut usize, flag: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("Missing value for flag '{}'", flag))
}

#[derive(Serialize)]
struct InfoReport {
    title: String,
    author: String,
    paper_size: String,
    total_pages: usize,
    total_scenes: usize,
    total_blocks: usize,
    total_words: usize,
    speaking_characters: Vec<String>,
}

fn cmd_info(args: &[String]) -> Result<(), String> {
    let mut input: Option<PathBuf> = None;
    let mut as_json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => as_json = true,
            a if a.starts_with('-') => return Err(format!("Unknown option '{}'", a)),
            a => {
                if input.is_none() {
                    input = Some(PathBuf::from(a));
                } else {
                    return Err(format!("Unexpected argument '{}'", a));
                }
            }
        }
    }
    let path = input.ok_or_else(|| "Missing <input> screenplay path.".to_string())?;
    let doc = load_document(&path)?;
    let layout = paginate(&doc);
    let cast = speaking_characters_in_layout(&layout);
    let report = InfoReport {
        title: if doc.title_page.title.trim().is_empty() {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Untitled")
                .to_string()
        } else {
            doc.title_page.title.clone()
        },
        author: doc.title_page.author.clone(),
        paper_size: format!("{:?}", doc.page_layout.preset),
        total_pages: layout.total_pages,
        total_scenes: layout.scenes.len(),
        total_blocks: doc.blocks.len(),
        total_words: count_words(&doc),
        speaking_characters: cast,
    };

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
    } else {
        println!("Title:      {}", report.title);
        if !report.author.trim().is_empty() {
            println!("Author:     {}", report.author);
        }
        println!("Paper:      {}", report.paper_size);
        println!("Pages:      {}", report.total_pages);
        println!("Scenes:     {}", report.total_scenes);
        println!("Blocks:     {}", report.total_blocks);
        println!("Words:      {}", report.total_words);
        println!(
            "Cast ({}):  {}",
            report.speaking_characters.len(),
            report.speaking_characters.join(", ")
        );
    }
    Ok(())
}

fn cmd_export(args: &[String]) -> Result<(), String> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut opts = PdfExportOptions::default();
    let mut paper: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                output = Some(PathBuf::from(next_flag_value(args, &mut i, "-o")?));
            }
            "--watermark" => {
                opts.watermark_text = Some(next_flag_value(args, &mut i, "--watermark")?);
            }
            "--scenes" => {
                opts.sides_scenes = Some(next_flag_value(args, &mut i, "--scenes")?);
            }
            "--character" => {
                opts.sides_character = Some(next_flag_value(args, &mut i, "--character")?);
            }
            "--revised-only" => opts.revised_pages_only = true,
            "--color-revisions" => opts.color_revision_text = true,
            "--no-title-page" => opts.include_title_page = false,
            "--unicode-font" => opts.embed_unicode_font = true,
            "--paper" => {
                paper = Some(next_flag_value(args, &mut i, "--paper")?);
            }
            a if a.starts_with('-') => return Err(format!("Unknown option '{}'", a)),
            a => {
                if input.is_none() {
                    input = Some(PathBuf::from(a));
                } else {
                    return Err(format!("Unexpected argument '{}'", a));
                }
            }
        }
        i += 1;
    }

    let in_path = input.ok_or_else(|| "Missing <input> screenplay path.".to_string())?;
    let out_path = output.ok_or_else(|| "Missing -o <output> path.".to_string())?;

    let mut doc = load_document(&in_path)?;
    apply_paper_override(&mut doc, paper.as_deref())?;

    let ext = out_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let is_filtered_pdf = ext == "pdf"
        && (opts.sides_scenes.is_some()
            || opts.sides_character.is_some()
            || opts.revised_pages_only);

    let mut paginated_pages: Option<usize> = None;
    let bytes: Vec<u8> = match ext.as_str() {
        "pdf" => {
            let layout: LayoutDocument = paginate(&doc);
            paginated_pages = Some(layout.total_pages);
            if is_filtered_pdf {
                opts.include_title_page = false;
            }
            export_pdf_with_options(&doc, &layout, &opts)
        }
        "docx" => export_docx_bytes(&doc)?,
        "fdx" => serialize_fdx(&doc).map_err(|e| e.to_string())?.into_bytes(),
        "fountain" => export_fountain(&doc).into_bytes(),
        "csv" => {
            let layout: LayoutDocument = paginate(&doc);
            paginated_pages = Some(layout.total_pages);
            breakdown_to_csv(&doc, &layout).into_bytes()
        }
        "sex" => {
            let layout: LayoutDocument = paginate(&doc);
            paginated_pages = Some(layout.total_pages);
            breakdown_to_movie_magic_sex(&doc, &layout).into_bytes()
        }
        "svg" => export_beat_board_svg(&doc, "en").into_bytes(),
        other => {
            return Err(format!(
                "Unsupported output extension '.{}'. Supported: .pdf, .docx, .fdx, .fountain, .csv, .sex, .svg",
                other
            ));
        }
    };

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating output directory: {}", e))?;
        }
    }

    fs::write(&out_path, &bytes)
        .map_err(|e| format!("Failed writing '{}': {}", out_path.display(), e))?;
    if is_filtered_pdf {
        println!(
            "Exported filtered PDF '{}' (source {} pages, {} bytes).",
            out_path.display(),
            paginated_pages.unwrap_or(0),
            bytes.len()
        );
    } else if let Some(pgs) = paginated_pages {
        println!(
            "Exported '{}' ({} pages, {} bytes).",
            out_path.display(),
            pgs,
            bytes.len()
        );
    } else {
        println!(
            "Exported '{}' ({} blocks, {} bytes).",
            out_path.display(),
            doc.blocks.len(),
            bytes.len()
        );
    }
    Ok(())
}

#[derive(Serialize)]
struct BatchSidesManifest {
    output_dir: String,
    files_written: usize,
    sides: Vec<CastSideSummary>,
}

fn cmd_batch_sides(args: &[String]) -> Result<(), String> {
    let mut input: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut characters: Vec<String> = Vec::new();
    let mut wm_template: Option<String> = None;
    let mut date_stamp: Option<String> = None;
    let mut highlight_actor = true;
    let mut as_json = false;
    let mut opts = PdfExportOptions::default();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out-dir" | "-o" => {
                out_dir = Some(PathBuf::from(next_flag_value(args, &mut i, "--out-dir")?));
            }
            "--characters" => {
                let raw = next_flag_value(args, &mut i, "--characters")?;
                for part in raw.split([',', ';']) {
                    let trimmed = part.trim();
                    if !trimmed.is_empty() {
                        characters.push(trimmed.to_string());
                    }
                }
            }
            "--scenes" => {
                opts.sides_scenes = Some(next_flag_value(args, &mut i, "--scenes")?);
            }
            "--watermark-template" => {
                wm_template = Some(next_flag_value(args, &mut i, "--watermark-template")?);
            }
            "--date" => {
                date_stamp = Some(next_flag_value(args, &mut i, "--date")?);
            }
            "--no-highlight" => highlight_actor = false,
            "--color-revisions" => opts.color_revision_text = true,
            "--unicode-font" => opts.embed_unicode_font = true,
            "--json" => as_json = true,
            a if a.starts_with('-') => return Err(format!("Unknown option '{}'", a)),
            a => {
                if input.is_none() {
                    input = Some(PathBuf::from(a));
                } else {
                    return Err(format!("Unexpected argument '{}'", a));
                }
            }
        }
        i += 1;
    }

    let in_path = input.ok_or_else(|| "Missing <input> screenplay path.".to_string())?;
    let dir_path = out_dir.ok_or_else(|| "Missing --out-dir <DIR>.".to_string())?;

    let doc = load_document(&in_path)?;
    let layout = paginate(&doc);
    fs::create_dir_all(&dir_path).map_err(|e| {
        format!(
            "Failed creating output directory '{}': {}",
            dir_path.display(),
            e
        )
    })?;

    let sides = export_batch_cast_sides_with(
        &doc,
        &layout,
        &characters,
        wm_template.as_deref(),
        date_stamp.as_deref(),
        highlight_actor,
        &opts,
        |filename, pdf_bytes| {
            let full = dir_path.join(&filename);
            fs::write(&full, &pdf_bytes)
                .map_err(|e| format!("Failed writing '{}': {}", full.display(), e))
        },
    )?;

    if as_json {
        let manifest = BatchSidesManifest {
            output_dir: dir_path.display().to_string(),
            files_written: sides.len(),
            sides,
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "Generated {} Cast Sides PDF(s) in '{}':",
            sides.len(),
            dir_path.display()
        );
        for s in &sides {
            println!(
                "  - {:<20} -> {} ({} pg: {})",
                s.character,
                s.filename,
                s.page_count,
                s.page_labels.join(", ")
            );
        }
    }
    Ok(())
}

#[derive(Serialize)]
struct BatchPdfSummary {
    output_dir: String,
    files_written: usize,
    filenames: Vec<String>,
}

fn parse_recipients_arg(spec: &str) -> Result<Vec<String>, String> {
    let trimmed = spec.trim();
    let p = Path::new(trimmed);
    if p.is_file() {
        let content = fs::read_to_string(p)
            .map_err(|e| format!("Failed reading recipients file '{}': {}", spec, e))?;
        Ok(content
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect())
    } else {
        let lower = trimmed.to_ascii_lowercase();
        if p.is_dir()
            || (!trimmed.contains(',')
                && !trimmed.contains(';')
                && !trimmed.contains('\n')
                && (trimmed.contains('/')
                    || trimmed.contains('\\')
                    || lower.ends_with(".txt")
                    || lower.ends_with(".csv")))
        {
            return Err(format!(
                "Recipients file not found: '{}'. Pass an existing file path or a comma-separated list of names.",
                trimmed
            ));
        }
        Ok(spec
            .split([',', ';', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect())
    }
}

fn cmd_batch_pdf(args: &[String]) -> Result<(), String> {
    let mut input: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut recipients_spec: Option<String> = None;
    let mut template = "CONFIDENTIAL — {NAME}".to_string();
    let mut date_stamp: Option<String> = None;
    let mut as_json = false;
    let mut opts = PdfExportOptions::default();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out-dir" | "-o" => {
                out_dir = Some(PathBuf::from(next_flag_value(args, &mut i, "--out-dir")?));
            }
            "--recipients" => {
                recipients_spec = Some(next_flag_value(args, &mut i, "--recipients")?);
            }
            "--template" => {
                template = next_flag_value(args, &mut i, "--template")?;
            }
            "--date" => {
                date_stamp = Some(next_flag_value(args, &mut i, "--date")?);
            }
            "--scenes" => {
                opts.sides_scenes = Some(next_flag_value(args, &mut i, "--scenes")?);
            }
            "--color-revisions" => opts.color_revision_text = true,
            "--unicode-font" => opts.embed_unicode_font = true,
            "--json" => as_json = true,
            a if a.starts_with('-') => return Err(format!("Unknown option '{}'", a)),
            a => {
                if input.is_none() {
                    input = Some(PathBuf::from(a));
                } else {
                    return Err(format!("Unexpected argument '{}'", a));
                }
            }
        }
        i += 1;
    }

    let in_path = input.ok_or_else(|| "Missing <input> screenplay path.".to_string())?;
    let dir_path = out_dir.ok_or_else(|| "Missing --out-dir <DIR>.".to_string())?;
    let rec_spec = recipients_spec.ok_or_else(|| "Missing --recipients <FILE|CSV>.".to_string())?;
    let recipients = parse_recipients_arg(&rec_spec)?;
    if recipients.is_empty() {
        return Err("No recipients found.".to_string());
    }

    let doc = load_document(&in_path)?;
    let layout = paginate(&doc);
    fs::create_dir_all(&dir_path).map_err(|e| {
        format!(
            "Failed creating output directory '{}': {}",
            dir_path.display(),
            e
        )
    })?;
    let mut filenames = Vec::new();
    let count = export_batch_watermarked_pdfs_with(
        &doc,
        &layout,
        &recipients,
        &template,
        date_stamp.as_deref(),
        &opts,
        |filename, pdf_bytes| {
            let full = dir_path.join(&filename);
            fs::write(&full, &pdf_bytes)
                .map_err(|e| format!("Failed writing '{}': {}", full.display(), e))?;
            filenames.push(filename);
            Ok::<(), String>(())
        },
    )?;

    if as_json {
        let summary = BatchPdfSummary {
            output_dir: dir_path.display().to_string(),
            files_written: count,
            filenames,
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&summary).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "Generated {} watermarked PDF(s) in '{}'.",
            count,
            dir_path.display()
        );
    }
    Ok(())
}

fn cmd_diff(args: &[String]) -> Result<(), String> {
    let mut old_path: Option<PathBuf> = None;
    let mut new_path: Option<PathBuf> = None;
    let mut pdf_out: Option<PathBuf> = None;
    let mut as_json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                pdf_out = Some(PathBuf::from(next_flag_value(args, &mut i, "-o")?));
            }
            "--json" => as_json = true,
            a if a.starts_with('-') => return Err(format!("Unknown option '{}'", a)),
            a => {
                if old_path.is_none() {
                    old_path = Some(PathBuf::from(a));
                } else if new_path.is_none() {
                    new_path = Some(PathBuf::from(a));
                } else {
                    return Err(format!("Unexpected argument '{}'", a));
                }
            }
        }
        i += 1;
    }

    let old_p = old_path.ok_or_else(|| "Missing <old_input> path.".to_string())?;
    let new_p = new_path.ok_or_else(|| "Missing <new_input> path.".to_string())?;
    let old_doc = load_document(&old_p)?;
    let new_doc = load_document(&new_p)?;
    let report = compute_script_diff(&new_doc, &old_doc, old_p.display().to_string());

    if let Some(out) = pdf_out {
        let bytes = export_diff_pdf(&new_doc, &report, false)?;
        if let Some(parent) = out.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating diff output directory: {}", e))?;
            }
        }
        fs::write(&out, &bytes)
            .map_err(|e| format!("Failed writing diff PDF '{}': {}", out.display(), e))?;
    }

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "Diff: +{} inserted, -{} deleted, ~{} modified, {} unchanged",
            report.added_blocks,
            report.deleted_blocks,
            report.modified_blocks,
            report.unchanged_blocks
        );
    }
    Ok(())
}

#[derive(Serialize)]
struct CheckReport {
    ok: bool,
    total_pages: usize,
    total_scenes: usize,
    total_blocks: usize,
    speaking_cast_count: usize,
}

fn cmd_check(args: &[String]) -> Result<(), String> {
    let mut input: Option<PathBuf> = None;
    let mut as_json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => as_json = true,
            a if a.starts_with('-') => return Err(format!("Unknown option '{}'", a)),
            a => {
                if input.is_none() {
                    input = Some(PathBuf::from(a));
                } else {
                    return Err(format!("Unexpected argument '{}'", a));
                }
            }
        }
    }
    let path = input.ok_or_else(|| "Missing <input> screenplay path.".to_string())?;
    let doc = load_document(&path)?;
    let layout = paginate(&doc);
    if layout.total_pages == 0 {
        return Err("Pagination produced 0 pages.".to_string());
    }
    let cast = speaking_characters_in_layout(&layout);
    let report = CheckReport {
        ok: true,
        total_pages: layout.total_pages,
        total_scenes: layout.scenes.len(),
        total_blocks: doc.blocks.len(),
        speaking_cast_count: cast.len(),
    };
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "OK: '{}' -> {} pages, {} scenes, {} blocks, {} speaking cast.",
            path.display(),
            report.total_pages,
            report.total_scenes,
            report.total_blocks,
            report.speaking_cast_count
        );
    }
    Ok(())
}

fn run_cli(args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.first() else {
        print_usage();
        return Ok(());
    };
    match cmd.as_str() {
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        "-V" | "--version" | "version" => {
            println!("screenplay-cli {}", VERSION);
            Ok(())
        }
        "info" => cmd_info(&args[1..]),
        "export" => cmd_export(&args[1..]),
        "batch-sides" => cmd_batch_sides(&args[1..]),
        "batch-pdf" => cmd_batch_pdf(&args[1..]),
        "diff" => cmd_diff(&args[1..]),
        "check" => cmd_check(&args[1..]),
        other => Err(format!(
            "Unknown command '{}'. Run 'screenplay-cli --help' for usage.",
            other
        )),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run_cli(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {}", msg);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use screenplay_core::model::{ElementType, Paragraph};

    #[test]
    fn cli_end_to_end_export_and_batch_sides_work() {
        let mut doc = Document::new_us_letter_screenplay();
        doc.title_page.title = "CLI TEST FILM".to_string();
        doc.blocks = vec![
            ContentBlock::Paragraph(Paragraph::new(ElementType::SceneHeading, "INT. LAB - DAY")),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "ELENA")),
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::Dialogue,
                "We are shipping version zero point three.",
            )),
            ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "MARCO")),
            ContentBlock::Paragraph(Paragraph::new(
                ElementType::Dialogue,
                "And every actor gets their own sides PDF.",
            )),
        ];
        doc.refresh_smart_type();

        let tmp = std::env::temp_dir().join(format!("screenplay_cli_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("create temp dir");

        let fdx_path = tmp.join("script.fdx");
        fs::write(&fdx_path, serialize_fdx(&doc).expect("serialize fdx")).expect("write fdx");

        let pdf_out = tmp.join("out.pdf");
        run_cli(&[
            "export".into(),
            fdx_path.to_string_lossy().into(),
            "-o".into(),
            pdf_out.to_string_lossy().into(),
            "--paper".into(),
            "a4".into(),
        ])
        .expect("export pdf");
        assert!(fs::metadata(&pdf_out).expect("pdf exists").len() > 500);

        let sides_dir = tmp.join("sides");
        run_cli(&[
            "batch-sides".into(),
            fdx_path.to_string_lossy().into(),
            "--out-dir".into(),
            sides_dir.to_string_lossy().into(),
            "--watermark-template".into(),
            "SIDES — {NAME}".into(),
        ])
        .expect("batch sides");

        let elena_pdf = sides_dir.join("CLI TEST FILM - SIDES - ELENA.pdf");
        let marco_pdf = sides_dir.join("CLI TEST FILM - SIDES - MARCO.pdf");
        assert!(elena_pdf.is_file(), "expected Elena sides PDF");
        assert!(marco_pdf.is_file(), "expected Marco sides PDF");

        run_cli(&["check".into(), fdx_path.to_string_lossy().into()]).expect("check");
        let _ = fs::remove_dir_all(&tmp);
    }
}
