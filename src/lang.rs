// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The window's words in other languages. The code says everything in English;
//! what is drawn is looked up here on its way to the screen. What isn't known
//! stays English, and names of files and programs never come through here.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

mod words;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    English,
    Bangla,
    Hindi,
    Marathi,
    Gujarati,
    Punjabi,
    Tamil,
    Telugu,
    Kannada,
    Malayalam,
    Spanish,
    Portuguese,
    French,
    German,
    Russian,
    Turkish,
    Indonesian,
    Japanese,
    Korean,
    Chinese,
}

/// A language of the window.
pub struct Tongue {
    pub lang: Lang,
    /// What its own people call it.
    pub name: &'static str,
    /// Its number in Windows, without the country.
    windows: u16,
    /// Says which of the fonts' shapes are meant: Chinese and Japanese share signs.
    pub locale: &'static str,
    /// Its lines: English, a tab, and the same in this one. Empty for those
    /// that stand in `words`.
    lines: &'static str,
}

/// In the order of `Lang`.
pub static LANGS: [Tongue; 20] = [
    Tongue { lang: Lang::English, name: "English", windows: 0x09, locale: "en-us", lines: "" },
    Tongue { lang: Lang::Bangla, name: "বাংলা", windows: 0x45, locale: "bn-in", lines: "" },
    Tongue { lang: Lang::Hindi, name: "हिन्दी", windows: 0x39, locale: "hi-in", lines: "" },
    Tongue { lang: Lang::Marathi, name: "मराठी", windows: 0x4E, locale: "mr-in", lines: include_str!("lang/mr.txt") },
    Tongue { lang: Lang::Gujarati, name: "ગુજરાતી", windows: 0x47, locale: "gu-in", lines: include_str!("lang/gu.txt") },
    Tongue { lang: Lang::Punjabi, name: "ਪੰਜਾਬੀ", windows: 0x46, locale: "pa-in", lines: include_str!("lang/pa.txt") },
    Tongue { lang: Lang::Tamil, name: "தமிழ்", windows: 0x49, locale: "ta-in", lines: include_str!("lang/ta.txt") },
    Tongue { lang: Lang::Telugu, name: "తెలుగు", windows: 0x4A, locale: "te-in", lines: include_str!("lang/te.txt") },
    Tongue { lang: Lang::Kannada, name: "ಕನ್ನಡ", windows: 0x4B, locale: "kn-in", lines: include_str!("lang/kn.txt") },
    Tongue { lang: Lang::Malayalam, name: "മലയാളം", windows: 0x4C, locale: "ml-in", lines: include_str!("lang/ml.txt") },
    Tongue { lang: Lang::Spanish, name: "Español", windows: 0x0A, locale: "es-es", lines: include_str!("lang/es.txt") },
    Tongue { lang: Lang::Portuguese, name: "Português", windows: 0x16, locale: "pt-br", lines: include_str!("lang/pt.txt") },
    Tongue { lang: Lang::French, name: "Français", windows: 0x0C, locale: "fr-fr", lines: include_str!("lang/fr.txt") },
    Tongue { lang: Lang::German, name: "Deutsch", windows: 0x07, locale: "de-de", lines: include_str!("lang/de.txt") },
    Tongue { lang: Lang::Russian, name: "Русский", windows: 0x19, locale: "ru-ru", lines: include_str!("lang/ru.txt") },
    Tongue { lang: Lang::Turkish, name: "Türkçe", windows: 0x1F, locale: "tr-tr", lines: include_str!("lang/tr.txt") },
    Tongue { lang: Lang::Indonesian, name: "Indonesia", windows: 0x21, locale: "id-id", lines: include_str!("lang/id.txt") },
    Tongue { lang: Lang::Japanese, name: "日本語", windows: 0x11, locale: "ja-jp", lines: include_str!("lang/ja.txt") },
    Tongue { lang: Lang::Korean, name: "한국어", windows: 0x12, locale: "ko-kr", lines: include_str!("lang/ko.txt") },
    Tongue { lang: Lang::Chinese, name: "简体中文", windows: 0x04, locale: "zh-cn", lines: include_str!("lang/zh.txt") },
];

static NOW: AtomicU8 = AtomicU8::new(0);

pub fn set(l: Lang) {
    NOW.store(l as u8, Ordering::Relaxed);
}

pub fn now() -> Lang {
    tongue().lang
}

