// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What PixelR has in Windows' scheduler, each only while a switch in Settings
//! is on, and each to be seen on the Scheduled page:
//!
//! - one that starts right at a sign-in. What stands among the startup apps
//!   comes one after the other, and may be half a minute late.
//! - one that listens to the network with an administrator's rights, without
//!   Windows asking each time. It starts nothing but the copy in Program Files,
//!   and the user may start it but not change it.

use std::path::Path;

use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::core::{Error, Result};

use crate::defaults::SETTLE;
use crate::taskmgr::tasks;
use crate::taskmgr::wire::LISTEN;
use crate::{shell, stand_in};

const FOLDERS: &str = "PixelR folders";
const NETWORK: &str = "PixelR network";

/// A task of ours, for the user who is here.
struct Own<'a> {
    program: &'a Path,
    args: &'a str,
    /// Said beside it in Windows' own list.
    about: &'a str,
    at_sign_in: bool,
    /// With all the rights the user can have.
    raised: bool,
}

impl Own<'_> {
    /// As Windows wants to be told; `sid`: whose it is.
    fn text(&self, sid: &str) -> String {
        let plain = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let program = plain(&self.program.display().to_string());
        let folder = plain(&self.program.parent().unwrap_or(self.program).display().to_string());
        let starts = if self.at_sign_in { format!("<LogonTrigger><Enabled>true</Enabled><UserId>{sid}</UserId></LogonTrigger>") } else { String::new() };
        let level = if self.raised { "HighestAvailable" } else { "LeastPrivilege" };
        // PT0S: it may take as long as it likes.
        format!(
            "<?xml version=\"1.0\"?><Task version=\"1.4\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\
            <RegistrationInfo><Author>PixelR</Author><Description>{}</Description></RegistrationInfo>\
            <Triggers>{starts}</Triggers>\
            <Principals><Principal id=\"Author\"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>{level}</RunLevel></Principal></Principals>\
            <Settings><MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\
            <AllowStartOnDemand>true</AllowStartOnDemand><Enabled>true</Enabled><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>5</Priority></Settings>\
            <Actions Context=\"Author\"><Exec><Command>{program}</Command><Arguments>{}</Arguments><WorkingDirectory>{folder}</WorkingDirectory></Exec></Actions></Task>",
            plain(self.about),
            plain(self.args),
        )
    }
}

/// Who may do what with a task that has more rights: the user may read and start
/// it. Whoever makes one could change it otherwise, and so could any program.
fn rights(sid: &str) -> String {
    format!("O:BAG:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FRFX;;;{sid})")
}

/// Whether a task with more rights can be changed only by an administrator:
/// `said` is what Windows says about who may do what with it.
fn is_guarded(said: &str, sid: &str) -> bool {
    /// FILE_GENERIC_READ and FILE_GENERIC_EXECUTE.
    const READ_AND_START: u32 = 0x0012_00A9;
    // None: more than reading and starting, or something this doesn't know.
    let mask = |rights: &str| match rights.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => rights.as_bytes().chunks(2).try_fold(0, |all, two| match two {
            b"FR" => Some(all | 0x0012_0089),
            b"FX" => Some(all | 0x0012_00A0),
            _ => None,
        }),
    };
    let owned = said.starts_with("O:BA") || said.starts_with("O:SY");
    let Some((_, rules)) = said.split_once("D:") else { return false };
    let mut rules = rules.split('(').skip(1).map(|r| r.trim_end_matches(')').split(';').collect::<Vec<_>>()).peekable();
    // Without any rule everybody may do everything.
    owned && rules.peek().is_some() && rules.all(|r| match r[..] {
        ["D", ..] => true,
        ["A", _, rights, _, _, who] => ["SY", "BA"].contains(&who) || (who == sid && mask(rights).is_some_and(|m| m & !READ_AND_START == 0)),
        _ => false,
    })
}

/// Each user of this PC has tasks of their own. The number tells apart who has
/// the same name on this PC and in a company.
fn named(what: &str, sid: &str) -> String {
    let number = sid.rsplit('-').next().unwrap_or_default();
    format!("{what} ({} {number})", shell::name_of(sid).unwrap_or_default())
}

fn mine(what: &str) -> Result<(String, String)> {
    let sid = shell::user_sid().ok_or_else(Error::from_thread)?;
    Ok((named(what, &sid), sid))
}

