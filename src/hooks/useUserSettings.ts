import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { PaperTheme } from "../components/PageEditor";
import type {
  CustomFormatPreset,
  InspectorTabKey,
  UiLanguage,
  UiTheme,
  UserSettings,
} from "../types";
import { isUiLanguage } from "../types";

function parseInspectorTab(v: unknown): InspectorTabKey {
  if (v === "notes" || v === "tuner" || v === "highlight" || v === "breakdown") {
    return v;
  }
  return null;
}

export function useUserSettings() {
  const [zoom, setZoom] = useState(1.0);
  const [uiTheme, setUiTheme] = useState<UiTheme>("dark");
  const [typewriterMode, setTypewriterMode] = useState(false);
  const [paperTheme, setPaperTheme] = useState<PaperTheme>("white");
  const [language, setLanguage] = useState<UiLanguage>("en");
  const [defaultWatermark, setDefaultWatermark] = useState("");
  const [spellcheckAvailable, setSpellcheckAvailable] = useState(true);
  const [spellcheckEnabled, setSpellcheckEnabled] = useState(true);
  const [spellcheckLanguage, setSpellcheckLanguage] = useState("en-US");
  const [customDictionary, setCustomDictionary] = useState<string[]>([]);
  const [defaultTemplateId, setDefaultTemplateId] = useState<string>("feature");
  const [customPresets, setCustomPresets] = useState<CustomFormatPreset[]>([]);
  const [showNavigator, setShowNavigator] = useState(true);
  const [showTagHighlights, setShowTagHighlights] = useState(true);
  const [inspectorTab, setInspectorTab] = useState<InspectorTabKey>(null);
  const [defaultEmbedUnicodePdf, setDefaultEmbedUnicodePdf] = useState(true);
  const [defaultBatchWatermarkTemplate, setDefaultBatchWatermarkTemplate] = useState("");
  const settingsLoadedRef = useRef(false);
  const lastPersistedJsonRef = useRef<string | null>(null);

  useEffect(() => {
    let cancelled = false;

    Promise.all([
      invoke<boolean>("spellcheck_available_cmd").catch(() => true),
      invoke<UserSettings>("load_user_settings"),
    ])
      .then(([avail, s]) => {
        if (cancelled) return;
        setSpellcheckAvailable(avail);

        const nextPaper: PaperTheme =
          s.paper_theme === "white" || s.paper_theme === "warm" || s.paper_theme === "night"
            ? s.paper_theme
            : "white";
        const nextZoom =
          typeof s.zoom === "number" && s.zoom >= 0.6 && s.zoom <= 1.6 ? s.zoom : 1.0;
        const nextTypewriter = !!s.typewriter_mode;
        const nextLang: UiLanguage = isUiLanguage(s.language) ? s.language : "en";
        const nextWatermark = typeof s.default_watermark === "string" ? s.default_watermark : "";
        const nextSpellEnabled =
          typeof s.spellcheck_enabled === "boolean" ? s.spellcheck_enabled : true;
        const nextSpellLang =
          typeof s.spellcheck_language === "string" && s.spellcheck_language.trim()
            ? s.spellcheck_language
            : "en-US";
        const nextCustomDict = Array.isArray(s.custom_dictionary) ? s.custom_dictionary : [];
        const nextUiTheme: UiTheme =
          s.ui_theme === "dark" || s.ui_theme === "light" ? s.ui_theme : "dark";
        const nextDefaultTpl =
          typeof s.default_template_id === "string" && s.default_template_id.trim()
            ? s.default_template_id
            : "feature";
        const nextCustomPresets = Array.isArray(s.custom_presets) ? s.custom_presets : [];
        const nextShowNav = typeof s.show_navigator === "boolean" ? s.show_navigator : true;
        const nextShowTags =
          typeof s.show_tag_highlights === "boolean" ? s.show_tag_highlights : true;
        const nextInspectorTab = parseInspectorTab(s.inspector_tab);
        const nextEmbedUnicode =
          typeof s.default_embed_unicode_pdf === "boolean" ? s.default_embed_unicode_pdf : true;
        const nextBatchTpl =
          typeof s.default_batch_watermark_template === "string"
            ? s.default_batch_watermark_template
            : "";

        const hydrated: UserSettings = {
          paper_theme: nextPaper,
          zoom: nextZoom,
          typewriter_mode: nextTypewriter,
          language: nextLang,
          default_watermark: nextWatermark,
          spellcheck_enabled: nextSpellEnabled,
          spellcheck_language: nextSpellLang,
          custom_dictionary: nextCustomDict,
          ui_theme: nextUiTheme,
          default_template_id: nextDefaultTpl,
          custom_presets: nextCustomPresets,
          show_navigator: nextShowNav,
          show_tag_highlights: nextShowTags,
          inspector_tab: nextInspectorTab,
          default_embed_unicode_pdf: nextEmbedUnicode,
          default_batch_watermark_template: nextBatchTpl,
        };
        lastPersistedJsonRef.current = JSON.stringify(hydrated);
        settingsLoadedRef.current = true;

        setPaperTheme(nextPaper);
        setZoom(nextZoom);
        setTypewriterMode(nextTypewriter);
        setLanguage(nextLang);
        setDefaultWatermark(nextWatermark);
        setSpellcheckEnabled(nextSpellEnabled);
        setSpellcheckLanguage(nextSpellLang);
        setCustomDictionary(nextCustomDict);
        setUiTheme(nextUiTheme);
        setDefaultTemplateId(nextDefaultTpl);
        setCustomPresets(nextCustomPresets);
        setShowNavigator(nextShowNav);
        setShowTagHighlights(nextShowTags);
        setInspectorTab(nextInspectorTab);
        setDefaultEmbedUnicodePdf(nextEmbedUnicode);
        setDefaultBatchWatermarkTemplate(nextBatchTpl);
      })
      .catch(() => {
        // Do NOT enable auto-save if settings failed to load — avoids wiping settings.json!
      });

    return () => {
      cancelled = true;
    };
  }, []);

  // Apply Dark / Light UI theme cleanly to document root
  useEffect(() => {
    document.documentElement.dataset.theme = uiTheme;
  }, [uiTheme]);

  // Persist user settings automatically on change (debounced 300ms to prevent fsync storms on Ctrl+Wheel zoom)
  useEffect(() => {
    if (!settingsLoadedRef.current) return;
    const settings: UserSettings = {
      paper_theme: paperTheme,
      zoom,
      typewriter_mode: typewriterMode,
      language,
      default_watermark: defaultWatermark,
      spellcheck_enabled: spellcheckEnabled,
      spellcheck_language: spellcheckLanguage,
      custom_dictionary: customDictionary,
      ui_theme: uiTheme,
      default_template_id: defaultTemplateId,
      custom_presets: customPresets,
      show_navigator: showNavigator,
      show_tag_highlights: showTagHighlights,
      inspector_tab: inspectorTab,
      default_embed_unicode_pdf: defaultEmbedUnicodePdf,
      default_batch_watermark_template: defaultBatchWatermarkTemplate,
    };
    const serialized = JSON.stringify(settings);
    if (serialized === lastPersistedJsonRef.current) return;
    const timer = window.setTimeout(() => {
      lastPersistedJsonRef.current = serialized;
      invoke("save_user_settings", { settings }).catch(() => {});
    }, 300);
    return () => window.clearTimeout(timer);
  }, [
    paperTheme,
    zoom,
    typewriterMode,
    language,
    defaultWatermark,
    spellcheckEnabled,
    spellcheckLanguage,
    customDictionary,
    uiTheme,
    defaultTemplateId,
    customPresets,
    showNavigator,
    showTagHighlights,
    inspectorTab,
    defaultEmbedUnicodePdf,
    defaultBatchWatermarkTemplate,
  ]);

  return {
    zoom,
    setZoom,
    uiTheme,
    setUiTheme,
    typewriterMode,
    setTypewriterMode,
    paperTheme,
    setPaperTheme,
    language,
    setLanguage,
    defaultWatermark,
    setDefaultWatermark,
    spellcheckAvailable,
    spellcheckEnabled,
    setSpellcheckEnabled,
    spellcheckLanguage,
    setSpellcheckLanguage,
    customDictionary,
    setCustomDictionary,
    defaultTemplateId,
    setDefaultTemplateId,
    customPresets,
    setCustomPresets,
    showNavigator,
    setShowNavigator,
    showTagHighlights,
    setShowTagHighlights,
    inspectorTab,
    setInspectorTab,
    defaultEmbedUnicodePdf,
    setDefaultEmbedUnicodePdf,
    defaultBatchWatermarkTemplate,
    setDefaultBatchWatermarkTemplate,
  };
}