fn tongue() -> &'static Tongue {
    // Each stands at its own number.
    LANGS.get(usize::from(NOW.load(Ordering::Relaxed))).unwrap_or(&LANGS[0])
}

/// For whoever draws letters.
pub fn locale() -> &'static str {
    tongue().locale
}

/// The one Windows itself is in, if it is one of these.
pub fn of_windows() -> Lang {
    of(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() })
}

fn of(windows: u16) -> Lang {
    /// Taiwan, Hong Kong and Macau read other signs than ours.
    const OTHER_CHINESE: [u16; 3] = [0x0404, 0x0C04, 0x1404];
    if OTHER_CHINESE.contains(&windows) {
        return Lang::English;
    }
    LANGS.iter().find(|t| t.windows == windows & 0x3FF).map_or(Lang::English, |t| t.lang)
}

type Words = HashMap<&'static str, &'static str>;

fn words(l: Lang) -> Option<&'static Words> {
    static ALL: [OnceLock<Words>; LANGS.len()] = [const { OnceLock::new() }; LANGS.len()];
    let ours = || words::WORDS.iter().chain(&words::MONTHS);
    (l != Lang::English).then(|| {
        ALL[l as usize].get_or_init(|| match l {
            Lang::Bangla => ours().map(|w| (w.0, w.1)).collect(),
            Lang::Hindi => ours().map(|w| (w.0, w.2)).collect(),
            _ => LANGS[l as usize].lines.lines().filter_map(|l| l.split_once('\t')).collect(),
        })
    })
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// None: as Windows is.
    lang: Option<Lang>,
}

fn file() -> std::path::PathBuf {
    crate::kept::data_dir().join("settings.json")
}

/// Takes the language that was chosen last, or the one of Windows.
pub fn begin() {
    let kept: Kept = crate::kept::load(&file()).unwrap_or_default();
    set(kept.lang.unwrap_or_else(of_windows));
}

/// From now on, and the next time too.
pub fn choose(l: Lang) -> std::io::Result<()> {
    set(l);
    crate::kept::save(&file(), &Kept { lang: Some(l) })
}

/// Around a name in a line of ours. No name of a file or a program has them.
const NAME: (char, char) = ('\u{2068}', '\u{2069}');

/// The name of a program or a file for a line of ours: whatever it is called,
/// it stays as it is.
pub fn named(name: &str) -> String {
    format!("{}{}{}", NAME.0, name.replace([NAME.0, NAME.1], ""), NAME.1)
}

/// What stands in the place of a name while the line is looked up.
const HELD: std::ops::RangeInclusive<char> = '\u{F8E0}'..='\u{F8FF}';

/// The line with a sign in place of each name, and the names.
fn without_names(s: &str) -> (String, Vec<&str>) {
    let (mut out, mut names, mut rest) = (String::new(), Vec::new(), s);
    while let Some(((from, sign), to)) = rest.find(NAME.0).zip(HELD.clone().nth(names.len())).and_then(|f| Some((f, rest.find(NAME.1)?))).filter(|((from, _), to)| from < to) {
        out += &rest[..from];
        out.push(sign);
        names.push(&rest[from + NAME.0.len_utf8()..to]);
        rest = &rest[to + NAME.1.len_utf8()..];
    }
    (out + rest, names)
}

/// The words in the language of the window.
pub fn tr(s: &str) -> Cow<'_, str> {
    if !s.contains(NAME.0) {
        return plain(s);
    }
    let (line, names) = without_names(s);
    let line = plain(&line).into_owned();
    let back = |c: char| HELD.clone().position(|h| h == c).and_then(|i| names.get(i));
    Cow::Owned(line.chars().fold(String::new(), |mut out, c| {
        match back(c) {
            Some(name) => out.push_str(name),
            None => out.push(c),
        }
        out
    }))
}

fn plain(s: &str) -> Cow<'_, str> {
    let Some(words) = words(now()) else { return Cow::Borrowed(s) };
    match found(words, s) {
        Some(t) => Cow::Owned(t),
        None => {
            #[cfg(test)]
            missed(s);
            Cow::Borrowed(s)
        }
    }
}

/// Parts of a line are told one by one.
const BETWEEN: [&str; 2] = ["  ·  ", " · "];

