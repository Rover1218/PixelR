// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! How the explorer answers to clicks and keys. Like the task manager's view
//! it touches no file itself: what has to be done comes out as a `Want`.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::archive::{self, Kind, Plan};
use super::edit::{self, Edit};
use super::eat;
use super::compare::{Mark, Marks};
use super::convert::{Into, Subject};
use super::far::{self, Far};
use super::folder::{By, Entry, Listing, Sort};
use super::git;
use super::menu;
use super::more::About;
use super::ops::{Done, Op, Turn, Undo, Way, bad_name};
use super::pins::Pins;
use super::query::{self, Query};
use super::rename;
use super::same::{self, Fact};
use super::server::{self, Spot, Task};
use super::away::Code;
use super::pick::{Outcome, Pick};
use super::slides::Slides;
use super::sync::Sum;
use super::syncing::Act;
use super::styles::{self, Chosen, Group, HEADINGS, Style, Styles, Wish};
use super::tags::{Tag, Tags};
use crate::layout::RectF;
use crate::taskmgr::counter;
use crate::ui::field::Field;
use crate::ui::motion;

pub const ROW_H: f32 = 30.0;
/// A file as a picture with its name.
pub const TILE_W: f32 = 118.0;
pub const TILE_H: f32 = 132.0;

/// Where a tab is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Place {
    /// The user's folders and all drives.
    Home,
    Folder(PathBuf),
    /// In an archive: the folder in it, with `/`, or nothing at its top.
    Inside { archive: PathBuf, folder: String },
    /// On no drive: a phone, or the network.
    Far(Arc<Far>),
    /// What is in this folder more than once.
    Same(PathBuf),
    /// What takes the room in this folder, as a picture.
    Map(PathBuf),
    /// A folder on a server, or of a cloud drive.
    Server(Arc<Spot>),
}

impl Place {
    /// The folder with this path, or the place the shell has for it.
    pub fn of(path: PathBuf, title: &str) -> Place {
        if let Some((spot, _)) = path.to_str().filter(|p| server::is_address(p)).and_then(Spot::read) {
            return Place::Server(Arc::new(spot));
        }
        Far::at(&path, title).map_or(Place::Folder(path), |f| Place::Far(Arc::new(f)))
    }

    /// Where files can be put: a folder, or one on a phone.
    pub fn target(&self) -> Option<PathBuf> {
        match self {
            Place::Folder(p) => Some(p.clone()),
            // The network has only computers in it, those what they share, and
            // other places of the shell are lists of what lies elsewhere.
            Place::Far(f) if far::is_device(&f.name) => Some(f.name.clone().into()),
            _ => None,
        }
    }

    /// What tells it from the others in the sidebar.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Place::Far(f) => Some(Path::new(&f.name)),
            Place::Server(s) => Some(Path::new(s.address())),
            _ => self.folder(),
        }
    }

    /// The folder on the drive it stands for.
    pub fn folder(&self) -> Option<&Path> {
        match self {
            Place::Folder(p) => Some(p),
            Place::Inside { .. } | Place::Home | Place::Far(_) | Place::Same(_) | Place::Map(_) | Place::Server(_) => None,
        }
    }

    /// Whether all of a folder has to be looked through for it.
    pub fn takes_long(&self) -> bool {
        matches!(self, Place::Same(_) | Place::Map(_))
    }

    pub fn up(&self) -> Option<Place> {
        match self {
            Place::Home => None,
            Place::Same(p) | Place::Map(p) => Some(Place::Folder(p.clone())),
            Place::Server(s) => Some(s.up().map_or(Place::Home, |s| Place::Server(Arc::new(s)))),
            Place::Folder(p) => Some(match (p.parent(), Far::above_share(p)) {
                (Some(p), _) => Place::Folder(p.into()),
                (None, Some(server)) => Place::Far(Arc::new(server)),
                (None, None) => Place::Home,
            }),
            Place::Far(f) => Some(f.above.clone().map_or(Place::Home, Place::Far)),
            Place::Inside { archive, folder } if folder.is_empty() => archive.parent().map(|p| Place::Folder(p.into())),
            Place::Inside { archive, folder } => {
                let up = folder.rfind('/').map_or("", |i| &folder[..i]);
                Some(Place::Inside { archive: archive.clone(), folder: up.into() })
            }
        }
    }

    pub fn title(&self) -> String {
        let of = |p: &Path| match p.file_name() {
            Some(n) => n.to_string_lossy().into_owned(),
            // `C:`, or the name of what a computer shares.
            None => p.display().to_string().trim_end_matches('\\').rsplit('\\').next().unwrap_or_default().to_string(),
        };
        match self {
            Place::Home => "Home".into(),
            Place::Same(_) => "More than once".into(),
            Place::Map(_) => "Picture map".into(),
            Place::Server(s) => s.title(),
            Place::Folder(p) => of(p),
            Place::Far(f) => f.title.clone(),
            Place::Inside { archive, folder } => folder.rsplit('/').next().filter(|f| !f.is_empty()).map_or_else(|| of(archive), str::to_string),
        }
    }

    /// The way here, each part with where it leads.
    pub fn crumbs(&self) -> Vec<(String, Place)> {
        let mut all = vec![(self.title(), self.clone())];
        let mut at = self.clone();
        while let Some(up) = at.up() {
            all.push((up.title(), up.clone()));
            at = up;
        }
        all.reverse();
        all
    }
}

/// What a button, a key or the menu does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    Open,
    Back,
    Forward,
    Up,
    Refresh,
    Cut,
    Copy,
    Paste,
    Rename,
    Recycle,
    Delete,
    NewFolder,
    NewFile,
    /// This folder in the sidebar, or no longer.
    Pin,
    /// A command line in this folder.
    Terminal,
    SelectAll,
    Pack(Kind),
    /// Asks how: format, strength, password, parts.
    PackWith,
    Unpack,
    /// The archive is used up on the way, where there is little room.
    UnpackFree,
    WhoHolds,
    CopyPath,
    NewTab,
    CloseTab,
    Hidden,
    Undo,
    Redo,
    /// Pictures in rows, or a list.
    Grid,
    Preview,
    /// Two folders side by side.
    TwoPanes,
    OtherPane,
    CopyOver,
    MoveOver,
    /// Windows' own menu for this.
    More,
    /// Windows' own window about it.
    Properties,
    /// Asks which program is to open it.
    OpenWith,
    /// A program with an administrator's rights.
    RunAs,
    CopyName,
    /// Chooses what isn't chosen, and nothing else.
    Invert,
    /// The tab that was closed last comes back.
    Reopen,
    /// One more of each, beside it.
    Duplicate,
    /// A new folder, and these go into it.
    Gather,
    /// To a folder that is asked for.
    CopyTo,
    MoveTo,
    /// The same file or folder in a second place.
    MakeLink,
    /// Something on the desktop that leads here.
    OnDesktop,
    /// What tells whether a file is the right one, to the last byte.
    Checksum,
    /// Turns pictures by a quarter: to the right, or to the left.
    Turn(bool),
    OnePdf,
    Wallpaper,
    /// The pictures one after the other, on the whole screen.
    Slides,
    /// The words in a picture, onto the clipboard.
    TextOut,
    /// Opens a disc's file like a drive.
    Mount,
    /// Keeps what is searched for in the sidebar, or no longer.
    KeepSearch,
    /// How large each folder is.
    Sizes,
    /// What is different in the two panes.
    Compare,
    /// Chooses what the other pane lacks.
    PickNews,
    /// Pictures into another format.
    Convert,
    /// Gives what is chosen a colour, or takes it away.
    Tag(Option<Tag>),
    /// What is in this folder more than once.
    Doubles,
    /// Chooses all but one of each.
    PickDoubles,
    /// What takes the room here, as a picture.
    Map,
    /// Keeps this folder and another one the same.
    SyncWith,
    /// The same with the folders of the two panes.
    SyncPanes,
    /// Adds a server or a cloud drive.
    Connect,
    /// Opens or closes what the buttons Send and Get offer.
    Send,
    Get,
    /// Another device on this network can take these.
    Share,
    /// And send some.
    GetNear,
    /// Over the internet, with a code.
    SendAway,
    GetAway,
}

