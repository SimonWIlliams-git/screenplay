export type ElementType =
  | "SceneHeading"
  | "Action"
  | "Character"
  | "Parenthetical"
  | "Dialogue"
  | "Transition"
  | "Shot"
  | "General"
  | { Custom: string };

export const STANDARD_ELEMENTS: { key: ElementType; label: string; shortcut: string }[] = [
  { key: "SceneHeading", label: "Scene Heading", shortcut: "Ctrl+1" },
  { key: "Action", label: "Action", shortcut: "Ctrl+2" },
  { key: "Character", label: "Character", shortcut: "Ctrl+3" },
  { key: "Parenthetical", label: "Parenthetical", shortcut: "Ctrl+4" },
  { key: "Dialogue", label: "Dialogue", shortcut: "Ctrl+5" },
  { key: "Transition", label: "Transition", shortcut: "Ctrl+6" },
  { key: "Shot", label: "Shot", shortcut: "Ctrl+7" },
  { key: "General", label: "General", shortcut: "Ctrl+8" },
];

export type Alignment = "Left" | "Center" | "Right" | "Full";
export type LineSpacingMode = "Normal" | "Tight" | "VeryTight" | "Loose";
export type PaperSizePreset = "UsLetter" | "A4" | "Custom";
export type FontProfile =
  | "CourierFinalDraftCalibrated"
  | "CourierPrime"
  | "StrictTypewriter10Cpi";

export interface TextStyle {
  bold: boolean;
  italic: boolean;
  underline: boolean;
  all_caps: boolean;
  strikethrough: boolean;
}

export interface TextRun {
  text: string;
  style: TextStyle;
  font: string | null;
  size: number | null;
  color: string | null;
  revision_id: number | null;
}

export interface ScriptNote {
  id: string;
  author: string;
  text: string;
  color: string;
}

export interface SceneProperties {
  number: string | null;
  title: string | null;
  length: string | null;
  page: string | null;
  omitted: boolean;
  color?: string | null;
}

export interface Paragraph {
  id: string;
  element_type: ElementType;
  runs: TextRun[];
  starts_new_page: boolean;
  alignment_override: Alignment | null;
  space_before_override: number | null;
  left_indent_override: number | null;
  right_indent_override: number | null;
  revision_id: number | null;
  scene_properties: SceneProperties | null;
  locked_page_break: string | null;
  notes: ScriptNote[];
  alternates?: string[];
  active_alternate?: number;
}

export interface DualDialogueBlock {
  id: string;
  left: Paragraph[];
  right: Paragraph[];
}

export type ContentBlock =
  | { kind: "Paragraph"; data: Paragraph }
  | { kind: "DualDialogue"; data: DualDialogueBlock };

export interface ElementSetting {
  element_type: ElementType;
  font: string;
  size_pt: number;
  style: TextStyle;
  alignment: Alignment;
  left_indent_in: number;
  right_indent_in: number;
  first_indent_in: number;
  space_before_pt: number;
  spacing: number;
  starts_new_page: boolean;
}

export interface PageLayout {
  preset: PaperSizePreset;
  page_width_in: number;
  page_height_in: number;
  top_margin_in: number;
  bottom_margin_in: number;
  header_margin_in: number;
  footer_margin_in: number;
  line_spacing_mode: LineSpacingMode;
  font_profile: FontProfile;
  custom_char_width_pt: number | null;
  max_lines_override: number | null;
  break_dialogue_and_action_at_sentences: boolean;
  show_scene_numbers: boolean;
  scene_numbers_left: boolean;
  scene_numbers_right: boolean;
}

export interface MoresAndContinueds {
  dialogue_breaks_top: boolean;
  dialogue_breaks_bottom: boolean;
  dialogue_top_text: string;
  dialogue_bottom_text: string;
  automatic_character_continueds: boolean;
  character_continued_text: string;
  scene_breaks_top: boolean;
  scene_breaks_bottom: boolean;
  scene_top_text: string;
  scene_bottom_text: string;
  scene_continued_number: boolean;
}

