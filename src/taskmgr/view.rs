// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What the window shows and how it answers to clicks and keys. It touches
//! nothing itself: what has to be done comes out as a `Want`.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use super::calc::{self, AppRow, ProcId};
use super::ending::{Ending, Target};
use super::heat::Heat;
use super::history::History;
use crate::setup::Stage;
use crate::signed::Signed;
use crate::update::Status;
use super::leaks::Leaks;
use super::list::{self, Column, Line, Pick, Sort};
use super::pages::Inside;
use super::rules::{Rule, Rules};
use super::services;
use super::details::{Details, Priority};
use super::about_draw::Link;
use super::pages::{Act, Pages, Signers};
use super::about::About;
use super::parts::{self, Part};
use super::past::{By, PastView};
use super::sampler::{Reading, Totals};
use super::startup::Place;
use super::wire::Flow;
use super::sys::Machine;
use crate::defaults::{Defaults, What};
use crate::files::archive::Plan;
use crate::files::compare::{self, Mark, Pair};
use crate::files::convert::Into;
use crate::files::query;
use crate::files::server::Task;
use crate::files::view::Asked;
use crate::files::styles::{Chosen, Style};
use crate::files::far::Leads;
use crate::files::draw::{FileHit, Job, Shortcut};
use crate::files::ops::Op;
use crate::files::peek::Peek;
use crate::render::play::Playing;
use crate::files::draw::{CUT_OFF_GAP, CUT_OFF_H, PeekHit, Sending, Shared};
use crate::files::unfinished::Note;
use crate::files::sizes::Size;
use crate::files::recent::Recent;
use crate::files::searches;
use crate::files::slides::{Slides, Step as Slide};
use crate::files::pick_draw::{self, PickHit};
use crate::files::syncing::Act as SyncAct;
use crate::files::view::Files;
use crate::lang::Lang;
use crate::layout::RectF;
use crate::ui::controls::{Bar, Pointer};
use crate::files::room::Room;
use crate::ui::field::{Field, Go};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Processes,
    Performance,
    History,
    Connections,
    /// Who holds a file.
    InUse,
    /// What one process holds; reached from the list.
    Details,
    Startup,
    Services,
    Disks,
    /// What starts at a time.
    Tasks,
    /// The explorer.
    Files,
    Settings,
    /// Reached from Settings.
    About,
}

/// How far back the graphs go.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Range {
    /// The last minute.
    #[default]
    Live,
    /// 24 hours.
    Day,
    /// 30 days.
    Month,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Metric {
    #[default]
    Cpu,
    Memory,
    Heat,
    Disk,
    Network,
    Gpu,
    Npu,
}

/// What a window is for: each has its own, and its own way in from the taskbar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Role {
    #[default]
    Tasks,
    Files,
}

/// Something that can be clicked.
#[derive(Clone, PartialEq, Debug)]
pub enum Hit {
    Page(Page),
    Sort(Column),
    Row(Pick),
    /// Opens or closes a program's list of processes.
    Fold(String),
    Search,
    ClearSearch,
    /// Ends the chosen one, or asks it to close.
    End,
    Force,
    Cancel,
    Elevate,
    /// A processor, disk, network or card on the Performance page.
    Part(Part),
    Range(Range),
    /// The processors one by one, or together.
    EachCore(bool),
    /// A bar of the graph: who was busy then.
    Moment(usize),
    /// One of the sensors in the thermals.
    Sensor(String),
    PastSort(By),
    PastRow(String),
    /// All that is held, or only what is the user's own.
    Every(bool),
    /// Processes as a tree, or by program.
    Tree(bool),
    FoldNode(ProcId),
    /// A processor the open process may run on.
    Core(u32),
    AllCores,
    /// A bar of the History page: what was used on that day.
    PastDay(usize),
    /// Counting goes on while the window is closed, or not.
    Background(bool),
    /// Begin with the tabs from last time.
    Remember(bool),
    /// Menus, tabs and lists glide into their place, or are there at once.
    Smooth(bool),
    /// Shows the languages, or no longer.
    Langs,
    /// What is sent to somebody far away: its code, out of sight, and no more.
    CopyCode,
    /// What goes to this PC, or to all of them, rests or goes on.
    PauseSending(Option<usize>, bool),
    /// This PC gets nothing more.
    TurnAway(usize),
    HideSending,
    StopSending,
    /// What was cut off, by its number: it goes on, or nobody wants it any more.
    GoOn(u64),
    GiveUp(u64),
    /// The same for another device nearby, and to what came from it.
    HideShare,
    StopShare,
    ShowCame,
    Lang(Lang),
    /// PixelR stands in for one of Windows' programs, or no longer.
    Default(What, bool),
    Menu(MenuItem),
    CloseMenu,
    TableSort(usize),
    TableRow(String),
    /// The room of a list where there is no row.
    Blank,
    Link(Link),
    LookForUpdate,
    InstallUpdate,
    /// Whether it looks for newer versions by itself.
    Updates(bool),
    Act(Act),
    /// The same for several rows.
    Acts(Vec<Act>),
    /// Which columns the list of processes has.
    Columns,
    /// Pulled onto a window, it finds that window's process.
    Aim,
    /// What is listed about the open process.
    Inside(Inside),
    Install,
    /// It is used from the folder it lies in.
    Stay,
    /// Take PixelR off this PC; whether what it has kept goes too.
    Leave,
    LeaveAll(bool),
    /// The window has done what it was there for.
    Enough,
    /// Everything is chosen: on with it.
    Welcomed,
    PinBar,
    /// What it has now is to stay for this app.
    Rule(bool),
    /// Back from the details to the list.
    Back,
    Priority(Priority),
    Efficient(bool),
    File(FileHit),
    /// The same in the pane that isn't in use.
    Other(FileHit),
    /// Where a file is chosen for another program.
    Pick(PickHit),
    /// A folder or drive in the sidebar.
    Shortcut(PathBuf),
    /// Home, in the sidebar.
    Home,
    /// Starts a program by its name.
    RunTask,
    StartExplorer,
    /// The other window: the explorer's, or the task manager's.
    OtherWindow,
    Scroll(Bar),
    /// In the preview beside the files.
    Peek(PeekHit),
    Ready(bool),
    /// Another of the pictures that fill the screen.
    Slide(Slide),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Left,
    Right,
    Delete,
    /// Shift+Delete
    ForceDelete,
    Enter,
    Escape,
}

/// What a right-click offers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuItem {
    End,
    Force,
    /// With everything it started.
    Tree,
    Details,
    Show,
    CopyPath,
    /// Asks a search engine what this is.
    Online,
    /// Explorer only: the desktop and the taskbar come new.
    Restart,
    /// It stands still, or goes on again.
    Pause(bool),
    /// A column of the list, there or not.
    Column(Column),
    /// About a tab of the explorer.
    TabOut(usize),
    TabClose(usize),
    TabOthers(usize),
    TabReopen,
    /// About a place in the sidebar.
    PlaceTab,
    PlacePin(bool),
    PlaceMore,
    PlaceProperties,
    PlaceOut,
    /// What the chosen rows of a list offer, by its place in the menu.
    Act(usize),
    /// About the box that is typed into.
    Text(Text),
}

/// What can be done with the text in a box.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Text {
    Cut,
    Copy,
    Paste,
    All,
}

/// What the mouse does in a box.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Point {
    /// The caret goes there.
    Here,
    /// With Shift, or pulled: all up to there is chosen.
    UpTo,
    Word,
    /// A right click: what is chosen stays so where it was on that.
    Menu,
}

/// How something is ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum How {
    /// An app with a window is asked to close; the rest is ended.
    Gently,
    AtOnce,
    /// At once, with everything it started.
    WithTree,
}

/// What the window has to do now.
#[derive(Clone, PartialEq, Debug)]
pub enum Want {
    Nothing,
    /// Something with the text in a box: the clipboard is the window's.
    Text(Text),
    /// Ask their windows to close, then say how many with `asked`.
    Close(Vec<ProcId>),
    /// End them, then say how many with `forced`.
    Force(Vec<ProcId>),
    /// Ask the first to close and end the others, then say how many with `asked`.
    CloseAndForce(Vec<ProcId>, Vec<ProcId>),
    Pause(Vec<ProcId>, bool),
    /// The columns were changed: they are kept.
    Columns,
    Install,
    Stay,
    /// Draw this page of a PDF.
    PeekPage(PathBuf, usize),
    /// Open this address in the browser.
    Browse(&'static str),
    LookForUpdate,
    InstallUpdate,
    Updates(bool),
    /// Take PixelR off this PC, and what it has kept too.
    Leave(bool),
    Enough,
    PinBar,
    /// Plays what the preview shows, or has it stand still.
    Play,
    StopShare,
    PauseSending(Option<usize>, bool),
    TurnAway(usize),
    PauseJob,
    StopSending,
    GoOn(u64),
    GiveUp(u64),
    /// The task manager is to wait out of sight, or no longer.
    Ready(bool),
    /// Have somebody listen to what goes over the network.
    Listen,
    /// To this part of it.
    Seek(f32),
    Mute,
    /// This program always gets this, or no longer.
    Rule(String, Option<Rule>),
    ServiceAgain(String),
    ServiceStart(String, services::Start),
    Many(Vec<Want>),
    /// Start again as administrator.
    Elevate,
    /// Windows' box to start a program by its name.
    RunTask,
    RestartExplorer,
    /// Show this file in its folder.
    Show(String),
    /// Look for this program in the browser.
    Online(String),
    /// Open this folder in the explorer.
    Folder(PathBuf),
    OtherWindow,
    Copy(String),
    /// Go on counting while the window is closed, or stop that.
    Background(bool),
    /// Begin with the tabs from last time.
    Remember(bool),
    Smooth(bool),
    Lang(Lang),
    /// The network of one of the last 30 days, app by app.
    NetOfDay(usize),
    Default(What, bool),
    /// Read what the page shows, for the first time or again.
    Read(Page),
    Startup { place: Place, name: String, on: bool },
    Service { name: String, run: bool },
    Priority(ProcId, Priority),
    Efficient(ProcId, bool),
    /// Only on these processors.
    Cores(ProcId, usize),
    Cut(SocketAddr, SocketAddr),
    StartTask(String),
    TaskOn(String, bool),
    File(files::Want),
    StopJob,
}

/// The menu of a right-click, where the pointer was.
#[derive(Clone, PartialEq, Debug)]
pub struct Menu {
    pub at: (f32, f32),
    pub items: Vec<(MenuItem, &'static str, bool)>,
}

/// The explorer's own words.
pub mod files {
    pub use crate::files::draw::{home_h, home_rect, in_line, list_rect};
    pub use crate::files::view::{Cmd, Place, Want};
}

pub const SECTION_H: f32 = 38.0;
pub const APP_H: f32 = 36.0;
pub const PROC_H: f32 = 28.0;
pub(crate) const WHEEL_STEP: f32 = 3.0 * APP_H;
/// What the wheel turns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Turned {
    page: Page,
    tab: u64,
    place: u64,
    in_preview: bool,
}

/// So far a list scrolls at once while a box or a file is held beyond its edge.
const MOST_A_STEP: f32 = 36.0;
/// Below this width the sidebar shows only icons.
const WIDE: f32 = 820.0;
const PAD: f32 = 28.0;
/// Where the list starts, and the room for the bar about the chosen row.
pub const LIST_TOP: f32 = 148.0;
pub const BAR_H: f32 = 60.0;
pub const FOOT: f32 = 16.0;
/// Where a table starts; on the details page below what is known.
pub const TABLE_TOP: f32 = 124.0;
pub const DETAILS_TOP: f32 = 246.0;
const FACTS_TOP: f32 = 88.0;
const FACTS_H: f32 = 120.0;
/// Where the History page's list starts, and its line at the bottom.
pub const PAST_TOP: f32 = 330.0;
/// The Performance page's list, and a line in it.
pub const PARTS_TOP: f32 = 92.0;
pub const PART_H: f32 = 62.0;
pub const PAST_FOOT: f32 = 44.0;

pub struct View {
    pub page: Page,
    pub machine: Machine,
    pub reading: Option<Reading>,
    pub sort: Sort,
    pub search: Field,
    pub searching: bool,
    /// The explorer's address, while it is typed into.
    pub address: Option<Field>,
    pub open: HashSet<String>,
    pub picked: Option<Pick>,
    /// Chosen beside it, with Ctrl or Shift.
    pub also: Vec<Pick>,
    /// The columns beside the names, in the order of `Column::ALL`.
    pub columns: Vec<Column>,
    /// All languages are shown, to choose one.
    pub langs: bool,
    pub leaks: Leaks,
    /// Who has signed the programs that were looked at.
    signers: Signers,
    pub rules: Rules,
    /// It is only just here: whether to install it, or what it is to do.
    pub welcome: Option<Stage>,
    /// It is being installed.
    pub working: bool,
    /// Whether it is pinned to the taskbar. None: Windows can't be asked.
    pub pinned: Option<bool>,
    /// While a window is looked for: whose it is under the pointer.
    pub aim: Option<String>,
    /// The place of the sidebar the menu is about.
    menu_place: Option<PathBuf>,
    menu_at: Option<(f32, f32)>,
    pub ending: Option<Ending>,
    pub scroll: f32,
    /// Processes below the ones that started them; those of the closed ones
    /// are kept in.
    pub tree: bool,
    closed: HashSet<ProcId>,
    pub part: Part,
    /// What is known about each part.
    pub about: About,
    pub parts_scroll: f32,
    pub range: Range,
    /// The bar that is chosen in the graph.
    pub moment: Option<usize>,
    pub past: PastView,
    pub pages: Pages,
    /// It goes on counting while the window is closed.
    pub background: bool,
    /// What PixelR stands in for.
    pub defaults: Defaults,
    /// Whether there is a newer version, and whether that is looked for.
    pub update: Status,
    pub updates: bool,
    pub menu: Option<Menu>,
    /// What the items of a list's menu do.
    pub(super) menu_acts: Vec<Vec<Act>>,
    /// How many rows are chosen while it is open.
    pub(super) menu_rows: usize,
    /// Said about a symbol, while the pointer rests on it.
    pub hint: Option<super::hints::Hint>,
    /// The pane the keys are for, and the other one when there are two.
    pub files: Files,
    pub other: Option<Files>,
    /// `files` is the right one.
    pub right: bool,
    /// What is different in the two is marked.
    pub comparing: bool,
    /// The next window opens with the tabs of this one.
    pub remembers: bool,
    /// Things glide into their place.
    pub smooth: bool,
    /// The preview was just opened (true) or closed: it moves.
    pub moves: Option<bool>,
    /// How far it still is from its place, 1 to 0, and a little beyond.
    pub slide: f32,
    /// It is on its way out, and still has its room.
    pub slides_out: bool,
    /// How far its lines are scrolled.
    pub peek_from: f32,
    pub peek: Option<Peek>,
    /// What another device can take now.
    pub shared: Option<Shared>,
    /// What somebody far away can take now.
    pub sending: Option<Sending>,
    /// What was on its way to or from there when PixelR ended in the middle of it.
    pub cut_off: Vec<Note>,
    /// What each process sends and receives in a second, while that is known;
    /// and whether it was asked for.
    pub flow: Option<Flow>,
    pub asks_flow: bool,
    /// The task manager waits out of sight when it is closed.
    pub waits: bool,
    /// How far what is played in the preview is.
    pub playing: Option<Playing>,
    /// What a dragged file would be dropped on.
    pub drop_on: Option<RectF>,
    /// The explorer's menu, where the pointer was.
    pub file_menu: Option<(f32, f32)>,
    pub shortcuts: Vec<Shortcut>,
    /// What is searched for again and again.
    pub searches: Vec<String>,
    /// What was opened last, and where something was put.
    pub recent: Recent,
    /// How much is in the Recycle Bin, and how many things.
    pub bin: Option<(u64, u64)>,
    /// The pictures that fill the screen now.
    pub slides: Option<Slides>,
    /// The folders that are kept the same, and how they are doing.
    pub syncs: Vec<crate::files::syncing::Shown>,
    pub role: Role,
    /// The scroll bar the mouse has hold of, and how far below its top.
    held: Option<(Hit, f32)>,
    pub job: Option<Job>,
    /// What is waiting to be moved.
    pub cut: Vec<PathBuf>,
    /// How large folders are, and when that was found out.
    pub sizes: HashMap<PathBuf, (Size, u64)>,
    pub file_trouble: Option<String>,
    panes_made: u64,
    /// Ctrl and Shift, as they are with this click or key.
    pub mods: (bool, bool),
    /// The last minute: what is read or received, and what is written or sent.
    pub graphs: HashMap<(Part, parts::Line), History>,
    /// The same for each processor.
    pub cores: Vec<History>,
    /// The processors are shown one by one.
    pub each_core: bool,
    /// How many readings there were: the graphs' grid moves with them.
    pub readings: u64,
    /// How warm everything is.
    pub heat: Heat,
    pub ptr: Pointer,
    /// The client area in DIPs.
    pub size: (f32, f32),
}

impl View {
    pub fn new(machine: Machine) -> View {
        let processors = machine.logical.max(1) as u64;
        View {
            page: Page::default(),
            machine,
            reading: None,
            sort: Sort { by: Column::Memory, down: true },
            search: Field::with_room(256),
            searching: false,
            address: None,
            open: HashSet::new(),
            picked: None,
            also: Vec::new(),
            columns: Column::USUAL.to_vec(),
            langs: false,
            leaks: Leaks::default(),
            signers: Signers::new(),
            rules: Rules::default(),
            aim: None,
            welcome: None,
            working: false,
            pinned: None,
            menu_place: None,
            menu_at: None,
            ending: None,
            scroll: 0.0,
            tree: false,
            closed: HashSet::new(),
            part: parts::CPU,
            about: About::new(),
            parts_scroll: 0.0,
            range: Range::default(),
            moment: None,
            past: PastView::new(processors),
            pages: Pages::new(crate::shell::is_admin()),
            background: false,
            defaults: Defaults::default(),
            update: Status::default(),
            updates: false,
            menu: None,
            menu_acts: Vec::new(),
            menu_rows: 0,
            hint: None,
            files: Files::start(),
            role: Role::default(),
            held: None,
            other: None,
            right: false,
            comparing: false,
            remembers: true,
            smooth: false,
            moves: None,
            slide: 0.0,
            slides_out: false,
            peek_from: 0.0,
            peek: None,
            playing: None,
            shared: None,
            sending: None,
            cut_off: Vec::new(),
            flow: None,
            asks_flow: false,
            waits: true,
            drop_on: None,
            file_menu: None,
            shortcuts: Vec::new(),
            searches: Vec::new(),
            recent: Recent::default(),
            bin: None,
            slides: None,
            syncs: Vec::new(),
            job: None,
            cut: Vec::new(),
            file_trouble: None,
            sizes: HashMap::new(),
            panes_made: 0,
            mods: (false, false),
            graphs: HashMap::new(),
            cores: Vec::new(),
            each_core: false,
            readings: 0,
            heat: Heat::default(),
            ptr: Pointer::default(),
            size: (0.0, 0.0),
        }
    }

    pub fn is_wide(&self) -> bool {
        self.size.0 >= WIDE
    }

    pub fn sidebar_w(&self) -> f32 {
        if self.is_wide() { 200.0 } else { 56.0 }
    }

    /// Where a page's contents go.
    pub fn content(&self) -> RectF {
        let x = self.sidebar_w() + if self.is_wide() { PAD } else { PAD / 2.0 };
        RectF { x, y: 0.0, w: (self.size.0 - x - PAD).max(0.0), h: self.size.1 }
    }

    /// Where the list goes: above the bar when a row is chosen.
    pub fn list_rect(&self) -> RectF {
        let bar = if self.picked.is_some() { BAR_H + FOOT } else { 0.0 };
        RectF { y: LIST_TOP, h: (self.size.1 - LIST_TOP - bar).max(0.0), ..self.content() }
    }

    /// Where a table goes: above the bar about its chosen row.
    pub fn table_list(&self) -> RectF {
        let top = if self.page == Page::Details { self.facts_rect().bottom() + DETAILS_TOP - FACTS_TOP - FACTS_H } else { TABLE_TOP };
        let bar = if self.pages.table(self.page).is_some_and(|t| !t.chosen(&self.search.text).is_empty()) { BAR_H + FOOT } else { 0.0 };
        RectF { y: top, h: (self.size.1 - top - bar).max(0.0), ..self.content() }
    }

    /// Where the facts about a process go: with its processors, when there are
    /// several.
    pub fn facts_rect(&self) -> RectF {
        let c = self.content();
        let cores = self.pages.process.as_ref().and_then(|p| p.2.cores).map_or(0, |c| c.1.count_ones() as usize);
        RectF { y: FACTS_TOP, h: FACTS_H + super::pages_draw::cores_h(c.w, cores), ..c }
    }

    /// Goes to a page; one that is read when it opens is read now.
    fn go(&mut self, page: Page) -> Want {
        // What was typed was meant for the page one leaves.
        if self.page != page {
            self.search.clear();
        }
        self.page = page;
        self.ending = None;
        self.searching = false;
        self.pages.trouble = None;
        self.pages.sure = None;
        self.settle();
        if page == Page::InUse {
            self.pages.ask_all();
        }
        if matches!(page, Page::Performance | Page::Connections | Page::InUse | Page::Startup | Page::Services | Page::Disks | Page::Tasks | Page::Files | Page::Settings) { Want::Read(page) } else { Want::Nothing }
    }

    /// Chooses the process with this number.
    pub fn find(&mut self, pid: u32) -> Want {
        self.act(Act::Goto(pid))
    }

    /// Opens what is known about the chosen process, or an app's first one.
    fn open_details(&mut self) -> Want {
        let Some((pick, app)) = self.picked.as_ref().and_then(|p| Some((p, self.app_of(p)?))) else { return Want::Nothing };
        let id = match pick {
            Pick::Proc(_, id) => *id,
            // The oldest started the others.
            Pick::App(_) => match app.procs.iter().min_by_key(|p| p.id.create_time) {
                Some(p) => p.id,
                None => return Want::Nothing,
            },
        };
        let name = app.name.clone();
        self.pages.open_details(id, name);
        self.go(Page::Details);
        Want::Read(Page::Details)
    }

    fn act(&mut self, act: Act) -> Want {
        match act {
            Act::Goto(pid) => self.go_to_process(&[pid]),
            Act::GotoAny(pids) => self.go_to_process(&pids),
            Act::End(id) => self.end_these(&[id]),
            Act::EndAll(ids) => self.end_these(&ids),
            Act::Startup { place, name, on } => Want::Startup { place, name, on },
            Act::Service { name, run } => Want::Service { name, run },
            Act::Show(path) => Want::Show(path),
            Act::Folder(path) => Want::Folder(path),
            Act::Copy(text) => Want::Copy(text),
            Act::Cut { local, remote } => Want::Cut(local, remote),
            Act::RunTask(path) => Want::StartTask(path),
            Act::TaskOn { path, on } => Want::TaskOn(path, on),
            Act::ServiceAgain(name) => Want::ServiceAgain(name),
            // Off is more than stopped: it is said first what that means.
            Act::ServiceStart { name, start: services::Start::Off } if self.pages.sure.as_ref() != Some(&name) => {
                self.pages.trouble = Some("Off means it never starts, also when something needs it. Press Off once more if you are sure.".into());
                self.pages.sure = Some(name);
                Want::Nothing
            }
            Act::ServiceStart { name, start } => {
                self.pages.sure = None;
                Want::ServiceStart(name, start)
            }
            Act::Elevate => Want::Elevate,
        }
    }

    /// To the first of these that still runs.
    fn go_to_process(&mut self, pids: &[u32]) -> Want {
        let of = |pid: &u32| self.apps().iter().find_map(|a| a.procs.iter().find(|p| p.id.pid == *pid).map(|p| (a.key.clone(), p.id, a.procs.len())));
        let Some((key, id, n)) = pids.iter().find_map(of) else { return self.has_ended() };
        self.go(Page::Processes);
        let pick = if n > 1 {
            self.open.insert(key.clone());
            Pick::Proc(key, id)
        } else {
            Pick::App(key)
        };
        self.pick(Some(pick));
        self.show_picked();
        Want::Nothing
    }

    /// Those of them that still run.
    fn end_these(&mut self, ids: &[ProcId]) -> Want {
        let runs = |id: &&ProcId| self.apps().iter().any(|a| a.procs.iter().any(|p| p.id == **id));
        let there: Vec<ProcId> = ids.iter().filter(runs).copied().collect();
        self.pages.trouble = None;
        if there.is_empty() { self.has_ended() } else { Want::Force(there) }
    }

