use crate::metrics::*;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Whether a laid-out visual line originates from user content or auto-generated continuation chrome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineKind {
    Content,
    DialogueMore,
    DialogueContdHeader,
    SceneContinuedBottom,
    SceneContinuedTop,
    DualDialogueLeft,
    DualDialogueRight,
}

/// A single positioned line on a rendered screenplay page with exact typographic coordinates in points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionedLine {
    /// Original paragraph ID (empty for synthetic continuation headers/footers).
    pub paragraph_id: String,
    pub block_index: usize,
    pub element_type: ElementType,
    pub kind: LineKind,
    pub text: String,
    pub spans: Vec<WrappedSpan>,
    /// 0-based line slot on this page (`0..max_lines_per_page`).
    pub line_slot: usize,
    /// Exact X coordinate from left edge of physical page in points (`72 pt = 1 in`).
    pub x_pt: f64,
    /// Exact Y coordinate from top edge of physical page in points (`72 pt = 1 in`).
    pub y_pt: f64,
    /// Max box width in points for alignment rendering.
    pub width_pt: f64,
    pub alignment: Alignment,
    /// Optional scene number printed in left/right margins (only on first line of a Scene Heading).
    pub scene_number: Option<String>,
    /// Optional revision mark (`*`) printed in right margin.
    pub revision_mark: Option<String>,
    pub revision_id: Option<u32>,
    /// Start UTF-16 offset within the source paragraph (for exact cross-paragraph drag selection).
    #[serde(default)]
    pub char_start: usize,
    /// End UTF-16 offset within the source paragraph.
    #[serde(default)]
    pub char_end: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutPage {
    /// 1-based physical index in the laid-out stack.
    pub index: usize,
    /// Display page label (e.g. "1", "42", "42A").
    pub label: String,
    pub header_left: String,
    #[serde(default)]
    pub header_center: String,
    pub header_right: String,
    pub footer_text: String,
    /// WGA page color hex (e.g. "#FFFFFF" for White, "#E6F1FF" for Blue revision page).
    pub page_color_hex: String,
    pub has_revisions: bool,
    /// Revision set IDs present on this page (for single-color revision PDF export!).
    #[serde(default)]
    pub revision_ids: Vec<u32>,
    pub lines: Vec<PositionedLine>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneLayoutSummary {
    pub index: usize,
    pub number: String,
    pub heading: String,
    pub paragraph_id: String,
    pub block_index: usize,
    pub start_page: String,
    pub start_line: usize,
    pub total_lines: usize,
    /// Industry standard screenplay length in 1/8ths of a page (e.g. "3/8", "1 2/8").
    pub length_eighths: String,
    pub omitted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutDocument {
    pub page_width_pt: f64,
    pub page_height_pt: f64,
    pub top_margin_pt: f64,
    pub bottom_margin_pt: f64,
    pub header_margin_pt: f64,
    pub footer_margin_pt: f64,
    pub line_height_pt: f64,
    pub char_width_pt: f64,
    pub max_lines_per_page: usize,
    pub pages: Vec<Arc<LayoutPage>>,
    pub scenes: Vec<SceneLayoutSummary>,
    pub total_pages: usize,
    pub estimated_minutes: f64,
}

/// Minimal incremental layout patch returned over IPC during live typing:
/// instead of serializing 150+ pages (~600 KB JSON) on every keystroke, only the
/// 1–2 pages that actually changed are transmitted (~3 KB JSON — 99% payload reduction!).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutDelta {
    pub total_pages: usize,
    pub estimated_minutes: f64,
    pub changed_pages: Vec<(usize, Arc<LayoutPage>)>,
    pub scenes: Option<Vec<SceneLayoutSummary>>,
}

/// Compute the minimal page-level diff between `prev` and `next`.
pub fn diff_layout(prev: Option<&LayoutDocument>, next: &LayoutDocument) -> LayoutDelta {
    let mut changed_pages: Vec<(usize, Arc<LayoutPage>)> = Vec::new();
    let scenes = match prev {
        Some(p) => {
            for (idx, np) in next.pages.iter().enumerate() {
                let same = p
                    .pages
                    .get(idx)
                    .is_some_and(|op| Arc::ptr_eq(op, np) || op == np);
                if !same {
                    changed_pages.push((idx, Arc::clone(np)));
                }
            }
            if p.scenes != next.scenes {
                Some(next.scenes.clone())
            } else {
                None
            }
        }
        None => {
            for (idx, np) in next.pages.iter().enumerate() {
                changed_pages.push((idx, Arc::clone(np)));
            }
            Some(next.scenes.clone())
        }
    };

    LayoutDelta {
        total_pages: next.total_pages,
        estimated_minutes: next.estimated_minutes,
        changed_pages,
        scenes,
    }
}

/// Convert line count into industry-standard 1/8ths of a page string (e.g. `3/8`, `1 4/8`).
pub fn format_eighths(lines: usize, lines_per_page: usize) -> String {
    let lpp = lines_per_page.max(1) as f64;
    let total_eighths = ((lines as f64 / lpp) * 8.0).round().max(1.0) as usize;
    let whole = total_eighths / 8;
    let rem = total_eighths % 8;
    match (whole, rem) {
        (0, r) => format!("{}/8", r.max(1)),
        (w, 0) => format!("{}", w),
        (w, r) => format!("{} {}/8", w, r),
    }
}

/// Normalize character name for automatic `(CONT'D)` matching (strips extensions like `(V.O.)`, `(CONT'D)`).
fn base_character_name(raw: &str) -> String {
    raw.split('(').next().unwrap_or("").trim().to_uppercase()
}

/// Normalize an element's line spacing multiplier (`1.0`, `1.5`, `2.0`, etc.).
fn normalized_spacing(setting: &ElementSetting) -> f64 {
    if setting.spacing.is_finite() && setting.spacing >= 1.0 {
        setting.spacing.min(3.0)
    } else {
        1.0
    }
}

/// Convert a wrapped line count with an element's line spacing multiplier into vertical page slots.
/// For `spacing == 1.0`, returns `line_count` verbatim (preserving bit-for-bit FD13 parity).
fn slots_for_lines(line_count: usize, spacing: f64) -> usize {
    if line_count == 0 {
        return 0;
    }
    if (spacing - 1.0).abs() < 1e-6 {
        return line_count;
    }
    (((line_count - 1) as f64) * spacing + 1.0).ceil() as usize
}

/// Maximum number of wrapped lines at `spacing` that fit within `avail_slots` vertical slots.
fn max_lines_in_slots(avail_slots: usize, spacing: f64) -> usize {
    if avail_slots == 0 {
        return 0;
    }
    if (spacing - 1.0).abs() < 1e-6 {
        return avail_slots;
    }
    (((avail_slots - 1) as f64) / spacing).floor() as usize + 1
}

struct PageBuilder {
    pages: Vec<Arc<LayoutPage>>,
    current_lines: Vec<PositionedLine>,
    current_line_cursor: f64,
    max_lines: usize,
    lh_pt: f64,
    top_pt: f64,
    base_page_number: u32,
    a_page_suffix: u32,
    in_scene: bool,
    scene_continued_count: u32,
    current_page_revision_ids: Vec<u32>,
}

impl PageBuilder {
    fn new(doc: &Document) -> Self {
        Self {
            pages: Vec::new(),
            current_lines: Vec::new(),
            current_line_cursor: 0.0,
            max_lines: max_lines_per_page(&doc.page_layout),
            lh_pt: line_height_pt(&doc.page_layout),
            top_pt: doc.page_layout.top_margin_in * PT_PER_INCH,
            base_page_number: doc.header_and_footer.starting_page.max(1),
            a_page_suffix: 0,
            in_scene: false,
            scene_continued_count: 0,
            current_page_revision_ids: Vec::new(),
        }
    }

    fn current_label(&self) -> String {
        if self.a_page_suffix == 0 {
            self.base_page_number.to_string()
        } else {
            let suffix = alpha_suffix(self.a_page_suffix);
            format!("{}{}", self.base_page_number, suffix)
        }
    }

    fn cursor_slot(&self) -> usize {
        self.current_line_cursor.ceil().max(0.0) as usize
    }

    fn remaining_lines(&self) -> usize {
        self.max_lines.saturating_sub(self.cursor_slot())
    }

    fn is_top_of_page(&self) -> bool {
        self.current_line_cursor <= 1e-6
    }

    /// True if at least one real content line (not just top-of-page `CONTINUED:` / `CHARACTER (CONT'D)`)
    /// has already been placed on the current page.
    fn has_body_content(&self) -> bool {
        self.current_lines.iter().any(|l| {
            matches!(
                l.kind,
                LineKind::Content | LineKind::DualDialogueLeft | LineKind::DualDialogueRight
            )
        })
    }

    fn record_line_revisions(&mut self, line: &PositionedLine) {
        if let Some(rev) = line.revision_id.filter(|&id| id > 0) {
            if !self.current_page_revision_ids.contains(&rev) {
                self.current_page_revision_ids.push(rev);
            }
        }
        for sp in &line.spans {
            if let Some(rev) = sp.revision_id.filter(|&id| id > 0) {
                if !self.current_page_revision_ids.contains(&rev) {
                    self.current_page_revision_ids.push(rev);
                }
            }
        }
    }

    fn push_line(&mut self, line: PositionedLine) {
        self.push_line_with_advance(line, 1.0);
    }

    fn push_line_with_advance(&mut self, mut line: PositionedLine, advance: f64) {
        line.line_slot = self.current_line_cursor.round().max(0.0) as usize;
        line.y_pt = self.top_pt + self.current_line_cursor * self.lh_pt;
        self.record_line_revisions(&line);
        self.current_lines.push(line);
        self.current_line_cursor += advance.max(1.0);
    }

    /// Push a line at a specific line_slot (used for Dual Dialogue parallel columns).
    fn push_line_at(&mut self, mut line: PositionedLine, slot: usize) {
        line.line_slot = slot;
        line.y_pt = self.top_pt + (slot as f64) * self.lh_pt;
        self.record_line_revisions(&line);
        self.current_lines.push(line);
    }

    fn advance_blank_lines(&mut self, blank: usize) {
        if self.is_top_of_page() {
            return; // Never add SpaceBefore blank lines at the very top of a page!
        }
        self.current_line_cursor =
            (self.current_line_cursor + blank as f64).min(self.max_lines as f64);
    }

    fn advance_blank_lines_including_top(&mut self, blank: usize) {
        self.current_line_cursor =
            (self.current_line_cursor + blank as f64).min(self.max_lines as f64);
    }

    fn scene_continued_body_bounds(doc: &Document) -> (f64, f64) {
        let action_setting = doc.setting_for_ref(&ElementType::Action);
        let raw_w = doc.page_layout.page_width_in;
        let page_w_in = if raw_w.is_finite() {
            raw_w.max(0.5)
        } else {
            8.5
        };
        let margin_in = 0.25_f64.min(page_w_in * 0.25);
        let right_limit = (page_w_in - margin_in).max(margin_in);
        let usable_w_in = (right_limit - margin_in).max(0.0);
        let min_box_in = 1.0_f64.min(usable_w_in);
        let max_left_in = (right_limit - min_box_in).max(margin_in);
        let raw_left = if action_setting.left_indent_in.is_finite() {
            action_setting.left_indent_in
        } else {
            margin_in
        };
        let raw_right = if action_setting.right_indent_in.is_finite() {
            action_setting.right_indent_in
        } else {
            right_limit
        };
        let body_left_in = raw_left.max(margin_in).min(max_left_in);
        let min_right_in = (body_left_in + min_box_in).min(right_limit);
        let body_right_in = raw_right.max(min_right_in).min(right_limit);
        (body_left_in, body_right_in)
    }

    /// Flush current page and start the next page.
    /// If `locked_target_label` is `Some(lbl)`, forces the next page's label to `lbl`.
    /// If `doc.locked_pages.pages_locked` and `locked_target_label` is `None`, creates an A-Page (`42A`, `42B`).
    fn start_new_page(
        &mut self,
        doc: &Document,
        emit_scene_continued: bool,
        locked_target_label: Option<&str>,
    ) {
        if emit_scene_continued
            && self.in_scene
            && doc.mores_and_continueds.scene_breaks_bottom
            && !self.current_lines.is_empty()
        {
            let slot = self.cursor_slot().min(self.max_lines.saturating_sub(1));
            let (body_left_in, body_right_in) = Self::scene_continued_body_bounds(doc);
            let cont_w_in = 2.00_f64.min(body_right_in - body_left_in);
            let cont_x = (body_right_in - cont_w_in) * PT_PER_INCH;
            let cont_w = cont_w_in * PT_PER_INCH;
            self.push_line_at(
                PositionedLine {
                    paragraph_id: String::new(),
                    block_index: 0,
                    element_type: ElementType::Transition,
                    kind: LineKind::SceneContinuedBottom,
                    text: doc.mores_and_continueds.scene_bottom_text.clone(),
                    spans: vec![WrappedSpan {
                        text: doc.mores_and_continueds.scene_bottom_text.clone(),
                        style: TextStyle::default(),
                        revision_id: None,
                    }],
                    line_slot: slot,
                    x_pt: cont_x,
                    y_pt: 0.0,
                    width_pt: cont_w,
                    alignment: Alignment::Right,
                    scene_number: None,
                    revision_mark: None,
                    revision_id: None,
                    char_start: 0,
                    char_end: 0,
                },
                slot,
            );
        }

        let label = self.current_label();
        let page_index = self.pages.len() + 1;
        let show_header = doc.header_and_footer.header_visible
            && (page_index > 1 || doc.header_and_footer.header_first_page);
        let header_right = if show_header {
            if !doc.header_and_footer.header_right_text.trim().is_empty() {
                expand_dynamic_hf_tokens(&doc.header_and_footer.header_right_text, doc, &label)
            } else if doc.header_and_footer.show_page_number {
                format!("{}.", label)
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        let header_left = if show_header {
            expand_dynamic_hf_tokens(&doc.header_and_footer.header_left_text, doc, &label)
        } else {
            String::new()
        };
        let header_center = if show_header {
            expand_dynamic_hf_tokens(&doc.header_and_footer.header_center_text, doc, &label)
        } else {
            String::new()
        };
        let show_footer = doc.header_and_footer.footer_visible
            && (page_index > 1 || doc.header_and_footer.footer_first_page);
        let footer_text = if show_footer {
            expand_dynamic_hf_tokens(&doc.header_and_footer.footer_text, doc, &label)
        } else {
            String::new()
        };

        let page_color_hex =
            if doc.revisions.show_page_colors && !self.current_page_revision_ids.is_empty() {
                let max_rev = *self.current_page_revision_ids.iter().max().unwrap_or(&0);
                doc.revisions
                    .sets
                    .iter()
                    .find(|s| s.id == max_rev)
                    .map(|s| s.page_color_hex.clone())
                    .unwrap_or_else(|| "#FFFFFF".to_string())
            } else {
                "#FFFFFF".to_string()
            };

        let has_revisions = !self.current_page_revision_ids.is_empty();
        let revision_ids = self.current_page_revision_ids.clone();
        let finished_lines = std::mem::take(&mut self.current_lines);

        self.pages.push(Arc::new(LayoutPage {
            index: page_index,
            label,
            header_left,
            header_center,
            header_right,
            footer_text,
            page_color_hex,
            has_revisions,
            revision_ids,
            lines: finished_lines,
        }));

        self.current_line_cursor = 0.0;
        self.current_page_revision_ids.clear();

        // Advance page label
        if let Some(target) = locked_target_label {
            if let Ok(num) = target.parse::<u32>() {
                self.base_page_number = num;
                self.a_page_suffix = 0;
            } else {
                // Parse numeric prefix + full base-26 alpha suffix (e.g. "42B" -> base 42, suffix 2)
                let digit_end = target.bytes().take_while(|b| b.is_ascii_digit()).count();
                let digits = &target[..digit_end];
                let suffix_str = &target[digit_end..];
                if let Ok(num) = digits.parse::<u32>() {
                    self.base_page_number = num;
                    self.a_page_suffix = parse_alpha_suffix(suffix_str);
                } else {
                    self.base_page_number = self.base_page_number.saturating_add(1);
                    self.a_page_suffix = 0;
                }
            }
        } else if doc.locked_pages.pages_locked {
            // Overflow on a locked page produces A-Page (42 -> 42A -> 42B)
            self.a_page_suffix = self.a_page_suffix.saturating_add(1);
        } else {
            self.base_page_number = self.base_page_number.saturating_add(1);
            self.a_page_suffix = 0;
        }

        // Emit top-of-page CONTINUED: if scene continues across page
        if emit_scene_continued && self.in_scene && doc.mores_and_continueds.scene_breaks_top {
            self.scene_continued_count += 1;
            let text = if doc.mores_and_continueds.scene_continued_number
                && self.scene_continued_count > 1
            {
                format!(
                    "{} ({})",
                    doc.mores_and_continueds.scene_top_text, self.scene_continued_count
                )
            } else {
                doc.mores_and_continueds.scene_top_text.clone()
            };
            let (body_left_in, body_right_in) = Self::scene_continued_body_bounds(doc);
            let body_left_x = body_left_in * PT_PER_INCH;
            let top_w = (body_right_in - body_left_in) * PT_PER_INCH;
            self.push_line(PositionedLine {
                paragraph_id: String::new(),
                block_index: 0,
                element_type: ElementType::Action,
                kind: LineKind::SceneContinuedTop,
                text: text.clone(),
                spans: vec![WrappedSpan {
                    text,
                    style: TextStyle::default(),
                    revision_id: None,
                }],
                line_slot: 0,
                x_pt: body_left_x,
                y_pt: 0.0,
                width_pt: top_w,
                alignment: Alignment::Left,
                scene_number: None,
                revision_mark: None,
                revision_id: None,
                char_start: 0,
                char_end: 0,
            });
            self.advance_blank_lines(1);
        }
    }

    fn finish(mut self, doc: &Document) -> Vec<Arc<LayoutPage>> {
        if !self.current_lines.is_empty() || self.pages.is_empty() {
            self.start_new_page(doc, false, None);
        }
        self.pages
    }
}

fn alpha_suffix(n: u32) -> String {
    if n == 0 {
        return String::new();
    }
    let mut num = n;
    let mut out = String::new();
    while num > 0 {
        let rem = ((num - 1) % 26) as u8;
        out.insert(0, (b'A' + rem) as char);
        num = (num - 1) / 26;
    }
    out
}

fn parse_alpha_suffix(s: &str) -> u32 {
    let mut val: u32 = 0;
    for b in s.bytes() {
        let upper = b.to_ascii_uppercase();
        if upper.is_ascii_uppercase() {
            val = val
                .saturating_mul(26)
                .saturating_add((upper - b'A' + 1) as u32);
        }
    }
    val
}

fn space_before_lines(setting: &ElementSetting, para: &Paragraph) -> usize {
    let pt = para
        .space_before_override
        .unwrap_or(setting.space_before_pt);
    let safe_pt = if pt.is_finite() {
        pt.clamp(0.0, 288.0)
    } else {
        0.0
    };
    (safe_pt / 12.0).round() as usize
}

fn revision_mark_for(doc: &Document, rev_id: Option<u32>) -> Option<String> {
    let id = rev_id?;
    if id == 0 {
        return None;
    }
    Some(
        doc.revisions
            .sets
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.mark.clone())
            .unwrap_or_else(|| "*".to_string()),
    )
}

#[derive(Debug, Clone)]
struct CachedWrap {
    element_type: ElementType,
    left_indent_override: Option<f64>,
    right_indent_override: Option<f64>,
    revision_id: Option<u32>,
    extra_suffix: Option<String>,
    runs: Vec<TextRun>,
    lines: Arc<Vec<WrappedLine>>,
}

#[derive(Debug, Clone)]
struct PaginationCheckpoint {
    block_index: usize,
    completed_page_count: usize,
    completed_scene_count: usize,
    current_lines: Vec<PositionedLine>,
    current_line_cursor: f64,
    base_page_number: u32,
    a_page_suffix: u32,
    in_scene: bool,
    scene_continued_count: u32,
    current_page_revision_ids: Vec<u32>,
    auto_scene_counter: usize,
    last_locked_scene_base: Option<String>,
    locked_a_scene_suffix: u32,
    last_speaker_in_scene: Option<String>,
    interrupted_by_action: bool,
}

/// Reusable per-paragraph word-wrap + scene-boundary checkpoint cache that persists across keystrokes.
/// Eliminates both duplicate lookahead wraps and re-paginating untouched pages before the edited scene!
#[derive(Debug, Clone, Default)]
pub struct PaginationWrapCache {
    one_shot: bool,
    layout_fingerprint: u64,
    pagination_fingerprint: u64,
    entries: HashMap<String, CachedWrap>,
    block_fingerprints: Vec<u64>,
    cached_pages: Vec<Arc<LayoutPage>>,
    cached_scenes: Vec<SceneLayoutSummary>,
    checkpoints: Vec<Arc<PaginationCheckpoint>>,
}

impl PaginationWrapCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn new_one_shot() -> Self {
        Self {
            one_shot: true,
            ..Self::default()
        }
    }

    fn clear_checkpoints(&mut self) {
        self.pagination_fingerprint = 0;
        self.block_fingerprints.clear();
        self.cached_pages.clear();
        self.cached_scenes.clear();
        self.checkpoints.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn sync_for_doc(&mut self, doc: &Document) {
        let fp = doc_wrap_fingerprint(doc);
        if self.layout_fingerprint != fp {
            self.entries.clear();
            self.layout_fingerprint = fp;
            self.clear_checkpoints();
        } else if self.entries.len() > doc.blocks.len().saturating_mul(3).max(512) {
            self.entries.clear();
        }
    }
}

fn doc_pagination_fingerprint(doc: &Document, last_locked_scene_idx: Option<usize>) -> u64 {
    let mut h = DefaultHasher::new();
    doc_wrap_fingerprint(doc).hash(&mut h);
    let hf = &doc.header_and_footer;
    hf.header_visible.hash(&mut h);
    hf.header_first_page.hash(&mut h);
    hf.footer_visible.hash(&mut h);
    hf.footer_first_page.hash(&mut h);
    hf.starting_page.hash(&mut h);
    hf.show_page_number.hash(&mut h);
    hf.header_left_text.hash(&mut h);
    hf.header_center_text.hash(&mut h);
    hf.header_right_text.hash(&mut h);
    hf.footer_text.hash(&mut h);
    let mc = &doc.mores_and_continueds;
    mc.dialogue_breaks_bottom.hash(&mut h);
    mc.dialogue_breaks_top.hash(&mut h);
    mc.dialogue_bottom_text.hash(&mut h);
    mc.dialogue_top_text.hash(&mut h);
    mc.automatic_character_continueds.hash(&mut h);
    mc.character_continued_text.hash(&mut h);
    mc.scene_breaks_bottom.hash(&mut h);
    mc.scene_breaks_top.hash(&mut h);
    mc.scene_bottom_text.hash(&mut h);
    mc.scene_top_text.hash(&mut h);
    mc.scene_continued_number.hash(&mut h);
    doc.page_layout.show_scene_numbers.hash(&mut h);
    doc.locked_pages.pages_locked.hash(&mut h);
    doc.locked_pages.scenes_locked.hash(&mut h);
    last_locked_scene_idx.hash(&mut h);
    doc.revisions.active.hash(&mut h);
    doc.revisions.active_set_id.hash(&mut h);
    doc.revisions.show_page_colors.hash(&mut h);
    doc.revisions.show_text_colors.hash(&mut h);
    doc.revisions.sets.len().hash(&mut h);
    for rs in &doc.revisions.sets {
        rs.id.hash(&mut h);
        rs.name.hash(&mut h);
        rs.mark.hash(&mut h);
        rs.color_hex.hash(&mut h);
        rs.page_color_hex.hash(&mut h);
        rs.date.hash(&mut h);
    }
    doc.title_page.title.hash(&mut h);
    doc.title_page.author.hash(&mut h);
    doc.title_page.draft_date.hash(&mut h);
    h.finish()
}

fn hash_paragraph_into(p: &Paragraph, h: &mut DefaultHasher) {
    p.id.hash(h);
    p.element_type.to_fdx_name().hash(h);
    p.starts_new_page.hash(h);
    p.alignment_override.hash(h);
    p.space_before_override.map(f64::to_bits).hash(h);
    p.left_indent_override.map(f64::to_bits).hash(h);
    p.right_indent_override.map(f64::to_bits).hash(h);
    p.revision_id.hash(h);
    p.locked_page_break.hash(h);
    if let Some(sp) = &p.scene_properties {
        true.hash(h);
        sp.number.hash(h);
        sp.omitted.hash(h);
    } else {
        false.hash(h);
    }
    p.runs.len().hash(h);
    for r in &p.runs {
        r.text.hash(h);
        r.style.bold.hash(h);
        r.style.italic.hash(h);
        r.style.underline.hash(h);
        r.style.all_caps.hash(h);
        r.style.strikethrough.hash(h);
        r.revision_id.hash(h);
    }
}

fn block_fingerprint(blk: &ContentBlock) -> u64 {
    let mut h = DefaultHasher::new();
    match blk {
        ContentBlock::Paragraph(p) => {
            0u8.hash(&mut h);
            hash_paragraph_into(p, &mut h);
        }
        ContentBlock::DualDialogue(dd) => {
            1u8.hash(&mut h);
            dd.id.hash(&mut h);
            dd.left.len().hash(&mut h);
            for p in &dd.left {
                hash_paragraph_into(p, &mut h);
            }
            dd.right.len().hash(&mut h);
            for p in &dd.right {
                hash_paragraph_into(p, &mut h);
            }
        }
    }
    h.finish()
}

fn doc_wrap_fingerprint(doc: &Document) -> u64 {
    let mut h = DefaultHasher::new();
    let pl = &doc.page_layout;
    pl.page_width_in.to_bits().hash(&mut h);
    pl.page_height_in.to_bits().hash(&mut h);
    pl.top_margin_in.to_bits().hash(&mut h);
    pl.bottom_margin_in.to_bits().hash(&mut h);
    pl.line_spacing_mode.hash(&mut h);
    pl.font_profile.hash(&mut h);
    pl.custom_char_width_pt.map(f64::to_bits).hash(&mut h);
    pl.max_lines_override.hash(&mut h);
    pl.break_dialogue_and_action_at_sentences.hash(&mut h);
    doc.element_settings.len().hash(&mut h);
    for es in &doc.element_settings {
        es.element_type.to_fdx_name().hash(&mut h);
        es.left_indent_in.to_bits().hash(&mut h);
        es.right_indent_in.to_bits().hash(&mut h);
        es.first_indent_in.to_bits().hash(&mut h);
        es.space_before_pt.to_bits().hash(&mut h);
        es.spacing.to_bits().hash(&mut h);
        es.size_pt.to_bits().hash(&mut h);
        es.style.bold.hash(&mut h);
        es.style.italic.hash(&mut h);
        es.style.underline.hash(&mut h);
        es.style.all_caps.hash(&mut h);
        es.style.strikethrough.hash(&mut h);
        es.alignment.hash(&mut h);
        es.starts_new_page.hash(&mut h);
    }
    h.finish()
}

fn wrap_paragraph_with_doc<'a>(
    doc: &'a Document,
    para: &Paragraph,
    extra_suffix: Option<&str>,
    cache: &mut PaginationWrapCache,
) -> (Cow<'a, ElementSetting>, Arc<Vec<WrappedLine>>) {
    let setting = doc.setting_for_ref(&para.element_type);
    if !cache.one_shot && !para.id.is_empty() {
        if let Some(entry) = cache.entries.get(para.id.as_str()) {
            if entry.element_type == para.element_type
                && entry.left_indent_override == para.left_indent_override
                && entry.right_indent_override == para.right_indent_override
                && entry.revision_id == para.revision_id
                && entry.extra_suffix.as_deref() == extra_suffix
                && entry.runs == para.runs
            {
                return (setting, Arc::clone(&entry.lines));
            }
        }
    }

    let left_in = para.left_indent_override.unwrap_or(setting.left_indent_in);
    let right_in = para
        .right_indent_override
        .unwrap_or(setting.right_indent_in);

    let owned_runs;
    let runs_slice: &[TextRun] = if let Some(suffix) = extra_suffix.filter(|s| !s.is_empty()) {
        let mut r = para.runs.clone();
        let needs_space = r.last().map(|x| !x.text.ends_with(' ')).unwrap_or(false);
        let mut txt = String::with_capacity(suffix.len() + usize::from(needs_space));
        if needs_space {
            txt.push(' ');
        }
        txt.push_str(suffix);
        r.push(TextRun::plain(txt));
        owned_runs = r;
        &owned_runs
    } else {
        &para.runs
    };

    let lines = Arc::new(wrap_runs(
        runs_slice,
        &setting.style,
        left_in,
        right_in,
        setting.first_indent_in,
        &doc.page_layout,
        setting.size_pt,
        para.revision_id,
    ));

    if !cache.one_shot && !para.id.is_empty() {
        cache.entries.insert(
            para.id.clone(),
            CachedWrap {
                element_type: para.element_type.clone(),
                left_indent_override: para.left_indent_override,
                right_indent_override: para.right_indent_override,
                revision_id: para.revision_id,
                extra_suffix: extra_suffix.map(str::to_string),
                runs: para.runs.clone(),
                lines: Arc::clone(&lines),
            },
        );
    }

    (setting, lines)
}

/// Paginate an entire `Document` deterministically using Final Draft 13 screenplay layout rules.
/// Uses one-shot mode (skips persistent wrap cache cloning & checkpoint snapshots).
pub fn paginate(doc: &Document) -> LayoutDocument {
    let mut cache = PaginationWrapCache::new_one_shot();
    paginate_impl(doc, &mut cache, None, true)
}

/// Paginate a `Document` reusing a persistent `PaginationWrapCache` and scene-boundary
/// incremental checkpoints across edits.
/// Guaranteed bit-for-bit identical to `paginate(doc)`.
pub fn paginate_with_cache(doc: &Document, cache: &mut PaginationWrapCache) -> LayoutDocument {
    paginate_impl(doc, cache, None, false)
}

/// Paginate a `Document` when only a single known block (`dirty_block`) was edited and the
/// block count did not change — updates only that block's fingerprint in O(1) instead of
/// SipHashing all ~3,000 blocks on every keystroke!
/// Guaranteed bit-for-bit identical to `paginate(doc)`.
pub fn paginate_with_cache_dirty(
    doc: &Document,
    cache: &mut PaginationWrapCache,
    dirty_block: Option<usize>,
) -> LayoutDocument {
    paginate_impl(doc, cache, dirty_block, false)
}

fn paginate_impl(
    doc: &Document,
    cache: &mut PaginationWrapCache,
    dirty_block_hint: Option<usize>,
    one_shot: bool,
) -> LayoutDocument {
    cache.sync_for_doc(doc);
    let mut pb = PageBuilder::new(doc);
    let max_lines = pb.max_lines;
    let lh_pt = pb.lh_pt;
    let cw_pt = char_width_pt(&doc.page_layout, 12.0);

    let mut scenes: Vec<SceneLayoutSummary> = Vec::new();
    let mut auto_scene_counter: usize = 0;
    let mut last_locked_scene_base: Option<String> = None;
    let mut locked_a_scene_suffix: u32 = 0;
    let mut last_speaker_in_scene: Option<String> = None;
    let mut interrupted_by_action = false;
    let mut i = 0usize;

    let last_locked_scene_idx: Option<usize> = if doc.locked_pages.scenes_locked {
        doc.blocks.iter().rposition(|b| match b {
            ContentBlock::Paragraph(np) if np.element_type == ElementType::SceneHeading => np
                .scene_properties
                .as_ref()
                .and_then(|sp| sp.number.as_ref())
                .is_some_and(|n| !n.trim().is_empty()),
            _ => false,
        })
    } else {
        None
    };

    let pag_fp = if one_shot {
        0
    } else {
        doc_pagination_fingerprint(doc, last_locked_scene_idx)
    };

    // O(1) fingerprint update when caller tells us the single mutated block index!
    let mut used_single_dirty_hint = false;
    let mut hint_changed = true;
    let new_block_fps: Vec<u64> = if one_shot {
        Vec::new()
    } else if let Some(d_idx) = dirty_block_hint {
        if cache.pagination_fingerprint == pag_fp
            && !cache.cached_pages.is_empty()
            && cache.block_fingerprints.len() == doc.blocks.len()
            && d_idx < doc.blocks.len()
        {
            used_single_dirty_hint = true;
            let new_fp = block_fingerprint(&doc.blocks[d_idx]);
            hint_changed = cache.block_fingerprints[d_idx] != new_fp;
            let mut fps = std::mem::take(&mut cache.block_fingerprints);
            fps[d_idx] = new_fp;
            fps
        } else {
            doc.blocks.iter().map(block_fingerprint).collect()
        }
    } else {
        doc.blocks.iter().map(block_fingerprint).collect()
    };

    let mut next_checkpoints: Vec<Arc<PaginationCheckpoint>> = Vec::new();
    let mut last_cp_page: usize = 0;
    let mut tail_checkpoint_map: HashMap<usize, usize> = HashMap::new();
    let mut last_dirty_block: usize = doc.blocks.len();
    let mut spliced_tail = false;

    if !one_shot && cache.pagination_fingerprint == pag_fp && !cache.cached_pages.is_empty() {
        let (first_dirty, known_last_dirty) = if used_single_dirty_hint {
            if !hint_changed {
                (doc.blocks.len(), doc.blocks.len())
            } else {
                let d = dirty_block_hint.unwrap();
                (d, d)
            }
        } else {
            let common_len = new_block_fps.len().min(cache.block_fingerprints.len());
            let mut fd = common_len;
            for k in 0..common_len {
                if new_block_fps[k] != cache.block_fingerprints[k] {
                    fd = k;
                    break;
                }
            }
            (fd, doc.blocks.len())
        };

        // Exact O(1) fast path when the document is completely unchanged since the last layout
        if first_dirty == new_block_fps.len()
            && (used_single_dirty_hint || new_block_fps.len() == cache.block_fingerprints.len())
        {
            if used_single_dirty_hint {
                cache.block_fingerprints = new_block_fps;
            }
            let pages = cache.cached_pages.clone();
            let scenes = cache.cached_scenes.clone();
            let total_pages = pages.len();
            let estimated_minutes = if total_pages == 0 {
                0.0
            } else {
                let last_fill = pages
                    .last()
                    .map(|p| {
                        p.lines.iter().map(|l| l.line_slot + 1).max().unwrap_or(0) as f64
                            / max_lines.max(1) as f64
                    })
                    .unwrap_or(1.0);
                ((total_pages - 1) as f64 + last_fill).max(0.1)
            };
            return LayoutDocument {
                page_width_pt: doc.page_layout.page_width_in * PT_PER_INCH,
                page_height_pt: doc.page_layout.page_height_in * PT_PER_INCH,
                top_margin_pt: doc.page_layout.top_margin_in * PT_PER_INCH,
                bottom_margin_pt: doc.page_layout.bottom_margin_in * PT_PER_INCH,
                header_margin_pt: doc.page_layout.header_margin_in * PT_PER_INCH,
                footer_margin_pt: doc.page_layout.footer_margin_in * PT_PER_INCH,
                line_height_pt: lh_pt,
                char_width_pt: cw_pt,
                max_lines_per_page: max_lines,
                pages,
                scenes,
                total_pages,
                estimated_minutes,
            };
        }

        if !cache.checkpoints.is_empty() {
            // Prepare suffix/tail convergence targets when block count is unchanged
            if used_single_dirty_hint || new_block_fps.len() == cache.block_fingerprints.len() {
                let ld = if used_single_dirty_hint {
                    known_last_dirty
                } else {
                    let mut d = first_dirty;
                    for k in (first_dirty..new_block_fps.len()).rev() {
                        if new_block_fps[k] != cache.block_fingerprints[k] {
                            d = k;
                            break;
                        }
                    }
                    d
                };
                last_dirty_block = ld;
                for (cidx, cp) in cache.checkpoints.iter().enumerate() {
                    if cp.block_index > last_dirty_block {
                        tail_checkpoint_map.insert(cp.block_index, cidx);
                    }
                }
            }

            // Resume from the latest checkpoint strictly BEFORE `first_dirty`
            if let Some(cp_idx) = cache
                .checkpoints
                .iter()
                .rposition(|cp| cp.block_index < first_dirty)
            {
                let cp = &cache.checkpoints[cp_idx];
                if cp.completed_page_count <= cache.cached_pages.len()
                    && cp.completed_scene_count <= cache.cached_scenes.len()
                {
                    pb.pages = cache.cached_pages[..cp.completed_page_count].to_vec();
                    pb.current_lines = cp.current_lines.clone();
                    pb.current_line_cursor = cp.current_line_cursor;
                    pb.base_page_number = cp.base_page_number;
                    pb.a_page_suffix = cp.a_page_suffix;
                    pb.in_scene = cp.in_scene;
                    pb.scene_continued_count = cp.scene_continued_count;
                    pb.current_page_revision_ids = cp.current_page_revision_ids.clone();

                    scenes = cache.cached_scenes[..cp.completed_scene_count].to_vec();
                    if let Some(last) = scenes.last_mut() {
                        last.total_lines = 1;
                        last.length_eighths = "1/8".into();
                    }
                    auto_scene_counter = cp.auto_scene_counter;
                    last_locked_scene_base = cp.last_locked_scene_base.clone();
                    locked_a_scene_suffix = cp.locked_a_scene_suffix;
                    last_speaker_in_scene = cp.last_speaker_in_scene.clone();
                    interrupted_by_action = cp.interrupted_by_action;
                    i = cp.block_index;

                    next_checkpoints = cache.checkpoints[..=cp_idx].to_vec();
                    last_cp_page = cp.completed_page_count;
                }
            }
        }
    }

    while i < doc.blocks.len() {
        // Suffix/tail convergence: if we are strictly past the last dirty block and our exact
        // paginator state matches a previously recorded scene-boundary checkpoint, splice all
        // remaining cached Arc<LayoutPage>s and scenes in O(P_tail) pointer clones!
        if i > last_dirty_block && !tail_checkpoint_map.is_empty() {
            if let Some(&tail_cp_idx) = tail_checkpoint_map.get(&i) {
                let tail_cp = &cache.checkpoints[tail_cp_idx];
                if tail_cp.completed_page_count <= cache.cached_pages.len()
                    && tail_cp.completed_scene_count < cache.cached_scenes.len()
                    && pb.pages.len() == tail_cp.completed_page_count
                    && scenes.len() == tail_cp.completed_scene_count
                    && pb.current_line_cursor.to_bits() == tail_cp.current_line_cursor.to_bits()
                    && pb.base_page_number == tail_cp.base_page_number
                    && pb.a_page_suffix == tail_cp.a_page_suffix
                    && pb.in_scene == tail_cp.in_scene
                    && pb.scene_continued_count == tail_cp.scene_continued_count
                    && pb.current_page_revision_ids == tail_cp.current_page_revision_ids
                    && pb.current_lines == tail_cp.current_lines
                    && auto_scene_counter == tail_cp.auto_scene_counter
                    && last_locked_scene_base == tail_cp.last_locked_scene_base
                    && locked_a_scene_suffix == tail_cp.locked_a_scene_suffix
                    && last_speaker_in_scene == tail_cp.last_speaker_in_scene
                    && interrupted_by_action == tail_cp.interrupted_by_action
                {
                    let next_scene_start =
                        cache.cached_scenes[tail_cp.completed_scene_count].start_line;
                    if let Some(prev) = scenes.last_mut() {
                        let span = next_scene_start.saturating_sub(prev.start_line).max(1);
                        prev.total_lines = span;
                        prev.length_eighths = format_eighths(span, max_lines);
                    }
                    pb.pages.extend(
                        cache.cached_pages[tail_cp.completed_page_count..]
                            .iter()
                            .cloned(),
                    );
                    scenes.extend_from_slice(&cache.cached_scenes[tail_cp.completed_scene_count..]);
                    let last_recorded = next_checkpoints.last().map(|c| c.block_index);
                    for cp in &cache.checkpoints[tail_cp_idx..] {
                        if next_checkpoints.len() >= 256 {
                            break;
                        }
                        if last_recorded.is_none_or(|b| cp.block_index > b) {
                            next_checkpoints.push(cp.clone());
                        }
                    }
                    spliced_tail = true;
                    break;
                }
            }
        }

        // Record a lightweight scene-boundary checkpoint every >= 1 completed page (capped at 256).
        if !one_shot
            && i > 0
            && next_checkpoints.len() < 256
            && pb.pages.len() > last_cp_page
            && matches!(
                &doc.blocks[i],
                ContentBlock::Paragraph(p) if p.element_type == ElementType::SceneHeading
            )
            && next_checkpoints.last().is_none_or(|c| c.block_index < i)
        {
            last_cp_page = pb.pages.len();
            next_checkpoints.push(Arc::new(PaginationCheckpoint {
                block_index: i,
                completed_page_count: pb.pages.len(),
                completed_scene_count: scenes.len(),
                current_lines: pb.current_lines.clone(),
                current_line_cursor: pb.current_line_cursor,
                base_page_number: pb.base_page_number,
                a_page_suffix: pb.a_page_suffix,
                in_scene: pb.in_scene,
                scene_continued_count: pb.scene_continued_count,
                current_page_revision_ids: pb.current_page_revision_ids.clone(),
                auto_scene_counter,
                last_locked_scene_base: last_locked_scene_base.clone(),
                locked_a_scene_suffix,
                last_speaker_in_scene: last_speaker_in_scene.clone(),
                interrupted_by_action,
            }));
        }

        match &doc.blocks[i] {
            ContentBlock::DualDialogue(dd) => {
                // Dual dialogue resets single-speaker continuation tracking
                last_speaker_in_scene = None;
                interrupted_by_action = false;
                layout_dual_dialogue(doc, &mut pb, i, dd);
                i += 1;
            }
            ContentBlock::Paragraph(para) => {
                // Honor locked page break anchor if Pages are locked; still honor explicit
                // `starts_new_page` (e.g. TV Drama `New Act`) when no locked break overrides it.
                if doc.locked_pages.pages_locked {
                    if let Some(target_lbl) = &para.locked_page_break {
                        if !pb.is_top_of_page() {
                            pb.start_new_page(doc, true, Some(target_lbl));
                        } else if pb.pages.is_empty() {
                            // First page anchor (numeric or alpha suffix like "1A")
                            let trimmed = target_lbl.trim();
                            let num_end = trimmed
                                .find(|c: char| !c.is_ascii_digit())
                                .unwrap_or(trimmed.len());
                            if let Ok(num) = trimmed[..num_end].parse::<u32>() {
                                pb.base_page_number = num;
                                let alpha = &trimmed[num_end..];
                                pb.a_page_suffix = parse_alpha_suffix(alpha);
                            }
                        }
                    } else if (para.starts_new_page
                        || doc.setting_for_ref(&para.element_type).starts_new_page)
                        && !pb.is_top_of_page()
                    {
                        pb.start_new_page(doc, false, None);
                    }
                } else if (para.starts_new_page
                    || doc.setting_for_ref(&para.element_type).starts_new_page)
                    && !pb.is_top_of_page()
                {
                    pb.start_new_page(doc, false, None);
                }

                match para.element_type {
                    ElementType::SceneHeading => {
                        pb.in_scene = true;
                        pb.scene_continued_count = 0;
                        last_speaker_in_scene = None;
                        interrupted_by_action = false;

                        let (setting, lines) = wrap_paragraph_with_doc(doc, para, None, cache);
                        let sb = if pb.is_top_of_page() {
                            0
                        } else {
                            space_before_lines(&setting, para)
                        };

                        // Anti-orphan Scene Heading rule:
                        // Verify that the immediately following block (Action or Character+Dialogue) can ACTUALLY
                        // start on this page (either fit completely, or legally split respecting sentence/widow rules),
                        // so a Scene Heading is NEVER left orphaned at the bottom of a page!
                        let sh_slots = slots_for_lines(lines.len(), normalized_spacing(&setting));
                        let mut needed_with_follower = match doc.blocks.get(i + 1) {
                            None => sb + sh_slots,
                            Some(ContentBlock::Paragraph(np))
                                if np.element_type == ElementType::SceneHeading =>
                            {
                                sb + sh_slots
                            }
                            Some(ContentBlock::Paragraph(np))
                                if np.element_type == ElementType::Character =>
                            {
                                let (sc, lc) = wrap_paragraph_with_doc(doc, np, None, cache);
                                let header_lines = sb
                                    + sh_slots
                                    + space_before_lines(&sc, np)
                                    + slots_for_lines(lc.len(), normalized_spacing(&sc));
                                let mut k = i + 2;
                                let mut paren_lines = 0usize;
                                let mut paren_slots = 0usize;
                                let mut first_dial = None;
                                let mut dial_lines = 0usize;
                                let mut dial_slots = 0usize;
                                while let Some(ContentBlock::Paragraph(dp)) = doc.blocks.get(k) {
                                    if matches!(
                                        dp.element_type,
                                        ElementType::Parenthetical | ElementType::Dialogue
                                    ) {
                                        let (ds, dl) =
                                            wrap_paragraph_with_doc(doc, dp, None, cache);
                                        let ds_slots =
                                            slots_for_lines(dl.len(), normalized_spacing(&ds));
                                        if dp.element_type == ElementType::Parenthetical {
                                            paren_lines += dl.len();
                                            paren_slots += ds_slots;
                                        } else {
                                            dial_lines += dl.len();
                                            dial_slots += ds_slots;
                                            if first_dial.is_none() {
                                                first_dial = Some((dp, ds, dl));
                                            }
                                        }
                                        k += 1;
                                    } else {
                                        break;
                                    }
                                }
                                let full_need = header_lines + paren_slots + dial_slots;
                                if full_need <= pb.remaining_lines() || dial_lines < 4 {
                                    full_need
                                } else {
                                    // Can the first dialogue legally split within the remaining space?
                                    let d_spacing = first_dial
                                        .as_ref()
                                        .map(|(_, ds, _)| normalized_spacing(ds))
                                        .unwrap_or(1.0);
                                    let avail_d_slots = pb
                                        .remaining_lines()
                                        .saturating_sub(header_lines + paren_slots);
                                    let avail_d = max_lines_in_slots(avail_d_slots, d_spacing);
                                    let min_b = 2usize.saturating_sub(paren_lines).max(1);
                                    let can_split =
                                        if doc.page_layout.break_dialogue_and_action_at_sentences {
                                            first_dial
                                                .map(|(dp, ds, dl)| {
                                                    let l_in = dp
                                                        .left_indent_override
                                                        .unwrap_or(ds.left_indent_in);
                                                    let r_in = dp
                                                        .right_indent_override
                                                        .unwrap_or(ds.right_indent_in);
                                                    split_runs_at_sentence_with_wrapped(
                                                        &dp.runs,
                                                        Some(dl.as_slice()),
                                                        &ds.style,
                                                        l_in,
                                                        r_in,
                                                        ds.first_indent_in,
                                                        &doc.page_layout,
                                                        ds.size_pt,
                                                        dp.revision_id,
                                                        avail_d,
                                                        min_b,
                                                        2,
                                                        true,
                                                    )
                                                    .is_some()
                                                })
                                                .unwrap_or(false)
                                        } else {
                                            avail_d >= 2
                                        };
                                    if can_split {
                                        header_lines
                                            + paren_slots
                                            + slots_for_lines(min_b, d_spacing)
                                    } else {
                                        full_need
                                    }
                                }
                            }
                            Some(ContentBlock::Paragraph(np)) => {
                                let (s1, l1) = wrap_paragraph_with_doc(doc, np, None, cache);
                                let sb1 = space_before_lines(&s1, np);
                                let sp1 = normalized_spacing(&s1);
                                let l1_slots = slots_for_lines(l1.len(), sp1);
                                let full_need = sb + sh_slots + sb1 + l1_slots;
                                // Action of <= 3 lines cannot split (requires 2 before + 2 after)!
                                if full_need <= pb.remaining_lines() || l1.len() <= 3 {
                                    full_need
                                } else {
                                    let avail_a_slots =
                                        pb.remaining_lines().saturating_sub(sb + sh_slots + sb1);
                                    let avail_a = max_lines_in_slots(avail_a_slots, sp1);
                                    let can_split = if doc
                                        .page_layout
                                        .break_dialogue_and_action_at_sentences
                                    {
                                        let l_in =
                                            np.left_indent_override.unwrap_or(s1.left_indent_in);
                                        let r_in =
                                            np.right_indent_override.unwrap_or(s1.right_indent_in);
                                        split_runs_at_sentence_with_wrapped(
                                            &np.runs,
                                            Some(l1.as_slice()),
                                            &s1.style,
                                            l_in,
                                            r_in,
                                            s1.first_indent_in,
                                            &doc.page_layout,
                                            s1.size_pt,
                                            np.revision_id,
                                            avail_a,
                                            2,
                                            2,
                                            false,
                                        )
                                        .is_some()
                                    } else {
                                        avail_a >= 2
                                    };
                                    if can_split {
                                        sb + sh_slots + sb1 + slots_for_lines(2, sp1)
                                    } else {
                                        full_need
                                    }
                                }
                            }
                            _ => sb + sh_slots + 3,
                        };
                        if let Some(ContentBlock::Paragraph(next1)) = doc.blocks.get(i + 1) {
                            if !matches!(
                                next1.element_type,
                                ElementType::SceneHeading | ElementType::Character
                            ) {
                                let (s1, l1) = wrap_paragraph_with_doc(doc, next1, None, cache);
                                let sb1 = space_before_lines(&s1, next1);
                                if let Some(ContentBlock::Paragraph(next2)) = doc.blocks.get(i + 2)
                                {
                                    if next2.element_type == ElementType::Transition
                                        && l1.len() <= 3
                                    {
                                        let (s2, l2) =
                                            wrap_paragraph_with_doc(doc, next2, None, cache);
                                        let sb2 = space_before_lines(&s2, next2);
                                        let combined = sb
                                            + sh_slots
                                            + sb1
                                            + slots_for_lines(l1.len(), normalized_spacing(&s1))
                                            + sb2
                                            + slots_for_lines(l2.len(), normalized_spacing(&s2));
                                        needed_with_follower = needed_with_follower.max(combined);
                                    }
                                }
                            }
                        }
                        if !pb.is_top_of_page() && needed_with_follower > pb.remaining_lines() {
                            pb.start_new_page(doc, false, None);
                        } else {
                            pb.advance_blank_lines(sb);
                        }

                        let explicit_num = para
                            .scene_properties
                            .as_ref()
                            .and_then(|sp| sp.number.clone())
                            .filter(|n| !n.trim().is_empty());
                        let scene_num_label = if let Some(exp) = &explicit_num {
                            last_locked_scene_base = Some(exp.clone());
                            locked_a_scene_suffix = 0;
                            let trimmed = exp.trim();
                            let num_end = trimmed
                                .find(|c: char| !c.is_ascii_digit())
                                .unwrap_or(trimmed.len());
                            if let Ok(parsed) = trimmed[..num_end].parse::<usize>() {
                                auto_scene_counter = auto_scene_counter.max(parsed);
                            }
                            exp.clone()
                        } else if doc.locked_pages.scenes_locked {
                            // O(1) check using precomputed `last_locked_scene_idx`
                            let has_locked_ahead = last_locked_scene_idx.is_some_and(|l| l > i);
                            if has_locked_ahead {
                                locked_a_scene_suffix += 1;
                                let suffix = alpha_suffix(locked_a_scene_suffix);
                                match &last_locked_scene_base {
                                    Some(base) => format!("{}{}", base, suffix),
                                    None => format!("{}1", suffix),
                                }
                            } else {
                                auto_scene_counter += 1;
                                locked_a_scene_suffix = 0;
                                let lbl = auto_scene_counter.to_string();
                                last_locked_scene_base = Some(lbl.clone());
                                lbl
                            }
                        } else {
                            auto_scene_counter += 1;
                            auto_scene_counter.to_string()
                        };
                        let display_scene_num =
                            if doc.page_layout.show_scene_numbers || explicit_num.is_some() {
                                Some(scene_num_label.clone())
                            } else {
                                None
                            };

                        // Close previous scene line count
                        let global_line_pos = pb.pages.len() * max_lines + pb.cursor_slot();
                        if let Some(prev) = scenes.last_mut() {
                            let span = global_line_pos.saturating_sub(prev.start_line).max(1);
                            prev.total_lines = span;
                            prev.length_eighths = format_eighths(span, max_lines);
                        }

                        scenes.push(SceneLayoutSummary {
                            index: scenes.len() + 1,
                            number: scene_num_label,
                            heading: para.plain_text().to_uppercase(),
                            paragraph_id: para.id.clone(),
                            block_index: i,
                            start_page: pb.current_label(),
                            start_line: global_line_pos,
                            total_lines: 1,
                            length_eighths: "1/8".into(),
                            omitted: para
                                .scene_properties
                                .as_ref()
                                .map(|s| s.omitted)
                                .unwrap_or(false),
                        });

                        let align = para.alignment_override.unwrap_or(setting.alignment);
                        let sh_spacing = normalized_spacing(&setting);
                        let sh_len = lines.len();
                        for (li, wl) in lines.iter().enumerate() {
                            let rev_mark = revision_mark_for(doc, wl.revision_id);
                            let advance = if li + 1 < sh_len { sh_spacing } else { 1.0 };
                            pb.push_line_with_advance(
                                PositionedLine {
                                    paragraph_id: para.id.clone(),
                                    block_index: i,
                                    element_type: para.element_type.clone(),
                                    kind: LineKind::Content,
                                    text: wl.text.clone(),
                                    spans: wl.spans.clone(),
                                    line_slot: 0,
                                    x_pt: wl.left_in * PT_PER_INCH,
                                    y_pt: 0.0,
                                    width_pt: (wl.right_in - wl.left_in) * PT_PER_INCH,
                                    alignment: align,
                                    scene_number: if li == 0 {
                                        display_scene_num.clone()
                                    } else {
                                        None
                                    },
                                    revision_mark: rev_mark,
                                    revision_id: wl.revision_id,
                                    char_start: wl.char_start,
                                    char_end: wl.char_end,
                                },
                                advance,
                            );
                        }
                        i += 1;
                    }

                    ElementType::Character => {
                        // Collect the full dialogue group: Character + optional Parentheticals + Dialogue paragraphs
                        let group_start = i;
                        let mut group_end = i + 1;
                        while group_end < doc.blocks.len() {
                            match &doc.blocks[group_end] {
                                ContentBlock::Paragraph(next_p)
                                    if matches!(
                                        next_p.element_type,
                                        ElementType::Parenthetical | ElementType::Dialogue
                                    ) && !next_p.starts_new_page
                                        && !(doc.locked_pages.pages_locked
                                            && next_p.locked_page_break.is_some()) =>
                                {
                                    group_end += 1;
                                }
                                _ => break,
                            }
                        }

                        // Automatic Character Continueds check (respects custom/localized continuation markers)
                        let base_name = base_character_name(&para.plain_text());
                        let cue_upper = para.plain_text().to_uppercase();
                        let custom_contd = doc
                            .mores_and_continueds
                            .character_continued_text
                            .trim()
                            .to_uppercase();
                        let already_has_contd = cue_upper.contains("CONT'D")
                            || (!custom_contd.is_empty() && cue_upper.contains(&custom_contd));
                        let auto_contd = doc.mores_and_continueds.automatic_character_continueds
                            && interrupted_by_action
                            && !already_has_contd
                            && last_speaker_in_scene.as_deref() == Some(base_name.as_str())
                            && !base_name.is_empty();

                        layout_dialogue_group(
                            doc,
                            &mut pb,
                            group_start,
                            group_end,
                            auto_contd,
                            &base_name,
                            cache,
                        );

                        if !base_name.is_empty() {
                            last_speaker_in_scene = Some(base_name);
                        }
                        interrupted_by_action = false;
                        i = group_end;
                    }

                    _ => {
                        if matches!(
                            para.element_type,
                            ElementType::Action | ElementType::Shot | ElementType::General
                        ) {
                            interrupted_by_action = true;
                        }
                        layout_standard_paragraph(doc, &mut pb, i, para, cache);
                        i += 1;
                    }
                }
            }
        }
    }

    let pages = if spliced_tail {
        pb.pages
    } else {
        // Finalize last scene's length in 1/8ths
        let final_global_line = pb.pages.len() * max_lines + pb.cursor_slot();
        if let Some(last_scene) = scenes.last_mut() {
            let span = final_global_line
                .saturating_sub(last_scene.start_line)
                .max(1);
            last_scene.total_lines = span;
            last_scene.length_eighths = format_eighths(span, max_lines);
        }
        pb.finish(doc)
    };
    let total_pages = pages.len();

    if !one_shot {
        cache.pagination_fingerprint = pag_fp;
        cache.block_fingerprints = new_block_fps;
        cache.cached_pages = pages.clone();
        cache.cached_scenes = scenes.clone();
        cache.checkpoints = next_checkpoints;
    }

    // Estimate screen time: ~1 minute per page (refine using final page fill ratio)
    let estimated_minutes = if total_pages == 0 {
        0.0
    } else {
        let last_fill = pages
            .last()
            .map(|p| {
                p.lines.iter().map(|l| l.line_slot + 1).max().unwrap_or(0) as f64
                    / max_lines.max(1) as f64
            })
            .unwrap_or(1.0);
        ((total_pages - 1) as f64 + last_fill).max(0.1)
    };

    LayoutDocument {
        page_width_pt: doc.page_layout.page_width_in * PT_PER_INCH,
        page_height_pt: doc.page_layout.page_height_in * PT_PER_INCH,
        top_margin_pt: doc.page_layout.top_margin_in * PT_PER_INCH,
        bottom_margin_pt: doc.page_layout.bottom_margin_in * PT_PER_INCH,
        header_margin_pt: doc.page_layout.header_margin_in * PT_PER_INCH,
        footer_margin_pt: doc.page_layout.footer_margin_in * PT_PER_INCH,
        line_height_pt: lh_pt,
        char_width_pt: cw_pt,
        max_lines_per_page: max_lines,
        pages,
        scenes,
        total_pages,
        estimated_minutes,
    }
}

fn layout_standard_paragraph(
    doc: &Document,
    pb: &mut PageBuilder,
    block_index: usize,
    para: &Paragraph,
    cache: &mut PaginationWrapCache,
) {
    let (setting, lines) = wrap_paragraph_with_doc(doc, para, None, cache);
    let spacing = normalized_spacing(&setting);
    let align = para.alignment_override.unwrap_or(setting.alignment);
    let sb = if pb.is_top_of_page() && !setting.starts_new_page {
        0
    } else {
        space_before_lines(&setting, para)
    };
    let lines_slots = slots_for_lines(lines.len(), spacing);

    // Anti-orphan Transition rule: if the immediately following block is a Transition,
    // make sure it won't be stranded alone at the top of the next page.
    let trailing_transition_lines = if !matches!(para.element_type, ElementType::Transition) {
        if let Some(ContentBlock::Paragraph(next_p)) = doc.blocks.get(block_index + 1) {
            if next_p.element_type == ElementType::Transition && !next_p.starts_new_page {
                let (ts, tl) = wrap_paragraph_with_doc(doc, next_p, None, cache);
                space_before_lines(&ts, next_p) + slots_for_lines(tl.len(), normalized_spacing(&ts))
            } else {
                0
            }
        } else {
            0
        }
    } else {
        0
    };

    // Fits completely on current page (including any glued trailing Transition)?
    if sb + lines_slots + trailing_transition_lines <= pb.remaining_lines() {
        if setting.starts_new_page {
            pb.advance_blank_lines_including_top(sb);
        } else {
            pb.advance_blank_lines(sb);
        }
        push_wrapped_lines(
            doc,
            pb,
            para,
            block_index,
            align,
            &lines,
            LineKind::Content,
            spacing,
        );
        return;
    }

    // If this short paragraph fits alone, but its glued trailing Transition would spill to next page,
    // push this paragraph (or its last 2 lines) to the next page so the Transition is never orphaned!
    if trailing_transition_lines > 0
        && sb + lines_slots <= pb.remaining_lines()
        && pb.has_body_content()
    {
        if lines.len() <= 3 {
            pb.start_new_page(doc, true, None);
            push_wrapped_lines(
                doc,
                pb,
                para,
                block_index,
                align,
                &lines,
                LineKind::Content,
                spacing,
            );
            return;
        } else {
            // Keep at least 2 lines with the Transition on the next page
            let split_n = lines.len() - 2;
            pb.advance_blank_lines(sb);
            push_wrapped_lines(
                doc,
                pb,
                para,
                block_index,
                align,
                &lines[..split_n],
                LineKind::Content,
                spacing,
            );
            pb.start_new_page(doc, true, None);
            push_wrapped_lines(
                doc,
                pb,
                para,
                block_index,
                align,
                &lines[split_n..],
                LineKind::Content,
                spacing,
            );
            return;
        }
    }

    // Doesn't fit completely. Check if we can split cleanly respecting Final Draft's sentence-break & orphan/widow rules.
    let avail_slots = pb.remaining_lines().saturating_sub(sb);
    let avail_after_sb = max_lines_in_slots(avail_slots, spacing);
    let left_in = para.left_indent_override.unwrap_or(setting.left_indent_in);
    let right_in = para
        .right_indent_override
        .unwrap_or(setting.right_indent_in);

    if pb.has_body_content() && lines_slots <= pb.max_lines {
        // When `BreakDialogueAndActionAtSentences` is active, Final Draft 13 ONLY splits Action at a
        // true sentence boundary (min 2 lines before); if no sentence boundary fits, it moves the whole
        // paragraph cleanly to the next page instead of splitting mid-sentence!
        if doc.page_layout.break_dialogue_and_action_at_sentences {
            if avail_after_sb >= 2 {
                if let Some((left_wl, _right_runs, right_wl)) = split_runs_at_sentence_with_wrapped(
                    &para.runs,
                    Some(lines.as_slice()),
                    &setting.style,
                    left_in,
                    right_in,
                    setting.first_indent_in,
                    &doc.page_layout,
                    setting.size_pt,
                    para.revision_id,
                    avail_after_sb,
                    2,
                    2,
                    false,
                ) {
                    pb.advance_blank_lines(sb);
                    push_wrapped_lines(
                        doc,
                        pb,
                        para,
                        block_index,
                        align,
                        &left_wl,
                        LineKind::Content,
                        spacing,
                    );
                    pb.start_new_page(doc, true, None);
                    push_wrapped_lines(
                        doc,
                        pb,
                        para,
                        block_index,
                        align,
                        &right_wl,
                        LineKind::Content,
                        spacing,
                    );
                    return;
                }
            }
            // No valid sentence boundary fit -> move whole paragraph to next page!
            pb.start_new_page(doc, true, None);
        } else if let Some(split_n) = choose_split_point(&lines, avail_after_sb, 2, 2, false) {
            pb.advance_blank_lines(sb);
            push_wrapped_lines(
                doc,
                pb,
                para,
                block_index,
                align,
                &lines[..split_n],
                LineKind::Content,
                spacing,
            );
            pb.start_new_page(doc, true, None);
            push_wrapped_lines(
                doc,
                pb,
                para,
                block_index,
                align,
                &lines[split_n..],
                LineKind::Content,
                spacing,
            );
            return;
        } else {
            // Move entire paragraph to next page (prevents orphan/widow)
            pb.start_new_page(doc, true, None);
        }
    } else if pb.has_body_content() {
        // Very long paragraph (> 1 full page): never overflow bottom margin or drop SpaceBefore
        if avail_after_sb < 2 {
            pb.start_new_page(doc, true, None);
        } else {
            pb.advance_blank_lines(sb);
        }
    }

    // Emit across as many pages as needed (handles very long paragraphs > 1 page too)
    let mut offset = 0;
    while offset < lines.len() {
        let rem_slots = pb.remaining_lines();
        let rem_lines = max_lines_in_slots(rem_slots, spacing);
        if slots_for_lines(lines.len() - offset, spacing) <= rem_slots {
            push_wrapped_lines(
                doc,
                pb,
                para,
                block_index,
                align,
                &lines[offset..],
                LineKind::Content,
                spacing,
            );
            break;
        }
        let chunk = choose_split_point(
            &lines[offset..],
            rem_lines,
            2,
            2,
            doc.page_layout.break_dialogue_and_action_at_sentences,
        )
        .unwrap_or_else(|| rem_lines.max(1).min(lines.len() - offset));

        push_wrapped_lines(
            doc,
            pb,
            para,
            block_index,
            align,
            &lines[offset..offset + chunk],
            LineKind::Content,
            spacing,
        );
        offset += chunk;
        if offset < lines.len() {
            pb.start_new_page(doc, true, None);
        }
    }
}

fn slice_runs_from_utf16(runs: &[TextRun], start_utf16: usize) -> Vec<TextRun> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    for run in runs {
        let run_u16 = run.text.encode_utf16().count();
        let run_end = cursor + run_u16;
        if run_end <= start_utf16 {
            cursor = run_end;
            continue;
        }
        if cursor >= start_utf16 {
            out.push(run.clone());
        } else {
            let skip = start_utf16 - cursor;
            let mut u16_acc = 0usize;
            let mut byte_idx = run.text.len();
            for (b, ch) in run.text.char_indices() {
                if u16_acc >= skip {
                    byte_idx = b;
                    break;
                }
                u16_acc += ch.len_utf16();
            }
            if byte_idx < run.text.len() {
                let mut cloned = run.clone();
                cloned.text = run.text[byte_idx..].to_string();
                out.push(cloned);
            }
        }
        cursor = run_end;
    }
    if out.is_empty() {
        out.push(TextRun::plain(String::new()));
    }
    out
}

