// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The pages that are tables: connections, who holds a file, what a process
//! holds, startup apps and services. What was read becomes rows here, with
//! what can be done about each.

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::path::PathBuf;

use super::calc::{AppRow, ProcId};
use super::details::Details;
use super::disks::Disk;
use super::holding::{Held, Holders, Looked, What};
use super::threads::{Module, Thread};
use super::services::{Start, self, Service};
use super::sockets::{self, Socket};
use super::startup::{self, Entry, Place};
use super::table::{Cell, Col, Row, Table};
use super::tasks::Task;
use super::view::Page;
use super::words;
use crate::signed::Signed;

/// Who has signed which program, by its path.
pub type Signers = HashMap<String, Signed>;

/// The same in a column: only the name, or that there is none.
fn publisher(who: &Signed) -> String {
    match who {
        Signed::By(name) => crate::lang::named(name),
        other => other.words(),
    }
}

/// What a button on such a page does.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// To the process on the first page.
    Goto(u32),
    /// To the first of these that still runs.
    GotoAny(Vec<u32>),
    End(ProcId),
    /// All of these: a row may stand for several.
    EndAll(Vec<ProcId>),
    Startup { place: Place, name: String, on: bool },
    Service { name: String, run: bool },
    /// Cuts a connection off.
    Cut { local: SocketAddr, remote: SocketAddr },
    RunTask(String),
    TaskOn { path: String, on: bool },
    /// Stops a service and starts it again.
    ServiceAgain(String),
    ServiceStart { name: String, start: Start },
    Show(String),
    /// Opens it in the explorer.
    Folder(PathBuf),
    Copy(String),
    Elevate,
}

/// What is listed about the open process.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Inside {
    #[default]
    Open,
    Threads,
    Modules,
}

const fn col(title: &'static str, w: f32, right: bool) -> Col {
    Col { title, w, right }
}

const SOCKETS: &[Col] = &[col("App", 0.0, false), col("Port", 70.0, true), col("Kind", 60.0, false), col("With", 230.0, false), col("State", 110.0, false)];
const HOLDERS: &[Col] = &[col("App", 0.0, false), col("PID", 80.0, true), col("Files", 80.0, true)];
const ALL_HELD: &[Col] = &[col("App", 210.0, false), col("What it holds", 0.0, false), col("Kind", 84.0, false)];
const HELD: &[Col] = &[col("What it has open", 0.0, false), col("Kind", 110.0, false)];
const STARTUP: &[Col] = &[col("Name", 0.0, false), col("Publisher", 220.0, false), col("State", 80.0, false), col("For", 110.0, false)];
const THREADS: &[Col] = &[col("Thread", 90.0, false), col("Begins in", 0.0, false), col("State", 90.0, false), col("Time", 100.0, true), col("Priority", 80.0, true)];
const MODULES: &[Col] = &[col("Module", 220.0, false), col("Where", 0.0, false)];
const SERVICES: &[Col] = &[col("Service", 0.0, false), col("State", 90.0, false), col("Starts", 100.0, false), col("PID", 80.0, true)];
const TASKS: &[Col] = &[col("Task", 0.0, false), col("State", 80.0, false), col("Next time", 140.0, false), col("Last time", 140.0, false), col("Went", 90.0, false)];

const DISKS: &[Col] = &[col("Drive", 0.0, false), col("Letters", 90.0, false), col("Kind", 90.0, false), col("Size", 90.0, true), col("Health", 170.0, false), col("Warm", 70.0, true)];

pub struct Pages {
    /// Which file answers for a row of the startup list.
    answers: HashMap<String, String>,
    pub sockets: Table<Act>,
    pub holders: Table<Act>,
    /// What `holders` is about. None: all that is held.
    pub asked: Option<PathBuf>,
    /// The processes that hold it, each with what it holds.
    found: Holders,
    /// How far the looking has come. None: there is no answer yet.
    looked: Option<Looked>,
    all_held: Vec<Held>,
    /// Processes Windows doesn't let us look into.
    unseen: usize,
    /// Also what belongs to Windows and to the programs themselves.
    pub every_held: bool,
    pub windows_dir: String,
    pub held: Table<Act>,
    pub threads: Table<Act>,
    pub modules: Table<Act>,
    pub inside: Inside,
    /// The process `held` is about, with its name and what is known of it.
    pub process: Option<(ProcId, String, Details)>,
    pub startup: Table<Act>,
    pub services: Table<Act>,
    pub disks: Table<Act>,
    pub tasks: Table<Act>,
    all_tasks: Vec<Task>,
    /// Windows' own tasks too.
    pub every_task: bool,
    /// PixelR runs as administrator.
    pub admin: bool,
    /// What went wrong with the last button.
    pub trouble: Option<String>,
    /// The service that was asked about whether it is really to be off.
    pub sure: Option<String>,
}

