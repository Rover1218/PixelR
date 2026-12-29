// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What kind of thing a file is, by its ending (pure): for the search, for
//! groups in a folder, and for the colours of the map.

use super::folder::ending;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Genre {
    Folder,
    Picture,
    Video,
    Music,
    Document,
    Archive,
    Program,
    Other,
}

const PICTURES: &[&str] = &["jpg", "jpeg", "jfif", "png", "bmp", "gif", "tif", "tiff", "webp", "heic", "heif", "avif", "ico", "jxr", "svg", "psd", "raw", "dng", "cr2", "cr3", "nef", "arw", "orf", "rw2", "ai", "xcf"];
const VIDEOS: &[&str] = &["mp4", "mkv", "mov", "avi", "wmv", "webm", "m4v", "mpg", "mpeg", "m2ts", "mts", "3gp", "flv", "vob", "ogv"];
const MUSIC: &[&str] = &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma", "mid", "midi", "aiff", "ape", "amr"];
const DOCUMENTS: &[&str] = &["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "rtf", "odt", "ods", "odp", "csv", "epub", "mobi", "xps", "tex", "one", "pages", "html", "htm"];
const ARCHIVES: &[&str] = &["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "tzst", "lz4", "cab", "iso", "img", "vhd", "vhdx", "wim", "arj", "lzh", "001"];
const PROGRAMS: &[&str] = &["exe", "msi", "msix", "appx", "appxbundle", "msixbundle", "bat", "cmd", "ps1", "com", "scr", "dll", "sys", "lnk", "jar", "apk"];

impl Genre {
    pub const ALL: [Genre; 8] = [Genre::Folder, Genre::Picture, Genre::Video, Genre::Music, Genre::Document, Genre::Archive, Genre::Program, Genre::Other];

    pub fn of(name: &str, is_dir: bool) -> Genre {
        if is_dir { Genre::Folder } else { Genre::of_ending(ending(name).to_ascii_lowercase().as_bytes()) }
    }

    /// `end`: in small letters, without its dot.
    pub fn of_ending(end: &[u8]) -> Genre {
        let Ok(end) = std::str::from_utf8(end) else { return Genre::Other };
        [(Genre::Picture, PICTURES), (Genre::Video, VIDEOS), (Genre::Music, MUSIC), (Genre::Document, DOCUMENTS), (Genre::Archive, ARCHIVES), (Genre::Program, PROGRAMS)].into_iter().find(|(_, all)| all.contains(&end)).map_or(Genre::Other, |g| g.0)
    }

    /// As people call several of them.
    pub fn words(self) -> &'static str {
        match self {
            Genre::Folder => "Folders",
            Genre::Picture => "Pictures",
            Genre::Video => "Videos",
            Genre::Music => "Music",
            Genre::Document => "Documents",
            Genre::Archive => "Archives",
            Genre::Program => "Programs",
            Genre::Other => "Other files",
        }
    }

    /// By what people may type for it.
    pub fn named(word: &str) -> Option<Genre> {
        Some(match word {
            "folder" | "folders" | "dir" => Genre::Folder,
            "picture" | "pictures" | "image" | "images" | "photo" | "photos" => Genre::Picture,
            "video" | "videos" | "film" | "films" | "movie" | "movies" => Genre::Video,
            "music" | "sound" | "sounds" | "audio" | "song" | "songs" => Genre::Music,
            "document" | "documents" | "doc" | "docs" => Genre::Document,
            "archive" | "archives" => Genre::Archive,
            "program" | "programs" | "app" | "apps" => Genre::Program,
            "other" => Genre::Other,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_known_by_its_ending() {
        let of = |n: &str| Genre::of(n, false);
        assert_eq!((of("a.JPG"), of("b.mkv"), of("c.flac"), of("d.pdf")), (Genre::Picture, Genre::Video, Genre::Music, Genre::Document));
        assert_eq!((of("e.tar.gz"), of("f.exe"), of("g"), of(".zip")), (Genre::Archive, Genre::Program, Genre::Other, Genre::Other));
        assert_eq!(Genre::of("photos.zip", true), Genre::Folder);
    }

    #[test]
    fn no_ending_is_of_two_kinds() {
        let all: Vec<&str> = [PICTURES, VIDEOS, MUSIC, DOCUMENTS, ARCHIVES, PROGRAMS].concat();
        assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), all.len());
        assert!(Genre::ALL.iter().all(|g| *g == Genre::Folder || Genre::named(&g.words().to_lowercase()) == Some(*g) || *g == Genre::Other));
    }
}