fn layout_dialogue_group(
    doc: &Document,
    pb: &mut PageBuilder,
    group_start: usize,
    group_end: usize,
    auto_contd: bool,
    base_name: &str,
    cache: &mut PaginationWrapCache,
) {
    // Wrap all paragraphs in this dialogue group
    struct GroupItem<'a> {
        block_index: usize,
        para: &'a Paragraph,
        setting: Cow<'a, ElementSetting>,
        lines: Arc<Vec<WrappedLine>>,
    }

    let mut items: Vec<GroupItem<'_>> = Vec::new();
    for idx in group_start..group_end {
        if let ContentBlock::Paragraph(p) = &doc.blocks[idx] {
            let suffix = if idx == group_start && auto_contd {
                Some(doc.mores_and_continueds.character_continued_text.as_str())
            } else {
                None
            };
            let (setting, lines) = wrap_paragraph_with_doc(doc, p, suffix, cache);
            items.push(GroupItem {
                block_index: idx,
                para: p,
                setting,
                lines,
            });
        }
    }

    if items.is_empty() {
        return;
    }

    let char_setting = &items[0].setting;
    let char_para = items[0].para;
    let sb = if pb.is_top_of_page() {
        0
    } else {
        space_before_lines(char_setting, char_para)
    };
    let total_group_slots: usize = items
        .iter()
        .map(|it| slots_for_lines(it.lines.len(), normalized_spacing(&it.setting)))
        .sum();
    let total_group_lines: usize = items.iter().map(|it| it.lines.len()).sum();

    // Check if this dialogue group is immediately followed by a Transition (anti-orphan Transition rule!)
    let trailing_transition_lines =
        if let Some(ContentBlock::Paragraph(next_p)) = doc.blocks.get(group_end) {
            if next_p.element_type == ElementType::Transition && !next_p.starts_new_page {
                let (ts, tl) = wrap_paragraph_with_doc(doc, next_p, None, cache);
                space_before_lines(&ts, next_p) + slots_for_lines(tl.len(), normalized_spacing(&ts))
            } else {
                0
            }
        } else {
            0
        };

    // Case 1: Entire dialogue group (including any glued trailing Transition) fits cleanly on the current page
    if sb + total_group_slots + trailing_transition_lines <= pb.remaining_lines() {
        pb.advance_blank_lines(sb);
        for it in items {
            let align = it.para.alignment_override.unwrap_or(it.setting.alignment);
            let spacing = normalized_spacing(&it.setting);
            push_wrapped_lines(
                doc,
                pb,
                it.para,
                it.block_index,
                align,
                &it.lines,
                LineKind::Content,
                spacing,
            );
        }
        return;
    }

    // Only subtract `trailing_transition_lines` when the dialogue itself fits on this page
    // and only the trailing Transition overflows (otherwise the Transition lands on a later page!).
    let only_transition_overflows =
        trailing_transition_lines > 0 && sb + total_group_slots <= pb.remaining_lines();
    let effective_remaining = if only_transition_overflows {
        pb.remaining_lines()
            .saturating_sub(trailing_transition_lines)
    } else {
        pb.remaining_lines()
    };

    // Check minimum lines required to start this dialogue block on the current page:
    // Empirically verified on Final Draft 13 across 443 pages (US Letter & A4):
    // - `(MORE)` prints below the last body line (0 reserved body lines).
    // - A split dialogue block MUST keep at least 2 lines BELOW the `Character` cue before `(MORE)`:
    //   * With a leading Parenthetical (1+ lines), 1 line of Dialogue suffices (`1 Paren + 1 Dial = 2`).
    //   * Without a leading Parenthetical, at least 2 lines of Dialogue are required (`min_before = 2`).
    // - A dialogue group with fewer than 4 dialogue lines NEVER splits (moves whole to next page).
    let char_lines_len = items[0].lines.len();
    let leading_header_lines: usize = items
        .iter()
        .take_while(|it| !matches!(it.para.element_type, ElementType::Dialogue))
        .map(|it| it.lines.len())
        .sum();
    let leading_header_slots: usize = items
        .iter()
        .take_while(|it| !matches!(it.para.element_type, ElementType::Dialogue))
        .map(|it| slots_for_lines(it.lines.len(), normalized_spacing(&it.setting)))
        .sum();
    let first_dial_spacing = items
        .iter()
        .find(|it| matches!(it.para.element_type, ElementType::Dialogue))
        .map(|it| normalized_spacing(&it.setting))
        .unwrap_or(1.0);
    let leading_paren_lines = leading_header_lines.saturating_sub(char_lines_len);
    let min_before_first_dial = 2usize.saturating_sub(leading_paren_lines).max(1);
    let more_reserve: usize = 0;
    let min_to_start = sb
        + leading_header_slots
        + slots_for_lines(min_before_first_dial, first_dial_spacing)
        + more_reserve;

    let dialogue_lines_total = total_group_lines.saturating_sub(leading_header_lines);
    let mut can_split_on_current =
        !pb.is_top_of_page() && effective_remaining >= min_to_start && dialogue_lines_total >= 4;

    // When `BreakDialogueAndActionAtSentences` is active, Final Draft 13 refuses to start a
    // single-page dialogue block at the bottom of a page unless a genuine sentence boundary
    // fits within the remaining dialogue lines!
    // Cache the probe result so the main loop reuses it directly without running split_runs_at_sentence twice!
    type SplitProbeResult = (Vec<WrappedLine>, Vec<TextRun>, Vec<WrappedLine>);
    let mut cached_first_dial_split: Option<(usize, usize, usize, SplitProbeResult)> = None;
    if can_split_on_current
        && doc.page_layout.break_dialogue_and_action_at_sentences
        && total_group_slots <= pb.max_lines
    {
        let avail_slots_for_first_dial =
            effective_remaining.saturating_sub(sb + leading_header_slots + more_reserve);
        let avail_for_first_dial =
            max_lines_in_slots(avail_slots_for_first_dial, first_dial_spacing);
        if let Some((first_dial_idx, first_dial)) = items
            .iter()
            .enumerate()
            .find(|(_, it)| matches!(it.para.element_type, ElementType::Dialogue))
        {
            if first_dial.lines.len() > avail_for_first_dial {
                let l_in = first_dial
                    .para
                    .left_indent_override
                    .unwrap_or(first_dial.setting.left_indent_in);
                let r_in = first_dial
                    .para
                    .right_indent_override
                    .unwrap_or(first_dial.setting.right_indent_in);
                let probe = split_runs_at_sentence_with_wrapped(
                    &first_dial.para.runs,
                    Some(first_dial.lines.as_slice()),
                    &first_dial.setting.style,
                    l_in,
                    r_in,
                    first_dial.setting.first_indent_in,
                    &doc.page_layout,
                    first_dial.setting.size_pt,
                    first_dial.para.revision_id,
                    avail_for_first_dial,
                    min_before_first_dial,
                    2,
                    true,
                );
                if let Some(res) = probe {
                    cached_first_dial_split = Some((
                        first_dial_idx,
                        avail_for_first_dial,
                        min_before_first_dial,
                        res,
                    ));
                } else {
                    can_split_on_current = false;
                }
            }
        }
    }

    if !pb.is_top_of_page() && !can_split_on_current {
        // Move entire dialogue group cleanly to top of next page (never orphan Character or Parenthetical!)
        pb.start_new_page(doc, true, None);
    } else {
        pb.advance_blank_lines(sb);
    }

    // Final Draft 13 preserves extensions like `(V.O.)` / `(O.S.)` in continued dialogue headers:
    // e.g. `DAVID SHOUN (V.O.) (CONT'D)`. Avoid duplicating `(CONT'D)` or localized `dialogue_top_text`.
    let raw_char_upper = char_para.plain_text().trim().to_uppercase();
    let top_marker_upper = doc
        .mores_and_continueds
        .dialogue_top_text
        .trim()
        .to_uppercase();
    let contd_header_text = if raw_char_upper.is_empty() {
        format!(
            "{} {}",
            base_name, doc.mores_and_continueds.dialogue_top_text
        )
    } else if raw_char_upper.contains("CONT'D")
        || (!top_marker_upper.is_empty() && raw_char_upper.contains(&top_marker_upper))
    {
        raw_char_upper
    } else {
        format!(
            "{} {}",
            raw_char_upper, doc.mores_and_continueds.dialogue_top_text
        )
    };
    let char_left_pt = char_setting.left_indent_in * PT_PER_INCH;
    let char_width_box_pt =
        (char_setting.right_indent_in - char_setting.left_indent_in) * PT_PER_INCH;

    let mut item_idx = 0;
    while item_idx < items.len() {
        let it = &items[item_idx];
        let align = it.para.alignment_override.unwrap_or(it.setting.alignment);
        let spacing = normalized_spacing(&it.setting);

        if matches!(
            it.para.element_type,
            ElementType::Character | ElementType::Parenthetical
        ) {
            // Initial Parenthetical right after Character is already protected by `min_to_start`;
            // mid-dialogue Parentheticals in Final Draft 13 only need room for their own lines
            // (and `(MORE)` prints cleanly right beneath them in the bottom margin!).
            let min_needed = slots_for_lines(it.lines.len(), spacing);
            if pb.has_body_content() && pb.remaining_lines() < min_needed {
                emit_dialogue_break(
                    doc,
                    pb,
                    &contd_header_text,
                    char_left_pt,
                    char_width_box_pt,
                    item_idx > 0,
                );
            }
            push_wrapped_lines(
                doc,
                pb,
                it.para,
                it.block_index,
                align,
                &it.lines,
                LineKind::Content,
                spacing,
            );
            item_idx += 1;
            continue;
        }

        // Dialogue paragraph: split cleanly with true mid-line sentence splitting + (MORE) / CHARACTER (CONT'D)
        let left_in = it
            .para
            .left_indent_override
            .unwrap_or(it.setting.left_indent_in);
        let right_in = it
            .para
            .right_indent_override
            .unwrap_or(it.setting.right_indent_in);
        let mut active_runs = it.para.runs.clone();
        let mut active_runs_base_utf16: usize = 0;
        let mut cur_lines: Vec<WrappedLine> = (*it.lines).clone();
        let mut first_segment = true;

        let is_last_item = item_idx + 1 == items.len();

        loop {
            let cur_slots = slots_for_lines(cur_lines.len(), spacing);
            let reserved_tail = if is_last_item
                && trailing_transition_lines > 0
                && cur_slots <= pb.remaining_lines()
                && cur_slots + trailing_transition_lines > pb.remaining_lines()
            {
                trailing_transition_lines
            } else {
                0
            };

            if cur_slots + reserved_tail <= pb.remaining_lines() {
                push_wrapped_lines(
                    doc,
                    pb,
                    it.para,
                    it.block_index,
                    align,
                    &cur_lines,
                    LineKind::Content,
                    spacing,
                );
                break;
            }

            let avail_slots = pb
                .remaining_lines()
                .saturating_sub(more_reserve + reserved_tail);
            let avail_for_text = max_lines_in_slots(avail_slots, spacing);

            // First try Final Draft 13's exact mid-line sentence split (re-wrapping the remainder on the next page!)
            let min_before_dial = if first_segment && item_idx == 1 {
                min_before_first_dial
            } else {
                1
            };
            let min_after_dial = if is_last_item && reserved_tail > 0 {
                1
            } else {
                2
            };
            if doc.page_layout.break_dialogue_and_action_at_sentences
                && avail_for_text >= min_before_dial
            {
                let reused = if first_segment && min_after_dial == 2 {
                    match cached_first_dial_split.as_ref() {
                        Some((idx, av, mb, _))
                            if *idx == item_idx
                                && *av == avail_for_text
                                && *mb == min_before_dial =>
                        {
                            cached_first_dial_split.take().map(|(_, _, _, r)| r)
                        }
                        _ => None,
                    }
                } else {
                    None
                };
                let split_res = reused.or_else(|| {
                    split_runs_at_sentence_with_wrapped(
                        &active_runs,
                        Some(&cur_lines),
                        &it.setting.style,
                        left_in,
                        right_in,
                        it.setting.first_indent_in,
                        &doc.page_layout,
                        it.setting.size_pt,
                        it.para.revision_id,
                        avail_for_text,
                        min_before_dial,
                        min_after_dial,
                        true,
                    )
                });
                if let Some((left_wl, right_runs, right_wl)) = split_res {
                    push_wrapped_lines(
                        doc,
                        pb,
                        it.para,
                        it.block_index,
                        align,
                        &left_wl,
                        LineKind::Content,
                        spacing,
                    );
                    emit_dialogue_break(
                        doc,
                        pb,
                        &contd_header_text,
                        char_left_pt,
                        char_width_box_pt,
                        true,
                    );
                    active_runs = right_runs;
                    active_runs_base_utf16 = 0;
                    cur_lines = right_wl;
                    first_segment = false;
                    continue;
                }
            }

            // Fallback: line-level split when no sentence boundary fits.
            // When `BreakDialogueAndActionAtSentences` is enabled and this dialogue paragraph fits on
            // a single page, Final Draft 13 NEVER splits mid-sentence — it breaks cleanly before the
            // paragraph with `(MORE)` / `CHARACTER (CONT'D)`.
            // Guard with `!pb.has_body_content()` (not just `is_top_of_page()`) so a page whose only
            // lines are `CONTINUED:` / `CHARACTER (CONT'D)` ALWAYS makes forward progress and never loops!
            let allow_mid_sentence_fallback =
                !doc.page_layout.break_dialogue_and_action_at_sentences
                    || cur_slots > pb.max_lines
                    || !pb.has_body_content();
            let split_n = if allow_mid_sentence_fallback {
                choose_split_point(&cur_lines, avail_for_text, 2, 2, false)
            } else {
                None
            };

            if let Some(n) = split_n {
                push_wrapped_lines(
                    doc,
                    pb,
                    it.para,
                    it.block_index,
                    align,
                    &cur_lines[..n],
                    LineKind::Content,
                    spacing,
                );
                cur_lines = cur_lines.split_off(n);
                // Preserve inline styles, revisions, and hyphenation across subsequent page breaks
                if let Some(first_rem) = cur_lines.first() {
                    let rel = first_rem.char_start.saturating_sub(active_runs_base_utf16);
                    active_runs = slice_runs_from_utf16(&active_runs, rel);
                    active_runs_base_utf16 = first_rem.char_start;
                }
                emit_dialogue_break(
                    doc,
                    pb,
                    &contd_header_text,
                    char_left_pt,
                    char_width_box_pt,
                    true,
                );
                first_segment = false;
            } else if pb.has_body_content() {
                emit_dialogue_break(
                    doc,
                    pb,
                    &contd_header_text,
                    char_left_pt,
                    char_width_box_pt,
                    !first_segment || item_idx > 0,
                );
            } else {
                let take = avail_for_text.max(1).min(cur_lines.len());
                push_wrapped_lines(
                    doc,
                    pb,
                    it.para,
                    it.block_index,
                    align,
                    &cur_lines[..take],
                    LineKind::Content,
                    spacing,
                );
                cur_lines = cur_lines.split_off(take);
                if let Some(first_rem) = cur_lines.first() {
                    let rel = first_rem.char_start.saturating_sub(active_runs_base_utf16);
                    active_runs = slice_runs_from_utf16(&active_runs, rel);
                    active_runs_base_utf16 = first_rem.char_start;
                }
                if !cur_lines.is_empty() {
                    emit_dialogue_break(
                        doc,
                        pb,
                        &contd_header_text,
                        char_left_pt,
                        char_width_box_pt,
                        true,
                    );
                    first_segment = false;
                }
            }
        }
        item_idx += 1;
    }
}

