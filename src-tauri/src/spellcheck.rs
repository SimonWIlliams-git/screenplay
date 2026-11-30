use screenplay_core::model::Document;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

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

#[cfg(windows)]
mod platform_impl {
    use super::*;
    use screenplay_core::model::ContentBlock;
    use std::collections::{HashMap, HashSet};
    use std::sync::{mpsc, OnceLock};
    use windows::Win32::Globalization::{
        ISpellChecker, ISpellCheckerFactory, ISpellingError, SpellCheckerFactory,
        CORRECTIVE_ACTION_REPLACE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, IEnumString, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows_core::{HSTRING, PCWSTR, PWSTR};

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

    fn base_whitelist() -> &'static HashSet<String> {
        static BASE: OnceLock<HashSet<String>> = OnceLock::new();
        BASE.get_or_init(|| {
            SCREENPLAY_WHITELIST
                .iter()
                .map(|w| w.to_lowercase())
                .collect()
        })
    }

    fn build_extra_whitelist(
        custom_words: &[String],
        extra_ignore: &[String],
        doc: Option<&Document>,
    ) -> HashSet<String> {
        let mut set: HashSet<String> = HashSet::new();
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

    fn list_languages_from_factory(factory: &ISpellCheckerFactory) -> Vec<String> {
        let Ok(en) = (unsafe { factory.SupportedLanguages() }) else {
            return Vec::new();
        };
        let mut langs = drain_enum_string(&en, 64);
        langs.sort_by(|a, b| {
            let rank = |s: &str| match s.to_lowercase().as_str() {
                "en-us" => 0,
                "en-gb" => 1,
                "it-it" => 2,
                _ => 3,
            };
            rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
        });
        langs
    }

    fn resolve_lang_tag(langs: &[String], requested: &str) -> Option<String> {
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

    fn check_with_checker(
        checker: &ISpellChecker,
        text: &str,
        extra_wl: &HashSet<String>,
        max_suggestions: usize,
    ) -> Vec<SpellIssue> {
        if text.trim().is_empty() {
            return Vec::new();
        }
        let base_wl = base_whitelist();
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
                || base_wl.contains(&norm)
                || extra_wl.contains(&norm)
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

    enum WorkerReq {
        SupportedLanguages(mpsc::SyncSender<Vec<String>>),
        CheckText {
            text: String,
            lang: String,
            custom_words: Vec<String>,
            extra_ignore: Vec<String>,
            max_suggestions: usize,
            reply: mpsc::SyncSender<Vec<SpellIssue>>,
        },
        CheckDocument {
            doc: Arc<Document>,
            lang: String,
            custom_words: Vec<String>,
            reply: mpsc::SyncSender<Vec<ScriptSpellIssue>>,
        },
    }

    /// Persistent STA COM worker thread: initializes COM + `ISpellCheckerFactory` once,
    /// caches OS supported languages once, and reuses `ISpellChecker` instances per language.
    fn worker_tx() -> &'static mpsc::Sender<WorkerReq> {
        static WORKER: OnceLock<mpsc::Sender<WorkerReq>> = OnceLock::new();
        WORKER.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<WorkerReq>();
            let _ = std::thread::Builder::new()
                .name("screenplay-spellcheck-sta".to_string())
                .spawn(move || {
                    unsafe {
                        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                    }
                    let factory: Option<ISpellCheckerFactory> = unsafe {
                        CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)
                    }
                    .ok();
                    let langs: Vec<String> = factory
                        .as_ref()
                        .map(list_languages_from_factory)
                        .unwrap_or_default();
                    let mut checker_cache: HashMap<String, ISpellChecker> = HashMap::new();

                    let get_checker = |factory: &Option<ISpellCheckerFactory>,
                                       langs: &[String],
                                       cache: &mut HashMap<String, ISpellChecker>,
                                       requested: &str|
                     -> Option<ISpellChecker> {
                        let tag = resolve_lang_tag(langs, requested)?;
                        if let Some(existing) = cache.get(&tag) {
                            return Some(existing.clone());
                        }
                        let fac = factory.as_ref()?;
                        let htag = HSTRING::from(tag.as_str());
                        let created =
                            unsafe { fac.CreateSpellChecker(PCWSTR(htag.as_ptr())) }.ok()?;
                        cache.insert(tag, created.clone());
                        Some(created)
                    };

                    while let Ok(req) = rx.recv() {
                        match req {
                            WorkerReq::SupportedLanguages(reply) => {
                                let out = if langs.is_empty() {
                                    vec!["en-US".to_string(), "it-IT".to_string()]
                                } else {
                                    langs.clone()
                                };
                                let _ = reply.send(out);
                            }
                            WorkerReq::CheckText {
                                text,
                                lang,
                                custom_words,
                                extra_ignore,
                                max_suggestions,
                                reply,
                            } => {
                                let out = if let Some(checker) =
                                    get_checker(&factory, &langs, &mut checker_cache, &lang)
                                {
                                    let extra_wl =
                                        build_extra_whitelist(&custom_words, &extra_ignore, None);
                                    check_with_checker(&checker, &text, &extra_wl, max_suggestions)
                                } else {
                                    Vec::new()
                                };
                                let _ = reply.send(out);
                            }
                            WorkerReq::CheckDocument {
                                doc,
                                lang,
                                custom_words,
                                reply,
                            } => {
                                let mut results = Vec::new();
                                if let Some(checker) =
                                    get_checker(&factory, &langs, &mut checker_cache, &lang)
                                {
                                    let extra_wl =
                                        build_extra_whitelist(&custom_words, &[], Some(&doc));
                                    for (block_idx, blk) in doc.blocks.iter().enumerate() {
                                        if results.len() >= 300 {
                                            break;
                                        }
                                        if let ContentBlock::Paragraph(p) = blk {
                                            let txt = p.plain_text();
                                            if txt.trim().is_empty() {
                                                continue;
                                            }
                                            for iss in check_with_checker(
                                                &checker,
                                                &txt,
                                                &extra_wl,
                                                5,
                                            ) {
                                                let preview: String =
                                                    txt.chars().take(90).collect();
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
                                }
                                let _ = reply.send(results);
                            }
                        }
                    }
                });
            tx
        })
    }

    pub fn is_available() -> bool {
        true
    }

    pub fn supported_languages() -> Vec<String> {
        let (reply, rx) = mpsc::sync_channel(1);
        if worker_tx()
            .send(WorkerReq::SupportedLanguages(reply))
            .is_ok()
        {
            rx.recv()
                .unwrap_or_else(|_| vec!["en-US".to_string(), "it-IT".to_string()])
        } else {
            vec!["en-US".to_string(), "it-IT".to_string()]
        }
    }

    pub fn check_text(
        text: &str,
        lang: &str,
        custom_words: &[String],
        extra_ignore: &[String],
        max_suggestions: usize,
    ) -> Vec<SpellIssue> {
        if text.trim().is_empty() {
            return Vec::new();
        }
        let (reply, rx) = mpsc::sync_channel(1);
        if worker_tx()
            .send(WorkerReq::CheckText {
                text: text.to_string(),
                lang: lang.to_string(),
                custom_words: custom_words.to_vec(),
                extra_ignore: extra_ignore.to_vec(),
                max_suggestions,
                reply,
            })
            .is_ok()
        {
            rx.recv().unwrap_or_default()
        } else {
            Vec::new()
        }
    }

    pub fn check_document(
        doc: Arc<Document>,
        lang: &str,
        custom_words: &[String],
    ) -> Vec<ScriptSpellIssue> {
        let (reply, rx) = mpsc::sync_channel(1);
        if worker_tx()
            .send(WorkerReq::CheckDocument {
                doc,
                lang: lang.to_string(),
                custom_words: custom_words.to_vec(),
                reply,
            })
            .is_ok()
        {
            rx.recv().unwrap_or_default()
        } else {
            Vec::new()
        }
    }
}

#[cfg(not(windows))]
mod platform_impl {
    use super::*;

    pub fn is_available() -> bool {
        false
    }

    pub fn supported_languages() -> Vec<String> {
        Vec::new()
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
        _doc: Arc<Document>,
        _lang: &str,
        _custom_words: &[String],
    ) -> Vec<ScriptSpellIssue> {
        Vec::new()
    }
}

pub use platform_impl::{check_document, check_text, is_available, supported_languages};