    /// A list is older than what is there now: it says so, and is read again.
    fn has_ended(&mut self) -> Want {
        self.pages.trouble = Some("That process has ended already.".into());
        Want::Read(self.page)
    }

    fn asks_to_install(&self) -> bool {
        matches!(self.welcome, Some(Stage::Install { .. } | Stage::Leave(_)))
    }

    /// Where the History page's list goes: below its chart, above the line
    /// about counting in the background.
    pub fn past_list(&self) -> RectF {
        let foot = PAST_FOOT + 2.0 * FOOT;
        RectF { y: PAST_TOP, h: (self.size.1 - PAST_TOP - foot).max(0.0), ..self.content() }
    }

    pub fn bar_rect(&self) -> RectF {
        RectF { y: self.size.1 - FOOT - BAR_H, h: BAR_H, ..self.content() }
    }

    pub fn apps(&self) -> &[AppRow] {
        self.reading.as_ref().map_or(&[], |r| &r.apps)
    }

    pub fn lines(&self) -> Vec<Line> {
        // What is searched for is found in the list.
        if self.tree && self.search.text.trim().is_empty() { list::tree(self.apps(), self.sort, &self.closed) } else { list::lines(self.apps(), self.sort, &self.search.text, &self.open) }
    }

    pub fn app(&self, key: &str) -> Option<&AppRow> {
        self.apps().iter().find(|a| a.key == key)
    }

    /// Whether the desktop and the taskbar are there. While nothing was measured
    /// nobody can say they aren't.
    pub fn explorer_runs(&self) -> bool {
        self.reading.is_none() || self.apps().iter().any(is_explorer)
    }

    /// The program of a choice, while it is there.
    pub fn app_of(&self, pick: &Pick) -> Option<&AppRow> {
        match pick {
            Pick::App(key) => self.app(key),
            Pick::Proc(key, id) => self.app(key).filter(|a| a.procs.iter().any(|p| p.id == *id)),
        }
    }

    /// A second has passed.
    /// What was typed is over: the next one to open it begins anew.
    pub fn forget(&mut self) {
        self.search.clear();
        self.searching = false;
        self.picked = None;
        self.also.clear();
        (self.menu, self.ending, self.scroll) = (None, None, 0.0);
        self.signers.clear();
    }

    /// The programs that show now and of which it isn't known who has signed them.
    pub fn unknown_signers(&self) -> Vec<String> {
        let mut all: Vec<String> = match self.page {
            Page::Processes => self.picked.as_ref().and_then(|p| self.app_of(p)).and_then(|a| a.path.clone()).into_iter().collect(),
            Page::Startup => self.pages.answering().cloned().collect(),
            _ => Vec::new(),
        };
        all.retain(|p| !self.signers.contains_key(p));
        all.sort();
        all.dedup();
        all
    }

    /// Who has signed a program is known by now.
    pub fn signed(&mut self, program: String, who: Signed) {
        self.signers.insert(program, who);
        self.pages.name_publishers(&self.signers);
    }

    pub fn set_startup(&mut self, all: &[super::startup::Entry]) {
        // Read again: the files may be others by now.
        self.signers.clear();
        self.pages.set_startup(all, &self.signers);
    }

    /// What the bar says about an app that is chosen: who stands for it, and where
    /// it lies.
    pub(super) fn about_app(&self, app: &AppRow) -> String {
        let Some(path) = &app.path else { return String::new() };
        match self.signers.get(path).map(Signed::words).filter(|w| !w.is_empty()) {
            Some(who) => format!("{who} · {path}"),
            None => path.clone(),
        }
    }

    /// What went over the network in the last second. None: nobody listens any
    /// more, or the user said no.
    pub fn hear(&mut self, flow: Option<Flow>) {
        self.asks_flow = false;
        self.flow = flow;
        self.fill_flow();
    }

    fn fill_flow(&mut self) {
        let of = |pid: u32| self.flow.as_ref().and_then(|f| f.get(&pid)).copied().unwrap_or(0);
        for p in self.reading.iter_mut().flat_map(|r| &mut r.apps).flat_map(|a| &mut a.procs) {
            p.net = of(p.id.pid);
        }
    }

    pub fn read(&mut self, r: Reading, now_ms: u64) {
        self.graphs = grown(&self.graphs, &r.totals);
        let cores = &r.totals.cores;
        self.cores = cores.iter().enumerate().map(|(i, v)| self.cores.get(i).cloned().unwrap_or_default().with(*v)).collect();
        self.readings += 1;
        if self.page != Page::Performance {
            // Nobody asks the drives any more, so it isn't known.
            self.heat.drives.clear();
        }
        self.heat = self.heat.with(&self.sensors(&r.totals));
        self.leaks = std::mem::take(&mut self.leaks).with(&r.apps, now_ms);
        if !parts::all(&r.totals).contains(&self.part) {
            // It was taken out of the PC.
            self.part = parts::CPU;
        }
        let is_first = self.reading.is_none();
        self.reading = Some(r);
        self.fill_flow();
        if is_first {
            // Who holds what may have been found out before the names were known.
            self.show_all_held();
            let apps = self.reading.as_ref().map(|r| r.apps.as_slice()).unwrap_or_default();
            self.pages.name_holders(apps);
        }
        let there = self.ending.as_ref().is_some_and(|e| std::iter::once(&e.target.pick).chain(&e.target.also).any(|p| self.app_of(p).is_some()));
        self.ending = self.ending.take().and_then(|e| e.tick(there, now_ms));
        self.settle();
    }

    /// Why the choice can't be ended, in words; None: it can.
    pub fn why_not(&self, pick: &Pick) -> Option<&'static str> {
        if self.app_of(pick)?.protected {
            return Some("Windows needs this to run, so it can't be ended.");
        }
        self.needs_admin(pick).then_some("It runs as administrator, so PixelR has to as well to end it.")
    }

    /// Only an administrator could end it.
    pub fn needs_admin(&self, pick: &Pick) -> bool {
        self.app_of(pick).is_some_and(|a| match pick {
            Pick::App(_) => a.admin(),
            Pick::Proc(_, id) => a.procs.iter().any(|p| p.id == *id && p.admin),
        })
    }

    pub fn click(&mut self, hit: Hit) -> Want {
        // Whatever is clicked, the menu has done its work.
        self.menu = None;
        let langs = std::mem::take(&mut self.langs);
        match hit {
            // In the explorer Settings opens and closes: it has no other pages.
            Hit::Page(Page::Settings) if self.role == Role::Files && self.page == Page::Settings => return self.go(Page::Files),
            Hit::Page(page) => return self.go(page),
            Hit::Sort(Column::Net) if self.flow.is_none() => {
                // Once is enough.
                if std::mem::replace(&mut self.asks_flow, true) {
                    return Want::Nothing;
                }
                self.sort = Sort { by: Column::Net, down: true };
                return Want::Listen;
            }
            Hit::Sort(by) => self.sort = self.sort.clicked(by),
            Hit::Row(pick) => self.choose_row(pick),
            Hit::Fold(key) => {
                if !self.open.remove(&key) {
                    self.open.insert(key);
                }
                self.settle();
            }
            Hit::Search => self.searching = true,
            Hit::ClearSearch => {
                self.search.clear();
                self.settle();
            }
            Hit::End => return self.end(How::Gently),
            Hit::Force => return self.end(How::AtOnce),
            Hit::Cancel => self.ending = None,
            Hit::Elevate => return Want::Elevate,
            Hit::Part(part) => self.part = part,
            Hit::Range(r) => {
                self.range = r;
                self.moment = None;
            }
            Hit::EachCore(each) => self.each_core = each,
            Hit::Sensor(key) => self.heat.chosen = Some(key),
            Hit::Moment(i) => self.moment = (self.moment != Some(i)).then_some(i),
            Hit::PastSort(by) => self.past.sort(by),
            Hit::PastRow(key) => self.past.pick(key),
            Hit::Every(every) if self.page == Page::Tasks => {
                self.pages.every_task = every;
                self.pages.show_tasks();
            }
            Hit::Every(every) => {
                self.pages.every_held = every;
                self.show_all_held();
            }
            Hit::Tree(tree) => {
                self.tree = tree;
                self.scroll = 0.0;
                self.settle();
            }
            Hit::FoldNode(id) => {
                if !self.closed.remove(&id) {
                    self.closed.insert(id);
                }
                self.settle();
            }
            Hit::Core(i) => return self.cores(|own| own ^ 1 << i),
            Hit::AllCores => return self.cores(|_| usize::MAX),
            Hit::PastDay(day) => return self.past.pick_day(day).map_or(Want::Nothing, Want::NetOfDay),
            Hit::Background(on) => return Want::Background(on),
            Hit::Remember(on) => return Want::Remember(on),
            Hit::Smooth(on) => return Want::Smooth(on),
            Hit::Langs => self.langs = !langs,
            Hit::Lang(l) => return Want::Lang(l),
            Hit::Default(what, on) => return Want::Default(what, on),
            Hit::Menu(item) => return self.choose(item),
            Hit::CloseMenu => {}
            Hit::Slide(step) => {
                if self.slides.as_mut().is_some_and(|s| !s.step(step)) {
                    self.slides = None;
                }
            }
            Hit::Back => return self.go(Page::Processes),
            Hit::File(hit) => {
                let back = (self.page != Page::Files).then(|| self.go(Page::Files));
                let want = self.click_file(hit);
                // The page reads its open tab when it opens.
                return back.unwrap_or(want);
            }
            Hit::Other(hit) => {
                self.swap_panes();
                return self.click_file(hit);
            }
            Hit::Shortcut(path) if let Some(text) = searches::text_of(&path).map(str::to_string) => return self.search_again(&text),
            Hit::Shortcut(path) => {
                let place = self.named(path);
                return self.go_to(place);
            }
            Hit::Home => return self.go_to(files::Place::Home),
            Hit::Pick(hit) => return self.click_pick(hit),
            Hit::OtherWindow => return Want::OtherWindow,
            Hit::RunTask => return Want::RunTask,
            Hit::StartExplorer => return Want::RestartExplorer,
            Hit::Scroll(_) => {}
            Hit::TableSort(by) => {
                if let Some(t) = self.pages.table_mut(self.page) {
                    t.sort(by);
                }
            }
            Hit::Link(link) => return Want::Browse(link.address()),
            Hit::LookForUpdate if self.working || self.update == Status::Looking => {}
            Hit::LookForUpdate => {
                self.update = Status::Looking;
                return Want::LookForUpdate;
            }
            Hit::InstallUpdate if !self.working && matches!(self.update, Status::Ready(_) | Status::Placed { later: false }) => {
                self.working = true;
                return Want::InstallUpdate;
            }
            Hit::InstallUpdate => {}
            Hit::Updates(on) => return Want::Updates(on),
            Hit::Blank => {
                self.searching = false;
                self.pages.sure = None;
                match self.pages.table_mut(self.page) {
                    Some(t) => t.pick_nothing(),
                    None => self.pick(None),
                }
            }
            Hit::TableRow(key) => {
                self.searching = false;
                if let Some(t) = self.pages.table_mut(self.page) {
                    t.choose(key, self.mods, &self.search.text);
                    self.pages.sure = None;
                }
            }
            Hit::Act(act) => return self.act(act),
            Hit::Acts(acts) => return self.act_on_all(acts),
            Hit::Columns => self.open_columns(self.ptr.at.unwrap_or_default()),
            Hit::Ready(on) => return Want::Ready(on),
            Hit::HideShare => {
                if let Some(s) = &mut self.shared {
                    s.hidden = true;
                }
            }
            Hit::StopShare => {
                self.shared = None;
                return Want::StopShare;
            }
            Hit::ShowCame => {
                let came = self.shared.as_mut().and_then(|s| {
                    s.hidden = true;
                    s.came.clone()
                });
                if let Some((dir, file)) = came.as_deref().and_then(|f| Some((f.parent()?, f))) {
                    return self.come_to(dir.to_path_buf(), Some(file));
                }
            }
            Hit::CopyCode => return self.sending.as_ref().map_or(Want::Nothing, |s| Want::Copy(s.code.clone())),
            Hit::PauseSending(number, on) => return Want::PauseSending(number, on),
            Hit::TurnAway(number) => return Want::TurnAway(number),
            Hit::HideSending => {
                if let Some(s) = &mut self.sending {
                    s.hidden = true;
                }
            }
            Hit::StopSending => {
                self.sending = None;
                return Want::StopSending;
            }
            Hit::GoOn(id) => return Want::GoOn(id),
            Hit::GiveUp(id) => {
                self.cut_off.retain(|n| n.id != id);
                return Want::GiveUp(id);
            }
            Hit::Peek(PeekHit::Close) => return self.file_cmd(files::Cmd::Preview),
            Hit::Peek(PeekHit::Play) => return Want::Play,
            Hit::Peek(PeekHit::Mute) => return Want::Mute,
            Hit::Peek(PeekHit::Page { to, .. }) => return self.turn_to(to),
            Hit::Peek(PeekHit::Seek(r)) => return self.ptr.at.map_or(Want::Nothing, |at| Want::Seek(((at.0 - r.x) / r.w.max(1.0)).clamp(0.0, 1.0))),
            Hit::Install if self.working => {}
            Hit::Install => return Want::Install,
            Hit::Stay if self.working => {}
            Hit::Stay => return Want::Stay,
            Hit::Leave | Hit::LeaveAll(_) | Hit::Enough if self.working => {}
            Hit::LeaveAll(all) => {
                if let Some(Stage::Leave(l)) = &mut self.welcome {
                    l.all = all;
                }
            }
            Hit::Leave => {
                if let Some(Stage::Leave(l)) = self.welcome {
                    return Want::Leave(l.all);
                }
            }
            Hit::Enough => return Want::Enough,
            Hit::PinBar if self.pinned == Some(true) => {}
            Hit::PinBar => return Want::PinBar,
            Hit::Welcomed => {
                self.welcome = None;
                return self.go(if self.role == Role::Files { Page::Files } else { Page::Processes });
            }
            // It is pulled, not clicked.
            Hit::Aim => {}
            Hit::Inside(what) => self.pages.inside = what,
            Hit::Rule(on) => {
                let Some((id, _, details)) = &self.pages.process else { return Want::Nothing };
                let Some(program) = self.ruled(*id) else { return Want::Nothing };
                return Want::Rule(program.clone(), on.then(|| Rule::of(&program, details)));
            }
            Hit::Priority(p) => return self.pages.process.as_ref().map_or(Want::Nothing, |(id, ..)| Want::Priority(*id, p)),
            Hit::Efficient(on) => return self.pages.process.as_ref().map_or(Want::Nothing, |(id, ..)| Want::Efficient(*id, on)),
        }
        Want::Nothing
    }

    pub fn key(&mut self, key: Key) -> Want {
        if self.slides.is_some() {
            return self.click(Hit::Slide(match key {
                Key::Escape => Slide::End,
                Key::Up | Key::Left | Key::PageUp => Slide::Back,
                Key::Home => Slide::First,
                Key::End => Slide::Last,
                Key::Delete | Key::ForceDelete => return Want::Nothing,
                Key::Down | Key::Right | Key::PageDown | Key::Enter => Slide::Next,
            }));
        }
        // Behind the question whether to install there is nothing to use yet.
        if self.asks_to_install() {
            return Want::Nothing;
        }
        if self.menu.take().is_some() || std::mem::take(&mut self.langs) {
            return Want::Nothing;
        }
        if let Some(want) = self.box_key(key) {
            return want;
        }
        // Going through a list one is no longer typing: the arrows are about its rows.
        if matches!(key, Key::Up | Key::Down | Key::PageUp | Key::PageDown) && self.page != Page::Files {
            self.searching = false;
        }
        if key == Key::Escape && self.page == Page::About {
            return self.go(Page::Settings);
        }
        if key == Key::Escape && self.role == Role::Files && self.page == Page::Settings {
            return self.go(Page::Files);
        }
        match self.page {
            Page::Processes => {}
            Page::Performance => {
                self.turn_part(key);
                return Want::Nothing;
            }
            Page::History => {
                if key == Key::Escape && !self.search.text.is_empty() {
                    self.search.clear();
                } else {
                    let h = self.past_list().h;
                    self.past.key(key, &self.search.text, h);
                }
                return Want::Nothing;
            }
            Page::Files => return self.file_key(key),
            page => {
                let (typed, h) = (self.search.text.clone(), self.table_list().h);
                if key == Key::Escape && !typed.is_empty() {
                    self.search.clear();
                } else if key == Key::Escape && page == Page::Details {
                    return self.go(Page::Processes);
                } else if let Some(t) = self.pages.table_mut(page) {
                    t.key(key, &typed, h);
                }
                return Want::Nothing;
            }
        }
        let page = ((self.list_rect().h / APP_H) as isize - 1).max(1);
        match key {
            Key::Up => self.step_to(-1),
            Key::Down => self.step_to(1),
            Key::PageUp => self.step_to(-page),
            Key::PageDown => self.step_to(page),
            Key::Home => self.go_to_end(false),
            Key::End => self.go_to_end(true),
            Key::Left => self.fold(false),
            Key::Right => self.fold(true),
            Key::Delete => return self.end(How::Gently),
            Key::ForceDelete => return self.end(How::AtOnce),
            Key::Enter => return self.open_details(),
            Key::Escape if self.ending.is_some() => self.ending = None,
            Key::Escape if self.searching || !self.search.text.is_empty() => {
                self.search.clear();
                self.searching = false;
                self.settle();
            }
            Key::Escape => {
                self.picked = None;
                self.also.clear();
            }
        }
        Want::Nothing
    }

    /// Where the pane in use goes, the other one, and the preview.
    pub fn panes(&self) -> (RectF, Option<RectF>, Option<RectF>) {
        const GAP: f32 = 16.0;
        let c = self.content();
        // Below it another program's question has its place.
        let c = RectF { h: c.h - if self.files.pick.is_some() { pick_draw::H } else { self.cut_off_h() }, ..c };
        // In a large window there is more room to read.
        let preview_w = (c.w * 0.36).clamp(300.0, 620.0).round();
        let needed = if self.other.is_some() { 2.0 * 360.0 } else { 400.0 };
        let beside = ((self.files.preview || self.slides_out) && c.w - preview_w - GAP >= needed).then(|| RectF { x: c.right() - preview_w, w: preview_w, ..c });
        let rest = RectF { w: c.w - beside.map_or(0.0, |b| b.w + GAP), ..c };
        // It comes from beyond the window's edge.
        let beside = beside.map(|b| RectF { x: b.x + self.slide * (b.w + GAP), ..b });
        if self.other.is_none() {
            return (rest, None, beside);
        }
        let w = (rest.w - GAP) / 2.0;
        let (left, right) = (RectF { w, ..rest }, RectF { x: rest.x + w + GAP, w, ..rest });
        if self.right { (right, Some(left), beside) } else { (left, Some(right), beside) }
    }

    /// The lines about what was cut off that are shown: in a low window only one.
    pub fn cut_off_shown(&self) -> &[Note] {
        let most = if self.files.pick.is_some() { 0 } else { ((self.size.1 / 360.0) as usize).clamp(1, 3) };
        &self.cut_off[..self.cut_off.len().min(most)]
    }

    /// The room they take below the explorer.
    pub fn cut_off_h(&self) -> f32 {
        self.cut_off_shown().len() as f32 * (CUT_OFF_H + CUT_OFF_GAP)
    }

    /// Tells the explorer how much room its rows have.
    fn fit_files(&mut self) {
        let c = self.panes().0;
        let r = files::list_rect(c);
        self.files.in_line = files::in_line(r, &self.files);
        // Where a file is chosen for another program they aren't shown.
        let recent = if self.files.pick.is_some() { 0 } else { self.recent.files.len() };
        self.files.home_h = files::home_h(r.w, &self.shortcuts, recent, &self.syncs);
        self.files.room = if self.files.is_home() { files::home_rect(c).h } else { r.h };
    }

    /// Another pane with these tabs, on the right.
    pub fn add_pane(&mut self, tabs: Vec<files::Place>, at: usize) {
        // Its tabs are counted from far away, so answers find theirs.
        self.panes_made += 1;
        let mut other = Files::beside(files::Place::Home, self.panes_made << 32);
        other.open_tabs(tabs, at);
        other.styles = self.files.styles.clone();
        other.tags = self.files.tags.clone();
        other.sized = self.files.sized;
        other.downloads = self.files.downloads.clone();
        self.other = Some(other);
    }

    /// Compares the two panes when that is wanted. Answers with the folders
    /// both have, which have to be looked into, and the two places.
    pub fn compare(&mut self) -> Option<(Vec<String>, Pair)> {
        let both = self.other.as_ref().filter(|_| self.comparing).and_then(|o| Some((self.files.listing()?, o.listing()?)));
        let Some(((a, x), (b, y))) = both.filter(|((a, _), (b, _))| a != b) else {
            self.files.marks = None;
            self.other.iter_mut().for_each(|o| o.marks = None);
            return None;
        };
        let (here, there, pair) = (compare::marks(x, y), compare::marks(y, x), (a.to_path_buf(), b.to_path_buf()));
        let folders = x.entries.iter().map(|e| x.name(e)).filter(|n| here.get(&n.to_lowercase()) == Some(&Mark::Looking)).map(str::to_string).collect();
        self.files.marks = Some(here);
        self.other.iter_mut().for_each(|o| o.marks = Some(there.clone()));
        Some((folders, pair))
    }

    /// These folders were looked into.
    pub fn compared(&mut self, pair: &Pair, found: &[(String, bool)]) {
        let place = |f: &Files| f.listing().map(|l| l.0.to_path_buf());
        let now = (place(&self.files), self.other.as_ref().and_then(place));
        // The panes may have changed sides, or gone elsewhere.
        let is = |a: &PathBuf, b: &PathBuf| now.0.as_ref() == Some(a) && now.1.as_ref() == Some(b);
        if !is(&pair.0, &pair.1) && !is(&pair.1, &pair.0) {
            return;
        }
        for marks in std::iter::once(&mut self.files).chain(&mut self.other).filter_map(|f| f.marks.as_mut()) {
            for (name, same) in found {
                if let Some(m) = marks.get_mut(&name.to_lowercase()).filter(|m| **m == Mark::Looking) {
                    *m = if *same { Mark::Same } else { Mark::Differs };
                }
            }
        }
    }

    /// The other pane is in use now.
    /// The pane at that side; the one there is, when there is only one.
    pub fn pane(&mut self, right: bool) -> &mut Files {
        match &mut self.other {
            Some(other) if self.right != right => other,
            _ => &mut self.files,
        }
    }

    fn swap_panes(&mut self) {
        self.let_go();
        if let Some(other) = &mut self.other {
            std::mem::swap(&mut self.files, other);
            self.files.preview = other.preview;
            self.right = !self.right;
            self.search.clear();
            self.searching = false;
            self.fit_files();
        }
    }

    /// What was chosen for how folders are shown, to be kept: the other pane
    /// knows it from now on too.
    pub fn chosen_styles(&mut self) -> Vec<Chosen> {
        let all = std::mem::take(&mut self.files.chosen_styles);
        if let Some(other) = self.other.as_mut().filter(|_| !all.is_empty()) {
            all.iter().for_each(|c| other.styles.take(c));
            other.arrange();
        }
        all
    }

    /// All of a folder was looked through for one of the tabs.
    pub fn looked(&mut self, id: u64, place: &files::Place, list: Result<crate::files::folder::Listing, String>) {
        let pane = match self.other.as_mut().filter(|o| o.tabs.iter().any(|t| t.id == id)) {
            Some(other) => other,
            None => &mut self.files,
        };
        pane.read(id, place, list);
    }

    /// The same while it is still being looked through.
    pub fn looked_so_far(&mut self, id: u64, place: &files::Place, list: crate::files::folder::Listing) {
        std::iter::once(&mut self.files).chain(&mut self.other).for_each(|f| if f.tabs.iter().any(|t| t.id == id) { f.read_so_far(id, place, list.clone()) });
    }

    /// Both panes know the colours.
    pub fn set_tags(&mut self, tags: crate::files::tags::Tags) {
        std::iter::once(&mut self.files).chain(&mut self.other).for_each(|f| f.set_tags(tags.clone()));
    }

    /// A tab gets a window of its own.
    pub fn tab_out(&mut self, i: usize) -> Want {
        let Some(folder) = self.files.take_out(i) else {
            self.file_trouble = Some("Only a folder can have a window of its own.".into());
            return Want::Nothing;
        };
        self.search.clear();
        let again = self.files.show_tab(self.files.at);
        Want::Many(vec![Want::File(files::Want::Apart(folder)), Want::File(again)])
    }