/// The program and number of a process, from the last reading.
fn owner(apps: &[AppRow], pid: u32) -> (String, Option<String>, Option<ProcId>) {
    let found = apps.iter().find_map(|a| a.procs.iter().find(|p| p.id.pid == pid).map(|p| (a, p.id)));
    found.map_or_else(|| (if pid == 0 { "Windows".into() } else { format!("Process {pid}") }, None, None), |(a, id)| (a.name.clone(), a.path.clone(), Some(id)))
}

fn end(apps: &[AppRow], pid: u32) -> Option<(&'static str, Act, bool)> {
    let app = apps.iter().find(|a| a.procs.iter().any(|p| p.id.pid == pid)).filter(|a| !a.protected)?;
    let proc = app.procs.iter().find(|p| p.id.pid == pid)?;
    Some(if proc.admin { ("Restart PixelR as administrator", Act::Elevate, false) } else { ("End process", Act::End(proc.id), true) })
}

/// The same for a row that stands for several. What only an administrator can end
/// is left out, as long as there is something else.
fn end_all(apps: &[AppRow], ids: &[ProcId]) -> Option<(&'static str, Act, bool)> {
    let [first, _, ..] = ids else { return end(apps, ids.first()?.pid) };
    let can = |id: &&ProcId| matches!(end(apps, id.pid), Some((_, Act::End(found), _)) if found == **id);
    let all: Vec<ProcId> = ids.iter().filter(can).copied().collect();
    if all.is_empty() { end(apps, first.pid) } else { Some(("End all of them", Act::EndAll(all), true)) }
}

/// Whether the user would miss it: not what Windows and programs keep for
/// themselves.
fn is_users(h: &Held, program: Option<&str>, windows_dir: &str) -> bool {
    let path = h.path.to_lowercase();
    let own = program.and_then(|p| p.rsplit_once('\\')).map(|(dir, _)| dir.to_lowercase());
    let inside = |dir: &str| path.strip_prefix(dir).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'));
    let theirs = [windows_dir.to_lowercase(), "c:\\program files".into(), "c:\\program files (x86)".into(), "c:\\programdata".into()];
    let kept = ["\\appdata\\", "\\$recycle.bin", "\\system volume information", "\\$extend"].iter().any(|k| path.contains(k));
    // What a program has beside itself is its own; the program itself isn't.
    let beside = h.what != What::Program && own.is_some_and(|dir| dir.len() > 3 && inside(&dir));
    !(kept || beside || theirs.iter().any(|t| inside(t)))
}

impl Pages {
    pub fn new(admin: bool) -> Pages {
        Pages {
            answers: HashMap::new(),
            sockets: Table::new(SOCKETS, 0),
            holders: Table::new(ALL_HELD, 0),
            asked: None,
            found: Holders::new(),
            looked: None,
            all_held: Vec::new(),
            unseen: 0,
            every_held: false,
            windows_dir: r"C:\Windows".into(),
            held: Table::new(HELD, 0),
            threads: Table::new(THREADS, 3),
            modules: Table::new(MODULES, 0),
            inside: Inside::default(),
            process: None,
            startup: Table::new(STARTUP, 0),
            services: Table::new(SERVICES, 0),
            disks: Table::new(DISKS, 0),
            tasks: Table::new(TASKS, 0),
            all_tasks: Vec::new(),
            every_task: false,
            admin,
            trouble: None,
            sure: None,
        }
    }

    pub fn table(&self, page: Page) -> Option<&Table<Act>> {
        match page {
            Page::Connections => Some(&self.sockets),
            Page::InUse => Some(&self.holders),
            Page::Details => Some(match self.inside {
                Inside::Open => &self.held,
                Inside::Threads => &self.threads,
                Inside::Modules => &self.modules,
            }),
            Page::Startup => Some(&self.startup),
            Page::Services => Some(&self.services),
            Page::Disks => Some(&self.disks),
            Page::Tasks => Some(&self.tasks),
            Page::Processes | Page::Performance | Page::History | Page::Files | Page::Settings | Page::About => None,
        }
    }

    pub fn table_mut(&mut self, page: Page) -> Option<&mut Table<Act>> {
        match page {
            Page::Connections => Some(&mut self.sockets),
            Page::InUse => Some(&mut self.holders),
            Page::Details => Some(match self.inside {
                Inside::Open => &mut self.held,
                Inside::Threads => &mut self.threads,
                Inside::Modules => &mut self.modules,
            }),
            Page::Startup => Some(&mut self.startup),
            Page::Services => Some(&mut self.services),
            Page::Disks => Some(&mut self.disks),
            Page::Tasks => Some(&mut self.tasks),
            Page::Processes | Page::Performance | Page::History | Page::Files | Page::Settings | Page::About => None,
        }
    }

