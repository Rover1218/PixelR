// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Colours for code in the preview (pure). It knows words, texts, numbers and
//! remarks of many languages, but none of them by heart: enough to read it.

/// What a piece of a line is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shade {
    /// A word of the language itself.
    Word,
    Text,
    Number,
    /// A remark.
    Note,
    /// Something that is called, a type, or a name that a value goes by.
    Name,
}

/// Where such a piece begins and how long it is, in UTF-16 as DirectWrite counts.
pub type Piece = (u32, u32, Shade);

/// From the first to the second, over several lines.
type Block = (&'static str, &'static str, Shade);

pub struct Language {
    kind: Kind,
    /// A remark from here to the end of the line.
    notes: &'static [&'static str],
    blocks: &'static [Block],
    /// What a text stands between, on one line.
    quotes: &'static [char],
    /// `'` is only for a single letter.
    letters: bool,
    /// Its words may be written large or small.
    loose: bool,
    words: &'static [&'static str],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Code,
    /// `name: value` or `name = value`, one to a line.
    Keys,
    Json,
    Css,
    Markup,
    Markdown,
}

const SLASHES: Block = ("/*", "*/", Shade::Note);
const PLAIN: Language = Language { kind: Kind::Code, notes: &["//"], blocks: &[SLASHES], quotes: &['"', '\''], letters: false, loose: false, words: &[] };

