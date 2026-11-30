import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { PaperTheme } from "../components/PageEditor";
import type { UiLanguage, UiTheme, UserSettings } from "../types";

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
  const settingsLoadedRef = useRef(false);

  useEffect(() => {
    invoke<boolean>("spellcheck_available_cmd")
      .then((avail) => {
        setSpellcheckAvailable(avail);
        if (!avail) {
          setSpellcheckEnabled(false);
        }
      })
      .catch(() => {});

    invoke<UserSettings>("load_user_settings")
      .then((s) => {
        if (s.paper_theme === "white" || s.paper_theme === "warm" || s.paper_theme === "night") {
          setPaperTheme(s.paper_theme);
        }
        if (typeof s.zoom === "number" && s.zoom >= 0.6 && s.zoom <= 1.6) {
          setZoom(s.zoom);
        }
        setTypewriterMode(!!s.typewriter_mode);
        if (s.language === "it" || s.language === "en") {
          setLanguage(s.language);
        }
        if (typeof s.default_watermark === "string") {
          setDefaultWatermark(s.default_watermark);
        }
        if (typeof s.spellcheck_enabled === "boolean") {
          setSpellcheckEnabled(s.spellcheck_enabled);
        }
        if (typeof s.spellcheck_language === "string" && s.spellcheck_language.trim()) {
          setSpellcheckLanguage(s.spellcheck_language);
        }
        if (Array.isArray(s.custom_dictionary)) {
          setCustomDictionary(s.custom_dictionary);
        }
        if (s.ui_theme === "dark" || s.ui_theme === "light") {
          setUiTheme(s.ui_theme);
        }
        settingsLoadedRef.current = true;
      })
      .catch(() => {
        settingsLoadedRef.current = true;
      });
  }, []);

  // Apply Dark / Light UI theme cleanly to document root
  useEffect(() => {
    document.documentElement.dataset.theme = uiTheme;
  }, [uiTheme]);

  // Persist user settings automatically on change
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
    };
    invoke("save_user_settings", { settings }).catch(() => {});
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
  };
}