    pub fn set_sockets(&mut self, all: &[Socket], apps: &[AppRow]) {
        let rows = all.iter().map(|s| {
            let (name, icon, _) = owner(apps, s.pid);
            let state = match s.state {
                sockets::State::Listening => "Waits",
                sockets::State::Connected => "Connected",
                sockets::State::Passing => "Closing",
                sockets::State::Open => "Open",
            };
            let with = s.remote.map(|r| r.to_string()).unwrap_or_default();
            // Windows can cut only connections between addresses of the older kind.
            let cut = s.remote.filter(|r| s.local.is_ipv4() && r.is_ipv4() && self.admin).map(|remote| ("Cut it off", Act::Cut { local: s.local, remote }, true));
            let acts = (s.pid != 0).then_some(("Show process", Act::Goto(s.pid), false)).into_iter().chain(cut).chain(end(apps, s.pid));
            Row {
                key: format!("{} {} {with} {}", s.tcp, s.local, s.pid),
                icon,
                about: format!("{} on {} · PID {}", if s.tcp { "TCP" } else { "UDP" }, s.local, s.pid),
                cells: vec![Cell::text(name), Cell::number(s.local.port().to_string(), s.local.port().into()), Cell::text(if s.tcp { "TCP" } else { "UDP" }), Cell::text(with), Cell::text(state)],
                acts: acts.collect(),
            }
        });
        self.sockets.set(rows.collect());
    }

    /// All that is held, from every app that lets itself be looked into.
    pub fn set_all_held(&mut self, held: Vec<Held>, unseen: usize) {
        (self.all_held, self.unseen) = (held, unseen);
    }

    /// The rows of all that is held: only what is the user's own, or everything.
    pub fn show_all_held(&mut self, apps: &[AppRow]) {
        if self.asked.is_some() {
            // One file is asked about.
            return;
        }
        let mut by: BTreeMap<(String, String, What), Vec<ProcId>> = BTreeMap::new();
        let mut programs: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();
        for h in &self.all_held {
            let Some(app) = apps.iter().find(|a| a.procs.iter().any(|p| p.id == h.id)) else { continue };
            if self.every_held || is_users(h, app.path.as_deref(), &self.windows_dir) {
                by.entry((app.key.clone(), h.path.clone(), h.what)).or_default().push(h.id);
                programs.entry(app.key.clone()).or_insert_with(|| (app.name.clone(), app.path.clone()));
            }
        }
        let rows = by.into_iter().map(|((app, path, what), ids)| {
            let (name, icon) = programs[&app].clone();
            let (kind, does) = match what {
                What::Folder => ("Folder", "is in this folder, or watches it"),
                What::File => ("File", "has this file open"),
                What::Program => ("Program", "runs from this file"),
            };
            let goto = if let [one] = &ids[..] { Act::Goto(one.pid) } else { Act::GotoAny(ids.iter().map(|i| i.pid).collect()) };
            let acts = [("Show in folder", Act::Show(path.clone()), false), ("Show process", goto, false)].into_iter().chain(end_all(apps, &ids));
            Row {
                key: format!("{app}|{path}|{kind}"),
                about: format!("{name} {does}{}", if ids.len() > 1 { format!(", {} times", ids.len()) } else { String::new() }),
                icon,
                cells: vec![Cell::text(name), Cell::text(path), Cell::text(kind)],
                acts: acts.collect(),
            }
        });
        let rows = rows.collect();
        if self.holders.cols != ALL_HELD {
            self.holders = Table::new(ALL_HELD, 0);
        }
        self.holders.set(rows);
    }

    /// Back to the list of all that is held.
    pub fn ask_all(&mut self) {
        self.asked = None;
        if self.holders.cols != ALL_HELD {
            self.holders = Table::new(ALL_HELD, 0);
        }
    }

    /// Asks who holds `path` from now on.
    pub fn ask(&mut self, path: PathBuf) {
        self.holders = Table::new(HOLDERS, 0);
        self.found.clear();
        self.looked = None;
        self.asked = Some(path);
    }

    pub fn set_holders(&mut self, path: &PathBuf, found: Holders, looked: Looked, apps: &[AppRow]) {
        if self.asked.as_ref() != Some(path) {
            // Another one was asked about meanwhile.
            return;
        }
        (self.found, self.looked) = (found, Some(looked));
        self.name_holders(apps);
    }