    /// The ZIP something dropped at `hit` goes into, and the folder in it.
    pub fn drop_inside(&self, hit: Option<&Hit>) -> Option<(PathBuf, String)> {
        match hit? {
            Hit::Other(FileHit::Row(_) | FileHit::Blank | FileHit::Beside(_)) => self.other.as_ref()?.open_zip(),
            Hit::File(FileHit::Row(_) | FileHit::Blank | FileHit::Beside(_)) => self.files.open_zip(),
            _ => None,
        }
    }

    /// Both panes know what is in the sidebar.
    pub fn set_pins(&mut self, pins: crate::files::pins::Pins) {
        std::iter::once(&mut self.files).chain(&mut self.other).for_each(|f| f.pins = pins.clone());
    }

    /// The folder a file dropped on `hit` goes to: the one under the pointer,
    /// else the one that is open there.
    pub fn drop_folder(&self, hit: Option<&Hit>) -> Option<PathBuf> {
        let of = |f: &Files, hit: &FileHit| match hit {
            FileHit::Row(row) => {
                match f.entry(*row) {
                    Some((_, e)) if e.is_dir() => f.path_of(*row),
                    // What was found lies in many folders.
                    _ if f.is_scattered() => None,
                    _ => f.tab().place.folder().map(Path::to_path_buf),
                }
            }
            FileHit::Crumb(place) => place.folder().map(PathBuf::from),
            FileHit::Blank => f.tab().place.folder().map(PathBuf::from),
            FileHit::Tab(i) => f.tabs.get(*i)?.place.folder().map(PathBuf::from),
            _ => None,
        };
        match hit? {
            Hit::File(hit) => of(&self.files, hit),
            Hit::Other(hit) => of(self.other.as_ref()?, hit),
            Hit::Shortcut(path) if searches::text_of(path).is_some() => None,
            Hit::Shortcut(path) => Some(path.clone()),
            _ => None,
        }
    }

    /// What is marked while files are held over `hit`: a folder, or else all of
    /// the list they would go into. None: what is there already.
    pub fn drop_mark(&self, hit: &Hit) -> Option<RectF> {
        let is_file = |f: &Files, row: usize| !f.entry(row).is_some_and(|e| e.1.is_dir());
        let (here, there, _) = self.panes();
        match hit {
            Hit::File(FileHit::Row(row)) if is_file(&self.files, *row) => Some(files::list_rect(here)),
            Hit::Other(FileHit::Row(row)) if self.other.as_ref().is_some_and(|o| is_file(o, *row)) => there.map(files::list_rect),
            _ => None,
        }
    }

    /// Scrolls the list whose upper or lower edge this is; false when it is none
    /// or there is nothing more.
    pub fn scroll_at_edge(&mut self, at: (f32, f32)) -> bool {
        const EDGE: f32 = 30.0;
        const STEP: f32 = 14.0;
        let (here, there, _) = self.panes();
        let by = |c: RectF| {
            let r = files::list_rect(c);
            match at.1 {
                y if !r.contains(at.0, y) => 0.0,
                y if y < r.y + EDGE => -STEP,
                y if y > r.bottom() - EDGE => STEP,
                _ => 0.0,
            }
        };
        let (own, theirs) = (by(here), there.map_or(0.0, by));
        self.fit_files();
        if let (Some(o), Some(c)) = (&mut self.other, there) {
            let r = files::list_rect(c);
            (o.room, o.in_line) = (r.h, files::in_line(r, o));
        }
        let (files, step) = if own != 0.0 { (Some(&mut self.files), own) } else { (self.other.as_mut(), theirs) };
        let Some(f) = files.filter(|_| step != 0.0) else { return false };
        let was = f.tab().scroll;
        f.scroll_to(was + step);
        f.tab().scroll != was
    }

    /// What takes both panes.
    fn both_panes(&mut self, cmd: files::Cmd) -> Want {
        match (cmd, &self.other) {
            (files::Cmd::TwoPanes, Some(_)) => {
                self.other = None;
                self.comparing = false;
                self.files.marks = None;
                self.right = false;
            }
            (files::Cmd::TwoPanes, None) => {
                self.add_pane(vec![self.files.tab().place.folder().map_or(files::Place::Home, |f| files::Place::Folder(f.into()))], 0);
                let want = self.other.as_mut().map_or(files::Want::Nothing, Files::refresh);
                return self.file_want(want);
            }
            (files::Cmd::Compare, other) => {
                let alone = other.is_none();
                self.comparing = !self.comparing || alone;
                if alone {
                    self.file_trouble = Some("Open the folder to compare with in one of the two.".into());
                    let trouble = self.file_trouble.clone();
                    let want = self.both_panes(files::Cmd::TwoPanes);
                    self.file_trouble = trouble;
                    return want;
                }
            }
            (files::Cmd::SyncPanes, Some(other)) => {
                let folders = [&self.files, other].map(|f| f.tab().place.folder().map(PathBuf::from));
                let [Some(a), Some(b)] = folders else {
                    self.file_trouble = Some("Open a folder in each of the two first.".into());
                    return Want::Nothing;
                };
                return Want::File(files::Want::SyncWith(Some(a), Some(b)));
            }
            (files::Cmd::OtherPane, Some(_)) => {
                self.swap_panes();
                let want = self.files.refresh();
                return self.file_want(want);
            }
            (files::Cmd::CopyOver, Some(other)) if self.files.on_server().is_some() || other.on_server().is_some() => {
                let task = match (self.files.on_server(), other.on_server(), other.tab().place.folder()) {
                    (Some(from), None, Some(to)) => Task::Fetch { from, names: self.files.chosen_there(), to: to.into(), open: false },
                    (None, Some(to), _) if self.files.tab().place.folder().is_some() => Task::Put { files: self.files.chosen(), to },
                    _ => {
                        self.file_trouble = Some("Copy it to a folder on this PC first.".into());
                        return Want::Nothing;
                    }
                };
                let any = !self.files.tab().picked.is_empty();
                return if any { Want::File(files::Want::Server(task)) } else { Want::Nothing };
            }
            (files::Cmd::CopyOver | files::Cmd::MoveOver, Some(other)) => {
                let far = self.files.chosen_far();
                let is_far = !far.is_empty();
                let (files, to) = (if is_far { far } else { self.files.chosen() }, other.tab().place.target());
                let Some(to) = to.filter(|t| !files.is_empty() && self.files.tab().place.path() != Some(t) && !(is_far && cmd == files::Cmd::MoveOver)) else { return Want::Nothing };
                return Want::File(files::Want::Do(if cmd == files::Cmd::CopyOver { Op::Copy { files, to } } else { Op::Move { files, to } }));
            }
            _ => {}
        }
        Want::Nothing
    }

    fn click_file(&mut self, hit: FileHit) -> Want {
        let before = self.picks_now();
        let want = self.click_file_itself(hit);
        self.tell_pick(before);
        want
    }

    /// What is chosen, where it is chosen for another program.
    fn picks_now(&self) -> Option<std::collections::BTreeSet<String>> {
        self.files.pick.as_ref().map(|_| self.files.tab().picked.clone())
    }

    /// What is typed goes into a box, so keys like Ctrl+V are about its text.
    pub fn types_text(&self) -> bool {
        self.searching || self.files.pick.as_ref().is_some_and(|p| p.typing)
    }

    /// Letters go to the search from now on.
    pub fn begin_search(&mut self) {
        self.searching = true;
        if let Some(p) = &mut self.files.pick {
            p.typing = false;
        }
    }

    /// The name below says so when something else is chosen now.
    fn tell_pick(&mut self, before: Option<std::collections::BTreeSet<String>>) {
        if before.is_some_and(|b| b != self.files.tab().picked) {
            self.files.tell_pick();
        }
    }

    /// Something in the bar below, where a file is chosen for another program.
    pub fn click_pick(&mut self, hit: PickHit) -> Want {
        self.file_trouble = None;
        let Some(pick) = &mut self.files.pick else { return Want::Nothing };
        let shown = std::mem::take(&mut pick.shows_kinds);
        pick.typing = hit == PickHit::Name;
        let want = match hit {
            PickHit::Name => {
                (self.searching, self.address) = (false, None);
                files::Want::Nothing
            }
            PickHit::Kinds => {
                pick.shows_kinds = !shown;
                files::Want::Nothing
            }
            PickHit::Kind(i) => {
                self.files.choose_kind(i);
                files::Want::Nothing
            }
            PickHit::Ok => self.files.press_pick(),
            PickHit::Cancel => files::Want::Picked(Vec::new()),
            PickHit::Windows => files::Want::WindowsPick,
        };
        self.file_want(want)
    }

    /// The keys while a file is chosen for another program. None: they do what
    /// they always do.
    fn pick_key(&mut self, key: Key) -> Option<Want> {
        if self.files.ask.is_some() || self.address.is_some() || self.file_menu.is_some() || self.files.panel.is_some() {
            return None;
        }
        let pick = self.files.pick.as_mut()?;
        if key == Key::Escape && std::mem::take(&mut pick.shows_kinds) {
            return Some(Want::Nothing);
        }
        if pick.typing {
            return match key {
                Key::Enter => Some(self.click_pick(PickHit::Ok)),
                Key::Escape => Some(self.click_pick(PickHit::Cancel)),
                // These are about the name (`box_key`).
                Key::Left | Key::Right | Key::Home | Key::End | Key::Delete | Key::ForceDelete => Some(Want::Nothing),
                // Into the list.
                Key::Up | Key::Down | Key::PageUp | Key::PageDown => {
                    pick.typing = false;
                    None
                }
            };
        }
        match key {
            Key::Escape if self.search.text.is_empty() && !self.searching => Some(self.click_pick(PickHit::Cancel)),
            // With nothing chosen the button is meant.
            Key::Enter if self.files.tab().picked.is_empty() && self.search.text.is_empty() && !self.searching => Some(self.click_pick(PickHit::Ok)),
            _ => None,
        }
    }

    fn click_file_itself(&mut self, hit: FileHit) -> Want {
        if let Some(p) = &mut self.files.pick {
            (p.typing, p.shows_kinds) = (false, false);
        }
        let menu = self.file_menu.take();
        self.file_trouble = None;
        if hit != FileHit::Address {
            self.address = None;
        }
        if !matches!(hit, FileHit::Search) {
            self.searching = false;
        }
        let want = match hit {
            FileHit::Row(row) => {
                self.files.pick(row, self.mods.0, self.mods.1);
                files::Want::Nothing
            }
            FileHit::Tick(row) => {
                self.files.tick(row, self.mods.1);
                files::Want::Nothing
            }
            FileHit::TickAll if self.files.all_ticked() => {
                self.files.pick_nothing();
                files::Want::Nothing
            }
            FileHit::TickAll => self.files.run(files::Cmd::SelectAll),
            // With Ctrl or Shift one goes on choosing, perhaps with a box.
            FileHit::Blank | FileHit::Beside(_) => {
                if self.mods == (false, false) {
                    self.files.pick_nothing();
                }
                files::Want::Nothing
            }
            FileHit::Crumb(place) => {
                self.search.clear();
                self.files.go(place)
            }
            FileHit::Tab(i) => {
                self.search.clear();
                self.files.show_tab(i)
            }
            // On the menu it is about what is chosen; opening then is a double click.
            FileHit::Cmd(cmd) => return self.file_cmd(cmd),
            // It stays where it is, with other lines.
            FileHit::Part(part) => {
                (self.file_menu, self.files.part) = (menu, part);
                files::Want::Nothing
            }
            FileHit::Into(dir) => self.files.send_to(dir),
            FileHit::Recent(file) => files::Want::Open(file),
            FileHit::RecentPlace(file) => {
                let Some(dir) = file.parent() else { return Want::Nothing };
                self.search.clear();
                let want = self.files.go(files::Place::Folder(dir.into()));
                self.files.seek(&file);
                want
            }
            FileHit::Forget => {
                self.recent = Recent::default();
                files::Want::Forget
            }
            FileHit::Bin => {
                let (bytes, things) = self.bin.unwrap_or_default();
                self.files.ask = Some(crate::files::view::Ask::new(Asked::EmptyBin { bytes, things }, ""));
                files::Want::Nothing
            }
            FileHit::TakeOut(root) => self.take_out(root),
            FileHit::Sort(by) => {
                self.files.sort_by(by);
                files::Want::Nothing
            }
            FileHit::Everywhere(all) => self.files.set_everywhere(all),
            FileHit::Panel(panel) => {
                self.files.panel = (self.files.panel != Some(panel)).then_some(panel);
                files::Want::Nothing
            }
            FileHit::PanelRoom => files::Want::Nothing,
            FileHit::ClosePanel => {
                self.files.panel = None;
                files::Want::Nothing
            }
            FileHit::Only(key, value) => {
                self.search.set(&query::with(&self.search.text, key, value));
                return self.typed();
            }
            FileHit::Cloud(kind) => {
                if let Some(ask) = &mut self.files.ask {
                    let name = kind.and_then(|i| crate::files::server::CLOUDS.get(i)).map_or("", |c| c.1);
                    // A name one has typed stays.
                    let ours = ask.field.text.is_empty() || crate::files::server::CLOUDS.iter().any(|c| c.1 == ask.field.text);
                    if ours || kind.is_none() {
                        ask.field.set(name);
                    }
                    (ask.what, ask.trouble) = (Asked::Connect(kind), None);
                }
                files::Want::Nothing
            }
            FileHit::Group(group) => {
                self.files.set_style(Style { group, ..self.files.style() });
                files::Want::Nothing
            }
            FileHit::Grid(grid) => {
                self.files.set_style(Style { grid, ..self.files.style() });
                files::Want::Nothing
            }
            FileHit::Size(size) => {
                self.files.set_style(Style { size, ..self.files.style() });
                files::Want::Nothing
            }
            FileHit::StyleForAll => {
                self.files.style_for_all();
                self.files.panel = None;
                files::Want::Nothing
            }
            FileHit::Scroll(_) => files::Want::Nothing,
            FileHit::Search => {
                self.searching = true;
                files::Want::Nothing
            }
            FileHit::Address => {
                if self.address.is_none() {
                    self.type_address();
                }
                files::Want::Nothing
            }
            FileHit::Answer => self.files.answer(),
            FileHit::ReceiveInto => self.files.asks_where(),
            FileHit::CancelAsk => {
                let was = self.files.ask.take();
                // Nobody waits for that any more.
                if matches!(was.map(|a| a.what), Some(Asked::Sum { sum: None, .. })) { files::Want::NoSum } else { files::Want::Nothing }
            }
            FileHit::StopJob if self.job.is_none() && self.sending.is_some() => return self.click(Hit::StopSending),
            FileHit::StopJob if self.job.is_none() && self.shared.is_some() => return self.click(Hit::StopShare),
            FileHit::StopJob => return Want::StopJob,
            FileHit::PauseJob => {
                return match &self.sending {
                    Some(s) if self.job.is_none() => Want::PauseSending(None, !s.is_paused()),
                    _ => Want::PauseJob,
                };
            }
            FileHit::Job => {
                match (&mut self.sending, &mut self.shared) {
                    _ if self.job.is_some() => {}
                    (Some(s), _) => (s.hidden, s.again) = (false, false),
                    (_, Some(s)) => (s.hidden, s.again) = (false, false),
                    _ => {}
                }
                files::Want::Nothing
            }
            FileHit::Kind(kind) => return self.plan(|p| p.kind = kind),
            FileHit::Level(level) => return self.plan(|p| p.level = level),
            FileHit::Split(size) => return self.plan(|p| p.split = size),
            FileHit::Format(format) => return self.into(|i| i.with(format)),
            FileHit::Side(size) => return self.into(|i| Into { size, ..i }),
            FileHit::Box(secret) => {
                if let Some(ask) = &mut self.files.ask {
                    ask.in_secret = secret;
                }
                files::Want::Nothing
            }
            FileHit::CloseMenu => files::Want::Nothing,
            FileHit::Sync(id, SyncAct::Open) => return self.open_both(&id),
            FileHit::Sync(id, act) => files::Want::Sync(id, act),
            FileHit::Fills(path) => {
                self.search.clear();
                self.files.go(files::Place::Map(path))
            }
        };
        self.file_want(want)
    }

    /// A search from the sidebar: on all drives, from whatever page is shown.
    fn search_again(&mut self, text: &str) -> Want {
        let read = (self.page != Page::Files).then(|| self.go(Page::Files));
        self.address = None;
        self.search.set(text);
        self.files.panel = None;
        self.files.search(text);
        let want = self.files.set_everywhere(true);
        let want = self.file_want(want);
        match read {
            Some(read) => Want::Many(vec![read, want]),
            None => want,
        }
    }

    /// A drive is to be taken out: nothing of it stays open here.
    fn take_out(&mut self, root: PathBuf) -> files::Want {
        for f in std::iter::once(&mut self.files).chain(&mut self.other) {
            f.leave_drive(&root);
        }
        files::Want::TakeOut(root)
    }

    /// The mouse's middle button: a folder gets a tab beside this one, and a tab
    /// is closed.
    pub fn middle_click(&mut self, hit: Hit) -> Want {
        let is_free = self.page == Page::Files && self.files.ask.is_none() && self.file_menu.is_none() && self.slides.is_none() && !self.shows_shared() && !self.shows_sending();
        if !is_free {
            return Want::Nothing;
        }
        self.menu = None;
        let place = match &hit {
            Hit::Shortcut(path) if searches::text_of(path).is_none() => Some(self.named(path.clone())),
            Hit::Home => Some(files::Place::Home),
            _ => None,
        };
        if let Some(place) = place {
            self.files.open_behind(place);
            return Want::Nothing;
        }
        let is_own = matches!(hit, Hit::File(_));
        let (f, hit) = match (hit, &mut self.other) {
            (Hit::File(hit), _) => (&mut self.files, hit),
            (Hit::Other(hit), Some(other)) => (other, hit),
            _ => return Want::Nothing,
        };
        let want = match hit {
            FileHit::Tab(i) => {
                let want = f.close_tab(i);
                // Another one is in front now, and it is shown without a search.
                if is_own && want != files::Want::Nothing {
                    self.search.clear();
                }
                want
            }
            FileHit::Row(row) => {
                if let Some(place) = f.leads_to(row) {
                    f.open_behind(place);
                }
                files::Want::Nothing
            }
            FileHit::Crumb(place) => {
                f.open_behind(place);
                files::Want::Nothing
            }
            _ => files::Want::Nothing,
        };
        self.file_want(want)
    }

    /// A folder opens when files are held over it for a while: whether this is one,
    /// and what it is.
    pub fn springs(&self, hit: &Hit) -> bool {
        let is_dir = |f: &Files, hit: &FileHit| match hit {
            FileHit::Row(row) => f.leads_to(*row).is_some_and(|p| matches!(p, files::Place::Folder(_))),
            FileHit::Tab(i) => *i != f.at,
            FileHit::Crumb(place) => *place != f.tab().place,
            _ => false,
        };
        match hit {
            Hit::File(h) => is_dir(&self.files, h),
            Hit::Other(h) => self.other.as_ref().is_some_and(|o| is_dir(o, h)),
            Hit::Shortcut(path) => searches::text_of(path).is_none() && self.files.tab().place.path() != Some(path),
            _ => false,
        }
    }

    /// Opens what files were held over long enough.
    pub fn spring_open(&mut self, hit: Hit) -> Want {
        self.drop_on = None;
        self.mods = (false, false);
        match hit {
            Hit::File(FileHit::Row(row)) => self.open_file_row(row),
            Hit::Other(FileHit::Row(row)) => {
                self.swap_panes();
                self.open_file_row(row)
            }
            hit => self.click(hit),
        }
    }

    /// The two folders that are kept the same, side by side.
    fn open_both(&mut self, id: &str) -> Want {
        let Some([a, b]) = self.syncs.iter().find(|s| s.id == id).map(|s| s.paths.clone().map(files::Place::Folder)) else { return Want::Nothing };
        self.search.clear();
        let other = match &mut self.other {
            Some(other) => other.go(b),
            None => {
                self.add_pane(vec![b], 0);
                self.other.as_mut().map_or(files::Want::Nothing, Files::refresh)
            }
        };
        let here = self.files.go(a);
        Want::Many(vec![self.file_want(here), self.file_want(other)])
    }

    /// Changes how something is to be packed.
    fn plan(&mut self, change: impl FnOnce(&mut Plan)) -> Want {
        if let Some(plan) = self.files.ask.as_mut().and_then(|a| a.plan.as_mut()) {
            change(plan);
        }
        Want::Nothing
    }

    /// Changes what pictures are to become.
    fn into(&mut self, change: impl FnOnce(Into) -> Into) -> Want {
        if let Some(ask) = &mut self.files.ask {
            ask.into = ask.into.map(change);
        }
        Want::Nothing
    }

    /// The place a line of the sidebar stands for.
    fn named(&self, path: PathBuf) -> files::Place {
        let title = self.shortcuts.iter().find(|s| s.path == path).map(|s| s.name.clone()).unwrap_or_default();
        files::Place::of(path, &title)
    }

    /// Begins to type into the address: all of it is chosen.
    pub fn type_address(&mut self) {
        if self.page == Page::Files && self.files.ask.is_none() {
            let now = match &self.files.tab().place {
                files::Place::Inside { archive, .. } => archive.display().to_string(),
                place => place.path().map(|p| p.display().to_string()).filter(|p| !p.starts_with("::")).unwrap_or_default(),
            };
            self.searching = false;
            self.address = Some(Field::holding(&now, 2048));
        }
    }

    /// Where an address leads.
    pub fn led(&mut self, leads: Result<Leads, String>) -> Want {
        let place = match leads {
            Ok(Leads::Home) => files::Place::Home,
            Ok(Leads::Folder(p)) => files::Place::Folder(p),
            Ok(Leads::Far(f)) => files::Place::Far(std::sync::Arc::new(f)),
            Ok(Leads::Server(spot, None)) => files::Place::Server(std::sync::Arc::new(*spot)),
            Ok(Leads::Server(spot, Some(word))) => return Want::File(files::Want::SignIn(*spot, word)),
            Ok(Leads::Web(page)) => return Want::File(files::Want::Open(page.into())),
            Ok(Leads::File(file)) => {
                let Some(dir) = file.parent() else { return Want::Nothing };
                let want = self.go_to(files::Place::Folder(dir.into()));
                self.files.seek(&file);
                return want;
            }
            Err(why) => {
                self.file_trouble = Some(why);
                return Want::Nothing;
            }
        };
        self.go_to(place)
    }

    /// Goes to a place in the open tab, from whatever page is shown.
    fn go_to(&mut self, place: files::Place) -> Want {
        self.search.clear();
        self.address = None;
        let want = self.files.go(place);
        // The page reads its open tab when it opens.
        if self.page == Page::Files { self.file_want(want) } else { self.go(Page::Files) }
    }

    /// Takes hold of a scroll bar at `y`; false when `hit` is none.
    pub fn hold(&mut self, hit: &Hit, y: f32) -> bool {
        let Some((bar, scroll)) = self.bar_of(hit) else { return false };
        if self.page == Page::Files {
            self.fit_files();
        }
        let (top, h) = bar.thumb(scroll);
        // Beside the thumb: it comes to the pointer.
        let grip = if (top..top + h).contains(&y) { y - top } else { h / 2.0 };
        self.held = Some((hit.clone(), grip));
        self.pull_bar(y);
        true
    }

    /// Begins to draw a box around files, where the button was pressed.
    pub fn begin_band(&mut self, at: (f32, f32)) -> bool {
        let there = self.page == Page::Files && !self.files.is_home() && self.files.ask.is_none() && self.file_menu.is_none();
        if there {
            self.fit_files();
            let area = files::list_rect(self.panes().0);
            self.files.begin_band((at.0 - area.x, at.1 - area.y + self.files.tab().scroll), self.mods.0 || self.mods.1);
        }
        there
    }

    /// The box goes on to the pointer. Above and below the list that scrolls,
    /// the faster the farther it is.
    fn draw_band(&mut self, at: (f32, f32)) {
        let area = files::list_rect(self.panes().0);
        let beyond = (at.1 - area.bottom()).max(0.0) - (area.y - at.1).max(0.0);
        if beyond != 0.0 {
            self.files.scroll_to(self.files.tab().scroll + beyond.clamp(-MOST_A_STEP, MOST_A_STEP));
        }
        let y = at.1.clamp(area.y, area.bottom());
        self.files.draw_band((at.0 - area.x, y - area.y + self.files.tab().scroll), area.w);
    }

    /// The pointer goes on with the scroll bar, or a box, in its hand.
    pub fn pull(&mut self, at: (f32, f32)) {
        if self.files.has_band() {
            let before = self.picks_now();
            self.draw_band(at);
            return self.tell_pick(before);
        }
        self.pull_bar(at.1);
    }

