// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The About page: which version this is and whether there is a newer one, and
//! where to get help, talk about it and support it.

use super::draw::{Hits, draw_logo};
use super::view::{Hit, Page, View};
use crate::defaults::What;
use crate::layout::RectF;
use crate::ui::controls::{self, Look, card, faint, ink};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::update::Status;

const TOP: f32 = 96.0;
const GAP: f32 = 8.0;

/// A place on the internet that is opened in the browser, only by a click.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    Discord,
    Sponsor,
    Project,
    Wiki,
    Report,
    News,
    PixelPerch,
    DeskReplay,
    Licence,
}

impl Link {
    pub fn address(self) -> &'static str {
        match self {
            // The invitation never expires.
            Link::Discord => "https://discord.gg/HwNubv9J5U",
            Link::Sponsor => "https://github.com/sponsors/Rover1218",
            Link::Project => "https://github.com/Rover1218/PixelR",
            Link::Wiki => "https://github.com/Rover1218/PixelR/wiki",
            Link::Report => "https://github.com/Rover1218/PixelR/issues/new/choose",
            Link::News => "https://github.com/Rover1218/PixelR/blob/main/CHANGELOG.md",
            Link::PixelPerch => "https://github.com/Rover1218/PixelPerch",
            Link::DeskReplay => "https://github.com/Rover1218/DeskReplay",
            Link::Licence => "https://github.com/Rover1218/PixelR/blob/main/LICENSE",
        }
    }
}

/// Symbol, name and what it is for.
const LINKS: [(Link, char, &str, &str); 8] = [
    (Link::Discord, '\u{E8F2}', "Talk to us on Discord", "Get help, or tell us your idea"),
    (Link::Sponsor, '\u{EB51}', "Support PixelR", "Sponsor the work on GitHub"),
    (Link::Report, '\u{EBE8}', "Report a problem", "Something doesn't work, or is missing"),
    (Link::Wiki, '\u{E82D}', "How everything works", "The wiki, with all shortcuts"),
    (Link::Project, '\u{E943}', "Project page", "The whole source code, on GitHub"),
    (Link::News, '\u{E789}', "What's new", "What each version brought"),
    (Link::PixelPerch, '\u{E7F4}', "PixelPerch", "A Dynamic Island and a dock for Windows"),
    (Link::DeskReplay, '\u{E714}', "DeskReplay", "Saves the last minutes of your screen"),
];

impl View {
    /// The About page has something for the user to do.
    pub fn has_news(&self) -> bool {
        matches!(self.update, Status::Ready(_) | Status::Placed { .. }) || self.defaults.old_copy
    }

    pub fn draw_about(&self, p: &mut Painter, hits: &mut Hits) {
        const LINES: usize = LINKS.len().div_ceil(2);
        let c = self.content();
        let back = RectF { x: c.x - 4.0, y: 24.0, w: 32.0, h: 32.0 };
        p.round_rect(back, controls::R_CONTROL, controls::line_fill(false, self.ptr.look(back)));
        p.icon('\u{E72B}', back, 14.0, ink());
        hits.push((back, Hit::Page(Page::Settings)));
        let head = RectF { x: c.x + 36.0, w: c.w - 36.0, ..c };
        controls::title(p, head, "About PixelR", self.pages.trouble.as_deref().unwrap_or("Made by Rover1218. Free and open source."));
        // In a low window all of it moves closer.
        let k = ((self.size.1 - TOP - 34.0) / (96.0 + 60.0 + LINES as f32 * 64.0 + 2.0 * GAP)).min(1.0);
        let this = RectF { y: TOP, h: 96.0 * k, ..c };
        self.draw_version(p, this, hits);
        let looks = RectF { y: this.bottom() + GAP * k, h: 60.0 * k, ..c };
        card(p, looks);
        p.round_rect(looks, controls::R_CARD, controls::line_fill(false, self.ptr.look(looks)));
        let left = controls::switch(p, looks.right() - 18.0, looks.y + looks.h / 2.0, self.updates);
        self.two_lines(p, RectF { x: looks.x + 18.0, w: left - looks.x - 34.0, ..looks }, "Look for updates by itself", "Once a day, on GitHub. Nothing is installed without you.");
        hits.push((looks, Hit::Updates(!self.updates)));
        let (w, h) = ((c.w - GAP) / 2.0, 64.0 * k);
        let top = looks.bottom() + GAP * k;
        for (i, (link, glyph, name, what)) in LINKS.into_iter().enumerate() {
            let r = RectF { x: c.x + (i % 2) as f32 * (w + GAP), y: top + (i / 2) as f32 * h, w, h: h - GAP * k };
            card(p, r);
            p.round_rect(r, controls::R_CARD, controls::line_fill(false, self.ptr.look(r)));
            p.icon(glyph, RectF { x: r.x + 14.0, w: 22.0, ..r }, 17.0, p.theme.accent);
            self.two_lines(p, RectF { x: r.x + 48.0, w: r.w - 58.0, ..r }, name, what);
            hits.push((r, Hit::Link(link)));
        }
        let licence = RectF { y: top + LINES as f32 * h, h: 26.0, ..c };
        let st = TextStyle { size: 12.0, color: faint(if self.ptr.look(licence) == Look::Idle { 0x98 } else { 0xE0 }), align: Align::Center, ..TextStyle::default() };
        p.text_fit("Apache License 2.0. If you build something with it, please say that it comes from PixelR.", licence, &st);
        hits.push((licence, Hit::Link(Link::Licence)));
    }

