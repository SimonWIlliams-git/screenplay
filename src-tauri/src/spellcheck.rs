use screenplay_core::model::{ContentBlock, Document};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dual_side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dual_para_index: Option<usize>,
    pub start: usize,
    pub length: usize,
    pub word: String,
    pub context: String,
    pub suggestions: Vec<String>,
}

fn iter_doc_paragraphs(
    doc: &Document,
) -> impl Iterator<
    Item = (
        usize,
        Option<&'static str>,
        Option<usize>,
        &screenplay_core::model::Paragraph,
    ),
> {
    doc.blocks
        .iter()
        .enumerate()
        .flat_map(|(block_idx, blk)| match blk {
            ContentBlock::Paragraph(p) => vec![(block_idx, None, None, p)].into_iter(),
            ContentBlock::DualDialogue(dd) => dd
                .left
                .iter()
                .enumerate()
                .map(|(pi, p)| (block_idx, Some("left"), Some(pi), p))
                .chain(
                    dd.right
                        .iter()
                        .enumerate()
                        .map(|(pi, p)| (block_idx, Some("right"), Some(pi), p)),
                )
                .collect::<Vec<_>>()
                .into_iter(),
        })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpellLanguageInfo {
    pub tag: String,
    pub label: String,
    pub installed: bool,
    /// `"system"`, `"downloaded"`, or `"downloadable"`
    pub source: String,
}

#[derive(Clone, Copy)]
struct CatalogEntry {
    tag: &'static str,
    label: &'static str,
    /// Exact directory name inside `https://github.com/wooorm/dictionaries/tree/main/dictionaries`
    wooorm_dir: &'static str,
}

const DICTIONARY_CATALOG: &[CatalogEntry] = &[
    CatalogEntry {
        tag: "en-US",
        label: "English (US)",
        wooorm_dir: "en",
    },
    CatalogEntry {
        tag: "en-GB",
        label: "English (UK)",
        wooorm_dir: "en-GB",
    },
    CatalogEntry {
        tag: "it-IT",
        label: "Italiano",
        wooorm_dir: "it",
    },
    CatalogEntry {
        tag: "fr-FR",
        label: "Français",
        wooorm_dir: "fr",
    },
    CatalogEntry {
        tag: "es-ES",
        label: "Español (España)",
        wooorm_dir: "es",
    },
    CatalogEntry {
        tag: "es-MX",
        label: "Español (México)",
        wooorm_dir: "es-MX",
    },
    CatalogEntry {
        tag: "es-AR",
        label: "Español (Argentina)",
        wooorm_dir: "es-AR",
    },
    CatalogEntry {
        tag: "de-DE",
        label: "Deutsch (Deutschland)",
        wooorm_dir: "de",
    },
    CatalogEntry {
        tag: "de-AT",
        label: "Deutsch (Österreich)",
        wooorm_dir: "de-AT",
    },
    CatalogEntry {
        tag: "de-CH",
        label: "Deutsch (Schweiz)",
        wooorm_dir: "de-CH",
    },
    CatalogEntry {
        tag: "pt-BR",
        label: "Português (Brasil)",
        wooorm_dir: "pt",
    },
    CatalogEntry {
        tag: "pt-PT",
        label: "Português (Portugal)",
        wooorm_dir: "pt-PT",
    },
    CatalogEntry {
        tag: "en-CA",
        label: "English (Canada)",
        wooorm_dir: "en-CA",
    },
    CatalogEntry {
        tag: "en-AU",
        label: "English (Australia)",
        wooorm_dir: "en-AU",
    },
    CatalogEntry {
        tag: "nl-NL",
        label: "Nederlands",
        wooorm_dir: "nl",
    },
    CatalogEntry {
        tag: "pl-PL",
        label: "Polski",
        wooorm_dir: "pl",
    },
    CatalogEntry {
        tag: "ru-RU",
        label: "Русский",
        wooorm_dir: "ru",
    },
    CatalogEntry {
        tag: "sv-SE",
        label: "Svenska",
        wooorm_dir: "sv",
    },
    CatalogEntry {
        tag: "da-DK",
        label: "Dansk",
        wooorm_dir: "da",
    },
    CatalogEntry {
        tag: "nb-NO",
        label: "Norsk (Bokmål)",
        wooorm_dir: "nb",
    },
    CatalogEntry {
        tag: "cs-CZ",
        label: "Čeština",
        wooorm_dir: "cs",
    },
    CatalogEntry {
        tag: "ro-RO",
        label: "Română",
        wooorm_dir: "ro",
    },
    CatalogEntry {
        tag: "hu-HU",
        label: "Magyar",
        wooorm_dir: "hu",
    },
    CatalogEntry {
        tag: "el-GR",
        label: "Ελληνικά",
        wooorm_dir: "el",
    },
    CatalogEntry {
        tag: "tr-TR",
        label: "Türkçe",
        wooorm_dir: "tr",
    },
    CatalogEntry {
        tag: "uk-UA",
        label: "Українська",
        wooorm_dir: "uk",
    },
    CatalogEntry {
        tag: "ca-ES",
        label: "Català",
        wooorm_dir: "ca",
    },
    CatalogEntry {
        tag: "hr-HR",
        label: "Hrvatski",
        wooorm_dir: "hr",
    },
    CatalogEntry {
        tag: "sk-SK",
        label: "Slovenčina",
        wooorm_dir: "sk",
    },
    CatalogEntry {
        tag: "sl-SI",
        label: "Slovenščina",
        wooorm_dir: "sl",
    },
    CatalogEntry {
        tag: "bg-BG",
        label: "Български",
        wooorm_dir: "bg",
    },
    CatalogEntry {
        tag: "sr-RS",
        label: "Српски",
        wooorm_dir: "sr",
    },
    CatalogEntry {
        tag: "et-EE",
        label: "Eesti",
        wooorm_dir: "et",
    },
    CatalogEntry {
        tag: "lt-LT",
        label: "Lietuvių",
        wooorm_dir: "lt",
    },
    CatalogEntry {
        tag: "lv-LV",
        label: "Latviešu",
        wooorm_dir: "lv",
    },
    CatalogEntry {
        tag: "is-IS",
        label: "Íslenska",
        wooorm_dir: "is",
    },
    CatalogEntry {
        tag: "eu-ES",
        label: "Euskara",
        wooorm_dir: "eu",
    },
    CatalogEntry {
        tag: "gl-ES",
        label: "Galego",
        wooorm_dir: "gl",
    },
    CatalogEntry {
        tag: "he-IL",
        label: "עברית",
        wooorm_dir: "he",
    },
    CatalogEntry {
        tag: "ko-KR",
        label: "한국어",
        wooorm_dir: "ko",
    },
    CatalogEntry {
        tag: "vi-VN",
        label: "Tiếng Việt",
        wooorm_dir: "vi",
    },
];

const SCREENPLAY_WHITELIST: &[&str] = &[
    "INT",
    "EXT",
    "CONT'D",
    "CONTD",
    "V.O",
    "VO",
    "O.S",
    "OS",
    "O.C",
    "OC",
    "POV",
    "SFX",
    "VFX",
    "B.G",
    "BG",
    "F.G",
    "FG",
    "EST",
    "I/E",
    "PRE-LAP",
    "MOS",
    "ECU",
    "MCU",
    "CU",
    "WS",
    "LS",
    "OTS",
    "INTERCUT",
    "MONTAGE",
    "CHYRON",
    "SUPER",
    "TITLE",
    "FLASHBACK",
    "SMASH",
    "DISSOLVE",
    "FADE",
];

const MAX_DICTIONARY_FILE_BYTES: usize = 25 * 1024 * 1024;

static DICTIONARIES_DIR: OnceLock<PathBuf> = OnceLock::new();
static LOCAL_DICTS: OnceLock<Mutex<HashMap<String, Arc<spellbook::Dictionary>>>> = OnceLock::new();
static LOCAL_DICT_TAGS_CACHE: OnceLock<Mutex<Option<Vec<String>>>> = OnceLock::new();
static NEGATIVE_DICT_LOOKUPS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static LOCAL_DICT_CACHE_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static DICT_INSTALL_SERIALIZE: OnceLock<Mutex<()>> = OnceLock::new();

fn invalidate_local_dict_lookup_caches() {
    if let Ok(mut tags) = LOCAL_DICT_TAGS_CACHE
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        LOCAL_DICT_CACHE_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        *tags = None;
    }
    if let Ok(mut neg) = NEGATIVE_DICT_LOOKUPS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
    {
        LOCAL_DICT_CACHE_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        neg.clear();
    }
}