    /// The rows of who holds the file, with the names of the apps there are.
    pub fn name_holders(&mut self, apps: &[AppRow]) {
        // As long as somebody may still turn up, it isn't said that nobody has it.
        let waits = self.looked.is_none_or(|l| l == Looked::Apps && self.found.is_empty());
        if self.asked.is_none() || waits {
            return;
        }
        let found = &self.found;
        let rows = found.iter().map(|(&pid, files)| {
            let (name, icon, _) = owner(apps, pid);
            let first = files.first().map(|f| f.display().to_string()).unwrap_or_default();
            let more = if files.len() > 1 { format!(" and {} more", files.len() - 1) } else { String::new() };
            let acts = [("Show process", Act::Goto(pid), false)].into_iter().chain(end(apps, pid));
            Row {
                key: pid.to_string(),
                icon,
                cells: vec![Cell::text(name), Cell::number(pid.to_string(), pid.into()), Cell::number(files.len().to_string(), files.len() as f64)],
                about: format!("{first}{more}"),
                acts: acts.collect(),
            }
        });
        self.holders.set(rows.collect());
    }

    pub fn open_details(&mut self, id: ProcId, name: String) {
        self.held = Table::new(HELD, 0);
        self.threads = Table::new(THREADS, 3);
        self.threads.down = true;
        self.modules = Table::new(MODULES, 0);
        self.process = Some((id, name, Details::default()));
    }

    /// What was found out about the process that is open. None for the files:
    /// Windows doesn't let us look.
    pub fn set_details(&mut self, id: ProcId, details: Details, files: Option<Vec<String>>, sockets: &[Socket]) {
        let Some(open) = self.process.as_mut().filter(|p| p.0 == id) else { return };
        open.2 = details;
        self.trouble = files.is_none().then(|| "Windows lets only an administrator see what this process has open.".to_string());
        let files = files.unwrap_or_default().into_iter().map(|f| Row {
            key: f.clone(),
            icon: None,
            cells: vec![Cell::text(f.clone()), Cell::text("File")],
            about: f.clone(),
            acts: vec![("Show in folder", Act::Show(f), false)],
        });
        let talks = sockets.iter().filter(|s| s.pid == id.pid).map(|s| {
            let kind = if s.tcp { "TCP" } else { "UDP" };
            let text = s.remote.map_or_else(|| format!("Port {}", s.local.port()), |r| format!("Port {} with {r}", s.local.port()));
            Row { key: format!("{kind} {} {:?}", s.local, s.remote), icon: None, cells: vec![Cell::text(text.clone()), Cell::text(kind)], about: format!("{kind} {text}"), acts: Vec::new() }
        });
        self.held.set(talks.chain(files).collect());
    }

    /// The threads and libraries of the open process.
    pub fn set_inside(&mut self, id: ProcId, threads: Vec<Thread>, modules: Option<Vec<Module>>) {
        if self.process.as_ref().is_none_or(|p| p.0 != id) {
            return;
        }
        let rows = threads.into_iter().map(|t| Row {
            key: t.id.to_string(),
            icon: None,
            cells: vec![Cell::number(t.id.to_string(), t.id.into()), Cell::text(t.from.unwrap_or_default()), Cell::text(t.state), Cell::number(if t.cpu < 600_000_000 { format!("{:.1} s", t.cpu as f64 / 1e7) } else { words::spent(t.cpu / 10_000) }, t.cpu as f64), Cell::number(t.priority.to_string(), t.priority.into())],
            about: "One of the things this process does at the same time".into(),
            acts: Vec::new(),
        });
        self.threads.set(rows.collect());
        let Some(modules) = modules else {
            // Read again for its threads only.
            return;
        };
        let rows = modules.into_iter().map(|m| {
            let name = m.path.rsplit('\\').next().unwrap_or(&m.path).to_string();
            Row { key: m.path.clone(), icon: None, cells: vec![Cell::text(name), Cell::text(m.path.clone())], about: m.path.clone(), acts: vec![("Show in folder", Act::Show(m.path), false)] }
        });
        self.modules.set(rows.collect());
    }

    pub fn set_startup(&mut self, all: &[Entry], signers: &Signers) {
        let key = |e: &Entry| format!("{:?} {}", e.place, e.name);
        self.answers = all.iter().filter_map(|e| Some((key(e), startup::answers_for(&e.command)?))).collect();
        let answers = &self.answers;
        let rows = all.iter().map(|e| {
            let program = startup::program_of(&e.command);
            let who = answers.get(&key(e)).and_then(|p| signers.get(p));
            let can = e.place.is_mine() || self.admin;
            let switch = Act::Startup { place: e.place, name: e.name.clone(), on: !e.on };
            let first = if can { (if e.on { "Switch off" } else { "Switch on" }, switch, false) } else { ("Restart PixelR as administrator", Act::Elevate, false) };
            Row {
                key: key(e),
                icon: Some(program.clone()),
                cells: vec![Cell::text(e.name.trim_end_matches(".lnk")), Cell::text(who.map(publisher).unwrap_or_default()), Cell::text(if e.on { "On" } else { "Off" }), Cell::text(if e.place.is_mine() { "You" } else { "All users" })],
                about: e.command.clone(),
                acts: vec![first, ("Show in folder", Act::Show(program), false)],
            }
        });
        let rows = rows.collect();
        self.startup.set(rows);
    }