const RUST: Language = Language {
    quotes: &['"'],
    letters: true,
    words: &["as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while"],
    ..PLAIN
};
const C: Language = Language {
    quotes: &['"'],
    letters: true,
    words: &[
        "abstract", "auto", "async", "await", "base", "bool", "boolean", "break", "byte", "case", "catch", "char", "class", "const", "constexpr", "continue", "default", "delete", "do", "double", "else", "enum", "extends", "extern", "false", "final", "finally", "float", "for", "foreach", "friend", "get",
        "goto", "if", "implements", "import", "in", "inline", "int", "interface", "internal", "is", "long", "namespace", "new", "noexcept", "null", "nullptr", "object", "operator", "out", "override", "package", "private", "protected", "public", "readonly", "record", "ref", "return", "sealed", "set",
        "short", "signed", "sizeof", "static", "string", "struct", "super", "switch", "synchronized", "template", "this", "throw", "throws", "true", "try", "typedef", "typename", "union", "unsigned", "using", "var", "virtual", "void", "volatile", "while", "yield",
    ],
    ..PLAIN
};
const SCRIPT: Language = Language {
    blocks: &[SLASHES, ("`", "`", Shade::Text)],
    words: &[
        "abstract", "any", "as", "async", "await", "boolean", "break", "case", "catch", "class", "const", "continue", "debugger", "declare", "default", "delete", "do", "else", "enum", "export", "extends", "false", "finally", "for", "from", "function", "get", "if", "implements", "import", "in",
        "instanceof", "interface", "keyof", "let", "namespace", "never", "new", "null", "number", "of", "override", "private", "protected", "public", "readonly", "return", "satisfies", "set", "static", "string", "super", "switch", "this", "throw", "true", "try", "type", "typeof", "undefined", "unknown",
        "var", "void", "while", "yield",
    ],
    ..PLAIN
};
/// Go, Swift, Kotlin, Dart, Scala, Gradle, PHP: near enough to each other for this.
const NEWER: Language = Language {
    blocks: &[SLASHES, ("\"\"\"", "\"\"\"", Shade::Text), ("`", "`", Shade::Text)],
    words: &[
        "abstract", "and", "as", "async", "await", "break", "by", "case", "catch", "chan", "class", "companion", "const", "continue", "data", "def", "default", "defer", "do", "echo", "else", "enum", "extends", "extension", "fallthrough", "false", "final", "finally", "for", "foreach", "func", "fun",
        "function", "get", "go", "guard", "if", "implements", "implicit", "import", "in", "init", "interface", "internal", "is", "lateinit", "late", "let", "map", "match", "mixin", "namespace", "new", "nil", "null", "object", "open", "operator", "override", "package", "private", "protected",
        "protocol", "public", "range", "required", "return", "sealed", "select", "self", "set", "static", "struct", "super", "suspend", "switch", "this", "throw", "throws", "trait", "true", "try", "type", "typealias", "use", "val", "var", "void", "when", "where", "while", "with", "yield",
    ],
    ..PLAIN
};
const PYTHON: Language = Language {
    notes: &["#"],
    blocks: &[("\"\"\"", "\"\"\"", Shade::Text), ("'''", "'''", Shade::Text)],
    words: &["and", "as", "assert", "async", "await", "break", "case", "class", "continue", "def", "del", "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "match", "None", "nonlocal", "not", "or", "pass", "raise", "return", "self", "True", "try", "while", "with", "yield"],
    ..PLAIN
};
const SHELL: Language = Language {
    notes: &["#"],
    blocks: &[],
    words: &[
        "alias", "begin", "break", "case", "class", "continue", "def", "do", "done", "echo", "elif", "else", "elsif", "end", "endif", "esac", "eval", "exec", "exit", "export", "false", "fi", "for", "foreach", "function", "if", "ifdef", "ifeq", "ifneq", "import", "in", "include", "let", "library", "local",
        "module", "my", "nil", "NULL", "next", "read", "repeat", "require", "return", "set", "shift", "sub", "source", "then", "true", "TRUE", "FALSE", "unless", "unset", "until", "use", "while", "yield", "ARG", "ADD", "CMD", "COPY", "ENTRYPOINT", "ENV", "EXPOSE", "FROM", "LABEL", "RUN", "USER", "VOLUME", "WORKDIR",
    ],
    ..PLAIN
};
const POWERSHELL: Language = Language {
    notes: &["#"],
    blocks: &[("<#", "#>", Shade::Note)],
    loose: true,
    words: &["begin", "break", "catch", "class", "continue", "do", "else", "elseif", "end", "enum", "exit", "filter", "finally", "for", "foreach", "function", "if", "in", "param", "process", "return", "switch", "throw", "trap", "try", "until", "using", "while"],
    ..PLAIN
};
const BATCH: Language = Language {
    notes: &["::", "rem "],
    blocks: &[],
    quotes: &['"'],
    loose: true,
    words: &["call", "cd", "cls", "copy", "defined", "del", "do", "echo", "else", "endlocal", "errorlevel", "exist", "exit", "for", "goto", "if", "in", "mkdir", "move", "not", "off", "on", "pause", "popd", "pushd", "rmdir", "set", "setlocal", "shift", "start"],
    ..PLAIN
};
const SQL: Language = Language {
    notes: &["--"],
    loose: true,
    words: &[
        "add", "all", "alter", "and", "as", "asc", "begin", "between", "by", "case", "column", "commit", "constraint", "create", "database", "default", "delete", "desc", "distinct", "drop", "else", "end", "exists", "false", "foreign", "from", "full", "group", "having", "if", "in", "index", "inner", "insert",
        "into", "is", "join", "key", "left", "like", "limit", "not", "null", "offset", "on", "or", "order", "outer", "primary", "references", "returning", "right", "rollback", "select", "set", "table", "then", "true", "union", "unique", "update", "values", "view", "when", "where", "with",
    ],
    ..PLAIN
};
const LUA: Language = Language {
    notes: &["--"],
    blocks: &[("--[[", "]]", Shade::Note), ("[[", "]]", Shade::Text)],
    words: &["and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in", "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while"],
    ..PLAIN
};
const KEYS: Language = Language { kind: Kind::Keys, notes: &["#", ";"], blocks: &[("\"\"\"", "\"\"\"", Shade::Text)], words: &["true", "false", "null", "yes", "no"], ..PLAIN };
const JSON: Language = Language { kind: Kind::Json, quotes: &['"'], words: &["true", "false", "null"], ..PLAIN };
const CSS: Language = Language { kind: Kind::Css, notes: &[], words: &["!important", "@media", "@import", "@keyframes", "@font-face", "@supports", "@layer", "@use", "@mixin", "@include"], ..PLAIN };
const MARKUP: Language = Language { kind: Kind::Markup, notes: &[], blocks: &[("<!--", "-->", Shade::Note), ("<![CDATA[", "]]>", Shade::Text)], ..PLAIN };
const MARKDOWN: Language = Language { kind: Kind::Markdown, notes: &[], blocks: &[("```", "```", Shade::Text), ("<!--", "-->", Shade::Note)], quotes: &['`'], ..PLAIN };

/// The language of a file, by its name. None: it is plain text.
pub fn language(name: &str) -> Option<&'static Language> {
    let name = name.to_lowercase();
    match name.as_str() {
        "makefile" | "dockerfile" | "cmakelists.txt" | "gemfile" | "rakefile" | ".gitignore" | ".bashrc" | ".zshrc" | ".profile" => return Some(&SHELL),
        ".editorconfig" | ".gitconfig" | ".env" => return Some(&KEYS),
        _ => {}
    }
    Some(match name.rsplit_once('.')?.1 {
        "rs" => &RUST,
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hxx" | "cs" | "java" | "m" | "mm" | "glsl" | "hlsl" | "vert" | "frag" | "ino" | "d" => &C,
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx" => &SCRIPT,
        "go" | "swift" | "kt" | "kts" | "dart" | "scala" | "gradle" | "groovy" | "php" | "zig" => &NEWER,
        "py" | "pyw" | "pyi" => &PYTHON,
        "sh" | "bash" | "zsh" | "fish" | "rb" | "pl" | "pm" | "r" | "cmake" | "mk" | "tcl" | "ex" | "exs" => &SHELL,
        "ps1" | "psm1" | "psd1" => &POWERSHELL,
        "bat" | "cmd" => &BATCH,
        "sql" => &SQL,
        "lua" => &LUA,
        "toml" | "yml" | "yaml" | "ini" | "cfg" | "conf" | "properties" | "inf" | "reg" | "desktop" | "service" => &KEYS,
        "json" | "jsonc" | "json5" | "webmanifest" | "geojson" => &JSON,
        "css" | "scss" | "less" | "sass" => &CSS,
        "html" | "htm" | "xhtml" | "xml" | "svg" | "vue" | "svelte" | "xaml" | "axaml" | "csproj" | "vcxproj" | "props" | "targets" | "plist" | "rss" | "resx" | "manifest" => &MARKUP,
        "md" | "markdown" | "mdx" => &MARKDOWN,
        _ => return None,
    })
}