fn found(words: &Words, s: &str) -> Option<String> {
    if s.trim().is_empty() {
        return Some(s.to_string());
    }
    if let Some(t) = words.get(s) {
        return Some(t.to_string());
    }
    if let Some(between) = BETWEEN.iter().find(|b| s.contains(**b)) {
        let parts: Vec<(&str, Option<String>)> = s.split(between).map(|p| (p, found(words, p))).collect();
        // Beside what is known, the rest is a name.
        return parts.iter().any(|p| p.1.is_some()).then(|| parts.into_iter().map(|(p, t)| t.unwrap_or_else(|| p.to_string())).collect::<Vec<_>>().join(between));
    }
    // An arrow says how a column is sorted.
    if let Some((title, arrow)) = s.rsplit_once(' ').filter(|(_, a)| ["↓", "↑"].contains(a)) {
        return found(words, title).map(|t| format!("{t} {arrow}"));
    }
    let (pattern, held) = pattern(s);
    if pattern != "#" && pattern.chars().all(|c| "#@ ,()/+–-".contains(c)) {
        // Only numbers.
        return Some(s.to_string());
    }
    // Dates are held like numbers; their months are words.
    let held: Vec<String> = held.into_iter().map(|h| h.split(' ').map(|p| if is_month(p) { words.get(p).copied().unwrap_or(p) } else { p }).collect::<Vec<_>>().join(" ")).collect();
    if pattern == "#" {
        return held.into_iter().next();
    }
    if let Some(t) = words.get(pattern.as_str()) {
        return Some(filled(t, &held));
    }
    // What happens to somebody whose name comes first.
    const ENDS: [&str; 2] = [" is still running", " can't be ended"];
    if let Some((name, t)) = ENDS.iter().find_map(|end| Some((s.strip_suffix(end)?, words.get(format!("@{end}").as_str())?))) {
        return Some(filled(t, &[name.to_string()]));
    }
    // The first word tells what is done, the rest is what with.
    let (first, rest) = s.split_once(' ')?;
    if let Some(t) = words.get(format!("{first} @").as_str()) {
        return Some(filled(t, &[rest.to_string()]));
    }
    // "PDF file"
    let (end, file) = s.rsplit_once(' ')?;
    (file == "file" && end == end.to_uppercase()).then(|| words.get("@ file").map(|t| filled(t, &[end.to_string()])))?
}

/// What stands for numbers (`#`) and for names in quotes (`@`) in a line, and
/// what those were.
fn pattern(s: &str) -> (String, Vec<String>) {
    const UNITS: [&str; 19] = [" W", " KB/s", " MB/s", " GB/s", " KB", " MB", " GB", " TB", " GHz", " MHz", " MT/s", "%", " °C", " ms", " min", " million", " h", " d", " s"];
    // " min", but not the beginning of " minutes".
    let unit = |s: &str| UNITS.iter().find(|u| s.strip_prefix(**u).is_some_and(|after| !after.starts_with(char::is_alphanumeric))).map_or(0, |u| u.len());
    let digits = |s: &str| {
        let n = s.find(|c: char| !(c.is_ascii_digit() || ".,:".contains(c))).unwrap_or(s.len());
        // A dot or comma at its end belongs to the line.
        s[..n].trim_end_matches(['.', ',', ':']).len()
    };
    let (mut out, mut held) = (String::new(), Vec::new());
    let mut rest = s;
    let mut before = ' ';
    while let Some(c) = rest.chars().next() {
        if HELD.contains(&c) {
            held.push(c.to_string());
            out.push('@');
            rest = &rest[c.len_utf8()..];
            before = c;
            continue;
        }
        if c == '“' && let Some(end) = rest.find('”') {
            let end = end + '”'.len_utf8();
            held.push(rest[..end].to_string());
            out.push('@');
            rest = &rest[end..];
            before = '”';
            continue;
        }
        if c.is_ascii_digit() && !before.is_alphanumeric() {
            let mut n = digits(rest);
            let month = rest[n..].get(..4).filter(|m| m.starts_with(' ') && is_month(&m[1..]) && !rest[n + 4..].starts_with(char::is_alphanumeric));
            if month.is_some() {
                n += 4;
                // The year, and the time.
                while rest[n..].strip_prefix(' ').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())) {
                    n += 1 + digits(&rest[n + 1..]);
                }
            } else {
                n += unit(&rest[n..]);
                // "3 h 12 min" is one.
                while let Some(r) = rest[n..].strip_prefix(' ').filter(|r| digits(r) > 0 && unit(&r[digits(r)..]) > 0 && rest[..n].ends_with(char::is_alphabetic)) {
                    n += 1 + digits(r) + unit(&r[digits(r)..]);
                }
            }
            held.push(rest[..n].to_string());
            out.push('#');
            rest = &rest[n..];
            before = '0';
            continue;
        }
        out.push(c);
        before = c;
        rest = &rest[c.len_utf8()..];
    }
    (out, held)
}