    /// The files that have to answer for what starts by itself.
    pub fn answering(&self) -> impl Iterator<Item = &String> {
        self.answers.values()
    }

    /// Who stands for the programs that start by themselves is known by now.
    pub fn name_publishers(&mut self, signers: &Signers) {
        let mut rows = std::mem::take(&mut self.startup.rows);
        for row in &mut rows {
            if let (Some(who), Some(cell)) = (self.answers.get(&row.key).and_then(|p| signers.get(p)), row.cells.get_mut(1)) {
                *cell = Cell::text(publisher(who));
            }
        }
        // It may be in the order of these.
        self.startup.set(rows);
    }

    pub fn set_services(&mut self, all: &[Service]) {
        let rows = all.iter().map(|s| {
            let runs = s.state == services::State::Running;
            let state = match s.state {
                services::State::Running => "Runs",
                services::State::Stopped => "",
                services::State::Between => "Changing",
            };
            let mut acts = Vec::new();
            if !self.admin {
                acts.push(("Restart PixelR as administrator", Act::Elevate, false));
            } else if s.start != "Off" && s.state != services::State::Between {
                acts.push((if runs { "Stop" } else { "Start" }, Act::Service { name: s.name.clone(), run: !runs }, runs));
                acts.extend(runs.then(|| ("Start again", Act::ServiceAgain(s.name.clone()), false)));
            }
            if s.pid != 0 {
                acts.push(("Show process", Act::Goto(s.pid), false));
            }
            Row {
                key: s.name.clone(),
                icon: None,
                cells: vec![Cell::text(s.title.clone()), Cell::text(state), Cell::text(s.start), if s.pid == 0 { Cell::number("", 0.0) } else { Cell::number(s.pid.to_string(), s.pid.into()) }],
                about: s.name.clone(),
                acts,
            }
        });
        let rows = rows.collect();
        self.services.set(rows);
    }

    pub fn set_tasks(&mut self, all: Vec<Task>) {
        self.all_tasks = all;
        self.show_tasks();
    }

    /// The rows of the tasks: without Windows' own, or all of them.
    pub fn show_tasks(&mut self) {
        let time = |t: Option<i64>| t.map_or_else(Cell::default, |m| Cell::number(words::at(m), m as f64));
        let rows = self.all_tasks.iter().filter(|t| self.every_task || !t.is_windows()).map(|t| {
            let mut acts = Vec::new();
            if t.on {
                acts.push(("Run it now", Act::RunTask(t.path.clone()), false));
            }
            acts.push((if t.on { "Switch off" } else { "Switch on" }, Act::TaskOn { path: t.path.clone(), on: !t.on }, false));
            if let Some(p) = &t.program {
                acts.push(("Show in folder", Act::Show(p.clone()), false));
            }
            let state = if t.runs { "Runs" } else if t.on { "On" } else { "Off" };
            // What a task says before it ever ran, and while it runs.
            const NOT_YET: [i32; 2] = [0x41303, 0x41301];
            let went = match (t.last, t.result) {
                (None, _) => "",
                (_, r) if NOT_YET.contains(&r) => "",
                (_, 0) => "Well",
                _ => "Not well",
            };
            Row {
                key: t.path.clone(),
                icon: t.program.clone(),
                about: t.program.clone().unwrap_or_else(|| t.path.clone()),
                cells: vec![Cell::text(t.name()), Cell::text(state), time(t.next), time(t.last), Cell::text(went)],
                acts,
            }
        });
        let rows = rows.collect();
        self.tasks.set(rows);
    }

    pub fn set_disks(&mut self, all: &[Disk]) {
        let rows = all.iter().map(|d| {
            let first = d.letters.split(' ').next().filter(|l| !l.is_empty()).map(|l| ("Open", Act::Folder(format!("{l}\\").into()), false));
            Row {
                key: d.number.to_string(),
                icon: None,
                cells: vec![
                    Cell::text(d.name.clone()),
                    Cell::text(d.letters.clone()),
                    Cell::text(d.kind),
                    Cell::number(words::size(d.size), d.size as f64),
                    Cell::text(d.state()),
                    d.health.and_then(|h| h.celsius).map_or_else(Cell::default, |c| Cell::number(format!("{c} °C"), c.into())),
                ],
                about: d.about(),
                acts: first.into_iter().collect(),
            }
        });
        let rows = rows.collect();
        self.disks.set(rows);
    }