    /// A name, and what it is about below it, in the middle of `r`.
    fn two_lines(&self, p: &mut Painter, r: RectF, name: &str, what: &str) {
        let y = r.y + r.h / 2.0;
        p.text_fit(name, RectF { y: y - 20.0, h: 20.0, ..r }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
        p.text_fit(what, RectF { y, h: 18.0, ..r }, &TextStyle { size: 12.0, color: faint(0xB0), ..TextStyle::default() });
    }

    /// Which version it is, and what became of looking for a newer one.
    fn draw_version(&self, p: &mut Painter, r: RectF, hits: &mut Hits) {
        card(p, r);
        let side = (r.h - 28.0).min(64.0);
        draw_logo(p, RectF { x: r.x + 18.0, y: r.y + (r.h - side) / 2.0, w: side, h: side });
        let (words, button) = match &self.update {
            _ if self.working => ("Installing…".to_string(), None),
            Status::Ready(v) => (format!("Version {} is here", crate::lang::named(v)), Some(("Install and start again", Hit::InstallUpdate))),
            Status::Looking => ("Looking for updates…".into(), None),
            Status::Placed { later: true } => ("The new version is in place. It comes when you open PixelR again.".into(), None),
            Status::Placed { later: false } => ("The new version is in place".into(), Some(("Start it now", Hit::InstallUpdate))),
            // It is put there again the way it came: by switching it on.
            _ if self.defaults.old_copy => ("Its part for administrators is older. Windows asks you once.".into(), Some(("Bring it up to date", Hit::Default(if self.defaults.tasks { What::Tasks } else { What::Network }, true)))),
            Status::Latest => ("You have the newest version".into(), Some(("Look again", Hit::LookForUpdate))),
            Status::Trouble => ("GitHub couldn't be asked. Are you online?".into(), Some(("Look again", Hit::LookForUpdate))),
            Status::Unknown => ("A fast file explorer and task manager".into(), Some(("Look for updates", Hit::LookForUpdate))),
        };
        let mut right = r.right() - 18.0;
        if let Some((label, hit)) = button {
            let b = controls::button(p, &self.ptr, right, r.y + r.h / 2.0, label, false);
            if matches!(hit, Hit::InstallUpdate | Hit::Default(..)) {
                p.round_rect_stroke(b, controls::R_CONTROL, 1.5, p.theme.accent);
            }
            hits.push((b, hit));
            right = b.x;
        }
        let x = r.x + 34.0 + side;
        self.two_lines(p, RectF { x, w: (right - x - 12.0).max(0.0), ..r }, concat!("PixelR ", env!("CARGO_PKG_VERSION")), &words);
    }
}

#[cfg(test)]
mod tests {
    use super::super::draw::tests::{made_up, picture};
    use super::*;
    use crate::taskmgr::view::{Key, Role, Want};