    fn pull_bar(&mut self, y: f32) {
        let Some((hit, grip)) = self.held.clone() else { return };
        let Some((bar, _)) = self.bar_of(&hit) else { return };
        let to = bar.scroll_at(y - grip);
        match hit {
            Hit::File(_) => self.files.scroll_to(to),
            Hit::Other(_) => self.other.iter_mut().for_each(|o| o.tabs[o.at].scroll = to),
            _ => match self.page {
                Page::Processes => self.scroll = to,
                Page::History => self.past.scroll = to,
                Page::Performance => self.parts_scroll = to,
                page => self.pages.table_mut(page).into_iter().for_each(|t| t.scroll = to),
            },
        }
    }

    pub fn holds(&self) -> bool {
        self.held.is_some() || self.files.has_band()
    }

    pub fn let_go(&mut self) {
        self.files.end_band();
        self.held = None;
    }

    /// The scroll bar in a hit, and how far its list is scrolled now.
    fn bar_of(&self, hit: &Hit) -> Option<(Bar, f32)> {
        match hit {
            Hit::File(FileHit::Scroll(bar)) => Some((*bar, self.files.tab().scroll)),
            Hit::Other(FileHit::Scroll(bar)) => Some((*bar, self.other.as_ref()?.tab().scroll)),
            Hit::Scroll(bar) => Some((*bar, match self.page {
                Page::Processes => self.scroll,
                Page::History => self.past.scroll,
                Page::Performance => self.parts_scroll,
                page => self.pages.table(page)?.scroll,
            })),
            _ => None,
        }
    }

    pub fn show_all_held(&mut self) {
        let apps = self.reading.as_ref().map(|r| r.apps.as_slice()).unwrap_or_default();
        self.pages.show_all_held(apps);
    }

    /// Says who keeps files from being moved or deleted.
    pub fn in_the_way(&mut self, files: &[PathBuf], names: &[String]) {
        let what = match files {
            [one] => format!("“{}”", one.file_name().unwrap_or_default().to_string_lossy()),
            all => super::words::count(all.len(), "file", "files"),
        };
        if !names.is_empty() {
            let verb = if files.len() == 1 { "is" } else { "are" };
            self.file_trouble = Some(format!("{what} {verb} in use by {}. Close it there first; “In use” shows more.", names.join(", ")));
        }
    }

    /// Shows a folder in the explorer, and one file in it if there is one to find.
    pub fn come_to(&mut self, folder: PathBuf, file: Option<&Path>) -> Want {
        let read = self.go(Page::Files);
        self.search.clear();
        // The page reads its open tab, so what these want is done with it.
        self.files.come_to(folder);
        if let Some(file) = file {
            self.files.seek(file);
        }
        read
    }

    /// These folders were measured.
    pub fn measured(&mut self, all: Vec<(PathBuf, Size)>, now_ms: u64) {
        /// As many as anyone looks at; then it begins anew.
        const MOST: usize = 200_000;
        if self.sizes.len() > MOST {
            self.sizes.clear();
        }
        self.sizes.extend(all.into_iter().map(|(path, size)| (path, (size, now_ms.max(OLD + 1)))));
        self.show_sizes();
    }

    /// Something was changed in this folder: it and all it is in have another
    /// size by now. What they had is shown until that is known.
    pub fn sizes_are_old(&mut self, folder: &Path) {
        for f in folder.ancestors() {
            if let Some(s) = self.sizes.get_mut(f) {
                s.1 = OLD;
            }
        }
    }

    /// Puts the sizes that are known into the lists.
    pub fn show_sizes(&mut self) {
        let known = &self.sizes;
        for f in std::iter::once(&mut self.files).chain(&mut self.other) {
            f.set_sizes(|p| known.get(p).map(|s| s.0.bytes));
        }
    }

    /// The folders of the pane with this tab in it that are to be measured:
    /// those that weren't lately.
    pub fn to_measure(&self, tab: u64, now_ms: u64) -> Vec<PathBuf> {
        const LATELY_MS: u64 = 30_000;
        let pane = std::iter::once(&self.files).chain(&self.other).find(|f| f.tab().id == tab);
        let old = |p: &PathBuf| self.sizes.get(p).is_none_or(|s| s.1 == OLD || now_ms.saturating_sub(s.1) > LATELY_MS);
        pane.map(|f| f.to_measure().into_iter().filter(old).collect()).unwrap_or_default()
    }

    fn file_want(&mut self, want: files::Want) -> Want {
        if want == files::Want::Nothing { Want::Nothing } else { Want::File(want) }
    }

    /// A command of the explorer, from a key, a button or the menu.
    pub fn file_cmd(&mut self, cmd: files::Cmd) -> Want {
        if self.asks_to_install() || self.slides.is_some() {
            return Want::Nothing;
        }
        self.file_menu = None;
        self.file_trouble = None;
        self.address = None;
        if self.page != Page::Files || self.files.ask.is_some() || self.shows_shared() || self.shows_sending() {
            return Want::Nothing;
        }
        // Here a file is chosen for another program, and nothing else begun.
        if self.files.pick.is_some() && crate::files::pick::is_out_of_place(cmd) {
            return Want::Nothing;
        }
        if matches!(cmd, files::Cmd::TwoPanes | files::Cmd::OtherPane | files::Cmd::CopyOver | files::Cmd::MoveOver | files::Cmd::Compare | files::Cmd::SyncPanes) {
            return self.both_panes(cmd);
        }
        if cmd == files::Cmd::Slides {
            self.slides = self.files.slides();
            return Want::Nothing;
        }
        self.fit_files();
        let before = self.files.tab().place.clone();
        let picked = self.picks_now();
        let want = match self.files.run(cmd) {
            // Once more takes it out again.
            files::Want::KeepSearch(text, _) => {
                let on = !self.searches.contains(&text);
                files::Want::KeepSearch(text, on)
            }
            want => want,
        };
        // Also when all of them were chosen by a key.
        self.tell_pick(picked);
        if cmd == files::Cmd::Preview {
            self.moves = Some(self.files.preview);
            if self.files.preview && self.panes().2.is_none() {
                self.file_trouble = Some("The preview needs a wider window.".into());
            }
        }
        // In another folder one starts without a search.
        if self.files.tab().place != before || matches!(cmd, files::Cmd::NewTab | files::Cmd::CloseTab | files::Cmd::Reopen) {
            self.search.clear();
        }
        self.file_want(want)
    }

    /// Opens the row a double click was on.
    pub fn open_file_row(&mut self, row: usize) -> Want {
        let want = self.files.open(row);
        if matches!(want, files::Want::Read(..)) {
            self.search.clear();
        }
        self.file_want(want)
    }

    fn shows_sending(&self) -> bool {
        self.sending.as_ref().is_some_and(|s| !s.hidden)
    }

    fn shows_shared(&self) -> bool {
        self.shared.as_ref().is_some_and(|s| !s.hidden)
    }

    fn file_key(&mut self, key: Key) -> Want {
        // It goes on: only its button ends it.
        if self.shows_sending() {
            return if key == Key::Escape { self.click(Hit::HideSending) } else { Want::Nothing };
        }
        if self.shows_shared() {
            return if key == Key::Escape { self.click(Hit::HideShare) } else { Want::Nothing };
        }
        if (self.file_menu.take().is_some() | self.files.panel.take().is_some()) && key == Key::Escape {
            return Want::Nothing;
        }
        if self.files.ask.is_some() {
            return match key {
                // Pressed twice it would write over a file nobody has thought about, or
                // take any server for the right one.
                Key::Enter if matches!(self.files.ask.as_ref().map(|a| &a.what), Some(Asked::Replace(_) | Asked::Trust { .. })) => self.click_file(FileHit::CancelAsk),
                Key::Enter => self.click_file(FileHit::Answer),
                Key::Escape => self.click_file(FileHit::CancelAsk),
                _ => Want::Nothing,
            };
        }
        if let Some(typed) = self.address.take() {
            return if key == Key::Enter { Want::File(files::Want::Address(typed.text)) } else { Want::Nothing };
        }
        if let Some(want) = self.pick_key(key) {
            return want;
        }
        let before = self.picks_now();
        let want = self.list_key(key);
        self.tell_pick(before);
        want
    }

    /// The keys go through the rows.
    fn list_key(&mut self, key: Key) -> Want {
        self.fit_files();
        let (line_h, n) = self.files.line();
        let n = n as isize;
        let page = ((self.files.room / line_h) as isize - 1).max(1) * n;
        let shift = self.mods.1;
        // Going through the rows, one is no longer typing: Ctrl+V is about files.
        self.searching = self.searching && matches!(key, Key::Escape | Key::Left | Key::Right);
        match key {
            Key::Up => self.files.step(-n, shift),
            Key::Down => self.files.step(n, shift),
            Key::Left if n > 1 => self.files.step(-1, shift),
            Key::Right if n > 1 => self.files.step(1, shift),
            Key::PageUp => self.files.step(-page, shift),
            Key::PageDown => self.files.step(page, shift),
            Key::Home => self.files.step(isize::MIN / 2, shift),
            Key::End => self.files.step(isize::MAX / 2, shift),
            Key::Enter => return self.file_cmd(files::Cmd::Open),
            Key::Delete => return self.file_cmd(files::Cmd::Recycle),
            Key::ForceDelete => return self.file_cmd(files::Cmd::Delete),
            Key::Escape if !self.search.text.is_empty() || self.searching => {
                self.search.clear();
                self.searching = false;
                return self.typed();
            }
            Key::Escape => self.files.pick_nothing(),
            Key::Left | Key::Right => {}
        }
        Want::Nothing
    }

    /// The explorer looks for what is typed now.
    fn typed(&mut self) -> Want {
        if self.page != Page::Files {
            return Want::Nothing;
        }
        let typed = self.search.text.clone();
        let want = self.files.search(&typed);
        self.file_want(want)
    }

    /// The box that is typed into: a question's, the address, or the search. The
    /// second: nobody may copy what is in it.
    fn box_now(&mut self) -> Option<(&mut Field, bool)> {
        if self.slides.is_some() || self.asks_to_install() {
            return None;
        }
        let is_covered = self.shows_sending() || self.shows_shared();
        if self.page == Page::Files {
            if let Some(ask) = &mut self.files.ask {
                let secret = ask.is_secret();
                return Some((ask.typed_box(), secret));
            }
            if is_covered {
                return None;
            }
            if let Some(a) = &mut self.address {
                return Some((a, false));
            }
            if let Some(p) = self.files.pick.as_mut().filter(|p| p.typing) {
                return Some((&mut p.name, false));
            }
        }
        self.searching.then_some((&mut self.search, false))
    }

    /// Whether there is a box that what is pasted goes into.
    pub fn takes_text(&mut self) -> bool {
        self.box_now().is_some()
    }

    /// It is the search that is typed into: its keys are about the list too.
    fn is_in_search(&self) -> bool {
        self.searching && !(self.page == Page::Files && (self.files.ask.is_some() || self.address.is_some() || self.files.pick.as_ref().is_some_and(|p| p.typing)))
    }

    pub fn choose_all(&mut self) {
        match self.box_now() {
            Some((field, _)) => field.choose_all(),
            None => self.search.choose_all(),
        }
    }

    /// How full the drives are now, in the sidebar and on Home.
    pub fn set_room(&mut self, now: &[Room]) {
        for s in &mut self.shortcuts {
            if let (Some(drive), Some(r)) = (&mut s.drive, now.iter().find(|r| r.root == s.path)) {
                (drive.free, drive.all) = (r.free, r.all);
            }
        }
    }

    /// The text that is chosen in the box that is typed into, when it may be copied.
    pub fn chosen_text(&mut self) -> Option<String> {
        self.box_now().filter(|(f, secret)| !secret && !f.chosen().is_empty()).map(|(f, _)| f.chosen().to_string())
    }

    /// Whether Ctrl+C is about the text in a box, and not about files.
    pub fn copies_text(&mut self) -> bool {
        let in_search = self.is_in_search();
        self.box_now().is_some_and(|(f, _)| !in_search || !f.chosen().is_empty())
    }

    /// A key that is about the text in a box: it moves the caret, or deletes after
    /// it. None: it is about something else.
    pub fn box_key(&mut self, key: Key) -> Option<Want> {
        if self.menu.is_some() || self.file_menu.is_some() || self.langs {
            return None;
        }
        let ((ctrl, shift), in_search) = (self.mods, self.is_in_search());
        let (field, _) = self.box_now()?;
        // With nothing typed, or only typed, these are about what was found.
        if in_search && (field.text.is_empty() || matches!(key, Key::Delete | Key::ForceDelete) && field.is_only_typed()) {
            return None;
        }
        let to = match key {
            Key::Left if ctrl => Go::WordLeft,
            Key::Left => Go::Left,
            Key::Right if ctrl => Go::WordRight,
            Key::Right => Go::Right,
            Key::Home => Go::Start,
            Key::End => Go::End,
            Key::Delete => return Some(self.erase(ctrl)),
            // Shift+Delete, as in every box of Windows.
            Key::ForceDelete => return Some(Want::Text(Text::Cut)),
            _ => return None,
        };
        field.go(to, shift);
        Some(Want::Nothing)
    }

    /// What is after the caret goes.
    fn erase(&mut self, word: bool) -> Want {
        if self.is_in_search() {
            self.search.erase(word);
            self.settle();
            return self.typed();
        }
        if let (Some(ask), Page::Files) = (&mut self.files.ask, self.page) {
            ask.typed().erase(word);
        } else if let Some(a) = &mut self.address {
            a.erase(word);
        } else if let Some(p) = self.files.pick.as_mut().filter(|p| p.typing) {
            p.erase(word);
        }
        Want::Nothing
    }

    /// Whether this is a box to type into.
    pub fn is_box(hit: &Hit) -> bool {
        matches!(hit, Hit::Search | Hit::File(FileHit::Search | FileHit::Address | FileHit::Box(_)) | Hit::Pick(PickHit::Name))
    }

    /// The mouse is before the letter with this number, in the box that is typed into.
    pub fn point(&mut self, letter: usize, how: Point) {
        let Some((field, _)) = self.box_now() else { return };
        match how {
            Point::Here => field.point(letter, false),
            Point::UpTo => field.point(letter, true),
            Point::Word => field.choose_word(letter),
            Point::Menu if field.is_chosen_at(letter) => {}
            Point::Menu => field.point(letter, false),
        }
    }

    /// A right click on a box: what can be done with its text. `letter`: what the
    /// pointer is on, where that is known.
    pub fn right_click_box(&mut self, hit: Hit, at: (f32, f32), letter: Option<usize>) -> Want {
        let want = self.click(hit);
        if let Some(letter) = letter {
            self.point(letter, Point::Menu);
        }
        let any = self.chosen_text().is_some();
        let full = self.box_now().is_some_and(|(f, _)| !f.text.is_empty());
        let item = |t, label, works| (MenuItem::Text(t), label, works);
        self.menu = Some(Menu { at, items: vec![item(Text::Cut, "Cut", any), item(Text::Copy, "Copy", any), item(Text::Paste, "Paste", true), item(Text::All, "Select all", full)] });
        want
    }

    /// Letters go to the search, wherever one is on the page.
    pub fn insert(&mut self, text: &str) -> Want {
        if self.asks_to_install() {
            return Want::Nothing;
        }
        if let (Some(ask), Page::Files) = (&mut self.files.ask, self.page) {
            ask.typed().insert(text);
            return Want::Nothing;
        }
        if let (Some(a), Page::Files) = (&mut self.address, self.page) {
            a.insert(text);
            return Want::Nothing;
        }
        if let Some(p) = self.files.pick.as_mut().filter(|p| p.typing) {
            p.insert(text);
            return Want::Nothing;
        }
        if self.page == Page::Performance {
            self.page = Page::Processes;
        }
        self.searching = true;
        self.search.insert(text);
        self.scroll = 0.0;
        self.past.scroll = 0.0;
        if let Some(t) = self.pages.table_mut(self.page) {
            t.scroll = 0.0;
        }
        self.settle();
        self.typed()
    }

    pub fn delete(&mut self, word: bool) -> Want {
        if let (Some(ask), Page::Files) = (&mut self.files.ask, self.page) {
            ask.typed().delete(word);
            return Want::Nothing;
        }
        if let (Some(a), Page::Files) = (&mut self.address, self.page) {
            a.delete(word);
            return Want::Nothing;
        }
        if let Some(p) = self.files.pick.as_mut().filter(|p| p.typing) {
            p.delete(word);
            return Want::Nothing;
        }
        // With nothing typed, Backspace leads out of the folder.
        if self.page == Page::Files && self.search.text.is_empty() {
            return self.file_cmd(files::Cmd::Up);
        }
        self.search.delete(word);
        self.settle();
        self.typed()
    }

    /// `windows` were asked to close.
    pub fn asked(&mut self, windows: usize, now_ms: u64) {
        self.ending = self.ending.take().map(|e| Ending::asked(e.target, windows, now_ms));
    }

    /// `ended` processes were ended.
    pub fn forced(&mut self, ended: usize, now_ms: u64) {
        self.ending = self.ending.take().map(|e| Ending::forced(e.target, ended, now_ms));
    }

    /// `turns` of the wheel, up or down.
    /// Another page of the PDF in the preview.
    fn turn_to(&mut self, to: usize) -> Want {
        let Some(Peek { path, pages: Some((at, of)), .. }) = &mut self.peek else { return Want::Nothing };
        if to >= *of || to == *at {
            return Want::Nothing;
        }
        *at = to;
        Want::PeekPage(path.clone(), to)
    }

    /// The wheel over the preview: its lines move, or its pages turn. None: the
    /// pointer is elsewhere.
    pub fn wheel_in_preview(&mut self, turns: f32) -> Option<Want> {
        let (x, y) = self.ptr.at.filter(|_| self.page == Page::Files)?;
        let r = self.panes().2.filter(|r| r.contains(x, y))?;
        let peek = self.peek.as_ref()?;
        if let Some((at, _)) = peek.pages {
            return Some(if turns > 0.0 { at.checked_sub(1).map_or(Want::Nothing, |to| self.turn_to(to)) } else { self.turn_to(at + 1) });
        }
        self.peek_from = (self.peek_from - turns * WHEEL_STEP).clamp(0.0, crate::files::draw::peek_most(r, peek));
        Some(Want::Nothing)
    }

    /// Larger or smaller pictures in the pane that is in use; the list comes
    /// before the smallest.
    pub fn zoom(&mut self, larger: bool) {
        if self.page == Page::Files && self.files.ask.is_none() && self.slides.is_none() {
            (self.menu, self.file_menu) = (None, None);
            self.files.zoom(larger);
            self.fit_files();
        }
    }

    /// Whether a turn of the wheel can come bit by bit: a list does so, but a page
    /// of a PDF is turned or not.
    pub fn rolls(&self) -> bool {
        let over_pages = self.is_over_preview() && self.peek.as_ref().is_some_and(|p| p.pages.is_some());
        self.smooth && self.slides.is_none() && !over_pages
    }

    fn is_over_preview(&self) -> bool {
        self.page == Page::Files && self.ptr.at.zip(self.panes().2).is_some_and(|((x, y), r)| r.contains(x, y))
    }

    /// What the wheel turns now. Once that is something else, the rest of a turn isn't
    /// meant for it.
    pub fn turned(&self) -> Turned {
        Turned { page: self.page, tab: self.files.tab().id, place: self.files.shown().0, in_preview: self.is_over_preview() }
    }

    pub fn wheel(&mut self, turns: f32) {
        if self.slides.is_some() {
            self.click(Hit::Slide(if turns < 0.0 { Slide::Next } else { Slide::Back }));
            return;
        }
        self.menu = None;
        if self.page == Page::Files {
            self.file_menu = None;
            self.fit_files();
            return self.files.wheel(turns * WHEEL_STEP);
        }
        if self.page == Page::History {
            self.past.scroll -= turns * WHEEL_STEP;
            let h = self.past_list().h;
            return self.past.clamp(&self.search.text, h);
        }
        if self.page == Page::Performance {
            self.parts_scroll -= turns * WHEEL_STEP;
            return self.fit_parts();
        }
        let h = self.table_list().h;
        if let Some(t) = self.pages.table_mut(self.page) {
            t.scroll -= turns * WHEEL_STEP;
            return t.clamp(&self.search.text, h);
        }
        self.scroll -= turns * WHEEL_STEP;
        self.clamp();
    }

    /// A right-click at `at` on what `hit` says. With Shift it is Windows' own
    /// menu at once, as it is in Explorer.
    pub fn right_click(&mut self, hit: Option<Hit>, at: (f32, f32)) -> Want {
        let before = self.picks_now();
        let want = self.right_click_itself(hit, at);
        self.tell_pick(before);
        want
    }

    fn right_click_itself(&mut self, hit: Option<Hit>, at: (f32, f32)) -> Want {
        if self.slides.is_some() {
            return Want::Nothing;
        }
        self.menu = None;
        self.file_menu = None;
        if let Some(hit) = hit.as_ref().filter(|h| View::is_box(h)) {
            return self.right_click_box(hit.clone(), at, None);
        }
        if self.page == Page::Files && self.files.ask.is_none() {
            if let Some(Hit::Shortcut(path)) = &hit && searches::text_of(path).is_some() {
                self.menu_place = Some(path.clone());
                self.menu = Some(Menu { at, items: vec![(MenuItem::PlacePin(false), "Take out of the sidebar", true)] });
                return Want::Nothing;
            }
            if let Some(Hit::Shortcut(path)) = hit.as_ref().filter(|_| !self.mods.1) {
                let pinned = self.shortcuts.iter().any(|s| s.path == *path && s.pinned);
                let mut items = vec![(MenuItem::PlaceTab, "Open in a new tab", true)];
                let taken = pinned || path.to_str().is_some_and(|p| crate::files::server::is_address(p) && !p.starts_with("cloud"));
                items.extend(taken.then_some((MenuItem::PlacePin(false), "Take out of the sidebar", true)));
                let is_here = self.named(path.clone()).folder().is_some();
                let goes = self.shortcuts.iter().any(|s| s.path == *path && s.drive.as_ref().is_some_and(|d| d.goes));
                items.extend(goes.then_some((MenuItem::PlaceOut, "Take it out safely", true)));
                items.extend([(MenuItem::PlaceProperties, "Properties", is_here), (MenuItem::PlaceMore, "More options…", is_here)]);
                self.menu_place = Some(path.clone());
                self.menu = Some(Menu { at, items });
                return Want::Nothing;
            }
            if let Some(Hit::File(FileHit::Tab(i)) | Hit::Other(FileHit::Tab(i))) = &hit {
                if matches!(hit, Some(Hit::Other(_))) {
                    self.swap_panes();
                }
                let more = self.files.tabs.len() > 1;
                self.menu = Some(Menu { at, items: vec![(MenuItem::TabOut(*i), "Into a new window", true), (MenuItem::TabClose(*i), "Close tab", more), (MenuItem::TabOthers(*i), "Close the others", more), (MenuItem::TabReopen, "Open the closed tab again", self.files.has_closed())] });
                return Want::Nothing;
            }
            let place = match &hit {
                Some(Hit::Shortcut(path)) => Some(self.named(path.clone())),
                Some(Hit::File(FileHit::Crumb(place))) => Some(place.clone()),
                _ => None,
            };
            if let Some(place) = place {
                return self.file_want(Files::more_of(&place));
            }
        }
        if let Some(Hit::Other(_)) = hit {
            self.swap_panes();
        }
        if self.page == Page::Files {
            match hit {
                Some(Hit::File(FileHit::Row(row)) | Hit::Other(FileHit::Row(row))) if !self.files.is_picked(row) => self.files.pick(row, false, false),
                Some(Hit::File(FileHit::Row(_)) | Hit::Other(FileHit::Row(_))) => {}
                Some(Hit::File(FileHit::Blank) | Hit::Other(FileHit::Blank)) => self.files.pick_nothing(),
                _ => return Want::Nothing,
            }
            if self.mods.1 {
                return self.file_cmd(files::Cmd::More);
            }
            self.file_menu = self.files.ask.is_none().then_some(at);
            self.files.part = None;
            return Want::Nothing;
        }
        if self.page == Page::Processes && matches!(hit, Some(Hit::Sort(_) | Hit::Columns)) {
            self.open_columns(at);
            return Want::Nothing;
        }
        if let Some(Hit::TableRow(key)) = hit {
            self.open_row_menu(key, at);
            return Want::Nothing;
        }
        let Some(Hit::Row(pick)) = hit else { return Want::Nothing };
        // On one of several it is about all of them.
        if !(self.is_chosen_row(&pick) && !self.also.is_empty()) {
            self.pick(Some(pick));
        }
        let items = self.offers();
        self.menu = (!items.is_empty()).then_some(Menu { at, items });
        Want::Nothing
    }

