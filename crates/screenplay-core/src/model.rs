use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Standard screenplay paragraph element types matching Final Draft `.fdx`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ElementType {
    SceneHeading,
    Action,
    Character,
    Parenthetical,
    Dialogue,
    Transition,
    Shot,
    General,
    Custom(String),
}

impl ElementType {
    pub fn from_fdx_name(s: &str) -> Self {
        match s.trim() {
            "Scene Heading" => Self::SceneHeading,
            "Action" => Self::Action,
            "Character" => Self::Character,
            "Parenthetical" => Self::Parenthetical,
            "Dialogue" => Self::Dialogue,
            "Transition" => Self::Transition,
            "Shot" => Self::Shot,
            "General" => Self::General,
            other => Self::Custom(other.to_string()),
        }
    }

    pub fn to_fdx_name(&self) -> &str {
        match self {
            Self::SceneHeading => "Scene Heading",
            Self::Action => "Action",
            Self::Character => "Character",
            Self::Parenthetical => "Parenthetical",
            Self::Dialogue => "Dialogue",
            Self::Transition => "Transition",
            Self::Shot => "Shot",
            Self::General => "General",
            Self::Custom(s) => s.as_str(),
        }
    }

    pub fn is_all_caps_default(&self) -> bool {
        matches!(
            self,
            Self::SceneHeading | Self::Character | Self::Transition | Self::Shot
        )
    }

    /// Standard Final Draft Enter-key transition rule.
    pub fn next_on_enter(&self) -> Self {
        match self {
            Self::SceneHeading => Self::Action,
            Self::Action => Self::Action,
            Self::Character => Self::Dialogue,
            Self::Parenthetical => Self::Dialogue,
            Self::Dialogue => Self::Action,
            Self::Transition => Self::SceneHeading,
            Self::Shot => Self::Action,
            Self::General => Self::Action,
            Self::Custom(_) => Self::Action,
        }
    }