fn emit_dialogue_break(
    doc: &Document,
    pb: &mut PageBuilder,
    contd_header_text: &str,
    char_left_pt: f64,
    char_width_pt: f64,
    emit_more: bool,
) {
    if emit_more && doc.mores_and_continueds.dialogue_breaks_bottom {
        // In Final Draft 13, `(MORE)` prints right below the last dialogue line (allowed into bottom margin)
        let slot = pb.cursor_slot();
        pb.push_line_at(
            PositionedLine {
                paragraph_id: String::new(),
                block_index: 0,
                element_type: ElementType::Character,
                kind: LineKind::DialogueMore,
                text: doc.mores_and_continueds.dialogue_bottom_text.clone(),
                spans: vec![WrappedSpan {
                    text: doc.mores_and_continueds.dialogue_bottom_text.clone(),
                    style: TextStyle::default(),
                    revision_id: None,
                }],
                line_slot: slot,
                x_pt: char_left_pt,
                y_pt: pb.top_pt + (slot as f64) * pb.lh_pt,
                width_pt: char_width_pt,
                alignment: Alignment::Left,
                scene_number: None,
                revision_mark: None,
                revision_id: None,
                char_start: 0,
                char_end: 0,
            },
            slot,
        );
    }

    pb.start_new_page(doc, true, None);

    if doc.mores_and_continueds.dialogue_breaks_top {
        // In Final Draft 13, `CHARACTER (CONT'D)` at top of a continued page sits above line 1
        // (`top_margin - 0.15"`, i.e. y=0.97" baseline) and does NOT consume line slot 0!
        pb.current_lines.push(PositionedLine {
            paragraph_id: String::new(),
            block_index: 0,
            element_type: ElementType::Character,
            kind: LineKind::DialogueContdHeader,
            text: contd_header_text.to_string(),
            spans: vec![WrappedSpan {
                text: contd_header_text.to_string(),
                style: TextStyle {
                    all_caps: true,
                    ..Default::default()
                },
                revision_id: None,
            }],
            line_slot: 0,
            x_pt: char_left_pt,
            y_pt: (pb.top_pt - pb.lh_pt * 0.90).max(0.0),
            width_pt: char_width_pt,
            alignment: Alignment::Left,
            scene_number: None,
            revision_mark: None,
            revision_id: None,
            char_start: 0,
            char_end: 0,
        });
    }
}