/// How far away it is where files go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reach {
    /// On the same network.
    Near,
    Far,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Want {
    Nothing,
    /// Read this place for the tab with this number.
    Read(u64, Place),
    /// The same from the beginning, though it was looked through before.
    Again(u64, Place),
    /// Why that isn't done.
    Say(String),
    /// What the other program gets; nothing: it is told that it was cancelled.
    Picked(Vec<PathBuf>),
    /// This program gets Windows' own window from now on.
    WindowsPick,
    Open(PathBuf),
    Do(Op),
    /// The same, if all of these are as they were when they were compared.
    DoIf(Op, Vec<Fact>),
    /// Put these on the clipboard, to be moved or copied.
    Clip { files: Vec<PathBuf>, cut: bool },
    PasteInto(PathBuf),
    Pack { files: Vec<PathBuf>, dir: PathBuf, plan: Plan },
    /// `frees`: the archive is used up on the way.
    Unpack { archive: PathBuf, dir: PathBuf, only: Option<BTreeSet<String>>, password: Option<String>, frees: bool },
    /// What is on the clipboard goes into this ZIP, in this folder of it.
    PasteInside { archive: PathBuf, folder: String },
    Edit(Edit),
    /// This folder in a window of its own; nothing stands for Home.
    Apart(PathBuf),
    /// Look through all drives.
    Find(String),
    WhoHolds(PathBuf),
    CopyText(String),
    /// A command line in this folder.
    Terminal(PathBuf),
    /// This folder is to be in the sidebar, or no longer.
    Pin(PathBuf, bool),
    More(About),
    /// Windows' own window about these.
    Properties(About),
    OpenWith(PathBuf),
    RunAs(PathBuf),
    /// The sum of this file is to be found out; or nobody waits for it any more.
    Sum(PathBuf),
    NoSum,
    Turn(Vec<PathBuf>, bool),
    OnePdf(Vec<PathBuf>),
    Wallpaper(PathBuf),
    TextOut(PathBuf),
    Mount(PathBuf),
    /// Asks which folder these are to go to, in Windows' own window.
    ChooseTo { files: Vec<PathBuf>, way: Way },
    /// Something on the desktop is to lead to each of these.
    OnDesktop(Vec<PathBuf>),
    /// Nobody is to see any more what was opened last.
    Forget,
    /// This drive is to be taken out.
    TakeOut(PathBuf),
    EmptyBin,
    KeepSearch(String, bool),
    Convert { files: Vec<PathBuf>, into: Into },
    /// Go where this leads.
    Address(String),
    /// These are to have this colour, or none.
    Tag(Vec<PathBuf>, Option<Tag>),
    Server(Task),
    /// These are to be pasted somewhere.
    ServerClip(Spot, Vec<(String, bool)>),
    /// What is on the clipboard goes to a server.
    PasteToServer(Spot),
    /// Who is there, for this place.
    SignIn(Spot, String),
    /// Adds a cloud drive: its kind, and what it is to be called.
    AddCloud(&'static str, String),
    /// The server with this key is the right one: it is shown.
    Trust(Spot, String),
    /// Keeps this server in the sidebar, and shows it.
    AddServer(Spot, Option<String>),
    /// Offers these to another device.
    Share(Vec<PathBuf>),
    /// Offers these to somebody far away.
    SendAway(Vec<PathBuf>),
    /// Asks for files first, beginning in this folder.
    ChooseToSend(Option<PathBuf>, Reach),
    /// Ask for the folder that what comes goes into; this one is meant now.
    ChooseInto(PathBuf),
    /// Takes what waits behind a code into this folder.
    GetAway(Code, PathBuf),
    /// Asks for those of the two that aren't said, and says what it comes to.
    SyncWith(Option<PathBuf>, Option<PathBuf>),
    /// From now on these are kept the same.
    KeepSame(PathBuf, PathBuf),
    Sync(String, Act),
}

/// As many letters as an answer may have.
const LONGEST: usize = 1024;

impl Ask {
    #[cfg(test)]
    pub fn of(what: Asked) -> Ask {
        Ask::new(what, "")
    }

    pub fn new(what: Asked, text: &str) -> Ask {
        Ask { what, field: Field::holding(text, LONGEST), plan: None, into: None, secret: Field::with_room(LONGEST), in_secret: false, trouble: None }
    }

    /// The box that is typed into.
    pub fn typed(&mut self) -> &mut Field {
        self.trouble = None;
        self.typed_box()
    }

    /// The same where only the caret moves: what was wrong still is.
    pub fn typed_box(&mut self) -> &mut Field {
        let secret = self.is_secret();
        let field = if self.in_secret { &mut self.secret } else { &mut self.field };
        field.keep_secret(secret);
        field
    }

    /// What is typed now is a password.
    pub fn is_secret(&self) -> bool {
        self.in_secret || matches!(self.what, Asked::Password { .. })
    }

    /// The name of a file or a folder is to be another one.
    fn for_name(what: Asked, name: &str, is_file: bool) -> Ask {
        let ask = Ask::new(what, name);
        if is_file { Ask { field: Field::holding_name(name, LONGEST), ..ask } } else { ask }
    }
}

/// A question in the middle of the window.
#[derive(Clone, PartialEq, Debug)]
pub struct Ask {
    pub what: Asked,
    pub field: Field,
    /// How to pack, and the box for its password.
    pub plan: Option<Plan>,
    /// What pictures are to become.
    pub into: Option<Into>,
    pub secret: Field,
    /// What is typed goes to the password.
    pub in_secret: bool,
    /// Why the last answer didn't do.
    pub trouble: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Asked {
    Rename(PathBuf),
    NewFolder(PathBuf),
    NewFile(PathBuf),
    /// For unpacking this, or this part of it.
    Password { archive: PathBuf, dir: PathBuf, only: Option<BTreeSet<String>>, frees: bool },
    /// Whether this archive is to be used up while it is unpacked.
    Free(PathBuf),
    /// How these are to be packed.
    Pack { files: Vec<PathBuf>, dir: PathBuf },
    /// New names for these, by a pattern.
    RenameMany(Vec<PathBuf>),
    /// Whether these are to go for good.
    Delete(Vec<PathBuf>),
    /// What these pictures are to become.
    Convert(Vec<PathBuf>),
    /// A name and a password for a server.
    SignIn(Spot),
    ServerFolder(Spot),
    ServerRename(Spot, String),
    ServerDelete(Spot, Vec<(String, bool)>),
    /// Which server; or which of the kinds of cloud drives.
    Connect(Option<usize>),
    /// The code of somebody who sends something, for this folder.
    Code(PathBuf),
    /// Whether this is the right server: it shows this key, and was never seen before.
    Trust { spot: Spot, key: String },
    /// Whether this one is to be written over.
    Replace(PathBuf),
    /// What the new folder is called that these go into.
    Gather { dir: PathBuf, files: Vec<PathBuf> },
    /// Which folder these go to.
    To { files: Vec<PathBuf>, way: Way },
    /// What tells this file from all others, once it is known; what is typed is compared.
    Sum { file: PathBuf, sum: Option<Result<String, String>> },
    /// Whether what is in the Recycle Bin is to go for good, and how much that is.
    EmptyBin { bytes: u64, things: u64 },
    /// Whether these are to be kept the same, and what that comes to.
    Sync { a: PathBuf, b: PathBuf, sum: Sum },
}

pub struct Tab {
    pub id: u64,
    pub place: Place,
    back: Vec<Place>,
    forward: Vec<Place>,
    pub list: Arc<Listing>,
    /// The place `list` is of. While another one is being read, the old rows
    /// are still drawn, but nothing may be done with them.
    listed: Option<Place>,
    /// The places in `list` that show, in order, and headings between them.
    pub shown: Vec<u32>,
    heads: Vec<String>,
    pub reading: bool,
    /// What is there now was found by now: more is still being looked for.
    pub finding: bool,
    pub trouble: Option<String>,
    /// By name, so it stays when the folder is read again.
    pub picked: BTreeSet<String>,
    /// It was ticked, and not only clicked: whoever opens a folder ticks nothing.
    ticked: bool,
    /// Where the keyboard is, and where a longer selection began.
    pub cursor: Option<usize>,
    anchor: Option<usize>,
    pub scroll: f32,
    /// To be chosen once it is there: what one came from, or was just made.
    seek: Option<String>,
}

impl Tab {
    /// The files the keyboard and a longer selection are at.
    fn rows_kept(&self) -> [Option<String>; 2] {
        [self.cursor, self.anchor].map(|row| self.list.key(*self.shown.get(row?)? as usize).map(str::to_string))
    }

    /// The same files stay chosen, in whatever row they are now.
    fn go_back_to(&mut self, at: [Option<String>; 2]) {
        let rows: HashMap<&str, usize> = self.shown.iter().enumerate().filter_map(|(row, i)| Some((self.list.key(*i as usize)?, row))).collect();
        let [cursor, anchor] = at.map(|key| rows.get(key?.as_str()).copied());
        self.picked.retain(|p| rows.contains_key(p.as_str()));
        (self.cursor, self.anchor) = (cursor, anchor);
    }
}

/// A box drawn around files with the mouse, measured from the left edge of the
/// list and from the top of its first row.
#[derive(Clone, PartialEq, Debug)]
struct Band {
    from: (f32, f32),
    to: (f32, f32),
    /// Chosen before, and to stay so.
    kept: BTreeSet<String>,
    /// The rows it touches: the first and the last line, and column.
    over: Option<[usize; 4]>,
    /// What it is drawn on: the tab, its place, and whether it shows what was found.
    on: (u64, Place, bool),
}

/// What was found on all drives: the whole paths, and the rows they are in.
pub struct Found {
    typed: String,
    list: Listing,
    shown: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    /// What a file has to be, beside its name.
    Sieve,
    /// How the folder is shown.
    Style,
    /// Files to somebody, near or far, and from somebody.
    Send,
    Get,
}

pub struct Files {
    pub tabs: Vec<Tab>,
    band: Option<Band>,
    pub at: usize,
    next_id: u64,
    /// How each folder is shown, and what of it is still to be kept.
    pub styles: Styles,
    pub chosen_styles: Vec<Chosen>,
    /// The order while folders have sizes.
    size_sort: Sort,
    /// The order of what was found, where the user wants another one.
    found_sort: Option<Sort>,
    /// The folder where what came last comes first.
    pub downloads: Option<PathBuf>,
    /// Where what somebody sends is to go, where the user has said so.
    pub receives: Option<PathBuf>,
    /// The colours files have.
    pub tags: Tags,
    /// What lies open below the search or the buttons.
    pub panel: Option<Panel>,
    /// The part of the right-click menu that is open.
    pub part: Option<menu::Part>,
    /// Tabs that were closed, and where they were: the last one comes back first.
    closed: Vec<(usize, Place)>,
    pub hidden: bool,
    pub typed: String,
    /// All drives are searched, not only this folder.
    pub everywhere: bool,
    /// What was found for the text it goes with.
    pub found: Option<Found>,
    /// How many names the search knows, while it still reads the drives.
    pub reading: Option<usize>,
    pub ask: Option<Ask>,
    /// The height the list has, for the keyboard.
    pub room: f32,
    /// How high all of Home is.
    pub home_h: f32,
    /// How many pictures go in one row.
    pub in_line: usize,
    pub preview: bool,
    /// Folders have sizes too.
    pub sized: bool,
    /// Where the open place lies from the one before it.
    side: f32,
    /// How what is here stands to the other pane, while they are compared.
    pub marks: Option<Marks>,
    /// What has changed in this folder since Git wrote it down.
    git: Option<(PathBuf, git::Marks)>,
    /// What can be taken back, the latest last.
    undo: Vec<Undo>,
    /// What was taken back.
    again: Vec<Undo>,
    /// Files are being changed: taking back has to wait its turn.
    pub changing: bool,
    /// Counts what was begun that is new.
    begun: u64,
    /// `begun` when the last taking back started.
    back_at: u64,
    pub pins: Pins,
    /// Another program asks for a file, and this is where it is chosen.
    pub pick: Option<Pick>,
}

const STILL_MEASURED: &str = "Still measuring. Press Stop to go on with what is found.";

impl Files {
    #[cfg(test)]
    pub fn new(start: PathBuf) -> Files {
        Files::beside(Place::Folder(start), 0)
    }

    /// As it is when the window opens.
    pub fn start() -> Files {
        Files::beside(Place::Home, 0)
    }

    /// The other pane counts its tabs from `ids` on, so answers find theirs.
    pub fn beside(start: Place, ids: u64) -> Files {
        let mut f = Files {
            band: None,
            tabs: Vec::new(),
            at: 0,
            next_id: ids,
            styles: Styles::default(),
            chosen_styles: Vec::new(),
            size_sort: Sort { by: By::Size, down: true },
            found_sort: None,
            downloads: None,
            receives: None,
            tags: Tags::default(),
            panel: None,
            part: None,
            closed: Vec::new(),
            hidden: false,
            typed: String::new(),
            everywhere: false,
            found: None,
            reading: None,
            ask: None,
            room: 400.0,
            home_h: 0.0,
            in_line: 1,
            preview: false,
            sized: false,
            side: 0.0,
            marks: None,
            git: None,
            undo: Vec::new(),
            again: Vec::new(),
            pick: None,
            changing: false,
            begun: 0,
            back_at: 0,
            pins: Pins::default(),
        };
        f.add_tab(start);
        f
    }

    /// These tabs in place of the ones there are.
    pub fn open_tabs(&mut self, tabs: Vec<Place>, at: usize) {
        if tabs.is_empty() {
            return;
        }
        self.tabs.clear();
        self.at = 0;
        tabs.into_iter().for_each(|p| self.add_tab(p));
        self.at = if at < self.tabs.len() { at } else { 0 };
    }

    fn add_tab(&mut self, place: Place) {
        if let Some(p) = &mut self.pick {
            p.went();
        }
        self.next_id += 1;
        let tab = Tab {
            id: self.next_id,
            place,
            back: Vec::new(),
            forward: Vec::new(),
            list: Arc::default(),
            listed: None,
            shown: Vec::new(),
            heads: Vec::new(),
            reading: true,
            finding: false,
            trouble: None,
            picked: BTreeSet::new(),
            ticked: false,
            cursor: None,
            anchor: None,
            scroll: 0.0,
            seek: None,
        };
        self.at = (self.at + 1).min(self.tabs.len());
        self.tabs.insert(self.at, tab);
    }

    /// The open one stays where it is when it is another that goes.
    pub fn close_tab(&mut self, i: usize) -> Want {
        const MOST: usize = 25;
        if self.tabs.len() < 2 || i >= self.tabs.len() {
            return Want::Nothing;
        }
        self.closed.push((i, self.tabs[i].place.clone()));
        let old = self.closed.len().saturating_sub(MOST);
        self.closed.drain(..old);
        self.tabs.remove(i);
        if i == self.at {
            return self.show_tab(self.at.saturating_sub(1));
        }
        self.at -= usize::from(i < self.at);
        Want::Nothing
    }

    /// Another tab beside this one, which stays in front: it is read when it is shown.
    pub fn open_behind(&mut self, place: Place) {
        let at = self.at;
        self.add_tab(place);
        self.at = at;
    }

    /// Where a row leads that can have a tab: a folder, or an archive.
    pub fn leads_to(&self, row: usize) -> Option<Place> {
        let (name, e) = self.entry(row)?;
        match &self.tab().place {
            Place::Inside { archive, folder } if !self.is_scattered() => {
                let inner = if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") };
                e.is_dir().then(|| Place::Inside { archive: archive.clone(), folder: inner })
            }
            Place::Server(s) if !self.is_scattered() => e.is_dir().then(|| Place::Server(Arc::new(s.inside(name)))),
            Place::Far(_) if !self.is_scattered() => None,
            _ => {
                let path = self.path_of(row)?;
                if e.is_dir() { Some(Place::Folder(path)) } else { archive::is_archive(&path).then(|| Place::Inside { archive: path, folder: String::new() }) }
            }
        }
    }

    /// Larger or smaller pictures here; before the smallest comes the list.
    pub fn zoom(&mut self, larger: bool) {
        if !self.is_scattered() && !self.is_home() {
            self.set_style(self.style().zoomed(larger));
        }
    }

    /// Brings another tab forward.
    pub fn show_tab(&mut self, i: usize) -> Want {
        self.side = 0.0;
        self.at = i.min(self.tabs.len() - 1);
        self.panel = None;
        self.typed.clear();
        self.everywhere = false;
        if let Some(p) = &mut self.pick {
            p.went();
        }
        self.arrange();
        self.refresh()
    }

    /// A folder another program asked for: in the tab that shows it already,
    /// or in a new one, so nobody loses their place.
    pub fn come_to(&mut self, folder: PathBuf) -> Want {
        let place = Place::of(folder, "");
        if let Some(i) = self.tabs.iter().position(|t| t.place == place) {
            return self.show_tab(i);
        }
        self.add_tab(place);
        self.show_tab(self.at)
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.at]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.at]
    }

    /// Reads where the open tab is, for the first time or again.
    pub fn refresh(&mut self) -> Want {
        let t = self.tab_mut();
        t.reading = true;
        Want::Read(t.id, t.place.clone())
    }

    pub fn go(&mut self, place: Place) -> Want {
        let from = self.tab().place.clone();
        if from == place {
            return self.refresh();
        }
        // Going up, one sees where one came from.
        let seek = (from.up().as_ref() == Some(&place)).then(|| from.title());
        let t = self.tab_mut();
        t.back.push(from);
        t.forward.clear();
        self.arrive(place, seek)
    }

    fn arrive(&mut self, place: Place, seek: Option<String>) -> Want {
        self.typed.clear();
        self.everywhere = false;
        self.found = None;
        self.panel = None;
        if let Some(p) = &mut self.pick {
            p.went();
        }
        self.side = side_of(&self.tab().place, &place);
        let t = self.tab_mut();
        // The old rows stay until the new ones are there: nothing flickers.
        *t = Tab { place, seek, back: std::mem::take(&mut t.back), forward: std::mem::take(&mut t.forward), picked: BTreeSet::new(), ticked: false, cursor: None, anchor: None, scroll: 0.0, trouble: None, reading: true, finding: false, list: t.list.clone(), listed: t.listed.take(), shown: std::mem::take(&mut t.shown), heads: std::mem::take(&mut t.heads), id: t.id };
        self.refresh()
    }

    /// Of what takes long: what was found by now. It is still being looked, and
    /// what is there already stays where it is.
    pub fn read_so_far(&mut self, id: u64, place: &Place, list: Listing) {
        let (style, hidden) = (self.style_at(place), self.hidden);
        let typed = if self.everywhere { String::new() } else { self.typed.clone() };
        let open = self.tab().id == id;
        let searching = open && self.shows_found();
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id && t.place == *place && t.reading) else { return };
        let at = t.rows_kept();
        t.listed = Some(place.clone());
        t.finding = true;
        (t.shown, t.heads) = arranged(&list, place, style, if open { &typed } else { "" }, hidden, &self.tags, self.pick.as_ref());
        t.list = Arc::new(list);
        t.trouble = None;
        // What is chosen among files found everywhere isn't in this list.
        if searching {
            return;
        }
        t.go_back_to(at);
        if open {
            self.wheel(0.0);
        }
    }

    /// A tab's place was read.
    pub fn read(&mut self, id: u64, place: &Place, list: Result<Listing, String>) {
        let (style, hidden) = (self.style_at(place), self.hidden);
        let typed = if self.everywhere { String::new() } else { self.typed.clone() };
        // It may be a tab behind the open one; or it has gone somewhere else since.
        let open = self.tab().id == id;
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id && t.place == *place) else { return };
        (t.reading, t.finding) = (false, false);
        let at = t.rows_kept();
        // Who has begun to choose among what was found so far goes on there.
        let goes_on = matches!(place, Place::Same(_)) && t.listed.as_ref() == Some(place) && (!t.picked.is_empty() || t.scroll > 0.0);
        t.listed = Some(place.clone());
        let (list, trouble) = match list {
            Ok(l) if goes_on => (same::as_before(&t.list, &l), None),
            Ok(l) => (l, None),
            Err(e) => (Listing::default(), Some(e)),
        };
        t.trouble = trouble;
        (t.shown, t.heads) = arranged(&list, place, style, if open { &typed } else { "" }, hidden, &self.tags, self.pick.as_ref());
        t.list = Arc::new(list);
        if let Some(name) = t.seek.take() {
            // By the name people see; on a phone it is known by another one.
            let at = t.list.entries.iter().position(|e| t.list.name(e) == name);
            (t.picked, t.ticked) = ([at.and_then(|i| t.list.key(i)).map_or(name, str::to_string)].into(), false);
        }
        // A heading has no name.
        let names: Vec<Option<&str>> = t.shown.iter().map(|i| t.list.key(*i as usize)).collect();
        let there: BTreeSet<String> = names.iter().flatten().filter(|n| t.picked.contains(**n)).map(|n| n.to_string()).collect();
        t.cursor = names.iter().position(|n| n.is_some_and(|n| there.contains(n)));
        t.anchor = t.cursor;
        t.picked = there;
        if goes_on {
            t.go_back_to(at);
        }
        let cursor = t.cursor;
        if let (true, Some(row), false) = (open, cursor, goes_on) {
            self.show(row);
        } else if open {
            self.wheel(0.0);
        }
    }

    /// The rows again, after the order or the typed text has changed.
    pub fn arrange(&mut self) {
        let (style, hidden) = (self.style(), self.hidden);
        let typed = if self.everywhere { String::new() } else { self.typed.clone() };
        let t = &mut self.tabs[self.at];
        (t.shown, t.heads) = arranged(&t.list, &t.place, style, &typed, hidden, &self.tags, self.pick.as_ref());
        t.cursor = None;
        t.anchor = None;
        t.scroll = 0.0;
        let there: BTreeSet<&str> = t.shown.iter().filter_map(|i| t.list.key(*i as usize)).collect();
        t.picked = t.picked.iter().filter(|p| there.contains(p.as_str())).cloned().collect();
    }

    /// The folders here whose size is asked for.
    pub fn to_measure(&self) -> Vec<PathBuf> {
        let t = self.tab();
        let Some(dir) = t.place.folder().filter(|_| self.sized && t.listed.as_ref() == Some(&t.place)) else { return Vec::new() };
        t.list.entries.iter().filter(|e| e.is_dir() && !e.is_link()).map(|e| dir.join(t.list.name(e))).collect()
    }

    /// Puts in how large the folders are, as far as `size_of` knows. What is
    /// chosen and where the list is stays.
    pub fn set_sizes(&mut self, size_of: impl Fn(&Path) -> Option<u64>) {
        let (style, hidden) = (self.style(), self.hidden);
        let typed = if self.everywhere { String::new() } else { self.typed.clone() };
        if !self.sized {
            return;
        }
        let t = &mut self.tabs[self.at];
        let Some(dir) = t.place.folder().map(Path::to_path_buf).filter(|_| t.listed.as_ref() == Some(&t.place)) else { return };
        Arc::make_mut(&mut t.list).set_sizes(|name| size_of(&dir.join(name)));
        if style.sort.by != By::Size && style.group != Group::Size {
            return;
        }
        let of = |row: Option<usize>, t: &Tab| t.shown.get(row?).copied();
        let (cursor, anchor) = (of(t.cursor, t), of(t.anchor, t));
        (t.shown, t.heads) = arranged(&t.list, &t.place, style, &typed, hidden, &self.tags, self.pick.as_ref());
        let row = |i: Option<u32>| t.shown.iter().position(|s| Some(*s) == i);
        (t.cursor, t.anchor) = (row(cursor), row(anchor));
    }

    /// How a file here stands to the one in the other pane.
    pub fn mark(&self, name: &str) -> Option<Mark> {
        self.marks.as_ref().filter(|_| !self.shows_found())?.get(&name.to_lowercase()).copied()
    }

    /// The listing, when it is the one of the folder this is in.
    pub fn listing(&self) -> Option<(&Path, &Listing)> {
        let t = self.tab();
        t.place.folder().filter(|_| t.listed.as_ref() == Some(&t.place) && t.trouble.is_none()).map(|dir| (dir, &*t.list))
    }

    /// All that is here, together, and the largest of it; whether some of it
    /// isn't known yet.
    pub fn measured(&self) -> Option<(u64, u64, bool)> {
        let list = &self.tab().list;
        let size = |e: &Entry| if e.measured { e.size } else { 0 };
        (self.sized && list.sized && !self.shows_found()).then(|| (list.entries.iter().map(size).sum(), list.entries.iter().map(size).max().unwrap_or(0), list.entries.iter().any(|e| !e.measured && !e.is_link())))
    }

    pub fn sort_by(&mut self, by: By) {
        // Names and kinds start with A, the rest with the newest and the largest.
        let first = matches!(by, By::Modified | By::Recent | By::Size);
        let was = self.sort();
        let now = if was.by == by { Sort { down: !was.down, ..was } } else { Sort { by, down: first } };
        if self.shows_found() {
            self.found_sort = Some(now);
            return self.arrange_found();
        }
        if self.sized {
            self.size_sort = now;
            return self.arrange();
        }
        // The days belong to the order downloads come in: they go and come with it.
        let style = self.style();
        let group = match style.group {
            Group::Day if was.by == By::Recent && now.by != By::Recent => Group::None,
            Group::None if now.by == By::Recent => Group::Day,
            other => other,
        };
        self.set_style(Style { sort: now, group, ..style });
    }

    /// The order the rows are in.
    pub fn sort(&self) -> Sort {
        if self.shows_found() { self.found_sort.unwrap_or(Sort { by: By::Best, down: false }) } else { self.style().sort }
    }

    /// How the folder here is shown.
    pub fn style(&self) -> Style {
        self.style_at(&self.tab().place)
    }

    fn style_at(&self, place: &Place) -> Style {
        let own = place_key(place).and_then(|k| self.styles.of(&k));
        let style = own.unwrap_or(if self.is_downloads(place) { Style::NEWEST } else { self.styles.usual() });
        // Folder sizes are looked at by size, wherever that is.
        if place.takes_long() {
            Style { sort: Sort { by: By::Best, down: false }, ..Style::default() }
        } else if self.sized { Style { sort: self.size_sort, group: Group::None, ..style } } else { style }
    }

    /// The folder here is shown like this from now on; the others stay as they are.
    pub fn set_style(&mut self, style: Style) {
        let Some(key) = place_key(&self.tab().place) else { return };
        self.keep_style(Chosen::For(key, style));
    }

    /// All folders are shown like this one.
    pub fn style_for_all(&mut self) {
        self.keep_style(Chosen::All(self.style()));
    }

    fn keep_style(&mut self, chosen: Chosen) {
        self.styles.take(&chosen);
        self.chosen_styles.push(chosen);
        self.arrange();
    }

    pub fn is_downloads(&self, place: &Place) -> bool {
        let same = |a: &Path, b: &Path| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
        place.folder().zip(self.downloads.as_deref()).is_some_and(|(a, b)| same(a, b))
    }

    /// The files that have a colour here, as they lie now: their names may have
    /// changed since they got it.
    pub fn tagged_here(&self) -> Vec<(PathBuf, u64)> {
        let Some((dir, list)) = self.listing().filter(|_| !self.tags.is_empty()) else { return Vec::new() };
        let all = list.entries.iter().map(|e| (dir.join(list.name(e)), e.id));
        all.filter(|(p, id)| self.tags.of(p, *id).is_some()).collect()
    }

    /// Files have other colours now.
    pub fn set_tags(&mut self, tags: Tags) {
        self.tags = tags;
        let at = self.keys_of_rows();
        let scroll = self.tab().scroll;
        // Only then do the rows depend on them.
        if self.style().group == Group::Tag || query::value(&self.typed, query::TAG).is_some() {
            self.arrange();
            self.back_to(at);
            self.scroll_to(scroll);
        }
    }

    /// The typed text has changed.
    pub fn search(&mut self, typed: &str) -> Want {
        if typed != self.typed {
            // The best comes first again.
            self.found_sort = None;
        }
        self.typed = typed.to_string();
        // Home itself has nothing to look through.
        self.everywhere = self.everywhere || self.tab().place == Place::Home;
        self.arrange();
        if self.shows_found() { Want::Find(typed.into()) } else { Want::Nothing }
    }

    pub fn set_everywhere(&mut self, on: bool) -> Want {
        self.everywhere = on;
        self.pick_nothing();
        let typed = self.typed.clone();
        self.search(&typed)
    }

    /// `reading`: how many names are known, while there are more to come.
    pub fn set_found(&mut self, typed: String, list: Listing, reading: Option<usize>) {
        // An answer to what is no longer asked says nothing.
        if !self.everywhere || typed != self.typed {
            return;
        }
        self.reading = reading;
        // More of the same leaves the list where it is.
        let again = self.found.as_ref().is_some_and(|f| f.typed == typed);
        let at = self.keys_of_rows();
        self.found = Some(Found { typed, list, shown: Vec::new() });
        self.arrange_found();
        if again {
            self.back_to(at);
        } else {
            let t = self.tab_mut();
            (t.cursor, t.anchor, t.scroll) = (None, None, 0.0);
            t.picked.clear();
        }
    }

    /// The files the keyboard and a longer selection are at.
    fn keys_of_rows(&self) -> [Option<String>; 2] {
        let t = self.tab();
        [t.cursor, t.anchor].map(|row| self.key(row?))
    }

    /// The same files stay chosen, in whatever row they are now.
    fn back_to(&mut self, at: [Option<String>; 2]) {
        let rows: HashMap<String, usize> = (0..self.rows()).filter_map(|r| Some((self.key(r)?, r))).collect();
        let row = |key: &Option<String>| rows.get(key.as_ref()?).copied();
        let t = self.tab_mut();
        (t.cursor, t.anchor) = (row(&at[0]), row(&at[1]));
        t.picked.retain(|p| rows.contains_key(p));
    }

    fn arrange_found(&mut self) {
        let sort = self.sort();
        let at = self.keys_of_rows();
        if let Some(f) = &mut self.found {
            // What is hidden was asked for by its name.
            f.shown = f.list.shown(sort, &[], true, |_, _, _| true);
            if let Some(pick) = &self.pick {
                f.shown.retain(|i| f.list.entries.get(*i as usize).is_some_and(|e| pick.shows(f.list.name(e), e.is_dir())));
            }
            self.back_to(at);
        }
    }

    /// The list whose rows show, and the rows.
    fn seen(&self) -> (Option<&Listing>, &[u32]) {
        if self.shows_found() { self.found.as_ref().map_or((None, &[]), |f| (Some(&f.list), &f.shown)) } else { (Some(&self.tab().list), &self.tab().shown) }
    }

    /// Whether the rows lie in many folders: each is known by its whole path.
    pub fn is_scattered(&self) -> bool {
        self.shows_found() || self.tab().list.whole
    }

    /// Where a file that is drawn lies.
    pub fn path_of(&self, row: usize) -> Option<PathBuf> {
        let (list, rows) = self.seen();
        let (list, i) = (list?, *rows.get(row)? as usize);
        if list.whole { return list.far.get(i).map(PathBuf::from) }
        Some(self.tab().place.folder()?.join(list.name(list.entries.get(i)?)))
    }

    /// The colour of a file that is drawn.
    pub fn tag_of(&self, row: usize) -> Option<Tag> {
        if self.tags.is_empty() {
            return None;
        }
        let id = self.drawn(row).map_or(0, |(_, e)| e.id);
        self.tags.of(&self.path_of(row)?, id)
    }

    /// Whether the rows are what was found on all drives.
    pub fn shows_found(&self) -> bool {
        self.everywhere && !Query::read(&self.typed, counter::today()).is_empty()
    }

    pub fn rows(&self) -> usize {
        self.seen().1.len()
    }

    /// How many files and folders are shown: rows without the headings.
    pub fn count(&self) -> usize {
        self.seen().1.iter().filter(|i| **i < HEADINGS).count()
    }

    /// The words of a row that is a heading.
    pub fn heading(&self, row: usize) -> Option<&str> {
        let i = *self.tab().shown.get(row).filter(|_| !self.shows_found())?;
        self.tab().heads.get(i.checked_sub(HEADINGS)? as usize).map(String::as_str)
    }

    /// The file in a row. None while the rows are still of another place.
    pub fn entry(&self, row: usize) -> Option<(&str, &Entry)> {
        self.drawn(row).filter(|_| self.shows_found() || self.tab().listed.as_ref() == Some(&self.tab().place))
    }

    /// The same, only to be looked at.
    pub fn drawn(&self, row: usize) -> Option<(&str, &Entry)> {
        let (list, rows) = self.seen();
        let list = list?;
        let e = list.entries.get(*rows.get(row)? as usize)?;
        Some((list.name(e), e))
    }

    /// What tells a row from the others.
    pub fn key(&self, row: usize) -> Option<String> {
        self.entry(row)?;
        let (list, rows) = self.seen();
        list?.key(*rows.get(row)? as usize).map(str::to_string)
    }

    pub fn is_picked(&self, row: usize) -> bool {
        self.key(row).is_some_and(|k| self.tab().picked.contains(&k))
    }

    /// A click on a row; with Ctrl it is added or taken away, with Shift all
    /// rows from the last one on are chosen.
    pub fn pick(&mut self, row: usize, ctrl: bool, shift: bool) {
        let Some(key) = self.key(row) else { return };
        let from = self.tab().anchor.unwrap_or(row);
        let range: BTreeSet<String> = if shift { (from.min(row)..=from.max(row)).filter_map(|r| self.key(r)).collect() } else { BTreeSet::new() };
        let scattered = self.is_scattered();
        let t = self.tab_mut();
        if shift {
            t.picked = range;
            t.anchor = Some(from);
        } else {
            if !ctrl {
                t.picked.clear();
            }
            if !(ctrl && t.picked.remove(&key)) {
                // In a map one may be in a folder that is chosen: then it was
                // that folder that isn't to be, or it would go all the same.
                if scattered {
                    t.picked.retain(|p| !Path::new(&key).starts_with(p));
                }
                t.picked.insert(key);
            }
            t.anchor = Some(row);
        }
        t.cursor = Some(row);
        t.ticked = ctrl || shift;
    }

    /// The box before a name. What was only clicked before isn't among those that are
    /// ticked: one has just come out of that folder, perhaps.
    pub fn tick(&mut self, row: usize, shift: bool) {
        if !shift && !self.shows_ticks() {
            self.tab_mut().picked.clear();
        }
        self.pick(row, !shift, shift);
    }

    /// Whether what is chosen has its tick: it was ticked, or there are several.
    fn shows_ticks(&self) -> bool {
        self.tab().ticked || self.tab().picked.len() > 1
    }

    pub fn is_ticked(&self, row: usize) -> bool {
        self.shows_ticks() && self.is_picked(row)
    }

    pub fn all_ticked(&self) -> bool {
        self.shows_ticks() && self.all_picked()
    }

    /// A box is begun at a point of the list; with `keep` what is chosen stays.
    pub fn begin_band(&mut self, from: (f32, f32), keep: bool) {
        let kept = if keep { self.tab().picked.clone() } else { BTreeSet::new() };
        self.band = Some(Band { from, to: from, kept, over: None, on: self.shows() });
    }

    fn shows(&self) -> (u64, Place, bool) {
        (self.tab().id, self.tab().place.clone(), self.shows_found())
    }

    /// The box goes on to another point: what it touches is chosen. `w` is how
    /// wide the list is. On other files than it was begun on, it is over.
    pub fn draw_band(&mut self, to: (f32, f32), w: f32) {
        if self.band.as_ref().is_some_and(|b| b.on != self.shows()) {
            self.band = None;
        }
        let (h, columns) = self.line();
        let Some(band) = &mut self.band else { return };
        band.to = to;
        let wide = w / columns as f32;
        let at = |v: f32, size: f32| (v.max(0.0) / size) as usize;
        let (left, right) = (band.from.0.min(to.0), band.from.0.max(to.0));
        let (top, bottom) = (band.from.1.min(to.1), band.from.1.max(to.1));
        let over = [at(top, h), at(bottom, h), at(left, wide), at(right, wide).min(columns - 1)];
        // Most moves stay within the same rows, and there may be very many.
        if band.over.replace(over) == Some(over) {
            return;
        }
        let kept = band.kept.clone();
        // What has gone meanwhile isn't chosen.
        let there: BTreeSet<String> = if kept.is_empty() { BTreeSet::new() } else { (0..self.rows()).filter_map(|r| self.key(r)).collect() };
        let kept: BTreeSet<String> = kept.intersection(&there).cloned().collect();
        let beside = right < 0.0 || left > w || bottom < 0.0;
        let rows = self.rows();
        let touched = (over[0]..=over[1].min(rows.div_ceil(columns))).flat_map(|line| (over[2]..=over[3]).map(move |c| line * columns + c)).filter(|r| !beside && *r < rows);
        let (mut picked, mut ends) = (kept, None);
        for row in touched {
            if let Some(key) = self.key(row) {
                picked.insert(key);
                ends = Some((ends.map_or(row, |e: (usize, usize)| e.0), row));
            }
        }
        let t = self.tab_mut();
        (t.picked, t.ticked) = (picked, true);
        if let Some((first, last)) = ends {
            (t.anchor, t.cursor) = (Some(first), Some(last));
        }
    }

    pub fn end_band(&mut self) {
        self.band = None;
    }

    pub fn has_band(&self) -> bool {
        self.band.is_some()
    }

    /// The box, in the measure of the list.
    pub fn band(&self) -> Option<RectF> {
        let b = self.band.as_ref()?;
        let (x, y) = (b.from.0.min(b.to.0), b.from.1.min(b.to.1));
        Some(RectF { x, y, w: (b.from.0 - b.to.0).abs(), h: (b.from.1 - b.to.1).abs() })
    }

    /// Whether everything that shows is chosen.
    pub fn all_picked(&self) -> bool {
        self.count() > 0 && self.tab().picked.len() >= self.count()
    }

    /// The keyboard goes to a row; what is chosen stays.
    pub fn look_at(&mut self, row: usize) {
        if self.key(row).is_some() {
            self.tab_mut().cursor = Some(row);
            self.show(row);
        }
    }

    /// A click beside the rows.
    pub fn pick_nothing(&mut self) {
        let t = self.tab_mut();
        (t.picked, t.ticked) = (BTreeSet::new(), false);
        (t.cursor, t.anchor) = (None, None);
    }

    /// The keyboard moves by `by` rows; with `shift` it takes them along.
    pub fn step(&mut self, by: isize, shift: bool) {
        let Some(last) = self.rows().checked_sub(1) else { return };
        let to = match self.tab().cursor {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by < 0 => last,
            None => 0,
        };
        // Over a heading, on the way it goes; at an end, back to the last file.
        let (on, back) = ((to..=last), (0..=to).rev());
        let is_file = |row: &usize| self.heading(*row).is_none();
        let to = if by < 0 { back.clone().find(is_file).or_else(|| on.clone().find(is_file)) } else { on.clone().find(is_file).or_else(|| back.clone().find(is_file)) };
        let Some(to) = to else { return };
        self.pick(to, false, shift);
        // With its heading, when it is the first below one.
        if to > 0 && self.heading(to - 1).is_some() {
            self.show(to - 1);
        }
        self.show(to);
    }

    /// How high a line is, and how many files are in one.
    pub fn line(&self) -> (f32, usize) {
        if self.is_grid() { (self.style().tile().1, self.in_line.max(1)) } else { (ROW_H, 1) }
    }

    /// Whether the files are shown as pictures.
    pub fn is_grid(&self) -> bool {
        self.style().grid && !self.is_scattered()
    }

    fn show(&mut self, row: usize) {
        let (h, n) = self.line();
        let (room, top) = (self.room, (row / n) as f32 * h);
        let t = self.tab_mut();
        t.scroll = t.scroll.min(top).max(top + h - room).max(0.0);
    }

    pub fn wheel(&mut self, by: f32) {
        self.scroll_to(self.tab().scroll - by);
    }

    pub fn scroll_to(&mut self, to: f32) {
        let (h, n) = self.line();
        let all = if self.is_home() { self.home_h } else { self.rows().div_ceil(n) as f32 * h };
        let most = (all - self.room).max(0.0);
        self.tab_mut().scroll = to.clamp(0.0, most);
    }

    /// Whether Home's tiles are shown, and no list.
    pub fn is_home(&self) -> bool {
        self.tab().place == Place::Home && !self.shows_found()
    }

    /// The chosen files, as they lie on the drive. None in an archive.
    pub fn chosen(&self) -> Vec<PathBuf> {
        let t = self.tab();
        if self.is_scattered() {
            return t.picked.iter().map(PathBuf::from).collect();
        }
        t.place.folder().map(|dir| t.picked.iter().map(|n| dir.join(n)).collect()).unwrap_or_default()
    }

    /// What is chosen on a phone, by the names the shell has for it.
    pub fn chosen_far(&self) -> Vec<PathBuf> {
        let t = self.tab();
        let there = matches!(t.place, Place::Far(_)) && t.listed.as_ref() == Some(&t.place) && !self.shows_found();
        t.list.far.iter().filter(|far| there && t.picked.contains(*far)).map(PathBuf::from).collect()
    }

    /// Windows is done with the files: what it did can be taken back.
    pub fn done(&mut self, done: Done, turn: Turn) {
        const MOST: usize = 30;
        if turn == Turn::Back && self.back_at != self.begun {
            // Something new was begun meanwhile.
            return;
        }
        let list = if turn == Turn::Back { &mut self.again } else { &mut self.undo };
        list.extend(done.undo);
        let gone = list.len().saturating_sub(MOST);
        list.drain(..gone);
    }

    /// Something new is done with files, in whichever pane: what was taken back
    /// before would be done again on something else now.
    pub fn begins(&mut self) {
        self.begun += 1;
        self.again.clear();
    }

    /// What was deleted can't come back any more, so nothing that was done before
    /// is offered to be taken back.
    pub fn forget_undo(&mut self) {
        self.undo.clear();
        self.again.clear();
    }

    /// Whether one of the arrows leads anywhere.
    pub fn leads(&self, cmd: Cmd) -> bool {
        let t = self.tab();
        match cmd {
            Cmd::Back => !t.back.is_empty(),
            Cmd::Forward => !t.forward.is_empty(),
            Cmd::Up => t.place.up().is_some(),
            _ => true,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.again.is_empty()
    }

    /// The ZIP this is in, when it can be changed, and the folder in it.
    pub fn open_zip(&self) -> Option<(PathBuf, String)> {
        match &self.tab().place {
            Place::Inside { archive, folder } if edit::may_change(archive) && !self.shows_found() => Some((archive.clone(), folder.clone())),
            _ => None,
        }
    }

    /// Takes a tab out, for a window of its own: the last one stays. None: it
    /// can't have one.
    pub fn take_out(&mut self, i: usize) -> Option<PathBuf> {
        let to = match &self.tabs.get(i)?.place {
            Place::Folder(p) => p.clone(),
            Place::Home => PathBuf::new(),
            _ => return None,
        };
        if self.tabs.len() > 1 {
            self.tabs.remove(i);
            self.at = if self.at >= i { self.at.saturating_sub(1) } else { self.at };
        }
        Some(to)
    }

    /// The open tab goes to another place among them.
    pub fn move_tab(&mut self, to: usize) {
        let to = to.min(self.tabs.len() - 1);
        let tab = self.tabs.remove(self.at);
        self.tabs.insert(to, tab);
        self.at = to;
    }

    /// The folder a command about folders is for: the one that is chosen, or
    /// the one this is.
    pub fn meant_folder(&self) -> Option<PathBuf> {
        let t = self.tab();
        let dir = t.place.folder()?.to_path_buf();
        match t.picked.len() {
            0 => Some(dir),
            1 => {
                let name = t.picked.iter().next()?;
                let entry = (0..self.rows()).find(|r| self.is_picked(*r)).and_then(|r| self.entry(r));
                entry.filter(|(n, e)| e.is_dir() && *n == name.as_str()).map(|_| dir.join(name))
            }
            _ => None,
        }
    }

    /// The one file that is chosen, to be looked at.
    pub fn peek(&self) -> Option<PathBuf> {
        let t = self.tab();
        if t.picked.len() != 1 {
            return None;
        }
        self.chosen().into_iter().next()
    }

    /// The new names for a pattern, or what is wrong with it.
    pub fn names_for(&self, files: &[PathBuf], pattern: &str) -> Result<Vec<String>, String> {
        let old: Vec<String> = files.iter().map(|f| f.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
        let ours: std::collections::HashSet<&String> = old.iter().collect();
        let t = self.tab();
        let taken = t.list.entries.iter().map(|e| t.list.name(e).to_string()).filter(|n| !ours.contains(n)).collect();
        rename::renamed(&old, pattern, &taken)
    }

    /// Opens a row: a folder or an archive here, a file with its program.
    pub fn open(&mut self, row: usize) -> Want {
        let Some((name, is_dir)) = self.entry(row).map(|(n, e)| (n.to_string(), e.is_dir())) else { return Want::Nothing };
        if self.pick.is_some() && !is_dir {
            // It is what the other program has asked for.
            if !self.is_picked(row) {
                self.pick(row, false, false);
            }
            self.tell_pick();
            return self.press_pick();
        }
        if self.is_scattered() {
            let Some(path) = self.path_of(row) else { return Want::Nothing };
            return if is_dir {
                // In the map one goes on in the map.
                let map = matches!(self.tab().place, Place::Map(_)) && !self.shows_found();
                self.go(if map { Place::Map(path) } else { Place::Folder(path) })
            } else if archive::is_archive(&path) {
                self.go(Place::Inside { archive: path, folder: String::new() })
            } else {
                Want::Open(path)
            };
        }
        match self.tab().place.clone() {
            // It has tiles, no rows.
            Place::Home | Place::Same(_) | Place::Map(_) => Want::Nothing,
            Place::Server(s) if is_dir => self.go(Place::Server(Arc::new(s.inside(&name)))),
            // A copy of it, to be looked at.
            Place::Server(s) => Want::Server(Task::Fetch { from: (*s).clone(), names: vec![(name, false)], to: server::look_dir(), open: true }),
            Place::Far(here) => {
                let t = self.tab();
                let Some(far) = t.shown.get(row).and_then(|i| t.list.far.get(*i as usize)).map(PathBuf::from) else { return Want::Nothing };
                if !is_dir {
                    return Want::Open(far);
                }
                self.go(match Place::of(far, &name) {
                    // One goes back up the way one came.
                    Place::Far(f) if f.above.is_none() => Place::Far(Arc::new(Far { above: Some(here), ..(*f).clone() })),
                    other => other,
                })
            }
            Place::Folder(dir) => {
                let path = dir.join(&name);
                if is_dir {
                    self.go(Place::Folder(path))
                } else if archive::is_archive(&path) {
                    self.go(Place::Inside { archive: path, folder: String::new() })
                } else {
                    Want::Open(path)
                }
            }
            Place::Inside { archive, folder } => {
                let inner = if folder.is_empty() { name } else { format!("{folder}/{name}") };
                if is_dir { self.go(Place::Inside { archive, folder: inner }) } else { unpack(archive, Some([inner].into())) }
            }
        }
    }

    /// The chosen files in the order they are seen in.
    fn in_order(&self, chosen: Vec<PathBuf>) -> Vec<PathBuf> {
        // There can be a hundred thousand of them.
        let chosen: std::collections::HashSet<PathBuf> = chosen.into_iter().collect();
        (0..self.rows()).filter(|r| self.is_picked(*r)).filter_map(|r| self.path_of(r)).filter(|p| chosen.contains(p)).collect()
    }

    /// A map that isn't all there yet: a folder may hold more than it says.
    fn is_measured(&self) -> bool {
        matches!(self.tab().place, Place::Map(_)) && self.tab().finding && !self.shows_found()
    }

    /// Among duplicates it is looked once more before one is deleted: a file
    /// may have been written since they were compared.
    fn checked(&self, op: Op) -> Want {
        let (Op::Recycle(files) | Op::Delete(files)) = &op else { return Want::Do(op) };
        if self.is_measured() {
            return Want::Say(STILL_MEASURED.into());
        }
        if !matches!(self.tab().place, Place::Same(_)) || self.shows_found() {
            return Want::Do(op);
        }
        if self.tab().finding {
            return Want::Say("Still comparing. Press Stop to go on with what is found.".into());
        }
        let facts = same::facts(&self.tab().list, files);
        Want::DoIf(op, facts)
    }

    /// What is chosen, without what goes along with a folder that is chosen too.
    fn chosen_apart(&self) -> Vec<PathBuf> {
        let all = self.chosen();
        if !self.is_scattered() {
            return all;
        }
        let set: std::collections::HashSet<&Path> = all.iter().map(PathBuf::as_path).collect();
        all.iter().filter(|p| !p.ancestors().skip(1).any(|a| set.contains(a))).cloned().collect()
    }

    pub fn run(&mut self, cmd: Cmd) -> Want {
        // What was chosen in it is done now.
        let panel = self.panel.take();
        if let Some(opens) = [(Cmd::Send, Panel::Send), (Cmd::Get, Panel::Get)].iter().find(|c| c.0 == cmd).map(|c| c.1) {
            self.panel = (panel != Some(opens)).then_some(opens);
            return Want::Nothing;
        }
        let chosen = if matches!(cmd, Cmd::CopyPath | Cmd::Tag(_)) { self.chosen() } else { self.chosen_apart() };
        let ask = |what, text: &str| Some(Ask::new(what, text));
        if let Place::Far(_) = self.tab().place && !self.shows_found() {
            let far = self.chosen_far();
            // Only what is on a phone can be deleted here: elsewhere these are
            // whole drives, or what a computer shares.
            let on_device = self.tab().place.target().is_some() && far.iter().all(|f| far::is_device(&f.to_string_lossy()));
            match cmd {
                Cmd::Copy | Cmd::Recycle | Cmd::Delete | Cmd::More if far.is_empty() => return Want::Nothing,
                Cmd::Copy => return Want::Clip { files: far, cut: false },
                Cmd::Recycle | Cmd::Delete if !on_device => return Want::Nothing,
                // There is no Recycle Bin on a phone.
                Cmd::Recycle | Cmd::Delete => {
                    self.ask = ask(Asked::Delete(far), "");
                    return Want::Nothing;
                }
                Cmd::More => return Want::More(About::These(far)),
                Cmd::Properties => return if far.is_empty() { Want::Nothing } else { Want::Properties(About::These(far)) },
                Cmd::NewFolder => {
                    self.ask = self.tab().place.target().and_then(|d| ask(Asked::NewFolder(d), "New folder"));
                    return Want::Nothing;
                }
                _ => {}
            }
        }
        if let Some(s) = self.on_server() {
            let names = self.chosen_there();
            match cmd {
                Cmd::Copy | Cmd::Recycle | Cmd::Delete | Cmd::Rename if names.is_empty() => return Want::Nothing,
                Cmd::Copy => return Want::ServerClip(s, names),
                Cmd::Paste => return Want::PasteToServer(s),
                // A server has no Recycle Bin: it is asked first.
                Cmd::Recycle | Cmd::Delete => self.ask = ask(Asked::ServerDelete(s, names), ""),
                Cmd::NewFolder => self.ask = ask(Asked::ServerFolder(s), "New folder"),
                Cmd::Rename => {
                    if let [(one, is_dir)] = &names[..] {
                        self.ask = Some(Ask::for_name(Asked::ServerRename(s, one.clone()), one, !is_dir));
                    }
                }
                Cmd::CopyPath => return Want::CopyText(if names.is_empty() { s.address().to_string() } else { names.iter().map(|(n, _)| s.inside(n).address().to_string()).collect::<Vec<_>>().join("\r\n") }),
                Cmd::Open | Cmd::Back | Cmd::Forward | Cmd::Up | Cmd::Refresh | Cmd::SelectAll | Cmd::Hidden | Cmd::NewTab | Cmd::CloseTab | Cmd::Reopen | Cmd::Invert | Cmd::Preview | Cmd::Undo | Cmd::Redo | Cmd::Connect => return self.run_anywhere(cmd, chosen),
                Cmd::CopyName if !names.is_empty() => return Want::CopyText(names.iter().map(|n| n.0.as_str()).collect::<Vec<_>>().join("\r\n")),
                _ => {}
            }
            return Want::Nothing;
        }
        self.run_anywhere(cmd, chosen)
    }

    /// The server this is on.
    pub fn on_server(&self) -> Option<Spot> {
        match &self.tab().place {
            Place::Server(s) if !self.shows_found() => Some((**s).clone()),
            _ => None,
        }
    }

    /// What is chosen there, each with whether it is a folder.
    pub fn chosen_there(&self) -> Vec<(String, bool)> {
        (0..self.rows()).filter(|r| self.is_picked(*r)).filter_map(|r| self.entry(r)).map(|(n, e)| (n.to_string(), e.is_dir())).collect()
    }

    fn run_anywhere(&mut self, cmd: Cmd, chosen: Vec<PathBuf>) -> Want {
        let dir = self.tab().place.folder().map(Path::to_path_buf);
        let ask = |what, text: &str| Some(Ask::new(what, text));
        match cmd {
            Cmd::Connect => self.ask = ask(Asked::Connect(None), ""),
            Cmd::Open => return self.tab().cursor.map_or(Want::Nothing, |row| self.open(row)),
            Cmd::Back => {
                let Some(to) = self.tab_mut().back.pop() else { return Want::Nothing };
                let from = self.tab().place.clone();
                self.tab_mut().forward.push(from.clone());
                return self.arrive(to.clone(), (from.up() == Some(to)).then(|| from.title()));
            }
            Cmd::Forward => {
                let Some(to) = self.tab_mut().forward.pop() else { return Want::Nothing };
                let from = self.tab().place.clone();
                self.tab_mut().back.push(from);
                return self.arrive(to, None);
            }
            Cmd::Up => return self.tab().place.up().map_or(Want::Nothing, |up| self.go(up)),
            Cmd::Invert => {
                let others: BTreeSet<String> = (0..self.rows()).filter(|r| !self.is_picked(*r)).filter_map(|r| self.key(r)).collect();
                self.pick_nothing();
                (self.tab_mut().picked, self.tab_mut().ticked) = (others, true);
            }
            Cmd::KeepSearch => {
                let typed = self.typed.trim().to_string();
                return if typed.is_empty() { Want::Nothing } else { Want::KeepSearch(typed, true) };
            }
            // It takes the whole window: `View` does it.
            Cmd::Slides => {}
            Cmd::Refresh => {
                return match self.refresh() {
                    Want::Read(id, place) if place.takes_long() => Want::Again(id, place),
                    other => other,
                };
            }
            // In a map files lie in folders that are there too.
            Cmd::SelectAll if matches!(self.tab().place, Place::Map(_)) && !self.shows_found() => {}
            Cmd::SelectAll => {
                let all: BTreeSet<String> = (0..self.rows()).filter_map(|r| self.key(r)).collect();
                (self.tab_mut().picked, self.tab_mut().ticked) = (all, true);
            }
            Cmd::Hidden => {
                self.hidden = !self.hidden;
                self.arrange();
            }
            Cmd::NewTab => {
                self.add_tab(self.tab().place.clone());
                self.typed.clear();
                self.everywhere = false;
                return self.refresh();
            }
            Cmd::CloseTab if self.tabs.len() > 1 => return self.close_tab(self.at),
            Cmd::Reopen => {
                let Some((at, place)) = self.closed.pop() else { return Want::Nothing };
                self.at = at.min(self.tabs.len()).saturating_sub(1);
                self.add_tab(place);
                // The first one was at the very front.
                if at == 0 {
                    self.move_tab(0);
                }
                return self.show_tab(self.at);
            }
            Cmd::Unpack => {
                if let Place::Inside { archive, folder } = &self.tab().place {
                    let full = |n: &String| if folder.is_empty() { n.clone() } else { format!("{folder}/{n}") };
                    let only: BTreeSet<String> = self.tab().picked.iter().map(full).collect();
                    return unpack(archive.clone(), (!only.is_empty()).then_some(only));
                }
                if let [one] = &chosen[..] && archive::has_files_inside(one) {
                    return unpack(one.clone(), None);
                }
            }
            Cmd::UnpackFree => {
                if let [one] = &chosen[..] && eat::may_try(one) {
                    self.ask = ask(Asked::Free(one.clone()), "");
                }
            }
            Cmd::Paste | Cmd::Recycle | Cmd::Delete if self.open_zip().is_some() => {
                let Some((archive, folder)) = self.open_zip() else { return Want::Nothing };
                if cmd == Cmd::Paste {
                    return Want::PasteInside { archive, folder };
                }
                let full = |n: &String| if folder.is_empty() { n.clone() } else { format!("{folder}/{n}") };
                let remove: BTreeSet<String> = self.tab().picked.iter().map(full).collect();
                return if remove.is_empty() { Want::Nothing } else { Want::Edit(Edit { archive, folder, add: Vec::new(), remove }) };
            }
            Cmd::Paste => return self.tab().place.target().map_or(Want::Nothing, Want::PasteInto),
            Cmd::Undo | Cmd::Redo if self.changing => {}
            Cmd::Undo => {
                self.back_at = self.begun;
                return self.undo.pop().map_or(Want::Nothing, |u| Want::Do(Op::Back(u)));
            }
            Cmd::Redo => return self.again.pop().map_or(Want::Nothing, |u| Want::Do(Op::Again(u))),
            Cmd::Doubles => {
                let Some(folder) = self.meant_folder() else { return Want::Nothing };
                return self.go(Place::Same(folder));
            }
            Cmd::Map => {
                let Some(folder) = self.meant_folder() else { return Want::Nothing };
                return self.go(Place::Map(folder));
            }
            // From Home both are asked for.
            Cmd::SyncWith => return Want::SyncWith(self.meant_folder(), None),
            Cmd::PickDoubles => {
                // The first under each heading stays.
                let more = |r: &usize| self.heading(*r).is_none() && *r > 0 && self.heading(*r - 1).is_none();
                let all: BTreeSet<String> = (0..self.rows()).filter(more).filter_map(|r| self.key(r)).collect();
                self.pick_nothing();
                (self.tab_mut().picked, self.tab_mut().ticked) = (all, true);
            }
            Cmd::Terminal => return self.meant_folder().map_or(Want::Nothing, Want::Terminal),
            Cmd::Pin => return self.meant_folder().map_or(Want::Nothing, |f| { let on = !self.pins.has(&f); Want::Pin(f, on) }),
            Cmd::NewFile => self.ask = dir.and_then(|d| ask(Asked::NewFile(d), "New file.txt")),
            Cmd::Grid => self.set_style(Style { grid: !self.style().grid, ..self.style() }),
            Cmd::Share if !chosen.is_empty() => return Want::Share(chosen),
            Cmd::SendAway if !chosen.is_empty() => return Want::SendAway(chosen),
            // Nothing is chosen yet: it is asked what.
            Cmd::Share | Cmd::SendAway => return Want::ChooseToSend(dir.or_else(|| self.downloads.clone()), if cmd == Cmd::Share { Reach::Near } else { Reach::Far }),
            Cmd::GetNear => return Want::Share(Vec::new()),
            // Where one is, or where it went the last time, or where downloads go.
            Cmd::GetAway => self.ask = dir.or_else(|| self.receives.clone()).or_else(|| self.downloads.clone()).and_then(|d| ask(Asked::Code(d), "")),
            Cmd::Tag(_) if chosen.is_empty() => {}
            Cmd::Tag(tag) => return Want::Tag(chosen, tag),
            Cmd::Preview => self.preview = !self.preview,
            Cmd::Sizes => {
                self.sized = !self.sized;
                self.size_sort = Sort { by: By::Size, down: true };
                let t = self.tab_mut();
                // What was measured is put in again when it is wanted.
                Arc::make_mut(&mut t.list).sized = false;
                self.arrange();
            }
            // Done before it comes to this.
            Cmd::Send | Cmd::Get => {}
            // These take both panes: `View` does them.
            Cmd::TwoPanes | Cmd::OtherPane | Cmd::CopyOver | Cmd::MoveOver | Cmd::Compare | Cmd::SyncPanes => {}
            Cmd::PickNews => {
                let news = |r: &usize| self.entry(*r).is_some_and(|(n, _)| self.mark(n).is_some_and(Mark::is_news));
                let all: BTreeSet<String> = (0..self.rows()).filter(news).filter_map(|r| self.key(r)).collect();
                self.pick_nothing();
                (self.tab_mut().picked, self.tab_mut().ticked) = (all, true);
            }
            Cmd::Convert => {
                if let Some(subject) = Subject::of(&chosen) {
                    self.ask = Some(Ask { into: Some(Into { format: subject.formats()[0].0, size: None }), ..Ask::new(Asked::Convert(chosen), "") });
                }
            }
            Cmd::NewFolder => self.ask = dir.and_then(|d| ask(Asked::NewFolder(d), "New folder")),
            Cmd::Properties => {
                let about = if chosen.is_empty() { dir.into_iter().collect() } else { chosen };
                return if about.is_empty() { Want::Nothing } else { Want::Properties(About::These(about)) };
            }
            Cmd::More if chosen.is_empty() => return dir.map_or(Want::Nothing, |d| Want::More(About::Space(d))),
            // Windows' own menu deletes, too.
            Cmd::More if self.is_measured() => return Want::Say(STILL_MEASURED.into()),
            Cmd::More => return Want::More(About::These(chosen)),
            _ if chosen.is_empty() => {}
            Cmd::OpenWith => {
                if let [one] = &chosen[..] {
                    return Want::OpenWith(one.clone());
                }
            }
            Cmd::RunAs => {
                if let [one] = &chosen[..] && menu::is_program(one) {
                    return Want::RunAs(one.clone());
                }
            }
            Cmd::CopyName => return Want::CopyText(chosen.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\r\n")),
            // Windows numbers what is copied to where it is already.
            Cmd::Duplicate if !self.is_scattered() => return dir.map_or(Want::Nothing, |to| Want::Do(Op::Copy { files: chosen, to })),
            Cmd::Duplicate => {}
            Cmd::Gather => self.ask = dir.filter(|_| !self.is_scattered()).and_then(|dir| ask(Asked::Gather { dir, files: chosen }, "New folder")),
            Cmd::CopyTo | Cmd::MoveTo | Cmd::MakeLink => {
                let way = match cmd {
                    Cmd::CopyTo => Way::Copy,
                    Cmd::MoveTo => Way::Move,
                    _ => Way::Link,
                };
                self.ask = ask(Asked::To { files: chosen, way }, "");
            }
            Cmd::OnDesktop => return Want::OnDesktop(chosen),
            Cmd::Checksum => {
                if let [one] = &chosen[..] {
                    self.ask = ask(Asked::Sum { file: one.clone(), sum: None }, "");
                    return Want::Sum(one.clone());
                }
            }
            Cmd::Turn(right) => return Want::Turn(chosen.into_iter().filter(|p| menu::can_turn(p)).collect(), right),
            Cmd::OnePdf => return Want::OnePdf(self.in_order(chosen).into_iter().filter(|p| menu::is_picture(p)).collect()),
            Cmd::Wallpaper => {
                if let [one] = &chosen[..] {
                    return Want::Wallpaper(one.clone());
                }
            }
            Cmd::TextOut => {
                if let [one] = &chosen[..] {
                    return Want::TextOut(one.clone());
                }
            }
            Cmd::Mount => {
                if let [one] = &chosen[..] && menu::is_disc(one) {
                    return Want::Mount(one.clone());
                }
            }
            Cmd::Cut => return Want::Clip { files: chosen, cut: true },
            Cmd::Copy => return Want::Clip { files: chosen, cut: false },
            Cmd::Recycle => return self.checked(Op::Recycle(chosen)),
            Cmd::Delete => self.ask = ask(Asked::Delete(chosen), ""),
            Cmd::Rename => {
                self.ask = match &chosen[..] {
                    [one] => Some(Ask::for_name(Asked::Rename(one.clone()), &one.file_name().unwrap_or_default().to_string_lossy(), !self.has_folder())),
                    // In the order they are seen in, so they are counted that way.
                    _ => {
                        let seen = self.in_order(chosen);
                        // Only in one folder are the names each other's neighbours.
                        if self.is_scattered() { None } else { ask(Asked::RenameMany(seen), "* #") }
                    }
                };
            }
            Cmd::Pack(kind) => {
                let (dir, stem) = beside(&chosen);
                return Want::Pack { files: chosen, dir, plan: Plan::new(&stem, kind) };
            }
            Cmd::PackWith => {
                let (dir, stem) = beside(&chosen);
                self.ask = Some(Ask { plan: Some(Plan::new(&stem, Kind::Zip)), ..Ask::new(Asked::Pack { files: chosen, dir }, &stem) });
            }
            Cmd::WhoHolds => return Want::WhoHolds(chosen[0].clone()),
            Cmd::CopyPath => return Want::CopyText(chosen.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\r\n")),
            Cmd::CloseTab => {}
        }
        Want::Nothing
    }

    /// Which other folder is it to be, for what somebody sends?
    pub fn asks_where(&self) -> Want {
        match self.ask.as_ref().map(|a| &a.what) {
            Some(Asked::Code(dir)) => Want::ChooseInto(dir.clone()),
            _ => Want::Nothing,
        }
    }

    /// What somebody sends goes into this folder, also the next time.
    pub fn receive_into(&mut self, dir: PathBuf) {
        if let Some(ask) = &mut self.ask
            && let Asked::Code(into) = &mut ask.what
        {
            *into = dir.clone();
            ask.trouble = None;
        }
        self.receives = Some(dir);
    }

    /// What was typed into the question is the answer.
    pub fn answer(&mut self) -> Want {
        let Some(ask) = self.ask.clone() else { return Want::Nothing };
        let text = ask.field.text.trim_end().to_string();
        let trouble = match &ask.what {
            Asked::Pack { .. } => bad_name(&text).map(str::to_string).or_else(|| {
                // A ZIP has no agreed way to keep others: only we could open it again.
                let is_zip = ask.plan.as_ref().is_none_or(|p| p.kind == Kind::Zip);
                (is_zip && !ask.secret.text.is_ascii()).then(|| "A ZIP's password can only have English letters, numbers and signs. 7z takes any.".to_string())
            }),
            Asked::NewFile(dir) | Asked::Gather { dir, .. } if bad_name(&text).is_none() && dir.join(&text).exists() => Some("There is one with this name already.".to_string()),
            Asked::Rename(_) | Asked::NewFolder(_) | Asked::NewFile(_) | Asked::Gather { .. } => bad_name(&text).map(str::to_string),
            Asked::RenameMany(files) => self.names_for(files, &ask.field.text).err(),
            // Spaces may belong to a password.
            Asked::Delete(_) | Asked::Convert(_) | Asked::Free(_) | Asked::ServerDelete(..) | Asked::Sync { .. } | Asked::Replace(_) | Asked::Trust { .. } | Asked::To { .. } | Asked::EmptyBin { .. } => None,
            // It is still being read.
            Asked::Sum { sum: None, .. } => return Want::Nothing,
            Asked::Sum { .. } => None,
            Asked::ServerFolder(_) | Asked::ServerRename(..) => (text.is_empty() || text.contains(['/', '\\'])).then(|| "This name can't be used on the server.".to_string()),
            Asked::SignIn(_) => text.is_empty().then(|| "Type your name on that server.".to_string()),
            Asked::Connect(None) => connects_to(&text).is_none().then(|| "Type its address, like sftp://example.com".to_string()),
            Asked::Connect(Some(_)) => (text.is_empty() || !text.chars().all(|c| c.is_alphanumeric() || " -_".contains(c))).then(|| "Give it a name of letters and numbers.".to_string()),
            Asked::Password { .. } => ask.field.text.is_empty().then(|| "Type the password.".to_string()),
            Asked::Code(_) => Code::read(&text).is_none().then(|| "A code has 16 letters and numbers.".to_string()),
        };
        if let Some(why) = trouble {
            self.ask = Some(Ask { trouble: Some(why), ..ask });
            return Want::Nothing;
        }
        self.ask = None;
        match ask.what {
            Asked::Rename(file) if file.file_name().is_some_and(|n| n.to_string_lossy() == text) => Want::Nothing,
            Asked::Rename(file) => {
                self.tab_mut().seek = Some(text.clone());
                Want::Do(Op::Rename(vec![(file, text)]))
            }
            Asked::NewFolder(dir) => {
                self.tab_mut().seek = Some(text.clone());
                Want::Do(Op::NewFolder { dir, name: text })
            }
            Asked::NewFile(dir) => {
                self.tab_mut().seek = Some(text.clone());
                Want::Do(Op::NewFile { dir, name: text })
            }
            Asked::Password { archive, dir, only, frees } => Want::Unpack { archive, dir, only, password: Some(ask.field.text), frees },
            Asked::Free(archive) => match unpack(archive, None) {
                Want::Unpack { archive, dir, only, password, .. } => Want::Unpack { archive, dir, only, password, frees: true },
                other => other,
            },
            Asked::Pack { files, dir } => {
                let plan = ask.plan.unwrap_or_else(|| Plan::new(&text, Kind::Zip));
                Want::Pack { files, dir, plan: Plan { stem: text, password: Some(ask.secret.text).filter(|p| !p.is_empty() && plan.kind.is_full()), split: plan.split.filter(|_| plan.kind.is_full()), ..plan } }
            }
            Asked::Gather { dir, files } => {
                self.tab_mut().seek = Some(text.clone());
                Want::Do(Op::Gather { dir, name: text, files })
            }
            // None of those that are shown: another one is asked for.
            Asked::To { files, way } => Want::ChooseTo { files, way },
            Asked::Sum { sum, .. } => sum.and_then(Result::ok).map_or(Want::Nothing, Want::CopyText),
            Asked::EmptyBin { .. } => Want::EmptyBin,
            Asked::Delete(files) => self.checked(Op::Delete(files)),
            Asked::Sync { a, b, .. } => Want::KeepSame(a, b),
            Asked::Replace(file) => Want::Picked(vec![file]),
            Asked::Trust { spot, key } => Want::Trust(spot, key),
            Asked::SignIn(spot) => Want::SignIn(spot.with_user(&text), ask.secret.text),
            Asked::ServerFolder(at) => {
                self.tab_mut().seek = Some(text.clone());
                Want::Server(Task::Folder { at, name: text })
            }
            Asked::ServerRename(_, from) if from == text => Want::Nothing,
            Asked::ServerRename(at, from) => {
                self.tab_mut().seek = Some(text.clone());
                Want::Server(Task::Rename { at, from, to: text })
            }
            Asked::ServerDelete(at, names) => Want::Server(Task::Delete { at, names }),
            Asked::Code(dir) => Code::read(&text).map_or(Want::Nothing, |code| Want::GetAway(code, dir)),
            Asked::Connect(None) => connects_to(&text).map_or(Want::Nothing, |(spot, word)| Want::AddServer(spot, word)),
            Asked::Connect(Some(i)) => server::CLOUDS.get(i).map_or(Want::Nothing, |c| Want::AddCloud(c.0, text)),
            Asked::Convert(files) => ask.into.map_or(Want::Nothing, |into| Want::Convert { files, into }),
            Asked::RenameMany(files) => {
                let names = self.names_for(&files, &ask.field.text).unwrap_or_default();
                // Those that keep their name are left alone.
                let all: Vec<(PathBuf, String)> = files.into_iter().zip(names).filter(|(f, n)| !f.ends_with(n)).collect();
                if all.is_empty() { Want::Nothing } else { Want::Do(Op::Rename(all)) }
            }
        }
    }

    /// One of the folders that are shown is the one.
    pub fn send_to(&mut self, to: PathBuf) -> Want {
        match self.ask.take().map(|a| a.what) {
            Some(Asked::To { files, way }) => Want::Do(way.op(files, to)),
            _ => Want::Nothing,
        }
    }

    /// The sum of a file is known, or why it isn't; if somebody still waits for it.
    pub fn set_sum(&mut self, of: &Path, found: Result<String, String>) {
        if let Some(Asked::Sum { file, sum }) = self.ask.as_mut().map(|a| &mut a.what)
            && file == of
        {
            *sum = Some(found);
        }
    }

    /// The pictures that are chosen, or all that are here, and which comes first.
    pub fn slides(&self) -> Option<Slides> {
        let is_one = |r: &usize| self.entry(*r).is_some_and(|(_, e)| !e.is_dir()) && self.path_of(*r).is_some_and(|p| menu::is_picture(&p));
        let rows: Vec<usize> = (0..self.rows()).filter(is_one).collect();
        let picked: Vec<usize> = rows.iter().copied().filter(|r| self.is_picked(*r)).collect();
        // One alone is where it begins.
        let (rows, first) = if picked.len() > 1 { (picked, 0) } else { let first = picked.first().and_then(|p| rows.iter().position(|r| r == p)).unwrap_or(0); (rows, first) };
        Slides::new(rows.into_iter().filter_map(|r| self.path_of(r)).collect(), first)
    }

    /// How what is in this folder stands to what Git has of it.
    pub fn set_git(&mut self, dir: &Path, marks: Option<git::Marks>) {
        if self.tab().place.folder() == Some(dir) {
            self.git = marks.filter(|m| !m.is_empty()).map(|m| (dir.to_path_buf(), m));
        }
    }

    pub fn git_of(&self, name: &str) -> Option<git::Mark> {
        let (dir, marks) = self.git.as_ref()?;
        (!self.is_scattered() && self.tab().place.folder() == Some(dir)).then(|| marks.get(&name.to_lowercase()).copied())?
    }

    /// What is here, each with whether it is a folder, for looking what has changed.
    pub fn names_here(&self) -> Option<(PathBuf, Vec<(String, bool)>)> {
        let (dir, list) = self.listing().filter(|_| matches!(self.tab().place, Place::Folder(_)))?;
        Some((dir.to_path_buf(), list.entries.iter().map(|e| (list.name(e).to_string(), e.is_dir())).collect()))
    }

    /// No tab stays on a drive that is taken out: those go Home.
    pub fn leave_drive(&mut self, root: &Path) {
        for t in &mut self.tabs {
            let is_on = match &t.place {
                Place::Folder(p) | Place::Same(p) | Place::Map(p) | Place::Inside { archive: p, .. } => p.starts_with(root),
                Place::Home | Place::Far(_) | Place::Server(_) => false,
            };
            if is_on {
                (t.place, t.reading) = (Place::Home, true);
                (t.list, t.listed) = (Arc::default(), None);
                (t.shown, t.heads, t.picked) = (Vec::new(), Vec::new(), BTreeSet::new());
                (t.cursor, t.anchor, t.scroll) = (None, None, 0.0);
            }
        }
        self.git = None;
    }

    /// What is shown now, for telling when it is another place; and the side it lies
    /// on from where one was: 1 is deeper, -1 is back out.
    pub fn shown(&self) -> (u64, f32) {
        let t = self.tab();
        let key = if self.is_home() { motion::key("home") } else if self.shows_found() { motion::key("found") } else { motion::key(format!("{:?}", t.listed)) };
        (key, self.side)
    }

    /// Whether the folder has something of this name, shown or not.
    pub fn has_name(&self, name: &str) -> bool {
        let list = &self.tab().list;
        list.entries.iter().any(|e| list.name(e) == name)
    }

    /// Whether a folder is among what is chosen.
    pub fn has_folder(&self) -> bool {
        (0..self.rows()).any(|r| self.is_picked(r) && self.entry(r).is_some_and(|(_, e)| e.is_dir()))
    }

    pub fn has_closed(&self) -> bool {
        !self.closed.is_empty()
    }

    /// A server that was never seen before shows its key.
    pub fn ask_trust(&mut self, spot: &Spot, key: String) {
        self.ask = Some(Ask::new(Asked::Trust { spot: spot.clone(), key }, ""));
    }

    /// What is chosen, with whether each is a folder.
    fn chosen_kinds(&self) -> Vec<(PathBuf, bool)> {
        (0..self.rows()).filter(|r| self.is_picked(*r)).filter_map(|r| Some((self.path_of(r)?, self.entry(r)?.1.is_dir()))).collect()
    }

    /// The name another program gets says what is chosen.
    pub fn tell_pick(&mut self) {
        let chosen = self.chosen_kinds();
        let here = self.tab().place.folder().map(Path::to_path_buf);
        if let Some(pick) = &mut self.pick {
            pick.follow(here.as_deref(), &chosen);
        }
    }

    /// The button that gives another program what it has asked for.
    pub fn press_pick(&mut self) -> Want {
        let Some(pick) = &self.pick else { return Want::Nothing };
        let look = |p: &Path| std::fs::metadata(super::folder::long(p)).ok().map(|m| m.is_dir());
        match pick.decide(self.tab().place.folder(), &self.chosen_kinds(), look, crate::shell::knows_ending, crate::links::leads_to) {
            Outcome::Nothing => Want::Nothing,
            Outcome::Go(folder) => {
                if let Some(p) = &mut self.pick {
                    p.name.clear();
                }
                self.go(Place::Folder(folder))
            }
            Outcome::Answer(files) => Want::Picked(files),
            Outcome::Replaces(file) => {
                self.ask = Some(Ask::new(Asked::Replace(file), ""));
                Want::Nothing
            }
            Outcome::Trouble(why) => Want::Say(why),
        }
    }

    /// Only files of another kind are shown.
    pub fn choose_kind(&mut self, kind: usize) {
        if let Some(p) = &mut self.pick {
            p.choose_kind(kind);
        }
        self.arrange();
        self.arrange_found();
    }

    /// What it comes to if these two are kept the same.
    pub fn ask_sync(&mut self, a: PathBuf, b: PathBuf, sum: Sum) {
        self.ask = Some(Ask::new(Asked::Sync { a, b, sum }, ""));
    }

    /// A server wants to know who is there.
    pub fn ask_who(&mut self, spot: &Spot, wrong: bool) {
        let user = spot.server.user.clone();
        self.ask = Some(Ask { in_secret: !user.is_empty(), trouble: wrong.then(|| "The server doesn't take these.".to_string()), ..Ask::new(Asked::SignIn(spot.clone()), &user) });
    }

    /// Unpacking needs a password, or got a wrong one.
    pub fn ask_password(&mut self, archive: PathBuf, dir: PathBuf, only: Option<BTreeSet<String>>, frees: bool, wrong: bool) {
        self.ask = Some(Ask { trouble: wrong.then(|| archive::Fail::WrongPassword.words()), ..Ask::new(Asked::Password { archive, dir, only, frees }, "") });
    }

    /// There is no room beside the archive: perhaps in its place. Or that was
    /// `begun` before, and is the only way to go on.
    pub fn ask_to_free(&mut self, archive: PathBuf, begun: bool) {
        self.ask = Some(Ask { trouble: Some(if begun { "Parts of it are out already. This unpacks the rest." } else { "There isn't room for all of it beside the archive." }.into()), ..Ask::new(Asked::Free(archive), "") });
    }

    /// Windows' menu for a folder or drive that is shown outside of the rows.
    pub fn more_of(place: &Place) -> Want {
        place.folder().map_or(Want::Nothing, |p| Want::More(About::These(vec![p.to_path_buf()])))
    }

    /// Something new is there: choose it when the folder is read again.
    pub fn seek(&mut self, path: &Path) -> Want {
        if self.tab().place.folder() != path.parent() {
            return Want::Nothing;
        }
        self.tab_mut().seek = path.file_name().map(|n| n.to_string_lossy().into_owned());
        self.refresh()
    }
}

/// The rows of a list in order, with headings between them where there are
/// groups, and the words of those.
fn arranged(list: &Listing, place: &Place, style: Style, typed: &str, hidden: bool, tags: &Tags, pick: Option<&Pick>) -> (Vec<u32>, Vec<String>) {
    let today = counter::today();
    let dir = place.folder();
    let tag = |i: usize, e: &Entry| if tags.is_empty() { None } else if list.whole { tags.of(Path::new(list.far.get(i)?), e.id) } else { tags.of(&dir?.join(list.name(e)), e.id) };
    let (mut rows, heads) = styles::rows(list, &Wish { style, query: &Query::read(typed, today), hidden, today, offset_ms: counter::offset_ms(), tag: &tag });
    if !list.above.is_empty() {
        // The first is the folder the map is of: nothing can be done with that.
        rows.retain(|r| *r != 0);
    }
    if let Some(pick) = pick {
        rows.retain(|r| *r >= styles::HEADINGS || list.entries.get(*r as usize).is_some_and(|e| pick.shows(list.name(e), e.is_dir())));
        // A heading with nothing left below it goes too.
        let is_head = |r: Option<&u32>| r.is_none_or(|r| *r >= styles::HEADINGS);
        rows = (0..rows.len()).filter(|i| !(is_head(rows.get(*i)) && is_head(rows.get(i + 1)))).map(|i| rows[i]).collect();
    }
    (rows, heads)
}

/// A server's address as people type it: also without what kind it is.
fn connects_to(text: &str) -> Option<(Spot, Option<String>)> {
    let text = text.trim();
    let whole = if text.contains("://") { text.to_string() } else { format!("ftp://{text}") };
    Spot::read(&whole).filter(|(s, _)| s.server.kind != server::Kind::Cloud)
}

/// What a place's own style is kept under. None: it has no rows.
fn place_key(place: &Place) -> Option<String> {
    match place {
        Place::Home => None,
        Place::Folder(p) => Some(styles::key(p)),
        Place::Inside { archive, .. } => Some(styles::key(archive)),
        Place::Far(f) => Some(styles::key(Path::new(&f.name))),
        // These have one order only.
        Place::Same(_) | Place::Map(_) => None,
        Place::Server(s) => Some(styles::key(Path::new(s.address()))),
    }
}

/// Whether one goes deeper from `from` to `to` (1), or back out (-1).
fn side_of(from: &Place, to: &Place) -> f32 {
    if *from == Place::Home {
        return 1.0;
    }
    if *to == Place::Home {
        return -1.0;
    }
    let within = |inner: &Place, outer: &Place| std::iter::successors(inner.up(), Place::up).take(64).any(|p| p == *outer);
    if within(to, from) { 1.0 } else if within(from, to) { -1.0 } else { 0.0 }
}

/// Unpacks beside the archive.
fn unpack(archive: PathBuf, only: Option<BTreeSet<String>>) -> Want {
    let dir = archive.parent().map(Path::to_path_buf).unwrap_or_default();
    Want::Unpack { archive, dir, only, password: None, frees: false }
}

/// Where a new archive of these goes, and its name: after the only one, or
/// after the folder they are in.
fn beside(files: &[PathBuf]) -> (PathBuf, String) {
    let dir = files.first().and_then(|f| f.parent()).map(Path::to_path_buf).unwrap_or_default();
    let named = match files {
        [one] if one.is_dir() => one.file_name(),
        [one] => one.file_stem(),
        _ => dir.file_name(),
    };
    let stem = named.map_or_else(|| "Archive".into(), |n| n.to_string_lossy().into_owned());
    (dir, stem)
}

/// The part of an archive that is directly in `folder`.
pub fn inside(items: &[archive::Item], folder: &str) -> Listing {
    const DIR: u32 = 0x10;
    let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    let mut list = Listing::default();
    let mut folders = BTreeSet::new();
    for i in items {
        let Some(rest) = i.name.trim_end_matches('/').strip_prefix(prefix.as_str()).filter(|r| !r.is_empty()) else { continue };
        let modified = i.modified.and_then(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH).ok()).and_then(|d| i64::try_from(d.as_nanos() / 100).ok()?.checked_add(116_444_736_000_000_000)).unwrap_or(0);
        match rest.split_once('/') {
            // Something deeper: its folder may have no entry of its own.
            Some((dir, _)) if folders.insert(dir.to_string()) => list.push(dir, 0, 0, DIR),
            None if i.is_dir && folders.insert(rest.to_string()) => list.push(rest, 0, modified, DIR),
            None if !i.is_dir => list.push(rest, i.size, modified, 0),
            _ => {}
        }
    }
    list
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const DIR: u32 = 0x10;

    pub fn listing(names: &[&str]) -> Listing {
        let mut l = Listing::default();
        for n in names {
            let dir = n.ends_with('/');
            l.push(n.trim_end_matches('/'), if dir { 0 } else { 1000 }, 134_100_000_000_000_000, if dir { DIR } else { 0 });
        }
        l
    }

    /// What was found, by whole paths.
    fn hits<S: AsRef<str>>(paths: &[S]) -> Listing {
        let mut l = Listing::default();
        paths.iter().for_each(|p| l.push_whole(Path::new(p.as_ref()), 1, 0, 0, 0));
        l
    }

    fn at(names: &[&str]) -> Files {
        let mut f = Files::new(PathBuf::from(r"C:\Work"));
        arrive(&mut f, names);
        f
    }

    fn arrive(f: &mut Files, names: &[&str]) {
        let (id, place) = (f.tab().id, f.tab().place.clone());
        f.read(id, &place, Ok(listing(names)));
    }

    fn picked(f: &Files) -> Vec<&str> {
        f.tab().picked.iter().map(String::as_str).collect()
    }

    fn folder(p: &str) -> Place {
        Place::Folder(p.into())
    }

    #[test]
    fn a_folder_opens_here_and_a_file_with_its_program() {
        let mut f = at(&["Old/", "a.txt", "b.zip"]);
        assert_eq!(f.open(1), Want::Open(PathBuf::from(r"C:\Work\a.txt")));
        assert_eq!(f.open(2), Want::Read(1, Place::Inside { archive: r"C:\Work\b.zip".into(), folder: String::new() }), "an archive opens like a folder");
        arrive(&mut f, &["in/", "x.txt"]);
        assert_eq!(f.open(0), Want::Read(1, Place::Inside { archive: r"C:\Work\b.zip".into(), folder: "in".into() }));
    }

    #[test]
    fn a_file_in_an_archive_is_unpacked_when_it_is_opened() {
        let mut f = at(&["b.zip"]);
        f.open(0);
        arrive(&mut f, &["x.txt"]);
        let want = Want::Unpack { archive: r"C:\Work\b.zip".into(), dir: r"C:\Work".into(), only: Some(["x.txt".to_string()].into()), password: None, frees: false };
        assert_eq!(f.open(0), want);
        f.pick(0, false, false);
        assert_eq!(f.run(Cmd::Unpack), want);
        assert_eq!((f.run(Cmd::Rename), f.run(Cmd::Cut), f.run(Cmd::NewFolder)), (Want::Nothing, Want::Nothing, Want::Nothing));
    }

    #[test]
    fn back_and_forward_lead_the_way_one_came() {
        let mut f = at(&["Old/"]);
        f.open(0);
        assert_eq!([Cmd::Back, Cmd::Forward, Cmd::Up, Cmd::Refresh].map(|c| f.leads(c)), [true, false, true, true]);
        assert_eq!(f.run(Cmd::Back), Want::Read(1, folder(r"C:\Work")));
        assert!(f.leads(Cmd::Forward) && !f.leads(Cmd::Back));
        assert_eq!(f.run(Cmd::Back), Want::Nothing, "the beginning");
        assert_eq!(f.run(Cmd::Forward), Want::Read(1, folder(r"C:\Work\Old")));
        assert_eq!(f.run(Cmd::Up), Want::Read(1, folder(r"C:\Work")));
        arrive(&mut f, &["Old/", "Other/"]);
        assert_eq!(picked(&f), ["Old"], "one sees where one came from");
        assert_eq!(f.run(Cmd::Forward), Want::Nothing, "a new way was taken");
    }

    #[test]
    fn rows_of_the_last_folder_can_be_seen_but_never_acted_on() {
        let mut f = at(&["Old/", "a.txt"]);
        f.open(0);
        assert_eq!(f.rows(), 2, "still drawn, so nothing flickers");
        f.pick(1, false, false);
        f.run(Cmd::SelectAll);
        assert!(f.chosen().is_empty() && f.tab().picked.is_empty(), "C:\\Work\\Old\\a.txt is another file");
        assert_eq!((f.open(1), f.run(Cmd::Recycle), f.run(Cmd::Open)), (Want::Nothing, Want::Nothing, Want::Nothing));
        arrive(&mut f, &["a.txt"]);
        assert!(f.tab().picked.is_empty());
        f.pick(0, false, false);
        assert_eq!(f.run(Cmd::Recycle), Want::Do(Op::Recycle(vec![r"C:\Work\Old\a.txt".into()])));
        // Read again, the same folder can be used meanwhile.
        f.run(Cmd::Refresh);
        assert_eq!(f.chosen().len(), 1);
    }

    #[test]
    fn what_was_chosen_here_is_not_chosen_everywhere() {
        let mut f = at(&["report.txt"]);
        f.search("rep");
        f.pick(0, false, false);
        f.set_everywhere(true);
        assert_eq!((f.chosen(), f.run(Cmd::Recycle)), (vec![], Want::Nothing));
    }

    #[test]
    fn a_tab_that_comes_forward_is_read_again() {
        let mut f = at(&["a"]);
        f.run(Cmd::NewTab);
        assert_eq!(f.show_tab(0), Want::Read(1, folder(r"C:\Work")));
        f.show_tab(1);
        assert_eq!(f.run(Cmd::CloseTab), Want::Read(1, folder(r"C:\Work")));
    }

    #[test]
    fn an_answer_for_a_place_one_has_left_is_ignored() {
        let mut f = at(&["Old/"]);
        f.open(0);
        f.read(1, &folder(r"C:\Work"), Ok(listing(&["late"])));
        assert!(f.tab().reading);
        f.read(1, &folder(r"C:\Work\Old"), Err("No.".into()));
        assert_eq!((f.tab().trouble.as_deref(), f.rows()), (Some("No."), 0));
    }

    #[test]
    fn pinning_and_the_command_line_are_about_the_chosen_folder_or_this_one() {
        let mut f = at(&["Trip/", "a.txt"]);
        let here = f.tab().place.folder().unwrap().to_path_buf();
        let row = |f: &Files, name: &str| (0..f.rows()).find(|r| f.entry(*r).is_some_and(|e| e.0 == name)).unwrap();
        assert_eq!((f.run(Cmd::Terminal), f.run(Cmd::Pin)), (Want::Terminal(here.clone()), Want::Pin(here.clone(), true)));
        f.pick(row(&f, "Trip"), false, false);
        assert_eq!(f.run(Cmd::Terminal), Want::Terminal(here.join("Trip")));
        f.pins = f.pins.with(&here.join("trip"), true);
        assert_eq!(f.run(Cmd::Pin), Want::Pin(here.join("Trip"), false), "it is there already");
        f.pick(row(&f, "a.txt"), false, false);
        assert_eq!((f.run(Cmd::Terminal), f.run(Cmd::Pin)), (Want::Nothing, Want::Nothing));
        f.run(Cmd::NewFile);
        assert_eq!(f.answer(), Want::Do(Op::NewFile { dir: here, name: "New file.txt".into() }));
    }

    #[test]
    fn ctrl_and_shift_choose_several() {
        let mut f = at(&["a", "b", "c", "d", "e"]);
        f.pick(1, false, false);
        f.pick(3, true, false);
        assert_eq!(picked(&f), ["b", "d"]);
        f.pick(3, true, false);
        assert_eq!(picked(&f), ["b"], "taken away again");
        f.pick(1, false, false);
        f.pick(3, false, true);
        assert_eq!(picked(&f), ["b", "c", "d"]);
        f.pick(0, false, true);
        assert_eq!(picked(&f), ["a", "b"], "from where it began");
        f.run(Cmd::SelectAll);
        assert_eq!(picked(&f).len(), 5);
        f.pick(2, false, false);
        f.step(1, true);
        f.step(1, true);
        assert_eq!(picked(&f), ["c", "d", "e"]);
        f.step(1, false);
        assert_eq!(picked(&f), ["e"], "the end");
    }

    #[test]
    fn a_box_chooses_what_it_touches() {
        let mut f = at(&["a", "b", "c", "d", "e"]);
        f.pick(4, false, false);
        f.begin_band((300.0, 1.2 * ROW_H), false);
        f.draw_band((100.0, 3.1 * ROW_H), 400.0);
        assert_eq!((picked(&f), f.tab().cursor), (vec!["b", "c", "d"], Some(3)));
        assert_eq!(f.band().map(|b| (b.x, b.w)), Some((100.0, 200.0)));
        // Back again, and beyond the first row and the last.
        f.draw_band((100.0, -50.0), 400.0);
        assert_eq!(picked(&f), ["a", "b"]);
        f.draw_band((100.0, 900.0 * ROW_H), 400.0);
        assert_eq!(picked(&f), ["b", "c", "d", "e"]);
        f.draw_band((450.0, 1.3 * ROW_H), 400.0);
        f.end_band();
        assert!(!f.has_band() && f.band().is_none());
        // With Ctrl what was chosen stays, also when the box leaves it again.
        f.pick(0, false, false);
        f.begin_band((0.0, 2.5 * ROW_H), true);
        f.draw_band((9.0, 3.5 * ROW_H), 400.0);
        assert_eq!(picked(&f), ["a", "c", "d"]);
        f.draw_band((9.0, 2.6 * ROW_H), 400.0);
        assert_eq!(picked(&f), ["a", "c"]);
        // Below all rows it chooses nothing.
        f.begin_band((0.0, 7.0 * ROW_H), false);
        f.draw_band((50.0, 9.0 * ROW_H), 400.0);
        assert!(picked(&f).is_empty());
    }

    #[test]
    fn a_box_ends_with_the_folder_it_was_begun_in() {
        let mut f = at(&["a", "b", "c"]);
        f.pick(0, false, false);
        f.begin_band((0.0, 1.5 * ROW_H), true);
        f.draw_band((9.0, 1.6 * ROW_H), 400.0);
        assert_eq!(picked(&f), ["a", "b"]);
        // One of them is deleted by somebody else meanwhile.
        arrive(&mut f, &["b", "c"]);
        f.draw_band((9.0, 1.7 * ROW_H), 400.0);
        f.draw_band((9.0, 0.7 * ROW_H), 400.0);
        assert_eq!(picked(&f), ["b", "c"]);
        // Another folder with files of the same names.
        f.go(Place::Folder(r"C:\Other".into()));
        arrive(&mut f, &["a", "b", "c"]);
        f.draw_band((9.0, 2.5 * ROW_H), 400.0);
        assert!(!f.has_band() && picked(&f).is_empty());
        f.begin_band((0.0, 0.0), false);
        f.run(Cmd::NewTab);
        f.draw_band((9.0, 2.5 * ROW_H), 400.0);
        assert!(!f.has_band());
    }

    #[test]
    fn a_box_around_pictures_takes_only_the_columns_it_touches() {
        let mut f = at(&["a", "b", "c", "d", "e", "f", "g"]);
        f.in_line = 3;
        f.run(Cmd::Grid);
        f.begin_band((110.0, 10.0), false);
        f.draw_band((290.0, TILE_H + 10.0), 300.0);
        assert_eq!(picked(&f), ["b", "c", "e", "f"]);
        f.draw_band((10.0, 2.0 * TILE_H + 10.0), 300.0);
        assert_eq!(picked(&f), ["a", "b", "d", "e", "g"]);
        assert!(!f.all_picked());
        f.run(Cmd::SelectAll);
        assert!(f.all_picked());
    }

    #[test]
    fn what_is_chosen_stays_when_the_folder_changes() {
        let mut f = at(&["a", "b", "c"]);
        f.pick(1, false, false);
        arrive(&mut f, &["0", "a", "b", "c"]);
        assert_eq!((picked(&f), f.tab().cursor), (vec!["b"], Some(2)));
        arrive(&mut f, &["a"]);
        assert!(picked(&f).is_empty(), "it is gone");
    }

    #[test]
    fn a_phone_is_gone_through_and_copied_from() {
        let pc = r"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\\\?\usb#1";
        let mut f = Files::start();
        f.go(Place::of(pc.into(), "Phone"));
        let arrive = |f: &mut Files, names: &[&str]| {
            let mut l = listing(names);
            l.far = names.iter().map(|n| format!(r"{pc}\SID-{{{n}}}")).collect();
            let (id, place) = (f.tab().id, f.tab().place.clone());
            f.read(id, &place, Ok(l));
        };
        arrive(&mut f, &["DCIM/"]);
        assert_eq!((f.tab().place.title().as_str(), f.tab().place.folder(), f.chosen()), ("Phone", None, vec![]));
        assert!(matches!(f.open(0), Want::Read(_, Place::Far(p)) if p.title == "DCIM" && p.above.as_ref().unwrap().title == "Phone"));
        assert!(f.chosen_far().is_empty(), "the rows are still the old ones");
        arrive(&mut f, &["a.jpg", "b.jpg"]);
        assert_eq!(f.tab().place.crumbs().iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["Home", "Phone", "DCIM"]);
        f.pick(1, false, false);
        let b = vec![PathBuf::from(format!(r"{pc}\SID-{{b.jpg}}"))];
        assert_eq!((f.run(Cmd::Copy), f.open(1)), (Want::Clip { files: b.clone(), cut: false }, Want::Open(b[0].clone())));
        assert_eq!((f.run(Cmd::Cut), f.run(Cmd::Rename), f.run(Cmd::Pack(Kind::Zip))), (Want::Nothing, Want::Nothing, Want::Nothing));
        assert_eq!(f.run(Cmd::Paste), Want::PasteInto(format!(r"{pc}\SID-{{DCIM/}}").into()));
        f.run(Cmd::Recycle);
        assert_eq!(f.answer(), Want::Do(Op::Delete(b)), "only after a question: there is no bin");
        // Two of the same name are still two.
        let (id, place) = (f.tab().id, f.tab().place.clone());
        let mut twins = listing(&["a.jpg", "a.jpg"]);
        twins.far = vec![format!(r"{pc}\SID-{{1}}"), format!(r"{pc}\SID-{{2}}")];
        f.read(id, &place, Ok(twins));
        f.pick(1, false, false);
        assert_eq!((f.chosen_far(), f.is_picked(0)), (vec![PathBuf::from(format!(r"{pc}\SID-{{2}}"))], false));
        assert!(matches!(f.run(Cmd::Up), Want::Read(_, Place::Far(p)) if p.title == "Phone"));
    }

    #[test]
    fn nothing_that_stands_for_a_whole_drive_can_be_deleted() {
        for (name, rows) in [(r"\\nas", [r"\\nas\films", r"\\nas\photos"]), ("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", [r"C:\", r"D:\"]), ("::{031E4825-7B94-4DC3-B131-E946B44C8DD5}", [r"C:\Users\Me\Documents\a.docx", r"C:\Users\Me\b.docx"])] {
            let mut f = Files::start();
            f.go(Place::of(name.into(), "There"));
            let (id, place) = (f.tab().id, f.tab().place.clone());
            let mut l = listing(&["one/", "two/"]);
            l.far = rows.map(String::from).to_vec();
            f.read(id, &place, Ok(l));
            f.run(Cmd::SelectAll);
            assert_eq!(f.chosen_far().len(), 2);
            assert_eq!((f.run(Cmd::Recycle), f.run(Cmd::Delete), f.ask.is_none(), place.target()), (Want::Nothing, Want::Nothing, true, None), "{name}");
        }
    }

    #[test]
    fn what_a_computer_shares_is_a_folder_and_above_it_is_the_computer() {
        let share = Place::of(r"\\nas\films".into(), "");
        assert_eq!(share, Place::Folder(r"\\nas\films".into()));
        assert_eq!(Place::Folder(r"\\nas\films\new".into()).crumbs().iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["Home", "Network", "nas", "films", "new"]);
        assert_eq!((share.target(), share.up().unwrap().target()), (Some(r"\\nas\films".into()), None));
        assert_eq!(Place::Folder(r"C:\".into()).title(), "C:");
    }

    #[test]
    fn folders_and_files_are_put_in_order_by_size_as_the_sizes_come() {
        let mut f = at(&["a.txt", "big/", "none/", "small/"]);
        let names = |f: &Files| (0..f.rows()).map(|r| f.entry(r).unwrap().0.to_string()).collect::<Vec<_>>();
        assert!(f.to_measure().is_empty() && f.measured().is_none(), "nobody asked");
        f.run(Cmd::Sizes);
        let folder = |n: &str| Path::new(r"C:\Work").join(n);
        assert_eq!(f.to_measure(), [folder("big"), folder("none"), folder("small")]);
        let row = names(&f).iter().position(|n| n == "small").unwrap();
        f.pick(row, false, false);
        let file = f.tab().list.entries.iter().find(|e| !e.is_dir()).unwrap().size;
        f.set_sizes(|p| (p == folder("small")).then_some(file + 1));
        assert_eq!((names(&f)[..2].to_vec(), f.measured()), (vec!["small".to_string(), "a.txt".into()], Some((2 * file + 1, file + 1, true))));
        f.set_sizes(|p| if p == folder("big") { Some(file + 9) } else { Some(0) }.filter(|_| p != folder("small")));
        assert_eq!((names(&f)[..3].to_vec(), f.measured().unwrap().2), (vec!["big".to_string(), "small".into(), "a.txt".into()], false));
        assert_eq!((picked(&f), f.tab().cursor), (vec!["small"], Some(1)), "what is chosen stays so");
        f.run(Cmd::Sizes);
        assert_eq!((names(&f)[0].as_str(), f.measured()), ("big", None));
        assert!(f.sort() == Sort::default());
        f.run(Cmd::Sizes);
        f.go(Place::Folder(r"C:\".into()));
        assert!(f.sized && f.to_measure().is_empty(), "not of rows that are still another folder's");
    }

    #[test]
    fn each_folder_is_shown_as_it_was_left() {
        let mut f = at(&["b.txt", "a.txt"]);
        let work = f.tab().place.clone();
        f.sort_by(By::Size);
        f.set_style(Style { group: Group::Kind, ..f.style() });
        assert_eq!((f.sort().by, f.heading(0), f.count(), f.rows()), (By::Size, Some("Documents"), 2, 3));
        f.go(folder(r"C:\Other"));
        assert_eq!(f.style(), Style::default(), "only that one was changed");
        f.go(work);
        assert_eq!(f.style().group, Group::Kind);
        f.style_for_all();
        f.go(folder(r"C:\Other"));
        assert_eq!((f.style().group, f.chosen_styles.len()), (Group::Kind, 3), "and each is to be kept");
    }

    #[test]
    fn what_was_found_can_be_put_in_order_and_is_the_best_first_again_for_other_words() {
        let mut f = at(&["a.txt"]);
        f.set_everywhere(true);
        f.search("al");
        let mut list = Listing::default();
        for (path, size) in [(r"D:\al.txt", 5), (r"C:\x\album.zip", 900), (r"C:\y\Talk", 30)] {
            list.push_whole(Path::new(path), size, size as i64, 0, 0);
        }
        f.set_found("al".into(), list.clone(), None);
        let names = |f: &Files| (0..f.rows()).map(|r| f.entry(r).unwrap().0.to_string()).collect::<Vec<_>>();
        assert_eq!(names(&f), ["al.txt", "album.zip", "Talk"]);
        f.pick(0, false, false);
        f.sort_by(By::Size);
        assert_eq!((names(&f)[0].as_str(), f.tab().cursor, f.chosen()), ("album.zip", Some(2), vec![PathBuf::from(r"D:\al.txt")]));
        assert_eq!(f.path_of(0).as_deref(), Some(Path::new(r"C:\x\album.zip")));
        assert_eq!(f.style().sort, Sort::default(), "the folder keeps its own order");
        f.search("alb");
        f.set_found("alb".into(), list, None);
        assert_eq!(names(&f)[0], "al.txt");
        assert!(matches!(f.search("size:>1gb"), Want::Find(_)) && f.shows_found(), "without a word");
        assert!(f.search("size:") == Want::Nothing && !f.shows_found(), "nothing yet");
    }

    #[test]
    fn all_but_one_of_each_can_be_chosen() {
        let mut f = at(&["a.txt"]);
        assert!(matches!(f.run(Cmd::Doubles), Want::Read(_, Place::Same(p)) if p == Path::new(r"C:\Work")));
        let mut l = hits(&[r"C:\Work\a", r"C:\Work\in\a 2", r"C:\Work\b", r"C:\Work\b 2", r"C:\Work\b 3"]);
        l.heads = vec![(0, "two".into()), (2, "three".into())];
        let (id, place) = (f.tab().id, f.tab().place.clone());
        f.read(id, &place, Ok(l));
        assert_eq!((f.rows(), f.count(), f.heading(0), f.entry(1).unwrap().0), (7, 5, Some("two"), "a"));
        f.run(Cmd::PickDoubles);
        assert_eq!(f.chosen(), [r"C:\Work\b 2", r"C:\Work\b 3", r"C:\Work\in\a 2"].map(PathBuf::from));
        assert!(matches!(f.run(Cmd::Recycle), Want::DoIf(Op::Recycle(all), facts) if all.len() == 3 && facts.len() == 5), "with those that stay");
        assert!(matches!(f.run(Cmd::Refresh), Want::Again(..)), "looked through once more");
        assert!(matches!(f.refresh(), Want::Read(..)), "but not after each change");
        assert_eq!((f.run(Cmd::NewFolder), f.ask.is_none(), f.tab().place.up()), (Want::Nothing, true, Some(folder(r"C:\Work"))));
    }

    #[test]
    fn what_is_found_shows_while_more_is_looked_for() {
        let of = |groups: &[&[&str]]| {
            let mut l = hits(&groups.concat());
            let mut at = 0;
            for g in groups {
                l.heads.push((at, "some".into()));
                at += g.len() as u32;
            }
            l
        };
        let mut f = at(&["a.txt"]);
        f.run(Cmd::Doubles);
        let (id, place) = (f.tab().id, f.tab().place.clone());
        let (b, c, d): (&[&str], &[&str], &[&str]) = (&[r"C:\Work\b", r"C:\Work\b 2"], &[r"C:\Work\c", r"C:\Work\c 2"], &[r"C:\Work\d", r"C:\Work\d 2"]);
        f.read_so_far(id, &place, of(&[b]));
        assert_eq!((f.count(), f.tab().reading, f.entry(1).unwrap().0), (2, true, "b"));
        f.run(Cmd::PickDoubles);
        assert_eq!(f.run(Cmd::Recycle), Want::Say("Still comparing. Press Stop to go on with what is found.".into()));
        f.read_so_far(id, &place, of(&[b, c]));
        assert_eq!((f.count(), f.chosen()), (4, vec![PathBuf::from(r"C:\Work\b 2")]), "what is chosen stays so");
        // In the end the one that wins the most comes first, but not under the hand of who is choosing.
        f.read(id, &place, Ok(of(&[d, c, b])));
        assert_eq!((f.entry(1).unwrap().0, f.entry(4).unwrap().0, f.entry(7).unwrap().0, f.tab().reading), ("b", "c", "d", false));
        assert_eq!(f.chosen(), [PathBuf::from(r"C:\Work\b 2")]);
        assert!(matches!(f.run(Cmd::Recycle), Want::DoIf(..)), "now it may go");
        f.read_so_far(id, &place, of(&[b]));
        assert_eq!(f.count(), 6, "one that comes too late says nothing new");
        f.run(Cmd::Refresh);
        f.pick_nothing();
        f.read_so_far(id, &place, of(&[b]));
        f.read(id, &place, Ok(of(&[d, c, b])));
        assert_eq!(f.entry(1).unwrap().0, "d", "nobody has touched it");
        // Looked through once more, the files come in another order: a longer
        // selection still begins at the file it was begun at.
        f.pick(4, false, false);
        assert_eq!(f.chosen(), [PathBuf::from(r"C:\Work\c")]);
        f.run(Cmd::Refresh);
        f.read_so_far(id, &place, of(&[c, b]));
        f.pick(2, false, true);
        assert_eq!(f.chosen(), [r"C:\Work\c", r"C:\Work\c 2"].map(PathBuf::from));
        f.pick(4, false, false);
        f.pick(5, true, false);
        f.read(id, &place, Ok(of(&[d, c, b])));
        f.pick(4, false, true);
        assert_eq!(f.chosen(), [r"C:\Work\b", r"C:\Work\b 2"].map(PathBuf::from), "from the last one that was clicked");
    }

    #[test]
    fn what_is_chosen_among_all_files_stays_while_duplicates_are_looked_for() {
        let mut f = at(&["a.txt"]);
        f.run(Cmd::Doubles);
        let (id, place) = (f.tab().id, f.tab().place.clone());
        f.set_everywhere(true);
        f.search("x");
        f.set_found("x".into(), hits(&[r"D:\x1", r"D:\x2"]), None);
        f.pick(0, false, false);
        let mut l = hits(&[r"C:\Work\b", r"C:\Work\b 2"]);
        l.heads = vec![(0, "two".into())];
        f.read_so_far(id, &place, l);
        assert_eq!(f.chosen(), [PathBuf::from(r"D:\x1")]);
    }

    #[test]
    fn nothing_goes_from_a_map_while_it_is_still_measured() {
        let mut f = at(&["a.txt"]);
        f.run(Cmd::Map);
        let map = |size: u64| {
            let mut l = Listing::scattered(true);
            for (path, above) in [(r"C:\Work", u32::MAX), (r"C:\Work\in", 0)] {
                l.push_whole(Path::new(path), size, 0, 0, DIR);
                l.above.push(above);
            }
            l
        };
        let (id, place) = (f.tab().id, f.tab().place.clone());
        f.read_so_far(id, &place, map(5));
        f.pick(0, false, false);
        let no = Want::Say("Still measuring. Press Stop to go on with what is found.".into());
        assert_eq!(f.run(Cmd::Recycle), no, "more may be in it than it says");
        assert_eq!(f.run(Cmd::More), no, "nor from Windows' menu");
        assert_eq!((f.run(Cmd::Delete), f.answer()), (Want::Nothing, no), "for good neither, after the question");
        f.read(id, &place, Ok(map(900)));
        assert_eq!(f.chosen(), [PathBuf::from(r"C:\Work\in")], "what is chosen stays so");
        assert!(!matches!(f.run(Cmd::Recycle), Want::Say(_)));
    }

    #[test]
    fn a_map_leads_on_and_a_file_goes_only_once_with_its_folder() {
        let mut f = at(&["a.txt"]);
        f.run(Cmd::Map);
        let mut l = Listing::default();
        for (path, dir, above) in [(r"C:\Work", true, u32::MAX), (r"C:\Work\in", true, 0), (r"C:\Work\in\deep.bin", false, 1), (r"C:\Work\b.bin", false, 0)] {
            l.push_whole(Path::new(path), 5, 0, 0, if dir { DIR } else { 0 });
            l.above.push(above);
        }
        let (id, place) = (f.tab().id, f.tab().place.clone());
        f.read(id, &place, Ok(l));
        assert_eq!((f.rows(), f.key(0).as_deref()), (3, Some(r"C:\Work\in")), "not the folder itself");
        f.run(Cmd::SelectAll);
        assert!(f.chosen().is_empty());
        f.pick(1, false, false);
        f.pick(0, true, false);
        assert_eq!(f.run(Cmd::Recycle), Want::Do(Op::Recycle(vec![r"C:\Work\in".into()])));
        f.pick(0, false, false);
        f.pick(1, true, false);
        assert_eq!(f.chosen(), [PathBuf::from(r"C:\Work\in\deep.bin")], "its folder isn't chosen any more");
        assert!(matches!(f.open(0), Want::Read(_, Place::Map(p)) if p == Path::new(r"C:\Work\in")));
    }

    #[test]
    fn a_zip_can_be_changed_from_inside_and_used_up() {
        let mut f = at(&["b.zip"]);
        f.pick(0, false, false);
        assert_eq!((f.run(Cmd::UnpackFree), f.ask.as_ref().map(|a| a.what.clone())), (Want::Nothing, Some(Asked::Free(r"C:\Work\b.zip".into()))));
        assert_eq!(f.answer(), Want::Unpack { archive: r"C:\Work\b.zip".into(), dir: r"C:\Work".into(), only: None, password: None, frees: true });
        f.go(Place::Inside { archive: r"C:\Work\b.zip".into(), folder: "in".into() });
        arrive(&mut f, &["x.txt", "deep/"]);
        assert_eq!(f.run(Cmd::Paste), Want::PasteInside { archive: r"C:\Work\b.zip".into(), folder: "in".into() });
        assert_eq!(f.run(Cmd::Recycle), Want::Nothing, "nothing is chosen");
        f.run(Cmd::SelectAll);
        assert_eq!(f.run(Cmd::Delete), Want::Edit(Edit { archive: r"C:\Work\b.zip".into(), folder: "in".into(), add: Vec::new(), remove: ["in/x.txt", "in/deep"].map(String::from).into() }));
        f.go(Place::Inside { archive: r"C:\Work\b.7z".into(), folder: String::new() });
        arrive(&mut f, &["x.txt"]);
        f.run(Cmd::SelectAll);
        assert_eq!((f.run(Cmd::Paste), f.run(Cmd::Recycle)), (Want::Nothing, Want::Nothing), "only a ZIP");
    }

    #[test]
    fn a_server_is_gone_through_and_asked_before_anything_is_deleted() {
        let mut f = at(&["a"]);
        let spot = |p: &str| Spot::read(p).unwrap().0;
        f.go(Place::of("ftp://me@example.com/docs".into(), ""));
        assert_eq!(f.tab().place, Place::Server(Arc::new(spot("ftp://me@example.com/docs"))));
        arrive(&mut f, &["in/", "a.txt"]);
        assert!(matches!(f.open(0), Want::Read(_, Place::Server(s)) if s.address() == "ftp://me@example.com/docs/in"));
        f.run(Cmd::Up);
        arrive(&mut f, &["in/", "a.txt"]);
        assert!(matches!(f.open(1), Want::Server(Task::Fetch { open: true, names, .. }) if names == [("a.txt".to_string(), false)]));
        f.pick_nothing();
        assert_eq!((f.run(Cmd::Copy), f.run(Cmd::Delete), f.ask.is_none()), (Want::Nothing, Want::Nothing, true), "nothing is chosen");
        f.run(Cmd::SelectAll);
        let both = vec![("in".to_string(), true), ("a.txt".to_string(), false)];
        let docs = spot("ftp://me@example.com/docs");
        assert_eq!(f.run(Cmd::Copy), Want::ServerClip(docs.clone(), both.clone()));
        assert_eq!((f.run(Cmd::Cut), f.run(Cmd::Pack(Kind::Zip)), f.run(Cmd::Paste)), (Want::Nothing, Want::Nothing, Want::PasteToServer(docs.clone())));
        assert_eq!((f.run(Cmd::Recycle), f.answer()), (Want::Nothing, Want::Server(Task::Delete { at: docs.clone(), names: both })));
        f.run(Cmd::NewFolder);
        assert_eq!(f.answer(), Want::Server(Task::Folder { at: docs.clone(), name: "New folder".into() }));
        assert!(f.chosen().is_empty(), "nothing of it is taken for a path");
        f.ask_who(&docs, true);
        let a = f.ask.as_mut().unwrap();
        assert!(a.in_secret && a.trouble.is_some() && a.field.text == "me");
        a.secret.text = "geheim".into();
        assert_eq!(f.answer(), Want::SignIn(docs, "geheim".into()));
        f.go(Place::Server(Arc::new(spot("ftp://example.com"))));
        assert_eq!(f.tab().place.up(), Some(Place::Home));
        // Added by its address, with or without what kind it is.
        f.run(Cmd::Connect);
        f.ask.as_mut().unwrap().field.text = "example.com:2121/pub".into();
        assert_eq!(f.answer(), Want::AddServer(spot("ftp://example.com:2121/pub"), None));
        f.run(Cmd::Connect);
        f.ask.as_mut().unwrap().field.text = "http://example.com".into();
        assert!(f.answer() == Want::Nothing && f.ask.as_ref().unwrap().trouble.is_some());
    }

    #[test]
    fn a_tab_is_moved_and_taken_out() {
        let mut f = at(&["a"]);
        f.open_tabs(vec![folder(r"C:\one"), Place::Home, folder(r"C:\three")], 0);
        f.move_tab(2);
        assert_eq!((f.at, f.tabs[0].place.clone(), f.tab().place.clone()), (2, Place::Home, folder(r"C:\one")));
        assert_eq!((f.take_out(2), f.at, f.tabs.len()), (Some(r"C:\one".into()), 1, 2));
        assert_eq!((f.take_out(0), f.at, f.tab().place.clone()), (Some(PathBuf::new()), 0, folder(r"C:\three")));
        assert_eq!((f.take_out(0), f.tabs.len()), (Some(r"C:\three".into()), 1), "the last one stays here too");
        f.go(Place::Map(r"C:\".into()));
        assert_eq!(f.take_out(0), None);
    }

    #[test]
    fn colours_are_seen_searched_and_given() {
        let mut f = at(&["a.txt", "b.txt"]);
        f.pick(1, false, false);
        assert_eq!(f.run(Cmd::Tag(Some(Tag::Red))), Want::Tag(vec![r"C:\Work\b.txt".into()], Some(Tag::Red)));
        let tags: Tags = serde_json::from_str(r#"[{"path":"c:\\work\\B.txt","tag":"Red"}]"#).unwrap();
        f.set_tags(tags);
        assert_eq!((f.tag_of(0), f.tag_of(1), f.tagged_here().len()), (None, Some(Tag::Red), 1));
        f.search("tag:red");
        assert_eq!((f.rows(), f.entry(0).unwrap().0), (1, "b.txt"));
        f.set_tags(Tags::default());
        assert_eq!(f.rows(), 0);
    }

    #[test]
    fn files_are_moved_copied_and_deleted_only_through_windows() {
        let mut f = at(&["a", "b"]);
        assert_eq!((f.run(Cmd::Recycle), f.run(Cmd::Cut)), (Want::Nothing, Want::Nothing), "nothing is chosen");
        f.run(Cmd::SelectAll);
        let both = vec![PathBuf::from(r"C:\Work\a"), PathBuf::from(r"C:\Work\b")];
        assert_eq!(f.run(Cmd::Recycle), Want::Do(Op::Recycle(both.clone())));
        // For good only after a question.
        assert_eq!((f.run(Cmd::Delete), f.ask.as_ref().map(|a| a.what.clone())), (Want::Nothing, Some(Asked::Delete(both.clone()))));
        assert_eq!((f.answer(), f.ask.is_none()), (Want::Do(Op::Delete(both.clone())), true));
        assert_eq!(f.run(Cmd::Cut), Want::Clip { files: both.clone(), cut: true });
        assert_eq!(f.run(Cmd::Copy), Want::Clip { files: both, cut: false });
        assert_eq!(f.run(Cmd::Paste), Want::PasteInto(r"C:\Work".into()));
    }

    #[test]
    fn renaming_asks_for_a_name_that_windows_allows() {
        let mut f = at(&["a.txt", "b.txt"]);
        f.pick(0, false, false);
        assert_eq!(f.run(Cmd::Rename), Want::Nothing);
        assert_eq!(f.ask.as_ref().unwrap().field.text, "a.txt");
        f.ask.as_mut().unwrap().field.text = "a/b".into();
        assert_eq!(f.answer(), Want::Nothing);
        assert!(f.ask.as_ref().unwrap().trouble.is_some(), "it says why");
        f.ask.as_mut().unwrap().field.text = "new.txt".into();
        assert_eq!(f.answer(), Want::Do(Op::Rename(vec![(r"C:\Work\a.txt".into(), "new.txt".into())])));
        assert_eq!(f.ask, None);
        f.run(Cmd::NewFolder);
        assert_eq!(f.ask.as_ref().unwrap().field.text, "New folder");
        assert_eq!(f.answer(), Want::Do(Op::NewFolder { dir: r"C:\Work".into(), name: "New folder".into() }));
        f.run(Cmd::SelectAll);
        f.run(Cmd::Rename);
        f.ask.as_mut().unwrap().field.text = "Trip".into();
        assert_eq!(f.answer(), Want::Nothing, "two of one name");
        f.ask.as_mut().unwrap().field.text = "Trip #".into();
        assert_eq!(f.answer(), Want::Do(Op::Rename(vec![(r"C:\Work\a.txt".into(), "Trip 1.txt".into()), (r"C:\Work\b.txt".into(), "Trip 2.txt".into())])));
    }

    #[test]
    fn packing_names_the_archive_after_what_is_in_it() {
        let mut f = at(&["Trip/", "a.tar.gz", "note.txt"]);
        let pack = |f: &mut Files| match f.run(Cmd::Pack(Kind::Zip)) {
            Want::Pack { plan, files, .. } => (plan.stem, files.len()),
            other => panic!("{other:?}"),
        };
        f.pick(0, false, false);
        assert_eq!(pack(&mut f), ("Trip".into(), 1));
        f.pick(2, false, false);
        assert_eq!(pack(&mut f), ("note".into(), 1));
        f.run(Cmd::SelectAll);
        assert_eq!(pack(&mut f), ("Work".into(), 3), "several: after their folder");
        f.run(Cmd::PackWith);
        assert_eq!(f.ask.as_ref().unwrap().field.text, "Work");
        let ask = f.ask.as_mut().unwrap();
        ask.in_secret = true;
        ask.typed().insert("x");
        ask.plan.as_mut().unwrap().split = Some(100);
        let Want::Pack { plan, .. } = f.answer() else { panic!() };
        assert_eq!((plan.stem.as_str(), plan.password.as_deref(), plan.split, plan.kind), ("Work", Some("x"), Some(100), Kind::Zip));
        // Other programs couldn't open such a ZIP; a 7z they can.
        f.run(Cmd::PackWith);
        f.ask.as_mut().unwrap().secret.text = "ছবি".into();
        assert_eq!(f.answer(), Want::Nothing);
        assert!(f.ask.as_ref().unwrap().trouble.as_ref().unwrap().contains("7z"));
        f.ask.as_mut().unwrap().plan.as_mut().unwrap().kind = Kind::SevenZ;
        let Want::Pack { plan, .. } = f.answer() else { panic!() };
        assert_eq!(plan.password.as_deref(), Some("ছবি"));
        // A tar has neither passwords nor parts.
        f.run(Cmd::PackWith);
        let ask = f.ask.as_mut().unwrap();
        ask.secret.text = "x".into();
        ask.plan = Some(Plan { split: Some(100), ..Plan::new("", Kind::TarGz) });
        let Want::Pack { plan, .. } = f.answer() else { panic!() };
        assert_eq!((plan.password, plan.split), (None, None));
    }

    #[test]
    fn unpacking_asks_for_a_password_when_there_is_one() {
        let mut f = at(&["a.rar"]);
        f.pick(0, false, false);
        let Want::Unpack { archive, dir, only, password: None, frees: false } = f.run(Cmd::Unpack) else { panic!() };
        assert_eq!((archive.clone(), dir.clone(), only.clone()), (r"C:\Work\a.rar".into(), r"C:\Work".into(), None));
        f.ask_password(archive.clone(), dir.clone(), only, false, false);
        f.ask.as_mut().unwrap().field.text = "secret".into();
        assert_eq!(f.answer(), Want::Unpack { archive, dir, only: None, password: Some("secret".into()), frees: false });
    }

    #[test]
    fn more_of_the_same_answer_doesnt_move_the_list() {
        let mut f = at(&["a"]);
        f.set_everywhere(true);
        f.search("trip");
        let found = |n: usize| hits(&(0..n).map(|i| format!(r"C:\trip {i}")).collect::<Vec<_>>());
        f.set_found("trip".into(), found(50), Some(1_200_000));
        f.pick(40, false, false);
        f.tab_mut().scroll = 300.0;
        f.set_found("trip".into(), found(60), None);
        assert_eq!((f.rows(), f.tab().scroll, f.tab().picked.len(), f.reading), (60, 300.0, 1, None));
        // One row more before it: the same file stays the chosen one.
        let more = hits(&std::iter::once(r"C:\a trip".to_string()).chain((0..41).map(|i| format!(r"C:\trip {i}"))).collect::<Vec<_>>());
        f.set_found("trip".into(), more, None);
        assert_eq!((f.tab().cursor, f.chosen()), (Some(41), vec![PathBuf::from(r"C:\trip 40")]));
        f.set_found("trip".into(), found(5), None);
        assert_eq!((f.tab().cursor, f.tab().picked.len()), (None, 0), "it is no longer there");
        f.search("trips");
        f.set_found("trips".into(), found(3), None);
        assert_eq!((f.tab().scroll, f.tab().picked.len()), (0.0, 0));
    }

    #[test]
    fn typing_filters_here_or_finds_everywhere() {
        let mut f = at(&["alpha", "beta"]);
        assert_eq!((f.search("al"), f.rows()), (Want::Nothing, 1));
        assert_eq!(f.set_everywhere(true), Want::Find("al".into()));
        f.set_found("a".into(), hits(&[r"D:\old"]), None);
        assert_eq!(f.rows(), 0, "the answer to an older question");
        f.set_found("al".into(), hits(&[r"D:\x\album.zip", r"D:\y\al.txt"]), None);
        assert_eq!(f.rows(), 2);
        f.pick(1, false, false);
        assert_eq!(f.run(Cmd::Copy), Want::Clip { files: vec![r"D:\y\al.txt".into()], cut: false });
        assert_eq!(f.open(1), Want::Open(r"D:\y\al.txt".into()));
        assert_eq!(f.set_everywhere(false), Want::Nothing);
        assert_eq!(f.rows(), 1);
    }

    #[test]
    fn the_latest_change_is_taken_back_first() {
        let mut f = at(&["a"]);
        assert_eq!(f.run(Cmd::Undo), Want::Nothing);
        let undo = |n: &str| Undo::Remove(vec![n.into()]);
        f.done(Done { whole: true, undo: Some(undo("1")), trouble: None }, Turn::New);
        f.done(Done { whole: true, undo: None, trouble: None }, Turn::New);
        f.done(Done { whole: false, undo: Some(undo("2")), trouble: None }, Turn::New);
        assert_eq!((f.run(Cmd::Undo), f.run(Cmd::Undo), f.run(Cmd::Undo)), (Want::Do(Op::Back(undo("2"))), Want::Do(Op::Back(undo("1"))), Want::Nothing));
        // What was taken back is done again, the last first.
        assert!(!f.can_redo() && !f.can_undo());
        let back = |n: &str| Done { whole: true, undo: Some(undo(n)), trouble: None };
        f.done(back("2 again"), Turn::Back);
        f.done(back("1 again"), Turn::Back);
        assert_eq!(f.run(Cmd::Redo), Want::Do(Op::Again(undo("1 again"))));
        f.done(back("1 once more"), Turn::Again);
        assert_eq!(f.run(Cmd::Undo), Want::Do(Op::Back(undo("1 once more"))));
        // After something new there is nothing to do again.
        f.begins();
        f.done(back("3"), Turn::New);
        assert_eq!((f.can_redo(), f.run(Cmd::Redo)), (false, Want::Nothing));
        // Also when it was begun while something was still being taken back.
        assert_ne!(f.run(Cmd::Undo), Want::Nothing);
        f.begins();
        f.done(back("3 again"), Turn::Back);
        assert!(!f.can_redo());
        // One after the other.
        f.done(back("4"), Turn::New);
        f.changing = true;
        assert_eq!(f.run(Cmd::Undo), Want::Nothing);
        f.changing = false;
        assert_eq!(f.run(Cmd::Undo), Want::Do(Op::Back(undo("4"))));
    }

    #[test]
    fn in_the_grid_a_line_holds_several_files() {
        let names: Vec<String> = (0..50).map(|i| format!("f{i:02}")).collect();
        let mut f = at(&names.iter().map(String::as_str).collect::<Vec<_>>());
        f.run(Cmd::Grid);
        (f.in_line, f.room) = (5, 2.0 * TILE_H);
        f.wheel(-1e6);
        assert_eq!(f.tab().scroll, 8.0 * TILE_H, "ten lines, two of them seen");
        f.step(0, false);
        f.step(5, false);
        assert_eq!(picked(&f), ["f05"]);
        assert_eq!(f.tab().scroll, TILE_H.min(f.tab().scroll), "scrolled into sight");
    }

    #[test]
    fn only_one_file_at_a_time_is_looked_at() {
        let mut f = at(&["a", "b"]);
        assert_eq!(f.peek(), None);
        f.pick(0, false, false);
        assert_eq!(f.peek(), Some(r"C:\Work\a".into()));
        f.run(Cmd::SelectAll);
        assert_eq!(f.peek(), None);
    }

    #[test]
    fn the_newest_downloads_come_first_under_the_day_they_came() {
        let noon = |ago: i64| ((crate::taskmgr::counter::today() - ago) * 86_400_000 + 43_200_000 - crate::taskmgr::counter::offset_ms()) * 10_000 + 116_444_736_000_000_000;
        let mut f = Files::new(r"C:\Users\Me\Downloads".into());
        f.downloads = Some(r"c:\users\me\downloads".into());
        let mut l = Listing::default();
        l.push("last month.txt", 1, noon(25), 0);
        l.push("project", 0, noon(1), DIR);
        l.push("now.pdf", 1, noon(0), 0);
        l.push("also now", 0, noon(0) - 1, DIR);
        l.push("ancient.zip", 1, noon(400), 0);
        let (id, place) = (f.tab().id, f.tab().place.clone());
        f.read(id, &place, Ok(l.clone()));
        let rows = |f: &Files| (0..f.rows()).map(|r| f.heading(r).map_or_else(|| f.drawn(r).unwrap().0.to_string(), |h| format!("- {h}"))).collect::<Vec<_>>();
        assert_eq!(rows(&f), ["- Today", "now.pdf", "also now", "- Yesterday", "project", "- Last 30 days", "last month.txt", "- Older", "ancient.zip"]);
        assert_eq!(f.count(), 5);
        // The keyboard goes over the headings, and they can't be chosen.
        f.step(1, false);
        assert_eq!(picked(&f), ["now.pdf"]);
        f.step(1, false);
        f.step(1, false);
        assert_eq!(picked(&f), ["project"]);
        f.step(-1, false);
        assert_eq!(picked(&f), ["also now"]);
        f.step(-99, false);
        assert_eq!(picked(&f), ["now.pdf"], "the first there is");
        f.pick(0, false, false);
        assert_eq!(picked(&f), ["now.pdf"]);
        assert_eq!(f.open(0), Want::Nothing);
        f.run(Cmd::SelectAll);
        assert_eq!(picked(&f).len(), 5);
        f.pick(1, false, false);
        f.step(3, true);
        assert_eq!(picked(&f), ["also now", "now.pdf", "project"], "with those between");
        // Pictures stand beside each other, without headings.
        f.run(Cmd::Grid);
        assert_eq!(rows(&f), ["now.pdf", "also now", "project", "last month.txt", "ancient.zip"]);
        f.run(Cmd::Grid);
        // Another order there, and the usual one elsewhere.
        f.sort_by(By::Name);
        assert_eq!(rows(&f)[0], "also now");
        f.sort_by(By::Recent);
        f.go(folder(r"C:\Work"));
        f.read(id, &folder(r"C:\Work"), Ok(l));
        assert_eq!(rows(&f), ["also now", "project", "ancient.zip", "last month.txt", "now.pdf"]);
    }

    #[test]
    fn tabs_open_beside_each_other_and_the_last_one_stays() {
        let mut f = at(&["Old/"]);
        assert_eq!(f.run(Cmd::NewTab), Want::Read(2, folder(r"C:\Work")));
        assert_eq!((f.tabs.len(), f.at), (2, 1));
        f.run(Cmd::CloseTab);
        assert_eq!((f.tabs.len(), f.at, f.tab().id), (1, 0, 1));
        f.run(Cmd::CloseTab);
        assert_eq!(f.tabs.len(), 1);
    }

    #[test]
    fn a_folder_from_another_program_gets_a_tab_or_the_one_it_has() {
        let mut f = at(&["Old/"]);
        assert_eq!(f.come_to(r"C:\Other".into()), Want::Read(2, folder(r"C:\Other")));
        assert_eq!((f.tabs.len(), f.at), (2, 1));
        assert_eq!(f.come_to(r"C:\Work".into()), Want::Read(1, folder(r"C:\Work")));
        assert_eq!((f.tabs.len(), f.at), (2, 0));
    }

    #[test]
    fn home_is_above_every_drive_and_searches_everywhere() {
        let mut f = Files::start();
        assert_eq!((f.tab().place.clone(), f.is_home(), f.tab().place.folder()), (Place::Home, true, None));
        assert_eq!(f.search("trip"), Want::Find("trip".into()));
        assert!(!f.is_home(), "what was found is shown");
        f.search("");
        assert!(f.is_home());
        f.go(folder(r"C:\"));
        assert_eq!(f.run(Cmd::Up), Want::Read(1, Place::Home));
        assert_eq!(f.run(Cmd::Back), Want::Read(1, folder(r"C:\")));
        let mut f = Files::start();
        (f.home_h, f.room) = (500.0, 300.0);
        f.wheel(-90.0);
        f.wheel(-900.0);
        assert_eq!(f.tab().scroll, 200.0);
        // Nothing can be done with files where there are none.
        assert_eq!((f.run(Cmd::NewFolder), f.run(Cmd::Paste), f.ask.is_none()), (Want::Nothing, Want::Nothing, true));
    }

    #[test]
    fn the_way_to_a_place_is_shown_part_by_part() {
        let p = Place::Inside { archive: r"C:\Work\b.zip".into(), folder: "in/deep".into() };
        let names: Vec<String> = p.crumbs().into_iter().map(|c| c.0).collect();
        assert_eq!(names, ["Home", "C:", "Work", "b.zip", "in", "deep"]);
    }

    #[test]
    fn an_archives_folders_are_seen_even_when_it_doesnt_list_them() {
        let item = |name: &str, is_dir| archive::Item { name: name.into(), is_dir, size: 5, modified: None };
        let items = [item("a/b/c.txt", false), item("a/", true), item("top.txt", false), item("a/x.txt", false)];
        let names = |folder: &str| {
            let l = inside(&items, folder);
            l.shown(Sort::default(), &[], false, |_, _, _| true).iter().map(|i| l.name(&l.entries[*i as usize]).to_string()).collect::<Vec<_>>()
        };
        assert_eq!(names(""), ["a", "top.txt"]);
        assert_eq!(names("a"), ["b", "x.txt"]);
        assert_eq!(names("a/b"), ["c.txt"]);
    }
}