export interface HeaderAndFooter {
  header_visible: boolean;
  header_first_page: boolean;
  starting_page: number;
  header_left_text: string;
  header_center_text: string;
  header_right_text: string;
  show_page_number: boolean;
  footer_visible: boolean;
  footer_first_page: boolean;
  footer_text: string;
}

export interface TitlePage {
  enabled: boolean;
  title: string;
  credit: string;
  author: string;
  source: string;
  draft_date: string;
  contact: string;
  copyright: string;
}

export interface RevisionSet {
  id: number;
  name: string;
  color_hex: string;
  page_color_hex: string;
  mark: string;
  date: string;
}

export interface RevisionConfig {
  active: boolean;
  active_set_id: number;
  show_page_colors: boolean;
  show_text_colors: boolean;
  sets: RevisionSet[];
}

export interface LockedPagesConfig {
  pages_locked: boolean;
  scenes_locked: boolean;
}

export interface SmartTypeLists {
  characters: string[];
  extensions: string[];
  scene_intros: string[];
  locations: string[];
  times_of_day: string[];
  transitions: string[];
}

export interface BeatCard {
  id: string;
  title: string;
  body: string;
  color: string;
  x: number;
  y: number;
  width: number;
  linked_scene_index: number | null;
}

export interface BeatConnection {
  id: string;
  from_id: string;
  to_id: string;
  label: string;
}

export type BeatBoardTemplate = "free" | "three_act" | "save_the_cat" | "sequences";

export interface DiffToken {
  kind: "equal" | "insert" | "delete";
  text: string;
}

export interface DiffEntry {
  kind: "equal" | "inserted" | "deleted" | "modified";
  element_type: string;
  baseline_element_type: string | null;
  current_block_index: number | null;
  baseline_block_index: number | null;
  tokens: DiffToken[];
}

export interface ScriptDiffReport {
  baseline_label: string;
  added_blocks: number;
  deleted_blocks: number;
  modified_blocks: number;
  unchanged_blocks: number;
  words_added: number;
  words_deleted: number;
  entries: DiffEntry[];
}

export interface OutlineGroup {
  id: string;
  kind: "act" | "sequence";
  title: string;
  color: string;
  start_block_index: number;
  paragraph_id?: string | null;
  collapsed: boolean;
}

export interface Bookmark {
  id: string;
  label: string;
  block_index: number;
  paragraph_id?: string | null;
  color: string;
}

export interface ScriptTag {
  id: string;
  block_index: number;
  paragraph_id?: string | null;
  text: string;
  category: string;
}

export const BREAKDOWN_CATEGORIES: { key: string; labelIt: string; labelEn: string; color: string }[] = [
  { key: "Props", labelIt: "Oggetti di scena (Props)", labelEn: "Props", color: "#8E24AA" },
  { key: "Wardrobe", labelIt: "Costumi", labelEn: "Wardrobe", color: "#8D6E63" },
  { key: "Makeup", labelIt: "Trucco / Parrucco", labelEn: "Makeup & Hair", color: "#D81B60" },
  { key: "VFX", labelIt: "VFX (Effetti Visivi)", labelEn: "VFX", color: "#00ACC1" },
  { key: "SFX", labelIt: "SFX (Effetti Speciali)", labelEn: "SFX", color: "#00897B" },
  { key: "Vehicles", labelIt: "Veicoli", labelEn: "Vehicles", color: "#1E88E5" },
  { key: "Stunts", labelIt: "Stunt", labelEn: "Stunts", color: "#FB8C00" },
  { key: "Extras", labelIt: "Comparse / Figurazioni", labelEn: "Extras / BG", color: "#43A047" },
  { key: "Sound", labelIt: "Suoni / Musica", labelEn: "Sound / Music", color: "#3949AB" },
  { key: "Animals", labelIt: "Animali", labelEn: "Animals", color: "#FFB300" },
  { key: "SetDressing", labelIt: "Arredamento / Scenografia", labelEn: "Set Dressing", color: "#7CB342" },
  { key: "Equipment", labelIt: "Attrezzatura Speciale", labelEn: "Special Equipment", color: "#546E7A" },
  { key: "Cast", labelIt: "Cast (Extra)", labelEn: "Cast", color: "#E53935" },
];

