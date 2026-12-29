// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What an app is always to get: its priority, Efficiency mode, and the
//! processors it may run on (kept in `data/rules.json`). Whoever counts in the
//! background gives it to each new process, once: what the user changes on a
//! running one afterwards stays.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::calc::ProcId;
use super::details::{self, Details, Priority};
use super::calc::is_protected;
use super::sys::{ProcReader, exe_path, windows_dir};
use crate::kept;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Rule {
    /// The program's path in small letters.
    pub program: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    #[serde(default)]
    pub efficient: bool,
    /// A bit for each processor. None: all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cores: Option<usize>,
}

impl Rule {
    /// That it stays as this process is now.
    pub fn of(program: &str, d: &Details) -> Rule {
        Rule { program: program.to_lowercase(), priority: d.priority.filter(|_| !d.efficient), efficient: d.efficient, cores: d.cores.filter(|(own, all)| own != all).map(|c| c.0) }
    }

    /// Gives a process what this says. `before`: the rule there was until now,
    /// whose doings end where this one says nothing.
    fn give(&self, id: ProcId, before: Option<&Rule>) {
        let mut wrong = Vec::new();
        if before.is_some_and(|b| b.efficient) && !self.efficient {
            wrong.extend(details::set_efficient(id, false).err());
        }
        if before.is_some_and(|b| b.cores.is_some()) && self.cores.is_none()
            && let Some((_, all)) = details::read(id.pid).cores
        {
            wrong.extend(details::set_cores(id, all).err());
        }
        if let Some(cores) = self.cores {
            // Only processors this PC has: another one may have had more.
            match details::read(id.pid).cores.map(|(_, all)| all & cores) {
                Some(0) | None => {}
                Some(own) => wrong.extend(details::set_cores(id, own).err()),
            }
        }
        if self.efficient {
            wrong.extend(details::set_efficient(id, true).err());
        } else if let Some(p) = self.priority {
            wrong.extend(details::set_priority(id, p).err());
        }
        for e in wrong {
            crate::log::debug(&format!("a rule wasn't kept for {}: {e}", id.pid));
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    rules: Vec<Rule>,
}

impl Rules {
    pub fn of(&self, program: &str) -> Option<&Rule> {
        let program = program.to_lowercase();
        self.rules.iter().find(|r| r.program == program)
    }

    pub fn with(&self, rule: Rule) -> Rules {
        Rules { rules: self.without(&rule.program).rules.into_iter().chain([rule]).collect() }
    }

    pub fn without(&self, program: &str) -> Rules {
        let program = program.to_lowercase();
        Rules { rules: self.rules.iter().filter(|r| r.program != program).cloned().collect() }
    }
}

pub fn file() -> PathBuf {
    kept::data_dir().join("rules.json")
}

pub fn load() -> Rules {
    kept::load(&file()).unwrap_or_default()
}

/// Keeps a rule for a program, or no more.
pub fn set(program: &str, rule: Option<Rule>) -> std::io::Result<()> {
    set_in(&file(), program, rule)
}

fn set_in(file: &Path, program: &str, rule: Option<Rule>) -> std::io::Result<()> {
    let rules: Rules = kept::load(file)?;
    kept::save(file, &match rule {
        Some(r) => rules.with(r),
        None => rules.without(program),
    })
}

/// Gives new processes what the rules say.
pub struct Keeper {
    file: PathBuf,
    written: Option<SystemTime>,
    rules: Rules,
    first: bool,
    /// Those that were seen to: a rule is for the start of a process.
    seen: HashSet<ProcId>,
    reader: ProcReader,
    windows_dir: String,
}

impl Keeper {
    pub fn new(file: PathBuf) -> Keeper {
        Keeper { file, first: true, written: None, rules: Rules::default(), seen: HashSet::new(), reader: ProcReader::default(), windows_dir: windows_dir() }
    }

    /// Looks for new processes. Costs next to nothing while there are no rules.
    pub fn look(&mut self) {
        let written = std::fs::metadata(&self.file).and_then(|m| m.modified()).ok();
        let mut before = None;
        if written != self.written
            && let Ok(now) = kept::load::<Rules>(&self.file)
        {
            // The rules as they were: None at the first look, when nobody knows
            // what was changed.
            before = self.written.is_some().then(|| std::mem::take(&mut self.rules));
            (self.rules, self.written) = (now, written);
        }
        if self.rules.rules.is_empty() && before.is_none() {
            // The next one is seen as new, not all that run.
            self.first = false;
            self.seen.clear();
            return;
        }
        let first = std::mem::take(&mut self.first);
        let all = self.reader.read();
        for p in &all {
            let is_new = !self.seen.contains(&p.id);
            if !is_new && before.is_none() {
                continue;
            }
            let Some(path) = exe_path(p.id.pid).filter(|path| !is_protected(&p.image, Some(path), &self.windows_dir)) else { continue };
            let old = before.as_ref().and_then(|b| b.of(&path));
            match self.rules.of(&path) {
                // A new rule, or another one, goes for those that run as well.
                Some(rule) if before.is_some() && old != Some(rule) => rule.give(p.id, old),
                // What runs already had its start with somebody else watching;
                // only at a sign-in it may have come just before us.
                Some(rule) if is_new && (!first || is_young(p.id)) => rule.give(p.id, None),
                _ => {}
            }
        }
        self.seen = all.into_iter().map(|p| p.id).collect();
    }
}

/// Whether a process has started in the last minutes.
fn is_young(id: ProcId) -> bool {
    const YOUNG: u64 = 5 * 60 * 10_000_000;
    let now = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    (u64::from(now.dwHighDateTime) << 32 | u64::from(now.dwLowDateTime)).saturating_sub(id.create_time) < YOUNG
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::os::windows::process::CommandExt;

    struct Ping(std::process::Child);

    impl Ping {
        fn start(exe: &Path) -> Ping {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            Ping(std::process::Command::new(exe).args(["-n", "60", "127.0.0.1"]).creation_flags(CREATE_NO_WINDOW).stdout(std::process::Stdio::null()).spawn().unwrap())
        }
        fn now(&self) -> Details {
            details::read(self.0.id())
        }
        fn id(&self) -> ProcId {
            ProcReader::default().read().into_iter().find(|p| p.id.pid == self.0.id()).unwrap().id
        }
    }

    impl Drop for Ping {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn a_rule_is_kept_for_each_new_process_and_not_again_for_the_same() {
        // A program of its own, so no other ping on this PC is touched.
        let dir = TestDir::new("rules");
        let exe = dir.0.join("Ruled ping.exe");
        std::fs::copy(PathBuf::from(crate::taskmgr::sys::windows_dir()).join(r"System32\PING.EXE"), &exe).unwrap();
        let (file, program) = (dir.0.join("rules.json"), exe.display().to_string());
        let mut keeper = Keeper::new(file.clone());
        let first = Ping::start(&exe);
        keeper.look();
        assert_eq!(first.now().priority, Some(Priority::Normal), "there is no rule yet");
        let (_, all) = first.now().cores.unwrap();
        let rule = Rule { program: program.to_lowercase(), priority: Some(Priority::Below), efficient: false, cores: Some(1) };
        set_in(&file, &program, Some(rule)).unwrap();
        keeper.look();
        assert_eq!((first.now().priority, first.now().cores), (Some(Priority::Below), Some((1, all))), "a new rule goes for those that run");
        details::set_priority(first.id(), Priority::Above).unwrap();
        let second = Ping::start(&exe);
        keeper.look();
        assert_eq!((first.now().priority, second.now().priority), (Some(Priority::Above), Some(Priority::Below)), "what was changed by hand stays");
        // Efficiency mode that is switched off again ends for all of them.
        let slow = Rule { program: program.to_lowercase(), priority: None, efficient: true, cores: None };
        set_in(&file, &program, Some(slow.clone())).unwrap();
        keeper.look();
        assert_eq!((first.now().efficient, second.now().efficient, second.now().cores), (true, true, Some((all, all))));
        set_in(&file, &program, Some(Rule { efficient: false, ..slow })).unwrap();
        keeper.look();
        assert!(!first.now().efficient && !second.now().efficient);
        // Another one that takes over leaves alone what was changed by hand.
        set_in(&file, &program, Some(Rule { program: program.to_lowercase(), priority: Some(Priority::Below), efficient: false, cores: None })).unwrap();
        keeper.look();
        details::set_priority(first.id(), Priority::Above).unwrap();
        keeper.look();
        assert_eq!(first.now().priority, Some(Priority::Above));
        set_in(&file, &program, None).unwrap();
        let third = Ping::start(&exe);
        keeper.look();
        assert_eq!(third.now().priority, Some(Priority::Normal));
    }

    #[test]
    fn a_rule_says_how_a_process_is_now() {
        let d = Details { priority: Some(Priority::High), cores: Some((3, 15)), ..Details::default() };
        assert_eq!(Rule::of(r"C:\A.exe", &d), Rule { program: r"c:\a.exe".into(), priority: Some(Priority::High), efficient: false, cores: Some(3) });
        let slow = Details { priority: Some(Priority::Idle), efficient: true, cores: Some((15, 15)), ..Details::default() };
        assert_eq!(Rule::of("a", &slow), Rule { program: "a".into(), priority: None, efficient: true, cores: None });
        let rules = Rules::default().with(Rule::of(r"C:\A.exe", &d)).with(Rule::of(r"c:\a.EXE", &slow));
        assert_eq!((rules.rules.len(), rules.of(r"C:\a.exe").map(|r| r.efficient), rules.without(r"C:\A.EXE").rules.len()), (1, Some(true), 0));
    }
}