/// What goes on from one line to the next.
#[derive(Default)]
struct Open {
    /// What is waited for, and what all until there is.
    until: Option<(&'static str, Shade)>,
    in_tag: bool,
}

/// The pieces of each line that have a colour.
pub fn paint(lines: &[String], l: &Language) -> Vec<Vec<Piece>> {
    let mut open = Open::default();
    lines.iter().map(|line| Line::new(line).paint(l, &mut open)).collect()
}

struct Line {
    all: Vec<char>,
    /// Where each letter begins as DirectWrite counts, and the end.
    at: Vec<u32>,
    pieces: Vec<Piece>,
}

impl Line {
    fn new(line: &str) -> Line {
        let all: Vec<char> = line.chars().collect();
        let at = std::iter::once(0).chain(all.iter().scan(0, |n, c| {
            *n += c.len_utf16() as u32;
            Some(*n)
        }));
        let at = at.collect();
        Line { all, at, pieces: Vec::new() }
    }

    fn get(&self, i: usize) -> char {
        self.all.get(i).copied().unwrap_or('\0')
    }

    fn is_at(&self, i: usize, what: &str, loose: bool) -> bool {
        what.chars().enumerate().all(|(n, c)| if loose { self.get(i + n).eq_ignore_ascii_case(&c) } else { self.get(i + n) == c })
    }

    fn push(&mut self, from: usize, to: usize, shade: Shade) {
        if to > from {
            self.pieces.push((self.at[from], self.at[to] - self.at[from], shade));
        }
    }

