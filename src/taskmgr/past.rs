// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The History page's own state: which apps used what in the last 30 days.

use super::list::match_score;
use super::network::{self, AppNet, Past, Row};
use super::usage::{DAYS, Ledger, Used};
use super::view::Key;
use super::words;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum By {
    Name,
    #[default]
    Cpu,
    Io,
    Net,
}

/// How tall a row is.
pub const ROW_H: f32 = 36.0;
/// The key of what Windows counted without knowing whose it was.
const UNKNOWN: &str = "?";

pub struct PastView {
    pub ledger: Option<Ledger>,
    pub net: Option<Past>,
    rows: Vec<Row>,
    pub by: By,
    /// The other way round: the least first, or from Z to A.
    pub turned: bool,
    pub picked: Option<String>,
    pub scroll: f32,
    /// The day the rows are about, counted from the first bar. None: all.
    pub day: Option<usize>,
    /// The network of one day, app by app.
    day_net: Option<(usize, Vec<AppNet>)>,
    /// How many work at the same time in this PC.
    pub processors: u64,
}

impl Default for PastView {
    fn default() -> PastView {
        PastView::new(1)
    }
}

impl PastView {
    pub fn new(processors: u64) -> PastView {
        PastView { ledger: None, net: None, rows: Vec::new(), by: By::default(), turned: false, picked: None, scroll: 0.0, day: None, day_net: None, processors }
    }
}

impl PastView {
    pub fn set_ledger(&mut self, l: Ledger) {
        self.ledger = Some(l);
        self.join();
    }

    pub fn set_net(&mut self, p: Past) {
        self.net = Some(p);
        self.join();
    }

    /// The rows are about one day from now on, or about all again when it was
    /// clicked before. Gives back the day whose network has to be asked for.
    pub fn pick_day(&mut self, day: usize) -> Option<usize> {
        self.day = (self.day != Some(day)).then_some(day);
        self.scroll = 0.0;
        self.join();
        self.day.filter(|d| self.day_net.as_ref().is_none_or(|n| n.0 != *d))
    }

    pub fn set_day_net(&mut self, day: usize, apps: Vec<AppNet>) {
        self.day_net = Some((day, apps));
        self.join();
    }

    /// Whether the network of the chosen day is still being asked for.
    pub fn waits_for_net(&self) -> bool {
        self.net.is_none() || self.day.is_some_and(|d| self.day_net.as_ref().is_none_or(|n| n.0 != d))
    }

    fn join(&mut self) {
        let (used, net) = match self.day {
            None => (self.ledger.as_ref().map(Ledger::apps).unwrap_or_default(), self.net.clone().unwrap_or_default()),
            Some(day) => {
                let used = self.ledger.as_ref().map(|l| l.busiest_on(l.today() - DAYS + 1 + day as i64)).unwrap_or_default();
                let known = self.day_net.as_ref().filter(|n| n.0 == day);
                let sum = self.net.as_ref().and_then(|n| n.days.get(day).copied()).filter(|_| known.is_some());
                (used, Past { apps: known.map(|n| n.1.clone()).unwrap_or_default(), days: sum.into_iter().collect() })
            }
        };
        let unknown = net.unknown();
        let rest = (unknown > 0).then(|| Row { key: UNKNOWN.into(), name: "Not known by app".into(), path: None, used: Used::default(), net: unknown });
        self.rows = network::joined(&used, &net.apps).into_iter().chain(rest).collect();
        if self.picked.as_ref().is_some_and(|k| !self.rows.iter().any(|r| r.key == *k)) {
            self.picked = None;
        }
    }