pub fn set_dictionaries_dir(dir: PathBuf) {
    let _ = DICTIONARIES_DIR.set(dir);
    invalidate_local_dict_lookup_caches();
}

fn dictionaries_dir() -> PathBuf {
    if let Some(d) = DICTIONARIES_DIR.get() {
        return d.clone();
    }
    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("Screenplay").join("dictionaries");
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("com.screenplay.app")
            .join("dictionaries");
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg)
                    .join("com.screenplay.app")
                    .join("dictionaries");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("com.screenplay.app")
                .join("dictionaries");
        }
    }
    PathBuf::from(".").join(".screenplay").join("dictionaries")
}

fn is_safe_lang_tag(tag: &str) -> bool {
    tag.len() >= 2
        && tag.len() <= 32
        && !tag.starts_with('-')
        && !tag.ends_with('-')
        && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn local_dicts_cache() -> &'static Mutex<HashMap<String, Arc<spellbook::Dictionary>>> {
    LOCAL_DICTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn canonicalize_lang_tag(requested: &str) -> String {
    let norm = requested.trim().replace('_', "-");
    let lower = norm.to_lowercase();
    let mapped = match lower.as_str() {
        "en" | "en-us" => "en-US",
        "en-gb" => "en-GB",
        "en-ca" => "en-CA",
        "en-au" => "en-AU",
        "it" | "it-it" => "it-IT",
        "fr" | "fr-fr" => "fr-FR",
        "es" | "es-es" => "es-ES",
        "es-mx" => "es-MX",
        "es-ar" => "es-AR",
        "de" | "de-de" => "de-DE",
        "de-at" => "de-AT",
        "de-ch" => "de-CH",
        "pt" | "pt-br" => "pt-BR",
        "pt-pt" => "pt-PT",
        "nl" | "nl-nl" => "nl-NL",
        "pl" | "pl-pl" => "pl-PL",
        "ru" | "ru-ru" => "ru-RU",
        "sv" | "sv-se" => "sv-SE",
        "da" | "da-dk" => "da-DK",
        "nb" | "no" | "nb-no" => "nb-NO",
        "cs" | "cs-cz" => "cs-CZ",
        "ro" | "ro-ro" => "ro-RO",
        "hu" | "hu-hu" => "hu-HU",
        "el" | "el-gr" => "el-GR",
        "tr" | "tr-tr" => "tr-TR",
        "uk" | "uk-ua" => "uk-UA",
        "ca" | "ca-es" => "ca-ES",
        "hr" | "hr-hr" => "hr-HR",
        "sk" | "sk-sk" => "sk-SK",
        "sl" | "sl-si" => "sl-SI",
        "bg" | "bg-bg" => "bg-BG",
        "sr" | "sr-rs" => "sr-RS",
        "et" | "et-ee" => "et-EE",
        "lt" | "lt-lt" => "lt-LT",
        "lv" | "lv-lv" => "lv-LV",
        "is" | "is-is" => "is-IS",
        "eu" | "eu-es" => "eu-ES",
        "gl" | "gl-es" => "gl-ES",
        "he" | "he-il" => "he-IL",
        "ko" | "ko-kr" => "ko-KR",
        "vi" | "vi-vn" => "vi-VN",
        _ => {
            if let Some(entry) = DICTIONARY_CATALOG
                .iter()
                .find(|e| e.tag.eq_ignore_ascii_case(&norm))
            {
                return entry.tag.to_string();
            }
            return norm;
        }
    };
    mapped.to_string()
}

fn find_catalog_entry(requested: &str) -> Option<&'static CatalogEntry> {
    let canon = canonicalize_lang_tag(requested);
    DICTIONARY_CATALOG
        .iter()
        .find(|e| e.tag.eq_ignore_ascii_case(&canon))
}

fn friendly_label_for_tag(tag: &str) -> String {
    let canon = canonicalize_lang_tag(tag);
    if let Some(entry) = DICTIONARY_CATALOG
        .iter()
        .find(|e| e.tag.eq_ignore_ascii_case(&canon))
    {
        return entry.label.to_string();
    }
    let norm = tag.replace('_', "-");
    match norm.to_lowercase().as_str() {
        "it-ch" => "Italiano (Svizzera)".to_string(),
        "en-ph" => "English (Philippines)".to_string(),
        "en-lr" => "English (Liberia)".to_string(),
        "en-za" => "English (South Africa)".to_string(),
        "en-nz" => "English (New Zealand)".to_string(),
        "en-ie" => "English (Ireland)".to_string(),
        "en-in" => "English (India)".to_string(),
        "fr-ca" => "Français (Canada)".to_string(),
        "fr-ch" => "Français (Suisse)".to_string(),
        "fr-be" => "Français (Belgique)".to_string(),
        "nl-be" => "Nederlands (België)".to_string(),
        "fi-fi" | "fi" => "Suomi".to_string(),
        "ja-jp" | "ja" => "日本語".to_string(),
        "zh-cn" => "中文 (简体)".to_string(),
        "zh-tw" => "中文 (繁體)".to_string(),
        "ar-sa" | "ar" => "العربية".to_string(),
        _ => norm,
    }
}

fn normalize_word(w: &str) -> Cow<'_, str> {
    let trimmed = w
        .trim()
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’');
    if trimmed
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'\'')
    {
        Cow::Borrowed(trimmed)
    } else {
        Cow::Owned(trimmed.to_lowercase())
    }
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
            set.insert(n.into_owned());
        }
    }
    for w in extra_ignore {
        for tok in w.split(|c: char| !c.is_alphabetic() && c != '\'' && c != '’') {
            let n = normalize_word(tok);
            if n.len() >= 2 {
                set.insert(n.into_owned());
            }
        }
    }
    if let Some(d) = doc {
        for c in &d.smart_type.characters {
            for tok in c.split(|ch: char| !ch.is_alphabetic() && ch != '\'' && ch != '’') {
                let n = normalize_word(tok);
                if n.len() >= 2 {
                    set.insert(n.into_owned());
                }
            }
        }
        for l in &d.smart_type.locations {
            for tok in l.split(|ch: char| !ch.is_alphabetic() && ch != '\'' && ch != '’') {
                let n = normalize_word(tok);
                if n.len() >= 2 {
                    set.insert(n.into_owned());
                }
            }
        }
    }
    set
}

fn is_whitelisted_word(word: &str, extra_wl: &HashSet<String>) -> bool {
    let norm = normalize_word(word);
    let s = norm.as_ref();
    s.chars().count() <= 1
        || s.bytes().any(|b| b.is_ascii_digit())
        || base_whitelist().contains(s)
        || extra_wl.contains(s)
}

