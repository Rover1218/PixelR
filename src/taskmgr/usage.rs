// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What every app used on each of the last 30 days, and how busy the PC was
//! in each hour (pure). Windows counts for a process from its start on, so
//! looking once a minute misses nothing but what lived shorter than that.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::AddAssign;

use serde::{Deserialize, Serialize};

use super::calc::{Counted, ProcId};

/// Days that are kept, with today.
pub const DAYS: i64 = 30;
const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 24 * HOUR_MS;
/// Longer than this between two looks, and nobody knows how busy the PC was.
const GAP_MS: i64 = 10 * 60_000;

/// What an app used.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Used {
    #[serde(rename = "c")]
    pub cpu_ms: u64,
    #[serde(rename = "i")]
    pub io: u64,
}

impl AddAssign for Used {
    fn add_assign(&mut self, o: Used) {
        self.cpu_ms += o.cpu_ms;
        self.io += o.io;
    }
}

/// How busy the PC was: shares in percent, the rest in bytes a second.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Load {
    pub cpu: f32,
    pub memory: f32,
    pub gpu: f32,
    pub read: f32,
    pub write: f32,
    pub down: f32,
    pub up: f32,
    /// In °C, and the warmest it was. None: it wasn't counted, as in the first versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heat: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hottest: Option<f32>,
}

impl Load {
    /// Each figure of the two put together by `f`.
    fn with(self, o: Load, f: impl Fn(f32, f32) -> f32) -> Load {
        Load {
            cpu: f(self.cpu, o.cpu),
            memory: f(self.memory, o.memory),
            gpu: f(self.gpu, o.gpu),
            read: f(self.read, o.read),
            write: f(self.write, o.write),
            down: f(self.down, o.down),
            up: f(self.up, o.up),
            heat: self.heat.zip(o.heat).map(|(a, b)| f(a, b)).or(self.heat).or(o.heat),
            hottest: self.hottest.into_iter().chain(o.hottest).reduce(f32::max),
        }
    }
}

/// The mean of several looks.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
struct Mean {
    looks: u32,
    mean: Load,
}

impl Mean {
    /// With `o`'s looks as well.
    fn and(self, o: Mean) -> Mean {
        let looks = self.looks + o.looks;
        let part = if looks > 0 { o.looks as f32 / looks as f32 } else { 0.0 };
        Mean { looks, mean: self.mean.with(o.mean, |a, b| a + (b - a) * part) }
    }
}

/// A program, and what its processes have been counted for so far.
#[derive(Clone, Debug)]
pub struct Counts {
    pub key: String,
    pub name: String,
    pub procs: Vec<(ProcId, Counted)>,
}

/// One look at the PC.
#[derive(Clone, Debug, Default)]
pub struct Look {
    /// Milliseconds since 1970, and how far the clock on the wall is ahead.
    pub now_ms: i64,
    pub offset_ms: i64,
    pub apps: Vec<Counts>,
    pub load: Load,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
struct Known {
    key: String,
    name: String,
}

/// Everything that is kept, as it is written to disk.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ledger {
    /// The first look ever, and the last (0: none yet).
    pub first_ms: i64,
    last_ms: i64,
    offset_ms: i64,
    /// pid, start, processor time, bytes: what was counted at the last look.
    seen: Vec<(u32, u64, u64, u64)>,
    apps: Vec<Known>,
    /// By day since 1970, then by place in `apps`.
    days: BTreeMap<i64, BTreeMap<usize, Used>>,
    /// By hour since 1970.
    hours: BTreeMap<i64, Mean>,
    /// The apps that did the most in each hour, by place in `apps`.
    busiest: BTreeMap<i64, BTreeMap<usize, Used>>,
}

/// Apps that are kept for each hour: those that did the most.
const TOP: usize = 12;

/// An app with what it used in all the days.
#[derive(Clone, PartialEq, Debug)]
pub struct AppUse {
    pub key: String,
    pub name: String,
    pub used: Used,
}