    /// What can be done with the choice, and whether it can be now.
    /// What can be done with a row of a list, or with all that are chosen when
    /// it is one of them: the same as in the bar below, and its path.
    fn open_row_menu(&mut self, key: String, at: (f32, f32)) {
        let typed = self.search.text.clone();
        let Some(t) = self.pages.table_mut(self.page) else { return };
        if !t.is_picked(&key) {
            t.choose(key, (false, false), &typed);
        }
        let rows = t.chosen(&typed);
        let many = rows.len();
        let offers: Vec<(&'static str, Vec<Act>)> = match &rows[..] {
            [row] => {
                let path = row.acts.iter().find_map(|a| if let Act::Show(p) = &a.1 { Some(("Copy path", vec![Act::Copy(p.clone())])) } else { None });
                row.acts.iter().map(|(label, act, _)| (*label, vec![act.clone()])).chain(path).collect()
            }
            _ => super::pages_draw::shared(&rows).into_iter().map(|(label, acts, ..)| (label, acts)).collect(),
        };
        self.pages.sure = None;
        self.searching = false;
        let items: Vec<_> = offers.iter().enumerate().map(|(i, o)| (MenuItem::Act(i), o.0, true)).collect();
        // The rows may be read again while it is open: it does what it says.
        self.menu_acts = offers.into_iter().map(|o| o.1).collect();
        self.menu_rows = many;
        self.menu = (!items.is_empty()).then_some(Menu { at, items });
    }

    fn offers(&self) -> Vec<(MenuItem, &'static str, bool)> {
        if !self.also.is_empty() {
            let can = !self.can_end().is_empty();
            return vec![(MenuItem::End, "End all", can), (MenuItem::Force, "End at once", can), (MenuItem::Tree, "End with all they started", can), (MenuItem::Pause(true), "Pause", can), (MenuItem::Pause(false), "Go on", can)];
        }
        let Some((pick, app)) = self.picked.as_ref().and_then(|p| Some((p, self.app_of(p)?))) else { return Vec::new() };
        let can = self.why_not(pick).is_none();
        let is_paused = match pick {
            Pick::App(_) => app.paused(),
            Pick::Proc(_, id) => app.procs.iter().any(|p| p.id == *id && p.paused),
        };
        let mut offers = vec![
            (MenuItem::End, if matches!(pick, Pick::App(_)) { "End task" } else { "End process" }, can),
            (MenuItem::Force, "End at once", can),
            (MenuItem::Tree, "End with all it started", can),
            (MenuItem::Pause(!is_paused), if is_paused { "Go on" } else { "Pause" }, can && !helps_windows(app)),
            (MenuItem::Details, "What it has open", true),
            (MenuItem::Show, "Show in folder", app.path.is_some()),
            (MenuItem::CopyPath, "Copy path", app.path.is_some()),
            (MenuItem::Online, "Search online", app.path.is_some()),
        ];
        if is_explorer(app) {
            offers.push((MenuItem::Restart, "Restart Explorer", true));
        }
        offers
    }

    fn choose(&mut self, item: MenuItem) -> Want {
        let path = self.picked.as_ref().and_then(|p| self.app_of(p)).and_then(|a| a.path.clone());
        match (item, path) {
            (MenuItem::End, _) => self.end(How::Gently),
            (MenuItem::Force, _) => self.end(How::AtOnce),
            (MenuItem::Tree, _) => self.end(How::WithTree),
            (MenuItem::Details, _) => self.open_details(),
            (MenuItem::Restart, _) => Want::RestartExplorer,
            (MenuItem::Text(what), _) => Want::Text(what),
            (MenuItem::Pause(on), _) => {
                let mut procs: Vec<ProcId> = self.can_end().iter().filter(|p| self.app_of(p).is_some_and(|a| !helps_windows(a))).flat_map(|p| self.procs_of(p)).collect();
                let mut seen = HashSet::new();
                // Windows counts how often one was paused: once is enough.
                let is_so = |id: &ProcId| self.apps().iter().flat_map(|a| &a.procs).any(|p| p.id == *id && p.paused == on);
                procs.retain(|id| seen.insert(*id) && !is_so(id));
                Want::Pause(procs, on)
            }
            (MenuItem::Column(c), _) => {
                let on = !self.columns.contains(&c);
                self.columns = Column::ALL.iter().map(|a| a.0).filter(|a| if *a == c { on } else { self.columns.contains(a) }).collect();
                if self.sort.by == c && !on {
                    self.sort = Sort { by: Column::Name, down: false };
                }
                // One rarely changes only one.
                if let Some(at) = self.menu_at {
                    self.open_columns(at);
                }
                Want::Columns
            }
            (MenuItem::TabOut(i), _) => self.tab_out(i),
            (MenuItem::TabClose(i), _) => {
                self.files.at = i.min(self.files.tabs.len() - 1);
                self.file_cmd(files::Cmd::CloseTab)
            }
            (MenuItem::TabOthers(i), _) => {
                let place = self.files.tabs.get(i).map(|t| t.place.clone());
                self.search.clear();
                self.files.open_tabs(place.into_iter().collect(), 0);
                let want = self.files.refresh();
                self.file_want(want)
            }
            (MenuItem::TabReopen, _) => self.file_cmd(files::Cmd::Reopen),
            (MenuItem::PlaceOut, _) => {
                let Some(root) = self.menu_place.take() else { return Want::Nothing };
                let want = self.take_out(root);
                self.file_want(want)
            }
            (MenuItem::PlacePin(_), _) if let Some(text) = self.menu_place.as_deref().and_then(searches::text_of).map(str::to_string) => {
                self.menu_place = None;
                Want::File(files::Want::KeepSearch(text, false))
            }
            (MenuItem::PlaceTab, _) => {
                let Some(place) = self.menu_place.take().map(|p| self.named(p)) else { return Want::Nothing };
                self.files.run(files::Cmd::NewTab);
                self.go_to(place)
            }
            (MenuItem::PlacePin(on), _) => self.menu_place.take().map_or(Want::Nothing, |p| Want::File(files::Want::Pin(p, on))),
            (MenuItem::PlaceMore, _) => {
                let Some(place) = self.menu_place.take().map(|p| self.named(p)) else { return Want::Nothing };
                self.file_want(Files::more_of(&place))
            }
            (MenuItem::PlaceProperties, _) => {
                let Some(place) = self.menu_place.take().map(|p| self.named(p)) else { return Want::Nothing };
                self.file_want(match Files::more_of(&place) {
                    files::Want::More(about) => files::Want::Properties(about),
                    other => other,
                })
            }
            (MenuItem::Act(i), _) => {
                let mut acts = std::mem::take(&mut self.menu_acts).into_iter().nth(i).unwrap_or_default();
                if acts.len() == 1 { self.act(acts.remove(0)) } else { self.act_on_all(acts) }
            }
            (MenuItem::Show, Some(path)) => Want::Show(path),
            (MenuItem::CopyPath, Some(path)) => Want::Copy(path),
            // Only its name: where it lies on this PC is nobody's business.
            (MenuItem::Online, Some(path)) => Want::Online(Path::new(&path).file_name().unwrap_or_default().to_string_lossy().into_owned()),
            _ => Want::Nothing,
        }
    }

    /// Ends all that is chosen and can be ended: what has a window is asked.
    fn end_all(&mut self, how: How) -> Want {
        let all = self.can_end();
        let Some((first, rest)) = all.split_first() else { return Want::Nothing };
        let procs = |p: &Pick| self.procs_of(p);
        let is_asked = |p: &&Pick| how == How::Gently && self.app_of(p).is_some_and(|a| a.windowed);
        let mut close: Vec<ProcId> = all.iter().filter(is_asked).flat_map(procs).collect();
        let mut force: Vec<ProcId> = all.iter().filter(|p| !is_asked(p)).flat_map(procs).collect();
        if how == How::WithTree {
            force = self.spared(&calc::tree_of(self.apps(), &force));
        }
        // A process and its app may both be chosen.
        let mut seen = HashSet::new();
        close.retain(|id| seen.insert(*id));
        force.retain(|id| seen.insert(*id));
        self.ending = Some(Ending::forced(Target { pick: first.clone(), also: rest.to_vec(), name: String::new() }, 1, 0));
        match (close.is_empty(), force.is_empty()) {
            (true, _) => Want::Force(force),
            (_, true) => Want::Close(close),
            _ => Want::CloseAndForce(close, force),
        }
    }

    fn procs_of(&self, pick: &Pick) -> Vec<ProcId> {
        match (pick, self.app_of(pick)) {
            (Pick::Proc(_, id), Some(_)) => vec![*id],
            (Pick::App(_), Some(app)) => app.procs.iter().map(|p| p.id).collect(),
            (_, None) => Vec::new(),
        }
    }

    /// The program of a process.
    pub fn path_of(&self, id: ProcId) -> Option<String> {
        self.apps().iter().find(|a| a.procs.iter().any(|p| p.id == id)).and_then(|a| a.path.clone())
    }

    /// The program of a process that rules can be made for: none of Windows' own.
    pub fn ruled(&self, id: ProcId) -> Option<String> {
        self.apps().iter().find(|a| !a.protected && a.procs.iter().any(|p| p.id == id)).and_then(|a| a.path.clone())
    }

    /// Lets the user choose the columns.
    fn open_columns(&mut self, at: (f32, f32)) {
        let word = |c: Column| super::draw::COLUMNS.iter().find(|k| k.0 == c).map_or("", |k| k.1);
        self.menu_at = Some(at);
        self.menu = Some(Menu { at, items: Column::ALL.iter().map(|(c, _)| (MenuItem::Column(*c), word(*c), true)).collect() });
    }

    /// Those of the chosen that can be ended.
    pub fn can_end(&self) -> Vec<Pick> {
        self.picks().into_iter().filter(|p| self.app_of(p).is_some() && self.why_not(p).is_none()).collect()
    }

    /// All that is chosen.
    pub fn picks(&self) -> Vec<Pick> {
        self.picked.iter().chain(&self.also).cloned().collect()
    }

    pub fn is_chosen_row(&self, pick: &Pick) -> bool {
        self.picked.as_ref() == Some(pick) || self.also.contains(pick)
    }

    /// A click on a row; with Ctrl it is added or taken away, with Shift all
    /// from the one before to this are chosen.
    fn choose_row(&mut self, pick: Pick) {
        let (ctrl, shift) = self.mods;
        let was = self.picked.clone();
        let (now, also) = match was {
            Some(was) if ctrl => {
                let mut all: Vec<Pick> = self.picks();
                if self.is_chosen_row(&pick) { all.retain(|p| *p != pick) } else { all.push(pick) }
                // The first stays the one the others are counted from.
                let first = all.iter().position(|p| *p == was).unwrap_or(0);
                let now = (!all.is_empty()).then(|| all.remove(first));
                (now, all)
            }
            Some(was) if shift => {
                let all: Vec<Pick> = self.lines().into_iter().filter_map(|l| list::pick_of(self.apps(), l)).collect();
                let at = |p: &Pick| all.iter().position(|a| a == p);
                let also = at(&was).zip(at(&pick)).map(|(a, b)| all[a.min(b)..=a.max(b)].iter().filter(|p| **p != was).cloned().collect()).unwrap_or_default();
                (Some(was), also)
            }
            // Once more on the only one lets go of it.
            // Not while it is asked what is to become of it.
            Some(was) if was == pick && self.also.is_empty() && self.ending.is_none() => (None, Vec::new()),
            _ => (Some(pick), Vec::new()),
        };
        self.pick(now);
        self.also = also;
        if !self.also.is_empty() {
            self.ending = None;
        }
    }

    /// What several rows of a table offer, done for each.
    fn act_on_all(&mut self, acts: Vec<Act>) -> Want {
        let ends: Vec<ProcId> = acts.iter().filter_map(|a| if let Act::End(id) = a { Some(*id) } else { None }).collect();
        if !ends.is_empty() {
            return self.end_these(&ends);
        }
        Want::Many(acts.into_iter().map(|a| self.act(a)).collect())
    }

    /// Ends what is chosen, if it can be ended.
    fn end(&mut self, how: How) -> Want {
        if !self.also.is_empty() && self.page == Page::Processes {
            return self.end_all(how);
        }
        let Some(pick) = self.picked.clone().filter(|p| self.page == Page::Processes && self.why_not(p).is_none()) else { return Want::Nothing };
        let Some(app) = self.app_of(&pick) else { return Want::Nothing };
        let (name, procs) = match &pick {
            Pick::App(_) => (app.name.clone(), app.procs.iter().map(|p| p.id).collect::<Vec<_>>()),
            Pick::Proc(_, id) => (format!("{} ({})", app.name, id.pid), vec![*id]),
        };
        let ask = how == How::Gently && app.windowed;
        let procs = if how == How::WithTree { self.spared(&calc::tree_of(self.apps(), &procs)) } else { procs };
        self.ending = Some(Ending::forced(Target { pick, also: Vec::new(), name }, 1, 0));
        if ask { Want::Close(procs) } else { Want::Force(procs) }
    }

    /// Without those Windows needs.
    fn spared(&self, procs: &[ProcId]) -> Vec<ProcId> {
        let needed: HashSet<ProcId> = self.apps().iter().filter(|a| a.protected).flat_map(|a| &a.procs).map(|p| p.id).collect();
        procs.iter().copied().filter(|p| !needed.contains(p)).collect()
    }

    /// Chooses a row. What was said about another one goes.
    /// This one is meant, whether it was chosen before or not.
    pub fn meant(&mut self, pick: Pick) {
        if self.picked.as_ref() != Some(&pick) || !self.also.is_empty() {
            self.pick(Some(pick));
        }
    }

    fn pick(&mut self, pick: Option<Pick>) {
        if self.ending.as_ref().map(|e| &e.target.pick) != pick.as_ref() {
            self.ending = None;
        }
        self.picked = pick;
        self.also.clear();
        self.searching = false;
        self.settle();
    }

    fn step_to(&mut self, by: isize) {
        if let Some(pick) = list::moved(self.apps(), &self.lines(), self.picked.as_ref(), by) {
            self.pick(Some(pick));
            self.show_picked();
        }
    }

    /// To the first row, or the last.
    fn go_to_end(&mut self, last: bool) {
        let lines = self.lines();
        let mut rows = lines.iter().filter_map(|&l| list::pick_of(self.apps(), l));
        let pick = if last { rows.next_back() } else { rows.next() };
        if pick.is_some() {
            self.pick(pick);
            self.show_picked();
        }
    }

    /// Changes the processors the open process may run on; it needs one.
    fn cores(&self, change: impl Fn(usize) -> usize) -> Want {
        let Some((id, _, Details { cores: Some((own, all)), .. })) = &self.pages.process else { return Want::Nothing };
        match change(*own) & all {
            0 => Want::Nothing,
            now => Want::Cores(*id, now),
        }
    }

    /// Opens or closes the chosen program with the keyboard.
    fn fold(&mut self, open: bool) {
        if self.tree && let Some(Pick::Proc(_, id)) = self.picked.clone() {
            let lines = self.lines();
            let at = lines.iter().position(|l| list::pick_of(self.apps(), *l) == self.picked);
            match at.map(|at| (at, lines[at])) {
                Some((_, Line::Node { inside: 1.., open: is, .. })) if is != open => {
                    if open { self.closed.remove(&id) } else { self.closed.insert(id) };
                }
                Some((_, Line::Node { inside: 1.., .. })) if open => self.step_to(1),
                // To the one that started it.
                Some((at, Line::Node { depth, .. })) if !open => {
                    if let Some(up) = lines[..at].iter().rev().find(|l| matches!(l, Line::Node { depth: d, .. } if *d < depth)) {
                        self.pick(list::pick_of(self.apps(), *up));
                        self.show_picked();
                    }
                }
                _ => {}
            }
            return self.settle();
        }
        match self.picked.clone() {
            Some(Pick::App(key)) if open && !self.open.contains(&key) => {
                if self.app(&key).is_some_and(|a| a.procs.len() > 1) {
                    self.open.insert(key);
                }
            }
            Some(Pick::App(_)) if open => self.step_to(1),
            Some(Pick::App(key)) => {
                self.open.remove(&key);
            }
            Some(Pick::Proc(key, _)) if !open => {
                self.pick(Some(Pick::App(key)));
                self.show_picked();
            }
            _ => {}
        }
        self.settle();
    }

    /// After the list has changed: nothing stays chosen that can't be seen,
    /// and the scrolling stays within it.
    fn settle(&mut self) {
        if !self.also.is_empty() {
            let shown: Vec<Pick> = self.lines().into_iter().filter_map(|l| list::pick_of(self.apps(), l)).collect();
            self.also.retain(|p| shown.contains(p));
            // The others stay chosen when the first is gone.
            if self.picked.as_ref().is_none_or(|p| !shown.contains(p)) && !self.also.is_empty() {
                self.picked = Some(self.also.remove(0));
            }
        }
        if let Some(pick) = self.picked.clone() {
            let lines = self.lines();
            let shown = |p: &Pick| lines.iter().any(|&l| list::pick_of(self.apps(), l).as_ref() == Some(p));
            let program = match &pick {
                Pick::Proc(key, _) => Pick::App(key.clone()),
                Pick::App(_) => pick.clone(),
            };
            let now = [pick, program].into_iter().find(shown);
            if now != self.picked {
                self.ending = None;
                self.menu = None;
                self.picked = now;
            }
        }
        self.clamp();
    }

    /// Scrolls until the chosen row shows, with the heading right above it.
    fn show_picked(&mut self) {
        let lines = self.lines();
        let Some(at) = lines.iter().position(|&l| self.picked.is_some() && list::pick_of(self.apps(), l) == self.picked) else { return };
        let headed = at > 0 && matches!(lines[at - 1], Line::Section { .. });
        let top = height(&lines[..at - usize::from(headed)]);
        let bottom = height(&lines[..=at]);
        self.scroll = self.scroll.min(top).max(bottom - self.list_rect().h);
        self.clamp();
    }

    /// The parts of this PC, in the order they are shown.
    pub fn parts(&self) -> Vec<Part> {
        self.reading.as_ref().map(|r| parts::all(&r.totals)).unwrap_or_default()
    }

    fn turn_part(&mut self, key: Key) {
        let all = self.parts();
        let at = all.iter().position(|m| *m == self.part).unwrap_or(0);
        let to = match key {
            Key::Left | Key::Up => at.saturating_sub(1),
            Key::Right | Key::Down => at + 1,
            _ => at,
        };
        self.part = all.get(to).copied().unwrap_or(self.part);
        // In sight.
        let (top, h) = (to.min(all.len().saturating_sub(1)) as f32 * PART_H, self.parts_list().h);
        self.parts_scroll = self.parts_scroll.min(top).max(top + PART_H - h);
        self.fit_parts();
    }

    /// Where the list of parts goes.
    pub fn parts_list(&self) -> RectF {
        let c = self.content();
        RectF { y: PARTS_TOP, w: if c.w >= 620.0 { 216.0 } else { 150.0 }, h: (self.size.1 - PARTS_TOP - FOOT).max(0.0), ..c }
    }

    fn fit_parts(&mut self) {
        let most = (self.parts().len() as f32 * PART_H - self.parts_list().h).max(0.0);
        self.parts_scroll = self.parts_scroll.clamp(0.0, most);
    }

    /// Keeps the scrolling within the list.
    pub fn clamp(&mut self) {
        let most = (height(&self.lines()) - self.list_rect().h).max(0.0);
        self.scroll = self.scroll.clamp(0.0, most);
    }
}

/// The graphs with one more reading. What this PC doesn't have gets none.
fn grown(graphs: &HashMap<(Part, parts::Line), History>, t: &Totals) -> HashMap<(Part, parts::Line), History> {
    let (now, there) = (parts::lines(t), parts::all(t));
    // Windows stops counting an engine nobody uses; it goes on at nothing.
    let quiet = graphs.keys().filter(|k| matches!(k.1, parts::Line::Engine(_)) && there.contains(&k.0) && !now.iter().any(|n| n.0 == **k)).map(|k| (*k, 0.0));
    now.iter().copied().chain(quiet).map(|(k, v)| (k, graphs.get(&k).cloned().unwrap_or_default().with(v))).collect()
}

/// When a size was found out that has changed since.
const OLD: u64 = 0;