    /// The page's title, and the line below it.
    pub fn title(&self, page: Page) -> (String, String) {
        let n = |t: &Table<Act>, one, more| if t.reading { "Reading…".to_string() } else { words::count(t.rows.len(), one, more) };
        match page {
            Page::Connections => ("Connections".into(), n(&self.sockets, "connection or port", "connections and ports")),
            Page::InUse => ("In use".into(), match &self.asked {
                None if self.holders.reading => "Looking at every app…".into(),
                None => {
                    let unseen = if self.unseen > 0 && !self.admin { format!(" · {} of Windows can only be seen as administrator", words::count(self.unseen, "process", "processes")) } else { String::new() };
                    format!("{} · drop a file here to ask about it alone{unseen}", words::count(self.holders.rows.len(), "thing is held", "things are held"))
                }
                Some(p) if self.holders.reading => format!("Looking for who holds {}", p.display()),
                Some(p) => {
                    let more = match self.looked {
                        Some(Looked::Apps) => " · still asking about Windows' own services",
                        Some(Looked::Most) => " · there is too much in it to ask all of Windows' own services",
                        _ => "",
                    };
                    format!("{}: {}{more}", p.display(), if self.holders.rows.is_empty() { "nobody holds it".into() } else { words::count(self.holders.rows.len(), "process", "processes") })
                }
            }),
            Page::Details => self.process.as_ref().map_or_else(Default::default, |(id, name, d)| {
                let user = d.user.as_ref().map(|u| format!(" · {u}")).unwrap_or_default();
                (name.clone(), format!("PID {}{user} · {}", id.pid, match self.inside {
                    Inside::Open => n(&self.held, "thing open", "things open"),
                    Inside::Threads => n(&self.threads, "thread", "threads"),
                    Inside::Modules => n(&self.modules, "module", "modules"),
                }))
            }),
            Page::Startup => ("Startup".into(), n(&self.startup, "app starts with Windows", "apps start with Windows")),
            Page::Disks => ("Disks".into(), n(&self.disks, "drive", "drives")),
            Page::Tasks => ("Scheduled".into(), n(&self.tasks, "task starts by itself", "tasks start by themselves")),
            Page::Services => ("Services".into(), n(&self.services, "service", "services")),
            Page::Processes | Page::Performance | Page::History | Page::Files | Page::Settings | Page::About => Default::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::view::tests::{app, proc};
    use super::*;
    use crate::taskmgr::calc::ProcRow;

    fn apps() -> Vec<AppRow> {
        vec![
            app("Browser", true, vec![proc(10, 0.0, 1)]),
            AppRow { protected: true, ..app("Windows", false, vec![proc(20, 0.0, 1)]) },
            app("Elevated", false, vec![ProcRow { admin: true, ..proc(30, 0.0, 1) }]),
        ]
    }

    fn acts(t: &Table<Act>, key: &str) -> Vec<Act> {
        t.rows.iter().find(|r| r.key == key).unwrap().acts.iter().map(|a| a.1.clone()).collect()
    }

    #[test]
    fn tasks_show_without_windows_own_until_those_are_wanted() {
        let mut p = Pages::new(false);
        let task = |path: &str, on, last, result| Task { path: path.into(), on, last, result, next: Some(29_000_000), program: Some(r"C:\x\up.exe".into()), ..Task::default() };
        p.set_tasks(vec![task(r"\Updater", true, Some(28_000_000), 0), task(r"\Mine\Backup", false, Some(28_000_001), 5), task(r"\Microsoft\Windows\Defrag\Defrag", true, None, 0x41303)]);
        assert_eq!(p.tasks.rows.iter().map(|r| r.cells.iter().map(|c| c.text.as_str()).collect::<Vec<_>>()).map(|c| (c[0].to_string(), c[1].to_string(), c[4].to_string())).collect::<Vec<_>>(), [("Updater".into(), "On".into(), "Well".into()), ("Backup".into(), "Off".into(), "Not well".to_string())]);
        assert_eq!(acts(&p.tasks, r"\Mine\Backup")[0], Act::TaskOn { path: r"\Mine\Backup".into(), on: true });
        assert_eq!(acts(&p.tasks, r"\Updater")[0], Act::RunTask(r"\Updater".into()));
        p.every_task = true;
        p.show_tasks();
        assert_eq!((p.tasks.rows.len(), p.tasks.rows[2].cells[4].text.as_str()), (3, ""));
    }

    #[test]
    fn only_an_administrator_cuts_a_connection_of_the_older_kind() {
        let socket = |local: &str, remote: Option<&str>| Socket { tcp: true, local: local.parse().unwrap(), remote: remote.map(|r| r.parse().unwrap()), state: sockets::State::Connected, pid: 10 };
        let all = [socket("1.2.3.4:5", Some("6.7.8.9:443")), socket("[::1]:5", Some("[::1]:6")), socket("1.2.3.4:80", None)];
        for admin in [false, true] {
            let mut p = Pages::new(admin);
            p.set_sockets(&all, &apps());
            let cuts: Vec<bool> = p.sockets.rows.iter().map(|r| r.acts.iter().any(|a| matches!(a.1, Act::Cut { .. }))).collect();
            assert_eq!(cuts, [admin, false, false]);
        }
    }

    #[test]
    fn all_that_is_held_is_there_at_once_the_users_own_first() {
        let editor = AppRow { path: Some(r"C:\Users\Me\AppData\Local\Editor\editor.exe".into()), ..app("Editor", true, vec![proc(10, 0.0, 1), proc(11, 0.0, 1)]) };
        let mine = AppRow { path: Some(r"E:\Work\app\mine.exe".into()), ..app("Mine", false, vec![proc(20, 0.0, 1)]) };
        let held = |pid, path: &str, what| Held { id: ProcId { pid, create_time: 1 }, path: path.into(), what };
        let all = vec![
            held(10, r"E:\Work", What::Folder),
            held(11, r"E:\Work", What::Folder),
            held(10, r"C:\Users\Me\AppData\Local\Editor\log.txt", What::File),
            held(10, r"C:\Windows\Fonts\a.ttf", What::File),
            held(20, r"E:\Work\app\mine.exe", What::Program),
            held(20, r"E:\Work\app\data.db", What::File),
            held(99, r"E:\Gone", What::Folder),
            // Its number belongs to another process by now.
            Held { id: ProcId { pid: 20, create_time: 0 }, path: r"E:\Old".into(), what: What::Folder },
        ];
        let mut p = Pages::new(false);
        p.set_all_held(all, 3);
        let apps = [editor, mine];
        p.show_all_held(&apps);
        let rows = |p: &Pages| p.holders.shown("").iter().map(|r| (r.cells[0].text.clone(), r.cells[1].text.clone())).collect::<Vec<_>>();
        assert_eq!(rows(&p), [("Editor".into(), r"E:\Work".into()), ("Mine".into(), r"E:\Work\app\mine.exe".to_string())]);
        assert!(p.holders.rows.iter().any(|r| r.about.ends_with("2 times")));
        assert!(p.title(Page::InUse).1.contains("2 things are held") && p.title(Page::InUse).1.contains("3 processes"));
        // Two of them hold the same: both are meant, not only the first one.
        let both = p.holders.rows.iter().find(|r| r.about.ends_with("2 times")).unwrap();
        assert!(both.acts.iter().any(|a| matches!(&a.1, Act::GotoAny(all) if all.len() == 2)));
        assert!(both.acts.iter().any(|a| a.0 == "End all of them" && matches!(&a.1, Act::EndAll(all) if all.len() == 2)), "{:?}", both.acts);
        p.every_held = true;
        p.show_all_held(&apps);
        assert_eq!(rows(&p).len(), 5, "with what is Windows' and the programs' own");
        // One file is asked about: the rest waits.
        p.ask(r"E:\Work".into());
        p.show_all_held(&apps);
        assert!(p.holders.reading);
        p.ask_all();
        p.show_all_held(&apps);
        assert_eq!(rows(&p).len(), 5);
    }

    #[test]
    fn who_holds_a_file_can_be_ended_unless_windows_needs_it() {
        let mut p = Pages::new(false);
        let path = PathBuf::from(r"C:\a.txt");
        p.ask(path.clone());
        assert!(p.holders.reading);
        let held = |pid| (pid, vec![path.clone(), path.join("b")]);
        p.set_holders(&path, BTreeMap::from([held(10), held(20), held(30), held(99)]), Looked::Apps, &apps());
        assert!(p.title(Page::InUse).1.contains("still asking"));
        assert_eq!(acts(&p.holders, "10"), [Act::Goto(10), Act::End(ProcId { pid: 10, create_time: 1 })]);
        assert_eq!(acts(&p.holders, "20"), [Act::Goto(20)]);
        assert_eq!(acts(&p.holders, "30"), [Act::Goto(30), Act::Elevate]);
        let row = &p.holders.rows[0];
        assert_eq!((row.cells[0].text.as_str(), row.cells[2].text.as_str(), row.about.as_str()), ("Browser", "2", r"C:\a.txt and 1 more"));
        p.ask(PathBuf::from("other"));
        p.set_holders(&path, BTreeMap::new(), Looked::All, &apps());
        assert!(p.holders.reading, "an answer about something else");
        // Nobody has it: that is an answer too, also when the apps are known.
        p.set_holders(&PathBuf::from("other"), BTreeMap::new(), Looked::Apps, &apps());
        assert!(p.holders.reading, "somebody may still turn up");
        p.set_holders(&PathBuf::from("other"), BTreeMap::new(), Looked::All, &apps());
        assert!(!p.holders.reading && p.title(Page::InUse).1.ends_with("nobody holds it"), "{:?}", p.title(Page::InUse));
        // The names coming before the answer is none.
        p.ask(PathBuf::from("third"));
        p.name_holders(&apps());
        assert!(p.holders.reading);
        p.set_holders(&PathBuf::from("third"), BTreeMap::new(), Looked::Most, &[]);
        assert!(!p.holders.reading);
    }

    #[test]
    fn startup_apps_of_all_users_take_an_administrator() {
        let entry = |place, name: &str, on| Entry { place, name: name.into(), command: r#""C:\x.exe" -q"#.into(), on };
        let all = [entry(Place::Mine, "Chat", true), entry(Place::All, "Driver", false)];
        let mut p = Pages::new(false);
        p.set_startup(&all, &Signers::new());
        assert_eq!(acts(&p.startup, "Mine Chat")[0], Act::Startup { place: Place::Mine, name: "Chat".into(), on: false });
        assert_eq!(acts(&p.startup, "All Driver")[0], Act::Elevate);
        let mut p = Pages::new(true);
        p.set_startup(&all, &Signers::new());
        assert_eq!(acts(&p.startup, "All Driver")[0], Act::Startup { place: Place::All, name: "Driver".into(), on: true });
    }

    #[test]
    fn who_stands_for_a_program_is_filled_in_when_it_is_known() {
        let entry = |name: &str, file: &str| Entry { place: Place::Mine, name: name.into(), command: format!(r#""C:\{file}.exe" -q"#), on: true };
        let all = [entry("Chat", "chat"), entry("Odd", "odd"), entry("New", "new")];
        let mut p = Pages::new(false);
        p.set_startup(&all, &Signers::new());
        let shown = |p: &Pages, name: &str| crate::lang::tr(&p.startup.rows.iter().find(|r| r.cells[0].text == name).unwrap().cells[1].text).into_owned();
        assert_eq!(shown(&p, "Chat"), "");
        let known = Signers::from([(r"C:\chat.exe".into(), Signed::By("Chat Ltd".into())), (r"C:\odd.exe".into(), Signed::Not)]);
        p.name_publishers(&known);
        assert_eq!((shown(&p, "Chat"), shown(&p, "Odd"), shown(&p, "New")), ("Chat Ltd".into(), "Not signed".into(), String::new()));
        // Read again they are there at once.
        p.set_startup(&all, &known);
        assert_eq!(shown(&p, "Chat"), "Chat Ltd");
    }

    #[test]
    fn a_service_can_be_changed_only_by_an_administrator() {
        let s = |state, start| Service { name: "spool".into(), title: "Printer".into(), state, pid: if state == services::State::Running { 7 } else { 0 }, start };
        let first = |admin, s: Service| {
            let mut p = Pages::new(admin);
            p.set_services(&[s]);
            acts(&p.services, "spool").first().cloned()
        };
        assert_eq!(first(false, s(services::State::Running, "Automatic")), Some(Act::Elevate));
        assert_eq!(first(true, s(services::State::Running, "Automatic")), Some(Act::Service { name: "spool".into(), run: false }));
        assert_eq!(first(true, s(services::State::Stopped, "By hand")), Some(Act::Service { name: "spool".into(), run: true }));
        assert_eq!(first(true, s(services::State::Stopped, "Off")), None);
    }

    #[test]
    fn details_belong_to_the_process_that_is_open() {
        let mut p = Pages::new(false);
        let id = |pid| ProcId { pid, create_time: 1 };
        p.open_details(id(10), "Browser".into());
        p.set_details(id(11), Details::default(), Some(vec!["x".into()]), &[]);
        assert!(p.held.reading, "another one's");
        let port = Socket { tcp: true, local: "127.0.0.1:80".parse().unwrap(), remote: None, state: sockets::State::Listening, pid: 10 };
        p.set_details(id(10), Details { user: Some("me".into()), ..Details::default() }, Some(vec![r"C:\a".into()]), &[port.clone(), Socket { pid: 11, ..port }]);
        assert_eq!(p.held.rows.len(), 2, "a file and its own port");
        assert_eq!(p.title(Page::Details), ("Browser".into(), "PID 10 · me · 2 things open".into()));
        p.set_details(id(10), Details::default(), None, &[]);
        assert!(p.trouble.is_some());
    }
}
