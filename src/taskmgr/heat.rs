// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! How warm the PC is (pure): every sensor that can be read without a driver,
//! with the coolest and the warmest it was since the window opened.

use std::collections::HashMap;

use super::history::History;
use super::parts::{Card, CardNow, Part};
use super::sampler::Totals;
use super::view::Metric;

/// What a drive says about its warmth.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct DriveHeat {
    pub number: u32,
    pub celsius: Option<f32>,
    /// The warmest of its further sensors.
    pub spot: Option<f32>,
    /// From here on it slows itself down.
    pub limit: Option<f32>,
}

/// One sensor, and what it says now.
#[derive(Clone, PartialEq, Debug)]
pub struct Sensor {
    /// Tells it from the others.
    pub key: String,
    pub part: Option<Part>,
    /// Beside the part's name, or its own.
    pub name: String,
    pub what: String,
    /// None: it isn't asked, so that it can go on sleeping, or it has none.
    pub celsius: Option<f32>,
    /// It is in the processor and has no sensor that can be read.
    pub inside: bool,
    pub limit: Option<f32>,
}

/// How a temperature is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Level {
    Fine,
    Warm,
    Hot,
}

/// What is taken for the limit of what doesn't tell one: most processors slow
/// down at 95 to 105 °C.
const USUAL_LIMIT: f32 = 100.0;
const WARM: f32 = 0.82;
const HOT: f32 = 0.95;
/// A card with this much memory of its own is one that can sleep.
const OWN_CARD: u64 = 512 << 20;

impl Level {
    /// `limit`: where it gets too hot, if it tells.
    pub fn of(celsius: f32, limit: Option<f32>) -> Level {
        match share(celsius, limit) {
            s if s >= HOT => Level::Hot,
            s if s >= WARM => Level::Warm,
            _ => Level::Fine,
        }
    }
}

fn share(celsius: f32, limit: Option<f32>) -> f32 {
    (celsius / limit.unwrap_or(USUAL_LIMIT)).clamp(0.0, 1.0)
}

impl Sensor {
    /// How near it is to where it gets too hot, 0 to 1.
    pub fn share(&self, celsius: f32) -> f32 {
        share(celsius, self.limit)
    }

    pub fn level(&self) -> Option<Level> {
        self.celsius.map(|c| Level::of(c, self.limit))
    }
}

/// What a sensor has said since the window opened.
#[derive(Clone, Debug)]
pub struct Track {
    /// The last minute.
    pub line: History,
    pub low: f32,
    pub high: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Heat {
    tracks: HashMap<String, Track>,
    /// The sensor whose graph is shown. None: the first.
    pub chosen: Option<String>,
    /// What the drives said last; they are asked only while somebody looks.
    pub drives: Vec<DriveHeat>,
}

impl Heat {
    pub fn track(&self, key: &str) -> Option<&Track> {
        self.tracks.get(key)
    }

