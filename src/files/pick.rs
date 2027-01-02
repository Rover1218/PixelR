// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The explorer as the window in which another program asks for a file to open,
//! a name to save under, or a folder. Windows loads our library into that program
//! (the folder `dialog`), which starts `pixelr --pick` with the name of a pipe:
//! what is asked comes through it, and the answer goes back. This decides (pure)
//! what an answer is.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::ops::bad_name;
use super::view::Cmd;
use crate::ui::field::Field;

/// Starts this window; the pipe's name follows.
pub const PICK: &str = "--pick";
/// All pipes of ours begin with this: nothing else is ever opened.
pub const PIPE: &str = r"\\.\pipe\PixelR-pick-";
/// Many names can be chosen at once.
const MOST: usize = 30_000;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Open,
    Save,
    Folder,
}

/// One kind of files: "Text files" and "*.txt;*.md".
#[derive(Deserialize, Clone, PartialEq, Eq, Debug, Default)]
#[serde(default)]
pub struct Filter {
    pub name: String,
    pub spec: String,
}

/// What the library asks, as `dialog/src/proto.rs` has it.
#[derive(Deserialize, Clone, PartialEq, Eq, Debug, Default)]
#[serde(default)]
pub struct Request {
    pub mode: Mode,
    pub multi: bool,
    pub title: String,
    pub ok_label: String,
    pub folder: Option<String>,
    pub file_name: String,
    pub filters: Vec<Filter>,
    /// The first is 1.
    pub filter_index: u32,
    pub default_ext: String,
    pub overwrite_prompt: bool,
    pub owner: isize,
    /// The program that asks, like "notepad.exe".
    pub app: String,
    /// It takes a folder too, and its button says this for one.
    pub folder_label: String,
    /// The folder is the program's own choice, not only where one could begin.
    pub folder_from_app: Option<bool>,
}

#[derive(Serialize, Clone, PartialEq, Debug, Default)]
pub struct Answer {
    pub ok: bool,
    pub paths: Vec<String>,
    pub filter_index: u32,
    /// Windows' own window is to come instead.
    pub windows: bool,
}

/// What has no place here: a file is chosen, and nothing else begun.
pub fn is_out_of_place(cmd: Cmd) -> bool {
    use Cmd::*;
    matches!(cmd, TwoPanes | OtherPane | CopyOver | MoveOver | Compare | SyncWith | SyncPanes | Connect | Send | Get | Share | GetNear | SendAway | GetAway | Map | Doubles | Pack(_) | PackWith | Unpack | UnpackFree | Convert | OpenWith | RunAs | Duplicate | Gather | CopyTo | MoveTo | MakeLink | OnDesktop | Checksum | Turn(_) | OnePdf | Wallpaper | Slides | TextOut | Mount | KeepSearch)
}