/// Has the taskbar's folder icon seen to from the first second after a sign-in.
pub fn see_to_folders(exe: &Path) -> Result<()> {
    let (name, sid) = mine(FOLDERS)?;
    let about = "Has the folder icon on the taskbar open PixelR. \"Open folders in PixelR\" in PixelR's Settings switches it off.";
    let own = Own { program: exe, args: SETTLE, about, at_sign_in: true, raised: false };
    // The user's, also when this PixelR was started as administrator.
    tasks::register(&name, &own.text(&sid), Some(&format!("D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;{sid})")))
}

/// Whether that is really there: a virus scanner may have taken it along.
pub fn sees_to_folders() -> bool {
    mine(FOLDERS).and_then(|(name, _)| tasks::rights_of(&name)).is_ok()
}

pub fn leave_folders() -> Result<()> {
    tasks::delete(&mine(FOLDERS)?.0)
}

/// As administrator: from now on the network may be listened to without asking.
/// `copy`: the one in Program Files, nothing else. False: the administrator
/// isn't the user who sits here, and that one has no such rights to use.
pub fn allow_network(copy: &Path) -> Result<bool> {
    debug_assert!(stand_in::is_it(copy));
    if !shell::is_the_desktops() {
        return Ok(false);
    }
    let (name, sid) = mine(NETWORK)?;
    let args = format!("{LISTEN} \"$(Arg0)\"");
    let about = "Tells PixelR how much each app sends and receives, only while its Task Manager is open. \"Network speed of each app\" in PixelR's Settings switches it off.";
    let own = Own { program: copy, args: &args, about, at_sign_in: false, raised: true };
    // Any program could have made one of this name before, and would own it.
    tasks::delete(&name)?;
    tasks::register(&name, &own.text(&sid), Some(&rights(&sid)))?;
    let mut said = tasks::rights_of(&name);
    if said.as_ref().is_ok_and(|s| !is_guarded(s, &sid)) {
        // Once more, now that it is there.
        said = tasks::set_rights(&name, &rights(&sid)).and_then(|()| tasks::rights_of(&name));
    }
    if !said.as_ref().is_ok_and(|s| is_guarded(s, &sid)) {
        tasks::delete(&name)?;
        return Err(said.err().unwrap_or_else(|| E_ACCESSDENIED.into()));
    }
    Ok(true)
}

/// As administrator, who may be somebody else than who sits here.
pub fn forbid_network() -> Result<()> {
    if let Some(theirs) = shell::desktop_sid() {
        tasks::delete(&named(NETWORK, &theirs))?;
    }
    tasks::delete(&mine(NETWORK)?.0)
}

/// Whether anybody on this PC still has one that needs the copy in Program Files.
pub fn is_network_allowed() -> bool {
    tasks::all().iter().any(|t| t.name().starts_with(NETWORK))
}

/// Starts the one that listens; it is to answer through this pipe.
pub fn listen(pipe: &str) -> Result<()> {
    tasks::start_with(&mine(NETWORK)?.0, pipe)
}

/// The one that listens, with only the user's own rights; gone when this is.
#[cfg(test)]
pub struct Trial(String);

#[cfg(test)]
impl Trial {
    pub fn new(exe: &Path) -> Trial {
        let name = format!("PixelR test listens {}", std::process::id());
        let sid = shell::user_sid().unwrap();
        let own = Own { program: exe, args: &format!("{LISTEN} \"$(Arg0)\""), about: "A test of PixelR", at_sign_in: false, raised: false };
        tasks::register(&name, &own.text(&sid), None).unwrap();
        Trial(name)
    }

    pub fn start(&self, pipe: &str) -> Result<()> {
        tasks::start_with(&self.0, pipe)
    }
}

