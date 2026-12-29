// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The list of processes as lines (pure): sorting, searching, opening a
//! program to see its processes, and moving through it with the keyboard.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use super::calc::{AppRow, ProcId, ProcRow};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Column {
    Name,
    Cpu,
    Memory,
    Io,
    Gpu,
    Threads,
    Handles,
    /// Only an administrator is told: it is asked for when somebody wants it.
    Net,
}

impl Column {
    /// All that can stand beside the names, with what they are kept as.
    pub const ALL: [(Column, &'static str); 7] = [(Column::Cpu, "cpu"), (Column::Memory, "memory"), (Column::Io, "io"), (Column::Gpu, "gpu"), (Column::Threads, "threads"), (Column::Handles, "handles"), (Column::Net, "net")];
    pub const USUAL: [Column; 4] = [Column::Cpu, Column::Memory, Column::Io, Column::Gpu];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sort {
    pub by: Column,
    /// The largest first; for names, from Z to A.
    pub down: bool,
}

impl Sort {
    /// After a click on a column's head: the same one turns around, another
    /// starts with what one looks for there, the largest or the letter A.
    pub fn clicked(self, by: Column) -> Sort {
        if by == self.by { Sort { down: !self.down, ..self } } else { Sort { by, down: by != Column::Name } }
    }
}

/// What the user has chosen: it stays chosen wherever the row moves to.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Pick {
    App(String),
    Proc(String, ProcId),
}

/// One line of the list; numbers are places in the rows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Line {
    Section { title: &'static str, count: usize },
    App(usize),
    Proc(usize, usize),
    /// In the tree: how deep, how many it started in all, and whether those show.
    Node { app: usize, proc: usize, depth: usize, inside: usize, open: bool },
}

/// The lines for `apps`: those with a window first, then the rest; while
/// something is typed, only what matches, the best first.
pub fn lines(apps: &[AppRow], sort: Sort, typed: &str, open: &HashSet<String>) -> Vec<Line> {
    let mut order: Vec<usize> = (0..apps.len()).collect();
    order.sort_by(|&a, &b| compare(&apps[a], &apps[b], sort));
    if !typed.trim().is_empty() {
        return found(apps, &order, sort, typed, open);
    }
    [("Apps", true), ("Background", false)]
        .into_iter()
        .flat_map(|(title, windowed)| {
            let here: Vec<usize> = order.iter().copied().filter(|&a| apps[a].windowed == windowed).collect();
            let heading = (!here.is_empty()).then_some(Line::Section { title, count: here.len() });
            heading.into_iter().chain(here.into_iter().flat_map(|a| with_procs(apps, a, sort, open.contains(&apps[a].key)))).collect::<Vec<_>>()
        })
        .collect()
}

/// The processes below the ones that started them. The branches are in order
/// by what all in them come to together. `closed` ones keep theirs in.
pub fn tree(apps: &[AppRow], sort: Sort, closed: &HashSet<ProcId>) -> Vec<Line> {
    let all: Vec<(usize, usize)> = apps.iter().enumerate().flat_map(|(a, app)| (0..app.procs.len()).map(move |p| (a, p))).collect();
    let proc = |i: usize| &apps[all[i].0].procs[all[i].1];
    let by_pid: HashMap<u32, usize> = (0..all.len()).map(|i| (proc(i).id.pid, i)).collect();
    // A number may be another's by now: whoever started it is older.
    let above = |i: usize| by_pid.get(&proc(i).parent).copied().filter(|a| *a != i && proc(*a).id.create_time <= proc(i).id.create_time);
    let mut inside: Vec<Vec<usize>> = vec![Vec::new(); all.len()];
    let mut tops = Vec::new();
    for i in 0..all.len() {
        match above(i) {
            Some(a) => inside[a].push(i),
            None => tops.push(i),
        }
    }
    // From the top down, so each comes after the one it hangs on; two that say
    // they started each other are in no branch, and are left out here.
    let mut order = tops.clone();
    let mut at = 0;
    while at < order.len() {
        order.extend(&inside[order[at]]);
        at += 1;
    }
    let mut sums: Vec<Sum> = (0..all.len()).map(|i| Sum::of(proc(i))).collect();
    for &i in order.iter().rev() {
        let below = inside[i].iter().fold(sums[i], |s, c| s.and(&sums[*c]));
        sums[i] = below;
    }
    let names = |i: usize| apps[all[i].0].name.to_lowercase();
    let compare = |a: &usize, b: &usize| {
        let (x, y) = (&sums[*a], &sums[*b]);
        let by = if sort.by == Column::Name { names(*a).cmp(&names(*b)) } else { x.compare(y, sort.by) };
        turned(by, sort.down).then_with(|| names(*a).cmp(&names(*b))).then(proc(*a).id.pid.cmp(&proc(*b).id.pid))
    };
    inside.iter_mut().for_each(|c| c.sort_by(compare));
    tops.sort_by(compare);
    let mut lines = Vec::with_capacity(all.len());
    let mut todo: Vec<(usize, usize)> = tops.into_iter().rev().map(|i| (i, 0)).collect();
    while let Some((i, depth)) = todo.pop() {
        let open = !closed.contains(&proc(i).id);
        lines.push(Line::Node { app: all[i].0, proc: all[i].1, depth, inside: sums[i].count - 1, open });
        if open {
            todo.extend(inside[i].iter().rev().map(|c| (*c, depth + 1)));
        }
    }
    lines
}

/// What several processes come to together.
#[derive(Clone, Copy, Debug)]
pub struct Sum {
    pub count: usize,
    pub cpu: f32,
    pub mem: u64,
    pub io: u64,
    pub gpu: f32,
    pub threads: u64,
    pub handles: u64,
    pub net: u64,
}

impl Sum {
    pub fn of(p: &ProcRow) -> Sum {
        Sum { count: 1, cpu: p.cpu, mem: p.mem, io: p.io, gpu: p.gpu, threads: p.threads.into(), handles: p.handles.into(), net: p.net }
    }

    pub fn of_app(a: &AppRow) -> Sum {
        let all = |f: fn(&ProcRow) -> u32| a.procs.iter().map(|p| u64::from(f(p))).sum();
        Sum { count: a.procs.len(), cpu: a.cpu, mem: a.mem, io: a.io, gpu: a.gpu, threads: all(|p| p.threads), handles: all(|p| p.handles), net: a.procs.iter().map(|p| p.net).sum() }
    }

    /// By one column; all are alike by name.
    fn compare(&self, o: &Sum, by: Column) -> Ordering {
        match by {
            Column::Name => Ordering::Equal,
            Column::Cpu => self.cpu.total_cmp(&o.cpu),
            Column::Memory => self.mem.cmp(&o.mem),
            Column::Io => self.io.cmp(&o.io),
            Column::Gpu => self.gpu.total_cmp(&o.gpu),
            Column::Threads => self.threads.cmp(&o.threads),
            Column::Handles => self.handles.cmp(&o.handles),
            Column::Net => self.net.cmp(&o.net),
        }
    }

    fn and(self, o: &Sum) -> Sum {
        Sum { count: self.count + o.count, cpu: self.cpu + o.cpu, mem: self.mem + o.mem, io: self.io + o.io, gpu: self.gpu + o.gpu, threads: self.threads + o.threads, handles: self.handles + o.handles, net: self.net + o.net }
    }
}

/// A program's line, and its processes' lines when it is open.
fn with_procs(apps: &[AppRow], a: usize, sort: Sort, open: bool) -> Vec<Line> {
    let procs = &apps[a].procs;
    let mut order: Vec<usize> = (0..procs.len()).collect();
    order.sort_by(|&x, &y| compare_procs(&procs[x], &procs[y], sort));
    let inside = order.into_iter().filter(|_| open && procs.len() > 1).map(|p| Line::Proc(a, p));
    [Line::App(a)].into_iter().chain(inside).collect()
}

/// What matches `typed`, of the rows in `order`: by name, by program, or by
/// a process's number, which then shows itself.
fn found(apps: &[AppRow], order: &[usize], sort: Sort, typed: &str, open: &HashSet<String>) -> Vec<Line> {
    let pid = typed.trim().parse::<u32>().ok();
    let has_pid = |a: usize| pid.is_some_and(|pid| apps[a].procs.iter().any(|p| p.id.pid == pid));
    let file = |a: usize| apps[a].key.rsplit('\\').next().unwrap_or_default();
    let mut hits: Vec<(u8, usize)> = order
        .iter()
        .filter_map(|&a| {
            let by_name = [match_score(&apps[a].name, typed), match_score(file(a), typed)].into_iter().flatten().min();
            Some((if has_pid(a) { 0 } else { by_name? }, a))
        })
        .collect();
    // Stable: what matches alike stays sorted by the column.
    hits.sort_by_key(|(score, _)| *score);
    hits.into_iter()
        .flat_map(|(_, a)| {
            let all = with_procs(apps, a, sort, open.contains(&apps[a].key) || has_pid(a));
            let other = |l: &Line| matches!(*l, Line::Proc(_, p) if has_pid(a) && Some(apps[a].procs[p].id.pid) != pid);
            all.into_iter().filter(|l| !other(l)).collect::<Vec<_>>()
        })
        .collect()
}

fn turned(o: Ordering, down: bool) -> Ordering {
    if down { o.reverse() } else { o }
}

/// Equal ones stay in the order of their names, whichever way it goes.
fn compare(a: &AppRow, b: &AppRow, sort: Sort) -> Ordering {
    let names = || a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.key.cmp(&b.key));
    let by = if sort.by == Column::Name { names() } else { Sum::of_app(a).compare(&Sum::of_app(b), sort.by) };
    turned(by, sort.down).then_with(names)
}

fn compare_procs(a: &ProcRow, b: &ProcRow, sort: Sort) -> Ordering {
    // They all have the same name.
    let by = Sum::of(a).compare(&Sum::of(b), sort.by);
    turned(by, sort.down).then(a.id.pid.cmp(&b.id.pid))
}

/// How well `name` matches what was typed: 0 from its start, 1 from the start
/// of one of its words, 2 anywhere. None: not at all.
pub fn match_score(name: &str, typed: &str) -> Option<u8> {
    let (name, typed) = (name.to_lowercase(), typed.trim().to_lowercase());
    if typed.is_empty() {
        return None;
    }
    if name.starts_with(&typed) {
        return Some(0);
    }
    if name.split(|c: char| !c.is_alphanumeric()).any(|word| word.starts_with(&typed)) {
        return Some(1);
    }
    name.contains(&typed).then_some(2)
}

/// What `line` stands for, if it can be chosen.
pub fn pick_of(apps: &[AppRow], line: Line) -> Option<Pick> {
    match line {
        Line::Section { .. } => None,
        Line::App(a) => Some(Pick::App(apps.get(a)?.key.clone())),
        Line::Proc(a, p) | Line::Node { app: a, proc: p, .. } => apps.get(a).and_then(|app| Some(Pick::Proc(app.key.clone(), app.procs.get(p)?.id))),
    }
}

/// The choice `by` lines further on (up: less than 0), past the headings and
/// never past the ends. With nothing chosen, the first or the last.
pub fn moved(apps: &[AppRow], lines: &[Line], picked: Option<&Pick>, by: isize) -> Option<Pick> {
    let rows: Vec<Pick> = lines.iter().filter_map(|&l| pick_of(apps, l)).collect();
    let last = rows.len().checked_sub(1)?;
    let at = picked.and_then(|p| rows.iter().position(|r| r == p));
    let to = match at {
        Some(at) => at.saturating_add_signed(by).min(last),
        None if by < 0 => last,
        None => 0,
    };
    rows.into_iter().nth(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, cpu: f32, mem: u64) -> ProcRow {
        ProcRow { id: ProcId { pid, create_time: 1 }, cpu, mem, ..ProcRow::default() }
    }

    fn app(name: &str, windowed: bool, procs: Vec<ProcRow>) -> AppRow {
        AppRow {
            key: name.to_lowercase(),
            name: name.into(),
            path: None,
            cpu: procs.iter().map(|p| p.cpu).sum(),
            mem: procs.iter().map(|p| p.mem).sum(),
            io: 0,
            gpu: 0.0,
            procs,
            protected: false,
            windowed,
        }
    }

    fn some() -> Vec<AppRow> {
        vec![
            app("Notes", true, vec![proc(1, 1.0, 50)]),
            app("Browser", true, vec![proc(2, 2.0, 100), proc(3, 5.0, 300)]),
            app("Updater", false, vec![proc(4, 9.0, 10)]),
        ]
    }

    const BY_MEMORY: Sort = Sort { by: Column::Memory, down: true };

    fn names(apps: &[AppRow], lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| match *l {
                Line::Section { title, count } => format!("{title} {count}"),
                Line::App(a) => apps[a].name.clone(),
                Line::Proc(a, p) => format!("#{}", apps[a].procs[p].id.pid),
                Line::Node { app, proc, depth, inside, open } => format!("{}#{}{}", "-".repeat(depth), apps[app].procs[proc].id.pid, if inside == 0 { String::new() } else { format!(" {}{inside}", if open { "+" } else { "" }) }),
            })
            .collect()
    }