fn sort_languages(langs: &mut [String]) {
    langs.sort_by(|a, b| {
        let rank = |s: &str| match canonicalize_lang_tag(s).to_lowercase().as_str() {
            "en-us" => 0,
            "en-gb" => 1,
            "it-it" => 2,
            "fr-fr" => 3,
            "es-es" => 4,
            "de-de" => 5,
            "pt-br" => 6,
            "pt-pt" => 7,
            _ => 8,
        };
        rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
    });
}

fn find_exact_lang_tag(langs: &[String], requested: &str) -> Option<String> {
    let canon = canonicalize_lang_tag(requested);
    let raw = requested.trim().replace('_', "-");
    langs
        .iter()
        .find(|l| {
            let ln = l.replace('_', "-");
            ln.eq_ignore_ascii_case(&canon)
                || ln.eq_ignore_ascii_case(&raw)
                || canonicalize_lang_tag(l).eq_ignore_ascii_case(&canon)
        })
        .cloned()
}

fn find_prefix_lang_tag(langs: &[String], requested: &str) -> Option<String> {
    let canon = canonicalize_lang_tag(requested);
    let prefix = canon
        .split(['-', '_'])
        .next()
        .unwrap_or(&canon)
        .to_lowercase();
    if prefix.is_empty() {
        return None;
    }
    langs
        .iter()
        .find(|l| {
            let lower = l.to_lowercase().replace('_', "-");
            lower == prefix || lower.starts_with(&format!("{}-", prefix))
        })
        .cloned()
}

fn local_dict_paths(canonical_tag: &str) -> Option<(PathBuf, PathBuf)> {
    if !is_safe_lang_tag(canonical_tag) {
        return None;
    }
    let dir = dictionaries_dir();
    Some((
        dir.join(format!("{}.aff", canonical_tag)),
        dir.join(format!("{}.dic", canonical_tag)),
    ))
}

fn list_local_dictionary_tags() -> Vec<String> {
    if let Ok(cache) = LOCAL_DICT_TAGS_CACHE
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        if let Some(tags) = cache.as_ref() {
            return tags.clone();
        }
    }
    let scan_gen = LOCAL_DICT_CACHE_GEN.load(std::sync::atomic::Ordering::SeqCst);
    let dir = dictionaries_dir();
    let mut tags = Vec::new();
    match fs::read_dir(&dir) {
        Ok(rd) => {
            for entry in rd.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("dic") {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        if is_safe_lang_tag(stem) && dir.join(format!("{}.aff", stem)).is_file() {
                            let tag = canonicalize_lang_tag(stem);
                            if !tags.contains(&tag) {
                                tags.push(tag);
                            }
                        }
                    }
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Vec::new(),
    }
    sort_languages(&mut tags);
    if let Ok(mut cache) = LOCAL_DICT_TAGS_CACHE
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        if LOCAL_DICT_CACHE_GEN.load(std::sync::atomic::Ordering::SeqCst) == scan_gen {
            *cache = Some(tags.clone());
        }
    }
    tags
}

enum DictReadError {
    Missing,
    Invalid,
    TransientIo,
}

fn read_dict_text_bounded(path: &std::path::Path) -> Result<String, DictReadError> {
    use std::io::Read;
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(DictReadError::Missing),
        Err(_) => return Err(DictReadError::TransientIo),
    };
    let mut bytes = Vec::new();
    file.take(MAX_DICTIONARY_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| DictReadError::TransientIo)?;
    if bytes.len() > MAX_DICTIONARY_FILE_BYTES {
        return Err(DictReadError::Invalid);
    }
    String::from_utf8(bytes).map_err(|_| DictReadError::Invalid)
}

fn load_local_dictionary_by_tag(canonical_tag: &str) -> Option<Arc<spellbook::Dictionary>> {
    if !is_safe_lang_tag(canonical_tag) {
        return None;
    }
    if let Ok(cache) = local_dicts_cache().lock() {
        if let Some(dict) = cache.get(canonical_tag) {
            return Some(Arc::clone(dict));
        }
    }
    if let Ok(neg) = NEGATIVE_DICT_LOOKUPS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
    {
        if neg.contains(canonical_tag) {
            return None;
        }
    }
    let lookup_gen = LOCAL_DICT_CACHE_GEN.load(std::sync::atomic::Ordering::SeqCst);
    let record_negative = || {
        if let Ok(mut neg) = NEGATIVE_DICT_LOOKUPS
            .get_or_init(|| Mutex::new(HashSet::new()))
            .lock()
        {
            if LOCAL_DICT_CACHE_GEN.load(std::sync::atomic::Ordering::SeqCst) != lookup_gen {
                return;
            }
            if neg.len() >= 64 {
                neg.clear();
            }
            neg.insert(canonical_tag.to_string());
        }
    };
    let (aff_path, dic_path) = local_dict_paths(canonical_tag)?;
    let aff = match read_dict_text_bounded(&aff_path) {
        Ok(s) => s,
        Err(DictReadError::Missing | DictReadError::Invalid) => {
            record_negative();
            return None;
        }
        Err(DictReadError::TransientIo) => return None,
    };
    let dic = match read_dict_text_bounded(&dic_path) {
        Ok(s) => s,
        Err(DictReadError::Missing | DictReadError::Invalid) => {
            record_negative();
            return None;
        }
        Err(DictReadError::TransientIo) => return None,
    };
    let Ok(dict_val) = spellbook::Dictionary::new(&aff, &dic) else {
        record_negative();
        return None;
    };
    let parsed = Arc::new(dict_val);
    if let Ok(mut cache) = local_dicts_cache().lock() {
        if cache.len() >= 3 && !cache.contains_key(canonical_tag) {
            cache.clear();
        }
        cache.insert(canonical_tag.to_string(), Arc::clone(&parsed));
    }
    Some(parsed)
}

fn load_local_dictionary_exact(requested: &str) -> Option<Arc<spellbook::Dictionary>> {
    let canon = canonicalize_lang_tag(requested);
    load_local_dictionary_by_tag(&canon)
}

fn load_local_dictionary_prefix(requested: &str) -> Option<Arc<spellbook::Dictionary>> {
    let local_tags = list_local_dictionary_tags();
    let matched = find_prefix_lang_tag(&local_tags, requested)?;
    load_local_dictionary_by_tag(&matched)
}

fn check_single_word_in_dict(dict: &spellbook::Dictionary, word: &str) -> bool {
    if dict.check(word) {
        return true;
    }
    // Always normalize typographic apostrophe to ASCII before checking or case-folding
    let ascii_owned;
    let candidate = if word.contains('’') {
        ascii_owned = word.replace('’', "'");
        if dict.check(&ascii_owned) {
            return true;
        }
        ascii_owned.as_str()
    } else {
        word
    };
    // Screenplays use ALL-CAPS for Scene Headings, Characters, Transitions, and emphasis.
    // Check lowercase and Title Case variants when the token is uppercase.
    if candidate.chars().any(|c| c.is_alphabetic()) && candidate.chars().all(|c| !c.is_lowercase())
    {
        let lower = candidate.to_lowercase();
        if dict.check(&lower) {
            return true;
        }
        let mut chars = lower.chars();
        if let Some(first) = chars.next() {
            let title: String = first.to_uppercase().chain(chars).collect();
            if dict.check(&title) {
                return true;
            }
        }
    }
    false
}