    /// Standard Final Draft Tab-key transition rule.
    pub fn next_on_tab(&self) -> Self {
        match self {
            Self::SceneHeading => Self::Action,
            Self::Action => Self::Character,
            Self::Character => Self::Parenthetical,
            Self::Parenthetical => Self::Dialogue,
            Self::Dialogue => Self::Parenthetical,
            Self::Transition => Self::SceneHeading,
            Self::Shot => Self::Character,
            Self::General => Self::Character,
            Self::Custom(_) => Self::Action,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Alignment {
    Left,
    Center,
    Right,
    Full,
}

impl Alignment {
    pub fn from_fdx(s: &str) -> Self {
        match s.trim() {
            "Center" => Self::Center,
            "Right" => Self::Right,
            "Full" => Self::Full,
            _ => Self::Left,
        }
    }

    pub fn to_fdx(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Center => "Center",
            Self::Right => "Right",
            Self::Full => "Full",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LineSpacingMode {
    Normal,    // ~54-55 lines per US Letter page
    Tight,     // ~58 lines
    VeryTight, // ~64 lines
    Loose,     // ~49 lines
}

impl LineSpacingMode {
    /// Vertical line-height multiplier relative to 12.0 pt (6 LPI).
    /// Calibratable against Final Draft 13 PDF output.
    pub fn line_height_pt(self) -> f64 {
        match self {
            Self::Normal => 12.0,
            Self::Tight => 11.17,
            Self::VeryTight => 10.125,
            Self::Loose => 13.22,
        }
    }

    pub fn from_fdx(s: &str) -> Self {
        match s.trim() {
            "Tight" => Self::Tight,
            "Very Tight" => Self::VeryTight,
            "Loose" => Self::Loose,
            _ => Self::Normal,
        }
    }

    pub fn to_fdx(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Tight => "Tight",
            Self::VeryTight => "Very Tight",
            Self::Loose => "Loose",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaperSizePreset {
    UsLetter, // 8.5 x 11.0 in (612 x 792 pt)
    A4,       // 8.27 x 11.69 in (595.44 x 841.68 pt)
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FontProfile {
    /// Calibrated to match Final Draft's Courier Final Draft metrics (10 CPI with FD's exact horizontal allowance).
    CourierFinalDraftCalibrated,
    /// Open-source Courier Prime (SIL OFL) exact 10 CPI (7.2 pt/char).
    CourierPrime,
    /// Pure typewriter 10 CPI / 6 LPI strict grid.
    StrictTypewriter10Cpi,
}

impl FontProfile {
    /// Font family name emitted to Word `.docx` exports.
    pub fn docx_font_name(self) -> &'static str {
        match self {
            Self::CourierPrime => "Courier Prime",
            Self::CourierFinalDraftCalibrated | Self::StrictTypewriter10Cpi => "Courier New",
        }
    }

    /// Font family name emitted to `.fdx` `<FontSpec Font="..."/>` for standard Courier profiles.
    pub fn fdx_font_name(self) -> &'static str {
        match self {
            Self::CourierPrime => "Courier Prime",
            Self::CourierFinalDraftCalibrated => "Courier Final Draft",
            Self::StrictTypewriter10Cpi => "Courier New",
        }
    }

    pub fn to_fdx_profile(self) -> &'static str {
        match self {
            Self::CourierFinalDraftCalibrated => "CourierFinalDraftCalibrated",
            Self::CourierPrime => "CourierPrime",
            Self::StrictTypewriter10Cpi => "StrictTypewriter10Cpi",
        }
    }

    pub fn from_fdx_profile(s: &str) -> Option<Self> {
        match s.trim() {
            "CourierFinalDraftCalibrated" => Some(Self::CourierFinalDraftCalibrated),
            "CourierPrime" => Some(Self::CourierPrime),
            "StrictTypewriter10Cpi" => Some(Self::StrictTypewriter10Cpi),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TextStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub all_caps: bool,
    pub strikethrough: bool,
}

impl TextStyle {
    pub fn from_fdx_style(s: &str) -> Self {
        let mut out = Self::default();
        for token in s.split('+').map(str::trim) {
            match token {
                "Bold" => out.bold = true,
                "Italic" => out.italic = true,
                "Underline" => out.underline = true,
                "AllCaps" => out.all_caps = true,
                "Strikeout" | "Strikethrough" => out.strikethrough = true,
                _ => {}
            }
        }
        out
    }

    pub fn to_fdx_style(&self) -> String {
        let mut parts = Vec::new();
        if self.bold {
            parts.push("Bold");
        }
        if self.italic {
            parts.push("Italic");
        }
        if self.underline {
            parts.push("Underline");
        }
        if self.all_caps {
            parts.push("AllCaps");
        }
        if self.strikethrough {
            parts.push("Strikeout");
        }
        parts.join("+")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    pub text: String,
    pub style: TextStyle,
    pub font: Option<String>,
    pub size: Option<f64>,
    pub color: Option<String>,
    pub revision_id: Option<u32>,
}

impl TextRun {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: TextStyle::default(),
            font: None,
            size: None,
            color: None,
            revision_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptNote {
    pub id: String,
    pub author: String,
    pub text: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SceneProperties {
    pub number: Option<String>,
    pub title: Option<String>,
    pub length: Option<String>,
    pub page: Option<String>,
    pub omitted: bool,
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Paragraph {
    pub id: String,
    pub element_type: ElementType,
    pub runs: Vec<TextRun>,
    pub starts_new_page: bool,
    pub alignment_override: Option<Alignment>,
    pub space_before_override: Option<f64>,
    pub left_indent_override: Option<f64>,
    pub right_indent_override: Option<f64>,
    pub revision_id: Option<u32>,
    pub scene_properties: Option<SceneProperties>,
    /// Locked page label anchor (e.g. "42", "42A") when pages are locked.
    pub locked_page_break: Option<String>,
    pub notes: Vec<ScriptNote>,
    /// FD13-style Alternate Dialogues / lines saved inside this block.
    #[serde(default)]
    pub alternates: Vec<String>,
    #[serde(default)]
    pub active_alternate: usize,
}

impl Paragraph {
    pub fn new(element_type: ElementType, text: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            element_type,
            runs: vec![TextRun::plain(text)],
            starts_new_page: false,
            alignment_override: None,
            space_before_override: None,
            left_indent_override: None,
            right_indent_override: None,
            revision_id: None,
            scene_properties: None,
            locked_page_break: None,
            notes: Vec::new(),
            alternates: Vec::new(),
            active_alternate: 0,
        }
    }

    pub fn plain_text(&self) -> String {
        let mut s = String::new();
        for r in &self.runs {
            s.push_str(&r.text);
        }
        s
    }

    pub fn set_plain_text(&mut self, text: String, active_revision_id: Option<u32>) {
        if let Some(first) = self.runs.first_mut() {
            first.text = text;
            if let Some(rev) = active_revision_id {
                first.revision_id = Some(rev);
                self.revision_id = Some(rev);
            }
            self.runs.truncate(1);
        } else {
            let mut run = TextRun::plain(text);
            run.revision_id = active_revision_id;
            self.revision_id = active_revision_id;
            self.runs.push(run);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DualDialogueBlock {
    pub id: String,
    pub left: Vec<Paragraph>,
    pub right: Vec<Paragraph>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data")]
#[allow(clippy::large_enum_variant)]
pub enum ContentBlock {
    Paragraph(Paragraph),
    DualDialogue(DualDialogueBlock),
}

impl ContentBlock {
    pub fn id(&self) -> &str {
        match self {
            Self::Paragraph(p) => &p.id,
            Self::DualDialogue(d) => &d.id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElementSetting {
    pub element_type: ElementType,
    pub font: String,
    pub size_pt: f64,
    pub style: TextStyle,
    pub alignment: Alignment,
    /// Measured in inches from the left physical edge of the page (matching FDX `LeftIndent`).
    pub left_indent_in: f64,
    /// Measured in inches from the left physical edge of the page (matching FDX `RightIndent`).
    pub right_indent_in: f64,
    /// First-line offset in inches relative to `left_indent_in` (matching FDX `FirstIndent`, e.g. -0.10 for Parenthetical).
    pub first_indent_in: f64,
    /// Vertical space before paragraph in points (FDX `SpaceBefore`, e.g. 24 = 2 lines, 12 = 1 line, 0 = 0 lines).
    pub space_before_pt: f64,
    /// Line spacing multiplier (1.0 = single-spaced).
    pub spacing: f64,
    pub starts_new_page: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageLayout {
    pub preset: PaperSizePreset,
    /// Page width in inches (8.5 for US Letter).
    pub page_width_in: f64,
    /// Page height in inches (11.0 for US Letter).
    pub page_height_in: f64,
    /// Top margin in inches (1.00 default).
    pub top_margin_in: f64,
    /// Bottom margin in inches (1.00 default).
    pub bottom_margin_in: f64,
    /// Header vertical offset from top edge in inches (0.50 default).
    pub header_margin_in: f64,
    /// Footer vertical offset from bottom edge in inches (0.50 default).
    pub footer_margin_in: f64,
    pub line_spacing_mode: LineSpacingMode,
    pub font_profile: FontProfile,
    /// Fine-tune character width override in points (None uses FontProfile default; 7.20 pt = exact 10 CPI).
    pub custom_char_width_pt: Option<f64>,
    /// Fine-tune printable lines-per-page cap override (None computes from margins & line_height_pt).
    pub max_lines_override: Option<usize>,
    /// Matches FDX `BreakDialogueAndActionAtSentences`.
    pub break_dialogue_and_action_at_sentences: bool,
    pub show_scene_numbers: bool,
    pub scene_numbers_left: bool,
    pub scene_numbers_right: bool,
}

impl Default for PageLayout {
    fn default() -> Self {
        Self::us_letter_fd13()
    }
}

impl PageLayout {
    pub fn us_letter_fd13() -> Self {
        Self {
            preset: PaperSizePreset::UsLetter,
            page_width_in: 8.5,
            page_height_in: 11.0,
            top_margin_in: 1.0,
            bottom_margin_in: 1.0,
            header_margin_in: 0.5,
            footer_margin_in: 0.5,
            line_spacing_mode: LineSpacingMode::Normal,
            font_profile: FontProfile::CourierFinalDraftCalibrated,
            custom_char_width_pt: None,
            max_lines_override: None,
            break_dialogue_and_action_at_sentences: true,
            show_scene_numbers: false,
            scene_numbers_left: true,
            scene_numbers_right: true,
        }
    }

    pub fn a4_european() -> Self {
        Self {
            preset: PaperSizePreset::A4,
            page_width_in: 8.27,
            page_height_in: 11.69,
            ..Self::us_letter_fd13()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoresAndContinueds {
    pub dialogue_breaks_top: bool,
    pub dialogue_breaks_bottom: bool,
    pub dialogue_top_text: String,
    pub dialogue_bottom_text: String,
    pub automatic_character_continueds: bool,
    pub character_continued_text: String,
    pub scene_breaks_top: bool,
    pub scene_breaks_bottom: bool,
    pub scene_top_text: String,
    pub scene_bottom_text: String,
    pub scene_continued_number: bool,
}

impl Default for MoresAndContinueds {
    fn default() -> Self {
        Self {
            dialogue_breaks_top: true,
            dialogue_breaks_bottom: true,
            dialogue_top_text: "(CONT'D)".to_string(),
            dialogue_bottom_text: "(MORE)".to_string(),
            automatic_character_continueds: true,
            character_continued_text: "(CONT'D)".to_string(),
            scene_breaks_top: false,
            scene_breaks_bottom: false,
            scene_top_text: "CONTINUED:".to_string(),
            scene_bottom_text: "(CONTINUED)".to_string(),
            scene_continued_number: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeaderAndFooter {
    pub header_visible: bool,
    pub header_first_page: bool,
    pub starting_page: u32,
    pub header_left_text: String,
    #[serde(default)]
    pub header_center_text: String,
    #[serde(default)]
    pub header_right_text: String,
    pub show_page_number: bool,
    pub footer_visible: bool,
    pub footer_first_page: bool,
    pub footer_text: String,
}

impl Default for HeaderAndFooter {
    fn default() -> Self {
        Self {
            header_visible: true,
            header_first_page: false,
            starting_page: 1,
            header_left_text: String::new(),
            header_center_text: String::new(),
            header_right_text: String::new(),
            show_page_number: true,
            footer_visible: false,
            footer_first_page: false,
            footer_text: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitlePage {
    pub enabled: bool,
    pub title: String,
    pub credit: String,
    pub author: String,
    pub source: String,
    pub draft_date: String,
    pub contact: String,
    pub copyright: String,
}

impl Default for TitlePage {
    fn default() -> Self {
        Self {
            enabled: true,
            title: "UNTITLED SCREENPLAY".to_string(),
            credit: "Written by".to_string(),
            author: "Author Name".to_string(),
            source: String::new(),
            draft_date: String::new(),
            contact: String::new(),
            copyright: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RevisionSet {
    pub id: u32,
    pub name: String,
    pub color_hex: String,
    pub page_color_hex: String,
    pub mark: String,
    pub date: String,
}

fn default_true_rev() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RevisionConfig {
    pub active: bool,
    pub active_set_id: u32,
    pub show_page_colors: bool,
    #[serde(default = "default_true_rev")]
    pub show_text_colors: bool,
    pub sets: Vec<RevisionSet>,
}

impl Default for RevisionConfig {
    fn default() -> Self {
        Self {
            active: false,
            active_set_id: 1,
            show_page_colors: true,
            show_text_colors: true,
            sets: vec![
                RevisionSet {
                    id: 1,
                    name: "Blue Rev.".into(),
                    color_hex: "#0055AA".into(),
                    page_color_hex: "#E6F1FF".into(),
                    mark: "*".into(),
                    date: String::new(),
                },
                RevisionSet {
                    id: 2,
                    name: "Pink Rev.".into(),
                    color_hex: "#AA1155".into(),
                    page_color_hex: "#FFE8F0".into(),
                    mark: "*".into(),
                    date: String::new(),
                },
                RevisionSet {
                    id: 3,
                    name: "Yellow Rev.".into(),
                    color_hex: "#886600".into(),
                    page_color_hex: "#FFFAD6".into(),
                    mark: "*".into(),
                    date: String::new(),
                },
                RevisionSet {
                    id: 4,
                    name: "Green Rev.".into(),
                    color_hex: "#1B6E2D".into(),
                    page_color_hex: "#E4F7E7".into(),
                    mark: "*".into(),
                    date: String::new(),
                },
                RevisionSet {
                    id: 5,
                    name: "Goldenrod Rev.".into(),
                    color_hex: "#8F5900".into(),
                    page_color_hex: "#FAE8B4".into(),
                    mark: "*".into(),
                    date: String::new(),
                },
                RevisionSet {
                    id: 6,
                    name: "Buff Rev.".into(),
                    color_hex: "#7A5D3B".into(),
                    page_color_hex: "#F5EBDD".into(),
                    mark: "*".into(),
                    date: String::new(),
                },
                RevisionSet {
                    id: 7,
                    name: "Salmon Rev.".into(),
                    color_hex: "#A83B24".into(),
                    page_color_hex: "#FFE0D4".into(),
                    mark: "*".into(),
                    date: String::new(),
                },
                RevisionSet {
                    id: 8,
                    name: "Cherry Rev.".into(),
                    color_hex: "#9B1B30".into(),
                    page_color_hex: "#FFD4DC".into(),
                    mark: "*".into(),
                    date: String::new(),
                },
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LockedPagesConfig {
    pub pages_locked: bool,
    pub scenes_locked: bool,
}

/// Reusable user-saved screenplay format preset capturing page size (A4 / US Letter),
/// element margins & typography, `(MORE)`/`(CONT'D)` or `(CONTINUA)`/`(SEGUE)` strings,
/// running header/footer, and revision color display preferences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomFormatPreset {
    pub id: String,
    pub name: String,
    pub page_layout: PageLayout,
    pub element_settings: Vec<ElementSetting>,
    pub mores_and_continueds: MoresAndContinueds,
    pub header_and_footer: HeaderAndFooter,
    #[serde(default = "default_true_rev")]
    pub show_page_colors: bool,
    #[serde(default = "default_true_rev")]
    pub show_text_colors: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SmartTypeLists {
    pub characters: Vec<String>,
    pub extensions: Vec<String>,
    pub scene_intros: Vec<String>,
    pub locations: Vec<String>,
    pub times_of_day: Vec<String>,
    pub transitions: Vec<String>,
}

impl Default for SmartTypeLists {
    fn default() -> Self {
        Self {
            characters: Vec::new(),
            extensions: vec![
                "(V.O.)".into(),
                "(O.S.)".into(),
                "(O.C.)".into(),
                "(CONT'D)".into(),
                "(FILTERED)".into(),
                "(ON PHONE)".into(),
                "(PRE-LAP)".into(),
            ],
            scene_intros: vec![
                "INT.".into(),
                "EXT.".into(),
                "INT./EXT.".into(),
                "EXT./INT.".into(),
                "I/E.".into(),
            ],
            locations: Vec::new(),
            times_of_day: vec![
                "DAY".into(),
                "NIGHT".into(),
                "CONTINUOUS".into(),
                "LATER".into(),
                "MOMENTS LATER".into(),
                "SAME".into(),
                "DAWN".into(),
                "DUSK".into(),
                "MORNING".into(),
                "EVENING".into(),
            ],
            transitions: vec![
                "CUT TO:".into(),
                "FADE IN:".into(),
                "FADE OUT.".into(),
                "FADE TO BLACK.".into(),
                "DISSOLVE TO:".into(),
                "SMASH CUT TO:".into(),
                "MATCH CUT TO:".into(),
                "JUMP CUT TO:".into(),
                "TIME CUT:".into(),
                "BACK TO:".into(),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeatCard {
    pub id: String,
    pub title: String,
    pub body: String,
    pub color: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub linked_scene_index: Option<usize>,
}

/// Directed arrow / story link connecting two Beat Board cards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeatConnection {
    pub id: String,
    pub from_id: String,
    pub to_id: String,
    #[serde(default)]
    pub label: String,
}

/// Hierarchical Outline folder (Act or Sequence) in the Navigator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutlineGroup {
    pub id: String,
    /// `"act"` or `"sequence"`.
    pub kind: String,
    pub title: String,
    pub color: String,
    pub start_block_index: usize,
    /// Immutable anchor UUID of the target block (immune to insertions/reordering!).
    #[serde(default)]
    pub paragraph_id: Option<String>,
    #[serde(default)]
    pub collapsed: bool,
}

/// Named Bookmark pointing to a specific block in the screenplay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub label: String,
    pub block_index: usize,
    #[serde(default)]
    pub paragraph_id: Option<String>,
    pub color: String,
}

/// Production Breakdown Tag (Props, Wardrobe, VFX, Vehicles, Stunts, Extras, Sound, etc.).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptTag {
    pub id: String,
    pub block_index: usize,
    #[serde(default)]
    pub paragraph_id: Option<String>,
    pub text: String,
    pub category: String,
}

/// Complete Final Draft 13-compatible Screenplay Document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub fdx_version: String,
    pub document_type: String,
    pub blocks: Vec<ContentBlock>,
    pub page_layout: PageLayout,
    pub element_settings: Vec<ElementSetting>,
    pub mores_and_continueds: MoresAndContinueds,
    pub header_and_footer: HeaderAndFooter,
    pub title_page: TitlePage,
    pub revisions: RevisionConfig,
    pub locked_pages: LockedPagesConfig,
    pub smart_type: SmartTypeLists,
    /// Visual 2D Beat Board cards (persisted cleanly in `.fdx`).
    #[serde(default)]
    pub beats: Vec<BeatCard>,
    /// Directed arrows connecting Beat Board cards.
    #[serde(default)]
    pub beat_connections: Vec<BeatConnection>,
    /// Active Beat Board structural lane preset (`"free"`, `"three_act"`, `"save_the_cat"`, `"sequences"`).
    #[serde(default)]
    pub beat_board_template: String,
    /// Table-read Character Highlighting map (UPPERCASE base character name -> soft hex color).
    #[serde(default)]
    pub character_highlights: std::collections::BTreeMap<String, String>,
    /// Hierarchical Acts / Sequences outline folders.
    #[serde(default)]
    pub outline_groups: Vec<OutlineGroup>,
    /// User Bookmarks.
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    /// Production Breakdown Tags.
    #[serde(default)]
    pub tags: Vec<ScriptTag>,
    /// Unknown top-level XML blocks preserved verbatim during lossless FDX round-trip.
    pub preserved_xml_sections: Vec<String>,
}

impl Document {
    /// Standard Final Draft 13 US Letter Screenplay element settings.
    pub fn default_fd13_element_settings() -> Vec<ElementSetting> {
        let font = "Courier Final Draft".to_string();
        vec![
            ElementSetting {
                element_type: ElementType::SceneHeading,
                font: font.clone(),
                size_pt: 12.0,
                style: TextStyle {
                    all_caps: true,
                    ..Default::default()
                },
                alignment: Alignment::Left,
                left_indent_in: 1.50,
                right_indent_in: 7.50,
                first_indent_in: 0.00,
                space_before_pt: 24.0,
                spacing: 1.0,
                starts_new_page: false,
            },
            ElementSetting {
                element_type: ElementType::Action,
                font: font.clone(),
                size_pt: 12.0,
                style: TextStyle::default(),
                alignment: Alignment::Left,
                left_indent_in: 1.50,
                right_indent_in: 7.50,
                first_indent_in: 0.00,
                space_before_pt: 12.0,
                spacing: 1.0,
                starts_new_page: false,
            },
            ElementSetting {
                element_type: ElementType::Character,
                font: font.clone(),
                size_pt: 12.0,
                style: TextStyle {
                    all_caps: true,
                    ..Default::default()
                },
                alignment: Alignment::Left,
                left_indent_in: 3.50,
                right_indent_in: 7.25,
                first_indent_in: 0.00,
                space_before_pt: 12.0,
                spacing: 1.0,
                starts_new_page: false,
            },
            ElementSetting {
                element_type: ElementType::Parenthetical,
                font: font.clone(),
                size_pt: 12.0,
                style: TextStyle::default(),
                alignment: Alignment::Left,
                left_indent_in: 3.00,
                right_indent_in: 5.50,
                first_indent_in: -0.10,
                space_before_pt: 0.0,
                spacing: 1.0,
                starts_new_page: false,
            },
            ElementSetting {
                element_type: ElementType::Dialogue,
                font: font.clone(),
                size_pt: 12.0,
                style: TextStyle::default(),
                alignment: Alignment::Left,
                left_indent_in: 2.50,
                right_indent_in: 6.00,
                first_indent_in: 0.00,
                space_before_pt: 0.0,
                spacing: 1.0,
                starts_new_page: false,
            },
            ElementSetting {
                element_type: ElementType::Transition,
                font: font.clone(),
                size_pt: 12.0,
                style: TextStyle {
                    all_caps: true,
                    ..Default::default()
                },
                alignment: Alignment::Right,
                left_indent_in: 5.50,
                right_indent_in: 7.10,
                first_indent_in: 0.00,
                space_before_pt: 12.0,
                spacing: 1.0,
                starts_new_page: false,
            },
            ElementSetting {
                element_type: ElementType::Shot,
                font: font.clone(),
                size_pt: 12.0,
                style: TextStyle {
                    all_caps: true,
                    ..Default::default()
                },
                alignment: Alignment::Left,
                left_indent_in: 1.50,
                right_indent_in: 7.50,
                first_indent_in: 0.00,
                space_before_pt: 12.0,
                spacing: 1.0,
                starts_new_page: false,
            },
            ElementSetting {
                element_type: ElementType::General,
                font,
                size_pt: 12.0,
                style: TextStyle::default(),
                alignment: Alignment::Left,
                left_indent_in: 1.50,
                right_indent_in: 7.50,
                first_indent_in: 0.00,
                space_before_pt: 0.0,
                spacing: 1.0,
                starts_new_page: false,
            },
        ]
    }

    pub fn new_us_letter_screenplay() -> Self {
        let mut doc = Self {
            fdx_version: "5".to_string(),
            document_type: "Script".to_string(),
            blocks: vec![
                ContentBlock::Paragraph(Paragraph::new(
                    ElementType::SceneHeading,
                    "INT. PROJECTION ROOM - NIGHT",
                )),
                ContentBlock::Paragraph(Paragraph::new(
                    ElementType::Action,
                    "A beam of silver light cuts through floating dust. At the desk, ELENA (30s) compares two scripts side by side — page 42 matches to the exact syllable.",
                )),
                ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "ELENA")),
                ContentBlock::Paragraph(Paragraph::new(
                    ElementType::Parenthetical,
                    "(quietly)",
                )),
                ContentBlock::Paragraph(Paragraph::new(
                    ElementType::Dialogue,
                    "Every page, every line break, identical across the entire crew.",
                )),
                ContentBlock::Paragraph(Paragraph::new(ElementType::Transition, "CUT TO:")),
            ],
            page_layout: PageLayout::us_letter_fd13(),
            element_settings: Self::default_fd13_element_settings(),
            mores_and_continueds: MoresAndContinueds::default(),
            header_and_footer: HeaderAndFooter::default(),
            title_page: TitlePage::default(),
            revisions: RevisionConfig::default(),
            locked_pages: LockedPagesConfig::default(),
            smart_type: SmartTypeLists::default(),
            beats: Vec::new(),
            beat_connections: Vec::new(),
            beat_board_template: "free".to_string(),
            character_highlights: std::collections::BTreeMap::new(),
            outline_groups: Vec::new(),
            bookmarks: Vec::new(),
            tags: Vec::new(),
            preserved_xml_sections: Vec::new(),
        };
        doc.refresh_smart_type();
        doc
    }

    /// Apply an industry-standard formatting template's page layout & element styles
    /// IN-PLACE to an existing screenplay without erasing any text, notes, revisions, or beats.
    /// Snapshot the current document's formatting configuration into a reusable `CustomFormatPreset`.
    pub fn extract_custom_preset(&self, id: String, name: String) -> CustomFormatPreset {
        CustomFormatPreset {
            id,
            name,
            page_layout: self.page_layout.clone(),
            element_settings: self.element_settings.clone(),
            mores_and_continueds: self.mores_and_continueds.clone(),
            header_and_footer: self.header_and_footer.clone(),
            show_page_colors: self.revisions.show_page_colors,
            show_text_colors: self.revisions.show_text_colors,
        }
    }

    /// Apply a user-saved `CustomFormatPreset` in-place without losing any text, notes, beats, or revisions.
    pub fn apply_custom_preset(&mut self, preset: &CustomFormatPreset) {
        self.page_layout = preset.page_layout.clone();
        if !preset.element_settings.is_empty() {
            self.element_settings = preset.element_settings.clone();
        }
        self.mores_and_continueds = preset.mores_and_continueds.clone();
        self.header_and_footer = preset.header_and_footer.clone();
        self.revisions.show_page_colors = preset.show_page_colors;
        self.revisions.show_text_colors = preset.show_text_colors;
    }

    /// Create a fresh screenplay document initialized with a user-saved `CustomFormatPreset`.
    pub fn new_from_custom_preset(preset: &CustomFormatPreset) -> Self {
        let mut doc = Self::new_us_letter_screenplay();
        doc.apply_custom_preset(preset);
        doc
    }

    /// Supported `template_id` values:
    /// `"feature"`, `"feature_a4"`, `"tv_drama_1hr"`, `"sitcom"`, `"stageplay"`, `"comic"`, `"av_doc"`.
    pub fn apply_format_template(&mut self, template_id: &str) {
        let prev_show_nums = self.page_layout.show_scene_numbers;
        let prev_nums_left = self.page_layout.scene_numbers_left;
        let prev_nums_right = self.page_layout.scene_numbers_right;
        let prev_font_profile = self.page_layout.font_profile;
        let prev_custom_cw = self.page_layout.custom_char_width_pt;
        let base = Self::new_us_letter_screenplay();
        self.page_layout = base.page_layout;
        self.page_layout.show_scene_numbers = prev_show_nums;
        self.page_layout.scene_numbers_left = prev_nums_left;
        self.page_layout.scene_numbers_right = prev_nums_right;
        self.page_layout.font_profile = prev_font_profile;
        self.page_layout.custom_char_width_pt = prev_custom_cw;
        self.element_settings = base.element_settings;

        let upsert_custom_setting = |settings: &mut Vec<ElementSetting>, item: ElementSetting| {
            if let Some(existing) = settings
                .iter_mut()
                .find(|s| s.element_type == item.element_type)
            {
                *existing = item;
            } else {
                settings.push(item);
            }
        };

        match template_id {
            "feature_a4" => {
                let a4 = PageLayout::a4_european();
                self.page_layout.preset = a4.preset;
                self.page_layout.page_width_in = a4.page_width_in;
                self.page_layout.page_height_in = a4.page_height_in;
            }
            "tv_drama_1hr" => {
                // 1-Hour Single-Cam TV Drama (Network / HBO / Streaming standard):
                // US Letter 54 lines/page, bold ALL-CAPS Scene Headings, centered underlined Act breaks
                // starting on fresh pages, and episodic running header `{TITLE} — {REVISION}`.
                for s in &mut self.element_settings {
                    match s.element_type {
                        ElementType::SceneHeading => {
                            s.style.bold = true;
                            s.style.all_caps = true;
                        }
                        ElementType::Shot => {
                            s.style.bold = true;
                            s.style.all_caps = true;
                        }
                        _ => {}
                    }
                }
                upsert_custom_setting(
                    &mut self.element_settings,
                    ElementSetting {
                        element_type: ElementType::Custom("New Act".to_string()),
                        left_indent_in: 1.50,
                        right_indent_in: 7.50,
                        first_indent_in: 0.0,
                        space_before_pt: 0.0,
                        spacing: 1.0,
                        alignment: Alignment::Center,
                        style: TextStyle {
                            bold: true,
                            underline: true,
                            all_caps: true,
                            ..Default::default()
                        },
                        font: "Courier Final Draft".to_string(),
                        size_pt: 12.0,
                        starts_new_page: true,
                    },
                );
                upsert_custom_setting(
                    &mut self.element_settings,
                    ElementSetting {
                        element_type: ElementType::Custom("End of Act".to_string()),
                        left_indent_in: 1.50,
                        right_indent_in: 7.50,
                        first_indent_in: 0.0,
                        space_before_pt: 24.0,
                        spacing: 1.0,
                        alignment: Alignment::Center,
                        style: TextStyle {
                            bold: true,
                            underline: true,
                            all_caps: true,
                            ..Default::default()
                        },
                        font: "Courier Final Draft".to_string(),
                        size_pt: 12.0,
                        starts_new_page: false,
                    },
                );
                if self.header_and_footer.header_left_text.trim().is_empty() {
                    self.header_and_footer.header_left_text = "{TITLE} — {REVISION}".to_string();
                }
            }
            "sitcom" => {
                // TV Multi-Cam Sitcom (FD13 Multi-Cam style: underlined Scene Headings, ALL-CAPS Action, double-spaced Dialogue!)
                for s in &mut self.element_settings {
                    match s.element_type {
                        ElementType::SceneHeading => {
                            s.style.underline = true;
                            s.style.all_caps = true;
                        }
                        ElementType::Action => {
                            s.style.all_caps = true;
                        }
                        ElementType::Dialogue => {
                            s.spacing = 2.0;
                            s.left_indent_in = 2.25;
                            s.right_indent_in = 6.75;
                        }
                        _ => {}
                    }
                }
                upsert_custom_setting(
                    &mut self.element_settings,
                    ElementSetting {
                        element_type: ElementType::Custom("New Act".to_string()),
                        left_indent_in: 1.50,
                        right_indent_in: 7.50,
                        first_indent_in: 0.0,
                        space_before_pt: 0.0,
                        spacing: 1.0,
                        alignment: Alignment::Center,
                        style: TextStyle {
                            underline: true,
                            all_caps: true,
                            ..Default::default()
                        },
                        font: "Courier Final Draft".to_string(),
                        size_pt: 12.0,
                        starts_new_page: true,
                    },
                );
            }
            "stageplay" => {
                // Stageplay (FD13 Dramatists Guild style: centered Character, full-width Dialogue, indented italic Stage Directions)
                for s in &mut self.element_settings {
                    match s.element_type {
                        ElementType::SceneHeading => {
                            s.alignment = Alignment::Center;
                            s.style.underline = true;
                        }
                        ElementType::Character => {
                            s.alignment = Alignment::Center;
                            s.left_indent_in = 1.50;
                            s.right_indent_in = 7.50;
                        }
                        ElementType::Dialogue => {
                            s.left_indent_in = 1.50;
                            s.right_indent_in = 7.50;
                        }
                        ElementType::Action => {
                            s.left_indent_in = 3.00;
                            s.right_indent_in = 7.25;
                            s.style.italic = true;
                        }
                        _ => {}
                    }
                }
            }
            "comic" => {
                // Comic Book / Graphic Novel Script (PAGE / PANEL / CAPTION / SFX / DIALOGUE)
                for s in &mut self.element_settings {
                    if s.element_type == ElementType::SceneHeading {
                        s.style.bold = true;
                        s.style.underline = true;
                    }
                }
            }
            _ => {}
        }
    }

    /// Create a new document initialized from an industry-standard writing template:
    /// `"feature"`, `"feature_a4"`, `"tv_drama_1hr"`, `"sitcom"`, `"stageplay"`, `"comic"`, `"av_doc"`.
    pub fn new_from_template(template_id: &str) -> Self {
        let mut doc = Self::new_us_letter_screenplay();
        doc.apply_format_template(template_id);
        match template_id {
            "feature_a4" => {
                doc.title_page.title = "UNTITLED FEATURE (A4)".to_string();
                doc
            }
            "tv_drama_1hr" => {
                doc.title_page.title = "UNTITLED 1-HOUR DRAMA — EPISODE 101".to_string();
                doc.blocks = vec![
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Custom("New Act".to_string()),
                        "TEASER",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::SceneHeading,
                        "EXT. HARBOR PRECINCT — NIGHT",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Action,
                        "Sodium lamps shimmer across wet asphalt. DETECTIVE MARA VANCE (40s) steps out of an unmarked sedan and eyes the crime-scene tape.",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "MARA")),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Dialogue,
                        "Tell me the harbor cameras were actually recording tonight.",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Custom("End of Act".to_string()),
                        "END OF TEASER",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Custom("New Act".to_string()),
                        "ACT ONE",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::SceneHeading,
                        "INT. PRECINCT BRIEFING ROOM — MORNING",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Action,
                        "Case photos cover the glass wall. Mara pins a shipping manifest right beside the victim's timeline.",
                    )),
                ];
                doc.outline_groups.push(OutlineGroup {
                    id: Uuid::new_v4().to_string(),
                    kind: "act".into(),
                    title: "TEASER".into(),
                    color: "#F59E0B".into(),
                    start_block_index: 0,
                    paragraph_id: doc.block_id_at(0),
                    collapsed: false,
                });
                doc.outline_groups.push(OutlineGroup {
                    id: Uuid::new_v4().to_string(),
                    kind: "act".into(),
                    title: "ACT ONE".into(),
                    color: "#3B82F6".into(),
                    start_block_index: 6,
                    paragraph_id: doc.block_id_at(6),
                    collapsed: false,
                });
                doc.refresh_smart_type();
                doc
            }
            "sitcom" => {
                doc.title_page.title = "UNTITLED SITCOM — EPISODE 101".to_string();
                doc.blocks = vec![
                    ContentBlock::Paragraph(Paragraph::new(ElementType::Shot, "COLD OPEN")),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::SceneHeading,
                        "INT. APARTMENT LIVING ROOM - NIGHT (DAY 1)",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Action,
                        "(MARCO, SARA) MARCO PACES IN FRONT OF THE SOFA HOLDING AN OVERFLOWING ESPRESSO POT.",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "MARCO")),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Dialogue,
                        "Tell me honestly. Does this look like the kitchen of a man who forgot our anniversary?",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "SARA")),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Dialogue,
                        "It looks like a crime scene sponsored by a coffee roastery.",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(ElementType::Transition, "END OF COLD OPEN")),
                ];
                doc.outline_groups.push(OutlineGroup {
                    id: Uuid::new_v4().to_string(),
                    kind: "act".into(),
                    title: "COLD OPEN".into(),
                    color: "#3B82F6".into(),
                    start_block_index: 0,
                    paragraph_id: doc.block_id_at(0),
                    collapsed: false,
                });
                doc.refresh_smart_type();
                doc
            }
            "stageplay" => {
                doc.title_page.title = "UNTITLED STAGEPLAY".to_string();
                doc.blocks = vec![
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::SceneHeading,
                        "ACT ONE — SCENE 1",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Action,
                        "(AT RISE: A bare wooden stage lit by a single warm spotlight. A velvet armchair sits center stage.)",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "ELENA")),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Dialogue,
                        "Every curtain rises on the exact same silence, and yet every audience breathes differently.",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Action,
                        "(She crosses downstage right and lifts the brass lantern.)",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(ElementType::Transition, "LIGHTS OUT.")),
                ];
                doc.outline_groups.push(OutlineGroup {
                    id: Uuid::new_v4().to_string(),
                    kind: "act".into(),
                    title: "ACT ONE".into(),
                    color: "#A855F7".into(),
                    start_block_index: 0,
                    paragraph_id: doc.block_id_at(0),
                    collapsed: false,
                });
                doc.refresh_smart_type();
                doc
            }
            "comic" => {
                doc.title_page.title = "UNTITLED GRAPHIC NOVEL — ISSUE #1".to_string();
                doc.blocks = vec![
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::SceneHeading,
                        "PAGE ONE (5 PANELS)",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Shot,
                        "PANEL 1 — WIDE ESTABLISHING SHOT",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Action,
                        "Rain streaks down neon skyscrapers towering over the flooded harbor. A lone courier hovers on a battered skiff.",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "CAPTION (KAI)")),
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::Dialogue,
                        "They told us the sea would stop rising by thirty-five. They were off by six floors.",
                    )),
                    ContentBlock::Paragraph(Paragraph::new(ElementType::Character, "SFX")),
                    ContentBlock::Paragraph(Paragraph::new(ElementType::Dialogue, "KRAAA-KOOM!")),
                ];
                doc.refresh_smart_type();
                doc
            }
            "av_doc" => {
                doc.title_page.title = "UNTITLED DOCUMENTARY / A/V SPOT (2-COL)".to_string();
                doc.blocks = vec![
                    ContentBlock::Paragraph(Paragraph::new(
                        ElementType::SceneHeading,
                        "SEGMENT 1 — OPENING HOOK (00:00 - 00:30)",
                    )),
                    ContentBlock::DualDialogue(DualDialogueBlock {
                        id: Uuid::new_v4().to_string(),
                        left: vec![
                            Paragraph::new(ElementType::Character, "VIDEO"),
                            Paragraph::new(
                                ElementType::Dialogue,
                                "DRONE WIDE SHOT: Dawn fog lifting over the mountain observatory. SUPER: 'ALPS — 05:14 AM'.",
                            ),
                        ],
                        right: vec![
                            Paragraph::new(ElementType::Character, "AUDIO"),
                            Paragraph::new(
                                ElementType::Dialogue,
                                "MUSIC: Soft solo cello fades in. NARRATOR (V.O.): Before the city wakes, one lens is already watching the sky.",
                            ),
                        ],
                    }),
                    ContentBlock::DualDialogue(DualDialogueBlock {
                        id: Uuid::new_v4().to_string(),
                        left: vec![
                            Paragraph::new(ElementType::Character, "VIDEO"),
                            Paragraph::new(
                                ElementType::Dialogue,
                                "CLOSE-UP: Dr. Rossi adjusts the brass micrometer dial. Rack focus to star charts.",
                            ),
                        ],
                        right: vec![
                            Paragraph::new(ElementType::Character, "AUDIO"),
                            Paragraph::new(
                                ElementType::Dialogue,
                                "SFX: Gentle mechanical click. DR. ROSSI (SOT): We only get twelve clear minutes a year.",
                            ),
                        ],
                    }),
                ];
                doc.refresh_smart_type();
                doc
            }
            _ => doc,
        }
    }

    pub fn block_id_at(&self, index: usize) -> Option<String> {
        self.blocks.get(index).map(|b| match b {
            ContentBlock::Paragraph(p) => p.id.clone(),
            ContentBlock::DualDialogue(d) => d.id.clone(),
        })
    }

    /// Resolve a block's live index using its immutable `paragraph_id` UUID (falling back to `fallback_index`).
    pub fn resolve_block_index(&self, paragraph_id: Option<&str>, fallback_index: usize) -> usize {
        if let Some(pid) = paragraph_id {
            if !pid.is_empty() {
                // O(1) fast path: 99% of lookups still sit at `fallback_index`
                if let Some(blk) = self.blocks.get(fallback_index) {
                    let matches = match blk {
                        ContentBlock::Paragraph(p) => p.id == pid,
                        ContentBlock::DualDialogue(d) => d.id == pid,
                    };
                    if matches {
                        return fallback_index;
                    }
                }
                if let Some(found) = self.blocks.iter().position(|b| match b {
                    ContentBlock::Paragraph(p) => p.id == pid,
                    ContentBlock::DualDialogue(d) => d.id == pid,
                }) {
                    return found;
                }
            }
        }
        fallback_index.min(self.blocks.len().saturating_sub(1))
    }

    /// Borrow the active `ElementSetting` for `element_type` with zero heap allocation on hit.
    pub fn setting_for_ref(&self, element_type: &ElementType) -> std::borrow::Cow<'_, ElementSetting> {
        if let Some(found) = self
            .element_settings
            .iter()
            .find(|s| &s.element_type == element_type)
        {
            return std::borrow::Cow::Borrowed(found);
        }
        std::borrow::Cow::Owned(
            Self::default_fd13_element_settings()
                .into_iter()
                .find(|s| &s.element_type == element_type)
                .unwrap_or_else(|| ElementSetting {
                    element_type: element_type.clone(),
                    font: "Courier Final Draft".into(),
                    size_pt: 12.0,
                    style: TextStyle::default(),
                    alignment: Alignment::Left,
                    left_indent_in: 1.50,
                    right_indent_in: 7.50,
                    first_indent_in: 0.0,
                    space_before_pt: 12.0,
                    spacing: 1.0,
                    starts_new_page: false,
                }),
        )
    }

    pub fn setting_for(&self, element_type: &ElementType) -> ElementSetting {
        self.setting_for_ref(element_type).into_owned()
    }

    /// Rebuild SmartType character & location lists from current document content.
    pub fn refresh_smart_type(&mut self) {
        let mut chars: std::collections::BTreeSet<String> = self
            .smart_type
            .characters
            .iter()
            .filter(|s| s.chars().any(|c| c.is_alphanumeric()))
            .cloned()
            .collect();
        let mut locs: std::collections::BTreeSet<String> = self
            .smart_type
            .locations
            .iter()
            .filter(|s| s.chars().any(|c| c.is_alphanumeric()))
            .cloned()
            .collect();

        let mut scan_para = |p: &Paragraph| {
            match p.element_type {
                ElementType::Character => {
                    let txt = p.plain_text();
                    let trimmed = txt.trim();
                    if trimmed.is_empty() {
                        return;
                    }
                    // Strip trailing extension like (V.O.), (CONT'D) and any stray parentheses
                    let base = trimmed
                        .split('(')
                        .next()
                        .unwrap_or("")
                        .trim_matches(|c: char| c == ')' || c == '(' || c.is_whitespace())
                        .to_uppercase();
                    if !base.is_empty() && base.chars().any(|c| c.is_alphanumeric()) {
                        chars.insert(base);
                    }
                }
                ElementType::SceneHeading => {
                    if p.scene_properties.as_ref().is_some_and(|sp| sp.omitted) {
                        return;
                    }
                    let txt = p.plain_text();
                    let trimmed = txt.trim();
                    if trimmed.is_empty() {
                        return;
                    }
                    let upper = trimmed.to_uppercase();
                    if upper == "OMITTED" {
                        return;
                    }
                    // Extract location between intro (INT./EXT.) and last dash separator (" - ", " — ", " – ")
                    let without_intro = upper
                        .trim_start_matches("INT./EXT.")
                        .trim_start_matches("EXT./INT.")
                        .trim_start_matches("INT.")
                        .trim_start_matches("EXT.")
                        .trim_start_matches("I/E.")
                        .trim();
                    let loc = without_intro
                        .rsplit_once(" - ")
                        .or_else(|| without_intro.rsplit_once(" — "))
                        .or_else(|| without_intro.rsplit_once(" – "))
                        .map(|(l, _)| l)
                        .unwrap_or(without_intro)
                        .trim()
                        .to_string();
                    if !loc.is_empty() && loc.chars().any(|c| c.is_alphanumeric()) {
                        locs.insert(loc);
                    }
                }
                _ => {}
            }
        };

        for block in &self.blocks {
            match block {
                ContentBlock::Paragraph(p) => scan_para(p),
                ContentBlock::DualDialogue(d) => {
                    for p in &d.left {
                        scan_para(p);
                    }
                    for p in &d.right {
                        scan_para(p);
                    }
                }
            }
        }

        self.smart_type.characters = chars.into_iter().collect();
        self.smart_type.locations = locs.into_iter().collect();
    }
}