/// What a press of the button comes to.
#[derive(Clone, PartialEq, Debug)]
pub enum Outcome {
    Nothing,
    /// A folder was meant: it is opened.
    Go(PathBuf),
    Answer(Vec<PathBuf>),
    /// There is one with this name: is it to be replaced?
    Replaces(PathBuf),
    Trouble(String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Pick {
    pub ask: Request,
    pub name: Field,
    /// Which of the kinds.
    pub kind: usize,
    /// All kinds are shown to choose from.
    pub shows_kinds: bool,
    /// Letters go to the name, not to the search.
    pub typing: bool,
    /// The name is that of what was clicked: in another folder it says nothing.
    follows: bool,
}

/// Whether `name` is like one of the patterns in "*.txt;*.md".
fn is_like(spec: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    spec.split(';').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).any(|p| p == "*.*" || glob(&p, &name))
}

/// `*` is any letters, `?` is one. However many stars there are, it only ever
/// goes back to the last one.
fn glob(p: &str, s: &str) -> bool {
    let (p, s): (Vec<char>, Vec<char>) = (p.chars().collect(), s.chars().collect());
    let (mut i, mut at, mut star) = (0, 0, None);
    while at < s.len() {
        match (p.get(i), star) {
            (Some('*'), _) => {
                star = Some((i, at));
                i += 1;
            }
            (Some(c), _) if *c == '?' || *c == s[at] => (i, at) = (i + 1, at + 1),
            // The star before takes one letter more.
            (_, Some((from, took))) => {
                star = Some((from, took + 1));
                (i, at) = (from + 1, took + 1);
            }
            _ => return false,
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

fn is_shortcut(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
}

/// "*.jpg;*.jpeg" begins with "jpg".
fn first_end(spec: &str) -> Option<&str> {
    spec.split(';').map(str::trim).find_map(|p| p.strip_prefix("*.").filter(|e| !e.is_empty() && !e.contains(['*', '?'])))
}

/// `"a.txt" "b.txt"`, or one name as it is.
fn names_in(text: &str) -> Vec<String> {
    let text = text.trim();
    if !text.starts_with('"') {
        return Some(text.to_string()).filter(|t| !t.is_empty()).into_iter().collect();
    }
    text.split('"').skip(1).step_by(2).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect()
}

impl Pick {
    pub fn new(ask: Request) -> Pick {
        let mut name = Field::with_room(MOST);
        name.set(&ask.file_name);
        // The first letter that is typed takes its place.
        name.choose_all();
        let kind = (ask.filter_index.max(1) as usize - 1).min(ask.filters.len().saturating_sub(1));
        Pick { typing: ask.mode == Mode::Save, name, kind, shows_kinds: false, follows: false, ask }
    }

    pub fn spec(&self) -> &str {
        self.ask.filters.get(self.kind).map_or("", |f| &f.spec)
    }

    /// Whether something in a folder is shown.
    pub fn shows(&self, name: &str, is_dir: bool) -> bool {
        // A shortcut may lead to a folder, or to such a file.
        is_dir || (self.ask.mode == Mode::Open && is_shortcut(Path::new(name))) || (self.ask.mode != Mode::Folder && (self.spec().is_empty() || is_like(self.spec(), name)))
    }

    /// What the window is called.
    pub fn title(&self) -> &str {
        match (self.ask.title.trim(), self.ask.mode) {
            ("", Mode::Open) => "Open a file",
            ("", Mode::Save) => "Save as",
            ("", Mode::Folder) => "Choose a folder",
            (own, _) => own,
        }
    }

    /// What the button says: the program's own words, without the mark for a key.
    /// The second: they are the program's.
    pub fn verb(&self) -> (String, bool) {
        let own = self.ask.ok_label.replace('&', "");
        if !own.trim().is_empty() {
            return (own.trim().to_string(), true);
        }
        let ours = match self.ask.mode {
            Mode::Open => "Open",
            Mode::Save => "Save",
            Mode::Folder => "Choose this folder",
        };
        (ours.into(), false)
    }

    /// What of these can be the answer.
    fn fit<'a>(&self, chosen: &'a [(PathBuf, bool)]) -> impl Iterator<Item = &'a PathBuf> {
        let (only_folders, folders) = (self.ask.mode == Mode::Folder, !self.ask.folder_label.is_empty());
        chosen.iter().filter(move |(_, is_dir)| if only_folders { *is_dir } else { !is_dir || folders }).map(|c| &c.0)
    }

    /// Something was chosen in the list: the name says what.
    pub fn follow(&mut self, here: Option<&Path>, chosen: &[(PathBuf, bool)]) {
        let all: Vec<String> = self
            .fit(chosen)
            // What was found lies elsewhere.
            .map(|p| if p.parent() == here { p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned() } else { p.display().to_string() })
            .collect();
        match &all[..] {
            [] => return,
            [one] => self.name.set(one),
            many => self.name.set(&many.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(" ")),
        }
        self.follows = true;
    }

    /// One has gone to another folder.
    pub fn went(&mut self) {
        if std::mem::take(&mut self.follows) && self.ask.mode != Mode::Save {
            self.name.clear();
        }
        self.shows_kinds = false;
    }

    pub fn insert(&mut self, text: &str) {
        self.follows = false;
        self.name.insert(text);
    }

    /// What is left of a name after this is what was typed, not what was clicked.
    pub fn delete(&mut self, word: bool) {
        self.follows = false;
        self.name.delete(word);
    }

    /// The same for the letters after the caret.
    pub fn erase(&mut self, word: bool) {
        self.follows = false;
        self.name.erase(word);
    }

    pub fn clear(&mut self) {
        self.follows = false;
        self.name.clear();
    }

    pub fn choose_kind(&mut self, kind: usize) {
        self.shows_kinds = false;
        self.kind = kind.min(self.ask.filters.len().saturating_sub(1));
    }

    pub fn answer(&self, paths: &[PathBuf]) -> Answer {
        Answer { ok: !paths.is_empty(), paths: paths.iter().map(|p| p.display().to_string()).collect(), filter_index: self.kind as u32 + 1, windows: false }
    }

    /// What the button does now. `here`: the folder that is shown; `look` says
    /// what lies somewhere: nothing, a file or (true) a folder; `is_known`:
    /// whether Windows knows files that end like this; `leads_to`: where a
    /// shortcut leads.
    pub fn decide(&self, here: Option<&Path>, chosen: &[(PathBuf, bool)], look: impl Fn(&Path) -> Option<bool>, is_known: impl Fn(&str) -> bool, leads_to: impl Fn(&Path) -> Option<PathBuf>) -> Outcome {
        // What was clicked is meant itself, however it is called: "a." isn't "a",
        // and of very many the box holds only some.
        let clicked: Vec<PathBuf> = if self.follows { self.fit(chosen).cloned().collect() } else { Vec::new() };
        let names = if clicked.is_empty() { names_in(&self.name.text) } else { clicked.iter().map(|p| p.display().to_string()).collect() };
        let trouble = |why: String| Outcome::Trouble(why);
        let takes_folders = self.ask.mode == Mode::Folder || !self.ask.folder_label.is_empty();
        if names.is_empty() {
            return match (chosen, here, self.ask.mode) {
                ([(one, true)], _, _) if takes_folders => Outcome::Answer(vec![one.clone()]),
                ([(one, true)], _, _) => Outcome::Go(one.clone()),
                (_, Some(here), Mode::Folder) => Outcome::Answer(vec![here.to_path_buf()]),
                (_, None, Mode::Folder) => trouble("Open a folder on this PC first.".into()),
                _ => Outcome::Nothing,
            };
        }
        let was_clicked = !clicked.is_empty();
        let mut whole = clicked;
        for n in names.iter().filter(|_| !was_clicked) {
            let p = Path::new(n);
            whole.push(match here {
                _ if p.is_absolute() => p.to_path_buf(),
                // ".." and "folder\file" are ways too.
                Some(here) => std::path::absolute(here.join(p)).unwrap_or_else(|_| here.join(p)),
                None => return trouble("Open a folder on this PC first.".into()),
            });
        }
        if self.ask.mode == Mode::Save {
            return self.save_as(&whole, look, is_known);
        }
        // A shortcut stands for what it leads to.
        for w in &mut whole {
            if is_shortcut(w)
                && let Some(to) = leads_to(w).filter(|to| look(to).is_some())
            {
                *w = to;
            }
        }
        if let [one] = &whole[..]
            && look(one) == Some(true)
        {
            return if takes_folders { Outcome::Answer(whole) } else { Outcome::Go(one.clone()) };
        }
        if whole.len() > 1 && !self.ask.multi {
            return trouble("Only one can be chosen here.".into());
        }
        let mut found = Vec::new();
        for (p, name) in whole.into_iter().zip(&names) {
            let ends = [self.ask.default_ext.as_str(), first_end(self.spec()).unwrap_or("")];
            let with = |end: &str| PathBuf::from(format!("{}.{end}", p.display()));
            let there = match (look(&p), self.ask.mode) {
                (Some(false), Mode::Folder) => return trouble(format!("“{name}” is a file")),
                (Some(true), Mode::Open) => return trouble("Folders and files can't be chosen together.".into()),
                (Some(_), _) => Some(p.clone()),
                (None, Mode::Folder) => None,
                (None, _) => ends.iter().filter(|e| !e.is_empty()).map(|e| with(e)).find(|p| look(p) == Some(false)),
            };
            match there {
                Some(p) => found.push(p),
                None => return trouble(format!("There is nothing called “{name}” here")),
            }
        }
        Outcome::Answer(found)
    }

    fn save_as(&self, whole: &[PathBuf], look: impl Fn(&Path) -> Option<bool>, is_known: impl Fn(&str) -> bool) -> Outcome {
        let [one] = whole else { return Outcome::Trouble("Only one can be chosen here.".into()) };
        if look(one) == Some(true) {
            return Outcome::Go(one.clone());
        }
        let name = one.file_name().unwrap_or_default().to_string_lossy();
        if let Some(why) = bad_name(&name) {
            return Outcome::Trouble(why.into());
        }
        if one.parent().is_none_or(|d| look(d) != Some(true)) {
            return Outcome::Trouble("The folder for it isn't there.".into());
        }
        let file = self.with_end(one, is_known);
        match look(&file) {
            Some(true) => Outcome::Trouble("There is a folder with this name.".into()),
            // Written over it would lead nowhere any more.
            Some(false) if is_shortcut(&file) => Outcome::Trouble("That is a shortcut. Choose the file it leads to.".into()),
            Some(false) if self.ask.overwrite_prompt => Outcome::Replaces(file),
            _ => Outcome::Answer(vec![file]),
        }
    }

    /// A name without an ending gets the one of the kind that is chosen. "v1.2"
    /// has none, as nothing is of the kind "2".
    fn with_end(&self, file: &Path, is_known: impl Fn(&str) -> bool) -> PathBuf {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        // A program that doesn't say which adds it itself.
        if self.ask.default_ext.is_empty() {
            return file.to_path_buf();
        }
        let has = Path::new(&*name).extension().map(|e| e.to_string_lossy().into_owned());
        let is_any = self.spec().split(';').any(|p| ["*", "*.*"].contains(&p.trim()));
        if has.is_some_and(|e| (!is_any && is_like(self.spec(), &name)) || is_known(&e)) {
            return file.to_path_buf();
        }
        let end = first_end(self.spec()).unwrap_or(&self.ask.default_ext);
        file.with_file_name(format!("{name}.{end}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(mode: Mode, change: impl FnOnce(&mut Request)) -> Pick {
        let kinds = [("Text files", "*.txt;*.md"), ("All files", "*.*")].map(|(n, s)| Filter { name: n.into(), spec: s.into() });
        let mut ask = Request { mode, filters: kinds.into(), filter_index: 1, default_ext: "txt".into(), overwrite_prompt: true, ..Request::default() };
        change(&mut ask);
        Pick::new(ask)
    }

    /// `C:\Work` with a folder and some files in it.
    fn look(p: &Path) -> Option<bool> {
        match p.to_str()? {
            r"C:\Work" | r"C:\Work\in" | r"C:\" => Some(true),
            r"C:\Work\a.txt" | r"C:\Work\b.md" | r"C:\Work\in\deep.txt" | r"C:\Work\picture.png" | r"C:\Work\report." | r"C:\Work\to in.lnk" | r"C:\Work\to a.lnk" => Some(false),
            _ => None,
        }
    }

    fn leads(p: &Path) -> Option<PathBuf> {
        match p.file_name()?.to_str()? {
            "to in.lnk" => Some(r"C:\Work\in".into()),
            "to a.lnk" => Some(r"C:\Work\a.txt".into()),
            _ => None,
        }
    }

    fn press(p: &Pick, name: &str) -> Outcome {
        let mut p = p.clone();
        p.name.set(name);
        p.decide(Some(Path::new(r"C:\Work")), &[], look, |e| ["png", "txt", "log", "lnk"].contains(&e), leads)
    }

    fn answer(paths: &[&str]) -> Outcome {
        Outcome::Answer(paths.iter().map(PathBuf::from).collect())
    }

    #[test]
    fn what_the_library_asks_is_read() {
        let json = r#"{"mode":"Save","multi":false,"title":"Save","ok_label":"&Save","folder":"C:\\Work","file_name":"a.txt","filters":[{"name":"Text","spec":"*.txt"}],"filter_index":1,"default_ext":"txt","overwrite_prompt":true,"owner":66,"app":"x.exe","folder_label":"","folder_from_app":true}"#;
        let ask: Request = serde_json::from_str(json).unwrap();
        assert_eq!((ask.mode, ask.owner, ask.filters.len(), ask.folder_from_app), (Mode::Save, 66, 1, Some(true)));
        let p = Pick::new(ask);
        assert_eq!((p.verb(), p.name.text.as_str(), p.name.chosen(), p.typing), (("Save".into(), true), "a.txt", "a.txt", true));
        let said = serde_json::to_string(&p.answer(&[r"C:\Work\ছবি.txt".into()])).unwrap();
        assert_eq!(said, r#"{"ok":true,"paths":["C:\\Work\\ছবি.txt"],"filter_index":1,"windows":false}"#);
        assert!(!p.answer(&[]).ok);
        // What isn't said is as if it weren't wanted.
        assert_eq!(serde_json::from_str::<Request>("{}").unwrap(), Request::default());
    }

    #[test]
    fn a_name_that_was_changed_is_what_counts_and_not_what_was_clicked() {
        let clicked = [(PathBuf::from(r"C:\Work\a.txt"), false)];
        let decide = |p: &Pick| p.decide(Some(Path::new(r"C:\Work")), &clicked, look, |e| e == "txt", leads);
        let mut p = pick(Mode::Save, |a| a.overwrite_prompt = false);
        p.follow(Some(Path::new(r"C:\Work")), &clicked);
        assert_eq!(decide(&p), answer(&[r"C:\Work\a.txt"]));
        // "a.txt" becomes "a.t", and then nothing.
        p.name.go(crate::ui::field::Go::End, false);
        p.delete(false);
        p.delete(false);
        assert_ne!(decide(&p), answer(&[r"C:\Work\a.txt"]));
        p.follow(Some(Path::new(r"C:\Work")), &clicked);
        p.clear();
        assert_ne!(decide(&p), answer(&[r"C:\Work\a.txt"]));
    }

    #[test]
    fn only_files_of_the_kind_are_shown() {
        let mut p = pick(Mode::Open, |_| ());
        assert!(p.shows("Notes.TXT", false) && p.shows("read me.md", false) && p.shows("Pictures", true));
        assert!(!p.shows("a.png", false) && !p.shows("txt", false));
        p.choose_kind(1);
        assert!(p.shows("a.png", false) && p.shows("no ending", false));
        assert!(pick(Mode::Open, |r| r.filters.clear()).shows("anything", false));
        let f = pick(Mode::Folder, |_| ());
        assert!(f.shows("Pictures", true) && !f.shows("a.txt", false));
        assert!(is_like("report-??.pdf", "Report-০১.pdf") && !is_like("report-??.pdf", "report-1.pdf") && is_like("*", "x") && !is_like("a*b", "abc"));
        // One that would take for ever if every star were tried with every letter.
        let began = std::time::Instant::now();
        assert!(!is_like(&"*a".repeat(30), &"a".repeat(29)) && is_like(&"*a".repeat(30), &"ab".repeat(29).replace('b', "a")) && !is_like(&format!("{}b", "a*".repeat(60)), &"a".repeat(250)));
        assert!(began.elapsed().as_secs() < 1);
    }

    #[test]
    fn a_file_is_opened_and_a_folder_gone_into() {
        let p = pick(Mode::Open, |_| ());
        assert_eq!(press(&p, "a.txt"), answer(&[r"C:\Work\a.txt"]));
        assert_eq!(press(&p, "a"), answer(&[r"C:\Work\a.txt"]), "the ending is added");
        assert_eq!(press(&p, r"in\deep.txt"), answer(&[r"C:\Work\in\deep.txt"]));
        assert_eq!(press(&p, r"in\..\b.md"), answer(&[r"C:\Work\b.md"]));
        assert_eq!(press(&p, "in"), Outcome::Go(r"C:\Work\in".into()));
        assert_eq!(press(&p, r"C:\Work"), Outcome::Go(r"C:\Work".into()));
        assert!(matches!(press(&p, "none.txt"), Outcome::Trouble(w) if w.contains("“none.txt”")));
        assert_eq!(press(&p, "  "), Outcome::Nothing);
        assert!(matches!(press(&p, r#""a.txt" "b.md""#), Outcome::Trouble(_)), "one only");
        let many = pick(Mode::Open, |r| r.multi = true);
        assert_eq!(press(&many, r#""a.txt" "b.md""#), answer(&[r"C:\Work\a.txt", r"C:\Work\b.md"]));
        // On Home nothing lies anywhere, but a whole path is one.
        assert!(matches!(Pick { name: Field::holding("a.txt", 99), ..p.clone() }.decide(None, &[], look, |_| true, leads), Outcome::Trouble(_)));
        assert_eq!(Pick { name: Field::holding(r"C:\Work\a.txt", 99), ..p }.decide(None, &[], look, |_| true, leads), answer(&[r"C:\Work\a.txt"]));
    }

    #[test]
    fn a_name_to_save_under_gets_its_ending_and_nothing_is_replaced_without_a_question() {
        let p = pick(Mode::Save, |_| ());
        assert_eq!(press(&p, "new"), answer(&[r"C:\Work\new.txt"]));
        assert_eq!(press(&p, "v1.2"), answer(&[r"C:\Work\v1.2.txt"]));
        assert_eq!(press(&p, "new.md"), answer(&[r"C:\Work\new.md"]), "of the kind");
        assert_eq!(press(&p, "new.log"), answer(&[r"C:\Work\new.log"]), "Windows knows these");
        assert_eq!(press(&p, "a"), Outcome::Replaces(r"C:\Work\a.txt".into()));
        assert_eq!(press(&pick(Mode::Save, |r| r.overwrite_prompt = false), "a"), answer(&[r"C:\Work\a.txt"]), "the program asks itself");
        assert_eq!(press(&pick(Mode::Save, |r| r.default_ext.clear()), "new"), answer(&[r"C:\Work\new"]));
        assert_eq!(press(&p, "in"), Outcome::Go(r"C:\Work\in".into()));
        // As Windows would write it anyway.
        assert_eq!(press(&p, "ends."), answer(&[r"C:\Work\ends.txt"]));
        for bad in ["a?b", "NUL", r"no\where.txt", r#""a" "b""#] {
            assert!(matches!(press(&p, bad), Outcome::Trouble(_)), "{bad}");
        }
        // With all files the ending is the one the program has said.
        let mut all = p.clone();
        all.choose_kind(1);
        assert_eq!((press(&all, "new"), press(&all, "new.log")), (answer(&[r"C:\Work\new.txt"]), answer(&[r"C:\Work\new.log"])));
    }

    #[test]
    fn a_folder_is_the_one_that_is_chosen_or_the_one_that_is_open() {
        let p = pick(Mode::Folder, |_| ());
        let at = |chosen: &[(PathBuf, bool)], here: Option<&Path>| p.decide(here, chosen, look, |_| true, leads);
        assert_eq!(at(&[], Some(Path::new(r"C:\Work"))), answer(&[r"C:\Work"]));
        assert_eq!(at(&[(r"C:\Work\in".into(), true)], Some(Path::new(r"C:\Work"))), answer(&[r"C:\Work\in"]));
        assert!(matches!(at(&[], None), Outcome::Trouble(_)));
        assert_eq!(press(&p, "in"), answer(&[r"C:\Work\in"]));
        assert!(matches!(press(&p, "a.txt"), Outcome::Trouble(_)) && matches!(press(&p, "none"), Outcome::Trouble(_)));
        // Some programs take a project's folder where one opens a file.
        let both = pick(Mode::Open, |r| r.folder_label = "Select Folder".into());
        assert_eq!((press(&both, "in"), press(&both, "a.txt")), (answer(&[r"C:\Work\in"]), answer(&[r"C:\Work\a.txt"])));
    }

    #[test]
    fn what_was_clicked_is_what_is_given() {
        let here = Some(Path::new(r"C:\Work"));
        let given = |p: &Pick, chosen: &[(PathBuf, bool)]| p.decide(here, chosen, look, |_| true, leads);
        // Read as text this would be "report", which is another file.
        let mut p = pick(Mode::Open, |r| r.multi = true);
        let odd = [(PathBuf::from(r"C:\Work\report."), false)];
        p.follow(here, &odd);
        assert_eq!(given(&p, &odd), answer(&[r"C:\Work\report."]));
        // More than the box can hold: all of them all the same.
        let many: Vec<(PathBuf, bool)> = (0..5000).map(|i| (PathBuf::from(format!(r"C:\Work\photo number {i:06}.txt")), false)).collect();
        p.follow(here, &many);
        let all = p.decide(here, &many, |_| Some(false), |_| true, leads);
        assert!(matches!(all, Outcome::Answer(a) if a.len() == 5000));
        // Typed over: then the text counts.
        p.name.clear();
        p.insert("a.txt");
        assert_eq!(given(&p, &many), answer(&[r"C:\Work\a.txt"]));
    }

    #[test]
    fn a_shortcut_stands_for_what_it_leads_to() {
        let p = pick(Mode::Open, |_| ());
        assert!(p.shows("to in.lnk", false) && !pick(Mode::Save, |_| ()).shows("to in.lnk", false));
        assert_eq!((press(&p, "to in.lnk"), press(&p, "to a.lnk")), (Outcome::Go(r"C:\Work\in".into()), answer(&[r"C:\Work\a.txt"])));
        let all = pick(Mode::Save, |r| r.filter_index = 2);
        assert!(matches!(press(&all, "to a.lnk"), Outcome::Trouble(_)), "it isn't written over");
    }

    #[test]
    fn the_name_says_what_was_clicked_until_one_goes_elsewhere() {
        let here = Some(Path::new(r"C:\Work"));
        let mut p = pick(Mode::Open, |r| r.multi = true);
        p.follow(here, &[(r"C:\Work\a.txt".into(), false)]);
        assert_eq!(p.name.text, "a.txt");
        p.follow(here, &[(r"C:\Work\a.txt".into(), false), (r"C:\Work\in".into(), true), (r"D:\found.txt".into(), false)]);
        assert_eq!(p.name.text, r#""a.txt" "D:\found.txt""#, "without the folder");
        p.follow(here, &[(r"C:\Work\in".into(), true)]);
        assert_eq!(p.name.text, r#""a.txt" "D:\found.txt""#);
        p.went();
        assert_eq!(p.name.text, "");
        p.insert("typed");
        p.went();
        assert_eq!(p.name.text, "typed", "what was typed stays");
        let mut s = pick(Mode::Save, |r| r.file_name = "letter.txt".into());
        s.follow(here, &[(r"C:\Work\b.md".into(), false)]);
        s.went();
        assert_eq!(s.name.text, "b.md", "a name to save under is taken along");
    }
}