    #[test]
    fn picture_about() {
        for (name, size, light, role, update) in [
            ("about", (1000.0, 700.0), false, Role::Tasks, Status::Latest),
            ("about-ready", (1000.0, 700.0), true, Role::Files, Status::Ready("0.2.0".into())),
            ("about-narrow", (640.0, 440.0), false, Role::Files, Status::Looking),
        ] {
            let mut v = made_up(size);
            v.role = role;
            v.click(Hit::Page(Page::Settings));
            (v.update, v.updates) = (update.clone(), true);
            let hits = picture("settings", &v, false);
            assert!(hits.iter().any(|h| h.1 == Hit::Page(Page::About)), "one gets there from Settings");
            v.click(Hit::Page(Page::About));
            let hits = picture(name, &v, light);
            for (link, ..) in LINKS {
                assert!(hits.iter().any(|h| h.1 == Hit::Link(link)), "{link:?}");
                assert_eq!(v.click(Hit::Link(link)), Want::Browse(link.address()));
            }
            assert!(hits.iter().all(|(r, _)| r.x >= 0.0 && r.right() <= size.0 + 0.5 && r.bottom() <= size.1 + 0.5), "{name}");
            let at = |h: Hit| hits.iter().any(|x| x.1 == h);
            assert!(at(Hit::Updates(false)) && at(Hit::Link(Link::Licence)));
            assert_eq!((at(Hit::LookForUpdate), at(Hit::InstallUpdate)), match update {
                Status::Ready(_) => (false, true),
                Status::Looking => (false, false),
                _ => (true, false),
            });
            v.key(Key::Escape);
            assert_eq!(v.page, Page::Settings, "back to where one came from");
        }
    }

    #[test]
    fn an_update_is_put_in_place_only_when_the_user_says_so() {
        let mut v = made_up((1000.0, 700.0));
        v.click(Hit::Page(Page::About));
        assert_eq!((v.click(Hit::LookForUpdate), v.update.clone()), (Want::LookForUpdate, Status::Looking));
        assert_eq!(v.click(Hit::LookForUpdate), Want::Nothing, "once is enough");
        assert_eq!(v.click(Hit::InstallUpdate), Want::Nothing, "there is none");
        v.update = Status::Ready("0.2.0".into());
        assert_eq!((v.click(Hit::InstallUpdate), v.click(Hit::InstallUpdate)), (Want::InstallUpdate, Want::Nothing));
        assert_eq!((v.click(Hit::Updates(false)), v.click(Hit::Updates(true))), (Want::Updates(false), Want::Updates(true)));
    }

    #[test]
    fn what_is_in_place_already_is_only_started() {
        let mut v = made_up((1000.0, 700.0));
        v.click(Hit::Page(Page::About));
        v.update = Status::Placed { later: false };
        assert!(v.has_news() && picture("about-placed", &v, false).iter().any(|h| h.1 == Hit::InstallUpdate));
        assert_eq!(v.click(Hit::InstallUpdate), Want::InstallUpdate);
        v.working = false;
        // As administrator there is nothing to press.
        v.update = Status::Placed { later: true };
        assert!(!picture("about-later", &v, false).iter().any(|h| h.1 == Hit::InstallUpdate));
        assert_eq!(v.click(Hit::InstallUpdate), Want::Nothing);
    }

    #[test]
    fn an_older_copy_with_more_rights_is_brought_up_to_date() {
        let mut v = made_up((1000.0, 700.0));
        v.click(Hit::Page(Page::About));
        assert!(!v.has_news());
        for (tasks, what) in [(true, What::Tasks), (false, What::Network)] {
            v.defaults = crate::defaults::Defaults { tasks, network: true, old_copy: true, ..Default::default() };
            let go = Hit::Default(what, true);
            assert!(v.has_news() && picture("about-old-copy", &v, false).iter().any(|h| h.1 == go));
            assert_eq!(v.click(go), Want::Default(what, true));
        }
        // First the newer version, then that.
        v.update = Status::Ready("0.2.0".into());
        assert!(picture("about-ready-old-copy", &v, false).iter().any(|h| h.1 == Hit::InstallUpdate));
    }

    #[test]
    fn every_link_is_one_of_ours() {
        for (link, ..) in LINKS {
            let a = link.address();
            assert!(a.starts_with("https://github.com/Rover1218/") || a.starts_with("https://github.com/sponsors/Rover1218") || a.starts_with("https://discord.gg/"), "{a}");
        }
    }
}