    /// With what all of them say now, once a second. One that stopped saying
    /// something begins a new line when it is back.
    pub fn with(&self, sensors: &[Sensor]) -> Heat {
        let mut tracks = self.tracks.clone();
        for s in sensors {
            let was = tracks.get(&s.key);
            let now = match (was, s.celsius) {
                (Some(t), Some(c)) => Track { line: t.line.with(c), low: t.low.min(c), high: t.high.max(c) },
                (None, Some(c)) => Track { line: History::default().with(c), low: c, high: c },
                (Some(t), None) => Track { line: History::default(), ..t.clone() },
                (None, None) => continue,
            };
            tracks.insert(s.key.clone(), now);
        }
        Heat { tracks, ..self.clone() }
    }
}

/// Whether a card is a part of the processor: those of Intel and AMD that have
/// next to no memory of their own.
fn is_inside(card: &Card) -> bool {
    const INTEL: u32 = 0x8086;
    const AMD: u32 = 0x1002;
    !card.npu && card.own < OWN_CARD && [INTEL, AMD].contains(&card.vendor)
}

/// A processor's name without the signs of its maker's lawyers.
fn plain(cpu: &str) -> String {
    ["(R)", "(TM)", " CPU"].iter().fold(cpu.to_string(), |n, sign| n.replace(sign, "")).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// All sensors, in the order they are shown. `cpu` and `cards` say what they are.
pub fn sensors(t: &Totals, cpu: &str, cards: &[Card], heat: &Heat) -> Vec<Sensor> {
    let zones = t.zones.iter().map(|(name, celsius)| {
        let own = name.rsplit(['\\', '.']).next().unwrap_or(name).to_uppercase();
        // The only one there is follows the processor within a second.
        let (name_of, what) = if t.zones.len() > 1 { (format!("Inside the PC, {own}"), "The PC's own sensor".into()) } else { ("Processor".into(), plain(cpu)) };
        Sensor { key: format!("zone {name}"), part: None, name: name_of, what, celsius: Some(*celsius), inside: false, limit: None }
    });
    let drives = heat.drives.iter().flat_map(|d| {
        let part = Some(Part { kind: Metric::Disk, id: d.number.into() });
        let whole = Sensor { key: format!("disk {}", d.number), part, name: String::new(), what: String::new(), celsius: d.celsius, inside: false, limit: d.limit };
        // The limit is for the whole drive; a chip in it may be warmer.
        let spot = d.spot.map(|c| Sensor { key: format!("spot {}", d.number), part, name: "warmest spot".into(), what: "Its hottest sensor".into(), celsius: Some(c), inside: false, limit: None });
        [Some(whole), spot].into_iter().flatten()
    });
    let all_cards = t.cards.iter().filter_map(|now: &CardNow| {
        let card = cards.iter().find(|c| c.part() == now.part)?;
        let key = format!("card {}", now.part.id);
        let tells = now.sensors.celsius.is_some() || heat.tracks.contains_key(&key) || card.own >= OWN_CARD;
        let inside = !tells && is_inside(card);
        ((tells || inside) && !card.npu).then(|| Sensor { key, part: Some(now.part), name: String::new(), what: plain(&card.name), celsius: now.sensors.celsius.map(|c| c as f32), inside, limit: now.sensors.limit.map(|c| c as f32) })
    });
    zones.chain(all_cards).chain(drives).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskmgr::parts::Sensors;

    fn totals(zone: f32, card: Option<u32>) -> Totals {
        let of = |id, sensors| CardNow { part: Part { kind: Metric::Gpu, id }, sensors, ..CardNow::default() };
        Totals { zones: vec![(r"\_TZ.THRM".into(), zone)], cards: vec![of(7, Sensors::default()), of(8, Sensors { celsius: card, limit: card.map(|_| 105), ..Sensors::default() })], ..Totals::default() }
    }

    fn cards() -> Vec<Card> {
        vec![Card { luid: (7, 0), name: "Intel(R) UHD Graphics".into(), own: 128 << 20, vendor: 0x8086, ..Card::default() }, Card { luid: (8, 0), name: "Own".into(), own: 6 << 30, ..Card::default() }]
    }

    fn drives() -> Heat {
        Heat { drives: vec![DriveHeat { number: 0, celsius: Some(33.0), spot: Some(43.0), limit: Some(81.0) }, DriveHeat { number: 1, celsius: None, ..DriveHeat::default() }], ..Heat::default() }
    }

    #[test]
    fn every_sensor_is_in_the_list_and_what_tells_nothing_is_not() {
        let all = sensors(&totals(64.0, Some(51)), "12th Gen Intel(R) Core(TM) i7-1", &cards(), &drives());
        assert_eq!((all[0].what.as_str(), all[1].what.as_str(), all[1].inside, all[2].inside), ("12th Gen Intel Core i7-1", "Intel UHD Graphics", true, false));
        let seen: Vec<_> = all.iter().map(|s| (s.key.as_str(), s.name.as_str(), s.celsius, s.limit)).collect();
        assert_eq!(seen, [(r"zone \_TZ.THRM", "Processor", Some(64.0), None), ("card 7", "", None, None), ("card 8", "", Some(51.0), Some(105.0)), ("disk 0", "", Some(33.0), Some(81.0)), ("spot 0", "warmest spot", Some(43.0), None), ("disk 1", "", None, None)]);
        let mut two = totals(64.0, None);
        two.zones.push((r"\_TZ.CPUZ".into(), 50.0));
        let all = sensors(&two, "12th Gen Intel(R) Core(TM) i7-1", &cards(), &Heat::default());
        assert_eq!(all.iter().map(|s| (s.name.as_str(), s.celsius)).collect::<Vec<_>>(), [("Inside the PC, THRM", Some(64.0)), ("Inside the PC, CPUZ", Some(50.0)), ("", None), ("", None)], "the card sleeps");
    }

    #[test]
    fn the_coolest_and_the_warmest_are_kept_also_while_it_sleeps() {
        let look = |h: &Heat, zone, card| h.with(&sensors(&totals(zone, card), "12th Gen Intel(R) Core(TM) i7-1", &cards(), h));
        let h = look(&look(&look(&drives(), 60.0, Some(50)), 80.0, Some(70)), 70.0, None);
        let (zone, card) = (h.track(r"zone \_TZ.THRM").unwrap(), h.track("card 8").unwrap());
        assert_eq!((zone.low, zone.high, zone.line.last()), (60.0, 80.0, 70.0));
        assert_eq!((card.low, card.high, card.line.parts(100.0).len()), (50.0, 70.0, 0));
        // Awake again: its line begins anew.
        assert_eq!(look(&h, 70.0, Some(40)).track("card 8").unwrap().line.parts(100.0), vec![0.4; 60]);
        assert!(h.track("disk 1").is_none());
    }

    #[test]
    fn how_warm_is_too_warm_depends_on_the_limit() {
        let s = |celsius, limit| Sensor { key: String::new(), part: None, name: String::new(), what: String::new(), celsius, inside: false, limit }.level();
        assert_eq!([60.0, 81.0, 82.0, 94.0, 95.0, 120.0].map(|c| Level::of(c, None)), [Level::Fine, Level::Fine, Level::Warm, Level::Warm, Level::Hot, Level::Hot]);
        assert_eq!((s(Some(70.0), Some(81.0)), s(Some(78.0), Some(81.0)), s(Some(70.0), None), s(Some(96.0), None), s(None, None)), (Some(Level::Warm), Some(Level::Hot), Some(Level::Fine), Some(Level::Hot), None));
    }
}