fn layout_dual_dialogue(
    doc: &Document,
    pb: &mut PageBuilder,
    block_index: usize,
    dd: &DualDialogueBlock,
) {
    // Empirically verified Final Draft 13 Dual Dialogue columns:
    // Left column: 1.50"..4.35" (2.85"), Character centered across full 2.85" (fits 28-char names on 1 line!), Parenthetical 1.75"..4.25"
    // Right column: 4.61"..7.46" (2.85"), Character centered across full 2.85", Parenthetical 4.86"..7.36"
    let wrap_column = |paras: &[Paragraph],
                       base_left: f64,
                       base_right: f64|
     -> Vec<(String, ElementType, Alignment, WrappedLine)> {
        let mut col = Vec::new();
        for p in paras {
            let setting = doc.setting_for_ref(&p.element_type);
            let (l_in, r_in, align) = match p.element_type {
                ElementType::Character => (base_left, base_right, Alignment::Center),
                ElementType::Parenthetical => {
                    (base_left + 0.25, base_right - 0.10, Alignment::Left)
                }
                _ => (base_left, base_right, Alignment::Left),
            };
            let wrapped = wrap_runs(
                &p.runs,
                &setting.style,
                l_in,
                r_in,
                0.0,
                &doc.page_layout,
                setting.size_pt,
                p.revision_id,
            );
            for wl in wrapped {
                col.push((p.id.clone(), p.element_type.clone(), align, wl));
            }
        }
        col
    };

    let left_lines = wrap_column(&dd.left, 1.50, 4.35);
    let right_lines = wrap_column(&dd.right, 4.61, 7.46);
    let height = left_lines.len().max(right_lines.len());
    let sb = if pb.is_top_of_page() { 0 } else { 1 };

    if pb.has_body_content() && sb + height > pb.remaining_lines() {
        pb.start_new_page(doc, true, None);
    } else {
        pb.advance_blank_lines(sb);
    }

    let mut offset = 0usize;
    while offset < height {
        let start_slot = pb.cursor_slot();
        let avail = pb.remaining_lines().max(1);
        let chunk = (height - offset).min(avail);
        for local in 0..chunk {
            let idx = offset + local;
            let slot = start_slot + local;
            if let Some((pid, et, align, wl)) = left_lines.get(idx) {
                let rev_mark = revision_mark_for(doc, wl.revision_id);
                pb.push_line_at(
                    PositionedLine {
                        paragraph_id: pid.clone(),
                        block_index,
                        element_type: et.clone(),
                        kind: LineKind::DualDialogueLeft,
                        text: wl.text.clone(),
                        spans: wl.spans.clone(),
                        line_slot: slot,
                        x_pt: wl.left_in * PT_PER_INCH,
                        y_pt: 0.0,
                        width_pt: (wl.right_in - wl.left_in) * PT_PER_INCH,
                        alignment: *align,
                        scene_number: None,
                        revision_mark: rev_mark,
                        revision_id: wl.revision_id,
                        char_start: wl.char_start,
                        char_end: wl.char_end,
                    },
                    slot,
                );
            }
            if let Some((pid, et, align, wl)) = right_lines.get(idx) {
                let rev_mark = revision_mark_for(doc, wl.revision_id);
                pb.push_line_at(
                    PositionedLine {
                        paragraph_id: pid.clone(),
                        block_index,
                        element_type: et.clone(),
                        kind: LineKind::DualDialogueRight,
                        text: wl.text.clone(),
                        spans: wl.spans.clone(),
                        line_slot: slot,
                        x_pt: wl.left_in * PT_PER_INCH,
                        y_pt: 0.0,
                        width_pt: (wl.right_in - wl.left_in) * PT_PER_INCH,
                        alignment: *align,
                        scene_number: None,
                        revision_mark: rev_mark,
                        revision_id: wl.revision_id,
                        char_start: wl.char_start,
                        char_end: wl.char_end,
                    },
                    slot,
                );
            }
        }
        pb.current_line_cursor = (start_slot + chunk).min(pb.max_lines) as f64;
        offset += chunk;
        if offset < height {
            pb.start_new_page(doc, true, None);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_wrapped_lines(
    doc: &Document,
    pb: &mut PageBuilder,
    para: &Paragraph,
    block_index: usize,
    alignment: Alignment,
    lines: &[WrappedLine],
    kind: LineKind,
    spacing: f64,
) {
    let len = lines.len();
    for (idx, wl) in lines.iter().enumerate() {
        let advance = if idx + 1 < len { spacing } else { 1.0 };
        let rev_mark = revision_mark_for(doc, wl.revision_id);
        pb.push_line_with_advance(
            PositionedLine {
                paragraph_id: para.id.clone(),
                block_index,
                element_type: para.element_type.clone(),
                kind: kind.clone(),
                text: wl.text.clone(),
                spans: wl.spans.clone(),
                line_slot: 0,
                x_pt: wl.left_in * PT_PER_INCH,
                y_pt: 0.0,
                width_pt: (wl.right_in - wl.left_in) * PT_PER_INCH,
                alignment,
                scene_number: None,
                revision_mark: rev_mark,
                revision_id: wl.revision_id,
                char_start: wl.char_start,
                char_end: wl.char_end,
            },
            advance,
        );
    }
}

/// Expand FD13-compatible dynamic tokens (`{PAGE}`, `{DATE}`, `{REVISION}`, `{TITLE}`, `{AUTHOR}`)
/// inside Header and Footer templates.
fn expand_dynamic_hf_tokens(template: &str, doc: &Document, page_label: &str) -> String {
    if template.is_empty() {
        return String::new();
    }
    if !template.contains('{') {
        return template.to_string();
    }
    let active_rev_name = doc
        .revisions
        .sets
        .iter()
        .find(|s| s.id == doc.revisions.active_set_id)
        .map(|s| s.name.as_str())
        .unwrap_or("");
    let active_rev_date = doc
        .revisions
        .sets
        .iter()
        .find(|s| s.id == doc.revisions.active_set_id)
        .map(|s| s.date.as_str())
        .filter(|d| !d.trim().is_empty())
        .or_else(|| {
            let dd = doc.title_page.draft_date.trim();
            if dd.is_empty() {
                None
            } else {
                Some(dd)
            }
        })
        .unwrap_or("");

    template
        .replace("{PAGE}", page_label)
        .replace("{REVISION}", active_rev_name)
        .replace("{DATE}", active_rev_date)
        .replace("{TITLE}", doc.title_page.title.trim())
        .replace("{AUTHOR}", doc.title_page.author.trim())
}

/// Lock pages: snapshots current natural page boundaries onto the first paragraph of every page,
/// enabling production A-Pages (`42A`, `42B`) without shifting downstream page numbers.
pub fn lock_pages(doc: &mut Document) {
    // First clear existing locks and compute natural pagination
    for block in &mut doc.blocks {
        if let ContentBlock::Paragraph(p) = block {
            p.locked_page_break = None;
        }
    }
    doc.locked_pages.pages_locked = false;
    let layout = paginate(doc);

    let mut seen_blocks: std::collections::HashSet<usize> = std::collections::HashSet::new();
    for page in &layout.pages {
        if let Some(first_content) = page.lines.iter().find(|l| {
            !l.paragraph_id.is_empty()
                && matches!(
                    l.kind,
                    LineKind::Content | LineKind::DualDialogueLeft | LineKind::DualDialogueRight
                )
        }) {
            let bi = first_content.block_index;
            // Only anchor pages that begin cleanly at the start of a new top-level Paragraph
            // (never stamp a lock onto a split continuation paragraph or mid-dialogue block!).
            if first_content.kind == LineKind::Content && !seen_blocks.contains(&bi) {
                let is_mid_dialogue = matches!(
                    first_content.element_type,
                    ElementType::Dialogue | ElementType::Parenthetical
                ) && bi > 0
                    && seen_blocks.contains(&(bi - 1));
                if !is_mid_dialogue {
                    if let Some(ContentBlock::Paragraph(p)) = doc.blocks.get_mut(bi) {
                        if p.id == first_content.paragraph_id {
                            p.locked_page_break = Some(page.label.clone());
                        }
                    }
                }
            }
        }
        for l in &page.lines {
            if !l.paragraph_id.is_empty() {
                seen_blocks.insert(l.block_index);
            }
        }
    }
    doc.locked_pages.pages_locked = true;
}

/// Unlock pages: clears all locked page anchors and restores dynamic pagination.
pub fn unlock_pages(doc: &mut Document) {
    for block in &mut doc.blocks {
        if let ContentBlock::Paragraph(p) = block {
            p.locked_page_break = None;
        }
    }
    doc.locked_pages.pages_locked = false;
}

/// Number and lock all scenes (1, 2, 3...) — preserving already locked scene numbers
/// and assigning Hollywood A-Scene numbers (e.g., `42A`, `42B`, or `A1` before scene 1)
/// to newly inserted scenes between locked scenes without shifting subsequent scene numbers!
pub fn number_and_lock_scenes(doc: &mut Document) {
    doc.page_layout.show_scene_numbers = true;
    doc.locked_pages.scenes_locked = true;

    // Collect indices of SceneHeadings that already have locked numbers
    let existing_nums: Vec<Option<String>> = doc
        .blocks
        .iter()
        .map(|b| match b {
            ContentBlock::Paragraph(p) if p.element_type == ElementType::SceneHeading => p
                .scene_properties
                .as_ref()
                .and_then(|sp| sp.number.clone())
                .filter(|n| !n.trim().is_empty()),
            _ => None,
        })
        .collect();

    let mut last_base: Option<String> = None;
    let mut a_suffix: u32 = 0;
    let mut seq: usize = 0;

    let last_locked_idx = existing_nums.iter().rposition(|o| o.is_some());
    for idx in 0..doc.blocks.len() {
        let is_heading = matches!(
            &doc.blocks[idx],
            ContentBlock::Paragraph(p) if p.element_type == ElementType::SceneHeading
        );
        if !is_heading {
            continue;
        }
        if let Some(existing) = &existing_nums[idx] {
            last_base = Some(existing.clone());
            a_suffix = 0;
            if let Ok(parsed) = existing.trim().parse::<usize>() {
                seq = parsed;
            }
            continue;
        }

        let has_locked_ahead = last_locked_idx.is_some_and(|last| idx < last);
        let assigned = if has_locked_ahead {
            a_suffix = a_suffix.saturating_add(1);
            let sfx = alpha_suffix(a_suffix);
            match &last_base {
                Some(base) => format!("{}{}", base, sfx),
                None => format!("{}1", sfx),
            }
        } else {
            seq = seq.saturating_add(1);
            a_suffix = 0;
            let lbl = seq.to_string();
            last_base = Some(lbl.clone());
            lbl
        };

        if let ContentBlock::Paragraph(p) = &mut doc.blocks[idx] {
            let sp = p
                .scene_properties
                .get_or_insert_with(SceneProperties::default);
            sp.number = Some(assigned);
        }
    }
}