const KNOWN_ELISION_PREFIXES: &[&str] = &[
    "l", "d", "c", "j", "n", "m", "t", "s", "qu", "un", "dell", "all", "nell", "sull", "dall",
    "gl", "quest", "quell", "cent", "sant", "anch", "com", "dov", "cos", "jusqu", "lorsqu",
    "puisqu", "quoiqu", "quelqu", "presqu", "aujourd", "entr",
];

fn is_valid_single_or_elision(
    dict: &spellbook::Dictionary,
    word: &str,
    extra_wl: &HashSet<String>,
) -> bool {
    if word.chars().count() > 128 {
        return true;
    }
    if is_whitelisted_word(word, extra_wl) || check_single_word_in_dict(dict, word) {
        return true;
    }

    // Handle Romance-language elisions (e.g. Italian `l'uomo`, `dell'arte`, French `c'est`, `qu'il`,
    // and chained elisions like `d'un'altra`) iteratively with a strict depth cap (max 3 splits)
    // to prevent stack-overflow / quadratic allocation DoS on adversarial repeated apostrophes.
    let norm_apos = if word.contains('’') {
        Cow::Owned(word.replace('’', "'"))
    } else {
        Cow::Borrowed(word)
    };
    let mut rest: &str = norm_apos.as_ref();
    for _depth in 0..3 {
        let Some((left, right)) = rest.split_once('\'') else {
            break;
        };
        if left.is_empty() || right.is_empty() || left.chars().count() > 8 {
            break;
        }
        let left_lower = left.to_lowercase();
        let left_with_apos = format!("{}'", left);
        let left_ok = KNOWN_ELISION_PREFIXES.contains(&left_lower.as_str())
            || check_single_word_in_dict(dict, &left_with_apos)
            || check_single_word_in_dict(dict, left);
        if !left_ok {
            break;
        }
        if is_whitelisted_word(right, extra_wl) || check_single_word_in_dict(dict, right) {
            return true;
        }
        rest = right;
    }
    false
}

fn is_valid_in_spellbook(
    dict: &spellbook::Dictionary,
    word: &str,
    extra_wl: &HashSet<String>,
) -> bool {
    if is_valid_single_or_elision(dict, word, extra_wl) {
        return true;
    }

    // Handle hyphenated compounds including elided parts (e.g. `well-known`, `c'est-à-dire`, `l'arc-en-ciel`)
    if word.contains('-') {
        let parts: Vec<&str> = word.split('-').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2
            && parts
                .iter()
                .all(|p| is_valid_single_or_elision(dict, p, extra_wl))
        {
            return true;
        }
    }

    false
}

fn check_with_spellbook(
    dict: &spellbook::Dictionary,
    text: &str,
    extra_wl: &HashSet<String>,
    max_suggestions: usize,
) -> Vec<SpellIssue> {
    check_with_spellbook_cached(dict, text, extra_wl, max_suggestions, None)
}

fn check_with_spellbook_cached(
    dict: &spellbook::Dictionary,
    text: &str,
    extra_wl: &HashSet<String>,
    max_suggestions: usize,
    mut doc_cache: Option<&mut HashMap<String, Option<Vec<String>>>>,
) -> Vec<SpellIssue> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let mut issues = Vec::new();
    let mut token_start_byte: Option<usize> = None;
    let mut token_start_utf16: usize = 0;
    let mut utf16_pos: usize = 0;
    let mut prev_was_hyphen = false;

    let is_combining_mark = |c: char| {
        matches!(
            c,
            '\u{0300}'..='\u{036F}'
                | '\u{1AB0}'..='\u{1AFF}'
                | '\u{1DC0}'..='\u{1DFF}'
                | '\u{20D0}'..='\u{20FF}'
                | '\u{FE20}'..='\u{FE2F}'
        )
    };
    let is_word_char =
        |c: char| c.is_alphanumeric() || is_combining_mark(c) || c == '\'' || c == '’' || c == '-';

    let mut flush_token =
        |issues: &mut Vec<SpellIssue>, start_byte: usize, end_byte: usize, start_utf16: usize| {
            let raw = &text[start_byte..end_byte];
            let mut lead_trim_bytes = 0usize;
            let mut lead_trim_utf16 = 0usize;
            for ch in raw.chars() {
                if ch == '\'' || ch == '’' || ch == '-' {
                    lead_trim_bytes += ch.len_utf8();
                    lead_trim_utf16 += ch.len_utf16();
                } else {
                    break;
                }
            }
            let mut tail_trim_bytes = 0usize;
            for ch in raw.chars().rev() {
                if ch == '\'' || ch == '’' || ch == '-' {
                    tail_trim_bytes += ch.len_utf8();
                } else {
                    break;
                }
            }
            if lead_trim_bytes + tail_trim_bytes >= raw.len() {
                return;
            }
            let word = &raw[lead_trim_bytes..raw.len() - tail_trim_bytes];
            let word_utf16_len = word.encode_utf16().count();
            if word_utf16_len <= 1 || word.chars().any(|c| c.is_ascii_digit()) {
                return;
            }
            if let Some(cache) = doc_cache.as_deref_mut() {
                if let Some(cached) = cache.get(word) {
                    if let Some(sugs) = cached {
                        issues.push(SpellIssue {
                            start: start_utf16 + lead_trim_utf16,
                            length: word_utf16_len,
                            word: word.to_string(),
                            suggestions: sugs.clone(),
                        });
                    }
                    return;
                }
            }
            if is_valid_in_spellbook(dict, word, extra_wl) {
                if let Some(cache) = doc_cache.as_deref_mut() {
                    cache.insert(word.to_string(), None);
                }
                return;
            }
            let mut suggestions = Vec::new();
            if max_suggestions > 0 {
                let norm = word.replace('’', "'");
                let lookup = if norm.chars().any(|c| c.is_alphabetic())
                    && norm.chars().all(|c| !c.is_lowercase())
                {
                    norm.to_lowercase()
                } else {
                    norm
                };
                dict.suggest(&lookup, &mut suggestions);
                suggestions.truncate(max_suggestions);
            }
            if let Some(cache) = doc_cache.as_deref_mut() {
                cache.insert(word.to_string(), Some(suggestions.clone()));
            }
            issues.push(SpellIssue {
                start: start_utf16 + lead_trim_utf16,
                length: word_utf16_len,
                word: word.to_string(),
                suggestions,
            });
        };

    for (byte_idx, ch) in text.char_indices() {
        // Split screenplay em-dash / double-hyphen `--` into separate words
        if ch == '-' && prev_was_hyphen {
            if let Some(start_b) = token_start_byte.take() {
                flush_token(&mut issues, start_b, byte_idx, token_start_utf16);
            }
            prev_was_hyphen = true;
            utf16_pos += ch.len_utf16();
            continue;
        }
        if is_word_char(ch) {
            if token_start_byte.is_none() {
                token_start_byte = Some(byte_idx);
                token_start_utf16 = utf16_pos;
            }
            prev_was_hyphen = ch == '-';
        } else {
            if let Some(start_b) = token_start_byte.take() {
                flush_token(&mut issues, start_b, byte_idx, token_start_utf16);
            }
            prev_was_hyphen = false;
        }
        utf16_pos += ch.len_utf16();
    }
    if let Some(start_b) = token_start_byte.take() {
        flush_token(&mut issues, start_b, text.len(), token_start_utf16);
    }

    issues
}