/// `amount` spread evenly over the time from `from` to `to`: how much of it
/// falls on each day. Nothing gets lost to rounding.
fn spread(from_ms: i64, to_ms: i64, amount: Used) -> Vec<(i64, Used)> {
    let day = |ms: i64| ms.div_euclid(DAY_MS);
    let from_ms = from_ms.min(to_ms);
    let span = (to_ms - from_ms) as u128;
    if span == 0 {
        return vec![(day(to_ms), amount)];
    }
    // How much is used up by the time `ms`: the parts are its differences.
    let by = |ms: i64, all: u64| (u128::from(all) * (ms - from_ms) as u128 / span) as u64;
    let mut parts = Vec::new();
    let mut start = from_ms;
    while start < to_ms {
        let end = ((day(start) + 1) * DAY_MS).min(to_ms);
        let part = |all: u64| by(end, all) - by(start, all);
        parts.push((day(start), Used { cpu_ms: part(amount.cpu_ms), io: part(amount.io) }));
        start = end;
    }
    parts
}

/// When Windows says a process started, in milliseconds since 1970.
fn started_ms(create_time: u64) -> i64 {
    /// From 1601, where Windows' clock starts, to 1970.
    const TO_1970_MS: i64 = 11_644_473_600_000;
    (create_time / 10_000) as i64 - TO_1970_MS
}

impl Ledger {
    /// With what has happened up to this look.
    pub fn looked(&self, look: &Look) -> Ledger {
        let before: HashMap<ProcId, Used> =
            self.seen.iter().map(|&(pid, create_time, cpu_ms, io)| (ProcId { pid, create_time }, Used { cpu_ms, io })).collect();
        let mut l = Ledger {
            first_ms: if self.last_ms == 0 { look.now_ms } else { self.first_ms },
            last_ms: look.now_ms,
            offset_ms: look.offset_ms,
            seen: Vec::new(),
            ..self.clone()
        };
        let known_gap = self.last_ms != 0 && (0..=GAP_MS).contains(&(look.now_ms - self.last_ms));
        let hour = (look.now_ms + look.offset_ms).div_euclid(HOUR_MS);
        let mut places: HashMap<String, usize> = l.apps.iter().enumerate().map(|(i, a)| (a.key.clone(), i)).collect();
        for app in &look.apps {
            for (id, counted) in &app.procs {
                let now = Used { cpu_ms: counted.cpu_100ns / 10_000, io: counted.io_bytes };
                l.seen.push((id.pid, id.create_time, now.cpu_ms, now.io));
                let (since, was) = match before.get(id) {
                    Some(was) => (self.last_ms, *was),
                    // Windows' own first processes don't say when they started.
                    None if id.create_time == 0 => (look.now_ms, Used::default()),
                    None => (started_ms(id.create_time), Used::default()),
                };
                let new = Used { cpu_ms: now.cpu_ms.saturating_sub(was.cpu_ms), io: now.io.saturating_sub(was.io) };
                if new == Used::default() {
                    continue;
                }
                let place = *places.entry(app.key.clone()).or_insert_with(|| {
                    l.apps.push(Known { key: app.key.clone(), name: app.name.clone() });
                    l.apps.len() - 1
                });
                // Of this hour is only what surely happened since the last look.
                if known_gap && since >= self.last_ms {
                    *l.busiest.entry(hour).or_default().entry(place).or_default() += new;
                }
                for (day, part) in spread(since + look.offset_ms, look.now_ms + look.offset_ms, new) {
                    *l.days.entry(day).or_default().entry(place).or_default() += part;
                }
            }
        }
        if known_gap {
            let mean = l.hours.entry(hour).or_default();
            *mean = mean.and(Mean { looks: 1, mean: look.load });
        }
        l.pruned()
    }

