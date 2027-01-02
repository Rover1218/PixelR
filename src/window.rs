// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The window: Windows 11's Mica behind one drawing surface. It hands what
//! the user does to the `View`, does what that wants, and draws it again.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow, ScreenToClient};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_MAINWINDOW, DWMWA_CAPTION_COLOR, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetDoubleClickTime, VK_INSERT, 
    GetActiveWindow, GetKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_APPS, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F10, VK_F2, VK_F5, VK_F6, VK_F7, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN,
    GetCapture, ReleaseCapture, SetActiveWindow, SetCapture, VK_ADD, VK_OEM_MINUS, VK_OEM_PLUS, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_SUBTRACT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, BOOL, Interface, PCWSTR, Result, w};

use crate::autostart;
use crate::config::{ACCENT, Rgba, Theme};
use crate::files::archive::{self, Progress};
use crate::files::compare::{self, Pair};
use crate::files::convert;
use crate::files::copy;
use crate::files::drag;
use crate::files::far::{self, Leads};
use crate::files::away;
use crate::files::draw::{FileHit, Job, Sending, Shared, Shortcut, Step, screen};
use crate::files::kinds::Genre;
use crate::render::play;
use crate::files::folder::{self, Listing};
use crate::files::index::{self, Finder};
use crate::files::more;
use crate::files::ops::{self, Op};
use crate::files::draw::{DRAGGED as DRAGGED_SIZE, DRAGGED_AT, draw_dragged};
use crate::files::peek::{self, Peek};
use crate::files::pins;
use crate::files::remembered::Remembered;
use crate::files::sizes::{self, Size};
use crate::files::edit::{self, Edit};
use crate::files::server::{self, Spot, Task as Errand};
use crate::files::asker::{self, Asker};
use crate::files::pick::{Answer, Mode, Pick, Request};
#[cfg(test)]
use crate::files::pick_draw::PickHit;
use crate::files::recent::{self, Recent};
use crate::files::slides::{EACH_MS, SLIDE, Step as Slide};
use crate::files::sync::{Pair as SyncPair, Sum};
use crate::files::syncing::{self, Shown, Syncs};
use crate::files::unfinished::{self, Book, Note};
use crate::files::{bin, disc, eat, git, map, menu, onepdf, room, same, searches, share, shot, styles, sums, tags, turn};
use crate::files::view::{self as explorer, Cmd, Files, Place, Reach};
use crate::files::watch::Watch;
use crate::lang;
use crate::layout::RectF;
use crate::render::device::{RenderDevice, is_loss};
use crate::render::image::{Pixels, file_icon, kind_icon, upload};
use crate::setup;
use crate::shell;
use crate::update::{self, Status};
use crate::taskmgr::calc::ProcId;
use crate::taskmgr::counter::{self, Counter};
use crate::taskmgr::disks::{self, Disk};
use crate::taskmgr::draw::{Icons, PEEK, PICTURE};
use crate::taskmgr::about::{self, About};
use crate::taskmgr::sys::Machine;
use crate::taskmgr::heat::DriveHeat;
use crate::taskmgr::parts::Card;
use crate::taskmgr::network::{self, AppNet, Past};
use crate::taskmgr::sampler::{Reading, Sampler};
use crate::taskmgr::usage::Ledger;
use crate::taskmgr::view::{Hit, Key, Page, Point, Role, Text, Turned, View, Want};
use crate::taskmgr::details::{self, Details};
use crate::taskmgr::columns;
use crate::taskmgr::pages::Inside;
use crate::taskmgr::rules::{self, Rule};
use crate::taskmgr::services::{self, Service};
use crate::taskmgr::threads::{self, Module, Thread};
use crate::taskmgr::sockets::{self, Socket};
use crate::taskmgr::tasks::{self, Task};
use crate::taskmgr::list::Column;
use crate::taskmgr::{endtask, hints, holding, startup, sys, wire};
use crate::ui::controls::{self, Pointer, faint, ink};
use crate::defaults;
use crate::links;
use crate::reader;
use crate::ready;
use crate::start::{self, Begin};
use crate::tray;
use crate::ui::painter::{TextCache, draw_on, to_pixels};

/// Tests have ones of their own, so that no real start talks to their windows.
pub fn class(role: Role) -> PCWSTR {
    match (role, cfg!(test)) {
        (Role::Tasks, false) => w!("PixelRWindow"),
        (Role::Files, false) => w!("PixelRFilesWindow"),
        (Role::Tasks, true) => w!("PixelRTestWindow"),
        (Role::Files, true) => w!("PixelRTestFilesWindow"),
    }
}
/// The window that asks whether to install: no other start may take it for one
/// it could show something in.
const INSTALLS: PCWSTR = w!("PixelRInstallWindow");
/// The one that chooses a file for another program: it is nobody's explorer.
pub const PICKS: PCWSTR = w!("PixelRPickWindow");
/// A second start asks the first one to come forward.
pub const WM_SHOW: u32 = WM_APP + 1;
/// Something waits in `Win::news`.
const WM_NEWS: u32 = WM_APP + 2;
/// The files in `DRAGGED` leave the window.
const WM_DRAG: u32 = WM_APP + 3;
/// The next in `SENT` is to be shown.
const WM_OPEN: u32 = WM_APP + 4;
/// A screen reader wants to know what is on the window.
const WM_HEARD: u32 = WM_APP + 5;
/// The other window was given another language.
const WM_LANG: u32 = WM_APP + 6;
/// What goes on without the window is to stop.
const WM_ENOUGH: u32 = WM_APP + 8;
/// A switch in the settings was changed in the other window.
const WM_SWITCHED: u32 = WM_APP + 9;
/// How many readings the task manager takes before it waits; and after it was
/// used, so that what it needs is in memory again, and nothing else.
const WARM_AFTER: u8 = 4;
const WARM_AGAIN: u8 = 3;
/// The mouse has to go this far (DIPs) before it drags.
const DRAG_FROM: f32 = 6.0;
const WM_RETRY: usize = 1;
/// Looks whether what was ended is gone.
const TIMER_GONE: usize = 2;
const GONE_MS: u32 = 40;
/// Shows how far packing is.
const TIMER_JOB: usize = 3;
/// After so long all of a folder is looked through again when it is opened.
const STILL_TRUE: Duration = Duration::from_secs(600);
/// How far what is played is.
const TIMER_PLAY: usize = 6;
const PLAY_MS: u32 = 250;
const JOB_MS: u32 = 100;
/// Reads the drives and devices again.
const TIMER_PLACES: usize = 4;
const PLACES_MS: u32 = 800;
const RETRY_MS: u32 = 1000;
const TIMER_BAND: usize = 5;
/// The pointer rests: is there something to say about what is under it?
const TIMER_HINT: usize = 7;
/// Nothing has moved for a while: what that needed can go.
const TIMER_STILL: usize = 9;
const STILL_MS: u32 = 3000;
/// Says how far it is what goes on without the window.
const TIMER_UNSEEN: usize = 8;
/// The screen shows another picture: what moves is drawn a little further on.
const WM_BEAT: u32 = WM_APP + 21;
/// The next picture, when they go on by themselves.
const TIMER_NEXT: usize = 10;
const UNSEEN_MS: u32 = if cfg!(test) { 50 } else { 1000 };
/// So long its last words can be read before the icon goes.
const READS: Duration = Duration::from_millis(if cfg!(test) { 200 } else { 10_000 });
/// So long somebody on the same network, who was here, may come again: choosing
/// photos on a phone takes its time.
const STILL_THERE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 300 });
/// How often a box scrolls on while it is held beyond the edge.
const BAND_MS: u32 = 30;
/// After so many readings the drives are asked again how warm they are.
const DRIVES_EVERY: u64 = 5;

const START: (f32, f32) = (1080.0, 780.0);
const LEAST: (f32, f32) = (640.0, 480.0);
const MK_LBUTTON: usize = 0x0001;
/// Icons are read this large, for up to twice the usual scale.
const ICON_PX: i32 = 48;

/// The window's colour where Windows shows no Mica.
const SOLID: Rgba = Rgba(0x20, 0x20, 0x20, 0xFF);
const SOLID_LIGHT: Rgba = Rgba(0xF3, 0xF3, 0xF3, 0xFF);

/// What threads have to say.
enum News {
    /// A drive has more or less room now, or the Recycle Bin holds something else.
    Room(room::Told),
    Reading(Reading),
    Usage(Ledger),
    Network(Past),
    NetworkOf(usize, Vec<AppNet>),
    Icon(String, Option<Pixels>),
    Sockets(Vec<Socket>),
    Holders(PathBuf, holding::Holders, holding::Looked),
    /// What each part of the PC is, and its graphics cards.
    About(About, Vec<Card>),
    /// How warm the drives are.
    Heat(Vec<DriveHeat>),
    /// All that is held, and how many processes can't be looked into.
    AllHeld(Vec<holding::Held>, usize),
    /// These couldn't be moved or deleted, and who holds them.
    InTheWay(Vec<PathBuf>, Vec<String>),
    Details(ProcId, Details, Option<Vec<String>>, Vec<Socket>),
    /// Its threads; and its libraries, when they were asked for too.
    Inside(ProcId, Vec<Thread>, Option<Vec<Module>>),
    /// Who has signed the program with this path.
    Signed(String, crate::signed::Signed),
    Startup(Vec<startup::Entry>),
    Services(Vec<Service>),
    Tasks(Vec<Task>),
    /// PixelR was made to stand in for a program of Windows, or not.
    Defaults(std::result::Result<(), String>),
    Disks(Vec<Disk>),
    /// A place of the explorer was read, for the tab with this number.
    Listing(u64, Place, std::result::Result<Listing, String>),
    Found(index::Answer),
    /// Something in this folder has changed.
    Changed(PathBuf),
    /// Windows is done with the files; why not, when it isn't.
    /// With how far it was, when that was shown.
    /// The server this tab is on wants a name and a password; whether it had some.
    WhoIsThere(u64, Arc<Spot>, bool),
    /// It was never seen before, and shows this key.
    NewServer(u64, Arc<Spot>, String),
    Served(Errand, std::result::Result<Vec<PathBuf>, server::Fail>, Arc<Progress>, bool),
    /// A cloud drive was added, or why not.
    Cloud(std::result::Result<Spot, String>, Arc<Progress>),
    /// What went over the network in the last second; None: it is over.
    /// From the listener with this number.
    Flow(u32, Option<wire::Flow>),
    /// Another device has taken or sent something.
    Shared(share::News),
    /// What is sent to somebody far away, and what comes from there.
    Away(u64, away::News),
    Coming(away::News),
    /// What was cut off and can go on; and why something of it couldn't be deleted.
    CutOff(Vec<Note>, Option<String>),
    /// The folder for what comes.
    Into(PathBuf),
    Came(std::result::Result<Vec<PathBuf>, archive::Fail>),
    /// What was chosen for that.
    ToSend(Vec<PathBuf>, Reach),
    /// What was compared is still the same: now it can be done.
    Checked(Op),
    /// The colours files have now.
    Tags(tags::Tags),
    /// What the preview shows is being played.
    Player(u64, play::Player),
    /// It has begun or ended; or it can't be played.
    Plays(bool),
    /// All of a folder was looked through for this tab. None: it was stopped.
    Looked(u64, Place, Option<Listing>, Option<Arc<Progress>>),
    /// How the folders that are kept the same are doing.
    Syncs(Vec<Shown>),
    /// What it would come to if these two were kept the same.
    SyncSum(PathBuf, PathBuf, std::result::Result<Sum, String>, Arc<Progress>),
    /// What was found by now, while it is still being looked.
    SoFar(u64, Place, Listing),
    /// Last, whether the right pane had it done.
    FilesDone(std::result::Result<ops::Done, String>, Option<Arc<Progress>>, ops::Turn, bool),
    /// We copy files ourselves: what it is called, and how far it is.
    Copying(String, Arc<Progress>),
    /// Packing or unpacking has ended; what to ask for a password about.
    JobDone(std::result::Result<PathBuf, archive::Fail>, Option<Unpacked>),
    Shortcuts(Vec<Shortcut>),
    /// What was opened last, and the searches that are kept.
    Kept(Recent, Vec<String>),
    /// How much is in the Recycle Bin, and how many things.
    Bin(Option<(u64, u64)>),
    /// The sum of this file, or why there is none.
    Summed(PathBuf, std::result::Result<String, String>, Arc<Progress>),
    /// Something new was made for the pane at that side. None: it was stopped.
    Made(std::result::Result<Option<PathBuf>, String>, Option<Arc<Progress>>, bool),
    /// The words in a picture.
    Words(std::result::Result<String, String>),
    /// A disc's file is this drive now.
    Mounted(PathBuf),
    /// Whether this drive can be pulled out, and who has something open on it.
    TookOut(PathBuf, std::result::Result<(), disc::Stays>, Vec<String>),
    /// What has changed in this folder since Git wrote it down.
    Git(PathBuf, Option<git::Marks>),
    /// One of the pictures that fill the screen, by its key.
    Slide(String, Option<Pixels>),
    /// A page of a PDF, counted from 0.
    Page(PathBuf, usize, Option<Pixels>),
    Peek(Box<Peek>, Option<Pixels>),
    /// Where an address leads, for the place it was typed at.
    Leads(u64, Place, std::result::Result<Leads, String>),
    /// Which of the folders two places both have are the same.
    Compared(Pair, Vec<(String, bool)>),
    /// How large these folders are.
    Sizes(Vec<(PathBuf, Size)>),
    /// Something the user wanted didn't work.
    Trouble(String),
    /// It was put into the programs folder, or why not.
    Installed(std::result::Result<(), String>),
    /// What there is without asking anybody, and what GitHub says.
    Known(Status),
    Update(Status),
    /// A newer version is in this one's place.
    Renewed(std::result::Result<PathBuf, String>),
    /// PixelR is off this PC.
    Left(std::result::Result<(), String>),
    /// Whether this window's program is pinned to the taskbar. None: it can't be asked.
    Pinned(Option<bool>),
    /// The copy that runs as administrator is on its way.
    Replaced,
}

/// Sends news to the window, from any thread.
#[derive(Clone)]
struct Post {
    to: Sender<News>,
    hwnd: isize,
}

impl Post {
    fn send(&self, news: News) {
        if self.to.send(news).is_ok() {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_NEWS, WPARAM(0), LPARAM(0));
            }
        }
    }
}

thread_local! {
    /// The window is in the middle of a message.
    /// What other starts have asked for.
    static SENT: RefCell<VecDeque<Begin>> = const { RefCell::new(VecDeque::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    /// What came in meanwhile, handled right after.
    static LATER: RefCell<VecDeque<(u32, WPARAM, LPARAM)>> = const { RefCell::new(VecDeque::new()) };
    static DRAGGED: RefCell<(Vec<PathBuf>, Option<drag::Picture>)> = const { RefCell::new((Vec::new(), None)) };
}

/// What was to be unpacked, for asking about it.
struct Unpacked {
    archive: PathBuf,
    dir: PathBuf,
    only: Option<BTreeSet<String>>,
    frees: bool,
}

/// So many turns of the wheel are still to come, and since when.
#[derive(Clone, Copy)]
struct Roll {
    left: f32,
    since: Instant,
    of: Turned,
}

/// Says each time the screen shows another picture, until it is dropped. On a
/// thread of its own, as that is waited for; and never again before the last one
/// was heard, so a window that is slow isn't flooded.
struct Beat {
    is_over: Arc<AtomicBool>,
    is_heard: Arc<AtomicBool>,
}

impl Beat {
    fn start(hwnd: HWND) -> Option<Beat> {
        /// Should Windows not wait: about as long as a picture is shown.
        const A_PICTURE: Duration = Duration::from_millis(7);
        let beat = Beat { is_over: Arc::default(), is_heard: Arc::new(AtomicBool::new(true)) };
        let (is_over, is_heard, hwnd) = (beat.is_over.clone(), beat.is_heard.clone(), hwnd.0 as isize);
        std::thread::Builder::new()
            .name("beat".into())
            .spawn(move || {
                while !is_over.load(Ordering::Relaxed) {
                    let since = Instant::now();
                    if unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }.is_err() || since.elapsed() < Duration::from_millis(1) {
                        std::thread::sleep(A_PICTURE);
                    }
                    if is_heard.swap(false, Ordering::Relaxed) && !is_over.load(Ordering::Relaxed) && unsafe { PostMessageW(Some(HWND(hwnd as *mut c_void)), WM_BEAT, WPARAM(0), LPARAM(0)) }.is_err() {
                        // Its queue was full: again with the next picture.
                        is_heard.store(true, Ordering::Relaxed);
                    }
                }
            })
            .inspect_err(|e| crate::log::debug(&format!("nothing moves: {e}")))
            .ok()?;
        Some(beat)
    }

    fn heard(&self) {
        self.is_heard.store(true, Ordering::Relaxed);
    }
}

impl Drop for Beat {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
    }
}

/// A tab that is held with the mouse.
#[derive(Clone, Copy)]
struct Pulled {
    from: (f32, f32),
    /// It is far enough away to be a window of its own.
    out: bool,
}

/// Where the button went down, on something that can be dragged.
struct Pressed {
    at: (f32, f32),
    /// Letting go chooses this one alone.
    row: Option<usize>,
    /// Moving on draws a box.
    band: bool,
}

struct Win {
    hwnd: HWND,
    dev: RenderDevice,
    _target: DesktopWindowTarget,
    content: SpriteVisual,
    surface: CompositionDrawingSurface,
    text: TextCache,
    view: View,
    hits: Vec<(RectF, Hit)>,
    icons: Icons,
    ask_icon: Sender<String>,
    news: Receiver<News>,
    post: Post,
    asked_network: bool,
    asked_signers: HashSet<String>,
    /// Ends the search for who holds a file, when another one is asked about.
    looking: Arc<AtomicBool>,
    /// The drives are being asked how warm they are.
    asks_drives: Arc<AtomicBool>,
    /// How many times Windows is changing files for us now.
    changing: usize,
    /// Where the mouse went down on a file, and whether letting go chooses
    /// only that one.
    pressed: Option<Pressed>,
    /// When a list last scrolled below files that are dragged.
    scrolled: Instant,
    /// What the preview shows or is reading.
    peeked: Option<PathBuf>,
    /// The window goes when that is over.
    closing: bool,
    /// It was closed, and something goes on without it.
    unseen: Option<Unseen>,
    /// A screen reader has asked what is on the window.
    is_heard: bool,
    /// When it was told last.
    told: Option<Instant>,
    /// What is being measured for each of the two panes.
    measuring: HashMap<u64, Measuring>,
    /// Files on a phone that were copied, and the clipboard's number then.
    far_clip: Option<(Vec<PathBuf>, u32)>,
    /// What was copied on a server, and the clipboard's number then.
    server_clip: Option<(Spot, Vec<(String, bool)>, u32)>,
    /// Ends the comparing that goes on.
    comparing: Arc<AtomicBool>,
    /// This window's tabs are kept for the next one.
    keeps_tabs: bool,
    /// The folders in which Windows, or we, are changing something.
    touched: Vec<PathBuf>,
    finder: Option<Finder>,
    /// Sees how full the drives are.
    room: Option<room::Watcher>,
    /// What was looked through for a map or for duplicates, the latest last.
    looked: Vec<(Place, Arc<Listing>, Instant)>,
    /// Sees to the folders that are kept the same, while the explorer is open.
    syncs: Option<Syncs>,
    /// The program that waits for a file from this window.
    asker: Option<Asker>,
    /// What is being looked through now, for which tab, and what was found by now.
    under_way: Option<(u64, Place, Option<Listing>)>,
    /// What is played in the preview.
    player: Option<play::Player>,
    /// Counts what was to be played.
    plays: u64,
    /// What another device can take, as long as this is here.
    share: Option<share::Share>,
    /// What somebody far away can take, as long as this is here.
    away: Option<away::Offer>,
    /// What is on its way is written down here, so that it can go on.
    book: Book,
    /// Which of them it is: one that was stopped may say something still.
    offers: u64,
    /// How fast the files of somebody far away come, and which way.
    coming: Option<Coming>,
    /// Somebody listens to the network as long as this is here.
    wire: Option<wire::Watch>,
    /// How often one was begun.
    wires: u32,
    pulled: Option<Pulled>,
    watch: Option<Watch>,
    started: Instant,
    tracking: bool,
    scale: f32,
    light: bool,
    sampler: Option<Sampler>,
    /// The task manager's window isn't closed but waits out of sight, so it is
    /// there at once when the PC is stuck. And whether it waits now.
    waits: bool,
    rests: bool,
    /// So many readings until one that was started to wait does so: by then
    /// everything it needs has been used once.
    warms: u8,
    /// When it was begun to wait until what was ended is gone.
    watched: Instant,
    /// Since when the preview moves, and whether it opens.
    slides: Option<(Instant, bool)>,
    /// Tells when the screen shows another picture, as long as something moves.
    beat: Option<Beat>,
    rolls: Option<Roll>,
    /// The box in which the mouse chooses text now.
    marks: Option<RectF>,
    /// When and where a word was chosen with two clicks: a third one is about all of it.
    doubled: Option<(Instant, (f32, f32))>,
    /// What the middle button went down on.
    middle: Option<Hit>,
    /// What files are held over, and since when.
    hovers: Option<(Hit, Instant)>,
    /// The PC is kept awake; and the screen, too.
    awake: (bool, bool),
    /// How the window was before pictures filled the screen.
    full: Option<(WINDOWPLACEMENT, isize)>,
    /// Which of them are there or on their way.
    slide_keys: Vec<String>,
    /// How far a checksum is that somebody waits for.
    summing: Option<Arc<Progress>>,
    /// Ends the looking what has changed in a folder of code.
    asks_git: Arc<AtomicBool>,
    /// Whether it says how much memory it needs: a test shares its process.
    holds: bool,
    /// What was asked to close or ended, until it is gone.
    ending: Vec<ProcId>,
    /// Dropped with the window: it saves what it has then.
    counter: Option<Counter>,
}

/// What goes on after the window was closed.
#[derive(Default)]
struct Unseen {
    /// What it is, as it was called last.
    what: String,
    /// Since when it is over.
    over: Option<Instant>,
    /// What went wrong with files from a phone, or for one.
    wrong: Option<String>,
    /// What the icon said last.
    said: String,
}

/// What of it didn't go well, in words. `is_over`: nothing more comes by now.
fn went_wrong(view: &View, u: &Unseen, is_over: bool) -> Option<String> {
    let sending = view.sending.as_ref().and_then(|s| if let Step::Trouble(why) = &s.step { Some(why.clone()) } else { None });
    // Somebody began to send something, and didn't come back to it by now.
    let half = || view.shared.as_ref().filter(|_| is_over).and_then(|s| s.way.half()).map(|name| format!("Only a part of {} came.", crate::lang::named(&name)));
    view.file_trouble.clone().or(sending).or_else(|| u.wrong.clone()).or_else(half)
}

/// The folders of one place that are being measured.
struct Measuring {
    tab: u64,
    place: Place,
    asked: HashSet<PathBuf>,
    stop: Arc<AtomicBool>,
    /// Set when all of them are known.
    done: Arc<AtomicBool>,
}

/// What the window opens with.
pub struct Start {
    pub role: Role,
    pub begin: Begin,
    /// Tests keep it out of sight.
    pub shown: bool,
    /// The program that waits for a file from this window.
    pub asker: Option<Asker>,
}

/// What a window is called that chooses a file for another program.
fn title_of(ask: &Request) -> String {
    let pick = Pick::new(ask.clone());
    // The program's own words are as they are.
    if ask.title.trim().is_empty() { lang::tr(pick.title()).into_owned() } else { pick.title().into() }
}

/// Opens the window.
pub fn open(dev: RenderDevice, start: Start) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let installs = matches!(start.begin, Begin::Install(_) | Begin::Leave(_));
        let start_ready = start.begin == Begin::Ready;
        let picks = if let Begin::Pick(ask) = &start.begin { Some(ask.clone()) } else { None };
        let class = if installs { INSTALLS } else if picks.is_some() { PICKS } else { class(start.role) };
        let icon = |size| LoadImageW(Some(instance.into()), PCWSTR(links::icon(start.role) as _), IMAGE_ICON, size, size, LR_DEFAULTCOLOR).map(|h| HICON(h.0)).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: icon(GetSystemMetrics(SM_CXICON)),
            hIconSm: icon(GetSystemMetrics(SM_CXSMICON)),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            class,
            &HSTRING::from(picks.as_ref().map_or(links::title(start.role).into(), |ask| title_of(ask))),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        drag::accept(hwnd);
        // A copy that isn't administrator may ask one that is to come forward,
        // and to close when PixelR is updated or taken off.
        for msg in [WM_SHOW, WM_COPYDATA, WM_CLOSE, WM_LANG, WM_SWITCHED] {
            let _ = ChangeWindowMessageFilterEx(hwnd, msg, MSGFLT_ALLOW, None);
        }
        // On the screen the mouse is on. Moving there first gives it that one's scale.
        let mut mouse = POINT::default();
        let _ = GetCursorPos(&mut mouse);
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let known = GetMonitorInfoW(MonitorFromPoint(mouse, MONITOR_DEFAULTTOPRIMARY), &mut screen).as_bool();
        if known {
            let _ = SetWindowPos(hwnd, None, screen.rcWork.left, screen.rcWork.top, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE);
        }
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        let want = ((START.0 * scale) as i32, (START.1 * scale) as i32);
        if known {
            // Tests see the same window on every screen.
            let mut r = if cfg!(test) { RECT { left: 0, top: 0, right: want.0, bottom: want.1 } } else { in_the_middle(screen.rcWork, want) };
            if let Begin::Alone(_) = start.begin {
                // Its tab is where the mouse has let go of it.
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                let x = (mouse.x - (260.0 * scale) as i32).clamp(screen.rcWork.left, (screen.rcWork.right - w).max(screen.rcWork.left));
                let y = (mouse.y - (50.0 * scale) as i32).clamp(screen.rcWork.top, (screen.rcWork.bottom - h).max(screen.rcWork.top));
                r = RECT { left: x, top: y, right: x + w, bottom: y + h };
            }
            let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        } else {
            let _ = SetWindowPos(hwnd, None, 0, 0, want.0, want.1, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE);
        }
        let light = crate::render::apps_are_light();
        glass(hwnd, light);
        if let Some(owner) = picks.as_ref().map(|ask| HWND(ask.owner as *mut c_void)).filter(|o| !o.is_invalid() && IsWindow(Some(*o)).as_bool()).map(|o| GetAncestor(o, GA_ROOT)).filter(|o| !o.is_invalid()) {
            // It stays above the window that has asked, and goes with it.
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner.0 as isize);
        }
        let mut win = Win::new(hwnd, dev, scale, light, start.role, installs || picks.is_some())?;
        if let Some(asker) = start.asker {
            let hwnd = hwnd.0 as isize;
            asker.watch(move || drop(PostMessageW(Some(HWND(hwnd as *mut c_void)), WM_CLOSE, WPARAM(0), LPARAM(0))));
            win.asker = Some(asker);
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(win)) as isize);
        // Drawn once before it shows, or it would flash empty.
        let _ = run(hwnd, WM_SIZE, WPARAM(0), LPARAM(0));
        BUSY.set(true);
        if let Some(win) = state(hwnd) {
            if start.role == Role::Files && !installs {
                win.remember(start.begin == Begin::Usual);
            }
            win.click(Hit::Page(if start.role == Role::Files { Page::Files } else { Page::Processes }));
            // One that waits begins when it is shown.
            if start.role == Role::Tasks && !start_ready {
                win.listen_or_not();
            }
            if !start_ready && !installs && picks.is_none() {
                win.look_for_update();
                win.keep_in_sync();
                win.read_cut_off();
            }
            match start.begin {
                // The tab that is open anyway is still at Home: it goes there.
                Begin::Folder(folder) => win.click(Hit::Shortcut(folder)),
                Begin::Alone(folder) if !folder.as_os_str().is_empty() => win.click(Hit::Shortcut(folder)),
                begin => win.begin(begin),
            }
            if start_ready {
                win.warms = WARM_AFTER;
            }
        }
        BUSY.set(false);
        if start.shown {
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(hwnd);
            // Should the one that counts in the background have ended, it goes on;
            // while it runs, another one ends by itself.
            if autostart::is_on() && !installs && picks.is_none() {
                shell::aside("counter", crate::background::start);
            }
            // The first time all names have to be read: better now than when
            // somebody waits for them.
            if start.role == Role::Files && !installs && !names_file().exists() && let Some(win) = state(hwnd) {
                win.start_finder();
            }
        }
        Ok(hwnd)
    }
}

/// In the middle of what a screen has free, and never larger than nine tenths
/// of it.
fn in_the_middle(free: RECT, (w, h): (i32, i32)) -> RECT {
    let (all_w, all_h) = (free.right - free.left, free.bottom - free.top);
    let (w, h) = (w.min(all_w * 9 / 10), h.min(all_h * 9 / 10));
    let (x, y) = (free.left + (all_w - w) / 2, free.top + (all_h - h) / 2);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

/// Where what was open is kept.
fn tabs_file() -> PathBuf {
    crate::kept::data_dir().join("tabs.json")
}

/// Where the names of all files are kept.
fn names_file() -> PathBuf {
    crate::kept::data_dir().join("names.bin")
}

/// A dark or light title bar, and Mica behind the whole window.
fn glass(hwnd: HWND, light: bool) {
    unsafe {
        let dark = BOOL::from(!light);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), size_of::<BOOL>() as u32);
        if !crate::render::mica() {
            // The window paints its own background: the title bar goes with it.
            let c = if light { SOLID_LIGHT } else { SOLID };
            let bgr = u32::from(c.2) << 16 | u32::from(c.1) << 8 | u32::from(c.0);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, (&raw const bgr).cast(), size_of::<u32>() as u32);
            return;
        }
        let kind = DWMSBT_MAINWINDOW;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, (&raw const kind).cast(), size_of_val(&kind) as u32);
        let all = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &all);
    }
}

fn state(hwnd: HWND) -> Option<&'static mut Win> {
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Win;
    // SAFETY: set from Box::into_raw in `open`, cleared in WM_NCDESTROY; only
    // `run` calls this, on the one UI thread, and `BUSY` keeps it to one
    // `&mut Win` at a time.
    unsafe { p.as_mut() }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_DESTROY => {
            reader::end(hwnd);
            drag::refuse(hwnd);
        }
        // Runs until the files are dropped, so outside of everything else.
        WM_DRAG => {
            let (files, picture) = DRAGGED.take();
            if !BUSY.get() && !files.is_empty()
                && let Err(e) = drag::drag(hwnd, &files, picture.as_ref())
            {
                crate::log::debug(&format!("dragging failed: {e}"));
            }
            return LRESULT(0);
        }
        // Its menu runs until something is chosen, so outside of everything else.
        tray::WM_ICON => {
            let post = |msg, w| unsafe {
                let _ = PostMessageW(Some(hwnd), msg, WPARAM(w), LPARAM(0));
            };
            match lparam.0 as u32 & 0xFFFF {
                WM_LBUTTONUP | tray::WORDS_PRESSED => post(WM_SHOW, tray::PRESSED),
                WM_RBUTTONUP if !BUSY.get() => match tray::menu(hwnd) {
                    Some(tray::Choice::Show) => post(WM_SHOW, tray::PRESSED),
                    Some(tray::Choice::Stop) => post(WM_ENOUGH, 0),
                    None => {}
                },
                _ => {}
            }
            return LRESULT(0);
        }
        WM_NCDESTROY => {
            let p = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut Win;
            if !p.is_null() {
                // SAFETY: from Box::into_raw; the window is only destroyed from
                // WM_CLOSE below, never while `BUSY`.
                drop(unsafe { Box::from_raw(p) });
            }
            unsafe { PostQuitMessage(0) };
        }
        WM_CLOSE | WM_ENDSESSION => {
            if BUSY.get() {
                // Once more, when nobody uses the window's state.
                unsafe {
                    let _ = PostMessageW(Some(hwnd), msg, wparam, lparam);
                }
            } else if (msg == WM_CLOSE || wparam.0 != 0) && run(hwnd, msg, wparam, lparam).is_none() {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            return LRESULT(0);
        }
        WM_GETOBJECT => {
            let answer = reader::answer(hwnd, wparam, lparam);
            if let Some(answer) = answer {
                // What is on it is written down from now on; first of all now.
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_HEARD, WPARAM(0), LPARAM(0));
                }
                return answer;
            }
        }
        WM_COPYDATA => {
            // Taken at once, even while `BUSY`: the text is gone after this message.
            let Some(begin) = sent(lparam) else { return LRESULT(0) };
            SENT.with_borrow_mut(|q| q.push_back(begin));
            return LRESULT(unsafe { PostMessageW(Some(hwnd), WM_OPEN, WPARAM(0), LPARAM(0)) }.is_ok().into());
        }
        WM_GETMINMAXINFO => {
            let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
            // SAFETY: Windows hands over a MINMAXINFO with this message.
            let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            info.ptMinTrackSize.x = (LEAST.0 * scale) as i32;
            info.ptMinTrackSize.y = (LEAST.1 * scale) as i32;
            return LRESULT(0);
        }
        _ => {
            if let Some(answer) = run(hwnd, msg, wparam, lparam) {
                return answer;
            }
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// What came with WM_COPYDATA, if it is from another start of ours.
fn sent(lparam: LPARAM) -> Option<Begin> {
    // SAFETY: Windows hands over a COPYDATASTRUCT, and its bytes, for this message.
    let data = unsafe { (lparam.0 as *const COPYDATASTRUCT).as_ref() }.filter(|d| !d.lpData.is_null())?;
    Begin::received(data.dwData, unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize) })
}