fn is_month(s: &str) -> bool {
    words::MONTHS.iter().any(|m| m.0 == s)
}

/// Puts back what was held: in the order it came in, or where the line says so
/// with `{1}`, `{2}`, as other languages have another order.
fn filled(t: &str, held: &[String]) -> String {
    let (mut out, mut next, mut rest) = (String::new(), held.iter(), t);
    while let Some(c) = rest.chars().next() {
        if let Some((one, after)) = placed(rest).and_then(|(n, after)| Some((held.get(n)?, after))) {
            out.push_str(one);
            rest = after;
            continue;
        }
        match if c == '#' || c == '@' { next.next() } else { None } {
            Some(h) => out.push_str(h),
            None => out.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// `{2}…`: the second, which is number 1, and what comes after it.
fn placed(s: &str) -> Option<(usize, &str)> {
    let (n, after) = s.strip_prefix('{')?.split_once('}')?;
    Some((n.parse::<usize>().ok()?.checked_sub(1)?, after))
}

#[cfg(test)]
static MISSED: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

#[cfg(test)]
fn missed(s: &str) {
    MISSED.lock().unwrap().insert(s.to_string());
}

/// What was drawn and isn't known in this language.
#[cfg(test)]
pub fn take_missed() -> Vec<String> {
    std::mem::take(&mut *MISSED.lock().unwrap()).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_found_by_its_parts_its_numbers_and_its_names() {
        let words: Words = [("# items", "#টি জিনিস"), ("Open", "খুলুন"), ("Nothing is called @", "@ নামে কিছু নেই"), ("Packing @", "প্যাক হচ্ছে @"), ("@ file", "@ ফাইল"), ("# chosen, #", "#টি বাছা, #"), ("Size", "আকার"), ("# used", "# ভরা")].into();
        let f = |s: &str| found(&words, s);
        assert_eq!(f("8 items · 3 chosen, 1.2 GB").as_deref(), Some("8টি জিনিস · 3টি বাছা, 1.2 GB"));
        assert_eq!(f("Nothing is called “8 # x”").as_deref(), Some("“8 # x” নামে কিছু নেই"));
        assert_eq!(f("Packing My trip.zip").as_deref(), Some("প্যাক হচ্ছে My trip.zip"));
        assert_eq!((f("MP4 file").as_deref(), f("Size ↓").as_deref(), f("293.0 GB used").as_deref()), (Some("MP4 ফাইল"), Some("আকার ↓"), Some("293.0 GB ভরা")));
        let words: Words = [("# only. All # days", "শুধু #। সব # দিন"), ("Dec", "ডিসে"), ("on for #", "# ধরে চালু"), ("The last # minutes", "গত # মিনিট"), ("@ is still running", "@ এখনও চলছে")].into();
        let g = |s: &str| found(&words, s);
        assert_eq!((g("13 Dec only. All 30 days").as_deref(), g("12 Dec 2025 13:30").as_deref()), (Some("শুধু 13 ডিসে। সব 30 দিন"), Some("12 ডিসে 2025 13:30")));
        assert_eq!((g("on for 3 h 12 min").as_deref(), g("The last 5 minutes").as_deref(), g("My App is still running").as_deref()), (Some("3 h 12 min ধরে চালু"), Some("গত 5 মিনিট"), Some("My App এখনও চলছে")));
        assert_eq!((f("12,400").as_deref(), f("Browser · 24 items").as_deref(), f("something else"), f("a file")), (Some("12,400"), Some("Browser · 24টি জিনিস"), None, None));
    }

    #[test]
    fn a_name_in_a_line_is_never_taken_for_words() {
        let whole = format!("Ending {}… · {}", named("Disk · 5 “x”"), named("Settings"));
        let (line, names) = without_names(&whole);
        assert_eq!((line.as_str(), &names[..]), ("Ending \u{F8E0}… · \u{F8E1}", &["Disk · 5 “x”", "Settings"][..]));
        // In English only the signs go.
        assert_eq!(tr(&format!("{} · PID 5", named("Settings"))), "Settings · PID 5");
        let words: Words = [("Ending @", "বন্ধ হচ্ছে @"), ("Settings", "সেটিংস"), ("@ is still running", "@ এখনও চলছে")].into();
        assert_eq!(found(&words, "Ending \u{F8E0}…").as_deref(), Some("বন্ধ হচ্ছে \u{F8E0}…"));
        assert_eq!(found(&words, "\u{F8E0} is still running").as_deref(), Some("\u{F8E0} এখনও চলছে"));
        assert_eq!(found(&words, "\u{F8E0} · PID 5").as_deref().unwrap_or("\u{F8E0} · PID 5"), "\u{F8E0} · PID 5");
        for odd in ["\u{2068}", "\u{2069}\u{2068}", "\u{2068}a", "ছ\u{2068}ব\u{2069}ি"] {
            let _ = (tr(odd), pattern(odd));
        }
    }

    #[test]
    fn a_line_may_have_its_names_in_another_order() {
        let held = ["5".to_string(), "“a {1} #”".to_string()];
        assert_eq!(filled("# of @", &held), "5 of “a {1} #”");
        assert_eq!(filled("{2} の {1} 個", &held), "“a {1} #” の 5 個");
        assert_eq!((filled("{3} {x} {", &held).as_str(), filled("100 # {", &[]).as_str()), ("{3} {x} {", "100 # {"));
    }

    #[test]
    fn windows_language_is_taken_when_it_is_one_of_ours() {
        assert_eq!((of(0x0409), of(0x0445), of(0x0449), of(0x080A), of(0x0416)), (Lang::English, Lang::Bangla, Lang::Tamil, Lang::Spanish, Lang::Portuguese));
        assert_eq!((of(0x0804), of(0x0404), of(0x041D)), (Lang::Chinese, Lang::English, Lang::English), "Swedish isn't there");
        for (i, t) in LANGS.iter().enumerate() {
            assert_eq!(t.lang as usize, i, "{}", t.name);
            assert!(LANGS[i + 1..].iter().all(|o| o.name != t.name && o.windows != t.windows && o.locale != t.locale));
        }
    }

    fn places(s: &str) -> String {
        s.chars().filter(|c| "#@".contains(*c)).collect()
    }

    /// `#` and `@` in the same order, or all of them by number.
    fn has_the_same_places(line: &str, en: &str) -> bool {
        let n = places(en).len();
        let numbered = || places(line).is_empty() && (1..=n).all(|i| line.matches(&format!("{{{i}}}")).count() == 1);
        places(line) == places(en) && !line.contains('{') || n > 0 && numbered()
    }

    #[test]
    fn every_language_has_every_line_once() {
        for t in LANGS.iter().filter(|t| !t.lines.is_empty()) {
            let all = words(t.lang).unwrap();
            assert_eq!(t.lines.lines().count(), all.len(), "{}: a line is there twice, or has no tab", t.name);
            for (en, ..) in words::WORDS.iter().chain(&words::MONTHS) {
                let line = all.get(en).unwrap_or_else(|| panic!("{}: {en} is missing", t.name));
                assert!(!line.trim().is_empty() && has_the_same_places(line, en), "{}: {en}: {line}", t.name);
            }
            assert_eq!(all.len(), words::WORDS.len() + words::MONTHS.len(), "{}: a line that no longer exists", t.name);
        }
    }

    #[test]
    fn every_line_is_there_once_with_as_many_places_in_each_language() {
        let mut seen = std::collections::HashSet::new();
        let twice: Vec<_> = words::WORDS.iter().filter(|w| !seen.insert(w.0)).map(|w| w.0).collect();
        assert!(twice.is_empty(), "{twice:?}");
        for (en, bn, hi) in words::WORDS.iter().chain(&words::MONTHS) {
            assert!(!bn.is_empty() && !hi.is_empty() && tr(en) == *en, "{en}");
        }
        let mixed: Vec<_> = words::WORDS.iter().chain(&words::MONTHS).filter(|(en, bn, hi)| !has_the_same_places(bn, en) || !has_the_same_places(hi, en)).map(|w| w.0).collect();
        assert!(mixed.is_empty(), "{mixed:#?}");
    }
}