fn check_document_with_spellbook(
    dict: &spellbook::Dictionary,
    doc: &Document,
    custom_words: &[String],
) -> Vec<ScriptSpellIssue> {
    let extra_wl = build_extra_whitelist(custom_words, &[], Some(doc));
    let mut word_cache: HashMap<String, Option<Vec<String>>> = HashMap::with_capacity(1024);
    let mut results = Vec::new();
    for (block_idx, dual_side, dual_para_index, p) in iter_doc_paragraphs(doc) {
        if results.len() >= 300 {
            break;
        }
        let txt = p.plain_text();
        if txt.trim().is_empty() {
            continue;
        }
        let para_issues =
            check_with_spellbook_cached(dict, &txt, &extra_wl, 5, Some(&mut word_cache));
        if para_issues.is_empty() {
            continue;
        }
        let preview: String = txt.chars().take(90).collect();
        for iss in para_issues {
            results.push(ScriptSpellIssue {
                block_index: block_idx,
                dual_side: dual_side.map(str::to_string),
                dual_para_index,
                start: iss.start,
                length: iss.length,
                word: iss.word,
                context: preview.clone(),
                suggestions: iss.suggestions,
            });
            if results.len() >= 300 {
                break;
            }
        }
    }
    results
}

/// Convert a 0-based Unicode scalar (`char`) index in `text` to a UTF-16 code unit offset.
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn char_offset_to_utf16(text: &str, char_idx: usize) -> usize {
    text.chars().take(char_idx).map(char::len_utf16).sum()
}

