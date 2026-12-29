// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What was open when the explorer's window closed, for the next time.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::view::{Files, Place};
use crate::taskmgr::view::View;

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Remembered {
    /// The user wants to begin at Home each time.
    pub off: bool,
    panes: Vec<Pane>,
    /// The right one was in use.
    right: bool,
    hidden: bool,
    preview: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
struct Pane {
    tabs: Vec<Kept>,
    at: usize,
}

/// Home, when there is no path.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    path: Option<PathBuf>,
    /// In an archive: the folder in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    inside: Option<String>,
    /// What people call it, where the path doesn't say.
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
}

impl Kept {
    fn of(place: &Place) -> Kept {
        match place {
            Place::Folder(p) => Kept { path: Some(p.clone()), ..Kept::default() },
            Place::Inside { archive, folder } => Kept { path: Some(archive.clone()), inside: Some(folder.clone()), title: None },
            Place::Far(f) => Kept { path: Some(f.name.clone().into()), inside: None, title: Some(f.title.clone()) },
            // All of a folder isn't looked through again for that.
            Place::Same(p) | Place::Map(p) => Kept { path: Some(p.clone()), ..Kept::default() },
            Place::Server(s) => Kept { path: Some(s.address().into()), ..Kept::default() },
            Place::Home => Kept::default(),
        }
    }

    fn place(self) -> Place {
        match (self.path, self.inside) {
            (Some(archive), Some(folder)) => Place::Inside { archive, folder },
            (Some(path), None) => Place::of(path, self.title.as_deref().unwrap_or_default()),
            (None, _) => Place::Home,
        }
    }
}

impl Pane {
    fn of(f: &Files) -> Pane {
        Pane { tabs: f.tabs.iter().map(|t| Kept::of(&t.place)).collect(), at: f.at }
    }
}

impl Remembered {
    /// What a window has open now. `off` stays as it was.
    pub fn of(v: &View, off: bool) -> Remembered {
        let f = &v.files;
        Remembered { off, panes: [Some(f), v.other.as_ref()].into_iter().flatten().map(Pane::of).collect(), right: v.right, hidden: f.hidden, preview: f.preview }
    }

    /// Opens it all again in a new window.
    pub fn open(self, v: &mut View) {
        let mut panes = self.panes.into_iter().filter(|p| !p.tabs.is_empty()).map(|p| (p.tabs.into_iter().map(Kept::place).collect(), p.at));
        if self.off {
            return;
        }
        if let Some((tabs, at)) = panes.next() {
            v.files.open_tabs(tabs, at);
        }
        if let Some((tabs, at)) = panes.next() {
            v.add_pane(tabs, at);
            v.right = self.right;
        }
        for f in std::iter::once(&mut v.files).chain(&mut v.other) {
            (f.hidden, f.preview) = (self.hidden, self.preview);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskmgr::sys::Machine;

    #[test]
    fn a_window_opens_with_what_the_last_one_had() {
        let mut v = View::new(Machine::default());
        let inside = Place::Inside { archive: r"C:\a.zip".into(), folder: "x/y".into() };
        v.files.open_tabs(vec![Place::Home, Place::Folder(r"C:\ছবি".into()), inside.clone()], 1);
        v.add_pane(vec![Place::Folder(r"E:\".into())], 0);
        (v.right, v.files.hidden) = (true, true);
        let text = serde_json::to_string(&Remembered::of(&v, false)).unwrap();
        let open = |text: &str| {
            let mut v = View::new(Machine::default());
            serde_json::from_str::<Remembered>(text).unwrap().open(&mut v);
            v
        };
        let w = open(&text);
        assert_eq!(w.files.tabs.iter().map(|t| t.place.clone()).collect::<Vec<_>>(), [Place::Home, Place::Folder(r"C:\ছবি".into()), inside]);
        assert_eq!((w.files.at, w.right, w.files.hidden, w.other.as_ref().unwrap().tab().place.clone()), (1, true, true, Place::Folder(r"E:\".into())));
        assert!(w.other.unwrap().tab().id >> 32 != w.files.tab().id >> 32, "answers find their pane");
        // Nothing, too little, or not wanted: Home.
        for text in ["{}", r#"{"panes":[{"tabs":[],"at":7}]}"#, &text.replace(r#""off":false"#, r#""off":true"#)] {
            let w = open(text);
            assert_eq!((w.files.tabs.len(), w.files.tab().place.clone(), w.other.is_none()), (1, Place::Home, true), "{text}");
        }
        assert_eq!(open(r#"{"panes":[{"tabs":[{}],"at":7}]}"#).files.at, 0);
    }
}