    /// Without the days that are too old, and the apps only they knew. A clock
    /// that was ahead for a while leaves nothing behind either.
    fn pruned(self) -> Ledger {
        let kept = self.today() - DAYS + 1..=self.today() + 1;
        let days: BTreeMap<i64, BTreeMap<usize, Used>> = self.days.into_iter().filter(|(d, _)| kept.contains(d)).collect();
        let now = (self.last_ms + self.offset_ms).div_euclid(HOUR_MS);
        // An hour that is over keeps only those that did the most.
        let top = |(h, apps): (i64, BTreeMap<usize, Used>)| {
            let mut all: Vec<(usize, Used)> = apps.into_iter().collect();
            all.sort_by_key(|(_, u)| std::cmp::Reverse((u.cpu_ms, u.io)));
            all.truncate(if h < now { TOP } else { usize::MAX });
            (h, all)
        };
        let busiest: Vec<(i64, Vec<(usize, Used)>)> = self.busiest.into_iter().filter(|(h, _)| kept.contains(&h.div_euclid(24))).map(top).collect();
        let hours = self.hours.into_iter().filter(|(h, _)| kept.contains(&h.div_euclid(24))).collect();
        let used: HashSet<usize> = days.values().flat_map(BTreeMap::keys).copied().collect();
        let stay: Vec<usize> = (0..self.apps.len()).filter(|i| used.contains(i)).collect();
        let place: HashMap<usize, usize> = stay.iter().enumerate().map(|(new, &old)| (old, new)).collect();
        Ledger {
            apps: stay.iter().map(|&i| self.apps[i].clone()).collect(),
            days: days.into_iter().map(|(d, apps)| (d, apps.into_iter().filter_map(|(p, u)| Some((*place.get(&p)?, u))).collect())).collect(),
            busiest: busiest.into_iter().map(|(h, apps)| (h, apps.into_iter().filter_map(|(p, u)| Some((*place.get(&p)?, u))).collect())).collect(),
            hours,
            ..self
        }
    }

    /// The day it is, by the clock on the wall.
    pub fn today(&self) -> i64 {
        (self.last_ms + self.offset_ms).div_euclid(DAY_MS)
    }

    /// The first day that was counted; what is known of those before is only
    /// what was still running then.
    pub fn first_day(&self) -> i64 {
        (self.first_ms + self.offset_ms).div_euclid(DAY_MS)
    }

    /// The hour it is, since 1970.
    pub fn hour(&self) -> i64 {
        (self.last_ms + self.offset_ms).div_euclid(HOUR_MS)
    }

    /// What every app used in the days kept.
    pub fn apps(&self) -> Vec<AppUse> {
        let mut sums = vec![Used::default(); self.apps.len()];
        for (&place, &used) in self.days.values().flatten() {
            if let Some(sum) = sums.get_mut(place) {
                *sum += used;
            }
        }
        self.apps.iter().zip(sums).map(|(a, used)| AppUse { key: a.key.clone(), name: a.name.clone(), used }).collect()
    }

    /// What was used on each of the last `DAYS`, oldest first: by all apps,
    /// or by the one named `key`.
    pub fn by_day(&self, key: Option<&str>) -> Vec<Used> {
        let place = key.map(|k| self.apps.iter().position(|a| a.key == k));
        let of = |day: &BTreeMap<usize, Used>| {
            day.iter().filter(|(p, _)| place.is_none_or(|only| only == Some(**p))).fold(Used::default(), |mut sum, (_, u)| {
                sum += *u;
                sum
            })
        };
        let today = self.today();
        (today - DAYS + 1..=today).map(|d| self.days.get(&d).map(of).unwrap_or_default()).collect()
    }

    /// The apps that did the most in an hour since 1970, the busiest first.
    pub fn busiest(&self, hour: i64) -> Vec<AppUse> {
        self.sorted(self.busiest.get(&hour))
    }

