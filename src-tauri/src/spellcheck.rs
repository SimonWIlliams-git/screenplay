use screenplay_core::model::{ContentBlock, Document};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpellIssue {
    pub start: usize,
    pub length: usize,
    pub word: String,
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptSpellIssue {
    pub block_index: usize,
    pub start: usize,
    pub length: usize,
    pub word: String,
    pub context: String,
    pub suggestions: Vec<String>,
}

const SCREENPLAY_WHITELIST: &[&str] = &[
    "INT", "EXT", "CONT'D", "CONTD", "V.O", "VO", "O.S", "OS", "O.C", "OC",
    "POV", "SFX", "VFX", "B.G", "BG", "F.G", "FG", "EST", "I/E", "PRE-LAP",
    "MOS", "ECU", "MCU", "CU", "WS", "LS", "OTS", "INTERCUT", "MONTAGE",
    "CHYRON", "SUPER", "TITLE", "FLASHBACK", "SMASH", "DISSOLVE", "FADE",
];

fn normalize_word(w: &str) -> String {
    w.trim()
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’')
        .to_lowercase()
}

fn build_whitelist(
    custom_words: &[String],
    extra_ignore: &[String],
    doc: Option<&Document>,
) -> HashSet<String> {
    let mut set: HashSet<String> = HashSet::new();
    for &w in SCREENPLAY_WHITELIST {
        set.insert(w.to_lowercase());
    }
    for w in custom_words {
        let n = normalize_word(w);
        if !n.is_empty() {
            set.insert(n);
        }
    }
    for w in extra_ignore {
        for tok in w.split(|c: char| !c.is_alphabetic() && c != '\'' && c != '’') {
            let n = normalize_word(tok);
            if n.len() >= 2 {
                set.insert(n);
            }
        }
    }
    if let Some(d) = doc {
        for c in &d.smart_type.characters {
            for tok in c.split(|ch: char| !ch.is_alphabetic() && ch != '\'' && ch != '’') {
                let n = normalize_word(tok);
                if n.len() >= 2 {
                    set.insert(n);
                }
            }
        }
        for l in &d.smart_type.locations {
            for tok in l.split(|ch: char| !ch.is_alphabetic() && ch != '\'' && ch != '’') {
                let n = normalize_word(tok);
                if n.len() >= 2 {
                    set.insert(n);
                }
            }
        }
    }
    set
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use windows::Win32::Globalization::{
        ISpellChecker, ISpellCheckerFactory, ISpellingError, SpellCheckerFactory,
        CORRECTIVE_ACTION_REPLACE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, IEnumString, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows_core::{HSTRING, PCWSTR, PWSTR};

    fn ensure_com() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
    }

    fn drain_enum_string(en: &IEnumString, limit: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut buf = [PWSTR::null(); 1];
        let mut fetched = 0u32;
        while out.len() < limit {
            let hr = unsafe { en.Next(&mut buf, Some(&mut fetched)) };
            if hr.is_err() || fetched == 0 {
                break;
            }
            if !buf[0].is_null() {
                if let Ok(s) = unsafe { buf[0].to_string() } {
                    if !s.is_empty() && !out.contains(&s) {
                        out.push(s);
                    }
                }
                unsafe { CoTaskMemFree(Some(buf[0].0 as *const _)) };
                buf[0] = PWSTR::null();
            }
        }
        out
    }

    fn resolve_lang_tag(factory: &ISpellCheckerFactory, requested: &str) -> Option<String> {
        let langs = list_languages_from_factory(factory);
        if langs.is_empty() {
            return None;
        }
        let req = match requested.trim().to_lowercase().as_str() {
            "it" | "it-it" => "it-IT",
            "en" | "en-us" => "en-US",
            "en-gb" => "en-GB",
            "fr" | "fr-fr" => "fr-FR",
            "es" | "es-es" => "es-ES",
            "de" | "de-de" => "de-DE",
            _ => requested.trim(),
        };
        if let Some(exact) = langs.iter().find(|l| l.eq_ignore_ascii_case(req)) {
            return Some(exact.clone());
        }
        let prefix = req.split('-').next().unwrap_or(req);
        if let Some(pref) = langs
            .iter()
            .find(|l| l.to_lowercase().starts_with(&prefix.to_lowercase()))
        {
            return Some(pref.clone());
        }
        langs.first().cloned()
    }

    fn list_languages_from_factory(factory: &ISpellCheckerFactory) -> Vec<String> {
        let Ok(en) = (unsafe { factory.SupportedLanguages() }) else {
            return Vec::new();
        };
        let mut langs = drain_enum_string(&en, 64);
        langs.sort_by(|a, b| {
            let rank = |s: &str| match s.to_lowercase().as_str() {
                "it-it" => 0,
                "en-us" => 1,
                "en-gb" => 2,
                _ => 3,
            };
            rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
        });
        langs
    }

    pub fn supported_languages() -> Vec<String> {
        ensure_com();
        let Ok(factory): windows_core::Result<ISpellCheckerFactory> =
            (unsafe { CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER) })
        else {
            return vec!["it-IT".to_string(), "en-US".to_string()];
        };
        let list = list_languages_from_factory(&factory);
        if list.is_empty() {
            vec!["it-IT".to_string(), "en-US".to_string()]
        } else {
            list
        }
    }

    fn create_checker(lang: &str) -> Option<ISpellChecker> {
        ensure_com();
        let factory: ISpellCheckerFactory =
            unsafe { CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER) }.ok()?;
        let tag = resolve_lang_tag(&factory, lang)?;
        let htag = HSTRING::from(tag);
        unsafe { factory.CreateSpellChecker(PCWSTR(htag.as_ptr())) }.ok()
    }

    fn check_with_checker(
        checker: &ISpellChecker,
        text: &str,
        whitelist: &HashSet<String>,
        max_suggestions: usize,
    ) -> Vec<SpellIssue> {
        if text.trim().is_empty() {
            return Vec::new();
        }
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let htext = HSTRING::from(text);
        let Ok(errors) = (unsafe { checker.Check(PCWSTR(htext.as_ptr())) }) else {
            return Vec::new();
        };

        let mut issues = Vec::new();
        loop {
            let mut err_opt: Option<ISpellingError> = None;
            let hr = unsafe { errors.Next(&mut err_opt) };
            if hr.0 != 0 {
                break;
            }
            let Some(err) = err_opt else { break };
            let start = unsafe { err.StartIndex() }.unwrap_or(0) as usize;
            let length = unsafe { err.Length() }.unwrap_or(0) as usize;
            if length <= 1 || start.checked_add(length).is_none_or(|end| end > utf16.len()) {
                continue;
            }
            let word = String::from_utf16_lossy(&utf16[start..start + length]);
            let norm = normalize_word(&word);
            if norm.len() <= 1
                || norm.chars().all(|c| c.is_ascii_digit())
                || whitelist.contains(&norm)
            {
                continue;
            }

            let mut suggestions = Vec::new();
            if let Ok(action) = unsafe { err.CorrectiveAction() } {
                if action == CORRECTIVE_ACTION_REPLACE {
                    if let Ok(rep) = unsafe { err.Replacement() } {
                        if !rep.is_null() {
                            if let Ok(s) = unsafe { rep.to_string() } {
                                if !s.is_empty() {
                                    suggestions.push(s);
                                }
                            }
                            unsafe { CoTaskMemFree(Some(rep.0 as *const _)) };
                        }
                    }
                }
            }

            if max_suggestions > 0 {
                let hword = HSTRING::from(word.as_str());
                if let Ok(sug_enum) = unsafe { checker.Suggest(PCWSTR(hword.as_ptr())) } {
                    for s in drain_enum_string(&sug_enum, max_suggestions) {
                        if !suggestions.contains(&s) && suggestions.len() < max_suggestions {
                            suggestions.push(s);
                        }
                    }
                }
            }

            issues.push(SpellIssue {
                start,
                length,
                word,
                suggestions,
            });
        }
        issues
    }

    pub fn check_text(
        text: &str,
        lang: &str,
        custom_words: &[String],
        extra_ignore: &[String],
        max_suggestions: usize,
    ) -> Vec<SpellIssue> {
        let Some(checker) = create_checker(lang) else {
            return Vec::new();
        };
        let whitelist = build_whitelist(custom_words, extra_ignore, None);
        check_with_checker(&checker, text, &whitelist, max_suggestions)
    }

    pub fn check_document(
        doc: &Document,
        lang: &str,
        custom_words: &[String],
    ) -> Vec<ScriptSpellIssue> {
        let Some(checker) = create_checker(lang) else {
            return Vec::new();
        };
        let whitelist = build_whitelist(custom_words, &[], Some(doc));
        let mut results = Vec::new();

        for (block_idx, blk) in doc.blocks.iter().enumerate() {
            if results.len() >= 300 {
                break;
            }
            if let ContentBlock::Paragraph(p) = blk {
                let txt = p.plain_text();
                if txt.trim().is_empty() {
                    continue;
                }
                for iss in check_with_checker(&checker, &txt, &whitelist, 5) {
                    let preview: String = txt.chars().take(90).collect();
                    results.push(ScriptSpellIssue {
                        block_index: block_idx,
                        start: iss.start,
                        length: iss.length,
                        word: iss.word,
                        context: preview,
                        suggestions: iss.suggestions,
                    });
                    if results.len() >= 300 {
                        break;
                    }
                }
            }
        }
        results
    }
}

#[cfg(not(windows))]
mod win_impl {
    use super::*;
    pub fn supported_languages() -> Vec<String> {
        vec!["it-IT".to_string(), "en-US".to_string()]
    }
    pub fn check_text(
        _text: &str,
        _lang: &str,
        _custom_words: &[String],
        _extra_ignore: &[String],
        _max_suggestions: usize,
    ) -> Vec<SpellIssue> {
        Vec::new()
    }
    pub fn check_document(
        _doc: &Document,
        _lang: &str,
        _custom_words: &[String],
    ) -> Vec<ScriptSpellIssue> {
        Vec::new()
    }
}

pub use win_impl::{check_document, check_text, supported_languages};