/// Parse one line from `hunspell -a` / `aspell -a` pipe protocol (`& word count offset: sug1, sug2`
/// or `# word offset`) into `(word, char_offset, suggestions)`.
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn parse_ispell_pipe_line(
    line: &str,
    max_suggestions: usize,
) -> Option<(String, usize, Vec<String>)> {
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
        let mut buf = [PWSTR::null(); 8];
        while out.len() < limit {
            let want = (limit - out.len()).min(buf.len());
            let mut fetched = 0u32;
            let hr = unsafe { en.Next(&mut buf[..want], Some(&mut fetched)) };
            if hr.is_err() || fetched == 0 {
                break;
            }
            let count = (fetched as usize).min(want);
            for slot in buf.iter_mut().take(count) {
                if !slot.is_null() {
                    if let Ok(s) = unsafe { slot.to_string() } {
                        if !s.is_empty() && !out.contains(&s) && out.len() < limit {
                            out.push(s);
                        }
                    }
                    unsafe { CoTaskMemFree(Some(slot.0 as *const _)) };
                    *slot = PWSTR::null();
                }
            }
            if count < want {
                break;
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
        mut suggest_cache: Option<&mut HashMap<String, Vec<String>>>,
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
            if length <= 1
                || start
                    .checked_add(length)
                    .is_none_or(|end| end > utf16.len())
            {
                continue;
            }
            let word = String::from_utf16_lossy(&utf16[start..start + length]);
            if is_whitelisted_word(&word, extra_wl) {
                continue;
            }

            let suggestions =
                if let Some(cached) = suggest_cache.as_deref().and_then(|c| c.get(&word)) {
                    cached.clone()
                } else {
                    let mut sugs = Vec::new();
                    if let Ok(action) = unsafe { err.CorrectiveAction() } {
                        if action == CORRECTIVE_ACTION_REPLACE {
                            if let Ok(rep) = unsafe { err.Replacement() } {
                                if !rep.is_null() {
                                    if let Ok(s) = unsafe { rep.to_string() } {
                                        if !s.is_empty() {
                                            sugs.push(s);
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
                                if !sugs.contains(&s) && sugs.len() < max_suggestions {
                                    sugs.push(s);
                                }
                            }
                        }
                    }
                    if let Some(cache) = suggest_cache.as_deref_mut() {
                        cache.insert(word.clone(), sugs.clone());
                    }
                    sugs
                };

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
                                       cache: &mut HashMap<String, ISpellChecker>,
                                       exact_tag: &str|
                     -> Option<ISpellChecker> {
                        if let Some(existing) = cache.get(exact_tag) {
                            return Some(existing.clone());
                        }
                        let fac = factory.as_ref()?;
                        let htag = HSTRING::from(exact_tag);
                        let created =
                            unsafe { fac.CreateSpellChecker(PCWSTR(htag.as_ptr())) }.ok()?;
                        cache.insert(exact_tag.to_string(), created.clone());
                        Some(created)
                    };

                    while let Ok(req) = rx.recv() {
                        match req {
                            WorkerReq::SupportedLanguages(reply) => {
                                let _ = reply.send(langs.clone());
                            }
                            WorkerReq::CheckText {
                                text,
                                lang,
                                extra_wl,
                                max_suggestions,
                                reply,
                            } => {
                                let out = if let Some(checker) =
                                    get_checker(&factory, &mut checker_cache, &lang)
                                {
                                    check_with_checker(
                                        &checker,
                                        &text,
                                        &extra_wl,
                                        max_suggestions,
                                        None,
                                    )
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
                                    get_checker(&factory, &mut checker_cache, &lang)
                                {
                                    let extra_wl =
                                        build_extra_whitelist(&custom_words, &[], Some(&doc));
                                    let mut suggest_cache: HashMap<String, Vec<String>> =
                                        HashMap::with_capacity(256);
                                    for (block_idx, dual_side, dual_para_index, p) in
                                        iter_doc_paragraphs(&doc)
                                    {
                                        if results.len() >= 300 {
                                            break;
                                        }
                                        let txt = p.plain_text();
                                        if txt.trim().is_empty() {
                                            continue;
                                        }
                                        let para_issues = check_with_checker(
                                            &checker,
                                            &txt,
                                            &extra_wl,
                                            5,
                                            Some(&mut suggest_cache),
                                        );
                                        if para_issues.is_empty() {
                                            continue;
                                        }
                                        let preview: String = txt.chars().take(90).collect();
                                        for iss in para_issues {
                                            results.push(ScriptSpellIssue {
                                                block_index: block_idx,
                                                dual_side: dual_side.map(str::to_string),
                                                dual_para_index,
                                                start: iss.start,
                                                length: iss.length,
                                                word: iss.word,
                                                context: preview.clone(),
                                                suggestions: iss.suggestions,
                                            });
                                            if results.len() >= 300 {
                                                break;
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

    pub fn os_supported_languages() -> Vec<String> {
        static CACHED_OS_LANGS: OnceLock<Vec<String>> = OnceLock::new();
        CACHED_OS_LANGS
            .get_or_init(|| {
                let (reply, rx) = mpsc::sync_channel(1);
                if worker_tx()
                    .send(WorkerReq::SupportedLanguages(reply))
                    .is_ok()
                {
                    rx.recv().unwrap_or_default()
                } else {
                    Vec::new()
                }
            })
            .clone()
    }

    pub fn check_text_os(
        text: &str,
        os_lang: &str,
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
                lang: os_lang.to_string(),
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

    pub fn check_document_os(
        doc: Arc<Document>,
        os_lang: &str,
        custom_words: &[String],
    ) -> Vec<ScriptSpellIssue> {
        let (reply, rx) = mpsc::sync_channel(1);
        if worker_tx()
            .send(WorkerReq::CheckDocument {
                doc,
                lang: os_lang.to_string(),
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
        Some(
            unsafe { CStr::from_ptr(ptr) }
                .to_string_lossy()
                .into_owned(),
        )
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
                let _guard = macos_checker_lock()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let _pool = AutoreleasePool::new();
                unsafe {
                    let checker = shared_spell_checker();
                    if checker.is_null() {
                        return Vec::new();
                    }
                    let sel = get_sel(c"availableLanguages");
                    let send = std::mem::transmute::<*const (), SendFn>(objc_msgSend as *const ());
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
        os_lang: &str,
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
        let raw_available = raw_macos_languages();
        let chosen_lang = raw_available
            .iter()
            .find(|l| l.replace('_', "-").eq_ignore_ascii_case(os_lang))
            .cloned()
            .unwrap_or_else(|| os_lang.replace('-', "_"));
        let _guard = macos_checker_lock()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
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
            let ns_lang = nsstring_from_str(&chosen_lang);

            let check_sel = get_sel(
                c"checkSpellingOfString:startingAt:language:wrap:inSpellDocumentWithTag:wordCount:",
            );
            let check_fn = std::mem::transmute::<*const (), CheckFn>(objc_msgSend as *const ());

            let guess_sel =
                get_sel(c"guessesForWordRange:inString:language:inSpellDocumentWithTag:");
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

    pub fn os_supported_languages() -> Vec<String> {
        raw_macos_languages()
            .into_iter()
            .map(|l| l.replace('_', "-"))
            .collect()
    }

    pub fn check_text_os(
        text: &str,
        os_lang: &str,
        extra_wl: Arc<HashSet<String>>,
        max_suggestions: usize,
    ) -> Vec<SpellIssue> {
        check_with_macos(text, os_lang, &extra_wl, max_suggestions)
    }

    pub fn check_document_os(
        doc: Arc<Document>,
        os_lang: &str,
        custom_words: &[String],
    ) -> Vec<ScriptSpellIssue> {
        let extra_wl = build_extra_whitelist(custom_words, &[], Some(&doc));
        let mut results = Vec::new();
        for (block_idx, dual_side, dual_para_index, p) in iter_doc_paragraphs(&doc) {
            if results.len() >= 300 {
                break;
            }
            let txt = p.plain_text();
            if txt.trim().is_empty() {
                continue;
            }
            for iss in check_with_macos(&txt, os_lang, &extra_wl, 5) {
                let preview: String = txt.chars().take(90).collect();
                results.push(ScriptSpellIssue {
                    block_index: block_idx,
                    dual_side: dual_side.map(str::to_string),
                    dual_para_index,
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
        results
    }
}

// ============================================================================
// LINUX / UNIX BACKEND: Persistent hunspell / aspell pipe-mode worker
// ============================================================================
#[cfg(all(unix, not(target_os = "macos")))]
mod platform_impl {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
    use std::sync::mpsc;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum BackendKind {
        Hunspell,
        Aspell,
    }

    type DetectedBackend = (BackendKind, Vec<String>, HashMap<String, String>);

    fn detect_backend() -> Option<DetectedBackend> {
        static DETECTED: OnceLock<Option<DetectedBackend>> = OnceLock::new();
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
                || raw_dict.starts_with('-')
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
                    c.args([
                        "-a",
                        "--encoding=utf-8",
                        "--dont-byte-offsets",
                        "-l",
                        raw_dict,
                    ]);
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
            let single_line: String = text
                .replace(['\r', '\n', '\0'], " ")
                .chars()
                .take(16_384)
                .collect();
            if writeln!(self.stdin, "^{}", single_line).is_err() || self.stdin.flush().is_err() {
                return Err(());
            }
            let mut issues = Vec::new();
            let mut buf = String::new();
            let mut lines_read = 0usize;
            loop {
                lines_read += 1;
                if lines_read > 2048 {
                    return Err(());
                }
                buf.clear();
                let n = self.stdout.read_line(&mut buf).map_err(|_| ())?;
                if n == 0 || buf.len() > 65_536 {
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
                        let Some((kind, _langs, raw_map)) = detect_backend() else {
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
                                let raw_dict = raw_map
                                    .get(&lang)
                                    .cloned()
                                    .unwrap_or_else(|| lang.replace('-', "_"));
                                let mut out = Vec::new();
                                if !sessions.contains_key(&lang) {
                                    if let Some(s) = PipeSession::spawn(kind, &raw_dict) {
                                        sessions.insert(lang.clone(), s);
                                    }
                                }
                                if let Some(sess) = sessions.get_mut(&lang) {
                                    match sess.check_line(&text, &extra_wl, max_suggestions) {
                                        Ok(v) => out = v,
                                        Err(()) => {
                                            sessions.remove(&lang);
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
                                let raw_dict = raw_map
                                    .get(&lang)
                                    .cloned()
                                    .unwrap_or_else(|| lang.replace('-', "_"));
                                let extra_wl =
                                    build_extra_whitelist(&custom_words, &[], Some(&doc));
                                let mut results = Vec::new();
                                if !sessions.contains_key(&lang) {
                                    if let Some(s) = PipeSession::spawn(kind, &raw_dict) {
                                        sessions.insert(lang.clone(), s);
                                    }
                                }
                                if let Some(sess) = sessions.get_mut(&lang) {
                                    for (block_idx, dual_side, dual_para_index, p) in
                                        iter_doc_paragraphs(&doc)
                                    {
                                        if results.len() >= 300 {
                                            break;
                                        }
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
                                                        dual_side: dual_side.map(str::to_string),
                                                        dual_para_index,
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
                                                sessions.remove(&lang);
                                                break;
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

    pub fn os_supported_languages() -> Vec<String> {
        detect_backend().map(|(_, l, _)| l).unwrap_or_default()
    }

    pub fn check_text_os(
        text: &str,
        os_lang: &str,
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
                lang: os_lang.to_string(),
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

    pub fn check_document_os(
        doc: Arc<Document>,
        os_lang: &str,
        custom_words: &[String],
    ) -> Vec<ScriptSpellIssue> {
        let (reply, rx) = mpsc::sync_channel(1);
        if worker_tx()
            .send(WorkerReq::CheckDocument {
                doc,
                lang: os_lang.to_string(),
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
// UNIFIED MULTI-LANGUAGE DISPATCH (Native OS + Built-in Pure-Rust Hunspell)
// ============================================================================

enum CheckBackend {
    OsNative(String),
    LocalHunspell(Arc<spellbook::Dictionary>),
    None,
}

fn select_backend(requested_lang: &str) -> CheckBackend {
    let os_langs = platform_impl::os_supported_languages();
    // 1. Exact native OS dictionary match (fastest, zero download)
    if let Some(exact_os) = find_exact_lang_tag(&os_langs, requested_lang) {
        return CheckBackend::OsNative(exact_os);
    }
    // 2. Exact downloaded pure-Rust Hunspell dictionary (e.g. fr-FR, es-ES, en-GB)
    if let Some(dict) = load_local_dictionary_exact(requested_lang) {
        return CheckBackend::LocalHunspell(dict);
    }
    // 3. Same-language-prefix native OS match (e.g. "it" -> "it-IT")
    if let Some(pref_os) = find_prefix_lang_tag(&os_langs, requested_lang) {
        return CheckBackend::OsNative(pref_os);
    }
    // 4. Same-language-prefix downloaded Hunspell dictionary
    if let Some(dict) = load_local_dictionary_prefix(requested_lang) {
        return CheckBackend::LocalHunspell(dict);
    }
    CheckBackend::None
}

/// Built-in pure-Rust Hunspell engine is always available across Windows, macOS, and Linux.
pub fn is_available() -> bool {
    true
}

pub fn supported_languages() -> Vec<String> {
    let mut langs: Vec<String> = Vec::new();
    for raw in platform_impl::os_supported_languages() {
        let canon = canonicalize_lang_tag(&raw);
        if !langs.iter().any(|l| l.eq_ignore_ascii_case(&canon)) {
            langs.push(canon);
        }
    }
    for local in list_local_dictionary_tags() {
        let canon = canonicalize_lang_tag(&local);
        if !langs.iter().any(|l| l.eq_ignore_ascii_case(&canon)) {
            langs.push(canon);
        }
    }
    if langs.is_empty() {
        langs.push("en-US".to_string());
        langs.push("it-IT".to_string());
    }
    sort_languages(&mut langs);
    langs
}

pub fn language_catalog() -> Vec<SpellLanguageInfo> {
    let os_langs = platform_impl::os_supported_languages();
    let local_tags = list_local_dictionary_tags();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<SpellLanguageInfo> = Vec::new();

    // 1. Curated catalog (ordered by major screenwriting languages)
    for entry in DICTIONARY_CATALOG {
        let lower_key = entry.tag.to_lowercase();
        seen.insert(lower_key);
        let in_os = os_langs
            .iter()
            .any(|l| canonicalize_lang_tag(l).eq_ignore_ascii_case(entry.tag));
        let in_local = local_tags.iter().any(|l| l.eq_ignore_ascii_case(entry.tag));
        let (installed, source) = if in_os {
            (true, "system")
        } else if in_local {
            (true, "downloaded")
        } else {
            (false, "downloadable")
        };
        out.push(SpellLanguageInfo {
            tag: entry.tag.to_string(),
            label: entry.label.to_string(),
            installed,
            source: source.to_string(),
        });
    }

    // 2. Any extra OS-installed languages not in our curated catalog (e.g. it-CH, en-PH, fi-FI)
    for os_lang in &os_langs {
        let canon = canonicalize_lang_tag(os_lang);
        let lower_key = canon.to_lowercase();
        if seen.insert(lower_key) {
            out.push(SpellLanguageInfo {
                tag: canon.clone(),
                label: friendly_label_for_tag(&canon),
                installed: true,
                source: "system".to_string(),
            });
        }
    }

    out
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
    match select_backend(lang) {
        CheckBackend::OsNative(os_tag) => {
            platform_impl::check_text_os(text, &os_tag, extra_wl, max_suggestions)
        }
        CheckBackend::LocalHunspell(dict) => {
            check_with_spellbook(&dict, text, &extra_wl, max_suggestions)
        }
        CheckBackend::None => Vec::new(),
    }
}

pub fn check_document(
    doc: Arc<Document>,
    lang: &str,
    custom_words: &[String],
) -> Vec<ScriptSpellIssue> {
    match select_backend(lang) {
        CheckBackend::OsNative(os_tag) => {
            platform_impl::check_document_os(doc, &os_tag, custom_words)
        }
        CheckBackend::LocalHunspell(dict) => {
            check_document_with_spellbook(&dict, &doc, custom_words)
        }
        CheckBackend::None => Vec::new(),
    }
}

async fn download_text_file(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Network error downloading dictionary: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Dictionary server returned HTTP {} for {}",
            resp.status().as_u16(),
            url
        ));
    }
    if let Some(len) = resp.content_length() {
        if len as usize > MAX_DICTIONARY_FILE_BYTES {
            return Err("Dictionary file exceeds maximum allowed size (25 MB).".to_string());
        }
    }
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Failed reading dictionary payload: {}", e))?
    {
        if buf.len().saturating_add(chunk.len()) > MAX_DICTIONARY_FILE_BYTES {
            return Err("Dictionary file exceeds maximum allowed size (25 MB).".to_string());
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf).map_err(|e| format!("Dictionary file is not valid UTF-8: {}", e))
}

/// Download, validate, persist, and cache a Hunspell dictionary from the curated catalog.
pub async fn install_dictionary(requested_lang: &str) -> Result<SpellLanguageInfo, String> {
    let entry = find_catalog_entry(requested_lang).ok_or_else(|| {
        format!(
            "Unsupported dictionary language '{}'. Choose a language from the built-in catalog.",
            requested_lang
        )
    })?;

    // If OS already natively supports this exact canonical tag (including macOS 2-letter tags), no download needed.
    let os_langs = tauri::async_runtime::spawn_blocking(platform_impl::os_supported_languages)
        .await
        .unwrap_or_default();
    if os_langs
        .iter()
        .any(|l| canonicalize_lang_tag(l).eq_ignore_ascii_case(entry.tag))
    {
        return Ok(SpellLanguageInfo {
            tag: entry.tag.to_string(),
            label: entry.label.to_string(),
            installed: true,
            source: "system".to_string(),
        });
    }

    // If already downloaded locally and valid, return immediately.
    let tag_owned = entry.tag.to_string();
    let already_loaded = tauri::async_runtime::spawn_blocking({
        let t = tag_owned.clone();
        move || load_local_dictionary_by_tag(&t).is_some()
    })
    .await
    .unwrap_or(false);
    if already_loaded {
        return Ok(SpellLanguageInfo {
            tag: entry.tag.to_string(),
            label: entry.label.to_string(),
            installed: true,
            source: "downloaded".to_string(),
        });
    }

    // Ensure rustls ring CryptoProvider is installed before reqwest initializes TLS.
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }

    static DICT_HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    let client = if let Some(c) = DICT_HTTP_CLIENT.get() {
        c.clone()
    } else {
        let built = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(25))
            .user_agent(concat!("Screenplay/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| format!("Failed to initialize HTTP client: {}", e))?;
        DICT_HTTP_CLIENT.get_or_init(|| built).clone()
    };

    let aff_url = format!(
        "https://raw.githubusercontent.com/wooorm/dictionaries/main/dictionaries/{}/index.aff",
        entry.wooorm_dir
    );
    let dic_url = format!(
        "https://raw.githubusercontent.com/wooorm/dictionaries/main/dictionaries/{}/index.dic",
        entry.wooorm_dir
    );

    let client_for_aff = client.clone();
    let aff_task =
        tauri::async_runtime::spawn(
            async move { download_text_file(&client_for_aff, &aff_url).await },
        );
    let dic = match download_text_file(&client, &dic_url).await {
        Ok(d) => d,
        Err(e) => {
            aff_task.abort();
            return Err(e);
        }
    };
    let aff = aff_task
        .await
        .map_err(|e| format!("Dictionary download task failed: {}", e))??;

    // Parse & validate on a blocking thread, then save atomically under a lock with unique temp paths.
    let tag_for_save = entry.tag.to_string();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        use std::io::Write;
        let parsed = Arc::new(
            spellbook::Dictionary::new(&aff, &dic)
                .map_err(|e| format!("Invalid Hunspell dictionary '{}': {:?}", tag_for_save, e))?,
        );
        let _guard = DICT_INSTALL_SERIALIZE
            .get_or_init(|| Mutex::new(()))
            .lock()
            .map_err(|e| e.to_string())?;
        let dir = dictionaries_dir();
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed to create dictionaries folder: {}", e))?;
        let (aff_path, dic_path) = local_dict_paths(&tag_for_save)
            .ok_or_else(|| format!("Invalid dictionary tag '{}'", tag_for_save))?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let aff_tmp = dir.join(format!(
            "{}.{}.{}.aff.tmp",
            tag_for_save,
            std::process::id(),
            nonce
        ));
        let dic_tmp = dir.join(format!(
            "{}.{}.{}.dic.tmp",
            tag_for_save,
            std::process::id(),
            nonce
        ));

        let save_res = (|| -> Result<(), String> {
            let mut f_aff = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&aff_tmp)
                .map_err(|e| format!("Failed creating .aff temp file: {}", e))?;
            f_aff
                .write_all(aff.as_bytes())
                .map_err(|e| format!("Failed writing .aff file: {}", e))?;
            let _ = f_aff.sync_all();
            drop(f_aff);

            let mut f_dic = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&dic_tmp)
                .map_err(|e| format!("Failed creating .dic temp file: {}", e))?;
            f_dic
                .write_all(dic.as_bytes())
                .map_err(|e| format!("Failed writing .dic file: {}", e))?;
            let _ = f_dic.sync_all();
            drop(f_dic);

            fs::rename(&aff_tmp, &aff_path)
                .map_err(|e| format!("Failed saving .aff file: {}", e))?;
            fs::rename(&dic_tmp, &dic_path)
                .map_err(|e| format!("Failed saving .dic file: {}", e))?;
            Ok(())
        })();
        if let Err(err) = save_res {
            let _ = fs::remove_file(&aff_tmp);
            let _ = fs::remove_file(&dic_tmp);
            return Err(err);
        }
        if let Ok(mut cache) = local_dicts_cache().lock() {
            if cache.len() >= 3 && !cache.contains_key(&tag_for_save) {
                cache.clear();
            }
            cache.insert(tag_for_save, parsed);
        }
        invalidate_local_dict_lookup_caches();
        Ok(())
    })
    .await
    .map_err(|e| format!("Dictionary installation task failed: {}", e))??;

    Ok(SpellLanguageInfo {
        tag: entry.tag.to_string(),
        label: entry.label.to_string(),
        installed: true,
        source: "downloaded".to_string(),
    })
}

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

        let (word2, off2, sugs2) = parse_ispell_pipe_line("# xyzzyq 12", 5).expect("parse # line");
        assert_eq!(word2, "xyzzyq");
        assert_eq!(off2, 12);
        assert!(sugs2.is_empty());

        // Emoji takes 2 UTF-16 code units
        assert_eq!(char_offset_to_utf16("🎬 hello", 2), 3);
    }

    #[test]
    fn pure_rust_spellbook_checks_utf16_offsets_elisions_and_allcaps() {
        let aff = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\n";
        let dic = "6\nbonjour\nhomme\nmonde\nscène\nwell\nknown\n";
        let dict = spellbook::Dictionary::new(aff, dic).expect("parse mini dict");
        let extra_wl = HashSet::new();

        // Valid words: normal, ALL-CAPS, French elision, hyphenated compound, emoji offset + misspelled word
        let text = "🎬 BONJOUR l'homme well-known bonjoru";
        let issues = check_with_spellbook(&dict, text, &extra_wl, 3);
        assert_eq!(
            issues.len(),
            1,
            "expected only 'bonjoru' flagged: {:?}",
            issues
        );
        assert_eq!(issues[0].word, "bonjoru");
        // Emoji is 2 UTF-16 units
        let expected_start = text[..text.find("bonjoru").unwrap()].encode_utf16().count();
        assert_eq!(issues[0].start, expected_start);
        assert_eq!(issues[0].length, "bonjoru".len());
        assert!(
            issues[0].suggestions.iter().any(|s| s == "bonjour"),
            "expected 'bonjour' in suggestions: {:?}",
            issues[0].suggestions
        );
    }

    #[test]
    fn catalog_contains_major_languages_with_unique_tags() {
        let mut seen = HashSet::new();
        for entry in DICTIONARY_CATALOG {
            assert!(
                seen.insert(entry.tag.to_lowercase()),
                "duplicate catalog tag {}",
                entry.tag
            );
            assert!(!entry.label.is_empty());
            assert!(!entry.wooorm_dir.is_empty());
        }
        assert!(DICTIONARY_CATALOG.len() >= 35);
        assert_eq!(canonicalize_lang_tag("fr"), "fr-FR");
        assert_eq!(canonicalize_lang_tag("es"), "es-ES");
        assert_eq!(canonicalize_lang_tag("de"), "de-DE");
        assert_eq!(canonicalize_lang_tag("pt"), "pt-BR");
        assert_eq!(canonicalize_lang_tag("en_gb"), "en-GB");
    }

    #[test]
    fn spellcheck_audit_security_canonicalization_and_tokens() {
        // 1. Path traversal & Windows UNC / slash injection MUST be rejected
        assert!(!is_safe_lang_tag("../../evil"));
        assert!(!is_safe_lang_tag(r"\\attacker\share"));
        assert!(!is_safe_lang_tag("en/US"));
        assert!(!is_safe_lang_tag("a"));
        assert!(is_safe_lang_tag("en-US"));
        assert!(is_safe_lang_tag("sr-Latn"));
        assert!(local_dict_paths("../../evil").is_none());

        // 2. Two-letter OS tags canonicalize cleanly to standard dialect tags
        assert_eq!(canonicalize_lang_tag("en"), "en-US");
        assert_eq!(canonicalize_lang_tag("it"), "it-IT");
        assert_eq!(canonicalize_lang_tag("EN_US"), "en-US");

        // 3. Spellbook tokenizer: curly apostrophes, alphanumeric lens/ordinal tokens (35mm, 2nd),
        // double-dash splits, and bogus multi-letter apostrophe prefixes
        let aff = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\n";
        let dic = "6\nwouldn't\nhouse\nfast\nrun\nl'homme\nhomme\n";
        let dict = spellbook::Dictionary::new(aff, dic).expect("parse mini dict");
        let extra_wl = HashSet::new();

        let issues = check_with_spellbook(
            &dict,
            "WOULDN\u{2019}T 35mm 2nd fast--run l\u{2019}homme xyz'house",
            &extra_wl,
            3,
        );
        assert_eq!(
            issues.len(),
            1,
            "expected only bogus 'xyz\\'house' flagged, got: {:?}",
            issues
        );
        assert_eq!(issues[0].word, "xyz'house");

        // 4. DualDialogue left & right columns are scanned with accurate side + para index metadata
        let mut doc = Document::new_us_letter_screenplay();
        doc.blocks.clear();
        doc.blocks.push(ContentBlock::DualDialogue(
            screenplay_core::model::DualDialogueBlock {
                id: "dd1".to_string(),
                left: vec![
                    screenplay_core::model::Paragraph::new(
                        screenplay_core::model::ElementType::Character,
                        "ANNA",
                    ),
                    screenplay_core::model::Paragraph::new(
                        screenplay_core::model::ElementType::Dialogue,
                        "house badleft",
                    ),
                ],
                right: vec![
                    screenplay_core::model::Paragraph::new(
                        screenplay_core::model::ElementType::Character,
                        "MARCO",
                    ),
                    screenplay_core::model::Paragraph::new(
                        screenplay_core::model::ElementType::Dialogue,
                        "fast badright",
                    ),
                ],
            },
        ));
        let dd_issues =
            check_document_with_spellbook(&dict, &doc, &["ANNA".to_string(), "MARCO".to_string()]);
        assert_eq!(
            dd_issues.len(),
            2,
            "expected issues in both dual columns: {:?}",
            dd_issues
        );
        assert_eq!(dd_issues[0].block_index, 0);
        assert_eq!(dd_issues[0].dual_side.as_deref(), Some("left"));
        assert_eq!(dd_issues[0].dual_para_index, Some(1));
        assert_eq!(dd_issues[0].word, "badleft");
        assert_eq!(dd_issues[1].block_index, 0);
        assert_eq!(dd_issues[1].dual_side.as_deref(), Some("right"));
        assert_eq!(dd_issues[1].dual_para_index, Some(1));
        assert_eq!(dd_issues[1].word, "badright");
    }
}