    /// The same for a whole day since 1970, with every app.
    pub fn busiest_on(&self, day: i64) -> Vec<AppUse> {
        self.sorted(self.days.get(&day))
    }

    fn sorted(&self, apps: Option<&BTreeMap<usize, Used>>) -> Vec<AppUse> {
        let of = |(&place, &used): (&usize, &Used)| self.apps.get(place).map(|a| AppUse { key: a.key.clone(), name: a.name.clone(), used });
        let mut all: Vec<AppUse> = apps.into_iter().flatten().filter_map(of).filter(|a| a.used != Used::default()).collect();
        all.sort_by_key(|a| std::cmp::Reverse((a.used.cpu_ms, a.used.io)));
        all
    }

    /// How busy the PC was in each of the last 24 hours, oldest first. None:
    /// nobody looked.
    pub fn last_day(&self) -> Vec<Option<Load>> {
        let now = (self.last_ms + self.offset_ms).div_euclid(HOUR_MS);
        (now - 23..=now).map(|h| self.hours.get(&h).map(|m| m.mean)).collect()
    }

    /// The same for each of the last `DAYS`.
    pub fn last_month(&self) -> Vec<Option<Load>> {
        let today = self.today();
        (today - DAYS + 1..=today)
            .map(|d| {
                let all = self.hours.range(d * 24..(d + 1) * 24).fold(Mean::default(), |sum, (_, m)| sum.and(*m));
                (all.looks > 0).then_some(all.mean)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;
    /// Noon on a day in December 2026.
    const NOON: i64 = 20_800 * DAY_MS + 12 * HOUR_MS;

    /// Windows' clock starts in 1601.
    fn windows_time(ms: i64) -> u64 {
        ((ms + 11_644_473_600_000) * 10_000) as u64
    }

    fn proc(pid: u32, started: i64, cpu_ms: u64, io: u64) -> (ProcId, Counted) {
        (ProcId { pid, create_time: windows_time(started) }, Counted { cpu_100ns: cpu_ms * 10_000, io_bytes: io })
    }

    fn look(now_ms: i64, apps: &[(&str, Vec<(ProcId, Counted)>)]) -> Look {
        let apps = apps.iter().map(|(n, procs)| Counts { key: n.to_lowercase(), name: n.to_string(), procs: procs.clone() }).collect();
        Look { now_ms, apps, ..Look::default() }
    }

    fn used(cpu_ms: u64, io: u64) -> Used {
        Used { cpu_ms, io }
    }

    #[test]
    fn what_is_used_between_two_looks_is_added_once() {
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - MIN, 100, 10)])]));
        let l = l.looked(&look(NOON + MIN, &[("A", vec![proc(1, NOON - MIN, 150, 30)])]));
        let l = l.looked(&look(NOON + 2 * MIN, &[("A", vec![proc(1, NOON - MIN, 150, 30)])]));
        assert_eq!(l.apps(), [AppUse { key: "a".into(), name: "A".into(), used: used(150, 30) }]);
        assert_eq!(l.by_day(None).last(), Some(&used(150, 30)));
    }

    #[test]
    fn a_process_that_already_ran_counts_for_the_days_it_ran_on() {
        // Two days and a half, 100 ms on each half day.
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - 2 * DAY_MS - 12 * HOUR_MS, 500, 0)])]));
        let days: Vec<u64> = l.by_day(Some("a")).iter().rev().take(4).map(|u| u.cpu_ms).collect();
        assert_eq!(days, [100, 200, 200, 0]);
    }

    #[test]
    fn what_went_on_while_nobody_looked_is_spread_over_that_time() {
        let run = |cpu| ("A", vec![proc(1, NOON - MIN, cpu, 0)]);
        let l = Ledger::default().looked(&look(NOON, &[run(100)])).looked(&look(NOON + DAY_MS, &[run(300)]));
        let days: Vec<u64> = l.by_day(None).iter().rev().take(2).map(|u| u.cpu_ms).collect();
        assert_eq!(days, [100, 200], "half of the new 200 on each day");
    }

    #[test]
    fn a_number_used_again_is_a_new_process() {
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - MIN, 100, 0)])]));
        let l = l.looked(&look(NOON + MIN, &[("B", vec![proc(1, NOON + 1000, 40, 0)])]));
        assert_eq!(l.apps().iter().map(|a| (a.name.as_str(), a.used.cpu_ms)).collect::<Vec<_>>(), [("A", 100), ("B", 40)]);
    }

    #[test]
    fn thirty_days_are_kept_and_no_more() {
        let mut l = Ledger::default();
        for d in 0..40 {
            let at = NOON + d * DAY_MS;
            let name = if d < 5 { "Old" } else { "New" };
            for later in [0, MIN] {
                l = l.looked(&look(at + later, &[(name, vec![proc(d as u32, at - MIN, 10, 1)])]));
            }
        }
        assert_eq!(l.by_day(None), vec![used(10, 1); DAYS as usize]);
        assert_eq!(l.apps().iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["New"], "an app of no kept day is forgotten");
        assert_eq!((l.days.len(), l.apps.len(), l.hours.len()), (30, 1, 30));
        // The places in the list were moved along with it.
        assert_eq!(l.by_day(Some("new")), vec![used(10, 1); DAYS as usize]);
    }

    #[test]
    fn a_clock_that_is_put_back_breaks_nothing() {
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - MIN, 100, 0)])]));
        let l = l.looked(&look(NOON - 5 * HOUR_MS, &[("A", vec![proc(1, NOON - MIN, 130, 0)])]));
        assert_eq!(l.apps()[0].used.cpu_ms, 130);
    }

    #[test]
    fn a_day_starts_at_midnight_on_the_wall() {
        // 20:00 in London is already tomorrow in India.
        let evening = NOON + 8 * HOUR_MS;
        let at = |offset_ms| Ledger::default().looked(&Look { offset_ms, ..look(evening, &[]) }).today();
        assert_eq!(at(5 * HOUR_MS + 30 * MIN), at(0) + 1);
    }

    #[test]
    fn nothing_is_lost_to_rounding() {
        let parts = spread(NOON - 7 * DAY_MS - 1234, NOON, used(1001, 7));
        assert_eq!(parts.len(), 8);
        assert_eq!(parts.iter().map(|p| p.1.cpu_ms).sum::<u64>(), 1001);
        assert_eq!(parts.iter().map(|p| p.1.io).sum::<u64>(), 7);
        assert_eq!(spread(NOON, NOON, used(5, 5)), [(20_800, used(5, 5))], "no time at all");
    }

    #[test]
    fn how_warm_it_was_is_kept_and_what_was_counted_before_stays_unknown() {
        let look = |now_ms, heat: Option<f32>| Look { now_ms, load: Load { cpu: 10.0, heat, hottest: heat, ..Load::default() }, ..Look::default() };
        // As the first versions wrote it.
        let old: Load = serde_json::from_str(r#"{"cpu":1.0,"memory":2.0,"gpu":3.0,"read":4.0,"write":5.0,"down":6.0,"up":7.0}"#).unwrap();
        assert_eq!((old.heat, old.hottest), (None, None));
        let t = 20_000 * DAY_MS;
        let l = [None, None, Some(60.0), Some(80.0)].into_iter().enumerate().fold(Ledger::default(), |l, (i, c)| l.looked(&look(t + i as i64 * 60_000, c)));
        let hour = l.last_day().last().copied().flatten().unwrap();
        assert!(hour.heat.is_some_and(|c| (60.0..80.0).contains(&c)) && hour.hottest == Some(80.0), "{hour:?}");
        let again: Ledger = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(again, l);
    }

    #[test]
    fn an_hour_is_as_busy_as_the_mean_of_its_looks_and_gaps_stay_empty() {
        let busy = |now_ms, cpu| Look { now_ms, load: Load { cpu, ..Load::default() }, ..Look::default() };
        let l = [(0, 99.0), (MIN, 10.0), (2 * MIN, 30.0), (3 * HOUR_MS, 80.0), (3 * HOUR_MS + MIN, 50.0)]
            .iter()
            .fold(Ledger::default(), |l, (at, cpu)| l.looked(&busy(NOON + at, *cpu)));
        let hours: Vec<Option<f32>> = l.last_day().iter().map(|h| h.map(|h| h.cpu)).collect();
        assert_eq!(hours.len(), 24);
        // The first look, and the first after a gap, have nothing to measure from.
        assert_eq!(hours[20..], [Some(20.0), None, None, Some(50.0)]);
        assert_eq!(l.last_month().last().unwrap().unwrap().cpu, 30.0, "three looks: 10, 30 and 50");
        assert_eq!(l.last_month()[28], None);
    }

    #[test]
    fn an_hour_knows_who_was_busy_in_it() {
        let run = |game, chat| [("Game", vec![proc(1, NOON - MIN, game, 0)]), ("Chat", vec![proc(2, NOON - MIN, chat, 0)])];
        let l = Ledger::default().looked(&look(NOON, &run(100, 100)));
        let l = l.looked(&look(NOON + MIN, &run(5000, 300))).looked(&look(NOON + 2 * MIN, &run(5000, 900)));
        let l = l.looked(&look(NOON + HOUR_MS, &run(5000, 1000))).looked(&look(NOON + HOUR_MS + MIN, &run(5100, 9000)));
        let hour = (NOON) / HOUR_MS;
        let names = |h| l.busiest(h).iter().map(|a| (a.name.clone(), a.used.cpu_ms)).collect::<Vec<_>>();
        assert_eq!(names(hour), [("Game".to_string(), 4900), ("Chat".to_string(), 800)], "what was used before the first look isn't of this hour");
        assert_eq!(names(hour + 1), [("Chat".to_string(), 8000), ("Game".to_string(), 100)], "nor what happened in a gap");
        assert!(names(hour + 2).is_empty());
    }

    #[test]
    fn only_the_busiest_apps_of_an_hour_are_kept() {
        let many = |cpu: u64| (0..40).map(|i| (NAMES[i], vec![proc(i as u32 + 1, NOON - MIN, cpu * (i as u64 + 1), 0)])).collect::<Vec<_>>();
        let l = Ledger::default().looked(&look(NOON, &many(1))).looked(&look(NOON + MIN, &many(10)));
        let l = l.looked(&look(NOON + HOUR_MS, &many(10))).looked(&look(NOON + HOUR_MS + MIN, &many(20)));
        let first = l.busiest(NOON / HOUR_MS);
        assert_eq!((first.len(), first[0].name.as_str()), (TOP, NAMES[39]));
    }

    const NAMES: [&str; 40] = [
        "a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9", "c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9", "d0", "d1",
        "d2", "d3", "d4", "d5", "d6", "d7", "d8", "d9",
    ];

    #[test]
    fn a_file_that_names_apps_it_doesnt_have_is_read_all_the_same() {
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - MIN, 100, 10)])]));
        let text = serde_json::to_string(&l).unwrap().replace(r#"{"0":"#, r#"{"77":"#);
        let l = serde_json::from_str::<Ledger>(&text).unwrap().looked(&look(NOON + MIN, &[]));
        assert!(l.apps().is_empty());
    }

    #[test]
    fn it_comes_back_from_disk_as_it_was() {
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - MIN, 100, 10)])]));
        let text = serde_json::to_string(&l).unwrap();
        assert_eq!(serde_json::from_str::<Ledger>(&text).unwrap(), l);
        assert_eq!(serde_json::from_str::<Ledger>("{}").unwrap(), Ledger::default());
    }
}