export interface DocumentModel {
  fdx_version: string;
  document_type: string;
  blocks: ContentBlock[];
  page_layout: PageLayout;
  element_settings: ElementSetting[];
  mores_and_continueds: MoresAndContinueds;
  header_and_footer: HeaderAndFooter;
  title_page: TitlePage;
  revisions: RevisionConfig;
  locked_pages: LockedPagesConfig;
  smart_type: SmartTypeLists;
  beats: BeatCard[];
  beat_connections?: BeatConnection[];
  beat_board_template?: string;
  character_highlights: Record<string, string>;
  outline_groups: OutlineGroup[];
  bookmarks: Bookmark[];
  tags: ScriptTag[];
  preserved_xml_sections: string[];
}

export interface WrappedSpan {
  text: string;
  style: TextStyle;
  revision_id: number | null;
}

export type LineKind =
  | "Content"
  | "DialogueMore"
  | "DialogueContdHeader"
  | "SceneContinuedBottom"
  | "SceneContinuedTop"
  | "DualDialogueLeft"
  | "DualDialogueRight";

export interface PositionedLine {
  paragraph_id: string;
  block_index: number;
  element_type: ElementType;
  kind: LineKind;
  text: string;
  spans: WrappedSpan[];
  line_slot: number;
  x_pt: number;
  y_pt: number;
  width_pt: number;
  alignment: Alignment;
  scene_number: string | null;
  revision_mark: string | null;
  revision_id: number | null;
  char_start: number;
  char_end: number;
}

export interface LayoutPage {
  index: number;
  label: string;
  header_left: string;
  header_center: string;
  header_right: string;
  footer_text: string;
  page_color_hex: string;
  has_revisions: boolean;
  revision_ids?: number[];
  lines: PositionedLine[];
}

export interface SceneLayoutSummary {
  index: number;
  number: string;
  heading: string;
  paragraph_id: string;
  block_index: number;
  start_page: string;
  start_line: number;
  total_lines: number;
  length_eighths: string;
  omitted: boolean;
}

export interface LayoutDocument {
  page_width_pt: number;
  page_height_pt: number;
  top_margin_pt: number;
  bottom_margin_pt: number;
  header_margin_pt: number;
  footer_margin_pt: number;
  line_height_pt: number;
  char_width_pt: number;
  max_lines_per_page: number;
  pages: LayoutPage[];
  scenes: SceneLayoutSummary[];
  total_pages: number;
  estimated_minutes: number;
}

export interface LayoutDelta {
  total_pages: number;
  estimated_minutes: number;
  changed_pages: [number, LayoutPage][];
  scenes: SceneLayoutSummary[] | null;
}

export interface HistoryState {
  can_undo: boolean;
  can_redo: boolean;
}

export interface SpliceDeltaResult {
  layout_delta: LayoutDelta;
  smart_type: SmartTypeLists | null;
  can_undo: boolean;
  can_redo: boolean;
}

export interface MetaSnapshotPayload {
  beats: BeatCard[];
  beat_connections: BeatConnection[];
  beat_board_template: string;
  character_highlights: Record<string, string>;
  outline_groups: OutlineGroup[];
  bookmarks: Bookmark[];
  tags: ScriptTag[];
}

export type UndoRedoPatch =
  | {
      kind: "SpliceBlocks";
      start_index: number;
      remove_count: number;
      insert_blocks: ContentBlock[];
      layout_delta: LayoutDelta;
      smart_type: SmartTypeLists | null;
    }
  | {
      kind: "Meta";
      meta: MetaSnapshotPayload;
    }
  | {
      kind: "FullBundle";
      bundle: DocumentBundle;
    };

export interface UndoRedoDeltaResult {
  patch: UndoRedoPatch;
  selected_block_index: number | null;
  can_undo: boolean;
  can_redo: boolean;
}