#[cfg(test)]
impl Drop for Trial {
    fn drop(&mut self) {
        let _ = tasks::delete(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskmgr::tasks;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    const SID: &str = "S-1-5-21-1-2-3-1001";

    #[test]
    fn a_task_says_who_what_and_with_which_rights() {
        let exe = Path::new(r"C:\Tom & Ann\pixelr.exe");
        let own = Own { program: exe, args: "--settle", about: "a < b", at_sign_in: true, raised: false };
        let text = own.text(SID);
        assert!(text.contains(r"<Command>C:\Tom &amp; Ann\pixelr.exe</Command><Arguments>--settle</Arguments><WorkingDirectory>C:\Tom &amp; Ann</WorkingDirectory>"), "{text}");
        assert!(text.contains("a &lt; b") && text.contains("<RunLevel>LeastPrivilege</RunLevel>"));
        assert!(text.contains(&format!("<LogonTrigger><Enabled>true</Enabled><UserId>{SID}</UserId></LogonTrigger>")), "this user's sign-in, nobody else's");
        // On a laptop without its charger too, and never waiting for quiet times.
        assert!(text.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>") && text.contains("<Priority>5</Priority>"));
        let raised = Own { at_sign_in: false, raised: true, ..own }.text(SID);
        assert!(raised.contains("<RunLevel>HighestAvailable</RunLevel>") && !raised.contains("LogonTrigger"));
    }

    #[test]
    fn nobody_but_an_administrator_changes_one_with_more_rights() {
        let r = rights(SID);
        assert!(r.starts_with("O:BAG:BAD:P"), "it is the administrators', and nothing is added from the folder: {r}");
        assert_eq!(r.matches(SID).count(), 1);
        assert!(r.contains(&format!("(A;;FRFX;;;{SID})")), "read and start: {r}");
    }

    #[test]
    fn a_task_somebody_else_could_change_is_not_kept() {
        assert!(is_guarded(&rights(SID), SID));
        // As Windows says the same: it lets whoever a task is for read it anyway.
        for good in [
            format!("O:BAD:(A;;FA;;;SY)(A;;FA;;;BA)(A;;0x1200a9;;;{SID})(A;;FR;;;{SID})"),
            format!("O:BAG:BAD:AI(A;ID;FA;;;SY)(A;ID;FA;;;BA)(A;;FXFR;;;{SID})"),
            format!("O:SYD:(D;;FA;;;{SID})(A;;FA;;;SY)"),
        ] {
            assert!(is_guarded(&good, SID), "{good}");
        }
        for bad in [
            // The user's own: whoever has made it may change who can do what.
            format!("O:{SID}G:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FRFX;;;{SID})"),
            format!("O:BAG:BAD:P(A;;FA;;;SY)(A;;FA;;;{SID})"),
            format!("O:BAG:BAD:P(A;;FA;;;SY)(A;;FRFX;;;{SID})(A;;0x1f019f;;;{SID})"),
            // Everybody, and all users.
            "O:BAG:BAD:P(A;;FA;;;SY)(A;;FA;;;WD)".into(),
            "O:BAG:BAD:P(A;;FA;;;SY)(A;;FW;;;BU)".into(),
            // More from the folder, or in words this doesn't know.
            format!("O:BAG:BAD:AI(A;ID;FA;;;SY)(A;;FRFX;;;{SID})(A;ID;FA;;;{SID})"),
            format!("O:BAG:BAD:(A;;FRWD;;;{SID})"),
            "O:BAG:BA".into(),
            String::new(),
        ] {
            assert!(!is_guarded(&bad, SID), "{bad}");
        }
    }

    #[test]
    fn everybody_has_a_task_of_their_own() {
        let me = shell::user_sid().unwrap();
        let name = named(FOLDERS, &me);
        assert!(name.starts_with("PixelR folders (") && name.ends_with(&format!(" {})", me.rsplit('-').next().unwrap())), "{name}");
        assert_ne!(name, named(FOLDERS, "S-1-5-18"));
    }

    #[test]
    fn windows_takes_a_task_of_ours_and_gives_it_back() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        // One of the test's own, that starts nothing that does anything.
        let name = format!("PixelR test {}", std::process::id());
        let own = Own { program: Path::new(r"C:\Windows\System32\where.exe"), args: "/q nothing", about: "A test of PixelR", at_sign_in: true, raised: false };
        let sid = crate::shell::user_sid().unwrap();
        tasks::register(&name, &own.text(&sid), None).unwrap();
        let there = tasks::all().into_iter().find(|t| t.name() == name);
        tasks::delete(&name).unwrap();
        assert_eq!(there.and_then(|t| t.program).as_deref(), Some(r"C:\Windows\System32\where.exe"));
        assert!(!tasks::all().iter().any(|t| t.name() == name));
        tasks::delete(&name).unwrap();
    }
}