    /// To the end of what began on this line or one before. Answers where that is.
    fn go_on(&mut self, from: usize, search: usize, (end, shade): (&'static str, Shade), open: &mut Open) -> usize {
        let found = (search..self.all.len()).find(|i| self.is_at(*i, end, false));
        let to = found.map_or(self.all.len(), |i| i + end.chars().count());
        open.until = if found.is_some() { None } else { Some((end, shade)) };
        self.push(from, to, shade);
        to
    }

    /// Behind the text that begins at `i`; None: it doesn't end on this line.
    fn end_of_text(&self, i: usize) -> Option<usize> {
        let quote = self.get(i);
        let mut j = i + 1;
        while j < self.all.len() {
            match self.get(j) {
                '\\' => j += 1,
                c if c == quote => return Some(j + 1),
                _ => {}
            }
            j += 1;
        }
        None
    }

    fn end_of_number(&self, i: usize) -> usize {
        let is_hex = self.is_at(i, "0x", true);
        let mut j = i;
        loop {
            let (c, next) = (self.get(j), self.get(j + 1));
            let power = matches!(c, '+' | '-') && j > i && !is_hex && matches!(self.get(j - 1), 'e' | 'E') && next.is_ascii_digit();
            if !(c.is_ascii_alphanumeric() || c == '_' || (c == '.' && next.is_ascii_digit()) || power || (c == '%' && j > i)) {
                return j;
            }
            j += 1;
        }
    }

    /// The next letter that is no room.
    fn after(&self, i: usize) -> char {
        self.all[i.min(self.all.len())..].iter().copied().find(|c| !c.is_whitespace()).unwrap_or('\0')
    }

    fn paint(mut self, l: &Language, open: &mut Open) -> Vec<Piece> {
        let mut i = 0;
        if let Some(until) = open.until {
            i = self.go_on(0, 0, until, open);
        } else if l.kind == Kind::Markdown && self.get(0) == '#' {
            self.push(0, self.all.len(), Shade::Word);
            return self.pieces;
        }
        // Whether only a name can come: nothing but a dash was before it.
        let mut first = i == 0;
        while i < self.all.len() {
            let c = self.get(i);
            if c.is_whitespace() || (first && c == '-') {
                i += 1;
                continue;
            }
            let is_first = std::mem::take(&mut first);
            if let Some((begin, end, shade)) = l.blocks.iter().copied().find(|b| self.is_at(i, b.0, false)) {
                i = self.go_on(i, i + begin.chars().count(), (end, shade), open);
                continue;
            }
            // Part of a word it is something else: `$#`, `a#b`.
            let alone = i == 0 || !(self.get(i - 1).is_alphanumeric() || matches!(self.get(i - 1), '$' | '{' | '&'));
            if l.notes.iter().any(|n| self.is_at(i, n, l.loose) && (alone || n.len() > 1)) {
                self.push(i, self.all.len(), Shade::Note);
                break;
            }
            i = match l.kind {
                Kind::Markup if !open.in_tag => self.begin_tag(i, open),
                _ => self.one(i, l, open, is_first),
            };
        }
        self.pieces
    }

    /// Between the tags of a page there is only text.
    fn begin_tag(&mut self, i: usize, open: &mut Open) -> usize {
        let next = self.get(i + 1);
        if self.get(i) != '<' || !(next.is_alphabetic() || matches!(next, '/' | '!' | '?')) {
            return i + 1;
        }
        open.in_tag = true;
        let from = i + 1 + usize::from(!next.is_alphabetic());
        let to = self.end_of_name(from, true);
        self.push(from, to, Shade::Word);
        to
    }

    fn end_of_name(&self, i: usize, dashes: bool) -> usize {
        (i..self.all.len()).find(|j| !(self.get(*j).is_alphanumeric() || matches!(self.get(*j), '_' | '$') || (dashes && matches!(self.get(*j), '-' | ':' | '.')))).unwrap_or(self.all.len())
    }

    /// One thing in the line: a text, a number, a word. Answers what is behind it.
    fn one(&mut self, i: usize, l: &Language, open: &mut Open, first: bool) -> usize {
        let c = self.get(i);
        if l.kind == Kind::Markup && c == '>' {
            open.in_tag = false;
            return i + 1;
        }
        if l.quotes.contains(&c) {
            let Some(to) = self.end_of_text(i) else { return i + 1 };
            let names = matches!(l.kind, Kind::Json | Kind::Keys) && self.after(to) == ':';
            self.push(i, to, if names { Shade::Name } else { Shade::Text });
            return to;
        }
        if c == '\'' && l.letters {
            // `'a` alone is the name of a lifetime.
            let to = self.end_of_text(i).filter(|to| to - i == 3 || self.get(i + 1) == '\\');
            to.into_iter().for_each(|to| self.push(i, to, Shade::Text));
            return to.unwrap_or(i + 1);
        }
        let colour = l.kind == Kind::Css && c == '#' && self.get(i + 1).is_ascii_hexdigit();
        if c.is_ascii_digit() || colour {
            let to = self.end_of_number(i + usize::from(colour));
            self.push(i, to, Shade::Number);
            return to;
        }
        if !(c.is_alphabetic() || matches!(c, '_' | '$' | '@' | '!')) {
            return i + 1;
        }
        let dashes = matches!(l.kind, Kind::Markup) || (matches!(l.kind, Kind::Css | Kind::Keys) && c != '!');
        let mut to = self.end_of_name(i + 1, false);
        // A dash belongs to it, a colon at its end doesn't.
        while dashes && matches!(self.get(to), '-' | '.' | ':') && self.get(to + 1).is_alphanumeric() && (self.get(to) != ':' || l.kind == Kind::Markup) {
            to = self.end_of_name(to + 1, false);
        }
        if let Some(shade) = self.shade_of(i, to, l, first) {
            self.push(i, to, shade);
        }
        to
    }

    fn shade_of(&self, i: usize, to: usize, l: &Language, first: bool) -> Option<Shade> {
        let word: String = self.all[i..to].iter().collect();
        let (next, then) = (self.after(to), self.get(to + 1));
        let is_word = if l.loose { l.words.contains(&word.to_lowercase().as_str()) } else { l.words.contains(&word.as_str()) };
        let is_name = match l.kind {
            Kind::Markup => true,
            Kind::Keys => first && matches!(next, ':' | '='),
            Kind::Css => self.get(to) == ':' && (then.is_whitespace() || then == '\0'),
            Kind::Json | Kind::Markdown => false,
            Kind::Code => {
                let called = self.get(to) == '(' || (self.get(to) == '!' && matches!(then, '(' | '[' | '{'));
                // `Dog` is a type, `DOG` a number that has a name.
                called || (word.chars().next().is_some_and(char::is_uppercase) && word.chars().any(char::is_lowercase))
            }
        };
        match (is_word, is_name) {
            // A name that happens to be such a word: `on:`.
            (true, true) if l.kind == Kind::Keys => Some(Shade::Name),
            (true, _) => Some(Shade::Word),
            (_, true) => Some(Shade::Name),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Shade::*;

    /// The pieces as text, with what they are.
    fn of(name: &str, code: &str) -> Vec<(String, Shade)> {
        let lines: Vec<String> = code.lines().map(String::from).collect();
        let all = paint(&lines, language(name).unwrap_or_else(|| panic!("{name} isn't known")));
        assert_eq!(all.len(), lines.len());
        let text = |line: &str, at: u32, n: u32| String::from_utf16(&line.encode_utf16().skip(at as usize).take(n as usize).collect::<Vec<_>>()).unwrap();
        lines.iter().zip(&all).flat_map(|(l, pieces)| pieces.iter().map(|p| (text(l, p.0, p.1), p.2)).collect::<Vec<_>>()).collect()
    }

    fn has(name: &str, code: &str, want: &[(&str, Shade)]) {
        let all = of(name, code);
        for (text, shade) in want {
            assert!(all.iter().any(|a| a.0 == *text && a.1 == *shade), "{name}: {text:?} isn't {shade:?} in {all:?}");
        }
    }

    #[test]
    fn languages_are_known_by_the_name() {
        for name in ["a.rs", "B.PY", "x.ts", "Program.cs", "style.scss", "index.html", "data.json", "Makefile", "Dockerfile", "run.ps1", "go.mod.go", ".gitignore", "a.sql", "a.toml", "a.yml", "build.gradle", "a.bat", "a.lua"] {
            assert!(language(name).is_some(), "{name}");
        }
        assert!(language("letter.txt").is_none() && language("photo.jpg").is_none() && language("rs").is_none());
    }

    #[test]
    fn words_texts_numbers_and_remarks_are_told_apart() {
        has("a.rs", "fn main() { let x = 0x1F; print(\"let 5\"); } // fn", &[("fn", Word), ("let", Word), ("0x1F", Number), ("\"let 5\"", Text), ("// fn", Note), ("main", Name), ("print", Name)]);
        assert_eq!(of("a.rs", "// fn 5 \"x\""), [("// fn 5 \"x\"".into(), Note)], "nothing in a remark is anything else");
        has("a.py", "def f(a):  # x\n    return 'it''s' + 3.5e3", &[("def", Word), ("# x", Note), ("return", Word), ("3.5e3", Number), ("'it'", Text)]);
        has("a.cs", "public class Dog { string s = \"a\\\"b\"; }", &[("public", Word), ("Dog", Name), ("\"a\\\"b\"", Text)]);
        // Part of a word is no word.
        assert!(!of("a.rs", "letter format5 self_fn").iter().any(|p| p.1 == Word || p.1 == Number));
    }

    #[test]
    fn what_begins_on_one_line_goes_on_until_it_ends() {
        let all = of("a.js", "a /* one\nlet two\nend */ let b = `x\nlet ${1}` + 2");
        assert_eq!(all[..3], [("/* one".into(), Note), ("let two".into(), Note), ("end */".into(), Note)]);
        assert!(all.contains(&("let".into(), Word)) && all.contains(&("`x".into(), Text)) && all.contains(&("let ${1}`".into(), Text)) && all.contains(&("2".into(), Number)));
        has("a.py", "x = \"\"\"doc\nfor\n\"\"\"\nfor y in z:", &[("\"\"\"doc", Text), ("for", Text), ("for", Word)]);
        // Never closed: to the end, and no further than that.
        assert_eq!(of("a.c", "/* a\nb").len(), 2);
    }

    #[test]
    fn data_and_markup_have_names_too() {
        has("a.json", "{ \"name\": \"Tom\", \"age\": 41, \"on\": true }", &[("\"name\"", Name), ("\"Tom\"", Text), ("41", Number), ("true", Word)]);
        has("a.html", "<!-- hi --><a href=\"x.html\">for 5</a>", &[("<!-- hi -->", Note), ("a", Word), ("href", Name), ("\"x.html\"", Text)]);
        assert!(!of("a.html", "<p>for 5 \"x\"</p>").iter().any(|p| p.0.contains('5') || p.0.contains('x')), "between the tags is only text");
        has("a.toml", "[package]\nname = \"x\" # y\nedition = 2024", &[("name", Name), ("\"x\"", Text), ("# y", Note), ("2024", Number)]);
        has("a.yml", "on:\n  push: true", &[("on", Name), ("push", Name), ("true", Word)]);
        has("a.css", ".a { color: #fff; margin: 4px }", &[("color", Name), ("4px", Number)]);
        has("a.md", "# Title\ntext `code` more", &[("# Title", Word), ("`code`", Text)]);
    }

    #[test]
    fn letters_of_all_kinds_are_counted_as_directwrite_does() {
        assert_eq!(of("a.rs", "\"ছবি 😀\" 7"), [("\"ছবি 😀\"".into(), Text), ("7".into(), Number)]);
        let lines = vec!["\"😀\" fn".to_string()];
        assert_eq!(paint(&lines, language("a.rs").unwrap())[0], [(0, 4, Text), (5, 2, Word)]);
    }

    #[test]
    fn a_large_file_takes_no_time() {
        let lines: Vec<String> = (0..4000).map(|i| format!("let value_{i} = call({i}, \"text {i}\"); /* remark */ // the rest of it")).collect();
        let began = std::time::Instant::now();
        assert_eq!(paint(&lines, language("a.rs").unwrap()).len(), 4000);
        assert!(began.elapsed().as_millis() < 1500, "{:?}", began.elapsed());
    }
}
