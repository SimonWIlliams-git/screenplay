use screenplay_core::model::{ContentBlock, Document};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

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

fn base_whitelist() -> &'static HashSet<String> {
    static BASE: OnceLock<HashSet<String>> = OnceLock::new();
    BASE.get_or_init(|| {
        SCREENPLAY_WHITELIST
            .iter()
            .map(|w| w.to_lowercase())
            .collect()
    })
}

pub fn build_extra_whitelist(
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

fn is_whitelisted_word(word: &str, extra_wl: &HashSet<String>) -> bool {
    let norm = normalize_word(word);
    norm.len() <= 1
        || norm.chars().all(|c| c.is_ascii_digit())
        || base_whitelist().contains(&norm)
        || extra_wl.contains(&norm)
}

fn sort_languages(langs: &mut [String]) {
    langs.sort_by(|a, b| {
        let rank = |s: &str| match s.to_lowercase().replace('_', "-").as_str() {
            "en-us" => 0,
            "en-gb" => 1,
            "it-it" => 2,
            _ => 3,
        };
        rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
    });
}

fn resolve_lang_tag(langs: &[String], requested: &str) -> Option<String> {
    if langs.is_empty() {
        return None;
    }
    let req = match requested.trim().to_lowercase().replace('_', "-").as_str() {
        "it" | "it-it" => "it-IT",
        "en" | "en-us" => "en-US",
        "en-gb" => "en-GB",
        "fr" | "fr-fr" => "fr-FR",
        "es" | "es-es" => "es-ES",
        "de" | "de-de" => "de-DE",
        "pt" | "pt-pt" => "pt-PT",
        "pt-br" => "pt-BR",
        _ => requested.trim(),
    };
    if let Some(exact) = langs
        .iter()
        .find(|l| l.replace('_', "-").eq_ignore_ascii_case(req))
    {
        return Some(exact.clone());
    }
    let prefix = req.split(['-', '_']).next().unwrap_or(req).to_lowercase();
    if let Some(pref) = langs.iter().find(|l| {
        let lower = l.to_lowercase();
        lower == prefix
            || lower.starts_with(&format!("{}-", prefix))
            || lower.starts_with(&format!("{}_", prefix))
    }) {
        return Some(pref.clone());
    }
    langs.first().cloned()
}

/// Convert a 0-based Unicode scalar (`char`) index in `text` to a UTF-16 code unit offset.
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn char_offset_to_utf16(text: &str, char_idx: usize) -> usize {
    text.chars().take(char_idx).map(char::len_utf16).sum()
}

/// Parse one line from `hunspell -a` / `aspell -a` pipe protocol (`& word count offset: sug1, sug2`
/// or `# word offset`) into `(word, char_offset, suggestions)`.
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn parse_ispell_pipe_line(line: &str, max_suggestions: usize) -> Option<(String, usize, Vec<String>)> {
    if let Some(rest) = line.strip_prefix("& ") {
        let (head, tail) = rest.split_once(": ")?;
        let mut parts = head.split_whitespace();
        let word = parts.next()?.to_string();
        let _count = parts.next()?;
        let offset = parts.next()?.parse::<usize>().ok()?;
        let suggestions: Vec<String> = if max_suggestions > 0 {
            tail.split(", ")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .take(max_suggestions)
                .collect()
        } else {
            Vec::new()
        };
        return Some((word, offset, suggestions));
    }
    if let Some(rest) = line.strip_prefix("# ") {
        let mut parts = rest.split_whitespace();
        let word = parts.next()?.to_string();
        let offset = parts.next()?.parse::<usize>().ok()?;
        return Some((word, offset, Vec::new()));
    }
    None
}

// ============================================================================
// WINDOWS BACKEND: Native ISpellCheckerFactory on a persistent STA COM thread
// ============================================================================
#[cfg(windows)]
mod platform_impl {
    use super::*;
    use std::collections::HashMap;
    use std::sync::mpsc;
    use windows::Win32::Globalization::{
        ISpellChecker, ISpellCheckerFactory, ISpellingError, SpellCheckerFactory,
        CORRECTIVE_ACTION_REPLACE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, IEnumString, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows_core::{HSTRING, PCWSTR, PWSTR};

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
        sort_languages(&mut langs);
        langs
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
        let htext = HSTRING::from(text);
        let utf16: &[u16] = &htext;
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
            if is_whitelisted_word(&word, extra_wl) {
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
            extra_wl: Arc<HashSet<String>>,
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
                                extra_wl,
                                max_suggestions,
                                reply,
                            } => {
                                let out = if let Some(checker) =
                                    get_checker(&factory, &langs, &mut checker_cache, &lang)
                                {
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
        extra_wl: Arc<HashSet<String>>,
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
                extra_wl,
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

// ============================================================================
// MACOS BACKEND: Native AppKit NSSpellChecker via Objective-C runtime FFI
// ============================================================================
#[cfg(target_os = "macos")]
mod platform_impl {
    use super::*;
    use std::ffi::{c_char, c_void, CStr, CString};

    type ObjcId = *mut c_void;
    type ObjcClass = *mut c_void;
    type ObjcSel = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSRange {
        location: usize,
        length: usize,
    }

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> ObjcClass;
        fn sel_registerName(name: *const c_char) -> ObjcSel;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }

    struct AutoreleasePool(*mut c_void);
    impl AutoreleasePool {
        fn new() -> Self {
            Self(unsafe { objc_autoreleasePoolPush() })
        }
    }
    impl Drop for AutoreleasePool {
        fn drop(&mut self) {
            unsafe { objc_autoreleasePoolPop(self.0) };
        }
    }

    unsafe fn get_class(name: &CStr) -> ObjcClass {
        unsafe { objc_getClass(name.as_ptr()) }
    }

    unsafe fn get_sel(name: &CStr) -> ObjcSel {
        unsafe { sel_registerName(name.as_ptr()) }
    }

    unsafe fn nsstring_from_str(s: &str) -> ObjcId {
        type SendFn = unsafe extern "C" fn(ObjcClass, ObjcSel, *const c_char) -> ObjcId;
        let sanitized = s.replace('\0', " ");
        let Ok(cstr) = CString::new(sanitized) else {
            return std::ptr::null_mut();
        };
        let cls = unsafe { get_class(c"NSString") };
        if cls.is_null() {
            return std::ptr::null_mut();
        }
        let sel = unsafe { get_sel(c"stringWithUTF8String:") };
        let send = unsafe { std::mem::transmute::<*const (), SendFn>(objc_msgSend as *const ()) };
        unsafe { send(cls, sel, cstr.as_ptr()) }
    }

    unsafe fn nsstring_to_string(obj: ObjcId) -> Option<String> {
        type SendFn = unsafe extern "C" fn(ObjcId, ObjcSel) -> *const c_char;
        if obj.is_null() {
            return None;
        }
        let sel = unsafe { get_sel(c"UTF8String") };
        let send = unsafe { std::mem::transmute::<*const (), SendFn>(objc_msgSend as *const ()) };
        let ptr = unsafe { send(obj, sel) };
        if ptr.is_null() {
            return None;
        }
        Some(unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned())
    }

    unsafe fn nsarray_to_strings(arr: ObjcId, limit: usize) -> Vec<String> {
        type CountFn = unsafe extern "C" fn(ObjcId, ObjcSel) -> usize;
        type ObjAtFn = unsafe extern "C" fn(ObjcId, ObjcSel, usize) -> ObjcId;
        if arr.is_null() {
            return Vec::new();
        }
        let count_sel = unsafe { get_sel(c"count") };
        let get_count =
            unsafe { std::mem::transmute::<*const (), CountFn>(objc_msgSend as *const ()) };
        let obj_sel = unsafe { get_sel(c"objectAtIndex:") };
        let obj_at =
            unsafe { std::mem::transmute::<*const (), ObjAtFn>(objc_msgSend as *const ()) };

        let n = unsafe { get_count(arr, count_sel) }.min(limit);
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let item = unsafe { obj_at(arr, obj_sel, i) };
            if let Some(s) = unsafe { nsstring_to_string(item) } {
                if !s.is_empty() && !out.contains(&s) {
                    out.push(s);
                }
            }
        }
        out
    }

    unsafe fn shared_spell_checker() -> ObjcId {
        type SendFn = unsafe extern "C" fn(ObjcClass, ObjcSel) -> ObjcId;
        let cls = unsafe { get_class(c"NSSpellChecker") };
        if cls.is_null() {
            return std::ptr::null_mut();
        }
        let sel = unsafe { get_sel(c"sharedSpellChecker") };
        let send = unsafe { std::mem::transmute::<*const (), SendFn>(objc_msgSend as *const ()) };
        unsafe { send(cls, sel) }
    }

    fn macos_checker_lock() -> &'static std::sync::Mutex<()> {
        static LOCK: OnceLock<std::sync::Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| std::sync::Mutex::new(()))
    }

    fn raw_macos_languages() -> Vec<String> {
        static CACHED_LANGS: OnceLock<Vec<String>> = OnceLock::new();
        CACHED_LANGS
            .get_or_init(|| {
                type SendFn = unsafe extern "C" fn(ObjcId, ObjcSel) -> ObjcId;
                let _guard = macos_checker_lock().lock().ok();
                let _pool = AutoreleasePool::new();
                unsafe {
                    let checker = shared_spell_checker();
                    if checker.is_null() {
                        return Vec::new();
                    }
                    let sel = get_sel(c"availableLanguages");
                    let send =
                        std::mem::transmute::<*const (), SendFn>(objc_msgSend as *const ());
                    let arr = send(checker, sel);
                    let mut langs = nsarray_to_strings(arr, 64);
                    sort_languages(&mut langs);
                    langs
                }
            })
            .clone()
    }

    fn check_with_macos(
        text: &str,
        lang: &str,
        extra_wl: &HashSet<String>,
        max_suggestions: usize,
    ) -> Vec<SpellIssue> {
        type CheckFn = unsafe extern "C" fn(
            ObjcId,
            ObjcSel,
            ObjcId,
            isize,
            ObjcId,
            bool,
            isize,
            *mut isize,
        ) -> NSRange;
        type GuessFn =
            unsafe extern "C" fn(ObjcId, ObjcSel, NSRange, ObjcId, ObjcId, isize) -> ObjcId;
        if text.trim().is_empty() {
            return Vec::new();
        }
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let available = raw_macos_languages();
        let chosen_lang = resolve_lang_tag(&available, lang);
        let _guard = macos_checker_lock().lock().ok();
        let _pool = AutoreleasePool::new();

        unsafe {
            let checker = shared_spell_checker();
            if checker.is_null() {
                return Vec::new();
            }
            let ns_text = nsstring_from_str(text);
            if ns_text.is_null() {
                return Vec::new();
            }
            let ns_lang = if let Some(l) = chosen_lang.as_deref() {
                nsstring_from_str(l)
            } else {
                std::ptr::null_mut()
            };

            let check_sel = get_sel(c"checkSpellingOfString:startingAt:language:wrap:inSpellDocumentWithTag:wordCount:");
            let check_fn = std::mem::transmute::<*const (), CheckFn>(objc_msgSend as *const ());

            let guess_sel = get_sel(c"guessesForWordRange:inString:language:inSpellDocumentWithTag:");
            let guess_fn = std::mem::transmute::<*const (), GuessFn>(objc_msgSend as *const ());

            let mut issues = Vec::new();
            let mut cursor: usize = 0;
            while cursor < utf16.len() {
                let mut word_count: isize = 0;
                let range = check_fn(
                    checker,
                    check_sel,
                    ns_text,
                    cursor as isize,
                    ns_lang,
                    false,
                    0,
                    &mut word_count,
                );
                // NSNotFound on 64-bit macOS is NSIntegerMax (isize::MAX as usize), not usize::MAX
                if range.location == isize::MAX as usize
                    || range.location == usize::MAX
                    || range.length == 0
                    || range.location < cursor
                    || range
                        .location
                        .checked_add(range.length)
                        .is_none_or(|end| end > utf16.len())
                {
                    break;
                }
                cursor = range.location + range.length;
                if range.length <= 1 {
                    continue;
                }
                let word = String::from_utf16_lossy(&utf16[range.location..cursor]);
                if is_whitelisted_word(&word, extra_wl) {
                    continue;
                }
                let suggestions = if max_suggestions > 0 {
                    let arr = guess_fn(checker, guess_sel, range, ns_text, ns_lang, 0);
                    nsarray_to_strings(arr, max_suggestions)
                } else {
                    Vec::new()
                };
                issues.push(SpellIssue {
                    start: range.location,
                    length: range.length,
                    word,
                    suggestions,
                });
            }
            issues
        }
    }

    pub fn is_available() -> bool {
        let _pool = AutoreleasePool::new();
        unsafe { !shared_spell_checker().is_null() }
    }

    pub fn supported_languages() -> Vec<String> {
        let langs: Vec<String> = raw_macos_languages()
            .into_iter()
            .map(|l| l.replace('_', "-"))
            .collect();
        if langs.is_empty() {
            vec!["en-US".to_string(), "it-IT".to_string()]
        } else {
            langs
        }
    }

    pub fn check_text(
        text: &str,
        lang: &str,
        extra_wl: Arc<HashSet<String>>,
        max_suggestions: usize,
    ) -> Vec<SpellIssue> {
        check_with_macos(text, lang, &extra_wl, max_suggestions)
    }

    pub fn check_document(
        doc: Arc<Document>,
        lang: &str,
        custom_words: &[String],
    ) -> Vec<ScriptSpellIssue> {
        let extra_wl = build_extra_whitelist(custom_words, &[], Some(&doc));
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
                for iss in check_with_macos(&txt, lang, &extra_wl, 5) {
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

// ============================================================================
// LINUX / UNIX BACKEND: Persistent hunspell / aspell pipe-mode worker
// ============================================================================
#[cfg(all(unix, not(target_os = "macos")))]
mod platform_impl {
    use super::*;
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
    use std::sync::mpsc;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum BackendKind {
        Hunspell,
        Aspell,
    }

    fn detect_backend() -> Option<(BackendKind, Vec<String>, HashMap<String, String>)> {
        static DETECTED: OnceLock<Option<(BackendKind, Vec<String>, HashMap<String, String>)>> =
            OnceLock::new();
        DETECTED
            .get_or_init(|| {
                if let Ok(out) = Command::new("hunspell").arg("-D").output() {
                    let combined = format!(
                        "{}\n{}",
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    );
                    let mut langs = Vec::new();
                    let mut raw_map = HashMap::new();
                    let mut in_available = false;
                    for line in combined.lines() {
                        let trimmed = line.trim();
                        if trimmed.starts_with("AVAILABLE DICTIONARIES") {
                            in_available = true;
                            continue;
                        }
                        if trimmed.starts_with("LOADED DICTIONARY")
                            || trimmed.starts_with("Can't ")
                            || trimmed.starts_with("error:")
                        {
                            in_available = false;
                            continue;
                        }
                        if in_available && !trimmed.is_empty() && !trimmed.contains(' ') {
                            if let Some(stem) = std::path::Path::new(trimmed)
                                .file_name()
                                .and_then(|s| s.to_str())
                            {
                                if stem
                                    .chars()
                                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                                {
                                    let tag = stem.replace('_', "-");
                                    if !tag.is_empty() && !langs.contains(&tag) {
                                        langs.push(tag.clone());
                                        raw_map.insert(tag, stem.to_string());
                                    }
                                }
                            }
                        }
                    }
                    if !langs.is_empty() {
                        sort_languages(&mut langs);
                        return Some((BackendKind::Hunspell, langs, raw_map));
                    }
                }
                if let Ok(out) = Command::new("aspell").args(["dump", "dicts"]).output() {
                    if out.status.success() {
                        let mut langs = Vec::new();
                        let mut raw_map = HashMap::new();
                        for line in String::from_utf8_lossy(&out.stdout).lines() {
                            let raw = line.trim();
                            let tag = raw.replace('_', "-");
                            if !tag.is_empty()
                                && (!tag.contains('-') || tag.len() == 5)
                                && !langs.contains(&tag)
                            {
                                langs.push(tag.clone());
                                raw_map.insert(tag, raw.to_string());
                            }
                        }
                        if !langs.is_empty() {
                            sort_languages(&mut langs);
                            return Some((BackendKind::Aspell, langs, raw_map));
                        }
                    }
                }
                None
            })
            .clone()
    }

    struct PipeSession {
        child: Child,
        stdin: ChildStdin,
        stdout: BufReader<ChildStdout>,
    }

    impl Drop for PipeSession {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    impl PipeSession {
        fn spawn(kind: BackendKind, raw_dict: &str) -> Option<Self> {
            if raw_dict.is_empty()
                || raw_dict.len() > 48
                || !raw_dict
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return None;
            }
            let mut cmd = match kind {
                BackendKind::Hunspell => {
                    let mut c = Command::new("hunspell");
                    c.args(["-a", "-i", "UTF-8", "-d", raw_dict]);
                    c
                }
                BackendKind::Aspell => {
                    let mut c = Command::new("aspell");
                    c.args(["-a", "--encoding=utf-8", "--dont-byte-offsets", "-l", raw_dict]);
                    c
                }
            };
            let mut child = cmd
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let stdin = child.stdin.take()?;
            let mut stdout = BufReader::new(child.stdout.take()?);
            // Consume initial version banner line (e.g. `@(#) International Ispell Version...`)
            let mut banner = String::new();
            if stdout.read_line(&mut banner).is_err() || banner.is_empty() {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Some(Self {
                child,
                stdin,
                stdout,
            })
        }

        fn check_line(
            &mut self,
            text: &str,
            extra_wl: &HashSet<String>,
            max_suggestions: usize,
        ) -> Result<Vec<SpellIssue>, ()> {
            let single_line = text.replace(['\r', '\n', '\0'], " ");
            if writeln!(self.stdin, "^{}", single_line).is_err() || self.stdin.flush().is_err() {
                return Err(());
            }
            let mut issues = Vec::new();
            let mut buf = String::new();
            loop {
                buf.clear();
                let n = self.stdout.read_line(&mut buf).map_err(|_| ())?;
                if n == 0 {
                    return Err(());
                }
                let trimmed = buf.trim_end_matches(['\r', '\n']);
                if trimmed.is_empty() {
                    break;
                }
                if let Some((word, raw_offset, suggestions)) =
                    parse_ispell_pipe_line(trimmed, max_suggestions)
                {
                    if is_whitelisted_word(&word, extra_wl) {
                        continue;
                    }
                    // Leading `^` adds 1 to Ispell's reported offset; verify whether backend reported char or byte offset
                    let raw_idx = raw_offset.saturating_sub(1);
                    let start = if single_line
                        .char_indices()
                        .nth(raw_idx)
                        .map(|(b, _)| single_line[b..].starts_with(&word))
                        .unwrap_or(false)
                    {
                        char_offset_to_utf16(&single_line, raw_idx)
                    } else if single_line.is_char_boundary(raw_idx)
                        && single_line[raw_idx..].starts_with(&word)
                    {
                        single_line[..raw_idx].encode_utf16().count()
                    } else {
                        char_offset_to_utf16(&single_line, raw_idx)
                    };
                    let length = word.encode_utf16().count();
                    if length > 1 {
                        issues.push(SpellIssue {
                            start,
                            length,
                            word,
                            suggestions,
                        });
                    }
                }
            }
            Ok(issues)
        }
    }

    enum WorkerReq {
        CheckText {
            text: String,
            lang: String,
            extra_wl: Arc<HashSet<String>>,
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

    fn worker_tx() -> &'static mpsc::Sender<WorkerReq> {
        static WORKER: OnceLock<mpsc::Sender<WorkerReq>> = OnceLock::new();
        WORKER.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<WorkerReq>();
            let _ = std::thread::Builder::new()
                .name("screenplay-spellcheck-unix".to_string())
                .spawn(move || {
                    let mut sessions: HashMap<String, PipeSession> = HashMap::new();
                    while let Ok(req) = rx.recv() {
                        let Some((kind, langs, raw_map)) = detect_backend() else {
                            match req {
                                WorkerReq::CheckText { reply, .. } => {
                                    let _ = reply.send(Vec::new());
                                }
                                WorkerReq::CheckDocument { reply, .. } => {
                                    let _ = reply.send(Vec::new());
                                }
                            }
                            continue;
                        };
                        match req {
                            WorkerReq::CheckText {
                                text,
                                lang,
                                extra_wl,
                                max_suggestions,
                                reply,
                            } => {
                                let chosen = resolve_lang_tag(&langs, &lang)
                                    .unwrap_or_else(|| "en-US".to_string());
                                let raw_dict = raw_map
                                    .get(&chosen)
                                    .cloned()
                                    .unwrap_or_else(|| chosen.replace('-', "_"));
                                let mut out = Vec::new();
                                if !sessions.contains_key(&chosen) {
                                    if let Some(s) = PipeSession::spawn(kind, &raw_dict) {
                                        sessions.insert(chosen.clone(), s);
                                    }
                                }
                                if let Some(sess) = sessions.get_mut(&chosen) {
                                    match sess.check_line(&text, &extra_wl, max_suggestions) {
                                        Ok(v) => out = v,
                                        Err(()) => {
                                            sessions.remove(&chosen);
                                        }
                                    }
                                }
                                let _ = reply.send(out);
                            }
                            WorkerReq::CheckDocument {
                                doc,
                                lang,
                                custom_words,
                                reply,
                            } => {
                                let chosen = resolve_lang_tag(&langs, &lang)
                                    .unwrap_or_else(|| "en-US".to_string());
                                let raw_dict = raw_map
                                    .get(&chosen)
                                    .cloned()
                                    .unwrap_or_else(|| chosen.replace('-', "_"));
                                let extra_wl =
                                    build_extra_whitelist(&custom_words, &[], Some(&doc));
                                let mut results = Vec::new();
                                if !sessions.contains_key(&chosen) {
                                    if let Some(s) = PipeSession::spawn(kind, &raw_dict) {
                                        sessions.insert(chosen.clone(), s);
                                    }
                                }
                                if let Some(sess) = sessions.get_mut(&chosen) {
                                    for (block_idx, blk) in doc.blocks.iter().enumerate() {
                                        if results.len() >= 300 {
                                            break;
                                        }
                                        if let ContentBlock::Paragraph(p) = blk {
                                            let txt = p.plain_text();
                                            if txt.trim().is_empty() {
                                                continue;
                                            }
                                            match sess.check_line(&txt, &extra_wl, 5) {
                                                Ok(issues) => {
                                                    for iss in issues {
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
                                                Err(()) => {
                                                    sessions.remove(&chosen);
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
        detect_backend().is_some()
    }

    pub fn supported_languages() -> Vec<String> {
        detect_backend().map(|(_, l, _)| l).unwrap_or_default()
    }

    pub fn check_text(
        text: &str,
        lang: &str,
        extra_wl: Arc<HashSet<String>>,
        max_suggestions: usize,
    ) -> Vec<SpellIssue> {
        if !is_available() || text.trim().is_empty() {
            return Vec::new();
        }
        let (reply, rx) = mpsc::sync_channel(1);
        if worker_tx()
            .send(WorkerReq::CheckText {
                text: text.to_string(),
                lang: lang.to_string(),
                extra_wl,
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
        if !is_available() {
            return Vec::new();
        }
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

pub use platform_impl::{check_document, check_text, is_available, supported_languages};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ispell_pipe_parser_and_utf16_offsets_work() {
        let (word, off, sugs) =
            parse_ispell_pipe_line("& teh 3 5: the, ten, tea", 2).expect("parse & line");
        assert_eq!(word, "teh");
        assert_eq!(off, 5);
        assert_eq!(sugs, vec!["the", "ten"]);

        let (word2, off2, sugs2) =
            parse_ispell_pipe_line("# xyzzyq 12", 5).expect("parse # line");
        assert_eq!(word2, "xyzzyq");
        assert_eq!(off2, 12);
        assert!(sugs2.is_empty());

        // Emoji takes 2 UTF-16 code units
        assert_eq!(char_offset_to_utf16("🎬 hello", 2), 3);
    }
}