export interface DocumentBundle {
  document: DocumentModel;
  layout: LayoutDocument;
}

export interface ReorderResult {
  bundle: DocumentBundle;
  new_block_index: number | null;
}

export interface ReplaceResult {
  bundle: DocumentBundle;
  replaced_count: number;
}

export interface BackupEntry {
  path: string;
  name: string;
  modified_epoch: number;
  size_bytes: number;
}

export interface CharacterReportEntry {
  name: string;
  speeches: number;
  words: number;
  scenes: string[];
  dialogue_share_pct: number;
}

export interface LocationReportEntry {
  location: string;
  scene_count: number;
  scenes: string[];
}

export interface SceneReportEntry {
  number: string;
  heading: string;
  int_ext: string;
  location: string;
  time_of_day: string;
  page: string;
  length_eighths: string;
  speaking_characters: string[];
}

export interface RevisionPageEntry {
  page_label: string;
  color_hex: string;
  changed_lines: number;
}

export interface ProductionReports {
  total_pages: number;
  total_scenes: number;
  total_words: number;
  estimated_minutes: number;
  scenes: SceneReportEntry[];
  characters: CharacterReportEntry[];
  locations: LocationReportEntry[];
  revised_pages: RevisionPageEntry[];
}

export interface PageParityDiff {
  page_number: number;
  screenplay_first_line: string;
  reference_first_line: string;
  screenplay_last_line: string;
  reference_last_line: string;
  first_line_matches: boolean;
  last_line_matches: boolean;
}

export interface CalibrationReport {
  screenplay_pages: number;
  reference_pages: number;
  exact_match_pages: number;
  page_42_matches: boolean | null;
  first_drift_page: number | null;
  parity_percentage: number;
  suggestion: string;
  diffs: PageParityDiff[];
}

export type UiLanguage = "en" | "it" | "es" | "fr" | "de" | "pt";

export const UI_LANGUAGES: {
  code: UiLanguage;
  shortLabel: string;
  nativeName: string;
}[] = [
  { code: "en", shortLabel: "EN", nativeName: "English" },
  { code: "it", shortLabel: "IT", nativeName: "Italiano" },
  { code: "es", shortLabel: "ES", nativeName: "Español" },
  { code: "fr", shortLabel: "FR", nativeName: "Français" },
  { code: "de", shortLabel: "DE", nativeName: "Deutsch" },
  { code: "pt", shortLabel: "PT", nativeName: "Português" },
];

export function isUiLanguage(value: unknown): value is UiLanguage {
  return (
    value === "en" ||
    value === "it" ||
    value === "es" ||
    value === "fr" ||
    value === "de" ||
    value === "pt"
  );
}

export type UiTheme = "dark" | "light";

export interface PdfExportOptions {
  watermark_text: string | null;
  revised_pages_only: boolean;
  include_title_page: boolean;
  include_character_highlights: boolean;
  sides_scenes: string | null;
  sides_character: string | null;
  embed_unicode_font: boolean;
  revision_set_id: number | null;
  color_revision_text: boolean;
}

export interface BatchPdfExportRequest {
  recipients: string[];
  watermarkTemplate: string;
  dateStamp: string | null;
  options: PdfExportOptions;
}

export interface BatchPdfExportResult {
  exportedCount: number;
  outputDir: string;
  filenames: string[];
}

export interface BatchCastSidesRequest {
  characters: string[];
  watermarkTemplate: string | null;
  dateStamp: string | null;
  highlightActorDialogue: boolean;
  options: PdfExportOptions;
}

export interface CastSideSummary {
  character: string;
  filename: string;
  page_count: number;
  page_labels: string[];
}

export interface BatchCastSidesExportResult {
  exportedCount: number;
  outputDir: string;
  sides: CastSideSummary[];
}

export interface CustomFormatPreset {
  id: string;
  name: string;
  page_layout: PageLayout;
  element_settings: ElementSetting[];
  mores_and_continueds: MoresAndContinueds;
  header_and_footer: HeaderAndFooter;
  show_page_colors?: boolean;
  show_text_colors?: boolean;
}