/// Hands one message to the window, or keeps it for later when the window is
/// in the middle of another; None leaves it to Windows.
fn run(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if BUSY.get() {
        if matches!(msg, WM_SIZE | WM_NEWS | WM_SETTINGCHANGE | WM_TIMER | WM_SHOW | WM_OPEN | WM_HEARD | WM_LANG | WM_SWITCHED | WM_ENOUGH | WM_BEAT | reader::WM_SPOKEN) {
            // A text that comes with it is gone by then, so it isn't kept.
            LATER.with_borrow_mut(|q| q.push_back((msg, wparam, if msg == reader::WM_SPOKEN { lparam } else { LPARAM(0) })));
        }
        return None;
    }
    BUSY.set(true);
    let answer = state(hwnd).and_then(|w| w.handle(msg, wparam, lparam));
    while let Some((m, w, l)) = LATER.with_borrow_mut(VecDeque::pop_front) {
        if let Some(win) = state(hwnd) {
            let _ = win.handle(m, w, l);
        }
    }
    BUSY.set(false);
    answer
}

/// The process whose window is under the pointer, and what it is called. A Store
/// app's window has a frame of Windows' own around it.
fn window_below() -> Option<(u32, String)> {
    thread_local! {
        /// The last one: its name takes a look into its file.
        static LAST: RefCell<Option<(u32, String)>> = const { RefCell::new(None) };
    }
    let mut at = POINT::default();
    let pid = unsafe {
        GetCursorPos(&mut at).ok()?;
        sys::owner_pid(GetAncestor(WindowFromPoint(at), GA_ROOT))
    };
    if pid == 0 {
        return None;
    }
    if LAST.with_borrow(|l| l.as_ref().is_none_or(|l| l.0 != pid)) {
        LAST.set(Some((pid, app_name(pid))));
    }
    LAST.with_borrow(Clone::clone)
}

/// What people call the program of a process.
fn app_name(pid: u32) -> String {
    let path = sys::exe_path(pid);
    path.as_deref().and_then(sys::file_description).or_else(|| Some(PathBuf::from(path?).file_stem()?.to_string_lossy().into_owned())).unwrap_or_else(|| format!("process {pid}"))
}

/// Whether a key is held down now. In a test none is: whoever sits at the PC may
/// be holding one for another window.
fn is_held(vk: VIRTUAL_KEY) -> bool {
    !cfg!(test) && unsafe { GetKeyState(vk.0.into()) } < 0
}

/// Whether Ctrl and Shift are down.
fn mods() -> (bool, bool) {
    (is_held(VK_CONTROL), is_held(VK_SHIFT))
}

/// The height the explorer's rows have.
fn explorer_room(v: &View) -> f32 {
    let c = v.panes().0;
    if v.files.is_home() { crate::files::draw::home_rect(c).h } else { crate::files::draw::list_rect(c).h }
}

fn key_of(vk: VIRTUAL_KEY) -> Option<Key> {
    Some(match vk {
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_DELETE if is_held(VK_SHIFT) => Key::ForceDelete,
        VK_DELETE => Key::Delete,
        VK_RETURN => Key::Enter,
        VK_ESCAPE => Key::Escape,
        _ => return None,
    })
}

impl Win {
    /// `installs`: it is only asked whether to install it, and nothing is kept yet.
    fn new(hwnd: HWND, dev: RenderDevice, scale: f32, light: bool, role: Role, installs: bool) -> Result<Win> {
        let c = &dev.compositor;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let content = c.CreateSpriteVisual()?;
        target.SetRoot(&content)?;
        let surface = dev.create_surface(1.0, 1.0)?;
        let (to, news) = channel();
        let post = Post { to, hwnd: hwnd.0 as isize };
        // The explorer measures nothing.
        let sampler = (role == Role::Tasks).then(|| measure(&post)).flatten();
        let waits = role == Role::Tasks && !cfg!(test) && ready::may_wait();
        let counter = (!installs).then(|| count(&post)).flatten();
        let mut view = View::new(sys::machine());
        view.role = role;
        view.files.downloads = shell::downloads();
        view.files.receives = away::kept_place();
        view.columns = columns::load();
        view.rules = rules::load();
        view.background = autostart::is_on();
        view.waits = ready::is_wanted();
        view.defaults = defaults::now();
        view.updates = update::is_wanted();
        // Tests say so themselves.
        view.smooth = !cfg!(test) && crate::ui::spring::is_wanted();
        view.pages.windows_dir = sys::windows_dir();
        Ok(Win {
            hwnd,
            _target: target,
            content,
            surface,
            text: TextCache::default(),
            view,
            hits: Vec::new(),
            icons: Icons::default(),
            ask_icon: icon_thread(post.clone()),
            news,
            post,
            asked_network: false,
            asked_signers: HashSet::new(),
            looking: Arc::default(),
            asks_drives: Arc::default(),
            changing: 0,
            pressed: None,
            scrolled: Instant::now(),
            peeked: None,
            closing: false,
            unseen: None,
            is_heard: false,
            told: None,
            measuring: HashMap::new(),
            touched: Vec::new(),
            far_clip: None,
            server_clip: None,
            comparing: Arc::default(),
            keeps_tabs: false,
            finder: None,
            room: None,
            looked: Vec::new(),
            syncs: None,
            asker: None,
            under_way: None,
            player: None,
            plays: 0,
            share: None,
            away: None,
            book: own_book(),
            offers: 0,
            coming: None,
            wire: None,
            wires: 0,
            pulled: None,
            watch: None,
            started: Instant::now(),
            tracking: false,
            scale,
            light,
            dev,
            sampler,
            waits,
            rests: false,
            warms: 0,
            holds: !cfg!(test),
            watched: Instant::now(),
            slides: None,
            beat: None,
            rolls: None,
            marks: None,
            doubled: None,
            middle: None,
            hovers: None,
            awake: (false, false),
            full: None,
            slide_keys: Vec::new(),
            summing: None,
            asks_git: Arc::default(),
            ending: Vec::new(),
            counter,
        })
    }

    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// Before the window goes: what is being packed stops and cleans up, and
    /// files that are being copied or moved are finished. False: not yet.
    fn may_close(&mut self) -> bool {
        if let Some(job) = self.view.job.as_ref().filter(|j| !j.copies) {
            job.progress.stop.store(true, Ordering::Relaxed);
        }
        self.view.job.is_none() && self.changing == 0
    }

    /// Whether something would be cut off if the window closed now.
    fn is_busy(&self) -> bool {
        self.view.job.is_some() || self.changing > 0 || self.view.shared.is_some() || self.view.sending.is_some()
    }

    fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        // Whoever does something has read it.
        if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MOUSEWHEEL | WM_MOUSELEAVE | WM_KEYDOWN | WM_SYSKEYDOWN) {
            self.forget_hint();
        }
        // What is meant is where it is seen now.
        if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_KEYDOWN | WM_SYSKEYDOWN) {
            self.rolls = None;
        }
        match msg {
            // Whoever uses it closes the window, and nothing else.
            WM_SYSCOMMAND if wparam.0 & 0xFFF0 == SC_CLOSE as usize && self.goes_on() => self.go_unseen(),
            WM_ENOUGH => {
                // A copy too: it leaves no half file.
                if let Some(job) = &self.view.job {
                    job.progress.stop.store(true, Ordering::Relaxed);
                }
                self.end_sending(true);
                self.close();
            }
            WM_CLOSE => {
                self.keep_tabs();
                self.hide_icon();
                // Whoever closes it has chosen nothing.
                self.answer(&Answer::default());
                // Out of sight nothing is offered, played or listened to.
                (self.view.shared, self.wire) = (None, None);
                if let Some(share) = self.share.take() {
                    share.end();
                }
                self.end_sending(false);
                self.stop_playing();
                // Waits until the file it is at is whole, or gone again.
                self.syncs = None;
                if self.may_close() {
                    return None;
                }
                // Out of sight, and gone as soon as they are done.
                self.closing = true;
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            }
            WM_ENDSESSION => {
                self.keep_tabs();
                self.hide_icon();
                if let Some(share) = self.share.take() {
                    share.end();
                }
                self.end_sending(false);
                self.syncs = None;
                // Windows ends us in a few seconds: time to clean up, not more.
                let until = Instant::now() + Duration::from_secs(4);
                // A copy that is stopped leaves no half file; one that is cut off does.
                if let Some(job) = &self.view.job {
                    job.progress.stop.store(true, Ordering::Relaxed);
                }
                while !self.may_close() && Instant::now() < until {
                    match self.news.recv_timeout(Duration::from_millis(100)) {
                        Ok(News::JobDone(..) | News::Served(..) | News::Cloud(..) | News::Looked(..) | News::Came(..)) => self.view.job = None,
                        Ok(News::FilesDone(..)) => self.changing = self.changing.saturating_sub(1),
                        _ => {}
                    }
                }
                return None;
            }
            WM_SIZE => self.layout(),
            WM_DPICHANGED => {
                self.scale = (wparam.0 & 0xFFFF) as f32 / 96.0;
                // SAFETY: Windows hands over a RECT with this message.
                let r = unsafe { *(lparam.0 as *const RECT) };
                unsafe {
                    let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                self.layout();
            }
            WM_NEWS => self.hear(),
            // What the button at the corner says, and the taskbar. To close it
            // for good others send WM_CLOSE.
            WM_SYSCOMMAND if wparam.0 & 0xFFF0 == SC_CLOSE as usize && self.waits && ready::is_wanted() => self.put_away(),
            WM_SYSCOMMAND => return None,
            // Above whatever has the whole screen, as long as it is used.
            WM_ACTIVATE => {
                // Windows or another program may have changed them meanwhile.
                if wparam.0 & 0xFFFF != 0 && self.view.page == Page::Settings {
                    self.read_switches();
                    self.redraw();
                }
                // Something may have been deleted in another window, or the bin was emptied.
                if wparam.0 & 0xFFFF != 0 && self.view.page == Page::Files && self.view.files.is_home() {
                    self.read_places();
                }
                // What was changed may have been written down meanwhile.
                if wparam.0 & 0xFFFF != 0 && self.view.page == Page::Files {
                    self.look_at_git();
                }
                if wparam.0 & 0xFFFF == 0 && self.view.role == Role::Tasks && !cfg!(test) {
                    unsafe {
                        let _ = SetWindowPos(self.hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                }
                return None;
            }
            WM_SHOW => {
                // Closed, but still finishing a copy: it stays after all.
                (self.closing, self.warms) = (false, 0);
                self.wake();
                self.listen_or_not();
                self.look_for_update();
                if self.syncs.is_none() {
                    self.keep_in_sync();
                }
                self.be_seen(wparam.0 == tray::PRESSED);
                // A test never takes the keyboard from whoever is typing.
                if !cfg!(test) {
                    self.come_forward();
                }
            }
            WM_LANG => {
                lang::begin();
                self.redraw();
            }
            WM_SWITCHED => {
                self.read_switches();
                self.redraw();
            }
            // Asked for often. What was told a while ago may be old by now.
            WM_HEARD if self.told.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) => {
                self.is_heard = true;
                self.redraw();
            }
            reader::WM_SPOKEN => {
                let Some(hit) = self.view.pressed(&self.hits, wparam.0 as i32) else { return Some(LRESULT(0)) };
                match (hit, lparam.0) {
                    (Hit::File(FileHit::Row(row)), reader::LOOK) => {
                        self.view.files.look_at(row);
                        self.redraw();
                    }
                    // In the other pane, or in a list that has only a choice.
                    (hit @ (Hit::File(FileHit::Search | FileHit::Address | FileHit::Box(_)) | Hit::Search), reader::LOOK) => self.press(hit, (false, false)),
                    (_, reader::LOOK) => {}
                    // Pressed, not only chosen: as with a double click. The pane
                    // it is in is the one in use then.
                    (hit @ (Hit::File(FileHit::Row(row)) | Hit::Other(FileHit::Row(row))), reader::PRESS) => {
                        self.press(hit, (false, false));
                        let want = self.view.open_file_row(row);
                        self.carry_out(want);
                    }
                    (hit, what) => self.press(hit, (what == reader::ADD, false)),
                }
            }
            WM_OPEN => {
                if let Some(begin) = SENT.with_borrow_mut(VecDeque::pop_front) {
                    self.begin(begin);
                    self.redraw();
                }
            }
            WM_SETTINGCHANGE => {
                self.light = crate::render::apps_are_light();
                glass(self.hwnd, self.light);
                self.redraw();
                return None;
            }
            WM_TIMER if wparam.0 == WM_RETRY => self.renew(),
            WM_TIMER if wparam.0 == TIMER_GONE => self.look_if_gone(),
            WM_BEAT => self.move_on(),
            WM_TIMER if wparam.0 == TIMER_NEXT => {
                if self.view.slides.as_ref().is_some_and(|s| s.plays) {
                    self.click(Hit::Slide(Slide::Next));
                }
            }
            WM_TIMER if wparam.0 == TIMER_JOB => {
                self.see_the_pace();
                self.rest_timer();
                if self.unseen.is_none() {
                    self.redraw();
                }
            }
            WM_TIMER if wparam.0 == TIMER_UNSEEN => self.see_to_the_icon(),
            // Only while it goes on is there something new to be seen.
            WM_TIMER if wparam.0 == TIMER_PLAY => {
                if self.player.as_ref().is_some_and(|p| Some(p.state()) != self.view.playing) {
                    self.redraw();
                }
            }
            WM_TIMER if wparam.0 == TIMER_PLACES => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), TIMER_PLACES);
                }
                self.read_places();
                if let Some(s) = &self.syncs {
                    s.drives_changed();
                }
            }
            // Something was plugged in or taken out. Windows says so many times.
            WM_DEVICECHANGE => {
                if self.view.role == Role::Files {
                    unsafe {
                        SetTimer(Some(self.hwnd), TIMER_PLACES, PLACES_MS, None);
                    }
                }
                return None;
            }
            // The keys on a mouse's side: back and forward.
            WM_XBUTTONUP => {
                let want = self.view.file_cmd(if (wparam.0 >> 16) & 0xFFFF == 1 { Cmd::Back } else { Cmd::Forward });
                self.carry_out(want);
            }
            // Alt+Enter and Alt+D were taken already: Windows would beep.
            WM_SYSCHAR if self.view.page == Page::Files && matches!(wparam.0 as u8, b'\r' | b'd' | b'D') => {}
            WM_SYSKEYDOWN => {
                let cmd = match VIRTUAL_KEY(wparam.0 as u16) {
                    VK_LEFT => Cmd::Back,
                    VK_RIGHT => Cmd::Forward,
                    VK_UP => Cmd::Up,
                    VK_F10 if mods().1 => Cmd::More,
                    VK_RETURN if self.view.page == Page::Files => Cmd::Properties,
                    // Alt+D
                    VIRTUAL_KEY(0x44) if self.view.page == Page::Files => {
                        self.view.type_address();
                        self.redraw();
                        return Some(LRESULT(0));
                    }
                    _ => return None,
                };
                let want = self.view.file_cmd(cmd);
                self.carry_out(want);
            }
            WM_MOUSEMOVE if self.pressed.as_ref().is_some_and(|p| {
                let ((x, y), at) = (p.at, self.dip(lparam));
                wparam.0 & MK_LBUTTON != 0 && (at.0 - x).abs().max((at.1 - y).abs()) > DRAG_FROM
            }) =>
            {
                let Some(pressed) = self.pressed.take() else { return None };
                if pressed.band {
                    self.view.mods = mods();
                    if self.view.begin_band(pressed.at) {
                        unsafe {
                            SetCapture(self.hwnd);
                            SetTimer(Some(self.hwnd), TIMER_BAND, BAND_MS, None);
                        }
                        self.view.pull(self.dip(lparam));
                        self.redraw();
                    }
                    return Some(LRESULT(0));
                }
                self.view.ptr = Pointer::default();
                // The shell would take one with an odd name for its neighbour.
                let files = Some(self.view.files.chosen()).filter(|all| !all.iter().any(|f| folder::is_mistaken(f))).unwrap_or_default();
                let picture = self.dragged_picture(&files);
                DRAGGED.set((files, picture));
                unsafe {
                    let _ = PostMessageW(Some(self.hwnd), WM_DRAG, WPARAM(0), LPARAM(0));
                }
            }
            drag::WM_DRAG_OVER | drag::WM_DROPPED => return Some(LRESULT(self.dragged_over(msg == drag::WM_DROPPED, wparam, lparam) as isize)),
            drag::WM_DRAG_LEAVE => {
                (self.view.drop_on, self.hovers) = (None, None);
                self.redraw();
            }
            WM_MOUSEMOVE if self.view.aim.is_some() => self.aim(),
            WM_LBUTTONUP if self.view.aim.is_some() => {
                let found = window_below().filter(|w| w.0 != std::process::id());
                self.release();
                if let Some((pid, _)) = found {
                    let want = self.view.find(pid);
                    self.carry_out(want);
                }
            }
            // It was let go of where nobody told us.
            WM_MOUSEMOVE if self.view.holds() && wparam.0 & MK_LBUTTON == 0 => self.release(),
            WM_MOUSEMOVE if self.view.holds() => {
                let at = self.dip(lparam);
                self.view.ptr = Pointer { at: Some(at), down: true };
                self.view.pull(at);
                self.redraw();
            }
            WM_CAPTURECHANGED => {
                self.pulled = None;
                self.let_go();
            }
            WM_TIMER if wparam.0 == TIMER_STILL => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), TIMER_STILL);
                }
                if self.beat.is_none() {
                    self.dev.let_go();
                }
            }
            WM_TIMER if wparam.0 == TIMER_HINT => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), TIMER_HINT);
                }
                self.view.hint = self.view.ptr.at.and_then(|at| self.view.hint_at(&self.hits, at));
                if self.view.hint.is_some() {
                    self.redraw();
                }
            }
            // It goes on scrolling while the pointer rests beyond the edge.
            WM_TIMER if wparam.0 == TIMER_BAND => {
                if let Some(at) = self.view.ptr.at.filter(|_| self.view.holds()) {
                    self.view.pull(at);
                    self.redraw();
                }
            }
            WM_MOUSEMOVE => self.on_move(self.dip(lparam), wparam.0 & MK_LBUTTON != 0),
            // Over a box it is the sign for text, as everywhere in Windows.
            WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT && self.is_over_box() => {
                unsafe { SetCursor(LoadCursorW(None, IDC_IBEAM).ok()) };
                return Some(LRESULT(1));
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.view.ptr = Pointer::default();
                self.redraw();
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let at = self.dip(lparam);
                self.view.ptr = Pointer { at: Some(at), down: true };
                if self.press_box(at, msg == WM_LBUTTONDBLCLK) {
                    return Some(LRESULT(0));
                }
                let hit = self.hit_at(at);
                self.pressed = self.begins_band(at).then_some(Pressed { at, row: None, band: true });
                if hit.as_ref().is_some_and(|h| self.view.hold(h, at.1)) {
                    // It stays in the hand, also outside of the window.
                    unsafe { SetCapture(self.hwnd) };
                    self.redraw();
                    return Some(LRESULT(0));
                }
                if hit == Some(Hit::Aim) {
                    self.view.aim = Some(String::new());
                    unsafe { SetCapture(self.hwnd) };
                    self.redraw();
                    return Some(LRESULT(0));
                }
                if let Some(Hit::File(FileHit::Row(row)) | Hit::Other(FileHit::Row(row))) = &hit {
                    // One of several that are chosen may be the handle to drag
                    // them all: only letting go chooses it alone.
                    let several = matches!(hit, Some(Hit::File(_))) && self.view.files.is_picked(*row) && self.view.files.tab().picked.len() > 1 && mods() == (false, false);
                    if self.pressed.is_none() {
                        self.pressed = Some(Pressed { at, row: several.then_some(*row), band: false });
                    }
                    if several && msg == WM_LBUTTONDOWN {
                        self.redraw();
                        return Some(LRESULT(0));
                    }
                }
                match hit {
                    // A second click on a row opens what is known about it.
                    Some(Hit::Row(pick)) if msg == WM_LBUTTONDBLCLK => {
                        self.view.meant(pick);
                        let want = self.view.key(Key::Enter);
                        self.carry_out(want);
                    }
                    // The first click has chosen it or let go of it already.
                    Some(Hit::TableRow(_)) if msg == WM_LBUTTONDBLCLK => self.redraw(),
                    // The rows may have changed places since the first click.
                    Some(Hit::File(FileHit::Row(row))) if msg == WM_LBUTTONDBLCLK && self.view.files.is_picked(row) => {
                        let want = self.view.open_file_row(row);
                        self.carry_out(want);
                    }
                    Some(hit) => {
                        let on_tab = matches!(hit, Hit::File(FileHit::Tab(_)) | Hit::Other(FileHit::Tab(_)));
                        self.click(hit);
                        if on_tab {
                            self.pulled = Some(Pulled { from: at, out: false });
                            unsafe { SetCapture(self.hwnd) };
                        }
                    }
                    None => self.redraw(),
                }
            }
            WM_LBUTTONUP => {
                self.view.ptr.down = false;
                if let Some(pulled) = self.pulled.take() {
                    self.release();
                    if pulled.out && self.view.files.tabs.len() > 1 {
                        let want = self.view.tab_out(self.view.files.at);
                        self.carry_out(want);
                    }
                    return Some(LRESULT(0));
                }
                // The box may have ended by itself, with its folder.
                if self.view.holds() || unsafe { GetCapture() } == self.hwnd {
                    self.release();
                    return Some(LRESULT(0));
                }
                if let Some(Pressed { row: Some(row), .. }) = self.pressed.take() {
                    self.click(Hit::File(FileHit::Row(row)));
                }
                self.redraw();
            }
            WM_MBUTTONDOWN => self.middle = self.thing_at(self.dip(lparam)).map(|h| h.1),
            WM_MBUTTONUP => {
                // Let go of somewhere else it isn't meant.
                let hit = self.thing_at(self.dip(lparam)).map(|h| h.1);
                if let Some(hit) = self.middle.take().filter(|m| Some(m) == hit.as_ref()) {
                    let want = self.view.middle_click(hit);
                    self.carry_out(want);
                }
            }
            WM_RBUTTONUP => {
                let at = self.dip(lparam);
                if let Some((hit, on)) = self.box_at(at) {
                    self.view.mods = (false, false);
                    let want = self.view.right_click_box(hit, at, on.map(|o| o.1));
                    self.carry_out(want);
                    return Some(LRESULT(0));
                }
                let hit = self.thing_at(at).map(|h| h.1);
                self.view.mods = mods();
                let want = self.view.right_click(hit, at);
                self.carry_out(want);
            }
            WM_MOUSEWHEEL => {
                let turns = f32::from(((wparam.0 >> 16) & 0xFFFF) as i16) / WHEEL_DELTA as f32;
                if is_held(VK_CONTROL) && self.view.page == Page::Files {
                    self.rolls = None;
                    self.view.zoom(turns > 0.0);
                    self.redraw();
                    return Some(LRESULT(0));
                }
                // A touchpad sends little bits by itself: those are smooth already.
                if turns.abs() >= 1.0 && self.view.rolls() {
                    // A turn the other way is meant at once.
                    let of = self.view.turned();
                    let before = self.rolls.filter(|r| r.of == of && r.left * turns > 0.0);
                    self.rolls = Some(Roll { left: before.map_or(0.0, |r| r.left) + turns, since: before.map_or_else(Instant::now, |r| r.since), of });
                } else {
                    self.turn_wheel(turns);
                }
                self.redraw();
            }
            WM_KEYDOWN => return self.on_key(VIRTUAL_KEY(wparam.0 as u16)),
            WM_CHAR => self.on_char(wparam.0 as u16),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn dip(&self, lparam: LPARAM) -> (f32, f32) {
        let part = |shift: u32| f32::from(((lparam.0 >> shift) & 0xFFFF) as i16) / self.scale;
        (part(0), part(16))
    }

    /// Whether the mouse is over something one can type into.
    fn is_over_box(&self) -> bool {
        let mut at = POINT::default();
        unsafe { GetCursorPos(&mut at).is_ok() && ScreenToClient(self.hwnd, &mut at).as_bool() && self.box_at((at.x as f32 / self.scale, at.y as f32 / self.scale)).is_some() }
    }

    /// What is under a point: the topmost. The room beside a name is its row.
    fn hit_at(&self, (x, y): (f32, f32)) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, h)| r.contains(x, y) && !matches!(h, Hit::File(FileHit::Beside(_)) | Hit::Other(FileHit::Beside(_)))).map(|(_, h)| h.clone())
    }

    /// The same where a file is meant as a whole, with where it is.
    fn thing_at(&self, (x, y): (f32, f32)) -> Option<(RectF, Hit)> {
        let part = |h: &Hit| matches!(h, Hit::File(FileHit::Beside(_) | FileHit::Tick(_)) | Hit::Other(FileHit::Beside(_) | FileHit::Tick(_)));
        self.hits.iter().rev().find(|(r, h)| r.contains(x, y) && !part(h)).cloned()
    }

    /// Whether a box can be drawn from here: beside the files, and beside the
    /// name of one that isn't chosen. A chosen one is dragged.
    fn begins_band(&self, (x, y): (f32, f32)) -> bool {
        let Some((_, hit)) = self.hits.iter().rev().find(|(r, _)| r.contains(x, y)) else { return false };
        match hit {
            Hit::File(FileHit::Blank) | Hit::Other(FileHit::Blank) => true,
            Hit::File(FileHit::Beside(row)) => !self.view.files.is_picked(*row),
            Hit::Other(FileHit::Beside(row)) => self.view.other.as_ref().is_some_and(|o| !o.is_picked(*row)),
            _ => false,
        }
    }

    /// Says whose window is under the pointer.
    fn aim(&mut self) {
        unsafe {
            SetCursor(LoadCursorW(None, IDC_CROSS).ok());
        }
        let name = window_below().filter(|w| w.0 != std::process::id()).map(|w| w.1).unwrap_or_default();
        if self.view.aim.as_ref() != Some(&name) {
            self.view.aim = Some(name);
            self.redraw();
        }
    }

    /// The button came up: the mouse is everybody's again.
    fn release(&mut self) {
        self.let_go();
        unsafe {
            let _ = ReleaseCapture();
        }
        self.redraw();
    }

    /// The scroll bar or the box is let go of.
    fn let_go(&mut self) {
        self.marks = None;
        self.view.aim = None;
        self.view.let_go();
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_BAND);
        }
    }

    /// Draws again only when the pointer is over something else now, or over
    /// a graph, which follows it.
    fn on_move(&mut self, at: (f32, f32), down: bool) {
        if !self.tracking {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
            self.tracking = unsafe { TrackMouseEvent(&mut t).is_ok() };
        }
        if let Some(pulled) = self.pulled.filter(|_| down) {
            return self.pull_tab(pulled, at);
        }
        if let Some(room) = self.marks.filter(|_| down) {
            if let Some(drawn) = self.text.boxes.in_part(room) {
                self.view.point(drawn.letter_at(at.0), Point::UpTo);
                self.redraw();
            }
            return;
        }
        let under = |at: Option<(f32, f32)>| at.and_then(|(x, y)| self.hits.iter().rposition(|(r, _)| r.contains(x, y)));
        let was = (under(self.view.ptr.at), self.view.ptr.down);
        let now = (under(Some(at)), down);
        let graph = matches!(self.view.page, Page::Performance | Page::History) && now.0.is_none();
        self.view.ptr = Pointer { at: Some(at), down };
        // Each move begins the wait anew, until the pointer rests.
        let read = self.view.hint.as_ref().is_some_and(|h| h.at.contains(at.0, at.1));
        if !read {
            self.forget_hint();
            if !down {
                unsafe { SetTimer(Some(self.hwnd), TIMER_HINT, hints::RESTS_MS, None) };
            }
        }
        if was != now || graph {
            self.redraw();
        }
    }

    fn forget_hint(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_HINT);
        }
        if self.view.hint.take().is_some() {
            self.redraw();
        }
    }

    /// A tab goes along with the mouse: among the others, or far enough away for
    /// a window of its own.
    fn pull_tab(&mut self, pulled: Pulled, at: (f32, f32)) {
        const FAR: f32 = 48.0;
        let out = (at.1 - pulled.from.1).abs() > FAR || at.0 < 0.0 || at.0 > self.view.size.0;
        self.pulled = Some(Pulled { out, ..pulled });
        unsafe {
            SetCursor(LoadCursorW(None, if out && self.view.files.tabs.len() > 1 { IDC_SIZEALL } else { IDC_ARROW }).ok());
        }
        let over = |r: &RectF| (r.x..r.right()).contains(&at.0);
        let to = self.hits.iter().find_map(|(r, h)| match h {
            Hit::File(FileHit::Tab(i)) if over(r) => Some(*i),
            _ => None,
        });
        if let Some(to) = to.filter(|to| !out && *to != self.view.files.at) {
            self.view.files.move_tab(to);
            self.redraw();
        }
    }

    fn on_key(&mut self, vk: VIRTUAL_KEY) -> Option<LRESULT> {
        if self.view.slides.is_some() {
            let want = if vk == VK_SPACE { self.view.click(Hit::Slide(Slide::Play)) } else { self.view.key(key_of(vk)?) };
            self.carry_out(want);
            return Some(LRESULT(0));
        }
        let ctrl = is_held(VK_CONTROL);
        // As in every box of Windows: with Ctrl by words, and Insert for the clipboard.
        if vk == VK_INSERT && (ctrl || mods().1) {
            let want = if ctrl && self.view.copies_text() { Want::Text(Text::Copy) } else if !ctrl && self.view.takes_text() { Want::Text(Text::Paste) } else { Want::Nothing };
            self.carry_out(want);
            return Some(LRESULT(0));
        }
        if ctrl && matches!(vk, VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_DELETE) {
            self.view.mods = mods();
            let want = self.view.box_key(key_of(vk)?)?;
            self.carry_out(want);
            return Some(LRESULT(0));
        }
        if ctrl {
            let pages = [Page::Processes, Page::Performance, Page::History, Page::Connections, Page::InUse, Page::Startup, Page::Services, Page::Tasks, Page::Disks, Page::Settings];
            let at = pages.iter().position(|p| *p == self.view.page).unwrap_or(0);
            if self.view.page == Page::Files && self.view.files.ask.is_none() {
                let shift = mods().1;
                if matches!(vk, VK_ADD | VK_OEM_PLUS | VK_SUBTRACT | VK_OEM_MINUS) {
                    self.view.zoom(matches!(vk, VK_ADD | VK_OEM_PLUS));
                    self.redraw();
                    return Some(LRESULT(0));
                }
                let cmd = match vk.0 as u8 {
                    // In the search box these are about the text.
                    b'L' => {
                        self.view.type_address();
                        self.redraw();
                        return Some(LRESULT(0));
                    }
                    // While an address is typed, the letters are about that.
                    _ if self.view.address.is_some() => None,
                    b'C' if self.view.copies_text() => None,
                    b'C' => Some(Cmd::Copy),
                    b'X' | b'V' if self.view.types_text() => None,
                    b'A' | b'Z' | b'Y' if self.view.types_text() && !self.view.searching => None,
                    b'X' => Some(Cmd::Cut),
                    b'V' => Some(Cmd::Paste),
                    b'A' if shift => Some(Cmd::Invert),
                    b'A' if self.view.searching && !self.view.search.text.is_empty() => None,
                    b'A' => Some(Cmd::SelectAll),
                    b'D' => Some(Cmd::Duplicate),
                    b'T' if shift => Some(Cmd::Reopen),
                    b'T' => Some(Cmd::NewTab),
                    b'W' => Some(Cmd::CloseTab),
                    b'N' if shift => Some(Cmd::NewFolder),
                    b'H' => Some(Cmd::Hidden),
                    b'Z' if mods().1 => Some(Cmd::Redo),
                    b'Z' => Some(Cmd::Undo),
                    b'Y' => Some(Cmd::Redo),
                    b'P' => Some(Cmd::Preview),
                    b'G' => Some(Cmd::Grid),
                    _ => None,
                };
                if let Some(cmd) = cmd {
                    let want = self.view.file_cmd(cmd);
                    self.carry_out(want);
                    return Some(LRESULT(0));
                }
            }
            if self.view.role == Role::Files {
                let (n, all) = (self.view.files.at, self.view.files.tabs.len());
                let to = match vk {
                    VK_TAB => (n + 1) % all,
                    VIRTUAL_KEY(n @ 0x31..=0x39) => usize::from(n - 0x31).min(all - 1),
                    VIRTUAL_KEY(0x46) => {
                        self.view.begin_search();
                        self.redraw();
                        return Some(LRESULT(0));
                    }
                    _ => return None,
                };
                self.click(Hit::File(FileHit::Tab(to)));
                return Some(LRESULT(0));
            }
            // Ctrl+N
            if vk == VIRTUAL_KEY(0x4E) {
                self.click(Hit::RunTask);
                return Some(LRESULT(0));
            }
            let to = match vk {
                VK_TAB => (at + 1) % pages.len(),
                // Ctrl+1 to 9.
                VIRTUAL_KEY(n @ 0x31..=0x39) => usize::from(n - 0x31),
                // Ctrl+F
                VIRTUAL_KEY(0x46) => {
                    self.view.searching = true;
                    self.redraw();
                    return Some(LRESULT(0));
                }
                _ => return None,
            };
            self.click(Hit::Page(pages[to.min(pages.len() - 1)]));
            return Some(LRESULT(0));
        }
        self.view.mods = mods();
        let cmd = match vk {
            VK_F2 => Some(Cmd::Rename),
            VK_F5 => Some(Cmd::Refresh),
            VK_F6 => Some(Cmd::OtherPane),
            VK_TAB if self.view.files.ask.is_none() => Some(Cmd::OtherPane),
            VK_F7 => Some(Cmd::TwoPanes),
            VK_APPS => Some(Cmd::More),
            _ => None,
        };
        let want = match cmd {
            Some(cmd) => self.view.file_cmd(cmd),
            None => self.view.key(key_of(vk)?),
        };
        self.carry_out(want);
        Some(LRESULT(0))
    }

    fn on_char(&mut self, unit: u16) {
        const CTRL_A: u16 = 0x01;
        const CTRL_C: u16 = 0x03;
        const CTRL_X: u16 = 0x18;
        const CTRL_V: u16 = 0x16;
        const BACKSPACE: u16 = 0x08;
        const CTRL_BACKSPACE: u16 = 0x7F;
        if self.view.slides.is_some() {
            return;
        }
        // In the explorer these are about files, and were handled as keys.
        let files = self.view.page == Page::Files && self.view.files.ask.is_none() && self.view.address.is_none();
        let want = match unit {
            CTRL_A if files && !self.view.types_text() => return,
            CTRL_A => {
                self.view.choose_all();
                Want::Nothing
            }
            CTRL_C => Want::Text(Text::Copy),
            CTRL_X => Want::Text(Text::Cut),
            CTRL_V if files && !self.view.types_text() => return,
            // A file copied in Explorer, or its path, on the page that asks for one.
            CTRL_V if self.view.page == Page::InUse => {
                if let Some(path) = shell::file_on_clipboard(self.hwnd) {
                    self.who_holds(path);
                }
                return;
            }
            CTRL_V => Want::Text(Text::Paste),
            BACKSPACE => self.view.delete(false),
            CTRL_BACKSPACE => self.view.delete(true),
            0x20 if self.view.types_text() && !self.view.searching => self.view.insert(" "),
            0x20 if files && self.view.search.text.is_empty() => self.view.file_cmd(Cmd::Preview),
            // A space starts no search, but may be part of an answer.
            0x20 if self.view.search.text.is_empty() && self.view.files.ask.is_none() && self.view.address.is_none() => return,
            // An emoji's halves mean nothing one by one, and name no app.
            u if u >= 0x20 && !(0xD800..0xE000).contains(&u) => match char::from_u32(u.into()) {
                Some(c) => self.view.insert(c.encode_utf8(&mut [0; 4])),
                None => return,
            },
            _ => return,
        };
        self.carry_out(want);
    }

    fn click(&mut self, hit: Hit) {
        self.press(hit, mods());
    }

    /// What can be done with the text in the box that is typed into.
    fn on_text(&mut self, what: Text) {
        let want = match what {
            Text::All => {
                self.view.choose_all();
                Want::Nothing
            }
            Text::Cut | Text::Copy => {
                let Some(text) = self.view.chosen_text() else { return };
                if let Err(e) = shell::copy_text(self.hwnd, &text) {
                    // What isn't on the clipboard isn't taken away.
                    crate::log::debug(&format!("copying failed: {e}"));
                    return;
                }
                if what == Text::Copy { Want::Nothing } else { self.view.delete(false) }
            }
            // A file or folder that was copied has no text: its path goes in the address.
            Text::Paste => match shell::text_on_clipboard(self.hwnd).or_else(|| self.copied_path()) {
                Some(text) => self.view.insert(&text),
                None => return,
            },
        };
        self.carry_out(want);
    }

    fn copied_path(&self) -> Option<String> {
        self.view.address.as_ref()?;
        let (files, _) = shell::files_on_clipboard(self.hwnd)?;
        files.first().map(|f| f.display().to_string())
    }

    /// The box under the pointer: what was clicked, where its text is, and which
    /// letter of it. The last two are missing where nothing is in it yet.
    fn box_at(&self, (x, y): (f32, f32)) -> Option<(Hit, Option<(RectF, usize)>)> {
        let (r, hit) = self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).filter(|(_, h)| View::is_box(h))?;
        Some((hit.clone(), self.text.boxes.in_part(*r).map(|d| (d.room, d.letter_at(x)))))
    }

    /// The button goes down on a box. Once puts the caret there, twice chooses the
    /// word, three times all of it.
    fn press_box(&mut self, at: (f32, f32), twice: bool) -> bool {
        let Some((hit, on)) = self.box_at(at) else { return false };
        let soon = Duration::from_millis(unsafe { GetDoubleClickTime() }.into());
        // Somewhere else it is the first click of its own.
        let is_same = |(x, y): (f32, f32)| (x - at.0).abs() < 4.0 && (y - at.1).abs() < 4.0;
        let thrice = !twice && self.doubled.take().is_some_and(|(since, there)| since.elapsed() < soon && is_same(there));
        self.press(hit, mods());
        let Some((room, letter)) = on else { return true };
        if thrice {
            self.view.choose_all();
        } else {
            self.view.point(letter, if twice { Point::Word } else if mods().1 { Point::UpTo } else { Point::Here });
            self.doubled = twice.then(|| (Instant::now(), at));
            // Pulled on from here it chooses, also outside of the box.
            self.marks = (!twice).then_some(room);
            unsafe { SetCapture(self.hwnd) };
        }
        self.redraw();
        true
    }

    /// A click with Ctrl and Shift as they are said to be.
    fn press(&mut self, hit: Hit, mods: (bool, bool)) {
        self.view.mods = mods;
        let (sized, comparing) = (self.view.files.sized, self.view.comparing);
        let want = self.view.click(hit);
        self.carry_out(want);
        if self.view.comparing != comparing {
            self.compare();
        }
        // Switched on or off for what is shown already.
        if self.view.files.sized != sized {
            self.view.show_sizes();
            self.measure(self.view.files.tab().id);
        }
    }

    /// Does what the view wants done, and shows how it went.
    fn carry_out(&mut self, want: Want) {
        let now = self.now_ms();
        match want {
            Want::Nothing => {}
            Want::Close(procs) => {
                self.view.asked(endtask::close(&procs), now);
                self.watch(procs);
            }
            Want::Force(procs) => {
                let ended = endtask::force(&procs);
                self.view.forced(ended, now);
                // On the first page the row itself says how it went.
                if ended < procs.len() && self.view.page != Page::Processes {
                    self.view.pages.trouble = Some(format!("{} couldn't be ended. Windows or an administrator runs it.", crate::taskmgr::words::count(procs.len() - ended, "process", "processes")));
                }
                self.watch(procs);
            }
            Want::CloseAndForce(close, force) => {
                self.view.asked(endtask::close(&close) + endtask::force(&force), now);
                self.watch(close.into_iter().chain(force).collect());
            }
            Want::Many(all) => all.into_iter().for_each(|w| self.carry_out(w)),
            Want::Pause(procs, on) => {
                if endtask::pause(&procs, on) < procs.len() {
                    crate::log::debug("not all of them were paused, or went on");
                }
                if let Some(s) = &self.sampler {
                    s.read_now();
                }
            }
            Want::Columns => {
                self.listen_or_not();
                if let Err(e) = columns::save(&self.view.columns) {
                    crate::log::debug(&format!("the columns weren't kept: {e}"));
                }
            }
            Want::Rule(program, rule) => {
                let done = rules::set(&program, rule);
                self.view.rules = rules::load();
                if let Err(e) = done {
                    self.view.pages.trouble = Some(format!("The rule wasn't kept: {e}"));
                }
            }
            Want::Play => self.play(),
            Want::StopShare => self.share = None,
            Want::PauseSending(number, on) => {
                if let Some(offer) = &self.away {
                    offer.pause(number, on);
                }
                self.see_the_pace();
            }
            Want::TurnAway(number) => {
                if let Some(offer) = &self.away {
                    offer.turn_away(number);
                }
                self.see_the_pace();
            }
            Want::PauseJob => {
                if let Some(job) = self.view.job.as_ref().filter(|j| j.pauses) {
                    job.progress.paused.fetch_xor(true, Ordering::Relaxed);
                }
                self.see_the_pace();
            }
            Want::StopSending => {
                self.away = None;
                self.rest_timer();
                self.read_cut_off();
            }
            Want::GoOn(id) => self.go_on(id),
            Want::GiveUp(id) => self.give_up(id),
            Want::Ready(on) => {
                match ready::want(on) {
                    Ok(()) => {
                        self.view.waits = on;
                        self.tell_the_other(WM_SWITCHED);
                        self.waits = self.view.role == Role::Tasks && ready::may_wait();
                        // Said in the explorer's window it is meant for the other one.
                        if self.view.role == Role::Files {
                            shell::aside("ready", move || if on { ready::prepare() } else { ready::send_away_waiting() });
                        }
                    }
                    Err(e) => self.view.pages.trouble = Some(format!("That wasn't kept: {e}")),
                }
            }
            Want::Listen => self.listen(false),
            Want::Seek(part) => self.tell_player(|p| p.seek(part)),
            Want::Mute => self.tell_player(play::Player::mute),
            Want::Install => {
                self.view.pages.trouble = None;
                self.view.working = true;
                let post = self.post.clone();
                shell::aside("install", move || post.send(News::Installed(setup::install())));
            }
            Want::Stay => {
                self.view.pages.trouble = None;
                self.view.working = true;
                let post = self.post.clone();
                shell::aside("stay", move || post.send(News::Installed(setup::stay())));
            }
            Want::PeekPage(path, at) => {
                let post = self.post.clone();
                shell::aside("page", move || {
                    let page = peek::page(&path, at);
                    post.send(News::Page(path, at, page));
                });
            }
            Want::Browse(address) => shell::browse(address),
            Want::LookForUpdate | Want::InstallUpdate if crate::stand_in::is_alone() => {
                (self.view.working, self.view.update) = (false, Status::Unknown);
                self.view.pages.trouble = Some("This one only stands in for Task Manager. Open PixelR for that.".into());
            }
            // The window closes for it, and everything in it would stop.
            Want::InstallUpdate if self.is_busy() => {
                self.view.working = false;
                self.view.pages.trouble = Some("Something is still running here. Let it finish first.".into());
            }
            Want::LookForUpdate => {
                let post = self.post.clone();
                shell::aside_waiting("update", move || post.send(News::Update(update::look())));
            }
            Want::Updates(on) => match update::want(on) {
                Ok(()) => {
                    self.view.updates = on;
                    self.tell_the_other(WM_SWITCHED);
                }
                Err(e) => self.view.pages.trouble = Some(format!("That wasn't kept: {e}")),
            },
            Want::InstallUpdate => {
                self.view.pages.trouble = None;
                let post = self.post.clone();
                shell::aside("renew", move || post.send(News::Renewed(update::install())));
            }
            Want::Leave(all) => {
                self.view.pages.trouble = None;
                self.view.working = true;
                let post = self.post.clone();
                shell::aside("leave", move || post.send(News::Left(setup::leave(all))));
            }
            // The last tab was closed, and with it the window.
            Want::Enough if self.goes_on() => self.go_unseen(),
            Want::Enough => self.close(),
            Want::PinBar => {
                let post = self.post.clone();
                shell::aside("pin", move || {
                    let done = shell::pin();
                    post.send(News::Pinned(done.or_else(shell::pinned)));
                });
            }
            Want::ServiceAgain(name) => self.service(move || services::restart(&name)),
            Want::ServiceStart(name, start) => self.service(move || services::set_start(&name, start)),
            // Where folders open in PixelR, this one does too.
            Want::Show(path) if self.view.defaults.folders => start::another(Role::Files, &Begin::File(path.into())),
            Want::Folder(path) => start::another(Role::Files, &Begin::Folder(path)),
            Want::RunTask => {
                let hwnd = self.hwnd.0 as isize;
                shell::aside("run", move || shell::run_box(HWND(hwnd as *mut _)));
            }
            Want::RestartExplorer => shell::aside("explorer", || {
                shell::restart_explorer();
                // The new one writes down its icon again.
                defaults::settle(Duration::from_secs(60));
            }),
            Want::OtherWindow => start::another(if self.view.role == Role::Files { Role::Tasks } else { Role::Files }, &Begin::Usual),
            Want::Show(path) => shell::show_in_folder(path),
            Want::Online(name) => shell::search_online(&name),
            Want::Text(what) => self.on_text(what),
            Want::Copy(text) => {
                if let Err(e) = shell::copy_text(self.hwnd, &text) {
                    crate::log::debug(&format!("copying failed: {e}"));
                }
            }
            Want::Elevate => {
                let post = self.post.clone();
                shell::aside("elevate", move || {
                    if shell::restart_as_admin(&format!("{} {}", crate::AFTER, std::process::id())) {
                        post.send(News::Replaced);
                    }
                });
            }
            Want::Background(on) => {
                match autostart::set(on) {
                    Ok(()) if on => crate::background::start(),
                    Ok(()) => crate::background::stop(),
                    Err(e) => crate::log::debug(&format!("the sign-in entry wasn't changed: {e}")),
                }
                self.view.background = autostart::is_on();
                self.tell_the_other(WM_SWITCHED);
            }
            Want::Lang(l) => {
                if let Err(e) = lang::choose(l) {
                    self.view.pages.trouble = Some(e.to_string());
                }
                // The other window speaks the same.
                self.tell_the_other(WM_LANG);
            }
            Want::Remember(on) => {
                self.view.remembers = on;
                let mut now: Remembered = crate::kept::load(&tabs_file()).unwrap_or_default();
                now.off = !on;
                if let Err(e) = crate::kept::save(&tabs_file(), &now) {
                    self.view.pages.trouble = Some(e.to_string());
                }
            }
            Want::Smooth(on) => {
                if let Err(e) = crate::ui::spring::want(on) {
                    self.view.pages.trouble = Some(format!("That wasn't kept: {e}"));
                }
                self.view.smooth = on;
                self.tell_the_other(WM_SWITCHED);
            }
            Want::NetOfDay(day) => {
                let post = self.post.clone();
                shell::aside("network", move || network::on_day(day, counter::now_ms(), counter::offset_ms(), |apps| post.send(News::NetworkOf(day, apps))));
            }
            Want::Default(what, on) => {
                let post = self.post.clone();
                shell::aside("defaults", move || post.send(News::Defaults(defaults::switch(what, on))));
            }
            Want::Read(Page::Files) => {
                self.watch_room();
                let want = self.view.files.refresh();
                // Home does so by itself.
                if self.view.files.tab().place != Place::Home {
                    self.read_places();
                }
                self.explore(want);
                // The other pane, when the window opens with two.
                if let Some(want) = self.view.other.as_mut().map(Files::refresh) {
                    self.explore(want);
                }
            }
            Want::Read(page) => self.read(page),
            Want::File(want) => self.explore(want),
            Want::StopJob => {
                if let Some(job) = &self.view.job {
                    job.progress.stop.store(true, Ordering::Relaxed);
                }
            }
            Want::Startup { place, name, on } => {
                let done = startup::set(place, &name, on);
                self.tell(done);
                self.read(Page::Startup);
            }
            Want::Service { name, run } => self.service(move || services::set_running(&name, run)),
            Want::Priority(pid, p) => {
                let done = details::set_priority(pid, p);
                self.tell(done);
                self.keep_rule(pid);
                self.read(Page::Details);
            }
            Want::Cores(pid, cores) => {
                let done = details::set_cores(pid, cores);
                self.tell(done);
                self.keep_rule(pid);
                self.read(Page::Details);
            }
            Want::Cut(local, remote) => {
                let done = sockets::cut(local, remote);
                self.tell(done);
                self.read(Page::Connections);
            }
            Want::StartTask(path) => self.scheduler(move || tasks::run_now(&path)),
            Want::TaskOn(path, on) => self.scheduler(move || tasks::set_on(&path, on)),
            Want::Efficient(pid, on) => {
                let done = details::set_efficient(pid, on);
                self.tell(done);
                self.keep_rule(pid);
                self.read(Page::Details);
            }
        }
        if self.view.page == Page::History && !self.asked_network {
            self.asked_network = true;
            let post = self.post.clone();
            shell::aside("network", move || network::ask(counter::now_ms(), counter::offset_ms(), |p| post.send(News::Network(p))));
        }
        self.redraw();
    }

    /// Has something done with a service, and shows them as they are then.
    fn service(&mut self, job: impl FnOnce() -> Result<()> + Send + 'static) {
        self.view.pages.trouble = None;
        let post = self.post.clone();
        shell::aside("service", move || {
            if let Err(e) = job() {
                post.send(News::Trouble(e.message()));
            }
            // It takes a moment to start or stop.
            for wait in [200, 800, 2000] {
                std::thread::sleep(Duration::from_millis(wait));
                post.send(News::Services(services::all()));
            }
        });
    }

    fn close(&self) {
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    /// What was set on a process stays for its app, where that is wanted.
    fn keep_rule(&mut self, id: ProcId) {
        let Some(program) = self.view.path_of(id).filter(|p| self.view.rules.of(p).is_some()) else { return };
        // One that has just ended says nothing.
        let now = Some(details::read(id.pid)).filter(|d| d.priority.is_some());
        let Some(rule) = now.map(|d| Rule::of(&program, &d)) else { return };
        self.carry_out(Want::Rule(program, Some(rule)));
    }

    /// Has the scheduler do something, and shows its tasks as they are then.
    fn scheduler(&mut self, job: impl FnOnce() -> Result<()> + Send + 'static) {
        self.view.pages.trouble = None;
        let post = self.post.clone();
        shell::aside("scheduler", move || {
            if let Err(e) = job() {
                let denied = e.code() == ERROR_ACCESS_DENIED.to_hresult();
                post.send(News::Trouble(if denied { "Only an administrator can do that. Services has a button that restarts PixelR as one.".into() } else { e.message() }));
            }
            // One that was started runs a moment later.
            for wait in [0, 1000] {
                std::thread::sleep(Duration::from_millis(wait));
                post.send(News::Tasks(tasks::all()));
            }
        });
    }

    /// Shows what a start asked for.
    fn begin(&mut self, begin: Begin) {
        let want = match begin {
            Begin::Usual | Begin::Alone(_) | Begin::Ready => return,
            Begin::Folder(folder) => self.view.come_to(folder, None),
            Begin::File(file) => match file.parent() {
                Some(folder) => self.view.come_to(folder.into(), Some(&file)),
                None => return,
            },
            Begin::WhoHolds(path) => return self.who_holds(path),
            Begin::Install(update) => {
                self.view.welcome = Some(setup::Stage::Install { update });
                return self.redraw();
            }
            Begin::Leave(leaving) => {
                self.view.welcome = Some(setup::Stage::Leave(leaving));
                return self.redraw();
            }
            Begin::Welcome => {
                self.view.welcome = Some(setup::Stage::Choose);
                self.view.click(Hit::Page(Page::Settings))
            }
            Begin::Pick(ask) => {
                // Its own choice; else where one was last for it.
                let own = ask.folder.clone().map(PathBuf::from);
                let folder = if ask.folder_from_app == Some(true) { own } else { asker::last_folder(&ask.app).or(own) };
                self.view.files.pick = Some(Pick::new(*ask));
                match folder {
                    Some(folder) => self.view.come_to(folder, None),
                    None => return self.redraw(),
                }
            }
            Begin::Place(start::OWN_FILES) => self.view.come_to(shell::home(), None),
            Begin::Place(start::NETWORK) => self.view.click(Hit::Shortcut(far::NETWORK.into())),
            Begin::Place(_) => self.view.click(Hit::Home),
        };
        self.carry_out(want);
    }

    /// The user's folders, the drives and what else is plugged in.
    fn read_places(&self) {
        let post = self.post.clone();
        shell::aside("places", move || {
            post.send(News::Shortcuts(shell::shortcuts()));
            // What is in the bin of whoever runs a test, and what they have opened, is nobody's business.
            if !cfg!(test) {
                post.send(News::Kept(recent::load(), searches::load()));
                post.send(News::Bin(bin::held()));
            }
        });
    }

    /// From now on it is seen how full the drives are, whoever changes that.
    fn watch_room(&mut self) {
        // What is on the PC of whoever runs a test is nobody's business.
        if self.room.is_some() || self.view.role != Role::Files || cfg!(test) {
            return;
        }
        let (post, hwnd) = (self.post.clone(), self.hwnd.0 as isize);
        let is_seen = move || unsafe { IsWindowVisible(HWND(hwnd as *mut c_void)).as_bool() && !IsIconic(HWND(hwnd as *mut c_void)).as_bool() };
        self.room = room::Watcher::start(is_seen, move |t| post.send(News::Room(t))).inspect_err(|e| crate::log::debug(&format!("how full the drives are is only read now and then: {e}"))).ok();
    }

    /// Something was done here that may have changed it.
    fn look_at_room(&self) {
        if let Some(room) = &self.room {
            room.look();
        }
    }

    /// Has the file names ready to be searched.
    fn start_finder(&mut self) {
        if self.finder.is_none() {
            let post = self.post.clone();
            self.finder = Finder::start(names_file(), index::drives(), shell::home(), move |a| post.send(News::Found(a))).inspect_err(|e| crate::log::debug(&format!("no search: {e}"))).ok();
        }
    }

    /// Does what the explorer wants.
    fn explore(&mut self, want: explorer::Want) {
        use explorer::Want;
        let post = self.post.clone();
        match want {
            Want::Nothing => {}
            Want::Say(why) => self.view.file_trouble = Some(why),
            Want::Picked(files) => self.give(&files),
            Want::WindowsPick => {
                if let Some(pick) = &self.view.files.pick
                    && let Err(e) = asker::give_windows(&pick.ask.app)
                {
                    crate::log::debug(&format!("the program isn't written down: {e}"));
                }
                self.answer(&Answer { windows: true, ..Answer::default() });
                self.close();
            }
            Want::Again(id, place) => {
                self.looked.retain(|l| l.0 != place);
                self.look_through(id, place);
            }
            Want::Read(id, Place::Server(spot)) => shell::aside("server", move || {
                let list = server::list(&spot);
                let place = Place::Server(spot.clone());
                match list {
                    Err(server::Fail::SignIn { wrong }) => post.send(News::WhoIsThere(id, spot, wrong)),
                    Err(server::Fail::NewKey(key)) => post.send(News::NewServer(id, spot, key)),
                    other => post.send(News::Listing(id, place, other.map_err(|e| e.words()))),
                }
            }),
            Want::Read(id, place) if place.takes_long() => self.look_through(id, place),
            Want::Read(id, place) => {
                // How full the drives are changes with everything that is done.
                if place == Place::Home {
                    self.read_places();
                }
                // Only the pane in use is watched.
                if let Place::Folder(dir) = &place && self.view.files.tab().id == id {
                    let changed = post.clone();
                    self.watch = Watch::start(dir.clone(), move |dir| changed.send(News::Changed(dir)));
                }
                let hwnd = self.hwnd.0 as isize;
                // Once more when Windows has asked for a password that was missing.
                fn reached<T>(path: &std::path::Path, hwnd: isize, read: impl Fn() -> Result<T>) -> std::result::Result<T, String> {
                    match read() {
                        Err(e) if far::sign_in(path, &e, HWND(hwnd as *mut _)) => read().map_err(|e| e.message()),
                        other => other.map_err(|e| e.message()),
                    }
                }
                shell::aside("folder", move || {
                    let list = match &place {
                        // Its tiles are the folders and drives, which are read beside this.
                        Place::Home => Ok(Listing::default()),
                        Place::Folder(dir) => reached(dir, hwnd, || folder::read(dir)),
                        Place::Far(f) => reached(std::path::Path::new(&f.name), hwnd, || far::list(f)),
                        Place::Inside { archive, folder } => archive::list(archive, None).map(|items| explorer::inside(&items, folder)).map_err(|e| e.words()),
                        Place::Same(_) | Place::Map(_) | Place::Server(_) => Ok(Listing::default()),
                    };
                    post.send(News::Listing(id, place, list));
                });
            }
            Want::Open(path) => {
                // Programs and web pages are no files one works on.
                if path.is_absolute() && !far::is_far(&path) && !menu::is_program(&path) {
                    self.note(vec![path.clone()], Vec::new());
                }
                shell::open_file(path);
            }
            Want::OpenWith(path) | Want::RunAs(path) if folder::is_mistaken(&path) => {
                self.view.file_trouble = Some("A name that ends with a dot or a space has to be renamed first.".into());
            }
            Want::OpenWith(path) => {
                let hwnd = self.hwnd.0 as isize;
                self.note(vec![path.clone()], Vec::new());
                shell::aside("open with", move || {
                    if let Err(why) = shell::open_with(hwnd, &path) {
                        post.send(News::Trouble(why));
                    }
                });
            }
            Want::RunAs(path) => shell::aside("run as", move || {
                if let Err(why) = shell::run_as_admin(&path) {
                    post.send(News::Trouble(why));
                }
            }),
            Want::Sum(file) => {
                // One thing after the other; reading changes nothing, so what can be done again stays.
                if self.view.job.is_some() {
                    return self.view.files.set_sum(&file, Err("Something else is still being done. Look again when it is.".into()));
                }
                let progress = Arc::new(Progress::default());
                self.summing = Some(progress.clone());
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                self.show_job(Job { title: format!("Reading {}", lang::named(&name)), progress: progress.clone(), copies: false, pauses: false, since: Instant::now() });
                shell::aside("sum", move || {
                    let sum = sums::of(&file, &progress);
                    post.send(News::Summed(file, sum, progress));
                });
            }
            Want::NoSum => {
                if let Some(progress) = self.summing.take() {
                    progress.stop.store(true, Ordering::Relaxed);
                }
            }
            Want::Turn(files, _) if files.is_empty() => {}
            Want::Turn(files, right) => {
                let Some(progress) = self.job(format!("Turning {}", crate::taskmgr::words::count(files.len(), "picture", "pictures"))) else { return };
                self.changing += 1;
                let side = self.view.right;
                shell::aside("turn", move || post.send(News::FilesDone(Ok(turn::run(&files, right, &progress)), Some(progress), ops::Turn::New, side)));
            }
            Want::OnePdf(files) => {
                let Some(progress) = self.job("Making the PDF".into()) else { return };
                let side = self.view.right;
                shell::aside("pdf", move || {
                    let made = onepdf::make(&files, &progress);
                    post.send(News::Made(made, Some(progress), side));
                });
            }
            Want::Wallpaper(path) => shell::aside("background", move || {
                post.send(News::Trouble(shell::wallpaper(&path).err().unwrap_or_else(|| "It is the background of your desktop now.".into())));
            }),
            Want::TextOut(path) => {
                self.view.file_trouble = Some("Reading the text in it…".into());
                shell::aside_waiting("words", move || post.send(News::Words(crate::render::words_in::words_in(&path))));
            }
            Want::Mount(path) => {
                self.view.file_trouble = Some("Opening it as a drive…".into());
                shell::aside("disc", move || post.send(match disc::open(&path) {
                    Ok(root) => News::Mounted(root),
                    Err(why) => News::Trouble(format!("It wasn't opened as a drive: {why}")),
                }));
            }
            Want::ChooseTo { files, way } => {
                let hwnd = self.hwnd.0 as isize;
                let title = lang::tr(match way {
                    ops::Way::Copy => "Copy to",
                    ops::Way::Move => "Move to",
                    ops::Way::Link => "Where is the link to be?",
                })
                .into_owned();
                shell::aside("choose", move || {
                    let begin = files.first().and_then(|f| f.parent()).map_or_else(shell::home, std::path::Path::to_path_buf);
                    if let Some(to) = shell::choose_folder(hwnd, &begin, &title) {
                        post.send(News::Checked(way.op(files, to)));
                    }
                });
            }
            Want::OnDesktop(files) => match shell::desktop() {
                Some(to) => self.change(Op::Shortcut { files, to }),
                None => self.view.file_trouble = Some("Windows doesn't say where your desktop is.".into()),
            },
            Want::Forget => shell::aside("recent", move || {
                if !cfg!(test)
                    && let Err(e) = recent::forget()
                {
                    post.send(News::Trouble(format!("They weren't forgotten: {e}")));
                }
            }),
            Want::EmptyBin => {
                std::iter::once(&mut self.view.files).chain(&mut self.view.other).for_each(Files::forget_undo);
                self.view.file_trouble = Some("Emptying the Recycle Bin…".into());
                shell::aside("bin", move || {
                    let done = bin::empty();
                    post.send(News::Trouble(done.map_or_else(|e| format!("The Recycle Bin wasn't emptied: {}", e.message()), |()| "The Recycle Bin is empty.".into())));
                    if !cfg!(test) {
                        post.send(News::Bin(bin::held()));
                    }
                    post.send(News::Shortcuts(shell::shortcuts()));
                });
            }
            Want::TakeOut(root) => {
                // Whatever we have open on it is let go of first.
                (self.watch, self.finder, self.room) = (None, None, None);
                self.asks_git.store(true, Ordering::Relaxed);
                self.stop_playing();
                for want in std::iter::once(&mut self.view.files).chain(&mut self.view.other).map(Files::refresh).collect::<Vec<_>>() {
                    self.explore(want);
                }
                self.view.file_trouble = Some("Taking it out…".into());
                shell::aside("take out", move || {
                    std::thread::sleep(Duration::from_millis(300));
                    let done = disc::take_out(&root);
                    let mut names: Vec<String> = if done == Err(disc::Stays::InUse) { holding::all_who_hold(&[root.clone()]).keys().map(|pid| app_name(*pid)).collect() } else { Vec::new() };
                    names.sort();
                    names.dedup();
                    post.send(News::TookOut(root, done, names));
                });
            }
            Want::KeepSearch(text, on) => match searches::set(&text, on) {
                Ok(all) => self.view.searches = all,
                Err(e) => self.view.file_trouble = Some(format!("The sidebar couldn't be changed: {e}")),
            },
            Want::Terminal(dir) => {
                if let Err(e) = shell::terminal(&dir) {
                    self.view.file_trouble = Some(format!("The command line didn't open: {e}"));
                }
            }
            Want::Pin(folder, false) if let Some((spot, _)) = folder.to_str().and_then(Spot::read) => {
                if let Err(e) = server::keep(&spot, false) {
                    self.view.file_trouble = Some(format!("The sidebar couldn't be changed: {e}"));
                }
                // Nobody would look for it there.
                let _ = server::keep_password(&spot.server, None);
                self.read_places();
            }
            Want::Pin(folder, on) => {
                if let Err(e) = pins::set(&folder, on) {
                    self.view.file_trouble = Some(format!("The sidebar couldn't be changed: {e}"));
                }
                self.read_places();
            }
            Want::Do(op) => self.change(op),
            // Windows' clipboard for files takes only paths.
            Want::Clip { files, .. } if files.iter().any(|f| far::is_far(f)) => {
                // What was there is what somebody else would paste now.
                shell::clear_clipboard(self.hwnd);
                self.far_clip = Some((files, shell::clipboard_number()));
                self.view.cut.clear();
            }
            Want::Clip { files, .. } if files.iter().any(|f| folder::is_mistaken(f)) => {
                self.view.file_trouble = Some("A name that ends with a dot or a space has to be renamed first.".into());
            }
            Want::Address(typed) => {
                let (tab, from) = (self.view.files.tab().id, self.view.files.tab().place.clone());
                shell::aside("address", move || {
                    let leads = far::understand(&typed, from.folder());
                    post.send(News::Leads(tab, from, leads));
                });
            }
            Want::Clip { files, cut } => match shell::copy_files(self.hwnd, &files, cut) {
                Ok(()) => self.view.cut = if cut { files } else { Vec::new() },
                Err(e) => self.view.file_trouble = Some(e.message()),
            },
            // Copied here last, and nothing elsewhere since.
            Want::ServerClip(from, names) => {
                // Others get the addresses.
                let text = names.iter().map(|(n, _)| from.inside(n).address().to_string()).collect::<Vec<_>>().join("\r\n");
                if let Err(e) = shell::copy_text(self.hwnd, &text) {
                    crate::log::debug(&format!("copying failed: {e}"));
                }
                self.server_clip = Some((from, names, shell::clipboard_number()));
                self.view.cut.clear();
            }
            Want::PasteInto(to) if let Some((from, names, number)) = self.server_clip.clone() && number == shell::clipboard_number() => self.on_server(Errand::Fetch { from, names, to, open: false }),
            Want::PasteToServer(to) => {
                if let Some((files, _)) = shell::files_on_clipboard(self.hwnd) {
                    self.on_server(Errand::Put { files, to });
                }
            }
            Want::Server(task) => self.on_server(task),
            Want::Share(files) => {
                let sends = !files.is_empty();
                self.share_near(files, sends);
            }
            Want::SendAway(files) => self.send_away(files, None),
            // One that goes on is shown again.
            Want::ChooseToSend(_, Reach::Near) if self.shares() => self.share_near(Vec::new(), true),
            Want::ChooseToSend(_, Reach::Far) if self.sends() => self.send_away(Vec::new(), None),
            Want::ChooseToSend(begin, reach) => {
                let hwnd = self.hwnd.0 as isize;
                let title = lang::tr(if reach == Reach::Near { "Send to a phone or PC nearby" } else { "Send to someone far away" }).into_owned();
                shell::aside("choose", move || post.send(News::ToSend(shell::choose_files(hwnd, begin.as_deref(), &title), reach)));
            }
            Want::ChooseInto(now) => {
                let hwnd = self.hwnd.0 as isize;
                shell::aside("choose", move || {
                    if let Some(dir) = shell::choose_folder(hwnd, &now, &lang::tr("Get files with a code")) {
                        post.send(News::Into(dir));
                    }
                });
            }
            Want::SyncWith(..) | Want::KeepSame(..) if !self.syncs.as_ref().is_some_and(Syncs::is_ours) => {
                self.view.file_trouble = Some("Another window of PixelR sees to the folders in sync. Do it there.".into());
            }
            Want::SyncWith(a, b) => {
                let Some(progress) = self.job("Comparing".into()) else { return };
                let hwnd = self.hwnd.0 as isize;
                let others: Vec<[PathBuf; 2]> = self.view.syncs.iter().map(|s| s.paths.clone()).collect();
                shell::aside("sync", move || {
                    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
                    let a = a.or_else(|| shell::choose_folder(hwnd, &home, &lang::tr("Choose the first folder")));
                    let b = b.or_else(|| shell::choose_folder(hwnd, a.as_ref()?.parent()?, &lang::tr("Choose the folder it is kept in sync with")).map(|b| syncing::meant(a.as_deref().unwrap_or(&home), b)));
                    let sum = match (&a, &b) {
                        (Some(a), Some(b)) => syncing::sum_of(a, b, &others, &progress.stop),
                        // None was chosen after all.
                        _ => Err(String::new()),
                    };
                    post.send(News::SyncSum(a.unwrap_or_default(), b.unwrap_or_default(), sum, progress));
                });
            }
            Want::KeepSame(a, b) => {
                let made = if b.exists() { Ok(()) } else { std::fs::create_dir(&b) };
                match (made, self.syncs.as_ref()) {
                    (Ok(()), Some(s)) => match SyncPair::new(&a, &b) {
                        Some(pair) => s.add(pair),
                        None => self.view.file_trouble = Some("One of the folders isn't there.".into()),
                    },
                    (Err(e), _) => self.view.file_trouble = Some(format!("The folder couldn't be made: {e}")),
                    _ => {}
                }
            }
            Want::Sync(id, act) => {
                if let Some(s) = &self.syncs {
                    s.act(&id, act);
                }
            }
            Want::GetAway(code, dir) => match unfinished::begun_before(&self.view.cut_off, &code, &dir).map(|n| n.id) {
                Some(id) => self.go_on(id),
                None => self.get_away(move |book, progress, tell| away::fetch(book, &code, &dir, progress, tell)),
            },
            Want::SignIn(spot, word) => {
                if let Err(e) = server::keep_password(&spot.server, Some(&word)) {
                    self.view.file_trouble = Some(format!("Windows didn't keep the password: {}", e.message()));
                }
                let want = self.view.led(Ok(Leads::Server(Box::new(spot), None)));
                self.carry_out(want);
            }
            Want::Trust(spot, key) => {
                if let Err(e) = server::trust(&spot.server, Some(&key)) {
                    self.view.file_trouble = Some(format!("The server isn't remembered: {e}"));
                }
                let want = self.view.led(Ok(Leads::Server(Box::new(spot), None)));
                self.carry_out(want);
            }
            Want::AddServer(spot, word) => {
                if let Err(e) = server::keep(&spot, true) {
                    self.view.file_trouble = Some(format!("The sidebar couldn't be changed: {e}"));
                }
                self.read_places();
                match word {
                    Some(word) => self.explore(explorer::Want::SignIn(spot, word)),
                    None => {
                        let want = self.view.led(Ok(Leads::Server(Box::new(spot), None)));
                        self.carry_out(want);
                    }
                }
            }
            Want::AddCloud(kind, name) => {
                let Some(progress) = self.job("Adding the drive. Sign in in your browser".into()) else { return };
                shell::aside("cloud", move || post.send(News::Cloud(server::add_cloud(kind, &name, &progress).map_err(|e| e.words()), progress)));
            }
            Want::PasteInto(to) if let Some((files, number)) = self.far_clip.clone() && number == shell::clipboard_number() => self.change(Op::Copy { files, to }),
            Want::PasteInto(to) => {
                if let Some((files, cut)) = shell::files_on_clipboard(self.hwnd) {
                    self.change(if cut { Op::Move { files, to } } else { Op::Copy { files, to } });
                    if cut {
                        // What was moved can't be moved from there again.
                        shell::clear_clipboard(self.hwnd);
                        self.view.cut.clear();
                    }
                } else if !cfg!(test) && !far::is_far(&to) && shot::is_there() {
                    // A screenshot becomes a file.
                    let side = self.view.right;
                    shell::aside("paste", move || post.send(News::Made(shot::paste(&to).map(Some), None, side)));
                }
            }
            Want::Pack { files, dir, plan } => {
                let Some(progress) = self.job(format!("Packing {}{}", plan.stem, plan.kind.end())) else { return };
                shell::aside("pack", move || post.send(News::JobDone(archive::pack(&files, &dir, &plan, &progress), None)));
            }
            Want::Unpack { archive, dir, only, password, frees } => {
                // One that was begun like this can only be finished like this:
                // that isn't done without asking.
                if !frees && eat::is_begun(&archive) {
                    return self.view.files.ask_to_free(archive, true);
                }
                let name = archive.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let Some(progress) = self.job(format!("Unpacking {name}")) else { return };
                shell::aside("unpack", move || {
                    let done = if frees { eat::unpack(&archive, &dir, password.as_deref(), &progress) } else { archive::unpack(&archive, &dir, only.as_ref(), password.as_deref(), &progress) };
                    post.send(News::JobDone(done, Some(Unpacked { archive, dir, only, frees })));
                });
            }
            Want::PasteInside { archive, folder } => {
                if let Some((add, _)) = shell::files_on_clipboard(self.hwnd) {
                    self.edit(Edit { archive, folder, add, ..Edit::default() });
                }
            }
            Want::Edit(edit) => self.edit(edit),
            Want::DoIf(op, facts) => shell::aside("check", move || {
                let other = same::changed(&facts).map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned());
                post.send(other.map_or(News::Checked(op), |name| News::Trouble(format!("“{name}” has changed since they were compared, so nothing was deleted. Look again first."))));
            }),
            Want::Apart(folder) => start::another(Role::Files, &Begin::Alone(folder)),
            Want::Convert { files, into } => {
                let Some(progress) = self.job(format!("Converting {}", convert::Subject::of(&files).unwrap_or(convert::Subject::Picture).count(files.len()))) else { return };
                self.changing += 1;
                let right = self.view.right;
                shell::aside("convert", move || post.send(News::FilesDone(Ok(convert::run(&files, into, &progress)), Some(progress), ops::Turn::New, right)));
            }
            Want::Tag(all, tag) => {
                let post = self.post.clone();
                shell::aside("tags", move || match tags::set(&all, tag) {
                    Ok(tags) => post.send(News::Tags(tags)),
                    Err(e) => post.send(News::Trouble(format!("The colour wasn't kept: {e}"))),
                });
            }
            Want::Find(typed) => {
                self.start_finder();
                if let Some(f) = &self.finder {
                    f.find(typed);
                }
            }
            Want::WhoHolds(path) => self.who_holds(path),
            Want::More(_) | Want::Properties(_) => {
                let (at, hwnd) = (self.menu_point(), self.hwnd.0 as isize);
                let (show, about): (fn(&more::About, POINT, HWND) -> _, _) = match want {
                    Want::Properties(about) => (more::properties, about),
                    Want::More(about) => (more::show, about),
                    _ => return,
                };
                shell::aside("menu", move || {
                    if let Err(why) = show(&about, at, HWND(hwnd as *mut _)) {
                        post.send(News::Trouble(why));
                    }
                });
            }
            Want::CopyText(text) => {
                if let Err(e) = shell::copy_text(self.hwnd, &text) {
                    crate::log::debug(&format!("copying failed: {e}"));
                }
            }
        }
    }

    /// Where on the screen a menu opens: at the mouse, or when that is
    /// elsewhere, in the middle of the window.
    fn menu_point(&self) -> POINT {
        let (mut mouse, mut r) = (POINT::default(), RECT::default());
        unsafe {
            let _ = GetCursorPos(&mut mouse);
            let _ = GetWindowRect(self.hwnd, &mut r);
        }
        let inside = (r.left..r.right).contains(&mouse.x) && (r.top..r.bottom).contains(&mouse.y);
        if inside { mouse } else { POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 } }
    }

    /// Files are dragged over the window, or dropped on it. Answers with what
    /// happens: 0 nothing, 1 a copy, 2 a move.
    fn dragged_over(&mut self, dropped: bool, wparam: WPARAM, lparam: LPARAM) -> u32 {
        const COPY: u32 = 1;
        const MOVE: u32 = 2;
        let files = drag::files();
        let mut at = POINT { x: lparam.0 as i32, y: (lparam.0 >> 32) as i32 };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut at);
        }
        let at = (at.x as f32 / self.scale, at.y as f32 / self.scale);
        // Elsewhere a file is dropped to see who holds it.
        if self.view.page != Page::Files {
            drag::goes_to("");
            if let (true, Some(file)) = (dropped, files.first()) {
                self.who_holds(file.clone());
            }
            return if files.is_empty() { 0 } else { COPY };
        }
        if !dropped {
            self.scroll_at_edge(at);
        }
        let over = self.thing_at(at);
        self.spring(over.as_ref().map(|o| &o.1).filter(|_| !dropped), &files);
        if let Some((archive, folder)) = self.view.drop_inside(over.as_ref().map(|o| &o.1)).filter(|(a, _)| !files.is_empty() && !files.contains(a)) {
            drag::goes_to(&archive.file_name().unwrap_or_default().to_string_lossy());
            if dropped {
                self.edit(Edit { archive, folder, add: files, ..Edit::default() });
            }
            return COPY;
        }
        let to = self.view.drop_folder(over.as_ref().map(|o| &o.1));
        let (ctrl, shift) = drag::keys(wparam);
        let answer = to.map(|to| (drag::moves(&files, &to, ctrl, shift), to)).filter(|(moved, to)| drag::fits(&files, to, *moved));
        drag::goes_to(&answer.as_ref().map(|(_, t)| t.file_name().map_or_else(|| t.display().to_string(), |n| n.to_string_lossy().into_owned())).unwrap_or_default());
        let mark = over.map(|(r, hit)| self.view.drop_mark(&hit).unwrap_or(r)).filter(|_| answer.is_some() && !dropped);
        if mark != self.view.drop_on {
            self.view.drop_on = mark;
            self.redraw();
        }
        let Some((moved, to)) = answer else { return 0 };
        if dropped {
            self.change(if moved { Op::Move { files, to } } else { Op::Copy { files, to } });
        }
        if moved { MOVE } else { COPY }
    }

    /// A folder that files are held over for a while opens, so one gets to where
    /// they are to go without letting go of them.
    fn spring(&mut self, hit: Option<&Hit>, files: &[PathBuf]) {
        const AFTER: Duration = Duration::from_millis(900);
        // Not into what is dragged itself.
        let is_own = |h: &Hit| self.view.drop_folder(Some(h)).is_some_and(|d| files.contains(&d));
        let Some(hit) = hit.filter(|h| !files.is_empty() && self.view.springs(h) && !is_own(h)).cloned() else {
            self.hovers = None;
            return;
        };
        match &self.hovers {
            Some((h, since)) if *h == hit => {
                if since.elapsed() >= AFTER {
                    self.hovers = None;
                    let want = self.view.spring_open(hit);
                    self.carry_out(want);
                }
            }
            _ => self.hovers = Some((hit, Instant::now())),
        }
    }

    /// What is seen at the pointer while these are dragged: the one that was
    /// taken hold of, with the others behind it.
    fn dragged_picture(&self, files: &[PathBuf]) -> Option<drag::Picture> {
        let f = &self.view.files;
        let held = f.tab().cursor.and_then(|row| {
            let path = f.path_of(row)?;
            Some((files.iter().find(|p| **p == path)?.clone(), f.entry(row).is_some_and(|e| e.1.is_dir())))
        });
        let (first, is_dir) = held.or_else(|| Some((files.first()?.clone(), files.first()?.is_dir())))?;
        let theme = Theme { text: ink(), subtext: faint(0x9E), accent: controls::window_accent(ACCENT) };
        let pixels = to_pixels(&self.dev.d2d, &self.dev.dwrite, &self.text, &theme, DRAGGED_SIZE, self.scale, |p| draw_dragged(p, &self.icons, &first, is_dir, files.len()));
        let px = |v: f32| (v * self.scale) as i32;
        pixels.inspect_err(|e| crate::log::debug(&format!("what is dragged wasn't drawn: {e}"))).ok().map(|pixels| drag::Picture { pixels, pointer: (px(DRAGGED_AT.0), px(DRAGGED_AT.1)) })
    }

    /// Files held at the upper or lower edge of a list scroll it.
    fn scroll_at_edge(&mut self, at: (f32, f32)) {
        if self.scrolled.elapsed() >= Duration::from_millis(BAND_MS.into()) && self.view.scroll_at_edge(at) {
            self.scrolled = Instant::now();
            self.redraw();
        }
    }

    /// Opens what the last window had open, when that is wanted; and has this
    /// one kept, unless it was opened only for one folder.
    fn remember(&mut self, usual: bool) {
        let last: Remembered = crate::kept::load(&tabs_file()).unwrap_or_default();
        self.view.remembers = !last.off;
        self.keeps_tabs = usual && !cfg!(test);
        if !cfg!(test) {
            self.view.files.styles = styles::load();
            self.view.files.tags = tags::load();
        }
        if self.keeps_tabs {
            last.open(&mut self.view);
        }
    }

    /// Before the window goes.
    fn keep_tabs(&self) {
        if self.keeps_tabs
            && let Err(e) = crate::kept::save(&tabs_file(), &Remembered::of(&self.view, !self.view.remembers))
        {
            crate::log::debug(&format!("the tabs weren't kept: {e}"));
        }
    }

    /// Marks what is different in the two panes, and has the folders they both
    /// have looked into.
    fn compare(&mut self) {
        self.comparing.store(true, Ordering::Relaxed);
        let Some((names, pair)) = self.view.compare().filter(|c| !c.0.is_empty()) else { return };
        let (stop, post) = (Arc::new(AtomicBool::new(false)), self.post.clone());
        self.comparing = stop.clone();
        shell::aside("compare", move || {
            // A few at a time, so the first are known soon.
            for some in names.chunks(64) {
                let found = compare::all(some, &pair.0, &pair.1, &stop);
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                post.send(News::Compared(pair.clone(), found));
            }
        });
    }

    /// Finds out how large the folders are that the pane with this tab shows.
    /// What it was still measuring for another place is no longer asked for.
    fn measure(&mut self, tab: u64) {
        let pane = tab >> 32;
        let shown = [Some(&self.view.files), self.view.other.as_ref()].into_iter().flatten().map(Files::tab).find(|t| t.id == tab);
        // A tab behind the open one was read: nobody looks at it.
        let Some(place) = shown.map(|t| t.place.clone()) else { return };
        let mut folders = self.view.to_measure(tab, self.now_ms());
        match self.measuring.get_mut(&pane) {
            // The same folder, read again: what is being measured goes on.
            Some(m) if m.tab == tab && m.place == place && self.view.files.sized && !m.done.load(Ordering::Relaxed) => {
                folders.retain(|f| !m.asked.contains(f));
                if folders.is_empty() {
                    return;
                }
                m.asked.extend(folders.iter().cloned());
            }
            before => {
                if let Some(m) = before {
                    m.stop.store(true, Ordering::Relaxed);
                }
                let asked = folders.iter().cloned().collect();
                self.measuring.insert(pane, Measuring { tab, place, asked, stop: Arc::default(), done: Arc::default() });
            }
        }
        let Some(m) = self.measuring.get(&pane).filter(|_| !folders.is_empty()) else { return };
        let (stop, done, post) = (m.stop.clone(), m.done.clone(), self.post.clone());
        shell::aside("sizes", move || {
            // Told a few times a second, not once for each.
            const TOGETHER: Duration = Duration::from_millis(120);
            let waiting = Mutex::new((Vec::new(), Instant::now()));
            sizes::measure(&folders, &stop, |path, size| {
                if let Ok(mut w) = waiting.lock() {
                    w.0.push((path.to_path_buf(), size));
                    if w.1.elapsed() > TOGETHER {
                        post.send(News::Sizes(std::mem::take(&mut w.0)));
                        w.1 = Instant::now();
                    }
                }
            });
            if let Ok(w) = waiting.into_inner() {
                post.send(News::Sizes(w.0));
            }
            done.store(true, Ordering::Relaxed);
        });
    }

    /// Plays what the preview shows, or has it stand still.
    fn play(&mut self) {
        if self.player.is_some() {
            return self.tell_player(play::Player::toggle);
        }
        let Some(path) = self.view.peek.as_ref().filter(|p| p.plays).map(|p| p.path.clone()) else { return };
        self.plays += 1;
        let (post, number) = (self.post.clone(), self.plays);
        // Windows' player lives on in other threads: this one must not be an
        // apartment that ends.
        let begun = std::thread::Builder::new().name("play".into()).spawn(move || {
            let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
            let (failed, changed) = (post.clone(), post.clone());
            let opened = play::open(&path, move || failed.send(News::Plays(false)), move || changed.send(News::Plays(true)));
            match opened {
                Ok(player) => post.send(News::Player(number, player)),
                Err(e) => {
                    crate::log::debug(&format!("nothing is played: {e}"));
                    post.send(News::Plays(false));
                }
            }
        });
        if let Err(e) = begun {
            crate::log::debug(&format!("nothing is played: {e}"));
        }
    }

    fn tell_player(&mut self, what: impl FnOnce(&play::Player) -> Result<()>) {
        if let Some(player) = &self.player {
            if let Err(e) = what(player) {
                crate::log::debug(&format!("the player didn't listen: {e}"));
            }
            self.view.playing = Some(player.state());
        }
    }

    /// Lets go of what is played, so its file is free.
    fn stop_playing(&mut self) {
        // One that is just being opened isn't wanted any more either.
        self.plays += 1;
        if self.player.take().is_some() {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_PLAY);
            }
        }
        self.view.playing = None;
    }

    /// The film goes along with the preview.
    fn place_film(&mut self) {
        let Some(player) = &mut self.player else { return };
        self.view.playing = Some(player.state());
        let is_film = self.view.peek.as_ref().is_some_and(|p| Genre::of(&p.name, false) == Genre::Video);
        let (Some(r), Some(peek)) = (self.view.panes().2.filter(|_| is_film), &self.view.peek) else { return };
        let r = screen(r, peek).0;
        let k = self.scale;
        if let Err(e) = player.show(&self.dev.compositor, &self.content, RectF { x: (r.x * k).round(), y: (r.y * k).round(), w: r.w * k, h: r.h * k }) {
            crate::log::debug(&format!("the film isn't shown: {e}"));
        }
    }

    /// Has the preview show what is chosen now.
    fn look(&mut self) {
        let want = if self.view.page == Page::Files && self.view.files.preview { self.view.files.peek() } else { None };
        if want == self.peeked {
            return;
        }
        self.peeked = want.clone();
        self.stop_playing();
        (self.view.peek, self.view.peek_from) = (None, 0.0);
        self.icons.insert(PEEK.into(), None);
        if let Some(path) = want {
            let post = self.post.clone();
            shell::aside("peek", move || {
                let (peek, picture) = peek::look(&path);
                post.send(News::Peek(Box::new(peek), picture));
            });
        }
    }

    /// Looks through all of a folder for a map or for duplicates, and shows how
    /// far it is. What was looked through before is only checked for what has
    /// gone since.
    fn look_through(&mut self, id: u64, place: Place) {
        // It is at it: whoever comes back to that tab finds what is there.
        if let Some((_, _, found)) = self.under_way.as_ref().filter(|l| self.view.job.is_some() && l.0 == id && l.1 == place) {
            if let Some(found) = found.clone() {
                self.view.looked_so_far(id, &place, found);
            }
            return;
        }
        let (post, is_map) = (self.post.clone(), matches!(place, Place::Map(_)));
        if let Some((_, list)) = self.looked.iter().find(|(p, _, when)| *p == place && when.elapsed() < STILL_TRUE).map(|l| (&l.0, &l.1)) {
            let list = list.clone();
            shell::aside("look", move || {
                let left = if is_map { map::without_gone(&list) } else { same::without_gone(&list) };
                post.send(News::Looked(id, place, Some(left), None));
            });
            return;
        }
        let (Place::Same(root) | Place::Map(root)) = place.clone() else { return };
        // Who opens a folder in a map doesn't wait for the rest of it any more.
        let is_left = is_map && self.under_way.as_ref().is_some_and(|l| l.0 == id && matches!(l.1, Place::Map(_)));
        if let Some(job) = self.view.job.take_if(|_| is_left) {
            job.progress.stop.store(true, Ordering::Relaxed);
            self.under_way = None;
        }
        if self.view.job.is_some() {
            return self.view.looked(id, &place, Err("Something else is still being done. Look again when it is.".into()));
        }
        let progress = Arc::new(Progress::default());
        if is_map {
            // About so much will be read: what the drive has in use.
            progress.total.store(shell::used_on(&root).unwrap_or(0), Ordering::Relaxed);
        }
        self.under_way = Some((id, place.clone(), None));
        self.show_job(Job { title: if is_map { "Measuring".into() } else { "Comparing".into() }, progress: progress.clone(), copies: false, pauses: false, since: Instant::now() });
        shell::aside("look", move || {
            let so_far = |l| post.send(News::SoFar(id, place.clone(), l));
            let list = if is_map { map::look(&map::file(), &root, &progress, so_far) } else { same::find(&root, &progress, so_far) };
            // What was found until it was stopped, or the last time, is good for something, too.
            let is_good = !progress.stop.load(Ordering::Relaxed) || !list.entries.is_empty();
            post.send(News::Looked(id, place, is_good.then_some(list), Some(progress)));
        });
    }

    /// Does something with files on a server, and shows how far it is.
    fn on_server(&mut self, task: Errand) {
        let Some(progress) = self.job(task.title()) else { return };
        let (post, right) = (self.post.clone(), self.view.right);
        shell::aside("server", move || {
            let done = task.run(&progress);
            post.send(News::Served(task, done, progress, right));
        });
    }

    /// A server has done what it was asked for, or not.
    fn served(&mut self, task: &Errand, done: std::result::Result<Vec<PathBuf>, server::Fail>, right: bool) {
        match (done, task) {
            (Ok(made), Errand::Fetch { open: true, .. }) => {
                made.into_iter().for_each(shell::open_file);
                self.view.file_trouble = Some("This is a copy: what you change in it stays on this PC.".into());
                return;
            }
            (Ok(made), _) if !made.is_empty() => {
                self.view.pane(right).done(ops::Done { whole: true, undo: Some(ops::Undo::Remove(made)), trouble: None }, ops::Turn::New);
            }
            (Ok(_), _) => {}
            (Err(server::Fail::SignIn { wrong }), _) => self.view.files.ask_who(task.server(), wrong),
            (Err(server::Fail::Stopped), _) => {}
            (Err(why), _) => self.view.file_trouble = Some(why.words()),
        }
        for want in std::iter::once(&mut self.view.files).chain(&mut self.view.other).map(Files::refresh).collect::<Vec<_>>() {
            self.explore(want);
        }
    }

    /// Keeps what was chosen for how folders are shown.
    fn keep_styles(&mut self) {
        let all = self.view.chosen_styles();
        if !all.is_empty() && !cfg!(test) {
            shell::aside("views", move || {
                if let Err(e) = styles::keep(&all) {
                    crate::log::debug(&format!("how folders are shown wasn't kept: {e}"));
                }
            });
        }
    }

    /// Files with a colour may lie somewhere else since they got it: that is
    /// known when their folder is read.
    fn follow_tags(&self) {
        let there: Vec<_> = std::iter::once(&self.view.files).chain(&self.view.other).flat_map(Files::tagged_here).collect();
        if !there.is_empty() && !cfg!(test) {
            let post = self.post.clone();
            shell::aside("tags", move || match tags::follow(there) {
                Ok(Some(tags)) => post.send(News::Tags(tags)),
                Ok(None) => {}
                Err(e) => crate::log::debug(&format!("the colours weren't kept: {e}")),
            });
        }
    }

    /// Has Windows change files; its questions belong to our window.
    fn change(&mut self, op: Op) {
        // A file that is played can't be renamed or deleted.
        self.stop_playing();
        self.changing += 1;
        if let Op::Copy { to, .. } | Op::Move { to, .. } | Op::Link { to, .. } = &op
            && !far::is_far(to)
        {
            self.note(Vec::new(), vec![to.clone()]);
        }
        for f in std::iter::once(&mut self.view.files).chain(&mut self.view.other) {
            f.changing = true;
            if op.turn() == ops::Turn::New {
                f.begins();
            }
        }
        self.touched.extend(op.folders());
        let (post, hwnd, right) = (self.post.clone(), self.hwnd.0 as isize, self.view.right);
        shell::aside("files", move || {
            let mut shown = None;
            // Many files at once, where nothing has to be asked.
            if let Op::Copy { files, to } = &op
                && let Some(plan) = copy::plan(files, to)
            {
                let progress = Arc::new(Progress::default());
                post.send(News::Copying(plan.title(), progress.clone()));
                if let Some(done) = copy::run(&plan, &progress) {
                    return post.send(News::FilesDone(Ok(done), Some(progress), ops::Turn::New, right));
                }
                shown = Some(progress);
            }
            let progress = shown.clone().unwrap_or_default();
            let done = ops::remove(&op, Some(HWND(hwnd as *mut _)), &progress, |title| post.send(News::Copying(title, progress.clone())));
            shown = Some(progress);
            // Not done, and nobody only changed their mind: who is in the way?
            let held = match &op {
                Op::Move { files, .. } | Op::Recycle(files) if done.as_ref().map_or(true, |d| !d.whole) => files.clone(),
                Op::Delete(files) if done.is_err() => files.clone(),
                Op::Rename(all) if done.is_err() => all.iter().map(|(f, _)| f.clone()).collect(),
                _ => Vec::new(),
            };
            post.send(News::FilesDone(done.map_err(|e| e.message()), shown, op.turn(), right));
            let held: Vec<PathBuf> = held.into_iter().filter(|f| f.exists()).collect();
            if !held.is_empty() {
                let mut names: Vec<String> = holding::all_who_hold(&held).keys().map(|pid| app_name(*pid)).collect();
                names.sort();
                names.dedup();
                post.send(News::InTheWay(held, names));
            }
        });
    }

    /// What was opened or used just now is what one looks for the next time.
    fn note(&mut self, files: Vec<PathBuf>, folders: Vec<PathBuf>) {
        self.view.recent = self.view.recent.with(&files, &folders);
        if !cfg!(test) {
            shell::aside("recent", move || recent::note(&files, &folders));
        }
    }

    /// Looks what has changed in the folders that are shown, where they are of a
    /// project that Git keeps.
    fn look_at_git(&mut self) {
        self.asks_git.store(true, Ordering::Relaxed);
        let all: Vec<_> = std::iter::once(&self.view.files).chain(&self.view.other).filter_map(Files::names_here).collect();
        if all.is_empty() || cfg!(test) {
            return;
        }
        let (stop, post) = (Arc::new(AtomicBool::new(false)), self.post.clone());
        self.asks_git = stop.clone();
        shell::aside("git", move || {
            for (dir, names) in all {
                let marks = git::marks(&dir, &names, &stop);
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                post.send(News::Git(dir, marks));
            }
        });
    }

    /// Pictures fill the whole screen, or no longer; and the next ones are read.
    fn see_to_slides(&mut self) {
        let wanted = self.view.slides.as_ref().map(|s| s.wanted()).unwrap_or_default();
        self.fill_screen(!wanted.is_empty());
        let keys: Vec<String> = wanted.iter().map(|p| format!("{SLIDE}{}", p.display())).collect();
        if keys == self.slide_keys {
            return;
        }
        let old = std::mem::replace(&mut self.slide_keys, keys);
        self.icons.keep_only(SLIDE, &self.slide_keys);
        // Each stays as long as the others, also when one has gone on by hand.
        unsafe {
            if self.slide_keys.is_empty() {
                let _ = KillTimer(Some(self.hwnd), TIMER_NEXT);
            } else {
                SetTimer(Some(self.hwnd), TIMER_NEXT, EACH_MS, None);
            }
        }
        let screen = self.screen().map_or((1920, 1080), |r| ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32));
        for (path, key) in wanted.into_iter().zip(self.slide_keys.clone()).filter(|(_, k)| !old.contains(k)) {
            let post = self.post.clone();
            shell::aside("slide", move || post.send(News::Slide(key, crate::render::image::fitted(&path, screen).inspect_err(|e| crate::log::debug(&format!("a picture isn't shown: {e}"))).ok())));
        }
    }

    /// All of the screen this window is on.
    fn screen(&self) -> Option<RECT> {
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe { GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTOPRIMARY), &mut screen) }.as_bool().then_some(screen.rcMonitor)
    }

    fn fill_screen(&mut self, on: bool) {
        if on == self.full.is_some() || cfg!(test) {
            return;
        }
        // SAFETY: plain calls about our own window.
        unsafe {
            if on {
                let mut before = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let (Some(r), true) = (self.screen(), GetWindowPlacement(self.hwnd, &mut before).is_ok()) else { return };
                let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
                self.full = Some((before, style));
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as isize));
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
            } else if let Some((before, style)) = self.full.take() {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style);
                let _ = SetWindowPlacement(self.hwnd, &before);
                let _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
            }
        }
    }

    /// The PC doesn't go to sleep while something is on its way, nor the screen
    /// while pictures go by.
    fn keep_awake(&mut self) {
        let shows = self.view.slides.as_ref().is_some_and(|s| s.plays);
        let works = shows || self.changing > 0 || (self.on_its_way().is_some() && !self.only_rests()) || self.view.syncs.iter().any(Shown::is_at_work);
        if self.awake == (works, shows) {
            return;
        }
        self.awake = (works, shows);
        let mut how = ES_CONTINUOUS;
        if works {
            how |= ES_SYSTEM_REQUIRED;
        }
        if shows {
            how |= ES_DISPLAY_REQUIRED;
        }
        // It holds as long as this thread is there, or until it is said otherwise.
        unsafe { SetThreadExecutionState(how) };
    }

    /// All that is on its way was paused here: the PC may sleep meanwhile.
    fn only_rests(&self) -> bool {
        let sending = self.view.sending.as_ref().filter(|_| self.sends()).map(Sending::is_paused);
        let job = self.view.job.as_ref().map(|j| j.pauses && j.progress.paused.load(Ordering::Relaxed));
        let all = [sending, job, self.view.shared.as_ref().filter(|_| self.shares()).map(|_| false)];
        all.iter().flatten().count() > 0 && all.iter().flatten().all(|rests| *rests)
    }

    /// The button on the taskbar lights up when something is over that took a
    /// while, and somebody is at something else by now.
    fn call_back(&self, since: Instant) {
        const A_WHILE: Duration = Duration::from_secs(8);
        if since.elapsed() < A_WHILE || cfg!(test) {
            return;
        }
        // SAFETY: plain calls about our own window.
        unsafe {
            if GetForegroundWindow() != self.hwnd {
                let how = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: self.hwnd, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 3, dwTimeout: 0 };
                let _ = FlashWindowEx(&how);
            }
        }
    }

    /// Starts showing how far something is. None: one job at a time.
    fn job(&mut self, title: String) -> Option<Arc<Progress>> {
        if self.view.job.is_some() {
            self.view.file_trouble = Some("One thing after the other: something else is still being done.".into());
            return None;
        }
        // What was taken back before isn't done again on top of this.
        std::iter::once(&mut self.view.files).chain(&mut self.view.other).for_each(Files::begins);
        let progress = Arc::new(Progress::default());
        self.show_job(Job { title, progress: progress.clone(), copies: false, pauses: false, since: Instant::now() });
        Some(progress)
    }

    fn show_job(&mut self, job: Job) {
        self.view.job = Some(job);
        self.start_timer();
    }

    fn start_timer(&self) {
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_JOB, JOB_MS, None);
        }
    }

    fn hide_job(&mut self) {
        self.look_at_room();
        if let Some(job) = self.view.job.take().filter(|j| !j.progress.stop.load(Ordering::Relaxed)) {
            self.call_back(job.since);
        }
        self.rest_timer();
    }

    /// Nothing is drawn again and again when nothing moves.
    fn rest_timer(&self) {
        let shares = self.view.shared.as_ref().is_some_and(|s| s.way.words().is_some());
        if self.view.job.is_none() && self.view.sending.is_none() && !shares && !self.view.syncs.iter().any(Shown::is_at_work) {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_JOB);
            }
        }
    }

    /// Whether somebody on this network is taking or sending something, or did a
    /// moment ago.
    fn shares(&self) -> bool {
        self.share.as_ref().is_some_and(|s| s.way.is_used(STILL_THERE))
    }

    /// Files for another device on this network, or none: to take some from it.
    /// One lot at a time: that one is shown again, as another one would cut it off.
    /// `sends`: it was wanted to send something, not only to take.
    fn share_near(&mut self, files: Vec<PathBuf>, sends: bool) {
        if self.shares()
            && let Some(s) = &mut self.view.shared
        {
            // The one that goes on takes files, too: nothing has to be said then.
            (s.hidden, s.again) = (false, sends);
            return;
        }
        let (n, post) = (files.len(), self.post.clone());
        let inbox = if cfg!(test) { std::env::temp_dir() } else { shell::downloads().unwrap_or_else(shell::home) };
        match share::start(files, inbox, move |n| post.send(News::Shared(n))) {
            Ok(s) => {
                self.view.shared = Some(Shared { code: share::code(&s.url), url: s.url.clone(), files: n, news: Vec::new(), way: s.way.clone(), came: None, hidden: false, again: false, since: Instant::now() });
                self.share = Some(s);
            }
            Err(e) => self.view.file_trouble = Some(format!("Nothing can be sent now: {e}")),
        }
    }

    /// Whether something is offered to somebody far away who hasn't all of it yet.
    fn sends(&self) -> bool {
        self.away.is_some() && self.view.sending.as_ref().is_some_and(|s| s.step != Step::Arrived)
    }

    /// Files for somebody far away. One lot at a time: that one is shown again.
    /// `was`: it was cut off, and goes on with the same code.
    fn send_away(&mut self, files: Vec<PathBuf>, was: Option<Note>) {
        if self.sends()
            && let Some(s) = &mut self.view.sending
        {
            (s.hidden, s.again) = (false, true);
            return;
        }
        // They have the one before.
        (self.away, self.view.sending) = (None, None);
        let post = self.post.clone();
        self.offers += 1;
        let (which, count) = (self.offers, files.len());
        let was = was.or_else(|| unfinished::sent_before(&self.view.cut_off, &files).cloned());
        let tell = move |n| post.send(News::Away(which, n));
        let offer = match &was {
            Some(note) => away::offer_again(&self.book, note, tell),
            None => away::offer(&self.book, files, tell),
        };
        match offer {
            Ok(offer) => {
                self.view.cut_off.retain(|n| !n.sends);
                self.view.sending = Some(Sending { goes_on: was.is_some(), ..Sending::begins(offer.code.text(), count, offer.progress.clone()) });
                self.away = Some(offer);
                self.start_timer();
            }
            Err(e) => self.view.file_trouble = Some(format!("Nothing can be sent now: {e}")),
        }
    }

    /// Files from somebody far away: `how` gets them, on a thread.
    fn get_away(&mut self, how: impl FnOnce(&Book, &Arc<Progress>, Hears) -> std::result::Result<Vec<PathBuf>, archive::Fail> + Send + 'static) {
        let Some(progress) = self.job("Looking for the other PC".into()) else { return };
        self.coming = Some(Coming::default());
        if let Some(job) = &mut self.view.job {
            job.pauses = true;
        }
        self.view.cut_off.retain(|n| n.sends);
        let (book, post, told) = (self.book.clone(), self.post.clone(), self.post.clone());
        shell::aside("get", move || post.send(News::Came(how(&book, &progress, Box::new(move |n| told.send(News::Coming(n)))))));
    }

    /// Looks what was cut off, by a crash or whatever else, and can go on.
    fn read_cut_off(&self) {
        if self.view.role == Role::Files && self.asker.is_none() && (self.book.has_some() || !self.view.cut_off.is_empty()) {
            let (book, post) = (self.book.clone(), self.post.clone());
            shell::aside("cut off", move || post.send(News::CutOff(book.all(), None)));
        }
    }

    /// What was cut off goes on, with the code it had.
    fn go_on(&mut self, id: u64) {
        let Some(note) = self.view.cut_off.iter().find(|n| n.id == id).cloned() else { return };
        if note.sends {
            self.send_away(note.files.clone(), Some(note));
        } else {
            self.get_away(move |book, progress, tell| away::fetch_again(book, &note, progress, tell));
        }
    }

    /// Nobody wants it any more: what has come of it is deleted.
    fn give_up(&self, id: u64) {
        let (book, post) = (self.book.clone(), self.post.clone());
        shell::aside("give up", move || {
            let note = book.all().into_iter().find(|n| n.id == id);
            let trouble = note.and_then(|n| away::give_up(&book, &n).err().map(|e| e.words()));
            post.send(News::CutOff(book.all(), trouble));
        });
    }

    fn away_said(&mut self, what: away::News) {
        let Some(s) = self.view.sending.as_mut().filter(|_| self.away.is_some()) else { return };
        let mut arrived = None;
        s.step = match what {
            away::News::Ready(files, _) => {
                s.files = files;
                Step::Waits
            }
            away::News::Here { straight } => Step::Goes { straight },
            // That is for the one who gets something.
            away::News::Looks(_) | away::News::Paused(_) => return,
            away::News::Gone => Step::Gone,
            away::News::Taken => {
                // Whoever has gone on to something else wants to know.
                s.hidden = false;
                arrived = Some(s.since);
                Step::Arrived
            }
            away::News::Trouble(why) => {
                s.hidden = false;
                if self.unseen.is_some() {
                    tray::say(self.hwnd, &s.in_short().0, &why);
                }
                Step::Trouble(why)
            }
            away::News::Ended => {
                self.away = None;
                self.read_cut_off();
                return;
            }
        };
        if let Some(since) = arrived {
            self.call_back(since);
        }
    }

    /// What would be cut off if the window went now, and how far it is, in words.
    /// Whoever only looks for something doesn't need it without a window.
    fn on_its_way(&self) -> Option<(String, String)> {
        if let Some(s) = self.view.sending.as_ref().filter(|_| self.sends()) {
            return Some(s.in_short());
        }
        let far = |job: &Job| (job.title.clone(), if job.progress.part() > 0.0 { format!("{:.0}%", job.progress.part() * 100.0) } else { String::new() });
        if let Some(job) = self.view.job.as_ref().filter(|_| self.under_way.is_none()) {
            return Some(far(job));
        }
        self.view.shared.as_ref().filter(|_| self.shares()).map(|s| far(&s.job()))
    }

    /// Whether closing the window lets something go on.
    fn goes_on(&self) -> bool {
        self.view.role == Role::Files && self.asker.is_none() && self.view.welcome.is_none() && self.on_its_way().is_some()
    }

    /// Closed by whoever uses it while something is on its way: that goes on, and
    /// an icon by the clock says how far it is.
    fn go_unseen(&mut self) {
        // Before the window hides: it gets its old size back, which shows it.
        self.view.slides = None;
        self.see_to_slides();
        if !cfg!(test) {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        self.keep_tabs();
        self.forget_hint();
        self.stop_playing();
        // As when the window is gone: it waits until the file it is at is whole.
        self.syncs = None;
        // What was said before has nothing to do with this.
        self.view.file_trouble = None;
        self.unseen = Some(Unseen::default());
        self.see_to_the_icon();
        if let Some(u) = &self.unseen {
            tray::say(self.hwnd, &u.what, "This goes on without the window. A click here shows it again.");
        }
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_UNSEEN, UNSEEN_MS, None);
        }
    }

    /// Says how far it is what goes on without the window; and when nothing does any
    /// more, that, and a little later the window goes for good.
    fn see_to_the_icon(&mut self) {
        self.keep_awake();
        let now = self.on_its_way();
        let Some(u) = &mut self.unseen else { return };
        if let Some((what, far)) = now {
            u.said = if far.is_empty() { what.clone() } else { format!("{what} · {far}") };
            // Each time: the taskbar may be a new one by now.
            tray::show(self.hwnd, &u.said);
            (u.what, u.over) = (what, None);
            return;
        }
        if self.view.files.ask.is_some() {
            // It needs an answer, and that takes a window.
            self.be_seen(false);
            if !cfg!(test) {
                self.come_forward();
            }
            return;
        }
        let wrong = went_wrong(&self.view, u, true);
        match (u.over, wrong) {
            (None, wrong) => {
                u.over = Some(Instant::now());
                let has_all = self.view.sending.as_ref().is_some_and(|s| s.step == Step::Arrived);
                let last = self.view.shared.as_ref().and_then(|s| s.news.last());
                let (about, more) = match (wrong, last) {
                    (Some(why), _) => (u.what.clone(), why),
                    _ if has_all => ("They have everything.".into(), u.what.clone()),
                    (None, last) => ("Done".into(), last.unwrap_or(&u.what).clone()),
                };
                tray::say(self.hwnd, &about, &more);
                u.said = format!("{about} · {more}");
            }
            // What went wrong stays until somebody has seen it.
            (Some(over), None) if over.elapsed() > READS => self.close(),
            (Some(_), _) => tray::show(self.hwnd, &u.said),
        }
    }

    /// The window is wanted again. `pressed`: by the icon, so what it spoke of is shown.
    fn be_seen(&mut self, pressed: bool) {
        let Some(u) = self.hide_icon() else { return };
        // It is seen below the list now, where there is no window of its own for it.
        let wrong = went_wrong(&self.view, &u, u.over.is_some());
        self.view.file_trouble = wrong;
        if pressed {
            if let Some(s) = &mut self.view.sending {
                (s.hidden, s.again) = (false, false);
            } else if let Some(s) = &mut self.view.shared {
                (s.hidden, s.again) = (false, false);
            }
        }
        // Nothing was drawn meanwhile.
        self.redraw();
    }

    /// What went on meanwhile, if there was one.
    fn hide_icon(&mut self) -> Option<Unseen> {
        let was = self.unseen.take();
        if was.is_some() {
            tray::gone(self.hwnd);
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_UNSEEN);
            }
        }
        was
    }

    /// The window goes. `for_good`: so somebody wants it, and the other PC hears
    /// that. Else it only waits there, and here it can go on the next time.
    fn end_sending(&mut self, for_good: bool) {
        const SAYS_SO: Duration = Duration::from_millis(500);
        self.view.sending = None;
        let Some(offer) = self.away.take() else { return };
        if for_good { drop(offer) } else { offer.leave() }
        if !cfg!(test) {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        std::thread::sleep(SAYS_SO);
    }

    /// How fast it goes now, a few times a second.
    fn see_the_pace(&mut self) {
        let now = Instant::now();
        if let Some(s) = &mut self.view.sending {
            s.see(now, self.away.as_ref().map(away::Offer::seen).unwrap_or_default());
        }
        if let (Some(c), Some(job)) = (&mut self.coming, &mut self.view.job) {
            c.pace.see(now, job.progress.done.load(Ordering::Relaxed));
            job.title = if job.progress.paused.load(Ordering::Relaxed) { c.paused() } else { c.title(job.progress.total.load(Ordering::Relaxed)) };
        }
    }

    /// Changes what is in a ZIP.
    fn edit(&mut self, edit: Edit) {
        let name = edit.archive.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some(progress) = self.job(format!("Changing {name}")) else { return };
        self.changing += 1;
        self.touched.extend(edit.archive.parent().map(std::path::Path::to_path_buf));
        let (post, hwnd, right) = (self.post.clone(), self.hwnd.0 as isize, self.view.right);
        shell::aside("edit", move || {
            let done = edit::change(&edit, Some(HWND(hwnd as *mut _)), &progress);
            // Stopping it is no trouble.
            let done = if done == Err(archive::Fail::Cancelled) { Ok(ops::Done { whole: false, undo: None, trouble: None }) } else { done.map_err(|e| e.words()) };
            post.send(News::FilesDone(done, Some(progress), ops::Turn::New, right));
        });
    }

    fn job_done(&mut self, done: std::result::Result<PathBuf, archive::Fail>, from: Option<Unpacked>) {
        self.hide_job();
        match (done, from) {
            // The archive is gone: what came out of it can't be taken back.
            (Ok(made), Some(Unpacked { frees: true, .. })) => {
                self.view.sizes_are_old(&made);
                let want = self.view.files.seek(&made);
                self.explore(want);
            }
            (Err(archive::Fail::NoRoom), Some(Unpacked { archive, only: None, frees: false, .. })) if eat::may_try(&archive) => self.view.files.ask_to_free(archive, false),
            (Ok(made), _) => {
                self.view.sizes_are_old(&made);
                self.view.files.done(ops::Done { whole: true, undo: Some(ops::Undo::Remove(vec![made.clone()])), trouble: None }, ops::Turn::New);
                let want = self.view.files.seek(&made);
                self.explore(want);
            }
            (Err(why @ (archive::Fail::NeedsPassword | archive::Fail::WrongPassword)), Some(Unpacked { archive, dir, only, frees })) => {
                self.view.files.ask_password(archive, dir, only, frees, why == archive::Fail::WrongPassword);
            }
            (Err(archive::Fail::Cancelled), _) => {}
            (Err(why), _) => self.view.file_trouble = Some(why.words()),
        }
    }

    /// Shows what Windows said when it wouldn't do something.
    fn tell(&mut self, done: Result<()>) {
        if let Err(e) = done {
            self.view.pages.trouble = Some(e.message());
        }
    }

    /// Has what a page shows read on a thread of its own.
    fn read(&self, page: Page) {
        let post = self.post.clone();
        match page {
            Page::Connections => shell::aside("sockets", move || post.send(News::Sockets(sockets::all()))),
            Page::Performance => {
                self.ask_drives();
                let machine = self.view.machine.clone();
                shell::aside("about", move || {
                    let machine = Machine { cards: sys::cards(), ..machine };
                    post.send(News::About(about::ask(&machine), machine.cards));
                });
            }
            Page::InUse => shell::aside("held", move || {
                let procs: Vec<(ProcId, Option<String>)> = sys::ProcReader::default().read().iter().map(|p| (p.id, sys::exe_path(p.id.pid))).collect();
                let (held, unseen) = holding::everything(&procs);
                post.send(News::AllHeld(held, unseen));
            }),
            Page::Settings => shell::aside("pinned", move || post.send(News::Pinned(shell::pinned()))),
            Page::Startup => shell::aside("startup", move || post.send(News::Startup(startup::entries()))),
            Page::Tasks => shell::aside("tasks", move || post.send(News::Tasks(tasks::all()))),
            Page::Disks => shell::aside("disks", move || post.send(News::Disks(disks::all()))),
            Page::Services => shell::aside("services", move || post.send(News::Services(services::all()))),
            Page::Details => {
                let Some((id, ..)) = self.view.pages.process else { return };
                shell::aside("details", move || {
                    let (details, sockets) = (details::read(id.pid), sockets::all());
                    // First what is known at once, then the files.
                    post.send(News::Details(id, details.clone(), Some(Vec::new()), sockets.clone()));
                    post.send(News::Details(id, details, holding::files_of(id.pid), sockets));
                    let modules = threads::modules(id.pid).unwrap_or_default();
                    post.send(News::Inside(id, threads::threads(id.pid, &modules), Some(modules)));
                });
            }
            _ => {}
        }
    }

    /// The threads of the open process once more, as they come and go.
    fn read_threads(&self) {
        let Some((id, ..)) = self.view.pages.process else { return };
        let post = self.post.clone();
        shell::aside("threads", move || {
            let modules = threads::modules(id.pid).unwrap_or_default();
            post.send(News::Inside(id, threads::threads(id.pid, &modules), None));
        });
    }

    /// Asks the drives how warm they are; one that takes long isn't asked twice.
    fn ask_drives(&self) {
        let numbers: Vec<u32> = self.view.reading.iter().flat_map(|r| &r.totals.disks).map(|d| d.number).collect();
        if numbers.is_empty() || self.asks_drives.swap(true, Ordering::Relaxed) {
            return;
        }
        let (post, asks) = (self.post.clone(), self.asks_drives.clone());
        shell::aside("heat", move || {
            let drives = disks::heat(&numbers);
            asks.store(false, Ordering::Relaxed);
            post.send(News::Heat(drives));
        });
    }

    /// Asks who has this file or folder open.
    fn who_holds(&mut self, path: PathBuf) {
        if self.view.role == Role::Files {
            // The task manager knows the processes.
            return start::another(Role::Tasks, &Begin::WhoHolds(path));
        }
        self.looking.store(true, Ordering::Relaxed);
        let stop = Arc::new(AtomicBool::new(false));
        self.looking = stop.clone();
        self.click(Hit::Page(Page::InUse));
        self.view.pages.ask(path.clone());
        let post = self.post.clone();
        shell::aside("holders", move || {
            holding::who_holds(&path, &stop, |found, looked| post.send(News::Holders(path.clone(), found.clone(), looked)));
        });
        self.redraw();
    }

    /// Looks often whether these are gone, so the list shows it at once.
    fn watch(&mut self, procs: Vec<ProcId>) {
        (self.ending, self.watched) = (procs, Instant::now());
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_GONE, GONE_MS, None);
        }
    }

    /// The preview begins to move, where Windows' own windows do so too.
    fn begin_to_slide(&mut self) {
        let Some(opens) = self.view.moves.take() else { return };
        self.view.slides_out = !opens;
        // One that has no room doesn't move.
        if !self.view.smooth || self.view.panes().2.is_none() {
            (self.view.slides_out, self.view.slide, self.slides) = (false, 0.0, None);
            return;
        }
        self.slides = Some((Instant::now(), opens));
        self.slide_on();
    }

    /// Where it is by now.
    fn slide_on(&mut self) {
        let Some((since, opens)) = self.slides else { return };
        let ms = since.elapsed().as_secs_f32() * 1000.0;
        match if opens { crate::ui::spring::opening(ms) } else { crate::ui::spring::closing(ms) } {
            Some(left) => self.view.slide = left,
            None => (self.view.slides_out, self.view.slide, self.slides) = (false, 0.0, None),
        }
    }

    /// The next picture of what moves: the preview, a list that still rolls, and all
    /// that finds its own way while it is drawn.
    fn move_on(&mut self) {
        // One that was still on its way when nothing moved any more.
        if self.beat.is_none() {
            return;
        }
        self.slide_on();
        self.roll_on();
        self.redraw();
        // Only now: what is posted comes before the mouse and the keys, which a slow
        // drawing would keep waiting otherwise.
        if let Some(beat) = &self.beat {
            beat.heard();
        }
    }

    /// The wheel turns a list a little with each picture, and ever slower.
    fn roll_on(&mut self) {
        const TAKES_MS: f32 = 60.0;
        const LITTLE: f32 = 0.004;
        let Some(Roll { left, since, of }) = self.rolls.take() else { return };
        if of != self.view.turned() {
            return;
        }
        let ms = since.elapsed().as_secs_f32() * 1000.0;
        let now = left * (1.0 - (-ms / TAKES_MS).exp());
        let (now, rest) = if (left - now).abs() < LITTLE { (left, 0.0) } else { (now, left - now) };
        self.rolls = (rest != 0.0).then(|| Roll { left: rest, since: Instant::now(), of });
        self.turn_wheel(now);
    }

    fn turn_wheel(&mut self, turns: f32) {
        let in_preview = if self.view.slides.is_some() { None } else { self.view.wheel_in_preview(turns) };
        match in_preview {
            Some(want) => self.carry_out(want),
            None => self.view.wheel(turns),
        }
    }

    fn look_if_gone(&mut self) {
        let gone = !endtask::any_alive(&self.ending);
        if gone {
            if let Some(s) = &self.sampler {
                s.read_now();
            }
            // What they held is free now.
            if self.view.page == Page::InUse {
                self.read(Page::InUse);
            }
        }
        // Another page has no row that waits, but its list does.
        const PATIENCE: Duration = Duration::from_secs(10);
        if gone || (self.view.ending.is_none() && (self.view.page == Page::Processes || self.watched.elapsed() > PATIENCE)) {
            self.ending.clear();
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_GONE);
            }
        }
    }

    /// Takes in what the threads have sent.
    fn hear(&mut self) {
        let now = self.now_ms();
        let all: Vec<News> = self.news.try_iter().collect();
        for news in all {
            match news {
                // It was asked for before the window went to rest.
                News::Reading(_) if self.rests => {}
                News::Reading(r) => {
                    self.view.read(r, now);
                    if self.warms > 0 {
                        self.warms -= 1;
                        if self.warms == WARM_AGAIN {
                            // What only its start has needed.
                            self.give_memory_back();
                        }
                        if self.warms == 0 {
                            // It may have been switched off meanwhile.
                            if self.waits && ready::is_wanted() {
                                self.rest();
                            } else {
                                self.closing = true;
                            }
                            continue;
                        }
                    }
                    if !unsafe { IsIconic(self.hwnd) }.as_bool() {
                        match self.view.page {
                            Page::Connections => self.read(Page::Connections),
                            Page::Details if self.view.pages.inside == Inside::Threads => self.read_threads(),
                            Page::Performance if self.view.readings.is_multiple_of(DRIVES_EVERY) => self.ask_drives(),
                            _ => {}
                        }
                    }
                }
                News::Sockets(all) => {
                    let apps = self.view.apps().to_vec();
                    self.view.pages.set_sockets(&all, &apps);
                }
                News::Holders(path, found, looked) => {
                    let apps = self.view.apps().to_vec();
                    self.view.pages.set_holders(&path, found, looked, &apps);
                }
                News::Installed(done) => {
                    self.view.working = false;
                    match done {
                        Ok(()) => self.close(),
                        Err(why) => self.view.pages.trouble = Some(why),
                    }
                }
                // What somebody has asked for by now says more.
                News::Known(status) if self.view.update == Status::Unknown => self.view.update = status,
                News::Known(_) => {}
                News::Update(status) => self.view.update = status,
                News::Renewed(Ok(program)) => {
                    // As administrator it isn't started: it would stay one.
                    let later = crate::ready::is_raised().unwrap_or(true);
                    if later || self.is_busy() {
                        (self.view.working, self.view.update) = (false, Status::Placed { later });
                    } else {
                        self.start_again(&program);
                    }
                }
                News::Renewed(Err(why)) => {
                    (self.view.working, self.view.update) = (false, Status::Unknown);
                    self.view.pages.trouble = Some(why);
                }
                News::Left(done) => {
                    self.view.working = false;
                    match (done, &mut self.view.welcome) {
                        (Err(why), _) => self.view.pages.trouble = Some(why),
                        (Ok(()), Some(setup::Stage::Leave(l))) => l.gone = true,
                        _ => {}
                    }
                }
                News::Pinned(is) => self.view.pinned = is,
                News::Heat(drives) => self.view.heat.drives = drives,
                News::About(about, cards) => {
                    self.view.about = about;
                    self.view.machine.cards = cards;
                }
                News::AllHeld(held, unseen) => {
                    self.view.pages.set_all_held(held, unseen);
                    self.view.show_all_held();
                }
                News::InTheWay(files, names) => self.view.in_the_way(&files, &names),
                News::Inside(id, threads, modules) => self.view.pages.set_inside(id, threads, modules),
                News::Details(id, details, files, sockets) => self.view.pages.set_details(id, details, files, &sockets),
                News::Tasks(all) => self.view.pages.set_tasks(all),
                News::Startup(all) => {
                    self.asked_signers.clear();
                    self.view.set_startup(&all);
                }
                News::Signed(program, who) => self.view.signed(program, who),
                News::Listing(id, place, list) => {
                    if let Some(other) = self.view.other.as_mut().filter(|o| o.tabs.iter().any(|t| t.id == id)) {
                        other.read(id, &place, list);
                    } else {
                        self.view.files.room = explorer_room(&self.view);
                        self.view.files.read(id, &place, list);
                    }
                    self.view.show_sizes();
                    self.measure(id);
                    self.compare();
                    self.follow_tags();
                    self.look_at_git();
                }
                News::Sizes(all) => self.view.measured(all, now),
                News::Leads(tab, from, leads) => {
                    let t = self.view.files.tab();
                    // Whoever has gone on since doesn't want to be taken away.
                    if t.id == tab && t.place == from {
                        let want = self.view.led(leads);
                        self.carry_out(want);
                    }
                }
                News::Compared(pair, found) => self.view.compared(&pair, &found),
                News::Found(a) => self.view.files.set_found(a.typed, a.found, a.reading),
                News::Changed(dir) => {
                    self.look_at_room();
                    self.view.sizes_are_old(&dir);
                    if self.view.page == Page::Files && self.view.files.tab().place == Place::Folder(dir) {
                        let want = self.view.files.refresh();
                        self.explore(want);
                    }
                }
                News::Copying(title, progress) => {
                    if self.view.job.is_none() {
                        self.show_job(Job { title, progress, copies: true, pauses: false, since: Instant::now() });
                    }
                }
                News::Tags(tags) => self.view.set_tags(tags),
                News::Checked(op) => self.change(op),
                // One that was stopped may say something still.
                News::Flow(who, _) if who != self.wires || self.wire.is_none() => {}
                News::Flow(_, None) => {
                    self.wire = None;
                    self.view.hear(None);
                }
                News::Flow(_, flow) => self.view.hear(flow),
                // How far it is moves by itself.
                News::Shared(share::News::Begins) => self.start_timer(),
                News::Shared(what) => {
                    if let (Some(u), share::News::Trouble(why)) = (&mut self.unseen, &what) {
                        // Said at once, and again when all of it is over.
                        tray::say(self.hwnd, &u.what, why);
                        u.wrong = Some(why.clone());
                    }
                    if let Some(s) = &mut self.view.shared {
                        if let share::News::Came(path) = &what {
                            s.came = Some(path.clone());
                        }
                        s.news.extend(match &what {
                            share::News::Begins => None,
                            share::News::Sent(name) => Some(format!("Sent: {}", crate::lang::named(name))),
                            share::News::Came(path) => Some(format!("Came: {}", crate::lang::named(&path.file_name().unwrap_or_default().to_string_lossy()))),
                            share::News::Trouble(why) => Some(why.clone()),
                        });
                    }
                }
                News::Away(which, what) => {
                    if which == self.offers {
                        self.away_said(what);
                    }
                }
                News::Into(dir) => {
                    if let Err(e) = away::keep_place(&dir) {
                        crate::log::debug(&format!("the folder isn't remembered: {e}"));
                    }
                    self.view.files.receive_into(dir);
                }
                News::ToSend(files, _) if files.is_empty() => {}
                News::ToSend(files, Reach::Near) => self.share_near(files, true),
                News::ToSend(files, Reach::Far) => self.send_away(files, None),
                News::Coming(what) => {
                    if let Some(c) = &mut self.coming {
                        match what {
                            away::News::Ready(files, _) => c.files = files,
                            away::News::Here { straight } => (c.straight, c.gone) = (Some(straight), false),
                            away::News::Gone => c.gone = true,
                            away::News::Paused(on) => (c.held, c.pace) = (on, away::Pace::default()),
                            // How fast that went says nothing about the line.
                            away::News::Looks(on) => (c.looks, c.gone, c.pace) = (on, false, away::Pace::default()),
                            _ => {}
                        }
                    }
                }
                News::CutOff(all, trouble) => {
                    // What goes on now isn't cut off.
                    let (sends, gets) = (self.away.is_some(), self.coming.is_some());
                    self.view.cut_off = all.into_iter().filter(|n| if n.sends { !sends } else { !gets }).collect();
                    if trouble.is_some() {
                        self.view.file_trouble = trouble;
                    }
                }
                News::Came(done) => {
                    self.coming = None;
                    self.hide_job();
                    self.read_cut_off();
                    match done {
                        Ok(all) => {
                            all.iter().for_each(|f| self.view.sizes_are_old(f));
                            self.view.files.done(ops::Done { whole: true, undo: Some(ops::Undo::Remove(all.clone())), trouble: None }, ops::Turn::New);
                            if let Some(first) = all.first() {
                                let want = self.view.files.seek(first);
                                self.explore(want);
                            }
                        }
                        Err(archive::Fail::Cancelled) => {}
                        Err(why) => self.view.file_trouble = Some(why.words()),
                    }
                }
                News::WhoIsThere(id, spot, wrong) => {
                    self.view.looked(id, &Place::Server(spot.clone()), Err("The server wants to know who you are.".into()));
                    let f = &mut self.view.files;
                    // Whoever has gone on, or is asked something already, isn't asked.
                    if f.tab().id == id && f.tab().place == Place::Server(spot.clone()) && f.ask.is_none() {
                        f.ask_who(&spot, wrong);
                    }
                }
                News::NewServer(id, spot, key) => {
                    self.view.looked(id, &Place::Server(spot.clone()), Err("You haven't been on this server before.".into()));
                    let f = &mut self.view.files;
                    if f.tab().id == id && f.tab().place == Place::Server(spot.clone()) && f.ask.is_none() {
                        f.ask_trust(&spot, key);
                    }
                }
                News::Served(task, done, progress, right) => {
                    if self.view.job.as_ref().is_some_and(|j| Arc::ptr_eq(&j.progress, &progress)) {
                        self.hide_job();
                    }
                    self.served(&task, done, right);
                }
                News::Cloud(added, progress) => {
                    if self.view.job.as_ref().is_some_and(|j| Arc::ptr_eq(&j.progress, &progress)) {
                        self.hide_job();
                    }
                    self.read_places();
                    match added {
                        Ok(spot) => {
                            let want = self.view.led(Ok(Leads::Server(Box::new(spot), None)));
                            self.carry_out(want);
                        }
                        Err(why) => self.view.file_trouble = Some(why),
                    }
                }
                News::Player(number, player) => {
                    // Something else may have been chosen meanwhile, or done
                    // with the file.
                    if self.plays == number && self.player.is_none() {
                        self.player = Some(player);
                        unsafe {
                            SetTimer(Some(self.hwnd), TIMER_PLAY, PLAY_MS, None);
                        }
                    }
                }
                News::Plays(true) => {}
                News::Plays(false) => {
                    self.stop_playing();
                    self.view.file_trouble = Some("Windows can't play this one. Open it to have its own program play it.".into());
                }
                News::Syncs(all) => {
                    self.view.syncs = all;
                    if self.view.syncs.iter().any(Shown::is_at_work) {
                        unsafe {
                            SetTimer(Some(self.hwnd), TIMER_JOB, JOB_MS, None);
                        }
                    }
                    self.rest_timer();
                }
                News::SyncSum(a, b, sum, progress) => {
                    if self.view.job.as_ref().is_some_and(|job| Arc::ptr_eq(&job.progress, &progress)) {
                        self.hide_job();
                    }
                    match sum {
                        Ok(sum) => self.view.files.ask_sync(a, b, sum),
                        Err(why) => self.view.file_trouble = Some(why).filter(|w| !w.is_empty()),
                    }
                }
                News::SoFar(id, place, list) => {
                    self.view.looked_so_far(id, &place, list.clone());
                    if let Some(l) = self.under_way.as_mut().filter(|l| l.0 == id && l.1 == place) {
                        l.2 = Some(list);
                    }
                }
                News::Looked(id, place, list, progress) => {
                    let is_ours = self.view.job.as_ref().zip(progress.as_ref()).is_some_and(|(job, p)| Arc::ptr_eq(&job.progress, p));
                    if is_ours {
                        self.hide_job();
                        self.under_way = None;
                    }
                    // Of one that was left for another only a part came, and nobody asked for that.
                    if let Some(list) = list.as_ref().filter(|_| is_ours || progress.is_none()) {
                        // A few of them: they can be large.
                        const KEPT: usize = 4;
                        // It gets older, also when only what is gone was left out.
                        let since = self.looked.iter().find(|l| l.0 == place && l.2.elapsed() < STILL_TRUE).map_or_else(Instant::now, |l| l.2);
                        self.looked.retain(|l| l.0 != place);
                        self.looked.push((place.clone(), Arc::new(list.clone()), since));
                        let gone = self.looked.len().saturating_sub(KEPT);
                        self.looked.drain(..gone);
                    }
                    self.view.looked(id, &place, list.ok_or_else(|| "It was stopped.".to_string()));
                }
                News::FilesDone(done, shown, turn, right) => {
                    self.changing = self.changing.saturating_sub(1);
                    self.look_at_room();
                    let still = self.changing > 0;
                    std::iter::once(&mut self.view.files).chain(&mut self.view.other).for_each(|f| f.changing = still);
                    for dir in std::mem::take(&mut self.touched) {
                        self.view.sizes_are_old(&dir);
                    }
                    if self.view.job.as_ref().zip(shown).is_some_and(|(job, p)| Arc::ptr_eq(&job.progress, &p)) {
                        self.hide_job();
                    }
                    match done {
                        Ok(done) => {
                            if let Some(ops::Undo::Turn(files, _)) = &done.undo {
                                // They look another way now, also in the preview.
                                self.icons.forget_pictures(files);
                                self.peeked = None;
                            }
                            self.view.file_trouble = done.trouble.clone();
                            self.view.pane(right).done(done, turn);
                        }
                        Err(why) => self.view.file_trouble = Some(why),
                    }
                    let want = self.view.files.refresh();
                    self.explore(want);
                    if let Some(want) = self.view.other.as_mut().map(Files::refresh) {
                        self.explore(want);
                    }
                }
                News::JobDone(done, from) => self.job_done(done, from),
                News::Kept(recent, searches) => (self.view.recent, self.view.searches) = (recent, searches),
                News::Bin(held) | News::Room(room::Told::Bin(held)) => self.view.bin = held,
                News::Room(room::Told::Drives(now)) => self.view.set_room(&now),
                News::Git(dir, marks) => std::iter::once(&mut self.view.files).chain(&mut self.view.other).for_each(|f| f.set_git(&dir, marks.clone())),
                News::Slide(key, picture) => {
                    // One may have gone on by now.
                    if self.slide_keys.contains(&key) {
                        self.icons.insert(key, picture.and_then(|px| upload(&self.dev, &px).ok()));
                    }
                }
                News::Summed(file, sum, progress) => {
                    if self.view.job.as_ref().is_some_and(|j| Arc::ptr_eq(&j.progress, &progress)) {
                        self.hide_job();
                    }
                    // Stopped by hand: then nobody waits for it either.
                    let sum = sum.map_err(|why| if why.is_empty() { "It was stopped.".to_string() } else { why });
                    // The other pane may be in use by now.
                    std::iter::once(&mut self.view.files).chain(&mut self.view.other).for_each(|f| f.set_sum(&file, sum.clone()));
                }
                News::Made(made, progress, right) => {
                    if self.view.job.as_ref().zip(progress).is_some_and(|(job, p)| Arc::ptr_eq(&job.progress, &p)) {
                        self.hide_job();
                    }
                    match made {
                        Ok(Some(new)) => {
                            self.view.sizes_are_old(&new);
                            let pane = self.view.pane(right);
                            pane.done(ops::Done { whole: true, undo: Some(ops::Undo::Remove(vec![new.clone()])), trouble: None }, ops::Turn::New);
                            let want = pane.seek(&new);
                            self.explore(want);
                        }
                        Ok(None) => {}
                        Err(why) => self.view.file_trouble = Some(why),
                    }
                }
                News::Words(found) => {
                    let said = match found {
                        Ok(text) if text.trim().is_empty() => "There is no text in it that Windows can read.".into(),
                        Ok(text) => shell::copy_text(self.hwnd, &text).map_or_else(|e| e.message(), |()| "The text in it is copied. Paste it where you want it.".into()),
                        Err(why) => why,
                    };
                    self.view.file_trouble = Some(said);
                }
                News::Mounted(root) => {
                    self.read_places();
                    if self.view.page == Page::Files && self.view.files.ask.is_none() {
                        self.click(Hit::Shortcut(root));
                    }
                }
                News::TookOut(root, done, names) => {
                    let name = lang::named(root.to_string_lossy().trim_end_matches('\\'));
                    self.view.file_trouble = Some(match done {
                        Ok(()) => format!("{name} can be taken out now."),
                        Err(disc::Stays::Why(why)) => why,
                        Err(disc::Stays::InUse) if names.is_empty() => format!("Something still uses {name}. Close what is open from it, and try again."),
                        Err(disc::Stays::InUse) => format!("{name} is still in use by {}. Close it there first.", lang::named(&names.join(", "))),
                    });
                    self.watch_room();
                    self.read_places();
                }
                News::Shortcuts(all) => {
                    self.view.shortcuts = all;
                    self.view.set_pins(pins::load());
                }
                News::Peek(peek, picture) => {
                    if self.peeked.as_ref() == Some(&peek.path) {
                        self.icons.insert(PEEK.into(), picture.and_then(|px| upload(&self.dev, &px).ok()));
                        self.view.peek = Some(*peek);
                    }
                }
                // Only the page that is wanted by now: several may be on their way.
                News::Page(path, at, page) if self.view.peek.as_ref().is_some_and(|p| p.path == path && p.pages.is_some_and(|n| n.0 == at)) => {
                    self.icons.insert(PEEK.into(), page.and_then(|px| upload(&self.dev, &px).ok()));
                }
                News::Page(..) => {}
                News::Services(all) => self.view.pages.set_services(&all),
                News::Disks(all) => self.view.pages.set_disks(&all),
                News::Defaults(done) => {
                    self.view.pages.trouble = done.err();
                    self.view.defaults = defaults::now();
                    self.tell_the_other(WM_SWITCHED);
                    self.listen_or_not();
                }
                News::Trouble(words) if self.view.page == Page::Files => self.view.file_trouble = Some(words),
                News::Trouble(words) => self.view.pages.trouble = Some(words),
                News::Usage(l) => self.view.past.set_ledger(l),
                News::Network(p) => self.view.past.set_net(p),
                News::NetworkOf(day, apps) => self.view.past.set_day_net(day, apps),
                News::Icon(path, pixels) => {
                    let bmp = pixels.and_then(|px| upload(&self.dev, &px).inspect_err(|e| crate::log::debug(&format!("an icon failed: {e}"))).ok());
                    self.icons.insert(path, bmp);
                }
                News::Replaced => unsafe {
                    let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                },
            }
        }
        if self.closing && self.may_close() {
            unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        } else if self.unseen.is_some() {
            // Only when it is over: how far it is says the timer.
            if self.on_its_way().is_none() {
                self.see_to_the_icon();
            }
        } else if !self.rests && !unsafe { IsIconic(self.hwnd) }.as_bool() {
            self.redraw();
        }
    }

    /// Fits the drawing surface to the window, and draws.
    fn layout(&mut self) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        if w < 1.0 || h < 1.0 {
            // Minimised.
            return;
        }
        if let Err(e) = self.fit(w, h) {
            return self.failed("resizing", &e);
        }
        self.view.size = (w / self.scale, h / self.scale);
        self.view.clamp();
        self.redraw();
    }

    fn fit(&mut self, w: f32, h: f32) -> Result<()> {
        self.surface = self.dev.create_surface(w, h)?;
        let brush = self.dev.compositor.CreateSurfaceBrushWithSurface(&self.surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        self.content.SetBrush(&brush)?;
        self.content.SetSize(Vector2 { x: w, y: h })
    }

    /// Who stands for the programs that show: each is read once, one after the other.
    fn ask_signers(&mut self) {
        let mut all = self.view.unknown_signers();
        if all.is_empty() {
            return;
        }
        all.retain(|p| self.asked_signers.insert(p.clone()));
        if all.is_empty() || cfg!(test) {
            return;
        }
        let post = self.post.clone();
        shell::aside("signers", move || {
            for program in all {
                // A link says nothing about what it leads to.
                let path = std::path::Path::new(&program);
                let is_link = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
                let who = if is_link { links::leads_to(path).map_or(crate::signed::Signed::Unknown, |to| crate::signed::of(&to)) } else { crate::signed::of(path) };
                post.send(News::Signed(program, who));
            }
        });
    }

    fn redraw(&mut self) {
        self.begin_to_slide();
        self.see_to_slides();
        self.keep_awake();
        self.keep_styles();
        self.look();
        self.ask_signers();
        self.place_film();
        controls::set_light(self.light);
        let theme = Theme { text: ink(), subtext: faint(0x9E), accent: controls::window_accent(ACCENT) };
        let mut hits = Vec::new();
        self.text.heard.replace((self.is_heard && reader::is_heard()).then(Vec::new));
        let (view, icons) = (&self.view, &self.icons);
        let own_back = (!crate::render::mica()).then_some(if self.light { SOLID_LIGHT } else { SOLID });
        // Whoever listens hears where things are, not how they get there.
        // And out of sight nothing has to move.
        let is_seen = !self.rests && self.warms == 0;
        let moves = view.smooth && is_seen && self.text.heard.borrow().is_none();
        self.text.boxes.begin();
        self.text.motion.begin(self.started.elapsed().as_secs_f64() * 1000.0, moves);
        let drawn = draw_on(&self.surface, &self.dev.dwrite, &self.text, &theme, self.scale, |p| {
            if let Some(back) = own_back {
                p.round_rect(RectF { x: 0.0, y: 0.0, w: view.size.0, h: view.size.1 }, 0.0, back);
            }
            view.draw(p, icons, &mut hits);
        });
        self.dev.send_off();
        match drawn {
            Ok(()) => {
                self.hits = hits;
                if let Some(heard) = self.text.heard.take() {
                    let (all, focus) = self.view.spoken(&heard, &self.hits);
                    reader::show(self.hwnd, self.scale, all, focus);
                    self.told = Some(Instant::now());
                }
                for path in self.icons.take_wanted() {
                    let _ = self.ask_icon.send(path);
                }
            }
            Err(e) => self.failed("drawing", &e),
        }
        // While something moves the next picture follows; then nothing is drawn any more.
        let moves = self.text.motion.is_busy() || self.slides.is_some() || self.rolls.is_some();
        if !moves {
            if self.beat.take().is_some() {
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_STILL, STILL_MS, None);
                }
            }
        } else if self.beat.is_none() {
            self.beat = Beat::start(self.hwnd);
        }
    }

    /// Out of sight after it was used. The graphics driver keeps what it once
    /// needed for as long as there is the device it was for, so that is a new one
    /// from now on. After a few more readings it rests.
    fn put_away(&mut self) {
        if !cfg!(test) {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        self.wire = None;
        self.warms = WARM_AGAIN;
        self.tidy();
        self.renew();
        self.give_memory_back();
    }

    /// What the next readings need comes back by itself, and nothing else.
    fn give_memory_back(&self) {
        if self.holds
            && let Err(e) = ready::give_back()
        {
            crate::log::debug(&format!("the memory isn't given back: {e}"));
        }
    }

    /// The next time begins where one looks first, with nothing chosen.
    fn tidy(&mut self) {
        let want = self.view.click(Hit::Page(Page::Processes));
        self.carry_out(want);
        self.view.forget();
        self.asked_signers.clear();
    }

    /// Doing nothing until it is wanted again. What it needs for that stays in
    /// memory.
    fn rest(&mut self) {
        self.rests = true;
        (self.sampler, self.wire) = (None, None);
        // It writes down what it has first, and nobody waits for that.
        if let Some(counter) = self.counter.take() {
            shell::aside("counted", move || drop(counter));
        }
        self.view.hear(None);
        self.tidy();
        self.redraw();
        if self.holds
            && let Err(e) = ready::hold_memory()
        {
            crate::log::debug(&format!("the memory isn't held: {e}"));
        }
    }

    /// Shown, on a screen that is there, above the others.
    fn come_forward(&self) {
        unsafe {
            if !IsWindowVisible(self.hwnd).as_bool() {
                // The screen it was on may be gone.
                if MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONULL).is_invalid() {
                    let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                    let mut now = RECT::default();
                    if GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut screen).as_bool() && GetWindowRect(self.hwnd, &mut now).is_ok() {
                        let r = in_the_middle(screen.rcWork, (now.right - now.left, now.bottom - now.top));
                        let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
            if self.view.role == Role::Tasks {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            }
            if IsIconic(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    /// Both windows have the same settings: what one of them changed the other shows.
    fn tell_the_other(&self, what: u32) {
        let other = class(if self.view.role == Role::Files { Role::Tasks } else { Role::Files });
        // SAFETY: plain calls; there may be no other window.
        unsafe {
            if let Ok(w) = FindWindowW(other, None) {
                let _ = PostMessageW(Some(w), what, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// How the switches in the settings are now, whoever has changed them.
    fn read_switches(&mut self) {
        self.view.background = autostart::is_on();
        self.view.waits = ready::is_wanted();
        self.view.updates = update::is_wanted();
        self.view.defaults = defaults::now();
        if !cfg!(test) {
            self.view.smooth = crate::ui::spring::is_wanted();
            self.waits = self.view.role == Role::Tasks && ready::may_wait();
        }
        self.listen_or_not();
    }

    /// It is wanted again.
    fn wake(&mut self) {
        if std::mem::take(&mut self.rests) {
            (self.sampler, self.counter) = (measure(&self.post), count(&self.post));
            // The other window may have changed something meanwhile.
            self.read_switches();
            self.redraw();
        }
    }

    /// The other program gets these; none: it was cancelled.
    fn give(&mut self, files: &[PathBuf]) {
        let Some(answer) = self.view.files.pick.as_ref().map(|p| p.answer(files)) else { return };
        self.answer(&answer);
        let Some(pick) = &self.view.files.pick else { return };
        let folder = files.first().and_then(|f| if pick.ask.mode == Mode::Folder { Some(f.as_path()) } else { f.parent() });
        if let Some(folder) = folder.filter(|_| !cfg!(test)) {
            asker::keep_folder(&pick.ask.app, folder);
        }
        self.close();
    }

    /// Tells the program that has asked, once. Its window comes to the front before
    /// that: it is switched off while it waits, browsers switch it on again only
    /// after we are gone, and Windows would go to any other window then.
    fn answer(&mut self, answer: &Answer) {
        let Some(asker) = self.asker.take() else { return };
        // SAFETY: plain calls about our window and the one it belongs to.
        unsafe {
            // Whoever has gone somewhere else meanwhile stays there.
            if GetActiveWindow() == self.hwnd
                && let Ok(program) = GetWindow(self.hwnd, GW_OWNER)
            {
                // The program may do so itself once it has the answer.
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = SetForegroundWindow(program);
                // Windows may refuse that. As ours belongs to it, the two share what
                // is active, and there nobody has to be asked.
                let _ = SetActiveWindow(program);
            }
        }
        asker.answer(answer);
    }

    /// The explorer sees to the folders that are kept the same.
    fn keep_in_sync(&mut self) {
        if self.view.role == Role::Files && self.view.welcome.is_none() && self.view.files.pick.is_none() && !cfg!(test) {
            let post = self.post.clone();
            self.syncs = Syncs::start(move |all| post.send(News::Syncs(all)));
        }
    }

    /// Once a day, unless the user doesn't want it: is there a newer version?
    fn look_for_update(&self) {
        if cfg!(test) || crate::stand_in::is_alone() {
            return;
        }
        let post = self.post.clone();
        shell::aside_waiting("update", move || {
            let (status, is_time) = update::known();
            post.send(News::Known(status));
            if is_time {
                post.send(News::Update(update::look()));
            }
        });
    }

    /// The new version goes on where this one ends.
    fn start_again(&mut self, program: &std::path::Path) {
        let kind = if self.view.role == Role::Files { start::FILES } else { start::TASKS };
        let begin = |args: &[&str]| std::process::Command::new(program).args(args).spawn();
        if let Err(e) = begin(&[crate::RENEW]).and_then(|_| begin(&[crate::AFTER, &std::process::id().to_string(), kind])) {
            self.view.pages.trouble = Some(format!("The new version is there, but didn't start: {e}"));
            (self.view.working, self.view.update) = (false, Status::Placed { later: false });
            return;
        }
        self.close();
    }

    fn listen(&mut self, quietly: bool) {
        let post = self.post.clone();
        self.wires += 1;
        let who = self.wires;
        self.wire = Some(wire::watch(quietly, move |f| post.send(News::Flow(who, f))));
    }

    /// What each app sends and receives shows by itself where the user has
    /// allowed that, and as long as there is a column for it.
    fn listen_or_not(&mut self) {
        let shows = self.view.role == Role::Tasks && self.view.columns.contains(&Column::Net);
        if !shows {
            self.wire = None;
            self.view.hear(None);
        } else if self.wire.is_none() && !cfg!(test) && !crate::stand_in::is_alone() && wire::listens_by_itself(shows, self.rests, self.view.defaults.network) {
            self.view.asks_flow = true;
            self.listen(true);
        }
    }

    /// Goes on with a new graphics device when that is why something failed.
    fn failed(&mut self, what: &str, e: &windows::core::Error) {
        crate::log::debug(&format!("{what} failed: {e}"));
        if is_loss(e.code()) {
            // The driver takes a moment to come back.
            unsafe {
                SetTimer(Some(self.hwnd), WM_RETRY, RETRY_MS, None);
            }
        }
    }

    fn renew(&mut self) {
        match self.dev.renew() {
            Ok(()) => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), WM_RETRY);
                }
                // Those of the old device can't be drawn any more.
                self.icons.forget();
                // The pictures that fill the screen are read again, too.
                self.slide_keys.clear();
                self.layout();
            }
            Err(e) => crate::log::debug(&format!("no graphics device yet: {e}")),
        }
    }
}

/// Files on their way here from somebody far away.
#[derive(Default)]
struct Coming {
    files: usize,
    straight: Option<bool>,
    gone: bool,
    /// What came the last time is compared with what they have.
    looks: bool,
    /// Whoever sends it has paused it.
    held: bool,
    pace: away::Pace,
}

/// Hears how what comes from far away is doing.
type Hears = Box<dyn Fn(away::News) + Send + Sync>;

#[cfg(not(test))]
fn own_book() -> Book {
    Book::own()
}

/// In tests each window has notes of its own.
#[cfg(test)]
fn own_book() -> Book {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    Book::at(&std::env::temp_dir().join(format!("pixelr-test-book-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))))
}

impl Coming {
    /// It rests, as somebody wanted that here.
    fn paused(&self) -> String {
        if self.files == 0 { "Paused".into() } else { format!("{} · Paused", crate::taskmgr::words::count(self.files, "file", "files")) }
    }

    fn title(&self, total: u64) -> String {
        use crate::taskmgr::words;
        let what = words::count(self.files, "file", "files");
        match (self.straight, self.pace.speed(), self.pace.left(total)) {
            (None, ..) if self.files == 0 => "Looking for the other PC".into(),
            _ if self.gone => format!("{what} · the line is gone, it is tried again"),
            _ if self.looks => format!("{what} · comparing what is here already"),
            _ if self.held => format!("{what} · Paused by them"),
            (Some(false), Some(speed), _) => format!("{what} · {} · through a relay", words::rate(speed)),
            (_, Some(speed), Some(left)) => format!("{what} · {} · {} left", words::rate(speed), words::duration(left.max(60))),
            _ => what,
        }
    }
}

/// Looks once a second what the processes do.
fn measure(post: &Post) -> Option<Sampler> {
    let post = post.clone();
    Sampler::start(move |r| post.send(News::Reading(r))).inspect_err(|e| crate::log::debug(&format!("nothing will be measured: {e}"))).ok()
}

/// Counts for the 30 days, unless another one does.
fn count(post: &Post) -> Option<Counter> {
    let post = post.clone();
    Counter::start(move |l| post.send(News::Usage(l))).inspect_err(|e| crate::log::debug(&format!("nothing will be counted: {e}"))).ok()
}

/// Reads icons one after the other, away from the window.
fn icon_thread(post: Post) -> Sender<String> {
    const PICTURE_PX: i32 = 192;
    const LARGE_PX: i32 = 400;
    const PAINTERS: usize = 4;
    let (ask, asked) = channel::<String>();
    let (pictures, wanted) = channel::<(String, String)>();
    let wanted = Arc::new(std::sync::Mutex::new(wanted));
    for _ in 0..PAINTERS {
        let (wanted, post) = (wanted.clone(), post.clone());
        shell::aside("pictures", move || {
            while let Some((key, file)) = wanted.lock().ok().and_then(|w| w.recv().ok()) {
                // Before the path of one that is drawn large there is a mark.
                let (file, px) = file.strip_prefix('+').map_or((file.as_str(), PICTURE_PX), |f| (f, LARGE_PX));
                post.send(News::Icon(key, crate::render::image::thumbnail(file, px).ok()));
            }
        });
    }
    shell::aside("icons", move || {
        for path in asked {
            // Pictures take longer than icons: they don't hold those up.
            if let Some(file) = path.strip_prefix(PICTURE) {
                let _ = pictures.send((path.clone(), file.to_string()));
                continue;
            }
            let icon = if path.starts_with('*') { kind_icon(&path) } else if crate::render::image::has_lost_icon(std::path::Path::new(&path)) { kind_icon("*folder") } else { file_icon(&path, ICON_PX) }.ok();
            post.send(News::Icon(path, icon));
        }
    });
    ask
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::draw::PeekHit;
    use crate::kept::TestDir;

    /// The real window, out of sight, with its messages handled meanwhile.
    struct Hidden(HWND);

    #[test]
    fn a_new_window_is_in_the_middle_and_fits_its_screen() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        assert_eq!(in_the_middle(r(0, 0, 2560, 1400), (1080, 780)), r(740, 310, 1820, 1090));
        // A laptop at 150 %: it would have been higher than the screen.
        let small = in_the_middle(r(0, 0, 1920, 1032), (1620, 1170));
        assert!(small.top > 0 && small.bottom < 1032 && small.top == 1032 - small.bottom, "{small:?}");
        // A second screen to the left, with the taskbar at its top.
        let left = in_the_middle(r(-1920, 48, 0, 1080), (1080, 780));
        assert_eq!((left.left, left.top), (-1500, 174));
    }

    impl Hidden {
        // Long, as the PC may be crowded: it only ends what would never come.
        fn until(&self, what: &str, done: impl Fn(&Win) -> bool) {
            let end = Instant::now() + Duration::from_secs(60);
            loop {
                let mut msg = MSG::default();
                unsafe {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                if done(state(self.0).unwrap()) {
                    return;
                }
                assert!(Instant::now() < end, "never: {what}; trouble: {:?}, {} rows, {} changes, a job: {}", state(self.0).unwrap().view.file_trouble, state(self.0).unwrap().view.files.rows(), state(self.0).unwrap().changing, state(self.0).unwrap().view.job.is_some());
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn at(&self, hit: &Hit) -> (f32, f32) {
            let w = state(self.0).unwrap();
            let (r, _) = w.hits.iter().rev().find(|(_, h)| h == hit).unwrap_or_else(|| panic!("{hit:?} can't be clicked"));
            (r.x + r.w / 2.0, r.y + r.h / 2.0)
        }

        /// The mouse, on the middle of something.
        fn click(&self, hit: Hit) {
            let (x, y) = self.at(&hit);
            let k = state(self.0).unwrap().scale;
            let at = LPARAM(((y * k) as isize) << 16 | (x * k) as isize);
            unsafe {
                SendMessageW(self.0, WM_LBUTTONDOWN, Some(WPARAM(MK_LBUTTON)), Some(at));
                SendMessageW(self.0, WM_LBUTTONUP, Some(WPARAM(0)), Some(at));
            }
        }
    }

    impl Hidden {
        /// The user's folders, as the sidebar has them.
        fn places(&self) -> Vec<PathBuf> {
            state(self.0).unwrap().view.shortcuts.iter().filter(|s| s.drive.is_none()).map(|s| s.path.clone()).take(4).collect()
        }
    }

    fn picked(w: &Win) -> Vec<String> {
        w.view.files.tab().picked.iter().cloned().collect()
    }

    #[test]
    fn what_rests_keeps_nobody_awake_and_goes_on_with_the_same_button() {
        let dir = TestDir::new("window rests");
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.0.clone()), shown: false, asker: None }).unwrap());
        let win = || state(w.0).unwrap();
        win().redraw();
        assert!(!win().awake.0 && !win().only_rests(), "nothing is on its way");
        // Something that comes from far away.
        win().view.job = Some(Job { title: "2 files".into(), progress: Arc::default(), copies: false, pauses: true, since: Instant::now() - Duration::from_secs(9) });
        win().redraw();
        assert!(win().awake.0);
        let paused = || win().view.job.as_ref().unwrap().progress.paused.load(Ordering::Relaxed);
        w.click(Hit::File(FileHit::PauseJob));
        win().redraw();
        assert!(paused() && !win().awake.0);
        w.click(Hit::File(FileHit::PauseJob));
        win().redraw();
        assert!(!paused() && win().awake.0);
        // What is packed or copied has no such button.
        win().view.job.as_mut().unwrap().pauses = false;
        win().redraw();
        assert!(!win().hits.iter().any(|h| h.1 == Hit::File(FileHit::PauseJob)));
        win().carry_out(Want::PauseJob);
        assert!(!paused());
        win().view.job = None;
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    /// With the mouse, as somebody does it who renames a file.
    #[test]
    fn the_mouse_goes_into_a_text_and_chooses_in_it() {
        let dir = TestDir::new("window text");
        std::fs::write(dir.0.join("Hoday in Rome.txt"), "x").unwrap();
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.0.clone()), shown: false, asker: None }).unwrap());
        w.until("the folder is read", |w| w.view.files.rows() == 1);
        let win = || state(w.0).unwrap();
        w.click(Hit::File(FileHit::Row(0)));
        w.click(Hit::File(FileHit::Cmd(Cmd::Rename)));
        let name = Hit::File(FileHit::Box(false));
        // Where a letter begins: as the one who looks at it would find it.
        let x_of = |letter: usize| {
            let (r, _) = win().hits.iter().rev().find(|h| h.1 == name).unwrap().clone();
            let drawn = win().text.boxes.in_part(r).expect("it was drawn");
            let all: Vec<f32> = (0..(r.w * 4.0) as usize).map(|i| r.x + i as f32 / 4.0).filter(|x| drawn.letter_at(*x) == letter).collect();
            ((all[0] + all[all.len() - 1]) / 2.0, r.y + r.h / 2.0)
        };
        let send = |msg: u32, keys: usize, (x, y): (f32, f32)| {
            let k = win().scale;
            unsafe { SendMessageW(w.0, msg, Some(WPARAM(keys)), Some(LPARAM(((y * k).round() as isize) << 16 | (x * k).round() as isize))) }
        };
        let type_it = |s: &str| s.encode_utf16().for_each(|u| unsafe { let _ = SendMessageW(w.0, WM_CHAR, Some(WPARAM(u.into())), None); });
        let text = || win().view.files.ask.as_ref().unwrap().field.text.clone();
        send(WM_LBUTTONDOWN, MK_LBUTTON, x_of(2));
        send(WM_LBUTTONUP, 0, x_of(2));
        type_it("li");
        assert_eq!(text(), "Holiday in Rome.txt");
        // The arrows go on from there.
        for vk in [VK_RIGHT, VK_RIGHT, VK_DELETE, VK_LEFT] {
            unsafe { SendMessageW(w.0, WM_KEYDOWN, Some(WPARAM(vk.0.into())), None) };
        }
        type_it("-");
        assert_eq!(text(), "Holid-a in Rome.txt");
        // Twice on a word chooses it.
        send(WM_LBUTTONDOWN, MK_LBUTTON, x_of(12));
        send(WM_LBUTTONUP, 0, x_of(12));
        send(WM_LBUTTONDBLCLK, MK_LBUTTON, x_of(12));
        send(WM_LBUTTONUP, 0, x_of(12));
        assert_eq!(win().view.chosen_text().as_deref(), Some("Rome"));
        // Pulled over some letters it chooses these, and lets go with the button.
        send(WM_LBUTTONDOWN, MK_LBUTTON, x_of(0));
        send(WM_MOUSEMOVE, MK_LBUTTON, x_of(7));
        send(WM_LBUTTONUP, 0, x_of(7));
        send(WM_MOUSEMOVE, 0, x_of(3));
        assert_eq!(win().view.chosen_text().as_deref(), Some("Holid-a"));
        type_it("Trip");
        assert_eq!(text(), "Trip in Rome.txt");
        // The address is opened by a click, and by the next one it is gone into.
        unsafe { SendMessageW(w.0, WM_KEYDOWN, Some(WPARAM(VK_ESCAPE.0.into())), None) };
        win().view.type_address();
        win().redraw();
        let all = win().view.chosen_text().unwrap();
        assert_eq!(all, dir.0.display().to_string());
        let (r, _) = win().hits.iter().rev().find(|h| h.1 == Hit::File(FileHit::Address)).unwrap().clone();
        send(WM_LBUTTONDOWN, MK_LBUTTON, (r.x + 20.0, r.y + 10.0));
        send(WM_LBUTTONUP, 0, (r.x + 20.0, r.y + 10.0));
        assert_eq!((win().view.chosen_text(), win().view.address.as_ref().unwrap().text.clone()), (None, all.clone()));
        // Another one right after two is about all of it.
        send(WM_LBUTTONDBLCLK, MK_LBUTTON, (r.x + 20.0, r.y + 10.0));
        send(WM_LBUTTONUP, 0, (r.x + 20.0, r.y + 10.0));
        assert_ne!(win().view.chosen_text().unwrap(), all);
        send(WM_LBUTTONDOWN, MK_LBUTTON, (r.x + 20.0, r.y + 10.0));
        send(WM_LBUTTONUP, 0, (r.x + 20.0, r.y + 10.0));
        assert_eq!(win().view.chosen_text().unwrap(), all);
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    #[test]
    fn what_moves_comes_to_rest_and_then_nothing_is_drawn_any_more() {
        let dir = TestDir::new("window smooth");
        (0..300).for_each(|i| std::fs::write(dir.0.join(format!("{i:03}.txt")), "x").unwrap());
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.0.clone()), shown: false, asker: None }).unwrap());
        w.until("the folder is read", |w| w.view.files.rows() == 300);
        let win = || state(w.0).unwrap();
        let is_at_rest = |w: &Win| w.beat.is_none() && w.rolls.is_none() && w.slides.is_none() && !w.text.motion.is_busy();
        assert!(!win().view.smooth && is_at_rest(win()), "nothing moves in a test that doesn't ask for it");
        win().view.smooth = true;
        win().redraw();
        assert!(is_at_rest(win()), "what is there at first doesn't come flying in");

        // A menu opens: it can be clicked at once, where it will be.
        let (x, y) = w.at(&Hit::File(FileHit::Row(2)));
        // Before its first picture, which may take its time on a PC that is busy.
        let begins = Instant::now();
        let want = win().view.right_click(Some(Hit::File(FileHit::Row(2))), (x, y));
        win().carry_out(want);
        win().redraw();
        let in_menu = |w: &Win| w.hits.iter().skip_while(|h| h.1 != Hit::File(FileHit::CloseMenu)).map(|h| (h.0.x, h.0.y)).collect::<Vec<_>>();
        let first = in_menu(win());
        assert!(first.len() > 5 && win().beat.is_some() && win().text.motion.is_busy());
        w.until("the menu is there", is_at_rest);
        assert!(begins.elapsed() >= Duration::from_millis(125), "not at once: {:?}", begins.elapsed());
        assert_eq!(in_menu(win()), first);
        unsafe { SendMessageW(w.0, WM_KEYDOWN, Some(WPARAM(0x1B)), None) };

        // The wheel ends where it would have been at once.
        let turn = |turns: i32| unsafe { SendMessageW(w.0, WM_MOUSEWHEEL, Some(WPARAM(((turns * 120) as u32 as usize) << 16)), Some(LPARAM(0))) };
        let scroll = |w: &Win| w.view.files.tab().scroll;
        w.until("it is still again", is_at_rest);
        turn(-1);
        turn(-1);
        assert!(win().rolls.is_some() && scroll(win()) < 2.0 * crate::taskmgr::view::WHEEL_STEP);
        w.until("the list stands still", is_at_rest);
        assert!((scroll(win()) - 2.0 * crate::taskmgr::view::WHEEL_STEP).abs() < 0.1, "{}", scroll(win()));
        // What comes in the middle of something else isn't lost: it would stand still half-way.
        turn(-1);
        BUSY.set(true);
        let end = Instant::now() + Duration::from_millis(60);
        w.until("the screen showed some pictures", |_| Instant::now() > end);
        BUSY.set(false);
        unsafe { SendMessageW(w.0, WM_NULL, None, None) };
        let end = Instant::now() + Duration::from_secs(4);
        w.until("it goes on", |w| is_at_rest(w) || Instant::now() > end);
        assert!(is_at_rest(win()), "it stopped half-way");
        // Another folder doesn't go on with it.
        turn(-3);
        let want = win().view.click(Hit::File(FileHit::Cmd(Cmd::NewTab)));
        win().carry_out(want);
        win().redraw();
        w.until("the other folder is read", |w| w.view.files.rows() == 300 && is_at_rest(w));
        assert_eq!(scroll(win()), 0.0);
        // A click is meant for what is seen now.
        turn(-1);
        unsafe { SendMessageW(w.0, WM_KEYDOWN, Some(WPARAM(0x10)), None) };
        assert!(win().rolls.is_none());

        // Switched off, all is there at once again.
        win().view.smooth = false;
        turn(-1);
        assert!(win().rolls.is_none());
        w.until("all is still", is_at_rest);
    }

    #[test]
    #[ignore = "measures how long one picture of the window takes while something moves"]
    fn live_frames() {
        let dir = TestDir::new("window frames");
        (0..300).for_each(|i| std::fs::write(dir.0.join(format!("{i:03}.txt")), "x").unwrap());
        let _queue = crate::ui_thread().unwrap();
        for role in [Role::Files, Role::Tasks] {
            let begin = if role == Role::Files { Begin::Folder(dir.0.clone()) } else { Begin::Usual };
            let w = Hidden(open(RenderDevice::new().unwrap(), Start { role, begin, shown: false, asker: None }).unwrap());
            w.until("it is there", |w| role == Role::Tasks || w.view.files.rows() == 300);
            std::thread::sleep(Duration::from_millis(500));
            for smooth in [false, true] {
                let win = state(w.0).unwrap();
                win.view.smooth = smooth;
                win.view.size = (1400.0, 900.0);
                let mut ms: Vec<f32> = (0..120).map(|i| {
                    if role == Role::Files {
                        win.view.files.wheel(if i % 2 == 0 { -40.0 } else { -41.0 });
                    }
                    let since = Instant::now();
                    win.redraw();
                    since.elapsed().as_secs_f32() * 1000.0
                }).collect();
                ms.sort_by(f32::total_cmp);
                println!("{} smooth {smooth}: half of them under {:.2} ms, nine of ten under {:.2} ms, the slowest {:.2} ms", if role == Role::Files { "explorer" } else { "task manager" }, ms[60], ms[108], ms[119]);
            }
        }
    }

    #[test]
    fn a_pdf_is_read_page_by_page_and_symbols_say_what_they_are() {
        let dir = TestDir::new("window pdf");
        std::fs::write(dir.0.join("Bill.pdf"), crate::render::pdf::made_up(&["One", "Two"])).unwrap();
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.0.clone()), shown: false, asker: None }).unwrap());
        w.until("the folder is read", |w| w.view.files.rows() == 1);
        // Where there is room for a preview, on any screen.
        state(w.0).unwrap().view.size = (1200.0, 760.0);
        if !state(w.0).unwrap().view.files.preview {
            w.click(Hit::File(FileHit::Cmd(Cmd::Preview)));
        }
        w.click(Hit::File(FileHit::Row(0)));
        let pages = |w: &Win| w.view.peek.as_ref().and_then(|p| p.pages);
        w.until("the first page is there", |w| pages(w) == Some((0, 2)) && w.icons.get_ready(PEEK).is_some());
        state(w.0).unwrap().icons.insert(PEEK.into(), None);
        w.click(Hit::Peek(PeekHit::Page { to: 1, next: true }));
        w.until("the second page is there", |w| pages(w) == Some((1, 2)) && w.icons.get_ready(PEEK).is_some());
        std::fs::remove_file(dir.0.join("Bill.pdf")).expect("nobody holds it");

        // The pointer comes to rest on a symbol.
        let win = state(w.0).unwrap();
        let (r, _) = win.hits.iter().rev().find(|(_, h)| *h == Hit::File(FileHit::Cmd(Cmd::TwoPanes))).unwrap();
        let at = LPARAM((((r.y + 9.0) * win.scale) as isize) << 16 | ((r.x + 9.0) * win.scale) as isize);
        unsafe { SendMessageW(w.0, WM_MOUSEMOVE, None, Some(at)) };
        assert_eq!(state(w.0).unwrap().view.hint, None, "not at once");
        // The real mouse isn't here, and Windows says so at once: that ends the wait.
        w.until("Windows says that it isn't there", |w| w.view.ptr.at.is_none());
        state(w.0).unwrap().tracking = true;
        unsafe { SendMessageW(w.0, WM_MOUSEMOVE, None, Some(at)) };
        w.until("it is said what it is", |w| w.view.hint.as_ref().is_some_and(|h| h.keys == "F7"));
        unsafe { SendMessageW(w.0, WM_MOUSELEAVE, None, None) };
        assert_eq!(state(w.0).unwrap().view.hint, None);
    }

    #[test]
    fn the_real_window_packs_unpacks_moves_and_takes_back() {
        let dir = TestDir::new("window");
        std::fs::create_dir(dir.0.join("Trip")).unwrap();
        for i in 0..40 {
            std::fs::write(dir.0.join("Trip").join(format!("ছবি {i}.txt")), format!("line {i} ").repeat(2000)).unwrap();
        }
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.0.clone()), shown: false, asker: None }).unwrap());
        let row = |n| Hit::File(FileHit::Row(n));
        let cmd = |c| Hit::File(FileHit::Cmd(c));
        w.until("the folder is read", |w| w.view.files.rows() == 1);

        w.click(row(0));
        w.click(cmd(Cmd::Pack(archive::Kind::Zip)));
        w.until("the archive is made and chosen", |w| picked(w) == ["Trip.zip"]);
        w.click(cmd(Cmd::Unpack));
        w.until("it is unpacked beside it", |w| picked(w) == ["Trip (2)"]);
        for i in 0..40 {
            let of = |d: &str| std::fs::read(dir.0.join(d).join(format!("ছবি {i}.txt"))).unwrap();
            assert!(of("Trip") == of("Trip (2)"));
        }

        w.click(cmd(Cmd::Undo));
        w.until("unpacking is taken back", |w| w.view.files.rows() == 2 && w.changing == 0);
        assert!(!dir.0.join("Trip (2)").exists() && dir.0.join("Trip").exists());

        // Dropped on the folder in the first row, the archive moves into it.
        let (x, y) = w.at(&row(0));
        let mut at = POINT { x: (x * state(w.0).unwrap().scale) as i32, y: (y * state(w.0).unwrap().scale) as i32 };
        let _ = unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(w.0, &mut at) };
        drag::pretend(vec![dir.0.join("Trip.zip")]);
        let done = unsafe { SendMessageW(w.0, drag::WM_DROPPED, Some(WPARAM(0)), Some(LPARAM((at.y as u32 as isize) << 32 | at.x as u32 as isize))) };
        assert_eq!(done.0, 2, "a move on the same drive");
        w.until("it is in the folder", |w| w.changing == 0 && w.view.files.rows() == 1);
        assert!(dir.0.join("Trip/Trip.zip").exists());
        w.click(cmd(Cmd::Undo));
        w.until("it is back", |w| w.changing == 0 && w.view.files.rows() == 2);

        // What was taken back isn't offered again once something new is made.
        assert!(state(w.0).unwrap().view.files.can_redo());
        w.click(row(0));
        w.click(cmd(Cmd::Pack(archive::Kind::Zip)));
        w.until("another archive is made", |w| picked(w) == ["Trip (2).zip"]);
        assert!(!state(w.0).unwrap().view.files.can_redo());

        // One file more in the archive, from inside it, and back.
        let new = TestDir::new("window more");
        std::fs::write(new.0.join("more.txt"), "more").unwrap();
        let zip = dir.0.join("Trip (2).zip");
        let want = state(w.0).unwrap().view.open_file_row(1);
        state(w.0).unwrap().carry_out(want);
        w.until("the archive is open", |w| matches!(w.view.files.tab().place, Place::Inside { .. }) && w.view.files.rows() == 1);
        state(w.0).unwrap().edit(Edit { archive: zip.clone(), add: vec![new.0.join("more.txt")], ..Edit::default() });
        w.until("it is in the archive", |w| w.changing == 0 && w.view.files.rows() == 2);
        w.click(cmd(Cmd::Undo));
        w.until("and out again", |w| w.changing == 0 && w.view.files.rows() == 1);
        w.click(Hit::File(FileHit::Cmd(Cmd::Up)));
        w.until("back in the folder", |w| w.view.files.rows() == 3);
        std::fs::remove_file(zip).unwrap();
        w.click(cmd(Cmd::Refresh));
        w.until("it is gone", |w| w.view.files.rows() == 2);

        // Many files are copied by ourselves, and taken back all the same.
        let many = TestDir::new("window many");
        std::fs::create_dir(many.0.join("Many")).unwrap();
        (0..100).for_each(|i| std::fs::write(many.0.join(format!("Many/ছবি {i}.txt")), i.to_string()).unwrap());
        state(w.0).unwrap().change(Op::Copy { files: vec![many.0.join("Many")], to: dir.0.clone() });
        w.until("they are copied", |w| w.changing == 0 && w.view.files.rows() == 3);
        assert!(state(w.0).unwrap().view.job.is_none());
        assert!((0..100).all(|i| std::fs::read_to_string(dir.0.join(format!("Many/ছবি {i}.txt"))).unwrap() == i.to_string()));
        w.click(cmd(Cmd::Undo));
        w.until("the copies are gone again", |w| w.changing == 0 && w.view.files.rows() == 2);

        // Another start with a folder shows it in a tab, whatever page is open.
        w.click(Hit::Page(Page::Settings));
        let send = |begin: &Begin| {
            let (number, text) = begin.sent().unwrap();
            let data = COPYDATASTRUCT { dwData: number, cbData: text.len() as u32, lpData: text.as_ptr().cast_mut().cast() };
            unsafe { SendMessageW(w.0, WM_COPYDATA, Some(WPARAM(0)), Some(LPARAM(&raw const data as isize))) }.0
        };
        assert_eq!(send(&Begin::Folder(dir.0.join("Trip"))), 1);
        w.until("the folder is shown", |w| w.view.page == Page::Files && w.view.files.rows() == 40);
        assert_eq!(state(w.0).unwrap().view.files.tabs.len(), 2);
        // It isn't lost while the window is in the middle of something.
        BUSY.set(true);
        let taken = send(&Begin::File(dir.0.join("Trip.zip")));
        BUSY.set(false);
        assert_eq!(taken, 1);
        w.until("the file is shown in its folder", |w| w.view.files.rows() == 2 && picked(w) == ["Trip.zip"]);
        // Home has a tile for each folder and drive, and they are in the sidebar too.
        w.click(Hit::Home);
        w.until("Home is shown", |w| w.view.files.is_home() && w.hits.iter().filter(|h| matches!(&h.1, Hit::File(FileHit::Crumb(Place::Folder(_))))).count() > 3);
        assert!(state(w.0).unwrap().hits.iter().filter(|h| matches!(&h.1, Hit::Shortcut(_))).count() > 3);
        assert!(state(w.0).unwrap().sampler.is_none(), "the explorer measures nothing");
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    #[test]
    fn the_task_managers_window_opens_every_page_and_its_lists_can_be_pulled() {
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Tasks, begin: Begin::Usual, shown: false, asker: None }).unwrap());
        for page in [Page::Performance, Page::History, Page::Connections, Page::InUse, Page::Startup, Page::Services, Page::Tasks, Page::Disks, Page::Settings, Page::Processes] {
            w.click(Hit::Page(page));
            w.until("the page is open", |w| w.view.page == page && !w.hits.is_empty());
        }
        // The mouse takes the scroll bar to its end.
        let bar = |w: &Win| w.hits.iter().find(|h| matches!(h.1, Hit::Scroll(_))).map(|h| h.0);
        w.until("there is more than fits", |w| bar(w).is_some());
        let (track, k) = (bar(state(w.0).unwrap()).unwrap(), state(w.0).unwrap().scale);
        let at = |y: f32| LPARAM(((y * k) as isize) << 16 | ((track.x + 7.0) * k) as isize);
        unsafe {
            SendMessageW(w.0, WM_LBUTTONDOWN, Some(WPARAM(MK_LBUTTON)), Some(at(track.y + 5.0)));
            SendMessageW(w.0, WM_MOUSEMOVE, Some(WPARAM(MK_LBUTTON)), Some(at(track.bottom() + 300.0)));
            assert!(state(w.0).unwrap().view.scroll > 100.0);
            SendMessageW(w.0, WM_LBUTTONUP, Some(WPARAM(0)), Some(at(track.bottom() + 300.0)));
            let there = state(w.0).unwrap().view.scroll;
            SendMessageW(w.0, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at(track.y)));
            assert_eq!(state(w.0).unwrap().view.scroll, there, "it was let go");
            DestroyWindow(w.0).unwrap();
        }
    }

    #[test]
    fn the_task_manager_waits_out_of_sight_and_is_there_at_once() {
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Tasks, begin: Begin::Ready, shown: false, asker: None }).unwrap());
        let win = || state(w.0).unwrap();
        win().waits = true;
        w.until("it has seen everything once and rests", |w| w.rests);
        assert!(win().sampler.is_none() && win().counter.is_none(), "it measures and counts nothing meanwhile");
        // The list is there before anything is read anew.
        let show = || unsafe { SendMessageW(w.0, WM_SHOW, None, None) };
        show();
        assert!(!win().rests && win().sampler.is_some() && win().counter.is_some() && !win().view.apps().is_empty() && !win().hits.is_empty());
        let row = win().hits.iter().find(|h| matches!(h.1, Hit::Row(_))).unwrap().1.clone();
        w.click(row);
        assert!(win().view.picked.is_some());
        w.click(Hit::Page(Page::Performance));
        // The button at the corner, and Alt+F4.
        let close = || unsafe { SendMessageW(w.0, WM_SYSCOMMAND, Some(WPARAM(SC_CLOSE as usize)), None) };
        win().view.smooth = true;
        win().redraw();
        close();
        assert!(win().view.page == Page::Processes && win().view.picked.is_none(), "nothing is chosen in a list that will be old");
        assert!(win().beat.is_none() && !win().text.motion.is_busy(), "nothing moves where nobody sees it");
        show();
        assert!(!win().rests && win().warms == 0, "wanted again right away: it goes on as if nothing was");
        close();
        w.until("it rests again", |w| w.rests);
        assert!(win().sampler.is_none() && win().counter.is_none());
        show();
        assert!(!win().rests && !win().view.apps().is_empty());
        // Who doesn't want that has it closed.
        win().waits = false;
        close();
        assert!(!unsafe { IsWindow(Some(w.0)) }.as_bool());
    }

    /// The explorer in this folder, and what the icon by the clock says is empty.
    fn explorer_in(dir: &std::path::Path, rows: usize) -> Hidden {
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.to_path_buf()), shown: false, asker: None }).unwrap());
        w.until("the folder is shown", |w| w.view.files.rows() == rows);
        tray::said();
        w
    }

    impl Hidden {
        /// The button at the corner, Alt+F4, and the taskbar.
        fn is_closed(&self) {
            unsafe { SendMessageW(self.0, WM_SYSCOMMAND, Some(WPARAM(SC_CLOSE as usize)), None) };
        }

        /// It goes by itself.
        fn goes(&self) {
            let end = Instant::now() + Duration::from_secs(60);
            while unsafe { IsWindow(Some(self.0)) }.as_bool() {
                assert!(Instant::now() < end, "it is still there: {:?}", tray::said());
                let mut msg = MSG::default();
                unsafe {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    #[test]
    #[ignore = "an icon is by the clock for a blink"]
    fn live_icon() {
        let dir = TestDir::new("window icon");
        let _queue = crate::ui_thread().unwrap();
        let w = explorer_in(&dir.0, 0);
        assert_eq!(tray::live(w.0), [true; 4]);
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    #[test]
    fn what_is_being_packed_is_finished_without_the_window() {
        let dir = TestDir::new("window unseen");
        let _queue = crate::ui_thread().unwrap();
        let trip = dir.0.join("Trip");
        std::fs::create_dir(&trip).unwrap();
        let text = (0..2_000_000u32).flat_map(|i| (i ^ i << 7).to_string().into_bytes()).collect::<Vec<u8>>();
        std::fs::write(trip.join("a.txt"), &text).unwrap();
        let pack = || explorer::Want::Pack { files: vec![trip.clone()], dir: dir.0.clone(), plan: archive::Plan::new("Trip", archive::Kind::Zip) };
        let w = explorer_in(&dir.0, 1);
        let win = || state(w.0).unwrap();
        win().explore(pack());
        w.is_closed();
        assert!(win().unseen.is_some() && !win().closing);
        let said = tray::said();
        assert!(said[0].starts_with("Packing Trip.zip") && said[1].starts_with("Packing Trip.zip: This goes on"), "{said:?}");
        // Pressed, the window is there again, and stays when it is over.
        unsafe { SendMessageW(w.0, WM_SHOW, Some(WPARAM(tray::PRESSED)), None) };
        assert!(win().unseen.is_none() && tray::said().ends_with(&["gone".into()]));
        w.until("it is packed", |w| w.view.job.is_none() && w.view.files.rows() == 2);
        assert!(unsafe { IsWindow(Some(w.0)) }.as_bool());
        // Once more, and nobody looks: it is finished, says so, and goes.
        win().explore(pack());
        w.is_closed();
        w.goes();
        let said = tray::said();
        assert!(said.contains(&"Done: Packing Trip.zip".to_string()) && said.ends_with(&["gone".into()]), "{said:?}");
        let made = dir.0.join("Trip (2).zip");
        let out = archive::unpack(&made, &dir.0, None, None, &Progress::default()).unwrap();
        assert!(std::fs::read(out.join("a.txt")).unwrap() == text);
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 4, "nothing half is left");
    }

    #[test]
    fn a_phone_that_takes_a_film_gets_all_of_it_after_the_window_was_closed() {
        use std::io::{Read, Write};
        let dir = TestDir::new("window share");
        let _queue = crate::ui_thread().unwrap();
        let film = dir.0.join("film.mp4");
        std::fs::write(&film, vec![5; 20 << 20]).unwrap();
        let w = explorer_in(&dir.0, 1);
        let win = || state(w.0).unwrap();
        win().explore(explorer::Want::Share(vec![film.clone()]));
        let url = win().view.shared.as_ref().unwrap().url.clone();
        let (host, key) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut phone = std::net::TcpStream::connect(host).unwrap();
        write!(phone, "GET /{key}0/film.mp4 HTTP/1.1\r\n\r\n").unwrap();
        w.until("it is on its way", |w| w.view.shared.as_ref().unwrap().way.words().is_some());
        // Something else can wait: it isn't cut off for that, and it is said why.
        win().explore(explorer::Want::Share(vec![dir.0.clone()]));
        assert_eq!((win().view.shared.as_ref().unwrap().url == url, win().view.shared.as_ref().unwrap().again), (true, true));
        w.is_closed();
        assert!(win().unseen.is_some());
        let mut all = Vec::new();
        phone.read_to_end(&mut all).unwrap();
        assert!(all.len() > 20 << 20 && all.ends_with(&[5; 1000]));
        w.goes();
        let said = tray::said();
        assert!(said[0].starts_with("Sending ") && said.iter().any(|s| s.starts_with("Done: Sent: ")), "{said:?}");
    }

    /// After a crash: it is offered to go on, or it goes, and nothing stays.
    #[test]
    fn what_was_cut_off_can_go_on_or_be_given_up() {
        let dir = TestDir::new("window cut off");
        let _queue = crate::ui_thread().unwrap();
        let w = explorer_in(&dir.0, 0);
        let win = || state(w.0).unwrap();
        assert!(win().view.cut_off.is_empty());
        let code = away::Code::read("7K2M-9QXD-4TRB-HW3E").unwrap();
        let half = dir.0.join("PixelR.part");
        std::fs::create_dir_all(half.join("Game")).unwrap();
        std::fs::write(half.join("Game/a.bin"), "half").unwrap();
        let list = [&[0u8], &br#"[{"n":"Game","d":true},{"n":"Game/a.bin","s":4}]"#[..]].concat();
        let sent = Note::to_send(&code, &[dir.0.join("Film.mp4")]).unwrap();
        let got = Note::to_get(&code, &dir.0, &half, &["Game".into()], 100).unwrap();
        win().book.add(sent.clone(), None).unwrap();
        win().book.add(got.clone(), Some(&list)).unwrap();
        win().read_cut_off();
        w.until("both are offered", |w| w.view.cut_off.len() == 2);
        // While something comes the line about it isn't there; the other one is.
        win().coming = Some(Coming::default());
        win().read_cut_off();
        w.until("one of them goes on", |w| w.view.cut_off.iter().map(|n| n.sends).eq([true]));
        win().coming = None;
        win().read_cut_off();
        w.until("both again", |w| w.view.cut_off.len() == 2);
        // Looked for as if the code had just been typed.
        win().view.job = Some(Job { title: String::new(), progress: Arc::default(), copies: false, pauses: false, since: Instant::now() });
        win().go_on(got.id);
        assert!(win().coming.is_none() && win().view.file_trouble.take().is_some_and(|t| t.starts_with("One thing after the other")));
        win().view.job = None;
        for id in [got.id, sent.id] {
            let want = win().view.click(Hit::GiveUp(id));
            assert_eq!((&want, win().view.cut_off.iter().any(|n| n.id == id)), (&Want::GiveUp(id), false), "it is gone at once");
            win().carry_out(want);
        }
        w.until("nothing is left of it", |w| !w.book.has_some() && !half.exists());
        assert!(dir.0.exists() && win().view.file_trouble.is_none());
    }

    /// When PixelR has to go, for an update or as Windows ends, it can go on. When
    /// the user stops it, that is meant for good.
    #[test]
    fn only_stop_ends_a_sending_for_good() {
        let dir = TestDir::new("window leaves");
        let _queue = crate::ui_thread().unwrap();
        for (msg, stays) in [(WM_CLOSE, true), (WM_ENDSESSION, true), (WM_ENOUGH, false)] {
            let w = explorer_in(&dir.0, 0);
            let win = || state(w.0).unwrap();
            let (book, code) = (win().book.clone(), away::Code::read("7K2M-9QXD-4TRB-HW3E").unwrap());
            let note = Note::to_send(&code, &[dir.0.join("Film.mp4")]).unwrap();
            book.add(note.clone(), None).unwrap();
            win().view.sending = Some(Sending { step: Step::Waits, ..Sending::begins(code.text(), 1, Arc::default()) });
            win().away = Some(away::Offer::as_if_noted(code, &book, note));
            unsafe { SendMessageW(w.0, msg, Some(WPARAM(1)), None) };
            assert_eq!(book.all().len(), usize::from(stays), "{msg:#x}");
            book.forget(book.all().pop().unwrap_or_default().id);
        }
    }

    #[test]
    fn a_phone_that_never_comes_back_is_told_of_and_leaves_nothing_half() {
        use std::io::Write;
        let dir = TestDir::new("window half");
        let _queue = crate::ui_thread().unwrap();
        let w = explorer_in(&dir.0, 0);
        let win = || state(w.0).unwrap();
        win().explore(explorer::Want::Share(Vec::new()));
        let url = win().view.shared.as_ref().unwrap().url.clone();
        let (host, key) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut phone = std::net::TcpStream::connect(host).unwrap();
        let name = format!("pixelr-test-half-{}.bin", std::process::id());
        write!(phone, "PUT /{key}in/{name}?id=0123456789abcdef&at=0&of=5000 HTTP/1.1\r\nContent-Length: 5000\r\n\r\n").unwrap();
        phone.write_all(&[1; 1000]).unwrap();
        w.until("a part of it is here", |w| w.view.shared.as_ref().unwrap().way.progress.part() > 0.1);
        drop(phone);
        w.is_closed();
        let half = std::env::temp_dir().join(format!("{name}.part"));
        assert!(win().unseen.is_some() && half.exists());
        // It is waited for a while; then it is said, and that stays until somebody looks.
        w.until("nobody came back", |w| w.unseen.as_ref().unwrap().over.is_some());
        let then = Instant::now() + 2 * READS;
        w.until("it stays", |_| Instant::now() > then);
        let said = tray::said();
        assert!(said.iter().any(|s| s.contains(": Only a part of ") && s.contains(&name)), "{said:?}");
        unsafe { SendMessageW(w.0, WM_SHOW, Some(WPARAM(tray::PRESSED)), None) };
        assert!(win().unseen.is_none() && win().view.file_trouble.is_some());
        // Now nothing is on its way, so closing is closing, and the half file goes.
        w.is_closed();
        assert!(!unsafe { IsWindow(Some(w.0)) }.as_bool() && !half.exists());
    }

    #[test]
    fn a_phone_that_comes_back_late_finishes_and_then_all_is_well() {
        use std::io::{Read, Write};
        let dir = TestDir::new("window late");
        let _queue = crate::ui_thread().unwrap();
        let w = explorer_in(&dir.0, 0);
        let win = || state(w.0).unwrap();
        win().explore(explorer::Want::Share(Vec::new()));
        let url = win().view.shared.as_ref().unwrap().url.clone();
        let (host, key) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let name = format!("pixelr-test-late-{}.bin", std::process::id());
        let send = |from: usize, len: usize, body: usize| {
            let mut phone = std::net::TcpStream::connect(host).unwrap();
            write!(phone, "PUT /{key}in/{name}?id=0123456789abcdef&at={from}&of=5000 HTTP/1.1\r\nContent-Length: {len}\r\n\r\n").unwrap();
            phone.write_all(&vec![1; body]).unwrap();
            phone
        };
        drop(send(0, 1000, 1000).read_to_end(&mut Vec::new()));
        w.is_closed();
        // Looked at in the middle of it, nothing is wrong.
        unsafe { SendMessageW(w.0, WM_SHOW, Some(WPARAM(tray::PRESSED)), None) };
        assert_eq!((win().view.file_trouble.clone(), win().unseen.is_none()), (None, true));
        w.is_closed();
        w.until("it is given up", |w| w.unseen.as_ref().unwrap().over.is_some());
        assert!(tray::said().iter().any(|s| s.contains("Only a part of ")));
        let mut said = String::new();
        send(1000, 4000, 4000).read_to_string(&mut said).unwrap();
        assert!(said.starts_with("HTTP/1.1 200") && said.ends_with("5000"), "{said}");
        w.goes();
        let said = tray::said();
        assert!(said.iter().any(|s| s.starts_with("Done: Came: ")), "{said:?}");
        let there = std::env::temp_dir().join(&name);
        assert_eq!(std::fs::read(&there).unwrap(), vec![1; 5000]);
        std::fs::remove_file(there).unwrap();
    }

    #[test]
    fn whoever_is_far_away_gets_all_of_it_after_the_window_was_closed() {
        let dir = TestDir::new("window away");
        let _queue = crate::ui_thread().unwrap();
        std::fs::write(dir.0.join("a.txt"), "a").unwrap();
        let w = explorer_in(&dir.0, 1);
        let win = || state(w.0).unwrap();
        // Without a line to anywhere: only what the window makes of the news.
        let offer = |step: Step| {
            let code = away::Code::read("7K2M-9QXD-4TRB-HW3E").unwrap();
            win().view.sending = Some(Sending { step, ..Sending::begins(code.text(), 2, Arc::default()) });
            win().away = Some(away::Offer::as_if(code));
        };
        offer(Step::Waits);
        w.is_closed();
        assert_eq!(tray::said()[0], "Sending 2 files · Waiting for them");
        // It waits as long as it takes.
        let then = Instant::now() + 2 * READS;
        w.until("nothing happens for a while", |_| Instant::now() > then);
        assert!(win().unseen.is_some() && win().away.is_some());
        // What is wanted from outside ends it at once: an update, or taking PixelR off.
        let other = explorer_in(&dir.0, 1);
        state(other.0).unwrap().show_job(Job { title: "Packing".into(), progress: Arc::default(), copies: true, pauses: false, since: Instant::now() });
        other.is_closed();
        assert!(state(other.0).unwrap().unseen.is_some());
        unsafe { SendMessageW(other.0, WM_CLOSE, None, None) };
        assert!(state(other.0).unwrap().closing && state(other.0).unwrap().unseen.is_none(), "only the copy is waited for");
        state(other.0).unwrap().view.job = None;
        unsafe { SendMessageW(other.0, WM_CLOSE, None, None) };
        assert!(!unsafe { IsWindow(Some(other.0)) }.as_bool());
        tray::said();
        win().away_said(away::News::Here { straight: true });
        win().away_said(away::News::Taken);
        w.goes();
        let said = tray::said();
        assert!(said.contains(&"They have everything.: Sending 2 files".to_string()), "{said:?}");
        // What fails without the window is never called done, and is there until it is seen.
        let w = explorer_in(&dir.0, 1);
        let win = || state(w.0).unwrap();
        let code = away::Code::read("7K2M-9QXD-4TRB-HW3E").unwrap();
        win().view.sending = Some(Sending { step: Step::Waits, ..Sending::begins(code.text(), 2, Arc::default()) });
        win().away = Some(away::Offer::as_if(code));
        w.is_closed();
        win().away_said(away::News::Trouble("a.txt was changed meanwhile".into()));
        win().away_said(away::News::Ended);
        let then = Instant::now() + 3 * READS;
        w.until("it stays", |_| Instant::now() > then);
        let said = tray::said();
        assert!(said.iter().any(|s| s == "Sending 2 files: a.txt was changed meanwhile") && !said.iter().any(|s| s.starts_with("Done")), "{said:?}");
        unsafe { SendMessageW(w.0, WM_SHOW, Some(WPARAM(tray::PRESSED)), None) };
        assert_eq!(win().view.file_trouble.as_deref(), Some("a.txt was changed meanwhile"));
        w.is_closed();
        assert!(!unsafe { IsWindow(Some(w.0)) }.as_bool());
        tray::said();
        // With nothing on its way it closes as ever.
        let w = explorer_in(&dir.0, 1);
        w.is_closed();
        assert!(!unsafe { IsWindow(Some(w.0)) }.as_bool() && tray::said().is_empty());
    }

    #[test]
    fn one_that_nobody_wants_to_wait_any_more_goes_by_itself() {
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Tasks, begin: Begin::Ready, shown: false, asker: None }).unwrap());
        let end = Instant::now() + Duration::from_secs(20);
        while unsafe { IsWindow(Some(w.0)) }.as_bool() {
            assert!(Instant::now() < end, "it is still there");
            let mut msg = MSG::default();
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The driver keeps what it once needed, up to 140 MB, for as long as there is
    /// the device it was for.
    #[test]
    fn one_that_waits_has_a_graphics_device_that_drew_nothing_yet() {
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Tasks, begin: Begin::Usual, shown: false, asker: None }).unwrap());
        let win = || state(w.0).unwrap();
        win().waits = true;
        w.until("the processes are there", |w| !w.view.apps().is_empty());
        let before = win().dev.d2d.clone();
        unsafe { SendMessageW(w.0, WM_SYSCOMMAND, Some(WPARAM(SC_CLOSE as usize)), None) };
        assert!(win().dev.d2d != before);
        w.until("it rests", |w| w.rests);
        assert!(!win().hits.is_empty(), "and the list is drawn with it already");
    }

    #[test]
    fn an_update_can_close_one_that_waits() {
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Tasks, begin: Begin::Ready, shown: false, asker: None }).unwrap());
        let win = state(w.0).unwrap();
        win.waits = true;
        win.rest();
        unsafe { SendMessageW(w.0, WM_CLOSE, None, None) };
        assert!(!unsafe { IsWindow(Some(w.0)) }.as_bool());
    }

    /// One of those that keep the processor busy for `live_stuck`.
    #[test]
    #[ignore = "started by live_stuck"]
    fn live_busy() {
        let end = Instant::now() + Duration::from_secs(std::env::var("BUSY_FOR").ok().and_then(|s| s.parse().ok()).unwrap_or(0));
        while Instant::now() < end {
            std::hint::spin_loop();
        }
    }

    /// What one needs that is used, and one that waits after that, several times
    /// over. Prints only numbers.
    #[test]
    #[ignore = "measures on the real PC"]
    fn live_rest() {
        use windows::Win32::Graphics::Direct2D::ID2D1Device2;
        use windows::Win32::Graphics::Dxgi::{DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIDevice};
        const MB: f64 = 1048576.0;
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Tasks, begin: Begin::Usual, shown: false, asker: None }).unwrap());
        let win = || state(w.0).unwrap();
        (win().waits, win().holds) = (true, true);
        // The device itself isn't kept: it would hold all of its memory.
        let adapter: IDXGIAdapter3 = {
            let dxgi: IDXGIDevice = unsafe { win().dev.d2d.cast::<ID2D1Device2>().unwrap().GetDxgiDevice() }.unwrap();
            unsafe { dxgi.GetAdapter() }.unwrap().cast().unwrap()
        };
        let says = |what: &str| {
            let mut v = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut v) }.unwrap();
            let own = sys::ProcReader::default().read().into_iter().find(|p| p.id.pid == std::process::id()).unwrap();
            println!("{what}: graphics {:.0} MB, its own {:.0} MB, in memory {:.0} MB", v.CurrentUsage as f64 / MB, own.mem as f64 / MB, ready::in_use().unwrap() as f64 / MB);
        };
        let quiet = |ms: u64| {
            let end = Instant::now() + Duration::from_millis(ms);
            w.until("time passes", |_| Instant::now() > end);
        };
        w.until("the processes are there", |w| !w.view.apps().is_empty());
        for turn in 1..=4 {
            for i in 0..40 {
                unsafe { SetWindowPos(w.0, None, 0, 0, 1500 + i * 10, 900 + i * 4, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) }.unwrap();
                quiet(16);
            }
            for page in [Page::Performance, Page::History, Page::Startup, Page::Processes] {
                w.click(Hit::Page(page));
                quiet(700);
            }
            says(&format!("{turn}, used"));
            unsafe { SendMessageW(w.0, WM_SYSCOMMAND, Some(WPARAM(SC_CLOSE as usize)), None) };
            w.until("it rests", |w| w.rests);
            quiet(500);
            says(&format!("{turn}, waits"));
            let t = Instant::now();
            unsafe { SendMessageW(w.0, WM_SHOW, None, None) };
            println!("{turn}, there again after {} ms", t.elapsed().as_millis());
        }
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    /// How long it takes until the processes are on the window while others
    /// take all there is: from nothing, and by one that waits. On a single core,
    /// so the PC stays usable meanwhile.
    #[test]
    #[ignore = "measures on the real PC"]
    fn live_stuck() {
        use windows::Win32::System::Threading::{GetCurrentProcess, NORMAL_PRIORITY_CLASS, SetPriorityClass, SetProcessAffinityMask};
        const OTHERS: usize = 12;
        unsafe { SetProcessAffinityMask(GetCurrentProcess(), 1 << 2) }.unwrap();
        let exe = std::env::current_exe().unwrap();
        // They get the same core from us.
        let busy = || std::process::Command::new(&exe).args(["--ignored", "--exact", "window::tests::live_busy"]).env("BUSY_FOR", "40").stdout(std::process::Stdio::null()).spawn().unwrap();
        let _queue = crate::ui_thread().unwrap();
        let begin = || {
            let t = Instant::now();
            let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Tasks, begin: Begin::Usual, shown: false, asker: None }).unwrap());
            w.until("the processes are there", |w| !w.view.apps().is_empty());
            (w, t.elapsed().as_millis())
        };
        let (w, quiet) = begin();
        unsafe { DestroyWindow(w.0) }.unwrap();
        let mut others: Vec<_> = (0..OTHERS).map(|_| busy()).collect();
        std::thread::sleep(Duration::from_secs(3));
        for (how, first) in [("like any other program", false), ("going first", true)] {
            if first {
                ready::go_first();
            } else {
                unsafe { SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS) }.unwrap();
            }
            let (w, anew) = begin();
            state(w.0).unwrap().waits = true;
            state(w.0).unwrap().rest();
            std::thread::sleep(Duration::from_secs(1));
            let t = Instant::now();
            unsafe { SendMessageW(w.0, WM_SHOW, None, None) };
            let shown = t.elapsed().as_millis();
            let seen = state(w.0).unwrap().view.readings;
            w.until("it has read anew", |w| w.view.readings > seen);
            println!("{OTHERS} busy programs on one core, {how}: from nothing {anew} ms, one that waits {shown} ms, with new figures {} ms", t.elapsed().as_millis());
            unsafe { DestroyWindow(w.0) }.unwrap();
        }
        println!("with nothing else going on: from nothing {quiet} ms");
        for o in &mut others {
            let _ = o.kill();
            let _ = o.wait();
        }
    }

    /// As a screen reader does it: from another program's side, through Windows.
    #[test]
    fn a_screen_reader_is_told_what_is_on_the_window_and_can_press_it() {
        use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
        use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, TreeScope_Children, UIA_InvokePatternId};
        let dir = TestDir::new("reader");
        std::fs::write(dir.0.join("heard.txt"), "x").unwrap();
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.0.clone()), shown: false, asker: None }).unwrap());
        w.until("the file is there", |w| w.view.files.count() == 1);
        let hwnd = w.0.0 as isize;
        // It waits for the window's thread, so it can't be on it.
        let (tell, told) = channel();
        let reader = std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).unwrap();
            // Windows says no (E_FAIL) while the window has something else to do:
            // a screen reader asks again then, and so does this.
            let all = || -> Result<Vec<_>> {
                let found = uia.ElementFromHandle(HWND(hwnd as *mut _))?.FindAll(TreeScope_Children, &uia.CreateTrueCondition()?)?;
                (0..found.Length()?).map(|i| found.GetElement(i)).collect()
            };
            let name = |e: &windows::Win32::UI::Accessibility::IUIAutomationElement| String::from_utf16_lossy(&e.CurrentName().unwrap_or_default());
            let end = Instant::now() + Duration::from_secs(30);
            // The window may be drawn anew between two questions: what counts is
            // one answer that has both.
            let (names, sizes) = loop {
                let there = all().unwrap_or_default();
                let names: Vec<String> = there.iter().map(name).collect();
                let sizes = names.iter().position(|n| n == "Folder sizes");
                if let Some(at) = sizes.filter(|_| names.iter().any(|n| n.starts_with("heard.txt"))) {
                    break (names, there[at].clone());
                }
                assert!(Instant::now() < end, "the file, or a button with only a picture, has no name: {} things", there.len());
                std::thread::sleep(Duration::from_millis(50));
            };
            sizes.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).unwrap().Invoke().unwrap();
            tell.send(names).unwrap();
        });
        let names = std::cell::OnceCell::new();
        w.until("the reader is done", |_| told.try_recv().is_ok_and(|n| names.set(n).is_ok()) || reader.is_finished());
        reader.join().unwrap();
        let names = names.into_inner().unwrap();
        for one in ["Home", "Back", "Search: Search", "Settings"] {
            assert!(names.iter().any(|n| n == one), "{one}: {names:?}");
        }
        assert!(names.iter().any(|n| n.starts_with("heard.txt") && n.contains("TXT file")), "{names:?}");
        w.until("it was pressed", |w| w.view.files.sized);
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    /// How fast the windows are, out of sight; prints only numbers. FOLDER is one
    /// with many files: cargo test --release live_windows -- --ignored --nocapture
    /// The mouse goes down at one place, and comes up at another.
    fn draw(w: &Hidden, from: (f32, f32), to: (f32, f32)) {
        let k = state(w.0).unwrap().scale;
        let at = |(x, y): (f32, f32)| Some(LPARAM((((y * k) as i32 as u16 as isize) << 16) | (x * k) as i32 as u16 as isize));
        unsafe {
            SendMessageW(w.0, WM_LBUTTONDOWN, Some(WPARAM(MK_LBUTTON)), at(from));
            SendMessageW(w.0, WM_MOUSEMOVE, Some(WPARAM(MK_LBUTTON)), at((from.0 + 2.0, from.1 + 9.0)));
            SendMessageW(w.0, WM_MOUSEMOVE, Some(WPARAM(MK_LBUTTON)), at(to));
        }
    }

    /// A program of our own stands in for the one that asks: it waits at the other
    /// end of a pipe, as the library in it would. `owner`: its window.
    fn asked_by(dir: &std::path::Path, name: &str, mode: &str, owner: HWND) -> (Hidden, std::thread::JoinHandle<serde_json::Value>) {
        use std::io::{Read, Write};
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
        use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS};
        let pipe = format!("{}test-{}-{name}", crate::files::pick::PIPE, std::process::id());
        let h = unsafe { CreateNamedPipeW(&HSTRING::from(pipe.as_str()), PIPE_ACCESS_DUPLEX, PIPE_REJECT_REMOTE_CLIENTS, 1, 4096, 4096, 0, None) };
        assert!(!h.is_invalid());
        let folder = dir.display().to_string();
        let body = serde_json::json!({"mode": mode, "folder": folder, "folder_from_app": true, "filters": [{"name": "Text", "spec": "*.txt"}], "filter_index": 1, "default_ext": "txt", "overwrite_prompt": true, "file_name": "new", "app": "test.exe", "owner": owner.0 as isize}).to_string();
        let h = h.0 as usize;
        let program = std::thread::spawn(move || {
            // SAFETY: the pipe is this thread's from now on.
            let mut end = unsafe { <std::fs::File as std::os::windows::io::FromRawHandle>::from_raw_handle(h as *mut _) };
            let _ = unsafe { ConnectNamedPipe(HANDLE(h as *mut c_void), None) };
            end.write_all(&(body.len() as u32).to_le_bytes()).unwrap();
            end.write_all(body.as_bytes()).unwrap();
            let mut len = [0; 4];
            end.read_exact(&mut len).unwrap();
            let mut said = vec![0; u32::from_le_bytes(len) as usize];
            end.read_exact(&mut said).unwrap();
            serde_json::from_slice::<serde_json::Value>(&said).unwrap()
        });
        let (ask, asker) = asker::hear(&pipe).unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Pick(Box::new(ask)), shown: false, asker: Some(asker) }).unwrap());
        w.until("its folder is shown, and only what is asked for", |w| w.view.files.rows() == if mode == "Folder" { 0 } else { 2 } && !w.view.files.tab().reading);
        (w, program)
    }

    /// Until the window has closed itself.
    fn gone(w: &Hidden) {
        let mut msg = MSG::default();
        while unsafe { IsWindow(Some(w.0)) }.as_bool() {
            unsafe {
                let _ = GetMessageW(&mut msg, None, 0, 0);
                DispatchMessageW(&msg);
            }
        }
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateDesktopW(name: PCWSTR, device: *const c_void, mode: *const c_void, flags: u32, access: u32, security: *const c_void) -> *mut c_void;
        fn SetThreadDesktop(desktop: *mut c_void) -> i32;
        fn CloseDesktop(desktop: *mut c_void) -> i32;
    }

    /// Runs `test` where windows can be shown and become active, and nobody sees them.
    fn on_an_unseen_desktop(test: impl FnOnce() + Send + 'static) {
        const ALL_OF_IT: u32 = 0x1000_0000;
        let done = std::thread::spawn(move || {
            // One for each test: windows find each other on it.
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let name = HSTRING::from(format!("PixelR test {} {}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
            // SAFETY: a desktop of our own, for a thread that has no window yet.
            let desktop = unsafe { CreateDesktopW(PCWSTR(name.as_ptr()), std::ptr::null(), std::ptr::null(), 0, ALL_OF_IT, std::ptr::null()) };
            assert!(!desktop.is_null() && unsafe { SetThreadDesktop(desktop) } != 0);
            test();
            unsafe { CloseDesktop(desktop) };
        });
        if let Err(why) = done.join() {
            std::panic::resume_unwind(why);
        }
    }

    /// The program's window is switched off while it waits, in browsers until long
    /// after the answer. When ours just went, Windows took any other window then.
    #[test]
    fn the_program_that_asked_is_in_front_again_when_the_window_goes() {
        use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
        on_an_unseen_desktop(|| {
            let dir = TestDir::new("window pick front");
            ["a.txt", "b.png", "c.txt"].iter().for_each(|n| std::fs::write(dir.0.join(n), "x").unwrap());
            let _queue = crate::ui_thread().unwrap();
            let plain = || unsafe { CreateWindowExW(Default::default(), w!("STATIC"), w!(""), WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, None, None, None, None) }.unwrap();
            let (other, program) = (plain(), plain());
            let active = || unsafe { GetActiveWindow() };
            for (n, how) in ["open", "close", "windows", "elsewhere"].into_iter().enumerate() {
                for h in [other, program] {
                    unsafe {
                        let _ = ShowWindow(h, SW_SHOWNORMAL);
                        let _ = SetActiveWindow(h);
                    }
                }
                assert_eq!(active(), program);
                let _ = unsafe { EnableWindow(program, false) };
                let (w, answer) = asked_by(&dir.0, &format!("front {n}"), "Open", program);
                unsafe {
                    let _ = ShowWindow(w.0, SW_SHOWNORMAL);
                    let _ = SetActiveWindow(w.0);
                }
                assert_eq!(active(), w.0);
                match how {
                    "open" => {
                        w.click(Hit::File(FileHit::Row(1)));
                        w.click(Hit::Pick(PickHit::Ok));
                    }
                    "windows" => {
                        // Else it would be written down for this program.
                        state(w.0).unwrap().view.files.pick.as_mut().unwrap().ask.app.clear();
                        w.click(Hit::Pick(PickHit::Windows));
                    }
                    _ => {
                        if how == "elsewhere" {
                            let _ = unsafe { SetActiveWindow(other) };
                        }
                        unsafe { PostMessageW(Some(w.0), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
                    }
                }
                gone(&w);
                answer.join().unwrap();
                assert_eq!(active(), if how == "elsewhere" { other } else { program }, "{how}");
                let _ = unsafe { EnableWindow(program, true) };
            }
            for h in [other, program] {
                unsafe { DestroyWindow(h) }.unwrap();
            }
        });
    }

    #[test]
    fn a_switch_is_the_same_in_both_windows() {
        on_an_unseen_desktop(|| {
            let _queue = crate::ui_thread().unwrap();
            let window = |role| Hidden(open(RenderDevice::new().unwrap(), Start { role, begin: Begin::Usual, shown: false, asker: None }).unwrap());
            let (files, tasks) = (window(Role::Files), window(Role::Tasks));
            let view = |w: &Hidden| &mut state(w.0).unwrap().view;
            tasks.click(Hit::Page(Page::Settings));
            let was = update::is_wanted();
            for on in [!was, was] {
                state(files.0).unwrap().carry_out(Want::Updates(on));
                assert_eq!(view(&files).updates, on);
                tasks.until("the other window has heard it", |w| w.view.updates == on);
            }
            // All of them are read, not only the one that was changed.
            let real = (autostart::is_on(), ready::is_wanted(), defaults::now());
            let wrong = |w: &Hidden| {
                let v = view(w);
                (v.background, v.waits) = (!real.0, !real.1);
                v.defaults.folders = !real.2.folders;
                v.defaults.pickers = !real.2.pickers;
            };
            let is_right = |v: &View| (v.background, v.waits, v.defaults) == real;
            wrong(&tasks);
            unsafe { SendMessageW(tasks.0, WM_SWITCHED, None, None) };
            assert!(is_right(view(&tasks)));
            // Windows or another program may have changed it: who comes back sees how it is.
            wrong(&tasks);
            unsafe { SendMessageW(tasks.0, WM_ACTIVATE, Some(WPARAM(1)), None) };
            assert!(is_right(view(&tasks)));
            for w in [files.0, tasks.0] {
                unsafe { DestroyWindow(w) }.unwrap();
            }
        });
    }

    #[test]
    fn another_program_asks_for_a_file_and_gets_it() {
        let dir = TestDir::new("window pick");
        ["a.txt", "b.png", "c.txt"].iter().for_each(|n| std::fs::write(dir.0.join(n), "x").unwrap());
        let _queue = crate::ui_thread().unwrap();
        let ask = |name: &str, mode: &str| asked_by(&dir.0, name, mode, HWND::default());
        let (w, program) = ask("open", "Open");
        w.click(Hit::File(FileHit::Row(1)));
        assert_eq!(state(w.0).unwrap().view.files.pick.as_ref().unwrap().name.text, "c.txt");
        w.click(Hit::Pick(PickHit::Ok));
        gone(&w);
        assert_eq!(program.join().unwrap(), serde_json::json!({"ok": true, "paths": [dir.0.join("c.txt").display().to_string()], "filter_index": 1, "windows": false}));
        // A new name to save under.
        let (w, program) = ask("save", "Save");
        w.click(Hit::Pick(PickHit::Ok));
        gone(&w);
        assert_eq!(program.join().unwrap()["paths"], serde_json::json!([dir.0.join("new.txt").display().to_string()]));
        assert!(!dir.0.join("new.txt").exists(), "the program makes it, not we");
        // Closed: nothing was chosen, and the program hears so.
        let (w, program) = ask("close", "Folder");
        unsafe { PostMessageW(Some(w.0), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        gone(&w);
        assert_eq!(program.join().unwrap()["ok"], serde_json::json!(false));
        // Windows' own window is wanted: that is an answer too.
        let (w, program) = ask("windows", "Open");
        state(w.0).unwrap().view.files.pick.as_mut().unwrap().ask.app.clear();
        w.click(Hit::Pick(PickHit::Windows));
        gone(&w);
        assert_eq!(program.join().unwrap()["windows"], serde_json::json!(true));
    }

    #[test]
    fn pictures_are_turned_and_back_become_a_pdf_and_fill_the_screen() {
        use crate::files::convert::{Format, tests::{made, seen}};
        use crate::files::view::Asked;
        let dir = TestDir::new("window pictures");
        let _queue = crate::ui_thread().unwrap();
        let (a, b) = (dir.0.join("a.png"), dir.0.join("ছবি.png"));
        for f in [&a, &b] {
            made(f, Format::Png, (40, 20), |x, _| [x as u8 * 6, 90, 200, 255]);
        }
        std::fs::create_dir(dir.0.join("in")).unwrap();
        let w = explorer_in(&dir.0, 3);
        let row = |name: &str| (0..3).find(|r| state(w.0).unwrap().view.files.entry(*r).is_some_and(|e| e.0 == name)).unwrap();
        let done = |cmd: Cmd| {
            let win = state(w.0).unwrap();
            let want = win.view.file_cmd(cmd);
            win.carry_out(want);
        };
        let both = || {
            let win = state(w.0).unwrap();
            win.view.files.pick(row("a.png"), false, false);
            win.view.files.pick(row("ছবি.png"), true, false);
        };
        let before = (seen(&a), seen(&b));
        both();
        done(Cmd::Turn(true));
        w.until("both are turned", |w| w.changing == 0 && w.view.job.is_none());
        assert_eq!((seen(&a).0, seen(&b).0, state(w.0).unwrap().view.file_trouble.clone()), ((20, 40), (20, 40), None));
        done(Cmd::Undo);
        w.until("they are turned back", |w| w.changing == 0 && w.view.job.is_none());
        assert!((seen(&a), seen(&b)) == before);
        both();
        done(Cmd::OnePdf);
        w.until("the PDF is there, and chosen", |w| picked(w) == ["a.pdf"]);
        assert!(std::fs::read(dir.0.join("a.pdf")).unwrap().starts_with(b"%PDF"));

        state(w.0).unwrap().view.files.pick(1, false, false);
        done(Cmd::Checksum);
        w.until("its sum is known", |w| matches!(w.view.files.ask.as_ref().map(|a| &a.what), Some(Asked::Sum { sum: Some(Ok(s)), .. }) if s.len() == 64));
        assert!(state(w.0).unwrap().view.job.is_none());
        w.click(Hit::File(FileHit::CancelAsk));
        // Nobody waits any more: that stops, and nothing else that goes on.
        done(Cmd::Checksum);
        let (win, other) = (state(w.0).unwrap(), Arc::new(Progress::default()));
        let its_own = win.summing.clone().unwrap();
        win.view.files.set_sum(&dir.0.join("nothing.txt"), Ok(String::new()));
        win.view.job = Some(Job { title: "Something else".into(), progress: other.clone(), copies: false, pauses: false, since: Instant::now() });
        let want = win.view.click(Hit::File(FileHit::CancelAsk));
        win.carry_out(want);
        assert!(its_own.stop.load(Ordering::Relaxed) && !other.stop.load(Ordering::Relaxed));
        win.hide_job();

        done(Cmd::Slides);
        let key = |w: &Win| w.view.slides.as_ref().map(|s| format!("{SLIDE}{}", s.now().display()));
        w.until("the picture fills the window", |w| key(w).is_some_and(|k| w.icons.get_ready(&k).is_some()));
        unsafe { SendMessageW(w.0, WM_KEYDOWN, Some(WPARAM(VK_ESCAPE.0 as usize)), None) };
        let win = state(w.0).unwrap();
        assert!(win.view.slides.is_none() && win.slide_keys.is_empty());

        // The middle button, on the folder and on its tab.
        let middle = |hit: Hit| {
            let ((x, y), k) = (w.at(&hit), state(w.0).unwrap().scale);
            let at = LPARAM(((y * k) as isize) << 16 | (x * k) as isize);
            unsafe {
                SendMessageW(w.0, WM_MBUTTONDOWN, None, Some(at));
                SendMessageW(w.0, WM_MBUTTONUP, None, Some(at));
            }
            state(w.0).unwrap().view.files.tabs.len()
        };
        assert_eq!(middle(Hit::File(FileHit::Row(row("in")))), 2);
        assert_eq!(middle(Hit::File(FileHit::Tab(1))), 1);
    }

    #[test]
    fn a_folder_opens_while_files_are_held_over_it() {
        let dir = TestDir::new("window spring");
        std::fs::create_dir_all(dir.0.join("in/deeper")).unwrap();
        std::fs::write(dir.0.join("z.txt"), "z").unwrap();
        let _queue = crate::ui_thread().unwrap();
        let w = explorer_in(&dir.0, 2);
        let over = |hit: Hit, file: &str| {
            drag::pretend(vec![dir.0.join(file)]);
            let ((x, y), k) = (w.at(&hit), state(w.0).unwrap().scale);
            let mut at = POINT { x: (x * k) as i32, y: (y * k) as i32 };
            let _ = unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(w.0, &mut at) };
            unsafe { SendMessageW(w.0, drag::WM_DRAG_OVER, Some(WPARAM(0)), Some(LPARAM((at.y as u32 as isize) << 32 | at.x as u32 as isize))) };
        };
        let first = Hit::File(FileHit::Row(0));
        let long_ago = || state(w.0).unwrap().hovers.as_mut().map(|h| h.1 = Instant::now().checked_sub(Duration::from_secs(2)).unwrap());
        // Held over itself it stays closed.
        over(first.clone(), "in");
        assert!(long_ago().is_none());
        over(first.clone(), "z.txt");
        assert_eq!(state(w.0).unwrap().view.files.tab().place, Place::Folder(dir.0.clone()), "not at once");
        assert!(long_ago().is_some());
        over(first, "z.txt");
        w.until("it is open", |w| w.view.files.tab().place == Place::Folder(dir.0.join("in")) && w.view.files.rows() == 1);
        assert!(dir.0.join("z.txt").exists());
    }

    #[test]
    fn duplicates_stay_there_when_one_goes_to_another_tab_and_back() {
        let dir = TestDir::new("window same");
        let _queue = crate::ui_thread().unwrap();
        ["a", "b"].iter().for_each(|n| std::fs::write(dir.0.join(n), vec![1; 200_000]).unwrap());
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.0.clone()), shown: false, asker: None }).unwrap());
        w.until("the folder is shown", |w| w.view.files.rows() == 2);
        // It is still at it, and has found these two by now.
        let win = state(w.0).unwrap();
        let place = Place::Same(dir.0.clone());
        let want = win.view.files.go(place.clone());
        let id = win.view.files.tab().id;
        let found = same::find(&dir.0, &Progress::default(), |_| ());
        win.view.job = Some(Job { title: "Comparing".into(), progress: Arc::default(), copies: false, pauses: false, since: Instant::now() });
        win.under_way = Some((id, place.clone(), Some(found)));
        for _ in 0..2 {
            win.explore(want.clone());
            let f = &state(w.0).unwrap().view.files;
            assert_eq!((f.count(), f.tab().finding, f.tab().trouble.clone()), (2, true, None));
        }
        // Another folder has to wait for its turn.
        win.explore(crate::files::view::Want::Read(id, Place::Same(dir.0.join("other"))));
        assert_eq!(state(w.0).unwrap().view.files.count(), 2);
        state(w.0).unwrap().view.job = None;
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    #[test]
    fn home_says_how_full_the_drives_are_now() {
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Usual, shown: false, asker: None }).unwrap());
        let win = || state(w.0).unwrap();
        let free = |v: &View| v.shortcuts.iter().filter_map(|s| s.drive.as_ref()).map(|d| d.free).max();
        w.until("Home has its drives", |w| w.view.files.is_home() && free(&w.view) > Some(0));
        // As it was before something was deleted.
        let old = || win().view.shortcuts.iter_mut().filter_map(|s| s.drive.as_mut()).for_each(|d| d.free = 0);
        old();
        w.click(Hit::File(FileHit::Cmd(crate::files::view::Cmd::Refresh)));
        w.until("Refresh has read them", |w| free(&w.view) > Some(0));
        old();
        unsafe { SendMessageW(w.0, WM_ACTIVATE, Some(WPARAM(1)), None) };
        w.until("who comes back sees it as well", |w| free(&w.view) > Some(0));
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    #[test]
    fn a_folder_in_a_map_opens_while_the_rest_is_still_measured() {
        let dir = TestDir::new("window map");
        let _queue = crate::ui_thread().unwrap();
        std::fs::create_dir(dir.0.join("in")).unwrap();
        std::fs::write(dir.0.join("in").join("a.pak"), vec![1; 400_000]).unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.0.clone()), shown: false, asker: None }).unwrap());
        w.until("the folder is shown", |w| w.view.files.rows() == 1);
        let win = || state(w.0).unwrap();
        // It is still at it, and has told this much by now.
        let place = Place::Map(dir.0.clone());
        win().view.files.go(place.clone());
        let (id, progress) = (win().view.files.tab().id, Arc::new(Progress::default()));
        win().view.job = Some(Job { title: "Measuring".into(), progress: progress.clone(), copies: false, pauses: false, since: Instant::now() });
        win().under_way = Some((id, place.clone(), None));
        win().post.send(News::SoFar(id, place.clone(), map::read(&dir.0, &Progress::default(), |_| ())));
        w.until("what is known shows", |w| w.view.files.count() == 2);
        // Another tab waits for its turn.
        win().look_through(id + 1000, Place::Map(dir.0.join("in")));
        assert!(!progress.stop.load(Ordering::Relaxed));
        let want = win().view.files.go(Place::Map(dir.0.join("in")));
        win().explore(want);
        assert!(progress.stop.load(Ordering::Relaxed), "nobody waits for the other one any more");
        w.until("the folder's own map is there", |w| w.view.job.is_none() && w.view.files.count() == 1 && !w.view.files.tab().reading);
        assert_eq!(win().view.files.tab().trouble, None);
        // The first one ends late: that is no news, and nothing to be kept.
        win().post.send(News::Looked(id, place.clone(), Some(Listing::scattered(true).only_a_part(true)), Some(progress)));
        win().hear();
        assert!(!win().looked.iter().any(|l| l.0 == place));
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    #[test]
    fn a_map_that_was_stopped_isnt_measured_again_after_each_thing_that_is_done() {
        let dir = TestDir::new("window map part");
        let _queue = crate::ui_thread().unwrap();
        ["a.pak", "b.pak"].iter().for_each(|n| std::fs::write(dir.0.join(n), vec![1; 400_000]).unwrap());
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.0.clone()), shown: false, asker: None }).unwrap());
        w.until("the folder is shown", |w| w.view.files.rows() == 2);
        let win = || state(w.0).unwrap();
        let place = Place::Map(dir.0.clone());
        win().view.files.go(place.clone());
        let (id, progress) = (win().view.files.tab().id, Arc::new(Progress::default()));
        win().view.job = Some(Job { title: "Measuring".into(), progress: progress.clone(), copies: false, pauses: false, since: Instant::now() });
        win().under_way = Some((id, place.clone(), None));
        let part = map::read(&dir.0, &Progress::default(), |_| ()).only_a_part(true);
        win().post.send(News::Looked(id, place.clone(), Some(part), Some(progress)));
        w.until("what was found shows", |w| w.view.job.is_none() && w.view.files.count() == 2);
        std::fs::remove_file(dir.0.join("a.pak")).unwrap();
        for _ in 0..2 {
            let want = win().view.files.refresh();
            win().explore(want);
            assert!(win().view.job.is_none(), "it isn't measured");
            w.until("what is gone is left out", |w| w.view.files.count() == 1 && !w.view.files.tab().reading);
            assert!(win().view.files.tab().list.part, "and it still says that it was stopped");
        }
        // Asked for by hand, it is.
        let want = win().view.files.run(crate::files::view::Cmd::Refresh);
        win().explore(want);
        w.until("it is all of it", |w| !w.view.files.tab().reading && !w.view.files.tab().list.part);
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    #[test]
    fn a_box_is_drawn_around_files_and_scrolls_at_the_edge() {
        let dir = TestDir::new("window box");
        let _queue = crate::ui_thread().unwrap();
        (0..200).for_each(|i| std::fs::write(dir.0.join(format!("{i:03}.txt")), "").unwrap());
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.0.clone()), shown: false, asker: None }).unwrap());
        w.until("the folder is shown", |w| w.view.files.rows() == 200 && w.hits.iter().any(|h| matches!(h.1, Hit::File(FileHit::Beside(5)))));
        let beside = |n: usize| w.at(&Hit::File(FileHit::Beside(n)));
        let up = || unsafe { SendMessageW(w.0, WM_LBUTTONUP, Some(WPARAM(0)), Some(LPARAM(0))) };
        let picked = || state(w.0).unwrap().view.files.tab().picked.len();
        draw(&w, beside(2), beside(5));
        assert!(state(w.0).unwrap().view.files.has_band());
        assert_eq!(picked(), 4);
        up();
        assert!(!state(w.0).unwrap().view.files.has_band());
        assert_eq!(picked(), 4, "letting go changes nothing");
        // Held below the window it goes on by itself.
        draw(&w, beside(1), (beside(1).0, 5000.0));
        w.until("it has come to the end", |w| w.view.files.tab().picked.len() == 199);
        up();
        let there = state(w.0).unwrap().view.files.tab().scroll;
        assert!(there > 1000.0);
        // On a name it is a file that is dragged, not a box that is drawn.
        w.click(Hit::File(FileHit::Beside(198)));
        assert_eq!(picked(), 1);
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    #[test]
    fn a_film_plays_in_the_preview_and_lets_go_of_its_file() {
        let dir = TestDir::new("window film");
        let film = dir.0.join("ছবি.mp4");
        std::fs::write(&film, include_bytes!("../res/tests/film.mp4")).unwrap();
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Folder(dir.0.clone()), shown: false, asker: None }).unwrap());
        w.until("the folder is read", |w| w.view.files.rows() == 1);
        w.click(Hit::File(FileHit::Cmd(Cmd::Preview)));
        w.click(Hit::File(FileHit::Row(0)));
        w.until("the preview knows it", |w| w.view.peek.as_ref().is_some_and(|p| p.plays));
        w.click(Hit::Peek(PeekHit::Play));
        w.until("it plays or can't", |w| w.view.playing.is_some_and(|p| p.at > 0.1) || w.view.file_trouble.is_some());
        let v = state(w.0).unwrap();
        // Some kinds of Windows come without a player.
        if v.view.file_trouble.is_none() {
            assert!((1.5..2.5).contains(&v.view.playing.unwrap().all));
            assert_eq!(v.content.Children().unwrap().Count().unwrap(), 1, "the film is a picture of its own");
            w.click(Hit::Peek(PeekHit::Play));
            w.until("it stands still", |w| w.view.playing.is_some_and(|p| !p.on));
            state(w.0).unwrap().change(Op::Rename(vec![(film.clone(), "b.mp4".into())]));
            w.until("it has its new name", |w| w.changing == 0 && w.player.is_none());
            assert!(dir.0.join("b.mp4").exists(), "{:?}", state(w.0).unwrap().view.file_trouble);
            assert_eq!(state(w.0).unwrap().content.Children().unwrap().Count().unwrap(), 0);
        }
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    #[test]
    fn who_holds_a_file_is_answered_also_when_it_is_nobody() {
        let dir = TestDir::new("window holds");
        let _queue = crate::ui_thread().unwrap();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Tasks, begin: Begin::WhoHolds(dir.0.clone()), shown: false, asker: None }).unwrap());
        w.until("it is said that nobody does", |w| w.view.page == Page::InUse && !w.view.pages.holders.reading && !w.view.apps().is_empty());
        let said = state(w.0).unwrap().view.pages.title(Page::InUse).1;
        let who: Vec<String> = state(w.0).unwrap().view.pages.holders.shown("").iter().map(|r| r.cells.iter().map(|c| c.text.clone()).collect::<Vec<_>>().join(" | ")).collect();
        assert!(said.ends_with("nobody holds it"), "{said}: {who:?} we are {}", std::process::id());
        // The thermals fill themselves with what the drives say.
        w.click(Hit::Page(Page::Performance));
        w.click(Hit::Part(crate::taskmgr::parts::HEAT));
        w.until("the drives were asked", |w| !w.asks_drives.load(Ordering::Relaxed) && w.view.readings > 1);
        let v = &state(w.0).unwrap().view;
        println!("{} drives say how warm they are; {} places in the PC; the processor's power is {}", v.heat.drives.len(), v.reading.as_ref().unwrap().totals.zones.len(), if v.reading.as_ref().unwrap().totals.power.is_some() { "known" } else { "not known" });
        unsafe { DestroyWindow(w.0) }.unwrap();
    }

    #[test]
    #[ignore]
    fn live_windows() {
        let _queue = crate::ui_thread().unwrap();
        let ms = |t: Instant| t.elapsed().as_secs_f32() * 1000.0;
        let t = Instant::now();
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Files, begin: Begin::Usual, shown: false, asker: None }).unwrap());
        println!("the explorer's window is ready and drawn: {:.0} ms", ms(t));
        w.until("Home has its tiles", |w| w.view.files.is_home() && !w.view.shortcuts.is_empty());
        println!("Home with its folders and drives: {:.0} ms", ms(t));
        for place in w.places() {
            let t = Instant::now();
            state(w.0).unwrap().click(Hit::Shortcut(place));
            w.until("it is read", |w| !w.view.files.tab().reading);
            println!("a folder of the user's, {} things: {:.0} ms", state(w.0).unwrap().view.files.rows(), ms(t));
        }
        if let Some(many) = std::env::var_os("FOLDER") {
            let t = Instant::now();
            state(w.0).unwrap().click(Hit::Shortcut(many.into()));
            w.until("it is read", |w| !w.view.files.tab().reading);
            println!("a folder with {} files: {:.0} ms", state(w.0).unwrap().view.files.rows(), ms(t));
        }
        let t = Instant::now();
        let tasks = Hidden(open(RenderDevice::new().unwrap(), Start { role: Role::Tasks, begin: Begin::Usual, shown: false, asker: None }).unwrap());
        println!("the task manager's window is ready: {:.0} ms", ms(t));
        tasks.until("all processes are there", |w| !w.view.apps().is_empty());
        println!("with all processes: {:.0} ms", ms(t));
        for page in [Page::Performance, Page::History, Page::Connections, Page::InUse, Page::Services] {
            let t = Instant::now();
            tasks.click(Hit::Page(page));
            tasks.until("it is read", |w| w.view.pages.table(page).is_none_or(|t| !t.reading));
            println!("{page:?}: {:.0} ms", ms(t));
        }
        for hwnd in [w.0, tasks.0] {
            unsafe { DestroyWindow(hwnd) }.unwrap();
        }
    }

    /// What one window takes while nobody touches it; prints only numbers. Each in a process of its own:
    /// COSTS=files|pages|moving|search|tasks cargo test --release live_costs -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_costs() {
        let what = std::env::var("COSTS").unwrap_or_else(|_| "files".into());
        let _queue = crate::ui_thread().unwrap();
        let role = if what == "tasks" { Role::Tasks } else { Role::Files };
        let w = Hidden(open(RenderDevice::new().unwrap(), Start { role, begin: Begin::Usual, shown: false, asker: None }).unwrap());
        w.until("it is there", |w| if role == Role::Tasks { !w.view.apps().is_empty() } else { !w.view.shortcuts.is_empty() });
        if what == "search" {
            let want = state(w.0).unwrap().view.insert("report");
            state(w.0).unwrap().carry_out(want);
            w.until("something is found", |w| w.view.files.rows() > 0);
        }
        let quiet = |seconds: u64| {
            let end = Instant::now() + Duration::from_secs(seconds);
            while Instant::now() < end {
                let mut msg = MSG::default();
                unsafe {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        if what == "moving" || what == "pages" {
            // Whole pages and menus come in again and again: does the driver keep what that needs?
            state(w.0).unwrap().view.smooth = what == "moving";
            let rests = |w: &Win| w.beat.is_none() && !w.text.motion.is_busy();
            // TIMES=200: what stays must not grow with it.
            for i in 0..std::env::var("TIMES").ok().and_then(|s| s.parse().ok()).unwrap_or(40) {
                let win = state(w.0).unwrap();
                let want = win.view.click(Hit::Page(if i % 2 == 0 { Page::Settings } else { Page::Files }));
                win.carry_out(want);
                win.redraw();
                w.until("it is in its place", rests);
            }
        }
        let own = || sys::ProcReader::default().read().into_iter().find(|p| p.id.pid == std::process::id()).unwrap();
        // AFTER=18: what begins by itself a while after the start isn't taken for something else.
        quiet(std::env::var("AFTER").ok().and_then(|s| s.parse().ok()).unwrap_or(8));
        let drawn = || state(w.0).unwrap().text.motion.frames();
        let (before, t, pictures) = (own(), Instant::now(), drawn());
        quiet(25);
        let pictures = drawn() - pictures;
        let (after, seconds) = (own(), t.elapsed().as_secs_f64());
        let busy = (after.counted.cpu_100ns - before.counted.cpu_100ns) as f64 / 1e7 / seconds / std::thread::available_parallelism().map_or(1, |n| n.get()) as f64 * 100.0;
        println!("{what}: {:.1} MB of memory, {busy:.2} % of the processor, {} threads, {pictures} pictures drawn", after.mem as f64 / f64::from(1 << 20), after.threads);
        unsafe { DestroyWindow(w.0) }.unwrap();
    }
}