    /// The rows in order: those that match what is typed, and have something
    /// to show in the column they are sorted by.
    pub fn shown(&self, typed: &str) -> Vec<&Row> {
        let amount = |r: &Row| match self.by {
            By::Name => 1,
            By::Cpu => r.used.cpu_ms,
            By::Io => r.used.io,
            By::Net => r.net,
        };
        let file = |r: &Row| r.key.rsplit('\\').next().unwrap_or_default().to_string();
        let matches = |r: &Row| typed.trim().is_empty() || match_score(&r.name, typed).is_some() || match_score(&file(r), typed).is_some();
        let mut rows: Vec<&Row> = self.rows.iter().filter(|r| amount(r) > 0 && matches(r)).collect();
        rows.sort_by(|a, b| {
            let names = || a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.key.cmp(&b.key));
            let by = if self.by == By::Name { names() } else { amount(b).cmp(&amount(a)) };
            // It is no app, so it never stands among them.
            let last = (a.key == UNKNOWN).cmp(&(b.key == UNKNOWN));
            last.then(if self.turned { by.reverse() } else { by }).then_with(names)
        });
        rows
    }

    /// Processor time as people understand it: as if the whole processor had
    /// worked on nothing else. Windows adds up what each of its parts did, and
    /// so a day would have hundreds of hours.
    pub fn time(&self, cpu_ms: u64) -> String {
        words::spent(cpu_ms / self.processors.max(1))
    }

    pub fn all(&self) -> &[Row] {
        &self.rows
    }

    pub fn row(&self, key: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.key == key)
    }

    pub fn sort(&mut self, by: By) {
        self.turned = by == self.by && !self.turned;
        self.by = by;
        self.scroll = 0.0;
    }

    /// Chooses an app, or nothing when it was chosen already: then the chart
    /// is about all of them again.
    pub fn pick(&mut self, key: String) {
        self.picked = (self.picked.as_ref() != Some(&key)).then_some(key);
    }

    pub fn clamp(&mut self, typed: &str, list_h: f32) {
        let most = (self.shown(typed).len() as f32 * ROW_H - list_h).max(0.0);
        self.scroll = self.scroll.clamp(0.0, most);
    }

    pub fn key(&mut self, key: Key, typed: &str, list_h: f32) {
        if key == Key::Escape {
            // One step back: the app, then the day.
            if self.picked.take().is_none() && self.day.take().is_some() {
                self.join();
            }
            return;
        }
        let keys: Vec<String> = self.shown(typed).iter().map(|r| r.key.clone()).collect();
        let Some(last) = keys.len().checked_sub(1) else { return };
        let at = self.picked.as_ref().and_then(|p| keys.iter().position(|k| k == p));
        let page = ((list_h / ROW_H) as usize).max(2) - 1;
        let to = match (key, at) {
            (Key::Home, _) | (Key::Down | Key::PageDown, None) => 0,
            (Key::End, _) | (Key::Up | Key::PageUp, None) => last,
            (Key::Down, Some(at)) => at + 1,
            (Key::Up, Some(at)) => at.saturating_sub(1),
            (Key::PageDown, Some(at)) => at + page,
            (Key::PageUp, Some(at)) => at.saturating_sub(page),
            _ => return,
        }
        .min(last);
        self.picked = keys.into_iter().nth(to);
        let top = to as f32 * ROW_H;
        self.scroll = self.scroll.min(top).max(top + ROW_H - list_h);
        self.clamp(typed, list_h);
    }

    /// What the top of the graph stands for, in the numbers of `days`, and in words.
    /// A day has 24 hours: four of them are a sixth of it, and look like that. One
    /// app alone would hardly be seen so, and gets the next round number of hours.
    pub fn top(&self) -> (f32, String) {
        const HOUR_MS: u64 = 3_600_000;
        let most = self.days().iter().map(|d| d.0).fold(0.0, f32::max);
        if matches!(self.by, By::Io | By::Net) {
            let top = words::ceiling(most as u64);
            return (top as f32, words::size(top));
        }
        let hour = (HOUR_MS * self.processors.max(1)) as f32;
        let hours = match most * 1.1 / hour {
            // What ran before the counting began is counted on the first day.
            h if most > 24.0 * hour => h.ceil() as u32,
            _ if self.picked.is_none() => 24,
            h => [1, 2, 4, 8, 12].into_iter().find(|n| *n as f32 >= h).unwrap_or(24),
        };
        (hours as f32 * hour, format!("{hours} h"))
    }

    /// The bars of the chart, a number for each day and how it reads.
    pub fn days(&self) -> Vec<(f32, String)> {
        if self.by == By::Net {
            return self.net.iter().flat_map(|n| &n.days).map(|&b| (b as f32, words::size(b))).collect();
        }
        let days = self.ledger.as_ref().map(|l| l.by_day(self.picked.as_deref())).unwrap_or_default();
        days.into_iter().map(|u| if self.by == By::Io { (u.io as f32, words::size(u.io)) } else { (u.cpu_ms as f32, self.time(u.cpu_ms)) }).collect()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::taskmgr::calc::{Counted, ProcId};
    use crate::taskmgr::usage::{Counts, Look};

    const NOON: i64 = 20_800 * 86_400_000 + 43_200_000;

    pub fn some(apps: &[(&str, u64, u64)], net: &[(&str, u64)], net_days: u64) -> PastView {
        let counts = apps
            .iter()
            .enumerate()
            .map(|(i, (name, cpu_ms, io))| Counts {
                key: format!(r"c:\{}.exe", name.to_lowercase()),
                name: name.to_string(),
                procs: vec![(ProcId { pid: i as u32 + 1, create_time: 0 }, Counted { cpu_100ns: cpu_ms * 10_000, io_bytes: *io })],
            })
            .collect();
        let mut v = PastView::default();
        v.set_ledger(Ledger::default().looked(&Look { now_ms: NOON, apps: counts, ..Look::default() }));
        let apps = net.iter().map(|(name, bytes)| AppNet { id: format!(r"c:\{}.exe", name.to_lowercase()), name: name.to_string(), bytes: *bytes }).collect();
        v.set_net(Past { apps, days: (0..DAYS as u64).map(|d| if d == 29 { net_days } else { 0 }).collect() });
        v
    }

    /// Thirty days of somebody who plays in the evening.
    pub fn month() -> PastView {
        const DAY_MS: i64 = 86_400_000;
        let apps = [("Browser", 1.9, 6.0), ("Game", 2.6, 11.0), ("Photo editor", 0.9, 9.0), ("Music", 0.35, 0.8), ("Mail", 0.12, 0.3), ("File sync", 0.2, 14.0)];
        let mut so_far = [(0.0f64, 0.0f64); 6];
        let mut ledger = Ledger::default();
        for day in 0..30i64 {
            for (i, (sum, (_, hours, gb))) in so_far.iter_mut().zip(apps).enumerate() {
                let busy = 0.35 + 0.65 * ((day * 7 + i as i64 * 5) as f64 * 1.7).sin().abs() + if day % 7 > 4 { 0.7 } else { 0.0 };
                sum.0 += hours * busy;
                sum.1 += gb * busy;
            }
            let counts = so_far.iter().zip(apps).enumerate().map(|(i, (sum, (name, ..)))| Counts {
                key: format!(r"c:\apps\{}.exe", name.to_lowercase()),
                name: name.to_string(),
                procs: vec![(ProcId { pid: i as u32 + 1, create_time: 0 }, Counted { cpu_100ns: (sum.0 * 3.6e10) as u64, io_bytes: (sum.1 * 1.07e9) as u64 })],
            });
            ledger = ledger.looked(&Look { now_ms: NOON - (29 - day) * DAY_MS, apps: counts.collect(), ..Look::default() });
        }
        let mut v = PastView::default();
        v.set_ledger(ledger);
        let gib = 1u64 << 30;
        v.set_net(Past { apps: apps.iter().zip([70, 120, 6, 9, 2, 44]).map(|((name, ..), n)| AppNet { id: format!(r"c:\apps\{}.exe", name.to_lowercase()), name: name.to_string(), bytes: n * gib }).collect(), days: (0..DAYS as u64).map(|d| (4 + (d * 5) % 9) * gib).collect() });
        v
    }

    fn names(v: &PastView, typed: &str) -> Vec<String> {
        v.shown(typed).iter().map(|r| r.name.clone()).collect()
    }

    fn three() -> PastView {
        some(&[("Browser", 9000, 10), ("Game", 60_000, 5), ("Idle", 0, 3)], &[("Browser", 700), ("Torrent", 900)], 2000)
    }

    #[test]
    fn a_column_shows_only_the_apps_that_used_something_of_it() {
        let mut v = three();
        assert_eq!(names(&v, ""), ["Game", "Browser"]);
        v.sort(By::Net);
        assert_eq!(names(&v, ""), ["Torrent", "Browser", "Not known by app"], "what nobody knows comes last");
        v.sort(By::Net);
        assert_eq!(names(&v, ""), ["Browser", "Torrent", "Not known by app"]);
        v.sort(By::Name);
        assert_eq!(names(&v, ""), ["Browser", "Game", "Idle", "Torrent", "Not known by app"]);
        assert_eq!(names(&v, "ga"), ["Game"]);
    }

    #[test]
    fn a_click_chooses_an_app_and_another_lets_go_of_it() {
        let mut v = three();
        v.pick(r"c:\game.exe".into());
        assert_eq!(v.picked.as_deref(), Some(r"c:\game.exe"));
        v.pick(r"c:\game.exe".into());
        assert_eq!(v.picked, None);
        v.pick(r"c:\torrent.exe".into());
        v.set_net(Past::default());
        assert_eq!(v.picked, None, "it is no longer there");
    }

    #[test]
    fn the_keyboard_goes_through_the_rows() {
        let mut v = three();
        v.key(Key::Down, "", 100.0);
        assert_eq!(v.picked.as_deref(), Some(r"c:\game.exe"));
        v.key(Key::End, "", 100.0);
        assert_eq!(v.picked.as_deref(), Some(r"c:\browser.exe"));
        v.key(Key::Down, "", 100.0);
        assert_eq!(v.picked.as_deref(), Some(r"c:\browser.exe"), "the end");
        assert_eq!(v.scroll, 0.0, "both fit");
        v.key(Key::Home, "", ROW_H);
        v.key(Key::Down, "", ROW_H);
        assert_eq!(v.scroll, ROW_H, "scrolled into sight");
        v.key(Key::Escape, "", 100.0);
        assert_eq!(v.picked, None);
    }

    #[test]
    fn processor_time_never_passes_the_clock() {
        // Four processors, all busy for an hour: that is one hour.
        let mut v = some(&[("Game", 4 * 3_600_000, 0)], &[], 0);
        v.processors = 4;
        assert_eq!(v.days().last().unwrap().1, "1 h 0 min");
        assert_eq!((v.time(4 * 3_600_000), PastView::default().time(60_000)), ("1 h 0 min".into(), "1 min".into()));
    }

    /// Four hours looked like a whole day, and the busiest day touched the top.
    #[test]
    fn a_day_in_the_graph_has_24_hours_and_nothing_touches_the_top() {
        const HOUR: u64 = 3_600_000;
        let gib = 1u64 << 30;
        let mut v = some(&[("Game", 4 * HOUR, 300 * gib), ("Notes", HOUR / 4, 0)], &[("Game", 13 * gib)], 13 * gib);
        let share = |v: &PastView| v.days().iter().map(|d| d.0).fold(0.0, f32::max) / v.top().0;
        let hours = v.days().iter().map(|d| d.0).fold(0.0, f32::max) / (HOUR * v.processors) as f32;
        assert_eq!(v.top().1, "24 h");
        assert!((share(&v) - hours / 24.0).abs() < 0.001 && hours > 0.0, "{hours}");
        let more = some(&[("Game", 40 * HOUR * v.processors, 0)], &[], 0);
        assert!(share(&more) < 0.95 && more.top().1 == "44 h", "{}", more.top().1);
        for by in [By::Io, By::Net] {
            v.sort(by);
            assert!((0.3..0.95).contains(&share(&v)), "{by:?} {} {}", share(&v), v.top().1);
        }
        // One app alone gets a scale it can be seen on.
        v.sort(By::Cpu);
        v.picked = v.all().iter().find(|r| r.name == "Notes").map(|r| r.key.clone());
        assert!(v.picked.is_some() && v.top().1 == "1 h" && share(&v) > 0.0 && share(&v) < 0.95);
    }

    #[test]
    fn a_day_that_is_clicked_shows_what_was_used_on_it() {
        let day = 86_400_000;
        let look = |at: i64, all: &[(&str, u64)]| Look {
            now_ms: at,
            apps: all.iter().enumerate().map(|(i, (name, cpu_ms))| Counts { key: format!(r"c:\{name}.exe"), name: name.to_string(), procs: vec![(ProcId { pid: i as u32 + 1, create_time: 0 }, Counted { cpu_100ns: cpu_ms * 10_000, io_bytes: 0 })] }).collect(),
            ..Look::default()
        };
        let l = Ledger::default().looked(&look(NOON - day, &[("mail", 1000), ("game", 5000)])).looked(&look(NOON - day + 60_000, &[("mail", 3000), ("game", 5000)])).looked(&look(NOON - 60_000, &[("mail", 3000), ("game", 5000)])).looked(&look(NOON, &[("mail", 3000), ("game", 9000)]));
        let mut v = PastView::default();
        v.set_ledger(l);
        v.set_net(Past { apps: vec![AppNet { id: r"c:\mail.exe".into(), name: "mail".into(), bytes: 900 }], days: vec![30; DAYS as usize] });
        let sum = |v: &PastView| v.all().iter().map(|r| r.used.cpu_ms).sum::<u64>();
        let all = sum(&v);
        assert_eq!(v.pick_day(29), Some(29), "its network has to be asked for");
        assert_eq!((names(&v, ""), sum(&v)), (vec!["game".to_string()], 4000));
        assert_eq!(v.pick_day(28), Some(28));
        assert_eq!(sum(&v), all - 4000);
        // The network of a day comes a moment later; of another day it says nothing.
        v.set_day_net(29, vec![AppNet { id: r"c:\game.exe".into(), name: "game".into(), bytes: 7 }]);
        assert!(v.all().iter().all(|r| r.net == 0));
        v.set_day_net(28, vec![AppNet { id: r"c:\mail.exe".into(), name: "mail".into(), bytes: 20 }]);
        assert_eq!(v.all().iter().map(|r| r.net).sum::<u64>(), 30, "with what nobody knows");
        assert_eq!(v.days().len(), 30, "the chart still shows all of them");
        assert_eq!(v.pick_day(28), None, "clicked again: all 30 days");
        assert_eq!((v.day, sum(&v)), (None, all));
        v.pick_day(3);
        assert!(v.all().is_empty(), "nothing was counted then");
        v.key(Key::Escape, "", 100.0);
        assert_eq!(v.day, None);
    }

    #[test]
    fn the_chart_is_about_the_chosen_app_and_column() {
        let mut v = three();
        let last = |v: &PastView| v.days().last().cloned().unwrap();
        assert_eq!(v.days().len(), 30);
        assert_eq!(last(&v), (69_000.0, "1 min".into()));
        v.pick(r"c:\browser.exe".into());
        assert_eq!(last(&v), (9000.0, "9 s".into()));
        v.by = By::Net;
        assert_eq!(last(&v).0, 2000.0, "by day Windows only knows the sum of all apps");
    }
}