export type InspectorTabKey = "notes" | "tuner" | "highlight" | "breakdown" | null;

export interface UserSettings {
  paper_theme: "white" | "warm" | "night";
  zoom: number;
  typewriter_mode: boolean;
  language: UiLanguage;
  default_watermark: string;
  spellcheck_enabled: boolean;
  spellcheck_language: string;
  custom_dictionary: string[];
  ui_theme?: UiTheme;
  default_template_id?: string;
  custom_presets?: CustomFormatPreset[];
  show_navigator?: boolean;
  show_tag_highlights?: boolean;
  inspector_tab?: InspectorTabKey;
  default_embed_unicode_pdf?: boolean;
  default_batch_watermark_template?: string;
}

export interface SpellIssue {
  start: number;
  length: number;
  word: string;
  suggestions: string[];
}

export interface ScriptSpellIssue {
  block_index: number;
  dual_side?: "left" | "right";
  dual_para_index?: number;
  start: number;
  length: number;
  word: string;
  context: string;
  suggestions: string[];
}

export interface CompareResult {
  bundle: DocumentBundle;
  changed_paragraphs: number;
  revised_pages: number;
}

export function elementLabel(el: ElementType): string {
  if (typeof el === "string") {
    switch (el) {
      case "SceneHeading":
        return "Scene Heading";
      default:
        return el;
    }
  }
  return el.Custom;
}

export function elementTypeKey(el: ElementType): string {
  return typeof el === "string" ? el : `Custom:${el.Custom}`;
}

export function parseElementTypeKey(key: string): ElementType {
  if (key.startsWith("Custom:")) {
    return { Custom: key.slice(7) };
  }
  return key as ElementType;
}

export function elementTypeEquals(a: ElementType, b: ElementType): boolean {
  return elementTypeKey(a) === elementTypeKey(b);
}

export function paragraphPlainText(p: Paragraph): string {
  return p.runs.map((r) => r.text).join("");
}

export function blockIdAt(doc: DocumentModel, index: number): string | null {
  const blk = doc.blocks[index];
  if (!blk) return null;
  return blk.data.id;
}

export function resolveBlockIndex(
  doc: DocumentModel,
  paragraphId: string | null | undefined,
  fallbackIndex: number
): number {
  if (paragraphId) {
    // O(1) fast path: in the common case the block is still at fallbackIndex
    if (
      fallbackIndex >= 0 &&
      fallbackIndex < doc.blocks.length &&
      doc.blocks[fallbackIndex].data.id === paragraphId
    ) {
      return fallbackIndex;
    }
    const found = doc.blocks.findIndex((b) => b.data.id === paragraphId);
    if (found !== -1) return found;
  }
  return Math.max(0, Math.min(fallbackIndex, doc.blocks.length - 1));
}

export function nextElementOnEnter(el: ElementType): ElementType {
  if (typeof el !== "string") {
    const lower = el.Custom.toLowerCase();
    if (lower.includes("new act") || lower.includes("act")) {
      return "SceneHeading";
    }
    return "Action";
  }
  switch (el) {
    case "SceneHeading":
      return "Action";
    case "Character":
      return "Dialogue";
    case "Parenthetical":
      return "Dialogue";
    case "Dialogue":
      return "Action";
    case "Transition":
      return "SceneHeading";
    default:
      return "Action";
  }
}

const TAB_CYCLE_ELEMENTS: ElementType[] = [
  "SceneHeading",
  "Action",
  "Character",
  "Parenthetical",
  "Dialogue",
  "Transition",
  "Shot",
];

export function nextElementOnTab(el: ElementType, reverse = false): ElementType {
  const idx = TAB_CYCLE_ELEMENTS.findIndex((t) => elementTypeEquals(t, el));
  if (idx === -1) {
    return reverse ? "Shot" : "Action";
  }
  const len = TAB_CYCLE_ELEMENTS.length;
  const nextIdx = (idx + (reverse ? -1 : 1) + len) % len;
  return TAB_CYCLE_ELEMENTS[nextIdx];
}