    fn shown(sort: Sort, typed: &str, open: &[&str]) -> Vec<String> {
        let apps = some();
        names(&apps, &lines(&apps, sort, typed, &open.iter().map(|s| s.to_string()).collect()))
    }

    #[test]
    fn it_can_be_sorted_by_threads_and_handles_too() {
        let p = |pid, threads, handles| ProcRow { threads, handles, ..proc(pid, 0.0, 1) };
        let apps = [app("A", true, vec![p(1, 5, 900)]), app("B", true, vec![p(2, 4, 10), p(3, 4, 20)])];
        let first = |by| match lines(&apps, Sort { by, down: true }, "", &HashSet::new())[1] {
            Line::App(a) => apps[a].name.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!((first(Column::Threads), first(Column::Handles)), ("B".into(), "A".to_string()));
    }

    #[test]
    fn apps_come_before_what_runs_behind_them() {
        assert_eq!(shown(BY_MEMORY, "", &[]), ["Apps 2", "Browser", "Notes", "Background 1", "Updater"]);
    }

    #[test]
    fn processes_hang_below_the_one_that_started_them() {
        let by = |pid, parent, created, mem| ProcRow { parent, id: ProcId { pid, create_time: created }, ..proc(pid, 0.0, mem) };
        let apps = vec![
            app("Shell", true, vec![by(1, 99, 1, 10), by(4, 2, 5, 1)]),
            app("Browser", true, vec![by(2, 1, 2, 100), by(3, 2, 3, 300), by(5, 3, 4, 7)]),
            // Its number was another's before: that one is younger.
            app("Old", false, vec![by(6, 5, 1, 50)]),
            app("Loop", false, vec![by(7, 8, 1, 1), by(8, 7, 1, 1)]),
        ];
        let all = |closed: &[ProcId]| names(&apps, &tree(&apps, BY_MEMORY, &closed.iter().copied().collect()));
        assert_eq!(all(&[]), ["#1 +4", "-#2 +3", "--#3 +1", "---#5", "--#4", "#6"]);
        assert_eq!(all(&[ProcId { pid: 2, create_time: 2 }]), ["#1 +4", "-#2 3", "#6"]);
        assert_eq!(names(&apps, &tree(&apps, Sort { by: Column::Name, down: false }, &HashSet::new()))[0], "#6");
        assert!(tree(&[], BY_MEMORY, &HashSet::new()).is_empty());
    }

    #[test]
    fn a_section_with_nothing_in_it_has_no_heading() {
        let apps = vec![app("Updater", false, vec![proc(4, 9.0, 10)])];
        assert_eq!(names(&apps, &lines(&apps, BY_MEMORY, "", &HashSet::new())), ["Background 1", "Updater"]);
    }

    #[test]
    fn every_column_sorts_both_ways() {
        let by = |by, down| shown(Sort { by, down }, "", &[])[1..3].to_vec();
        assert_eq!(by(Column::Name, false), ["Browser", "Notes"]);
        assert_eq!(by(Column::Name, true), ["Notes", "Browser"]);
        assert_eq!(by(Column::Cpu, true), ["Browser", "Notes"]);
        assert_eq!(by(Column::Cpu, false), ["Notes", "Browser"]);
    }

    #[test]
    fn equal_ones_keep_the_order_of_their_names() {
        // Otherwise idle rows would swap places every second.
        assert_eq!(shown(Sort { by: Column::Gpu, down: true }, "", &[])[1..3], ["Browser", "Notes"]);
        assert_eq!(shown(Sort { by: Column::Gpu, down: false }, "", &[])[1..3], ["Browser", "Notes"]);
    }

    #[test]
    fn an_opened_program_shows_its_processes_sorted_too() {
        assert_eq!(shown(BY_MEMORY, "", &["browser"])[1..4], ["Browser", "#3", "#2"]);
        assert_eq!(shown(BY_MEMORY, "", &["notes"])[1..], ["Browser", "Notes", "Background 1", "Updater"], "one process is nothing to open");
    }

    #[test]
    fn a_column_clicked_again_turns_around() {
        assert_eq!(BY_MEMORY.clicked(Column::Memory), Sort { by: Column::Memory, down: false });
        assert_eq!(BY_MEMORY.clicked(Column::Cpu), Sort { by: Column::Cpu, down: true });
        assert_eq!(BY_MEMORY.clicked(Column::Name), Sort { by: Column::Name, down: false });
    }

    #[test]
    fn a_search_finds_names_programs_and_process_numbers() {
        assert_eq!(shown(BY_MEMORY, "  BRO ", &[]), ["Browser"]);
        assert_eq!(shown(BY_MEMORY, "te", &[]), ["Notes", "Updater"], "larger first when they match alike");
        assert_eq!(shown(BY_MEMORY, "3", &[]), ["Browser", "#3"], "the process itself shows");
        assert!(shown(BY_MEMORY, "zzz", &[]).is_empty());
    }

    #[test]
    fn a_match_from_the_start_is_the_best() {
        assert_eq!(match_score("Google Chrome", "goo"), Some(0));
        assert_eq!(match_score("Google Chrome", "chr"), Some(1));
        assert_eq!(match_score("Google Chrome", "rom"), Some(2));
        assert_eq!(match_score("Google Chrome", "x"), None);
        assert_eq!(match_score("Google Chrome", " "), None);
    }

    #[test]
    fn the_keyboard_goes_from_row_to_row_past_the_headings() {
        let apps = some();
        let l = lines(&apps, BY_MEMORY, "", &HashSet::new());
        let app = |n: &str| Some(Pick::App(n.into()));
        assert_eq!(moved(&apps, &l, None, 1), app("browser"));
        assert_eq!(moved(&apps, &l, None, -1), app("updater"));
        assert_eq!(moved(&apps, &l, app("notes").as_ref(), 1), app("updater"), "over the heading");
        assert_eq!(moved(&apps, &l, app("updater").as_ref(), 1), app("updater"), "the end");
        assert_eq!(moved(&apps, &l, app("updater").as_ref(), -99), app("browser"));
        assert_eq!(moved(&apps, &l, app("gone").as_ref(), 1), app("browser"), "it has ended meanwhile");
        assert_eq!(moved(&apps, &[], None, 1), None);
    }

    #[test]
    fn a_process_is_chosen_by_its_number_and_program() {
        let apps = some();
        assert_eq!(pick_of(&apps, Line::Proc(1, 0)), Some(Pick::Proc("browser".into(), ProcId { pid: 2, create_time: 1 })));
        assert_eq!(pick_of(&apps, Line::Section { title: "Apps", count: 2 }), None);
    }
}