/// Whether typing, the Start menu or the taskbar would stand still with it.
fn helps_windows(app: &AppRow) -> bool {
    const HELPERS: [&str; 9] = ["ctfmon.exe", "textinputhost.exe", "shellexperiencehost.exe", "startmenuexperiencehost.exe", "searchhost.exe", "applicationframehost.exe", "shellhost.exe", "taskhostw.exe", "runtimebroker.exe"];
    app.key.contains(r"\windows\") && app.key.rsplit('\\').next().is_some_and(|n| HELPERS.contains(&n))
}

fn is_explorer(app: &AppRow) -> bool {
    app.protected && app.path.as_deref().is_some_and(|p| p.to_lowercase().ends_with(r"\explorer.exe"))
}

pub fn line_h(l: &Line) -> f32 {
    match l {
        Line::Section { .. } => SECTION_H,
        Line::App(_) => APP_H,
        Line::Proc(..) | Line::Node { .. } => PROC_H,
    }
}

pub fn height(lines: &[Line]) -> f32 {
    lines.iter().map(line_h).sum()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::taskmgr::calc::ProcRow;
    use crate::taskmgr::ending::Step;

    pub fn proc(pid: u32, cpu: f32, mem_mb: u64) -> ProcRow {
        ProcRow { id: ProcId { pid, create_time: 1 }, cpu, mem: mem_mb << 20, ..ProcRow::default() }
    }

    pub fn app(name: &str, windowed: bool, procs: Vec<ProcRow>) -> AppRow {
        AppRow {
            key: format!(r"c:\apps\{}.exe", name.to_lowercase()),
            name: name.into(),
            path: Some(format!(r"C:\Apps\{name}.exe")),
            cpu: procs.iter().map(|p| p.cpu).sum(),
            mem: procs.iter().map(|p| p.mem).sum(),
            io: procs.iter().map(|p| p.io).sum(),
            gpu: procs.iter().map(|p| p.gpu).sum(),
            procs,
            protected: false,
            windowed,
        }
    }

    fn some() -> Vec<AppRow> {
        vec![
            app("Browser", true, vec![proc(2, 2.0, 100), proc(3, 5.0, 300)]),
            app("Notes", true, vec![proc(1, 1.0, 50)]),
            AppRow { protected: true, ..app("Windows", false, vec![proc(4, 9.0, 10)]) },
            app("Service", false, vec![ProcRow { admin: true, ..proc(5, 0.0, 5) }]),
            app("Helper", false, vec![proc(6, 0.0, 1)]),
        ]
    }

    fn key(name: &str) -> String {
        format!(r"c:\apps\{name}.exe")
    }

    fn pick(name: &str) -> Pick {
        Pick::App(key(name))
    }

    fn view() -> View {
        let mut v = View::new(Machine::default());
        v.size = (1000.0, 700.0);
        v.read(Reading { apps: some(), ..Reading::default() }, 0);
        v
    }

    fn id(pid: u32) -> ProcId {
        ProcId { pid, create_time: 1 }
    }

    #[test]
    fn movement_is_switched_and_a_page_is_not_turned_bit_by_bit() {
        let mut v = View::new(Machine::default());
        assert!(!v.smooth && !v.rolls());
        assert_eq!((v.click(Hit::Smooth(true)), v.click(Hit::Smooth(false))), (Want::Smooth(true), Want::Smooth(false)));
        v.smooth = true;
        assert!(v.rolls());
        v.slides = Slides::new(vec!["a.jpg".into()], 0);
        assert!(!v.rolls(), "the wheel shows the next picture");
    }

    #[test]
    fn one_click_ends_a_task_and_an_app_with_a_window_can_still_save() {
        let mut v = view();
        v.click(Hit::Row(pick("browser")));
        assert_eq!(v.click(Hit::End), Want::Close(vec![id(2), id(3)]));
        v.asked(1, 0);
        v.read(Reading { apps: some(), ..Reading::default() }, 5000);
        assert_eq!(v.ending.as_ref().unwrap().step, Step::Staying);
        assert_eq!(v.click(Hit::Force), Want::Force(vec![id(2), id(3)]));
    }

    #[test]
    fn what_has_no_window_is_ended_at_once() {
        let mut v = view();
        v.click(Hit::Row(pick("helper")));
        assert_eq!(v.key(Key::Delete), Want::Force(vec![id(6)]), "nobody to ask");
        v.forced(1, 0);
        assert_eq!(v.ending.as_ref().unwrap().step, Step::Closing { since_ms: 0 });
    }

    #[test]
    fn shift_delete_never_waits() {
        let mut v = view();
        v.click(Hit::Row(pick("notes")));
        assert_eq!(v.key(Key::ForceDelete), Want::Force(vec![id(1)]));
    }

    #[test]
    fn one_process_of_an_app_can_be_ended_alone() {
        let mut v = view();
        v.click(Hit::Fold(key("browser")));
        v.click(Hit::Row(Pick::Proc(key("browser"), id(3))));
        assert_eq!(v.click(Hit::End), Want::Close(vec![id(3)]));
        assert_eq!(v.ending.as_ref().unwrap().target.name, "Browser (3)");
    }

    #[test]
    fn a_tree_goes_with_what_it_started_but_never_with_what_windows_needs() {
        let mut v = view();
        let mut apps = some();
        apps[1].procs[0].parent = 2;
        apps[2].procs[0].parent = 2;
        v.read(Reading { apps, ..Reading::default() }, 0);
        v.right_click(Some(Hit::Row(pick("browser"))), (0.0, 0.0));
        assert_eq!(v.click(Hit::Menu(MenuItem::Tree)), Want::Force(vec![id(2), id(3), id(1)]), "Notes was started by it, and so was one of Windows' own");
    }

    #[test]
    fn what_windows_needs_and_what_an_administrator_runs_cant_be_ended() {
        for (name, admin) in [("windows", false), ("service", true)] {
            let mut v = view();
            v.click(Hit::Row(pick(name)));
            assert!(v.why_not(&pick(name)).is_some());
            assert_eq!(v.needs_admin(&pick(name)), admin);
            assert_eq!((v.click(Hit::End), v.key(Key::Delete), v.click(Hit::Force), v.key(Key::ForceDelete)), (Want::Nothing, Want::Nothing, Want::Nothing, Want::Nothing));
            assert_eq!(v.ending, None);
        }
        assert_eq!(view().why_not(&pick("notes")), None);
    }

    #[test]
    fn choosing_another_row_forgets_what_was_said_about_the_first() {
        let mut v = view();
        v.click(Hit::Row(pick("browser")));
        v.click(Hit::End);
        v.asked(1, 0);
        v.click(Hit::Row(pick("browser")));
        assert!(v.ending.is_some(), "the same row again");
        v.key(Key::Down);
        assert_eq!((v.ending.clone(), v.picked.clone()), (None, Some(pick("notes"))));
    }

    #[test]
    fn what_has_ended_is_no_longer_chosen() {
        let mut v = view();
        v.click(Hit::Row(pick("browser")));
        v.click(Hit::End);
        v.asked(1, 0);
        v.read(Reading { apps: some()[1..].to_vec(), ..Reading::default() }, 1000);
        assert_eq!((v.picked, v.ending), (None, None));
    }

    #[test]
    fn right_opens_a_program_and_left_closes_it() {
        let mut v = view();
        v.click(Hit::Row(pick("browser")));
        v.key(Key::Right);
        assert!(v.open.contains(&key("browser")));
        v.key(Key::Down);
        assert_eq!(v.picked, Some(Pick::Proc(key("browser"), id(3))));
        v.key(Key::Left);
        assert_eq!(v.picked, Some(pick("browser")), "from a process to its program");
        v.key(Key::Left);
        assert!(v.open.is_empty());
        v.click(Hit::Fold(key("browser")));
        assert!(v.open.contains(&key("browser")));
    }

    #[test]
    fn closing_a_program_moves_the_choice_out_of_it() {
        let mut v = view();
        v.click(Hit::Fold(key("browser")));
        v.click(Hit::Row(Pick::Proc(key("browser"), id(3))));
        v.click(Hit::Fold(key("browser")));
        assert_eq!(v.picked, Some(pick("browser")), "never something that can't be seen");
    }

    #[test]
    fn escape_takes_back_one_thing_at_a_time() {
        let mut v = view();
        v.insert("br");
        v.key(Key::Down);
        v.key(Key::Delete);
        v.asked(1, 0);
        v.key(Key::Escape);
        assert_eq!((v.ending.is_some(), v.picked.is_some(), v.search.text.as_str()), (false, true, "br"));
        v.key(Key::Escape);
        assert_eq!((v.picked.is_some(), v.search.text.as_str()), (true, ""));
        v.key(Key::Escape);
        assert_eq!(v.picked, None);
    }

    #[test]
    fn typing_searches_and_a_choice_that_is_filtered_out_goes() {
        let mut v = view();
        v.click(Hit::Row(pick("browser")));
        v.click(Hit::End);
        v.scroll = 50.0;
        v.insert("notes");
        assert_eq!((v.lines().len(), v.scroll), (1, 0.0));
        assert_eq!((v.picked.clone(), v.ending.clone()), (None, None), "never something that can't be seen");
        v.delete(true);
        assert_eq!(v.search.text, "");
        assert!(v.lines().len() > 1);
    }

    #[test]
    fn typing_on_the_other_page_goes_to_the_list() {
        let mut v = view();
        v.click(Hit::Page(Page::Performance));
        assert_eq!(v.page, Page::Performance);
        v.key(Key::Delete);
        v.insert("x");
        assert_eq!((v.page, v.search.text.as_str()), (Page::Processes, "x"));
    }

    #[test]
    fn the_keyboard_ends_nothing_on_the_other_page() {
        let mut v = view();
        v.click(Hit::Row(pick("notes")));
        v.click(Hit::Page(Page::Performance));
        assert_eq!((v.key(Key::Delete), v.key(Key::ForceDelete), v.ending.clone()), (Want::Nothing, Want::Nothing, None));
    }

    #[test]
    fn the_chosen_row_is_scrolled_into_sight() {
        let mut v = view();
        let apps: Vec<AppRow> = (0..100).map(|i| app(&format!("App{i:02}"), true, vec![proc(100 + i, 0.0, 1000 - u64::from(i))])).collect();
        v.read(Reading { apps, ..Reading::default() }, 0);
        v.key(Key::Home);
        assert_eq!(v.picked, Some(pick("app00")), "with nothing chosen before");
        v.key(Key::End);
        assert_eq!(v.picked, Some(pick("app99")));
        let end = height(&v.lines()) - v.list_rect().h;
        assert!((v.scroll - end).abs() < 0.1, "{} of {end}", v.scroll);
        v.key(Key::Home);
        assert_eq!((v.picked.clone(), v.scroll), (Some(pick("app00")), 0.0), "with the heading above it");
        v.key(Key::PageDown);
        let Some(Pick::App(k)) = &v.picked else { panic!() };
        assert!(k.contains("app1"), "about a page further: {k}");
    }

    #[test]
    fn a_list_that_gets_shorter_is_never_scrolled_past_its_end() {
        let mut v = view();
        v.wheel(-100.0);
        assert_eq!(v.scroll, 0.0, "it all fits");
        v.size.1 = 250.0;
        v.wheel(-100.0);
        assert!(v.scroll > 0.0);
        v.read(Reading { apps: some()[..1].to_vec(), ..Reading::default() }, 0);
        assert_eq!(v.scroll, 0.0);
    }

    #[test]
    fn a_right_click_chooses_the_row_and_offers_what_can_be_done() {
        let mut v = view();
        v.right_click(None, (5.0, 5.0));
        assert_eq!(v.menu, None, "nothing there");
        v.right_click(Some(Hit::Row(pick("notes"))), (300.0, 200.0));
        let menu = v.menu.clone().unwrap();
        assert_eq!((v.picked.clone(), menu.at), (Some(pick("notes")), (300.0, 200.0)));
        assert_eq!(menu.items.iter().map(|(i, _, on)| (*i, *on)).collect::<Vec<_>>(), [(MenuItem::End, true), (MenuItem::Force, true), (MenuItem::Tree, true), (MenuItem::Pause(true), true), (MenuItem::Details, true), (MenuItem::Show, true), (MenuItem::CopyPath, true), (MenuItem::Online, true)]);
        assert_eq!(v.click(Hit::Menu(MenuItem::Show)), Want::Show(r"C:\Apps\Notes.exe".into()));
        assert_eq!(v.menu, None, "it closes with the click");
        v.right_click(Some(Hit::Row(pick("notes"))), (300.0, 200.0));
        assert_eq!(v.click(Hit::Menu(MenuItem::CopyPath)), Want::Copy(r"C:\Apps\Notes.exe".into()));
        v.right_click(Some(Hit::Row(pick("notes"))), (300.0, 200.0));
        assert_eq!(v.click(Hit::Menu(MenuItem::Online)), Want::Online("Notes.exe".into()), "its name, and not where it is");
        assert_eq!(v.click(Hit::Menu(MenuItem::End)), Want::Close(vec![id(1)]));
        v.right_click(Some(Hit::Row(pick("windows"))), (300.0, 200.0));
        assert!(!v.menu.as_ref().unwrap().items[0].2);
        v.click(Hit::Menu(MenuItem::End));
        assert_eq!(v.ending, None);
    }

    #[test]
    fn what_is_chosen_is_let_go_by_a_second_click_or_one_beside_it() {
        use super::super::startup::{Entry, Place as Starts};
        let mut v = view();
        let row = || Hit::Row(pick("notes"));
        v.click(row());
        assert_eq!(v.picked, Some(pick("notes")));
        v.click(row());
        assert_eq!(v.picked, None, "once more");
        v.click(row());
        v.click(Hit::Blank);
        assert_eq!(v.picked, None, "beside it");
        // The second click of a double click means the row.
        v.meant(pick("notes"));
        assert_eq!(v.picked, Some(pick("notes")));
        // One of several is chosen alone first.
        v.mods = (true, false);
        v.click(Hit::Row(pick("browser")));
        v.mods = (false, false);
        v.click(row());
        assert_eq!((v.picked.clone(), v.also.len()), (Some(pick("notes")), 0));
        v.click(Hit::Page(Page::Startup));
        let entry = |name: &str| Entry { place: Starts::Mine, name: name.into(), command: r"C:\x.exe".into(), on: true };
        v.set_startup(&[entry("Chat"), entry("Sync")]);
        let chat = || "Mine Chat".to_string();
        let picked = |v: &View| v.pages.startup.is_picked("Mine Chat");
        v.click(Hit::TableRow(chat()));
        assert!(picked(&v));
        // A right click never lets go of it.
        v.right_click(Some(Hit::TableRow(chat())), (5.0, 5.0));
        assert!(picked(&v) && v.menu.is_some());
        v.click(Hit::CloseMenu);
        v.click(Hit::TableRow(chat()));
        assert!(!picked(&v));
        v.click(Hit::TableRow(chat()));
        v.click(Hit::Blank);
        assert!(!picked(&v));
    }

    #[test]
    fn who_has_signed_a_program_is_asked_once_and_then_said() {
        use super::super::startup::{Entry, Place as Starts};
        let mut v = view();
        assert!(v.unknown_signers().is_empty(), "nothing is chosen");
        v.click(Hit::Row(pick("notes")));
        let path = r"C:\Apps\Notes.exe".to_string();
        assert_eq!(v.unknown_signers(), [path.clone()]);
        let notes = |v: &View| v.about_app(v.apps().iter().find(|a| a.path.as_deref() == Some(r"C:\Apps\Notes.exe")).unwrap());
        assert_eq!(notes(&v), path);
        v.signed(path.clone(), Signed::By("Notes Ltd".into()));
        assert!(v.unknown_signers().is_empty());
        assert_eq!(crate::lang::tr(&notes(&v)), format!("Signed by Notes Ltd · {path}"));
        v.signed(path.clone(), Signed::Unknown);
        assert_eq!(notes(&v), path, "nothing is said where nothing is known");
        v.click(Hit::Page(Page::Startup));
        v.set_startup(&[Entry { place: Starts::Mine, name: "Chat".into(), command: r"C:\Chat.exe".into(), on: true }, Entry { place: Starts::Mine, name: "Notes".into(), command: path, on: true }]);
        assert_eq!(v.unknown_signers(), [r"C:\Apps\Notes.exe", r"C:\Chat.exe"], "a file may be another one the next time");
    }

    #[test]
    fn a_right_click_in_a_list_offers_what_can_be_done_with_its_rows() {
        use super::super::startup::{Entry, Place as Starts};
        let entry = |name: &str, on| Entry { place: Starts::Mine, name: name.into(), command: r#""C:\Apps\x.exe" -q"#.into(), on };
        let (chat, sync) = ("Mine Chat".to_string(), "Mine Sync".to_string());
        let mut v = view();
        v.click(Hit::Page(Page::Startup));
        v.pages.set_startup(&[entry("Chat", true), entry("Sync", true), entry("Old", false)], &Default::default());
        let labels = |v: &View| v.menu.as_ref().map(|m| m.items.iter().map(|i| i.1).collect::<Vec<_>>());
        v.right_click(Some(Hit::TableRow(chat.clone())), (300.0, 200.0));
        assert_eq!(labels(&v), Some(vec!["Switch off", "Show in folder", "Copy path"]));
        assert!(v.pages.startup.is_picked(&chat));
        // Read again meanwhile, and it is off by now: the menu does what it says.
        v.pages.set_startup(&[entry("Chat", false), entry("Sync", true), entry("Old", false)], &Default::default());
        assert_eq!((v.click(Hit::Menu(MenuItem::Act(0))), v.menu.is_some()), (Want::Startup { place: Starts::Mine, name: "Chat".into(), on: false }, false));
        v.right_click(Some(Hit::TableRow(chat.clone())), (300.0, 200.0));
        assert_eq!((labels(&v).unwrap()[0], v.click(Hit::Menu(MenuItem::Act(2)))), ("Switch on", Want::Copy(r"C:\Apps\x.exe".into())));
        // On one of several it is about all of them; on another only about that one.
        v.pages.set_startup(&[entry("Chat", true), entry("Sync", true), entry("Old", false)], &Default::default());
        assert!(v.pages.startup.is_picked(&chat));
        v.mods = (true, false);
        v.click(Hit::TableRow(sync.clone()));
        v.mods = (false, false);
        v.right_click(Some(Hit::TableRow(sync.clone())), (300.0, 200.0));
        assert_eq!(labels(&v), Some(vec!["Switch off"]));
        assert!(matches!(v.click(Hit::Menu(MenuItem::Act(0))), Want::Many(all) if all.len() == 2));
        v.right_click(Some(Hit::TableRow("Mine Old".into())), (300.0, 200.0));
        assert_eq!((labels(&v).unwrap()[0], v.pages.startup.is_picked(&chat)), ("Switch on", false));
        v.right_click(Some(Hit::TableSort(0)), (300.0, 200.0));
        assert_eq!(v.menu, None, "nothing can be done with a heading");
    }

    #[test]
    fn a_menu_goes_with_escape_or_a_click_beside_it_and_changes_nothing() {
        let mut v = view();
        for close in [true, false] {
            v.right_click(Some(Hit::Row(pick("notes"))), (300.0, 200.0));
            if close { v.click(Hit::CloseMenu) } else { v.key(Key::Escape) };
            assert_eq!((v.menu.is_some(), v.picked.clone()), (false, Some(pick("notes"))));
        }
        v.right_click(Some(Hit::Row(pick("notes"))), (300.0, 200.0));
        v.read(Reading { apps: some()[..1].to_vec(), ..Reading::default() }, 0);
        assert_eq!(v.menu, None, "its app has ended");
    }

    #[test]
    fn typing_on_the_history_page_searches_there() {
        let mut v = view();
        v.click(Hit::Page(Page::History));
        v.insert("x");
        assert_eq!((v.page, v.search.text.as_str()), (Page::History, "x"));
        v.key(Key::Escape);
        assert_eq!(v.search.text, "");
    }

    #[test]
    fn a_page_is_read_when_it_opens_and_starts_without_a_search() {
        let mut v = view();
        v.insert("note");
        assert_eq!(v.click(Hit::Page(Page::Connections)), Want::Read(Page::Connections));
        assert_eq!(v.search.text, "");
        assert_eq!(v.click(Hit::Page(Page::InUse)), Want::Read(Page::InUse), "all that is held");
    }

    #[test]
    fn enter_opens_what_a_process_holds_and_escape_goes_back() {
        let mut v = view();
        v.click(Hit::Row(pick("browser")));
        assert_eq!(v.key(Key::Enter), Want::Read(Page::Details));
        assert_eq!((v.page, v.pages.process.as_ref().unwrap().0), (Page::Details, id(2)));
        v.key(Key::Escape);
        assert_eq!((v.page, v.picked.clone()), (Page::Processes, Some(pick("browser"))));
    }

    #[test]
    fn show_process_leads_to_its_row() {
        let mut v = view();
        v.click(Hit::Page(Page::Connections));
        v.click(Hit::Act(Act::Goto(3)));
        assert_eq!((v.page, v.picked.clone()), (Page::Processes, Some(Pick::Proc(key("browser"), id(3)))));
        v.click(Hit::Act(Act::Goto(1)));
        assert_eq!(v.picked, Some(pick("notes")));
        // The first one is gone: the next one is as good.
        v.click(Hit::Page(Page::InUse));
        v.click(Hit::Act(Act::GotoAny(vec![12345, 1])));
        assert_eq!((v.page, v.picked.clone()), (Page::Processes, Some(pick("notes"))));
        // None of them is there any more: that is said, and the list read again.
        v.click(Hit::Page(Page::InUse));
        for act in [Act::Goto(12345), Act::GotoAny(vec![12345, 12346]), Act::End(id(12345)), Act::EndAll(vec![id(12345), id(12346)])] {
            v.pages.trouble = None;
            assert_eq!((v.click(Hit::Act(act)), v.page), (Want::Read(Page::InUse), Page::InUse));
            assert_eq!(v.pages.trouble.as_deref(), Some("That process has ended already."));
        }
        assert_eq!(v.click(Hit::Act(Act::EndAll(vec![id(1), id(12345), id(3)]))), Want::Force(vec![id(1), id(3)]));
        assert_eq!(v.pages.trouble, None);
    }

    #[test]
    fn letters_and_backspace_on_the_files_page_go_where_they_should() {
        let mut v = view();
        assert_eq!(v.click(Hit::Page(Page::Files)), Want::Read(Page::Files));
        v.files = Files::new(r"C:\Work".into());
        v.insert("al");
        assert_eq!((v.files.typed.as_str(), v.page), ("al", Page::Files));
        v.delete(true);
        assert_eq!(v.files.typed, "");
        assert!(matches!(v.delete(false), Want::File(files::Want::Read(..))), "nothing typed: up");
        v.file_cmd(files::Cmd::NewFolder);
        v.insert("!");
        assert_eq!((v.files.ask.as_ref().unwrap().field.text.as_str(), v.search.text.as_str()), ("!", ""), "into the question");
        assert_eq!(v.file_cmd(files::Cmd::Recycle), Want::Nothing, "not while something is asked");
        assert!(matches!(v.key(Key::Enter), Want::File(files::Want::Do(_))));
    }

    #[test]
    fn two_panes_work_beside_each_other() {
        let mut v = view();
        v.click(Hit::Page(Page::Files));
        v.files = Files::new(r"C:\Left".into());
        let read = |v: &mut View, names: &[&str]| {
            let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
            v.files.read(id, &place, Ok(crate::files::view::tests::listing(names)));
        };
        read(&mut v, &["a.txt"]);
        assert!(matches!(v.file_cmd(files::Cmd::TwoPanes), Want::File(files::Want::Read(..))));
        let (left, other, _) = v.panes();
        assert!(left.right() < other.unwrap().x);
        let ids = (v.files.tab().id, v.other.as_ref().unwrap().tab().id);
        assert_ne!(ids.0, ids.1);
        // A click in the other one makes it the one in use, where it is.
        v.click(Hit::Other(FileHit::Crumb(files::Place::Folder(r"C:\".into()))));
        assert_eq!((v.files.tab().id, v.right, v.panes().0), (ids.1, true, other.unwrap()));
        v.file_cmd(files::Cmd::OtherPane);
        v.click(Hit::File(FileHit::Row(0)));
        assert_eq!(v.file_cmd(files::Cmd::CopyOver), Want::File(files::Want::Do(Op::Copy { files: vec![r"C:\Left\a.txt".into()], to: r"C:\".into() })));
        v.file_cmd(files::Cmd::TwoPanes);
        assert!(v.other.is_none() && v.panes().1.is_none());
    }

    #[test]
    fn a_dropped_file_goes_into_the_folder_under_the_pointer() {
        let mut v = view();
        v.click(Hit::Page(Page::Files));
        v.files = Files::new(r"C:\Left".into());
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &place, Ok(crate::files::view::tests::listing(&["Sub/", "a.txt"])));
        let on = |hit| v.drop_folder(Some(&Hit::File(hit)));
        assert_eq!((on(FileHit::Row(0)), on(FileHit::Row(1)), on(FileHit::Blank)), (Some(r"C:\Left\Sub".into()), Some(r"C:\Left".into()), Some(r"C:\Left".into())));
        assert_eq!(v.drop_folder(Some(&Hit::Shortcut(r"D:\".into()))), Some(r"D:\".into()));
        assert_eq!((v.drop_folder(None), on(FileHit::Search)), (None, None));
    }

    fn in_work(names: &[&str]) -> View {
        let mut v = View::new(Machine::default());
        v.page = Page::Files;
        v.files = Files::new(r"C:\Work".into());
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &place, Ok(crate::files::view::tests::listing(names)));
        v
    }

    fn with_keys(v: &mut View, mods: (bool, bool), keys: &[Key]) {
        v.mods = mods;
        for k in keys {
            assert_eq!(v.key(*k), Want::Nothing);
        }
        v.mods = (false, false);
    }

    #[test]
    fn a_file_is_renamed_in_the_middle_of_its_name() {
        let mut v = in_work(&["Old/", "Hoday 2026.txt"]);
        v.click(Hit::File(FileHit::Row(1)));
        v.file_cmd(files::Cmd::Rename);
        assert_eq!(v.chosen_text().as_deref(), Some("Hoday 2026"), "its ending stays as it is");
        with_keys(&mut v, (false, false), &[Key::Home, Key::Right, Key::Right]);
        v.insert("li");
        with_keys(&mut v, (true, false), &[Key::Right]);
        with_keys(&mut v, (true, true), &[Key::Right]);
        assert_eq!(v.chosen_text().as_deref(), Some("2026"));
        v.key(Key::Delete);
        v.insert("2027");
        assert_eq!(v.key(Key::Enter), Want::File(files::Want::Do(Op::Rename(vec![(r"C:\Work\Hoday 2026.txt".into(), "Holiday 2027.txt".into())]))));
        // A folder has no ending.
        v.click(Hit::File(FileHit::Row(0)));
        v.file_cmd(files::Cmd::Rename);
        assert_eq!(v.chosen_text().as_deref(), Some("Old"));
        // What was wrong is still said while the caret moves, and not once it is changed.
        v.files.ask.as_mut().unwrap().trouble = Some("There is one already.".into());
        v.key(Key::Left);
        assert!(v.files.ask.as_ref().unwrap().trouble.is_some());
        v.insert("x");
        assert!(v.files.ask.as_ref().unwrap().trouble.is_none());
    }

    #[test]
    fn an_address_can_be_copied_changed_and_pasted_over() {
        let mut v = in_work(&["a.txt"]);
        v.click(Hit::File(FileHit::Address));
        assert!(v.copies_text() && v.takes_text());
        assert_eq!(v.chosen_text().as_deref(), Some(r"C:\Work"));
        // Once more on it puts the caret there, and all of it is still there.
        v.click(Hit::File(FileHit::Address));
        v.point(3, Point::Here);
        v.point(7, Point::UpTo);
        assert_eq!(v.chosen_text().as_deref(), Some("Work"));
        // A right click leaves what is chosen, and offers what can be done with it.
        let menu = |v: &View| v.menu.as_ref().unwrap().items.iter().map(|i| (i.1, i.2)).collect::<Vec<_>>();
        v.right_click_box(Hit::File(FileHit::Address), (300.0, 60.0), Some(4));
        assert_eq!(menu(&v), [("Cut", true), ("Copy", true), ("Paste", true), ("Select all", true)]);
        assert_eq!(v.click(Hit::Menu(MenuItem::Text(Text::Copy))), Want::Text(Text::Copy));
        assert_eq!((v.chosen_text().as_deref(), v.menu.is_some()), (Some("Work"), false), "the box is still open");
        v.right_click_box(Hit::File(FileHit::Address), (300.0, 60.0), Some(1));
        assert_eq!(menu(&v)[..2], [("Cut", false), ("Copy", false)], "nothing is chosen there");
        v.click(Hit::CloseMenu);
        v.choose_all();
        v.insert(r"D:\Films");
        assert_eq!(v.key(Key::Enter), Want::File(files::Want::Address(r"D:\Films".into())));
        // Beside the names of the way a right click opens it, with all of it chosen.
        v.right_click(Some(Hit::File(FileHit::Address)), (300.0, 60.0));
        assert_eq!((v.chosen_text().as_deref(), menu(&v)[1]), (Some(r"C:\Work"), ("Copy", true)));
    }

    #[test]
    fn a_password_cant_be_copied() {
        let mut v = in_work(&[]);
        v.files.ask = Some(crate::files::view::Ask::of(Asked::Password { archive: r"C:\a.zip".into(), dir: r"C:\a".into(), only: None, frees: false }));
        v.insert("secret");
        v.choose_all();
        assert_eq!((v.chosen_text(), v.copies_text()), (None, true), "and no files instead of it");
        v.right_click_box(Hit::File(FileHit::Box(false)), (0.0, 0.0), None);
        assert!(!v.menu.as_ref().unwrap().items[1].2);
    }

    #[test]
    fn in_the_search_the_keys_are_about_its_text_only_where_one_has_gone_into_it() {
        let mut v = in_work(&["ab.txt", "abc.txt"]);
        v.click(Hit::File(FileHit::Row(0)));
        v.insert("abx");
        // Typed only: Delete is about the file that is chosen, as it always was.
        v.delete(false);
        assert!(v.box_key(Key::Delete).is_none());
        with_keys(&mut v, (false, false), &[Key::Left]);
        v.key(Key::Delete);
        assert_eq!((v.search.text.as_str(), v.files.typed.as_str()), ("a", "a"), "it looks for what is left");
        for _ in 0..3 {
            assert_eq!(v.box_key(Key::Delete), Some(v.typed()), "at its end it deletes no file");
        }
        // Into the rows, and it is about them again.
        v.key(Key::Down);
        assert!(!v.searching && v.box_key(Key::Delete).is_none());
    }

    #[test]
    fn going_through_the_processes_one_is_no_longer_typing() {
        let mut v = view();
        v.insert("o");
        assert!(v.box_key(Key::Left).is_some());
        v.key(Key::Down);
        assert!(!v.searching && v.box_key(Key::Right).is_none(), "the arrows open and close an app");
        v.insert("t");
        assert!(v.searching);
    }

    #[test]
    fn whoever_opens_a_folder_ticks_nothing() {
        let mut v = in_work(&["Game/", "Old/", "a.txt", "b.txt"]);
        let ticks = |v: &View| (0..v.files.rows()).filter(|r| v.files.is_ticked(*r)).collect::<Vec<_>>();
        let row = |n| Hit::File(FileHit::Row(n));
        let tick = |n| Hit::File(FileHit::Tick(n));
        // The first of two clicks chooses it, and nothing more.
        v.click(row(0));
        assert!(v.files.is_picked(0) && ticks(&v).is_empty() && !v.files.all_ticked());
        // Into it and back out: it is where one was, and still without a tick. Also
        // when something was ticked before.
        for ticked in [false, true] {
            if ticked {
                v.click(tick(2));
                v.click(tick(3));
            }
            for (names, goes) in [(&["x.txt"][..], true), (&["Game/", "Old/", "a.txt", "b.txt"], false)] {
                if goes { v.open_file_row(0) } else { v.file_cmd(files::Cmd::Up) };
                let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
                v.files.read(id, &place, Ok(crate::files::view::tests::listing(names)));
            }
            assert!(v.files.is_picked(0) && ticks(&v).is_empty());
        }
        // What is ticked then is that alone: the folder one came from isn't among it.
        v.click(tick(2));
        assert_eq!((ticks(&v), v.files.chosen()), (vec![2], vec![PathBuf::from(r"C:\Work\a.txt")]));
        v.click(tick(3));
        assert_eq!(ticks(&v), [2, 3]);
        v.click(tick(2));
        assert_eq!(ticks(&v), [3], "the last one keeps its tick");
        // A click on the box of what was only clicked ticks it, and once more takes it away.
        v.click(row(1));
        v.click(tick(1));
        assert_eq!(ticks(&v), [1]);
        v.click(tick(1));
        assert!(v.files.tab().picked.is_empty());
        // With Ctrl it is as everywhere: one more.
        v.click(row(2));
        v.mods = (true, false);
        v.click(row(3));
        v.mods = (false, false);
        assert_eq!(ticks(&v), [2, 3]);
        v.click(Hit::File(FileHit::TickAll));
        assert!(v.files.all_ticked());
        v.click(row(2));
        assert!(ticks(&v).is_empty());
    }

    #[test]
    fn how_full_a_drive_is_follows_what_happens_on_it() {
        use crate::files::draw::Drive;
        let mut v = in_work(&["a.txt"]);
        let drive = |name: &str, free: u64| Shortcut { name: name.into(), path: format!("{name}\\").into(), glyph: ' ', drive: Some(Drive { label: "Data".into(), free, all: 100, ..Drive::default() }), pinned: false };
        let folder = Shortcut { name: "Work".into(), path: r"C:\Work".into(), glyph: ' ', drive: None, pinned: true };
        v.shortcuts = vec![folder.clone(), drive("C:", 10), drive("D:", 20)];
        v.set_room(&[Room { root: r"D:\".into(), free: 70, all: 100 }, Room { root: r"X:\".into(), free: 1, all: 2 }]);
        assert_eq!(v.shortcuts, [folder, drive("C:", 10), drive("D:", 70)], "only that one, and it keeps its name");
    }

    #[test]
    fn hidden_files_have_their_button() {
        let mut v = in_work(&["a.txt"]);
        assert!(!v.files.hidden);
        v.click(Hit::File(FileHit::Cmd(files::Cmd::Hidden)));
        assert!(v.files.hidden);
    }

    #[test]
    fn an_address_is_typed_and_leads_there() {
        let mut v = View::new(Machine::default());
        v.page = Page::Files;
        v.files = Files::new(r"C:\Work".into());
        v.click(Hit::File(FileHit::Address));
        assert_eq!(v.address.as_ref().map(|a| (a.text.as_str(), a.chosen())), Some((r"C:\Work", r"C:\Work")));
        v.insert(r"D:\Fil");
        v.delete(false);
        assert_eq!(v.key(Key::Enter), Want::File(files::Want::Address(r"D:\Fi".into())));
        assert!(v.address.is_none() && v.search.text.is_empty());
        assert_eq!((v.led(Err("no".into())), v.file_trouble.take()), (Want::Nothing, Some("no".to_string())));
        assert!(matches!(v.led(Ok(Leads::File(r"D:\Films\a.mp4".into()))), Want::File(files::Want::Read(_, files::Place::Folder(p))) if p == Path::new(r"D:\Films")));
        v.type_address();
        assert_eq!((v.key(Key::Escape), v.address.is_none()), (Want::Nothing, true));
        v.type_address();
        v.click(Hit::File(FileHit::Blank));
        assert!(v.address.is_none(), "one clicked elsewhere");
    }

    #[test]
    fn two_panes_are_compared_and_what_is_new_is_chosen() {
        let list = |all: &[&str]| Ok(crate::files::view::tests::listing(all));
        let mut v = View::new(Machine::default());
        v.page = Page::Files;
        v.files = Files::new(r"C:\Work".into());
        let read = |v: &mut View, right: bool, names: &[&str]| {
            let f = if right { v.other.as_mut().unwrap() } else { &mut v.files };
            let (id, place) = (f.tab().id, f.tab().place.clone());
            f.read(id, &place, list(names));
        };
        read(&mut v, false, &["a.txt", "b.txt", "both/", "mine/"]);
        assert!(matches!(v.file_cmd(files::Cmd::Compare), Want::File(files::Want::Read(..))) && v.other.is_some() && v.comparing);
        read(&mut v, true, &["a.txt", "b.txt", "both/", "mine/"]);
        assert_eq!((v.compare(), v.files.marks.is_none()), (None, true), "the same folder twice");
        v.other.as_mut().unwrap().go(files::Place::Folder(r"D:\Copy".into()));
        assert!(v.compare().is_none(), "not read yet");
        read(&mut v, true, &["b.txt", "both/", "theirs"]);
        let pair = (PathBuf::from(r"C:\Work"), PathBuf::from(r"D:\Copy"));
        assert_eq!(v.compare(), Some((vec!["both".to_string()], pair.clone())));
        assert_eq!((v.files.mark("A.TXT"), v.files.mark("b.txt"), v.files.mark("both")), (Some(Mark::Only), Some(Mark::Same), Some(Mark::Looking)));
        v.compared(&(pair.1.clone(), PathBuf::from("else")), &[("both".into(), true)]);
        assert_eq!(v.files.mark("both"), Some(Mark::Looking), "about others");
        v.compared(&pair, &[("both".into(), false)]);
        v.file_cmd(files::Cmd::PickNews);
        assert_eq!(v.files.tab().picked.iter().map(String::as_str).collect::<Vec<_>>(), ["a.txt", "both", "mine"]);
        assert_eq!(v.other.as_ref().unwrap().mark("theirs"), Some(Mark::Only));
        v.file_cmd(files::Cmd::Compare);
        assert_eq!((v.compare(), v.files.marks.is_none()), (None, true));
    }

    #[test]
    fn pictures_are_converted_after_a_question() {
        use crate::files::convert::Format;
        let mut v = View::new(Machine::default());
        v.page = Page::Files;
        v.files = Files::new(r"C:\Work".into());
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &place, Ok(crate::files::view::tests::listing(&["a.jpg", "b.txt"])));
        v.files.pick(1, false, false);
        v.file_cmd(files::Cmd::Convert);
        assert!(v.files.ask.is_none(), "no picture");
        v.files.pick(0, false, false);
        v.file_cmd(files::Cmd::Convert);
        v.click(Hit::File(FileHit::Format(Format::Png)));
        v.click(Hit::File(FileHit::Side(Some(800))));
        assert_eq!(v.click(Hit::File(FileHit::Answer)), Want::File(files::Want::Convert { files: vec![r"C:\Work\a.jpg".into()], into: Into { format: Format::Png, size: Some(800) } }));

        // Films and sound have formats of their own, and not each size goes with each.
        v.files.read(id, &place, Ok(crate::files::view::tests::listing(&["a.jpg", "b.mkv", "c.mp4", "d.wav"])));
        v.files.pick(1, false, false);
        v.files.pick(2, false, true);
        v.file_cmd(files::Cmd::Convert);
        v.click(Hit::File(FileHit::Side(Some(1280))));
        v.click(Hit::File(FileHit::Format(Format::Hevc)));
        assert_eq!(v.files.ask.as_ref().unwrap().into, Some(Into { format: Format::Hevc, size: Some(1280) }));
        v.click(Hit::File(FileHit::Format(Format::Mp3)));
        assert_eq!(v.click(Hit::File(FileHit::Answer)), Want::File(files::Want::Convert { files: vec![r"C:\Work\b.mkv".into(), r"C:\Work\c.mp4".into()], into: Into { format: Format::Mp3, size: None } }));
        v.files.pick(0, false, false);
        v.files.pick(3, true, false);
        v.file_cmd(files::Cmd::Convert);
        assert!(v.files.ask.is_none(), "a picture and a sound have nothing in common");
    }

    #[test]
    fn a_folder_that_was_measured_lately_is_known_at_once() {
        let mut v = View::new(Machine::default());
        v.page = Page::Files;
        v.files = Files::new(r"C:\Work".into());
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        let list = || Ok(crate::files::view::tests::listing(&["a/", "b/"]));
        v.files.read(id, &place, list());
        v.click(Hit::File(FileHit::Cmd(files::Cmd::Sizes)));
        let (a, b) = (PathBuf::from(r"C:\Work\a"), PathBuf::from(r"C:\Work\b"));
        assert_eq!(v.to_measure(id, 0), [a.clone(), b.clone()]);
        let size = |bytes| Size { bytes, ..Size::default() };
        v.measured(vec![(a.clone(), size(5))], 1_000);
        assert_eq!((v.to_measure(id, 2_000), v.files.measured()), (vec![b.clone()], Some((5, 5, true))));
        v.measured(vec![(b.clone(), size(7))], 2_000);
        // Read again, it has the sizes it had.
        v.files.read(id, &place, list());
        v.show_sizes();
        assert_eq!((v.files.measured(), v.to_measure(id, 3_000)), (Some((12, 7, false)), vec![]));
        assert_eq!(v.to_measure(id, 31_500), [a], "after a while it is looked again");
        assert!(v.to_measure(id + 9, 0).is_empty());
        // Deleted deep inside: known to be old, and still shown.
        v.sizes_are_old(&b.join("deep").join("er"));
        assert_eq!((v.to_measure(id, 3_000), v.files.measured()), (vec![b], Some((12, 7, false))));
        assert!(matches!(v.click(Hit::File(FileHit::Fills(r"E:\".into()))), Want::File(files::Want::Read(..))));
    }

    /// The explorer in `C:\Work` with these in it.
    fn at_work(names: &[&str]) -> View {
        let mut v = View::new(Machine::default());
        (v.page, v.role) = (Page::Files, Role::Files);
        v.files = Files::new(r"C:\Work".into());
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &place, Ok(crate::files::view::tests::listing(names)));
        v
    }

    fn tabs(v: &View) -> (Vec<files::Place>, usize) {
        (v.files.tabs.iter().map(|t| t.place.clone()).collect(), v.files.at)
    }

    #[test]
    fn the_middle_button_makes_tabs_and_closes_them_and_they_come_back() {
        let folder = |p: &str| files::Place::Folder(p.into());
        let mut v = at_work(&["in/", "a.txt", "b.zip"]);
        let row = |v: &View, name: &str| (0..v.files.rows()).find(|r| v.files.entry(*r).is_some_and(|e| e.0 == name)).unwrap();
        let (dir, text) = (row(&v, "in"), row(&v, "a.txt"));
        // Beside this one, which stays in front.
        assert_eq!(v.middle_click(Hit::File(FileHit::Row(dir))), Want::Nothing);
        v.middle_click(Hit::Shortcut(r"E:\".into()));
        v.middle_click(Hit::File(FileHit::Row(text)));
        assert_eq!(tabs(&v), (vec![folder(r"C:\Work"), folder(r"E:\"), folder(r"C:\Work\in")], 0));
        assert_eq!(v.middle_click(Hit::File(FileHit::Tab(1))), Want::Nothing, "one behind goes, and nothing else changes");
        assert!(matches!(v.middle_click(Hit::File(FileHit::Tab(0))), Want::File(files::Want::Read(_, p)) if p == folder(r"C:\Work\in")));
        assert_eq!(v.middle_click(Hit::File(FileHit::Tab(0))), Want::Nothing, "the last one stays");
        // The last that went is the first that comes back, to where it was.
        assert!(matches!(v.file_cmd(files::Cmd::Reopen), Want::File(files::Want::Read(..))));
        assert_eq!(tabs(&v), (vec![folder(r"C:\Work"), folder(r"C:\Work\in")], 0));
        v.right_click(Some(Hit::File(FileHit::Tab(0))), (5.0, 5.0));
        v.click(Hit::Menu(MenuItem::TabReopen));
        assert_eq!(tabs(&v), (vec![folder(r"C:\Work"), folder(r"E:\"), folder(r"C:\Work\in")], 1));
        assert_eq!(v.file_cmd(files::Cmd::Reopen), Want::Nothing);
        // Under a question nothing happens.
        v.files.ask = Some(crate::files::view::Ask::of(Asked::NewFolder(r"C:\Work".into())));
        v.middle_click(Hit::File(FileHit::Tab(0)));
        assert_eq!(v.files.tabs.len(), 3);
    }

    #[test]
    fn the_right_click_menu_opens_part_by_part_where_it_is() {
        use crate::files::menu::Part;
        let mut v = at_work(&["a.jpg", "b.txt"]);
        v.right_click(Some(Hit::File(FileHit::Row(0))), (40.0, 50.0));
        v.click(Hit::File(FileHit::Part(Some(Part::Pictures))));
        assert_eq!((v.file_menu, v.files.part), (Some((40.0, 50.0)), Some(Part::Pictures)));
        v.click(Hit::File(FileHit::Part(None)));
        assert_eq!((v.file_menu, v.files.part), (Some((40.0, 50.0)), None));
        v.click(Hit::File(FileHit::Part(Some(Part::Tools))));
        assert_eq!(v.click(Hit::File(FileHit::Cmd(files::Cmd::CopyName))), Want::File(files::Want::CopyText("a.jpg".into())));
        assert_eq!(v.file_menu, None);
        v.right_click(Some(Hit::File(FileHit::Row(1))), (40.0, 50.0));
        assert_eq!(v.files.part, None, "it begins with all of it");
    }

    #[test]
    fn files_go_to_a_folder_that_is_shown_or_to_another_one() {
        use crate::files::ops::Way;
        let mut v = at_work(&["a.jpg", "b.txt"]);
        v.files.pick(0, false, false);
        let a = || vec![PathBuf::from(r"C:\Work\a.jpg")];
        v.file_cmd(files::Cmd::MoveTo);
        assert_eq!(v.click(Hit::File(FileHit::Into(r"D:\Films".into()))), Want::File(files::Want::Do(Op::Move { files: a(), to: r"D:\Films".into() })));
        assert!(v.files.ask.is_none());
        v.file_cmd(files::Cmd::MakeLink);
        assert_eq!(v.click(Hit::File(FileHit::Answer)), Want::File(files::Want::ChooseTo { files: a(), way: Way::Link }));
        // One more beside it, and a new folder with it.
        assert_eq!(v.file_cmd(files::Cmd::Duplicate), Want::File(files::Want::Do(Op::Copy { files: a(), to: r"C:\Work".into() })));
        v.file_cmd(files::Cmd::Gather);
        v.insert("Trip");
        assert_eq!(v.click(Hit::File(FileHit::Answer)), Want::File(files::Want::Do(Op::Gather { dir: r"C:\Work".into(), name: "Trip".into(), files: a() })));
        v.file_cmd(files::Cmd::Invert);
        assert_eq!(v.files.chosen(), [PathBuf::from(r"C:\Work\b.txt")]);
    }

    #[test]
    fn a_checksum_is_waited_for_and_can_be_copied() {
        let mut v = at_work(&["a.iso"]);
        let file = PathBuf::from(r"C:\Work\a.iso");
        v.files.pick(0, false, false);
        assert_eq!(v.file_cmd(files::Cmd::Checksum), Want::File(files::Want::Sum(file.clone())));
        assert_eq!(v.click(Hit::File(FileHit::Answer)), Want::Nothing, "it isn't there yet");
        assert_eq!(v.click(Hit::File(FileHit::CancelAsk)), Want::File(files::Want::NoSum), "only that is stopped, whatever else goes on");
        v.file_cmd(files::Cmd::Checksum);
        v.files.set_sum(Path::new(r"C:\Work\other.iso"), Ok("0".into()));
        v.files.set_sum(&file, Ok("ab12".into()));
        assert_eq!(v.click(Hit::File(FileHit::Answer)), Want::File(files::Want::CopyText("ab12".into())));
        // That was all: a late answer opens nothing.
        v.files.set_sum(&file, Ok("ab12".into()));
        assert!(v.files.ask.is_none());
    }

    #[test]
    fn a_search_is_kept_in_the_sidebar_and_found_again_there() {
        let mut v = at_work(&["a.txt"]);
        v.search.set("*.pdf");
        v.files.search("*.pdf");
        let keep = |on| Want::File(files::Want::KeepSearch("*.pdf".into(), on));
        assert_eq!(v.file_cmd(files::Cmd::KeepSearch), keep(true));
        v.searches = vec!["*.pdf".into()];
        assert_eq!(v.file_cmd(files::Cmd::KeepSearch), keep(false), "once more takes it out");
        let hit = || Hit::Shortcut(searches::path_of("*.pdf"));
        v.search.clear();
        v.files.search("");
        assert_eq!(v.click(hit()), Want::File(files::Want::Find("*.pdf".into())));
        assert_eq!((v.search.text.as_str(), v.files.everywhere), ("*.pdf", true));
        // It is no folder: nothing can be put there, and it gets no tab.
        assert_eq!(v.drop_folder(Some(&hit())), None);
        assert!(!v.springs(&hit()));
        v.middle_click(hit());
        assert_eq!(v.files.tabs.len(), 1);
        v.right_click(Some(hit()), (5.0, 5.0));
        assert_eq!(v.click(Hit::Menu(MenuItem::PlacePin(false))), keep(false));
    }

    #[test]
    fn a_drive_that_is_taken_out_is_left_first() {
        use crate::files::draw::Drive;
        let mut v = at_work(&["a.txt"]);
        let drive = |goes| Some(Drive { goes, ..Drive::default() });
        let place = |name: &str, goes| Shortcut { name: name.into(), path: format!(r"{name}\").into(), glyph: ' ', drive: drive(goes), pinned: false };
        v.shortcuts = vec![place("C:", false), place("E:", true)];
        v.middle_click(Hit::Shortcut(r"E:\".into()));
        v.right_click(Some(Hit::Shortcut(r"C:\".into())), (5.0, 5.0));
        assert!(!v.menu.as_ref().unwrap().items.iter().any(|i| i.0 == MenuItem::PlaceOut), "not the one Windows is on");
        v.right_click(Some(Hit::Shortcut(r"E:\".into())), (5.0, 5.0));
        assert_eq!(v.click(Hit::Menu(MenuItem::PlaceOut)), Want::File(files::Want::TakeOut(r"E:\".into())));
        assert_eq!(tabs(&v), (vec![files::Place::Folder(r"C:\Work".into()), files::Place::Home], 0));
        assert_eq!(v.click(Hit::File(FileHit::TakeOut(r"E:\".into()))), Want::File(files::Want::TakeOut(r"E:\".into())));
    }

    #[test]
    fn the_bin_is_emptied_only_after_a_yes() {
        let mut v = at_work(&[]);
        v.bin = Some((5 << 20, 3));
        assert_eq!(v.click(Hit::File(FileHit::Bin)), Want::Nothing);
        assert_eq!(v.files.ask.as_ref().map(|a| a.what.clone()), Some(Asked::EmptyBin { bytes: 5 << 20, things: 3 }));
        assert_eq!(v.key(Key::Escape), Want::Nothing);
        v.click(Hit::File(FileHit::Bin));
        assert_eq!(v.click(Hit::File(FileHit::Answer)), Want::File(files::Want::EmptyBin));
    }

    #[test]
    fn pictures_fill_the_screen_until_they_are_sent_away() {
        let mut v = at_work(&["a.jpg", "b.txt", "c.png", "d/"]);
        v.files.pick((0..4).find(|r| v.files.entry(*r).is_some_and(|e| e.0 == "c.png")).unwrap(), false, false);
        v.file_cmd(files::Cmd::Slides);
        let now = |v: &View| v.slides.as_ref().map(|s| s.now().to_path_buf());
        assert_eq!(now(&v), Some(r"C:\Work\c.png".into()), "it begins with the one that is chosen");
        v.key(Key::Right);
        assert_eq!(now(&v), Some(r"C:\Work\a.jpg".into()));
        v.wheel(1.0);
        assert_eq!(now(&v), Some(r"C:\Work\c.png".into()));
        // What lies behind it hears nothing.
        assert_eq!((v.file_cmd(files::Cmd::Recycle), v.key(Key::Delete)), (Want::Nothing, Want::Nothing));
        v.key(Key::Escape);
        assert_eq!(v.slides, None);
        v = at_work(&["b.txt"]);
        v.file_cmd(files::Cmd::Slides);
        assert_eq!(v.slides, None);
    }

    #[test]
    fn a_folder_opens_when_files_are_held_over_it() {
        let mut v = at_work(&["in/", "a.txt"]);
        let row = |v: &View, name: &str| (0..v.files.rows()).find(|r| v.files.entry(*r).is_some_and(|e| e.0 == name)).unwrap();
        let (dir, text) = (Hit::File(FileHit::Row(row(&v, "in"))), Hit::File(FileHit::Row(row(&v, "a.txt"))));
        assert!(v.springs(&dir) && !v.springs(&text) && !v.springs(&Hit::File(FileHit::Tab(0))) && v.springs(&Hit::Shortcut(r"E:\".into())));
        assert!(matches!(v.spring_open(dir), Want::File(files::Want::Read(_, files::Place::Folder(p))) if p == Path::new(r"C:\Work\in")));
        assert!(!v.springs(&Hit::Shortcut(r"C:\Work\in".into())), "it is open already");
    }

    #[test]
    fn pictures_get_larger_and_smaller_with_the_list_before_the_smallest() {
        let mut v = at_work(&["a.jpg"]);
        let now = |v: &View| (v.files.is_grid(), v.files.style().size);
        let mut seen = vec![now(&v)];
        for _ in 0..5 {
            v.zoom(true);
            seen.push(now(&v));
        }
        assert_eq!((seen[0].0, seen[1], seen[4], seen[5]), (false, (true, -1), (true, 2), (true, 2)));
        (0..4).for_each(|_| v.zoom(false));
        assert!(!v.files.is_grid());
        v.click(Hit::File(FileHit::Size(1)));
        assert_eq!(v.files.style().size, 1);
    }

    #[test]
    fn what_was_opened_lately_is_on_home() {
        let mut v = at_work(&[]);
        v.recent = Recent { files: vec![r"D:\Texts\letter.txt".into()], folders: vec![] };
        assert_eq!(v.click(Hit::File(FileHit::Recent(r"D:\Texts\letter.txt".into()))), Want::File(files::Want::Open(r"D:\Texts\letter.txt".into())));
        assert!(matches!(v.click(Hit::File(FileHit::RecentPlace(r"D:\Texts\letter.txt".into()))), Want::File(files::Want::Read(_, files::Place::Folder(p))) if p == Path::new(r"D:\Texts")));
        assert_eq!((v.click(Hit::File(FileHit::Forget)), v.recent.clone()), (Want::File(files::Want::Forget), Recent::default()));
    }

    #[test]
    fn windows_own_menu_is_about_what_is_under_the_pointer() {
        use crate::files::more::About;
        let mut v = View::new(Machine::default());
        v.page = Page::Files;
        v.files = Files::new(r"C:\Work".into());
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &place, Ok(crate::files::view::tests::listing(&["a.txt", "b.txt"])));
        let more = |about| Want::File(files::Want::More(about));
        v.right_click(Some(Hit::File(FileHit::Row(0))), (5.0, 5.0));
        assert_eq!(v.click(Hit::File(FileHit::Cmd(files::Cmd::More))), more(About::These(vec![r"C:\Work\a.txt".into()])));
        v.right_click(Some(Hit::File(FileHit::Blank)), (5.0, 5.0));
        assert_eq!(v.click(Hit::File(FileHit::Cmd(files::Cmd::More))), more(About::Space(r"C:\Work".into())));
        // A drive in the sidebar has a short menu, with Windows' own at its end.
        v.right_click(Some(Hit::Shortcut(r"E:\".into())), (5.0, 5.0));
        assert_eq!(v.click(Hit::Menu(MenuItem::PlaceMore)), more(About::These(vec![r"E:\".into()])));
        assert_eq!(v.right_click(Some(Hit::File(FileHit::Crumb(files::Place::Home))), (5.0, 5.0)), Want::Nothing);
        v.right_click(Some(Hit::Shortcut(r"E:\".into())), (5.0, 5.0));
        let properties = |about| Want::File(files::Want::Properties(about));
        assert_eq!(v.click(Hit::Menu(MenuItem::PlaceProperties)), properties(About::These(vec![r"E:\".into()])));
        // Of what is chosen; with nothing chosen, of the folder itself.
        v.right_click(Some(Hit::File(FileHit::Row(0))), (5.0, 5.0));
        assert_eq!(v.click(Hit::File(FileHit::Cmd(files::Cmd::Properties))), properties(About::These(vec![r"C:\Work\a.txt".into()])));
        v.right_click(Some(Hit::File(FileHit::Blank)), (5.0, 5.0));
        assert_eq!(v.click(Hit::File(FileHit::Cmd(files::Cmd::Properties))), properties(About::These(vec![r"C:\Work".into()])));
        // With Shift there is no detour.
        v.mods = (false, true);
        assert_eq!(v.right_click(Some(Hit::Shortcut(r"E:\".into())), (5.0, 5.0)), more(About::These(vec![r"E:\".into()])));
        assert_eq!((v.right_click(Some(Hit::File(FileHit::Row(1))), (5.0, 5.0)), v.file_menu), (more(About::These(vec![r"C:\Work\b.txt".into()])), None));
    }

    #[test]
    fn a_right_click_in_the_explorer_keeps_what_is_chosen() {
        let mut v = view();
        v.click(Hit::Page(Page::Files));
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &place, Ok(crate::files::view::tests::listing(&["a", "b", "c"])));
        v.click(Hit::File(FileHit::Row(0)));
        v.mods = (true, false);
        v.click(Hit::File(FileHit::Row(1)));
        v.mods = (false, false);
        v.right_click(Some(Hit::File(FileHit::Row(1))), (5.0, 5.0));
        assert_eq!((v.files.tab().picked.len(), v.file_menu), (2, Some((5.0, 5.0))));
        v.right_click(Some(Hit::File(FileHit::Row(2))), (5.0, 5.0));
        assert_eq!(v.files.tab().picked.len(), 1);
        v.key(Key::Escape);
        assert_eq!((v.file_menu, v.files.tab().picked.len()), (None, 1));
    }

    #[test]
    fn the_tree_is_opened_and_closed_with_the_keyboard() {
        use super::super::calc::ProcRow;
        let by = |pid, parent| ProcRow { parent, ..proc(pid, 0.0, 9) };
        let mut v = View::new(Machine::default());
        v.size = (1000.0, 700.0);
        v.read(Reading { apps: vec![app("Shell", true, vec![by(1, 0), by(4, 2)]), app("Browser", true, vec![by(2, 1)])], ..Default::default() }, 0);
        v.click(Hit::Tree(true));
        assert_eq!(v.lines().len(), 3);
        let pid = |v: &View| match &v.picked { Some(Pick::Proc(_, id)) => id.pid, _ => 0 };
        v.key(Key::Home);
        v.key(Key::Left);
        assert_eq!((v.lines().len(), pid(&v)), (1, 1));
        v.key(Key::Right);
        v.key(Key::Right);
        assert_eq!((v.lines().len(), pid(&v)), (3, 2));
        v.key(Key::Down);
        v.key(Key::Left);
        assert_eq!(pid(&v), 2, "back to the one that started it");
        // Looked for, it is found by its program.
        v.insert("bro");
        assert!(v.lines().iter().all(|l| !matches!(l, Line::Node { .. })));
    }

    #[test]
    fn a_process_keeps_at_least_one_processor() {
        let mut v = View::new(Machine::default());
        assert_eq!(v.click(Hit::Core(0)), Want::Nothing);
        let id = ProcId { pid: 7, create_time: 1 };
        v.pages.process = Some((id, "x".into(), Details { cores: Some((0b0010, 0b1111)), ..Details::default() }));
        assert_eq!((v.click(Hit::Core(0)), v.click(Hit::Core(1)), v.click(Hit::AllCores)), (Want::Cores(id, 0b0011), Want::Nothing, Want::Cores(id, 0b1111)));
        v.size = (1000.0, 700.0);
        v.page = Page::Details;
        assert!(v.table_list().y > DETAILS_TOP);
    }

    #[test]
    fn a_missing_explorer_is_noticed_and_can_be_started() {
        let mut v = View::new(Machine::default());
        assert!(v.explorer_runs(), "nobody knows yet");
        let explorer = AppRow { protected: true, path: Some(r"C:\Windows\Explorer.EXE".into()), ..app("Windows Explorer", true, vec![proc(50, 0.0, 9)]) };
        // One of the same name elsewhere is only a program.
        let other = AppRow { path: Some(r"D:\x\explorer.exe".into()), ..app("Other", false, vec![proc(51, 0.0, 1)]) };
        v.read(Reading { apps: vec![explorer.clone(), other.clone()], ..Default::default() }, 0);
        assert!(v.explorer_runs());
        v.right_click(Some(Hit::Row(Pick::App(v.apps()[0].key.clone()))), (9.0, 9.0));
        assert!(v.menu.as_ref().unwrap().items.iter().any(|i| i.0 == MenuItem::Restart));
        assert_eq!(v.click(Hit::Menu(MenuItem::Restart)), Want::RestartExplorer);
        v.right_click(Some(Hit::Row(Pick::App(v.apps()[1].key.clone()))), (9.0, 9.0));
        assert!(!v.menu.as_ref().unwrap().items.iter().any(|i| i.0 == MenuItem::Restart));
        v.read(Reading { apps: vec![other], ..Default::default() }, 0);
        assert!(!v.explorer_runs());
        assert_eq!((v.click(Hit::StartExplorer), v.click(Hit::RunTask)), (Want::RestartExplorer, Want::RunTask));
    }

    #[test]
    fn who_is_in_the_way_is_named() {
        let mut v = view();
        v.in_the_way(&[r"E:\Work".into()], &[]);
        assert_eq!(v.file_trouble, None, "nobody is known");
        v.in_the_way(&[r"E:\Work".into()], &["Editor".into(), "Terminal".into()]);
        assert!(v.file_trouble.unwrap().starts_with("“Work” is in use by Editor, Terminal."));
    }

    #[test]
    fn a_scroll_bar_can_be_pulled() {
        let mut v = view();
        v.click(Hit::Page(Page::Files));
        v.files = Files::new(r"C:\Many".into());
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        let names: Vec<String> = (0..500).map(|i| format!("{i:03}")).collect();
        v.files.read(id, &place, Ok(crate::files::view::tests::listing(&names.iter().map(String::as_str).collect::<Vec<_>>())));
        let area = files::list_rect(v.panes().0);
        let bar = Bar { area, all: 500.0 * 30.0 };
        let (end, h) = (bar.all - area.h, bar.thumb(0.0).1);
        let near = |v: &View, to: f32| (v.files.tab().scroll - to).abs() < 1.0;
        let hit = Hit::File(FileHit::Scroll(bar));
        assert!(!v.hold(&Hit::Search, area.y) && !v.holds());
        // Taken at the thumb it doesn't jump, and then goes with the pointer.
        assert!(v.hold(&hit, area.y + 10.0) && v.holds());
        assert_eq!(v.files.tab().scroll, 0.0);
        v.pull((0.0, area.y + 10.0 + (area.h - h) / 2.0));
        assert!(near(&v, end / 2.0), "{}", v.files.tab().scroll);
        v.pull((0.0, 9000.0));
        assert!(near(&v, end));
        v.let_go();
        v.pull((0.0, area.y));
        assert!(near(&v, end), "it was let go");
        // Beside the thumb: it comes to the pointer.
        v.hold(&hit, area.y + area.h / 2.0);
        assert!(near(&v, end / 2.0));
    }

    #[test]
    fn who_holds_a_file_is_named_as_soon_as_the_processes_are_known() {
        let mut v = View::new(Machine::default());
        let file = PathBuf::from(r"C:\Work\a.txt");
        v.click(Hit::Page(Page::InUse));
        v.pages.ask(file.clone());
        let apps = some();
        let (name, pid) = (apps[0].name.clone(), apps[0].procs[0].id.pid);
        // The window was opened for this: nothing was measured yet.
        v.pages.set_holders(&file, [(pid, vec![file.clone()])].into(), super::super::holding::Looked::Apps, &[]);
        let shown = |v: &View| v.pages.holders.rows[0].cells[0].text.clone();
        assert!(shown(&v).starts_with("Process"));
        v.read(Reading { apps, ..Default::default() }, 0);
        assert_eq!(shown(&v), name);
        // And so is all that is held, when it came first.
        let mut v = View::new(Machine::default());
        v.click(Hit::Page(Page::InUse));
        v.pages.set_all_held(vec![super::super::holding::Held { id: some()[0].procs[0].id, path: r"D:\Work".into(), what: super::super::holding::What::Folder }], 0);
        v.show_all_held();
        assert!(v.pages.holders.rows.is_empty());
        v.read(Reading { apps: some(), ..Default::default() }, 0);
        assert_eq!(v.pages.holders.rows.len(), 1);
    }

    #[test]
    fn a_process_is_paused_and_goes_on_from_the_menu() {
        let mut v = View::new(Machine::default());
        let ids = |n: u32| ProcId { pid: n, create_time: 1 };
        let still = |pid| ProcRow { paused: true, ..proc(pid, 0.0, 1) };
        let apps = vec![app("Mail", true, vec![proc(1, 0.0, 9), proc(2, 0.0, 9)]), app("Sync", false, vec![still(3)]), AppRow { protected: true, ..app("Windows", false, vec![proc(4, 0.0, 5)]) }];
        v.read(Reading { apps: apps.clone(), ..Default::default() }, 0);
        let row = |i: usize| Some(Hit::Row(Pick::App(apps[i].key.clone())));
        let offered = |v: &View, item: MenuItem| v.menu.as_ref().and_then(|m| m.items.iter().find(|i| i.0 == item).map(|i| i.2));
        v.right_click(row(0), (5.0, 5.0));
        assert_eq!(offered(&v, MenuItem::Pause(true)), Some(true));
        assert_eq!(v.click(Hit::Menu(MenuItem::Pause(true))), Want::Pause(vec![ids(1), ids(2)], true));
        v.right_click(row(1), (5.0, 5.0));
        assert_eq!(v.click(Hit::Menu(MenuItem::Pause(false))), Want::Pause(vec![ids(3)], false));
        v.right_click(row(2), (5.0, 5.0));
        assert_eq!(offered(&v, MenuItem::Pause(true)), Some(false), "Windows needs it");
        // One of its processes stands still already, and what types for all isn't paused.
        let half = app("Half", true, vec![still(5), proc(6, 0.0, 1)]);
        let typing = AppRow { key: r"c:\windows\systemapps\x\textinputhost.exe".into(), ..app("Typing", false, vec![proc(7, 0.0, 1)]) };
        v.read(Reading { apps: vec![half.clone(), typing.clone()], ..Default::default() }, 0);
        v.right_click(Some(Hit::Row(Pick::App(half.key))), (5.0, 5.0));
        assert_eq!(v.click(Hit::Menu(MenuItem::Pause(true))), Want::Pause(vec![ids(6)], true));
        v.right_click(Some(Hit::Row(Pick::App(typing.key))), (5.0, 5.0));
        assert_eq!(offered(&v, MenuItem::Pause(true)), Some(false));
    }

    #[test]
    fn the_columns_are_chosen_and_one_that_goes_isnt_sorted_by() {
        let mut v = view();
        v.click(Hit::Columns);
        assert_eq!(v.click(Hit::Menu(MenuItem::Column(Column::Handles))), Want::Columns);
        assert!(v.menu.is_some(), "one more can be chosen");
        assert_eq!(v.columns, [Column::Cpu, Column::Memory, Column::Io, Column::Gpu, Column::Handles]);
        v.click(Hit::Sort(Column::Io));
        v.right_click(Some(Hit::Sort(Column::Io)), (5.0, 5.0));
        v.click(Hit::Menu(MenuItem::Column(Column::Io)));
        assert_eq!((v.columns.len(), v.sort.by), (4, Column::Name));
    }

    #[test]
    fn a_pinned_folder_is_taken_out_of_the_sidebar_there() {
        let mut v = view();
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v.shortcuts = [("Work", true), ("Music", false)].map(|(n, pinned)| Shortcut { name: n.into(), path: format!(r"C:\{n}").into(), glyph: ' ', drive: None, pinned }).into();
        let hit = |n: &str| Some(Hit::Shortcut(format!(r"C:\{n}").into()));
        v.right_click(hit("Music"), (5.0, 5.0));
        assert!(!v.menu.as_ref().unwrap().items.iter().any(|i| matches!(i.0, MenuItem::PlacePin(_))));
        v.right_click(hit("Work"), (5.0, 5.0));
        assert_eq!(v.click(Hit::Menu(MenuItem::PlacePin(false))), Want::File(files::Want::Pin(r"C:\Work".into(), false)));
        v.right_click(hit("Work"), (5.0, 5.0));
        v.click(Hit::Menu(MenuItem::PlaceTab));
        assert_eq!((v.files.tabs.len(), v.files.tab().place.folder()), (2, Some(std::path::Path::new(r"C:\Work"))));
    }

    #[test]
    fn the_network_of_each_app_is_asked_for_once_and_then_shown() {
        let mut v = View::new(Machine::default());
        v.columns = vec![Column::Cpu, Column::Net];
        v.read(Reading { apps: vec![app("Editor", true, vec![proc(1, 0.0, 9), proc(2, 0.0, 1)]), app("Mail", true, vec![proc(3, 0.0, 8)])], ..Default::default() }, 0);
        assert_eq!((v.click(Hit::Sort(Column::Net)), v.click(Hit::Sort(Column::Net))), (Want::Listen, Want::Nothing), "once");
        v.hear(Some(Flow::from([(3, 500), (1, 100), (2, 50), (99, 7)])));
        let sums = |v: &View| v.apps().iter().map(|a| crate::taskmgr::list::Sum::of_app(a).net).collect::<Vec<_>>();
        assert_eq!((sums(&v), v.sort), (vec![150, 500], Sort { by: Column::Net, down: true }));
        // The next look at the processes keeps them.
        v.read(Reading { apps: vec![app("Mail", true, vec![proc(3, 0.0, 8)])], ..Default::default() }, 1000);
        assert_eq!(sums(&v), [500]);
        assert_eq!((v.click(Hit::Sort(Column::Net)), v.sort.down), (Want::Nothing, false), "now it only turns around");
        v.hear(None);
        assert_eq!((sums(&v), v.click(Hit::Sort(Column::Net))), (vec![0], Want::Listen), "said no: it can be asked again");
    }

    #[test]
    fn several_apps_are_chosen_and_ended_together() {
        let mut v = View::new(Machine::default());
        let ids = |n: u32| ProcId { pid: n, create_time: 1 };
        let apps = vec![app("Editor", true, vec![proc(1, 0.0, 9)]), app("Mail", true, vec![proc(2, 0.0, 8)]), app("Sync", false, vec![proc(3, 0.0, 7), proc(4, 0.0, 6)]), AppRow { protected: true, ..app("Windows", false, vec![proc(5, 0.0, 5)]) }];
        v.read(Reading { apps: apps.clone(), ..Default::default() }, 0);
        let row = |i: usize| Hit::Row(Pick::App(apps[i].key.clone()));
        v.click(row(0));
        v.mods = (true, false);
        v.click(row(2));
        v.click(row(3));
        assert_eq!((v.picks().len(), v.can_end().len()), (3, 2), "one of them Windows needs");
        // What has a window is asked, the other is ended.
        assert_eq!(v.key(Key::Delete), Want::CloseAndForce(vec![ids(1)], vec![ids(3), ids(4)]));
        v.asked(3, 10);
        // One is gone: the others are still waited for.
        v.read(Reading { apps: apps[1..].to_vec(), ..Default::default() }, 20);
        assert!(v.ending.is_some() && v.picks().len() == 2);
        v.read(Reading { apps: vec![apps[1].clone(), apps[3].clone()], ..Default::default() }, 30);
        assert!(v.ending.is_none());
        // With Ctrl once more it is taken away; a plain click chooses one alone.
        v.read(Reading { apps: apps.clone(), ..Default::default() }, 40);
        v.mods = (false, false);
        v.click(row(1));
        v.mods = (true, false);
        v.click(row(0));
        v.click(row(0));
        assert_eq!(v.picks(), [Pick::App(apps[1].key.clone())]);
        v.click(row(0));
        // A right-click on one of them is about all.
        v.mods = (false, false);
        v.right_click(Some(row(0)), (5.0, 5.0));
        assert_eq!((v.picks().len(), v.menu.as_ref().map(|m| m.items[0].1)), (2, Some("End all")));
        assert_eq!(v.click(Hit::Menu(MenuItem::Force)), Want::Force(vec![ids(2), ids(1)]));
        v.right_click(Some(row(2)), (5.0, 5.0));
        assert_eq!(v.picks().len(), 1);
        // With Shift all between them.
        v.click(row(0));
        v.mods = (false, true);
        v.click(row(2));
        assert!(v.is_chosen_row(&Pick::App(apps[0].key.clone())) && v.is_chosen_row(&Pick::App(apps[2].key.clone())) && v.picks().len() >= 2);
        v.key(Key::Escape);
        assert!(v.picks().is_empty());
    }

    #[test]
    fn homes_scroll_bar_works_in_a_window_that_was_never_turned_at() {
        let mut v = view();
        v.role = Role::Files;
        v.size = (640.0, 480.0);
        v.shortcuts = (0..9).map(|i| Shortcut { name: i.to_string(), path: "x".into(), glyph: ' ', drive: None, pinned: false }).collect();
        v.click(Hit::Page(Page::Files));
        let area = files::home_rect(v.panes().0);
        let bar = Bar { area, all: files::home_h(area.w, &v.shortcuts, 0, &v.syncs) };
        assert!(bar.all > area.h);
        v.hold(&Hit::File(FileHit::Scroll(bar)), area.y + 2.0);
        v.pull((0.0, area.bottom() + 50.0));
        assert!((v.files.tab().scroll - (bar.all - area.h)).abs() < 1.0, "{} of {}", v.files.tab().scroll, bar.all - area.h);
    }

    #[test]
    fn from_settings_one_gets_back_to_the_same_folder() {
        let mut v = view();
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v.files = Files::new(r"C:\Work".into());
        for back in [Hit::Page(Page::Settings), Hit::File(FileHit::Tab(0))] {
            v.click(Hit::Page(Page::Settings));
            assert_eq!(v.page, Page::Settings);
            v.click(back);
            assert_eq!((v.page, v.files.tab().place.folder()), (Page::Files, Some(Path::new(r"C:\Work"))));
        }
        v.click(Hit::Page(Page::Settings));
        v.key(Key::Escape);
        assert_eq!(v.page, Page::Files);
        // In the task manager's window it is a page like the others.
        v.role = Role::Tasks;
        v.click(Hit::Page(Page::Settings));
        v.click(Hit::Page(Page::Settings));
        assert_eq!(v.page, Page::Settings);
    }

    #[test]
    fn a_place_in_the_sidebar_opens_from_any_page() {
        let mut v = view();
        v.click(Hit::Page(Page::Settings));
        assert_eq!(v.click(Hit::Shortcut(r"C:\Work".into())), Want::Read(Page::Files));
        assert_eq!((v.page, v.files.tab().place.folder()), (Page::Files, Some(Path::new(r"C:\Work"))));
        v.click(Hit::Home);
        assert!(v.files.is_home());
        assert_eq!((v.click(Hit::OtherWindow), v.click(Hit::Act(Act::Folder(r"D:\".into())))), (Want::OtherWindow, Want::Folder(r"D:\".into())));
    }

    #[test]
    fn another_program_shows_a_file_in_its_folder() {
        let mut v = view();
        assert_eq!(v.come_to(r"C:\Work".into(), Some(Path::new(r"C:\Work\b"))), Want::Read(Page::Files));
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        assert_eq!((v.page, place.folder()), (Page::Files, Some(Path::new(r"C:\Work"))));
        v.files.read(id, &place, Ok(crate::files::view::tests::listing(&["a", "b", "c"])));
        assert_eq!(v.files.chosen(), [PathBuf::from(r"C:\Work\b")]);
    }

    #[test]
    fn counting_in_the_background_is_the_users_choice() {
        let mut v = view();
        assert!(!v.background);
        assert_eq!(v.click(Hit::Background(true)), Want::Background(true));
        assert!(!v.background, "only once it really does");
    }

    #[test]
    fn a_moment_is_chosen_on_the_graph_and_let_go_of_again() {
        let mut v = view();
        v.click(Hit::Range(Range::Day));
        v.click(Hit::Moment(5));
        assert_eq!(v.moment, Some(5));
        v.click(Hit::Moment(5));
        assert_eq!(v.moment, None);
        v.click(Hit::Moment(7));
        v.click(Hit::Range(Range::Month));
        assert_eq!(v.moment, None, "another graph, other bars");
    }

    #[test]
    fn a_range_is_chosen_for_the_graphs() {
        let mut v = view();
        v.click(Hit::Range(Range::Month));
        assert_eq!(v.range, Range::Month);
    }

    #[test]
    fn every_reading_adds_to_the_graphs() {
        let mut v = view();
        let r = Reading { totals: Totals { cpu: 40.0, disks: vec![parts::DiskNow { number: 1, read_bps: 5, write_bps: 7, ..Default::default() }], ..Default::default() }, apps: some() };
        v.read(r, 0);
        assert_eq!(v.graphs[&(parts::CPU, parts::Line::Busy)].parts(100.0).last(), Some(&0.4));
        let disk = |n| Part { kind: Metric::Disk, id: n };
        assert_eq!((v.graphs[&(disk(1), parts::Line::Read)].top(1.0), v.graphs[&(disk(1), parts::Line::Written)].top(1.0)), (5.0, 7.0));
        assert_eq!(v.parts(), [parts::CPU, parts::MEMORY, parts::HEAT, disk(1)]);
        v.click(Hit::Part(parts::HEAT));
        v.click(Hit::Page(Page::Performance));
        v.key(Key::Down);
        assert_eq!(v.part, disk(1));
        v.key(Key::Down);
        assert_eq!(v.part, disk(1), "the last one");
        v.read(Reading::default(), 0);
        assert_eq!(v.part, parts::CPU, "the disk was taken out");
    }
}
