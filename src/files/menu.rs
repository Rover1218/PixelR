// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The explorer's right-click menu in groups (pure): what is wanted every day
//! stands in it, and what is wanted now and then one step behind.

use std::path::Path;

use super::folder::ending;
use super::kinds::Genre;
use super::view::Cmd;

/// What stands behind one line of the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// To another folder, or another one of it here.
    To,
    Pack,
    Pictures,
    Send,
    Get,
    Tools,
    Folder,
    Look,
}

impl Part {
    pub fn words(self) -> &'static str {
        match self {
            Part::To => "Copy or move",
            Part::Pack => "Pack",
            Part::Pictures => "Picture",
            Part::Send => "Send",
            Part::Get => "Get files",
            Part::Tools => "Tools",
            Part::Folder => "This folder",
            Part::Look => "How it looks",
        }
    }

    fn of(cmd: Cmd) -> Option<Part> {
        use Cmd::*;
        Some(match cmd {
            CopyTo | MoveTo | CopyOver | MoveOver | Duplicate | Gather => Part::To,
            Pack(_) | PackWith => Part::Pack,
            Turn(_) | OnePdf | Wallpaper | Slides | TextOut | Convert => Part::Pictures,
            Share | SendAway => Part::Send,
            GetNear | GetAway => Part::Get,
            WhoHolds | CopyPath | CopyName | MakeLink | OnDesktop | Checksum | Invert => Part::Tools,
            Terminal | Pin | Map | Doubles | SyncWith => Part::Folder,
            Grid | Preview | Sizes | TwoPanes | Compare | SyncPanes | Hidden => Part::Look,
            _ => return None,
        })
    }
}

/// A line of the menu as it is drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Line {
    Do(Cmd, &'static str),
    /// Leads to what is in this part.
    Open(Part),
    /// Out of it again.
    Back(Part),
}

/// The lines for all that can be done; `open`: only what is in this part.
pub fn lines(all: &[(Cmd, &'static str)], open: Option<Part>) -> Vec<Line> {
    let within = |part: Part| all.iter().filter(move |o| Part::of(o.0) == Some(part));
    // One line alone is no part: it stands for itself.
    let is_part = |part: Part| within(part).nth(1).is_some();
    if let Some(part) = open.filter(|p| is_part(*p)) {
        return std::iter::once(Line::Back(part)).chain(within(part).map(|o| Line::Do(o.0, o.1))).collect();
    }
    let mut lines = Vec::new();
    for (cmd, words) in all {
        let line = match Part::of(*cmd).filter(|p| is_part(*p)) {
            Some(part) => Line::Open(part),
            None => Line::Do(*cmd, words),
        };
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
}

fn ends(path: &Path, with: &[&str]) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    with.iter().any(|e| ending(&name).eq_ignore_ascii_case(e))
}

/// Something Windows can start with more rights.
pub fn is_program(path: &Path) -> bool {
    ends(path, &["exe", "bat", "cmd", "lnk", "msc"])
}

/// What Windows can open like a disc or a drive.
pub fn is_disc(path: &Path) -> bool {
    ends(path, &["iso"])
}

/// Pictures Windows can turn and write again without losing what they are.
pub fn can_turn(path: &Path) -> bool {
    ends(path, &["jpg", "jpeg", "jfif", "png", "bmp", "tif", "tiff"])
}

/// A picture that can be shown.
pub fn is_picture(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Genre::of(&name, false) == Genre::Picture && !ends(path, &["psd", "ai", "xcf", "svg"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::archive::Kind;

    #[test]
    fn what_is_wanted_now_and_then_stands_one_step_behind() {
        let all = [
            (Cmd::Open, "Open"),
            (Cmd::Pack(Kind::Zip), "Pack as ZIP"),
            (Cmd::Pack(Kind::SevenZ), "Pack as 7z"),
            (Cmd::Copy, "Copy"),
            (Cmd::PackWith, "Pack…"),
            (Cmd::Convert, "Convert…"),
            (Cmd::Share, "near"),
            (Cmd::SendAway, "far"),
        ];
        // One of its kind stays where it is.
        assert_eq!(lines(&all, None), [Line::Do(Cmd::Open, "Open"), Line::Open(Part::Pack), Line::Do(Cmd::Copy, "Copy"), Line::Do(Cmd::Convert, "Convert…"), Line::Open(Part::Send)]);
        assert_eq!(lines(&all, Some(Part::Send)), [Line::Back(Part::Send), Line::Do(Cmd::Share, "near"), Line::Do(Cmd::SendAway, "far")]);
        assert_eq!(lines(&all, Some(Part::Pack)).len(), 4);
        // Nothing is in it any more: the whole menu.
        assert_eq!(lines(&all, Some(Part::Tools)), lines(&all, None));
        assert_eq!(lines(&all, Some(Part::Pictures)), lines(&all, None));
    }

    #[test]
    fn what_a_file_is_good_for_is_known_by_its_ending() {
        let p = Path::new;
        assert!(is_program(p(r"C:\a\Setup.EXE")) && is_program(p("run.cmd")) && !is_program(p("exe")) && !is_program(p("a.txt")));
        assert!(is_disc(p("Win.iso")) && !is_disc(p("iso.zip")));
        assert!(can_turn(p("a.JPG")) && can_turn(p("b.png")) && !can_turn(p("c.gif")), "one that moves would stand still");
        assert!(is_picture(p("c.gif")) && is_picture(p("a.heic")) && !is_picture(p("d.psd")) && !is_picture(p("e.mp4")));
    }
}
