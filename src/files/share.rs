// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Files for another device on the same network: a phone or another PC opens an
//! address in its browser, and takes them or sends some here. Only until it is
//! stopped, only these very files, and only for whoever has the address, which
//! can't be guessed.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Shutdown, TcpListener, TcpStream, UdpSocket};
use std::os::windows::io::AsRawSocket;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::System::IO::CancelIoEx;

use super::archive::{self, Progress};
use crate::lang::{named, tr};
use crate::taskmgr::words;

/// What goes on, for whoever has the window open.
#[derive(Clone, PartialEq, Debug)]
pub enum News {
    /// Something is on its way now, see `Way`.
    Begins,
    /// The other device has it.
    Sent(String),
    /// It came from there.
    Came(PathBuf),
    Trouble(String),
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What is on its way this moment, to there or from there.
#[derive(Default)]
pub struct Way {
    now: Mutex<Vec<Passing>>,
    /// How far all of these are together.
    pub progress: Arc<Progress>,
    /// When somebody who has the address was here last.
    last: Mutex<Option<Instant>>,
}

struct Passing {
    number: u64,
    name: String,
    comes: bool,
    /// When a bit of it came or went last.
    moved: Instant,
}

impl Way {
    /// After so long without a bit of it the line is gone, or the phone sleeps.
    const QUIET: Duration = Duration::from_secs(10);

    /// The first that moves, in words. None: nothing does.
    pub fn words(&self) -> Option<String> {
        self.moved_within(Way::QUIET)
    }

    fn moved_within(&self, quiet: Duration) -> Option<String> {
        held(&self.now).iter().find(|p| p.moved.elapsed() < quiet).map(|p| format!("{} {}", if p.comes { "Getting" } else { "Sending" }, named(&p.name)))
    }

    /// One of which only a part has come, and nothing more comes now.
    pub fn half(&self) -> Option<String> {
        held(&self.now).iter().find(|p| p.comes).map(|p| p.name.clone())
    }

    /// Whether somebody is here, or was `within` this time: whoever chooses
    /// photos on a phone is quiet for a while.
    pub fn is_used(&self, within: Duration) -> bool {
        held(&self.now).iter().map(|p| p.moved).chain(*held(&self.last)).any(|t| t.elapsed() < within)
    }

    fn seen(&self) {
        *held(&self.last) = Some(Instant::now());
    }

    /// For a picture of it.
    #[cfg(test)]
    pub fn as_if_on_its_way(self: &Arc<Way>, name: &str, size: u64, done: u64) -> impl Sized + use<> {
        let on = self.begins(name, size, true);
        self.progress.done.store(done, Ordering::Relaxed);
        on
    }

    fn begins(self: &Arc<Way>, name: &str, size: u64, comes: bool) -> OnItsWay {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let mut now = held(&self.now);
        if now.is_empty() {
            // The bar begins anew.
            self.progress.done.store(0, Ordering::Relaxed);
            self.progress.total.store(0, Ordering::Relaxed);
        }
        self.progress.total.fetch_add(size, Ordering::Relaxed);
        now.push(Passing { number, name: name.into(), comes, moved: Instant::now() });
        OnItsWay { way: self.clone(), number }
    }
}

/// One file, as long as it is on its way.
struct OnItsWay {
    way: Arc<Way>,
    number: u64,
}

impl OnItsWay {
    /// Counts a bit of it. True: it had stood still before.
    fn moves(&self, n: usize) -> bool {
        self.way.progress.done.fetch_add(n as u64, Ordering::Relaxed);
        let mut all = held(&self.way.now);
        let Some(p) = all.iter_mut().find(|p| p.number == self.number) else { return false };
        std::mem::replace(&mut p.moved, Instant::now()).elapsed() >= Way::QUIET
    }
}

impl Drop for OnItsWay {
    fn drop(&mut self) {
        held(&self.way.now).retain(|p| p.number != self.number);
        self.way.seen();
    }
}

/// Ends a line, also for a thread that is waiting for something from it: shutting
/// it down is only heard by whoever asks after that.
fn cut(line: &TcpStream) {
    let _ = line.shutdown(Shutdown::Both);
    // SAFETY: the socket is there as long as `line` is.
    unsafe {
        let _ = CancelIoEx(HANDLE(line.as_raw_socket() as *mut _), None);
    }
}

/// Ends when it is dropped.
pub struct Share {
    pub url: String,
    pub way: Arc<Way>,
    stop: Arc<AtomicBool>,
    shop: Weak<Shop>,
    /// Nobody is served any more, and what came only half is gone.
    is_clear: Arc<AtomicBool>,
}

impl Share {
    /// Ends it, and waits a moment until what came only half is gone: for when the
    /// program ends right after.
    pub fn end(self) {
        const LONGEST: Duration = Duration::from_secs(2);
        let (is_clear, until) = (self.is_clear.clone(), Instant::now() + LONGEST);
        drop(self);
        while !is_clear.load(Ordering::Acquire) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Whoever waits for something from there would do so for a while yet.
        if let Some(shop) = self.shop.upgrade() {
            held(&shop.lines).values().for_each(|l| cut(l));
        }
    }
}

const PATIENCE: Duration = Duration::from_secs(30);
/// So many guests at a time.
const GUESTS: usize = 16;
/// More than this nobody sends to ask for a file, and nobody takes longer.
const HEAD: usize = 16 << 10;
const HEAD_TIME: Duration = Duration::from_secs(15);

struct Shop {
    /// Without it nobody gets anything.
    key: String,
    files: Vec<PathBuf>,
    inbox: PathBuf,
    guests: AtomicUsize,
    /// So many lines there were by now.
    count: AtomicU64,
    stop: Arc<AtomicBool>,
    way: Arc<Way>,
    /// Those who are here, by their number: so a line can be cut.
    lines: Mutex<HashMap<u64, Arc<TcpStream>>>,
    /// What comes, and what has come, by the number the other device gave it.
    coming: Mutex<HashMap<String, Piecewise>>,
    is_clear: Arc<AtomicBool>,
    tell: Box<dyn Fn(News) + Send + Sync>,
}

impl Shop {
    fn begins(&self, name: &str, size: u64, comes: bool) -> OnItsWay {
        let on = self.way.begins(name, size, comes);
        (self.tell)(News::Begins);
        on
    }

    fn is_over(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn moves(&self, on: &OnItsWay, n: usize) {
        if on.moves(n) {
            (self.tell)(News::Begins);
        }
    }

    fn next(&self) -> u64 {
        self.count.fetch_add(1, Ordering::Relaxed) + 1
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        // Half a file is of no use, and ours.
        for c in std::mem::take(&mut *held(&self.coming)).into_values() {
            if let Piecewise::Comes(c) = c {
                c.throw_away();
            }
        }
        self.is_clear.store(true, Ordering::Release);
    }
}

/// One line, as long as it is there.
struct Line<'a> {
    shop: &'a Shop,
    number: u64,
}

impl<'a> Line<'a> {
    fn of(shop: &'a Shop, guest: &Arc<TcpStream>, number: u64) -> Line<'a> {
        held(&shop.lines).insert(number, guest.clone());
        Line { shop, number }
    }
}

impl Drop for Line<'_> {
    fn drop(&mut self) {
        held(&self.shop.lines).remove(&self.number);
    }
}

/// A file from the other device.
enum Piecewise {
    Comes(Arc<Coming>),
    /// So long, and it lies in its place.
    Whole(u64),
}

/// It comes in pieces: what a broken line has cut off comes from there on. A
/// phone's Wi-Fi often goes with its screen.
struct Coming {
    name: String,
    half: PathBuf,
    all: u64,
    state: Mutex<Half>,
    /// The line it comes over: one that hangs gives way to a later one, and what an
    /// earlier one still brings isn't taken any more.
    line: Mutex<u64>,
}

struct Half {
    /// None: it is whole, or thrown away.
    file: Option<File>,
    here: u64,
    on: Option<OnItsWay>,
}

impl Coming {
    fn throw_away(&self) {
        let mut half = held(&self.state);
        (half.file, half.on) = (None, None);
        let _ = std::fs::remove_file(&self.half);
    }
}

/// Which piece of which file it is.
#[derive(Default, PartialEq, Debug)]
struct Piece {
    /// None: all of it comes at once, and can't come again.
    id: Option<String>,
    at: u64,
    all: Option<u64>,
}

impl Piece {
    /// `id=5f3a&at=4194304&of=9000000`
    fn read(query: &str) -> Piece {
        let mut p = Piece::default();
        for (name, value) in query.split('&').filter_map(|q| q.split_once('=')) {
            match name {
                "id" => p.id = Some(value.to_string()).filter(|v| (8..=64).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_alphanumeric())),
                "at" => p.at = value.parse().unwrap_or(0),
                "of" => p.all = value.parse().ok(),
                _ => {}
            }
        }
        // Without a number nobody can go on with it.
        if p.id.is_some() && p.all.is_some() { p } else { Piece::default() }
    }
}

/// What became of a piece.
#[derive(PartialEq, Debug)]
enum Taken {
    /// So much of the file is here now.
    Here(u64),
    /// All of it, and it lies there.
    Whole(PathBuf, u64),
    /// The other device is at another place in it: so much is here.
    Elsewhere(u64),
}

/// The address other devices reach this PC by. Nothing is sent for that.
fn own_address() -> Option<IpAddr> {
    // A test opens no door to the network.
    if cfg!(test) {
        return Some(std::net::Ipv4Addr::LOCALHOST.into());
    }
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|a| !a.is_loopback() && !a.is_unspecified())
}

fn random_key() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(|e| io::Error::other(e.message()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Offers these files, and takes others into `inbox`.
pub fn start(files: Vec<PathBuf>, inbox: PathBuf, tell: impl Fn(News) + Send + Sync + 'static) -> io::Result<Share> {
    let ip = own_address().ok_or_else(|| io::Error::other("This PC is in no network."))?;
    start_at(ip, files, inbox, tell)
}

fn start_at(ip: IpAddr, files: Vec<PathBuf>, inbox: PathBuf, tell: impl Fn(News) + Send + Sync + 'static) -> io::Result<Share> {
    // Only this one of the PC's addresses: not one of a virtual network.
    let door = TcpListener::bind((ip, 0))?;
    door.set_nonblocking(true)?;
    let (key, stop, way) = (random_key()?, Arc::new(AtomicBool::new(false)), Arc::new(Way::default()));
    let url = format!("http://{}/{key}/", door.local_addr()?);
    let shop = Arc::new(Shop { key, files, inbox, guests: AtomicUsize::new(0), count: AtomicU64::new(0), stop: stop.clone(), way: way.clone(), lines: Mutex::default(), coming: Mutex::default(), is_clear: Arc::default(), tell: Box::new(tell) });
    let (own, is_clear) = (Arc::downgrade(&shop), shop.is_clear.clone());
    std::thread::Builder::new().name("share".into()).spawn(move || {
        while !shop.stop.load(Ordering::Relaxed) {
            match door.accept() {
                Ok((guest, _)) if shop.guests.load(Ordering::Relaxed) < GUESTS => {
                    shop.guests.fetch_add(1, Ordering::Relaxed);
                    // In the order they come: a later one knows more.
                    let number = shop.next();
                    let own = shop.clone();
                    let begun = std::thread::Builder::new().name("guest".into()).spawn(move || {
                        if let Err(e) = serve(&own, guest, number) {
                            crate::log::debug(&format!("a guest went early: {e}"));
                        }
                        own.guests.fetch_sub(1, Ordering::Relaxed);
                    });
                    if begun.is_err() {
                        shop.guests.fetch_sub(1, Ordering::Relaxed);
                    }
                }
                Ok(_) => {}
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    })?;
    Ok(Share { url, way, stop, shop: own, is_clear })
}

struct Asked {
    method: String,
    path: String,
    length: Option<u64>,
    /// "bytes=100-"
    range: Option<String>,
    /// Only if it is still this one: else all of it.
    if_range: Option<String>,
}

/// The next line of what is asked. None: too long, too slow, or cut off.
fn next_line(from: &mut impl BufRead, left: &mut usize, end: Instant) -> io::Result<Option<String>> {
    let mut line = Vec::new();
    loop {
        let some = from.fill_buf()?;
        let n = some.iter().position(|b| *b == b'\n').map_or(some.len(), |i| i + 1);
        if n == 0 || n > *left || Instant::now() > end {
            return Ok(None);
        }
        line.extend_from_slice(&some[..n]);
        from.consume(n);
        *left -= n;
        if line.ends_with(b"\n") {
            return Ok(Some(String::from_utf8_lossy(&line).into_owned()));
        }
    }
}

fn read_head(from: &mut impl BufRead) -> io::Result<Option<Asked>> {
    let (mut left, end) = (HEAD, Instant::now() + HEAD_TIME);
    let Some(line) = next_line(from, &mut left, end)? else { return Ok(None) };
    let mut parts = line.split_whitespace();
    let (Some(method), Some(path)) = (parts.next(), parts.next()) else { return Ok(None) };
    let mut asked = Asked { method: method.into(), path: path.into(), length: None, range: None, if_range: None };
    loop {
        let Some(line) = next_line(from, &mut left, end)? else { return Ok(None) };
        let Some((name, value)) = line.trim_end().split_once(':') else { return Ok(Some(asked)) };
        match name.to_lowercase().as_str() {
            "content-length" => asked.length = value.trim().parse().ok(),
            "range" => asked.range = Some(value.trim().into()),
            "if-range" => asked.if_range = Some(value.trim().into()),
            _ => {}
        }
    }
}

fn serve(shop: &Shop, guest: TcpStream, number: u64) -> io::Result<()> {
    /// A browser opens some lines before it needs them.
    const AT_ONCE: Duration = Duration::from_secs(1);
    let there_since = Instant::now();
    guest.set_nonblocking(false)?;
    guest.set_read_timeout(Some(PATIENCE))?;
    guest.set_write_timeout(Some(PATIENCE))?;
    let guest = Arc::new(guest);
    let mut line = Line::of(shop, &guest, number);
    let mut from = BufReader::new(&*guest);
    let mut to = BufWriter::with_capacity(1 << 16, &*guest);
    let Some(asked) = read_head(&mut from)? else { return Ok(()) };
    if there_since.elapsed() > AT_ONCE {
        // What counts is when it asks.
        drop(line);
        line = Line::of(shop, &guest, shop.next());
    }
    // The window may have been closed while this one was still asking.
    if shop.stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let (path, query) = asked.path.split_once('?').unwrap_or((&asked.path, ""));
    let mut parts = path.trim_start_matches('/').splitn(3, '/');
    let (key, what, name) = (parts.next().unwrap_or_default(), parts.next(), parts.next().unwrap_or_default());
    // All of it is compared, so the time it takes says nothing.
    let same = key.len() == shop.key.len() && key.bytes().zip(shop.key.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
    if !same {
        // Whoever only tries has to wait.
        std::thread::sleep(Duration::from_millis(500));
        return answer(&mut to, "404 Not Found", "text/plain", b"");
    }
    shop.way.seen();
    match (asked.method.as_str(), what) {
        ("GET", Some("")) => answer(&mut to, "200 OK", "text/html; charset=utf-8", page(shop).as_bytes()),
        // How much of this one is here, after the line was gone.
        ("GET", Some("at")) => {
            // Nobody else is kept from it while this one waits.
            let one = match held(&shop.coming).get(name) {
                Some(Piecewise::Whole(all)) => Err(*all),
                Some(Piecewise::Comes(c)) => Ok(c.clone()),
                None => Err(0),
            };
            let here = one.map_or_else(|known| known, |c| c.here(shop, &line));
            answer(&mut to, "200 OK", "text/plain", here.to_string().as_bytes())
        }
        ("GET", Some("all")) => send_zip(shop, &mut to, &shop.files, "PixelR.zip"),
        ("GET", Some(n)) => match n.parse::<usize>().ok().and_then(|n| shop.files.get(n)) {
            Some(file) if file.is_dir() => send_zip(shop, &mut to, std::slice::from_ref(file), &format!("{}.zip", name_of(file))),
            Some(file) => send_file(shop, &mut to, file, &asked),
            None => answer(&mut to, "404 Not Found", "text/plain", b""),
        },
        ("PUT", Some("in")) => {
            // What isn't wanted of it is heard out all the same, up to here: whoever
            // still speaks wouldn't hear the answer.
            const HEARS: u64 = 16 << 20;
            let mut body = from.take(asked.length.unwrap_or(0));
            let taken = take(shop, &mut body, &line, &decoded(name), &Piece::read(query), asked.length);
            if !shop.is_over() {
                let _ = io::copy(&mut body.take(HEARS), &mut io::sink());
            }
            match taken {
                Ok(Taken::Whole(there, all)) => {
                    (shop.tell)(News::Came(there));
                    answer(&mut to, "200 OK", "text/plain", all.to_string().as_bytes())
                }
                Ok(Taken::Here(n)) => answer(&mut to, "200 OK", "text/plain", n.to_string().as_bytes()),
                Ok(Taken::Elsewhere(n)) => answer(&mut to, "409 Conflict", "text/plain", n.to_string().as_bytes()),
                Err(e) => {
                    (shop.tell)(News::Trouble(e.to_string()));
                    answer(&mut to, "500 Internal Server Error", "text/plain", b"")
                }
            }
        }
        _ => answer(&mut to, "404 Not Found", "text/plain", b""),
    }
}

/// What every answer says: nobody else is to show or keep it.
const ALWAYS: &str = "Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n";

fn answer(to: &mut impl Write, status: &str, kind: &str, body: &[u8]) -> io::Result<()> {
    write!(to, "HTTP/1.1 {status}\r\n{ALWAYS}Content-Type: {kind}\r\nContent-Length: {}\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'\r\n\r\n", body.len())?;
    to.write_all(body)?;
    to.flush()
}

fn name_of(file: &Path) -> String {
    file.file_name().unwrap_or(file.as_os_str()).to_string_lossy().into_owned()
}

/// A name as it stands in an address.
fn encoded(name: &str) -> String {
    name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn plain(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// From where on, and up to where; None: all of it.
fn part_of(range: Option<&str>, len: u64) -> Option<(u64, u64)> {
    let (from, to) = range?.strip_prefix("bytes=")?.split_once('-')?;
    let last = len.checked_sub(1)?;
    let part = match (from.parse::<u64>(), to.parse::<u64>()) {
        (Ok(f), Ok(t)) => (f, t.min(last)),
        (Ok(f), Err(_)) if to.is_empty() => (f, last),
        (Err(_), Ok(n)) if from.is_empty() => (len.saturating_sub(n), last),
        _ => return None,
    };
    (part.0 <= part.1).then_some(part)
}

fn send_file(shop: &Shop, to: &mut impl Write, path: &Path, asked: &Asked) -> io::Result<()> {
    let mut file = File::open(super::folder::long(path))?;
    let known = file.metadata()?;
    let len = known.len();
    // As long as this is the same, a browser goes on where the line broke.
    let mark = format!("\"{len:x}-{:x}\"", known.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos()));
    let part = part_of(asked.range.as_deref().filter(|_| asked.if_range.as_ref().is_none_or(|m| *m == mark)), len);
    let (from, end) = part.unwrap_or((0, len.saturating_sub(1)));
    let size = if len == 0 { 0 } else { end - from + 1 };
    let status = if part.is_some() { format!("206 Partial Content\r\nContent-Range: bytes {from}-{end}/{len}") } else { "200 OK".into() };
    write!(to, "HTTP/1.1 {status}\r\n{ALWAYS}Accept-Ranges: bytes\r\nETag: {mark}\r\nContent-Type: application/octet-stream\r\nContent-Length: {size}\r\nContent-Disposition: attachment; filename*=UTF-8''{}\r\n\r\n", encoded(&name_of(path)))?;
    file.seek(SeekFrom::Start(from))?;
    let on = shop.begins(&name_of(path), size, false);
    let sent = io::copy(&mut Until(file.take(size), shop, &on), to)?;
    to.flush()?;
    if sent < size {
        // It has become shorter meanwhile: the other device waits for more.
        (shop.tell)(News::Trouble(format!("“{}” wasn't sent whole: it was changed meanwhile", name_of(path))));
        return Ok(());
    }
    if end + 1 >= len {
        (shop.tell)(News::Sent(name_of(path)));
    }
    Ok(())
}

/// Reads on until it is stopped, and counts what it has read.
struct Until<'a, R>(R, &'a Shop, &'a OnItsWay);

impl<R: Read> Read for Until<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.1.is_over() {
            return Err(io::Error::other("stopped"));
        }
        let n = self.0.read(buf)?;
        self.1.moves(self.2, n);
        Ok(n)
    }
}

/// Several at once, packed on the way: nothing is written to this PC.
fn send_zip(shop: &Shop, to: &mut impl Write, files: &[PathBuf], name: &str) -> io::Result<()> {
    let other = |e: archive::Fail| io::Error::other(e.words());
    let jobs = archive::gather(files).map_err(other)?;
    // How long it will be isn't known: it ends when the line does.
    write!(to, "HTTP/1.1 200 OK\r\n{ALWAYS}Content-Type: application/zip\r\nContent-Disposition: attachment; filename*=UTF-8''{}\r\n\r\n", encoded(name))?;
    let on = shop.begins(name, jobs.iter().map(|j| j.size).sum(), false);
    let bad = AtomicBool::new(false);
    let mut zip = zip::ZipWriter::new_stream(Pipe { to, stop: &shop.stop, bad: &bad });
    let done = one_by_one(shop, &on, &mut zip, &jobs);
    if let Err(e) = done {
        // Nothing more goes out, or it would end like a whole one that has
        // less in it than it should.
        bad.store(true, Ordering::Relaxed);
        (shop.tell)(News::Trouble(format!("“{name}” wasn't sent whole: {e}")));
        return Err(e);
    }
    zip.finish().map_err(io::Error::other)?.flush()?;
    (shop.tell)(News::Sent(name.into()));
    Ok(())
}

/// One file after the other: whatever they are, little of them is in memory.
fn one_by_one<W: Write + Seek>(shop: &Shop, on: &OnItsWay, zip: &mut zip::ZipWriter<W>, jobs: &[archive::Job]) -> io::Result<()> {
    let how = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
    for j in jobs {
        if j.is_dir {
            zip.add_directory(j.name.as_str(), how).map_err(io::Error::other)?;
            continue;
        }
        let file = File::open(super::folder::long(j.path()))?;
        zip.start_file(j.name.as_str(), how).map_err(io::Error::other)?;
        io::copy(&mut Until(file, shop, on), zip)?;
    }
    Ok(())
}

/// Lets through what is written, until it is stopped or something was bad.
struct Pipe<'a, W> {
    to: W,
    stop: &'a AtomicBool,
    bad: &'a AtomicBool,
}

impl<W: Write> Write for Pipe<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Relaxed) || self.bad.load(Ordering::Relaxed) { Err(io::Error::other("stopped")) } else { self.to.write(buf) }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.to.flush()
    }
}

impl Coming {
    /// How much of it is here. That stays so until whoever asks sends more.
    fn here(&self, shop: &Shop, line: &Line) -> u64 {
        self.takes_over(shop, line);
        held(&self.state).here
    }

    /// From now on it comes over this line, and over none that was there before.
    fn takes_over(&self, shop: &Shop, line: &Line) {
        let before = {
            let mut now = held(&self.line);
            if *now >= line.number {
                return;
            }
            std::mem::replace(&mut *now, line.number)
        };
        if let Some(old) = held(&shop.lines).get(&before).cloned() {
            cut(&old);
        }
    }

    /// It is all here: into its place, under a name that is free.
    fn settle(&self, shop: &Shop, half: &mut Half) -> io::Result<PathBuf> {
        if let Some(file) = half.file.take() {
            file.sync_all()?;
        }
        half.on = None;
        // Windows is to know that it isn't from here: without the note it wouldn't
        // warn of a program.
        archive::note(&self.half, archive::FROM_ELSEWHERE)?;
        let (stem, end) = self.name.rfind('.').filter(|i| *i > 0).map_or((&self.name[..], ""), |i| self.name.split_at(i));
        let to = archive::unused(&shop.inbox, stem, end);
        Ok(if archive::renamed(&self.half, &to, archive::PATIENCE) { to } else { self.half.clone() })
    }
}

/// The file a piece belongs to; a new one with a name that is free when it is the
/// first. A number: so much of it is here, and the other device is elsewhere.
fn begun(shop: &Shop, id: &str, name: &str, at: u64, all: u64) -> io::Result<Result<Arc<Coming>, u64>> {
    /// So many can be half here at a time.
    const MOST: usize = 64;
    let mut coming = held(&shop.coming);
    match coming.get(id) {
        Some(Piecewise::Whole(all)) => return Ok(Err(*all)),
        Some(Piecewise::Comes(c)) if c.all == all => return Ok(Ok(c.clone())),
        Some(Piecewise::Comes(_)) => return Err(io::Error::other("The other device sends something else now.")),
        None if at > 0 => return Ok(Err(0)),
        None => {}
    }
    if coming.values().filter(|c| matches!(c, Piecewise::Comes(_))).count() >= MOST {
        return Err(io::Error::other("These are too many files at once."));
    }
    let name = archive::inside(name).filter(|p| p.components().count() == 1).ok_or_else(|| io::Error::other("This name isn't safe here."))?;
    if archive::free_room(&shop.inbox).is_some_and(|free| all > free) {
        return Err(io::Error::other("There isn't enough room on the drive."));
    }
    let name = name.to_string_lossy().into_owned();
    let half = archive::unused(&shop.inbox, &name, ".part");
    let state = Half { file: Some(File::create_new(&half)?), here: 0, on: Some(shop.way.begins(&name, all, true)) };
    let one = Arc::new(Coming { name, half, all, state: Mutex::new(state), line: Mutex::default() });
    coming.insert(id.into(), Piecewise::Comes(one.clone()));
    Ok(Ok(one))
}

/// Takes a piece of a file that comes from there, or all of it.
fn take(shop: &Shop, from: &mut impl Read, line: &Line, name: &str, piece: &Piece, length: Option<u64>) -> io::Result<Taken> {
    let length = length.ok_or_else(|| io::Error::other("The other device didn't say how much it sends."))?;
    let all = piece.all.unwrap_or(length);
    let id = piece.id.clone().map_or_else(random_key, Ok)?;
    let one = match begun(shop, &id, name, piece.at, all)? {
        Ok(one) => one,
        Err(here) => return Ok(Taken::Elsewhere(here)),
    };
    one.takes_over(shop, line);
    let mut half = held(&one.state);
    let is_late = *held(&one.line) != line.number;
    if is_late || half.here != piece.at || length > all - half.here {
        return Ok(Taken::Elsewhere(half.here));
    }
    (shop.tell)(News::Begins);
    let done = fill(shop, from, &mut half, length).and_then(|()| {
        if half.here < all && piece.id.is_none() {
            return Err(io::Error::other("Only a part of it came."));
        }
        // More of it comes with the next piece, over this line or another one.
        if half.here < all { Ok(Taken::Here(half.here)) } else { one.settle(shop, &mut half).map(|there| Taken::Whole(there, all)) }
    });
    if done.is_err() {
        // Whoever waits for it meanwhile neither hears that it is here nor writes to it.
        (half.file, half.here) = (None, 0);
    }
    drop(half);
    match &done {
        Ok(Taken::Whole(..)) => drop(held(&shop.coming).insert(id, Piecewise::Whole(all))),
        Ok(_) => {}
        Err(_) => {
            held(&shop.coming).remove(&id);
            one.throw_away();
        }
    }
    done
}

/// Writes down what comes, until it is `length` or the line is gone: then what is
/// here stays. An error is one of the drive.
fn fill(shop: &Shop, from: &mut impl Read, half: &mut Half, length: u64) -> io::Result<()> {
    let mut some = vec![0; 64 << 10];
    let mut left = length;
    while left > 0 && !shop.is_over() {
        let most = usize::try_from(left).unwrap_or(usize::MAX).min(some.len());
        let n = match from.read(&mut some[..most]) {
            Ok(n) if n > 0 => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            _ => break,
        };
        half.file.as_mut().ok_or(io::ErrorKind::NotFound)?.write_all(&some[..n])?;
        half.here += n as u64;
        left -= n as u64;
        if let Some(on) = &half.on {
            shop.moves(on, n);
        }
    }
    Ok(())
}

/// What the other device sees.
fn page(shop: &Shop) -> String {
    let row = |(i, f): (usize, &PathBuf)| {
        let is_dir = f.is_dir();
        let size = if is_dir { tr("Folder").into_owned() } else { words::size(std::fs::metadata(f).map_or(0, |m| m.len())) };
        let name = plain(&name_of(f));
        format!("<a class=f href=\"{i}/{}\"><b>{name}</b><i>{}</i></a>", encoded(&name_of(f)), plain(&size))
    };
    let files: String = shop.files.iter().enumerate().map(row).collect();
    let all = if shop.files.len() > 1 { format!("<a class=go href=\"all\">{}</a>", plain(&tr("Get all of them as a ZIP"))) } else { String::new() };
    let list = if files.is_empty() { String::new() } else { format!("<h2>{}</h2>{files}{all}", plain(&tr("Files for you"))) };
    // As a script reads them; no word can end it.
    let said = |words: &str| serde_json::to_string(&*tr(words)).unwrap_or_default().replace('<', "\\u003c");
    PAGE.replace("{list}", &list)
        .replace("{send}", &plain(&tr("Send files to this PC")))
        .replace("{choose}", &plain(&tr("Choose files")))
        .replace("{sent}", &said("Sent"))
        .replace("{failed}", &said("It didn't arrive"))
        .replace("{gone}", &said("The line is gone. It goes on by itself."))
}

/// What is sent to this PC goes in pieces of 4 MB. When the line is gone it is
/// tried again every two seconds, for ten minutes, from where it was.
const PAGE: &str = r#"<!doctype html><html><head><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1"><title>PixelR</title><style>
:root{color-scheme:light dark}body{font:16px/1.4 system-ui,sans-serif;max-width:34rem;margin:0 auto;padding:24px 16px}h1{font-size:22px}h2{font-size:16px;margin:28px 0 8px;opacity:.75}
.f{display:flex;gap:12px;justify-content:space-between;padding:14px 16px;margin:8px 0;border-radius:10px;background:#8882;color:inherit;text-decoration:none}.f b{overflow-wrap:anywhere;font-weight:600}.f i{font-style:normal;opacity:.7;text-align:right}
.go{display:block;text-align:center;padding:14px;margin:14px 0;border-radius:10px;background:#0e8f9e;color:#fff;text-decoration:none;font-weight:600}input{display:none}
</style></head><body><h1>PixelR</h1>{list}<h2>{send}</h2><label class=go>{choose}<input type=file multiple id=i></label><div id=o></div><script>
const SENT={sent},FAILED={failed},GONE={gone},PIECE=4<<20,TRIES=300,make=t=>document.createElement(t),wait=ms=>new Promise(r=>setTimeout(r,ms));
const put=(to,body,far)=>new Promise(r=>{const x=new XMLHttpRequest();x.open('PUT',to);x.timeout=60000;x.upload.onprogress=e=>far(e.loaded);x.onload=()=>r([x.status,+x.responseText]);x.onerror=x.ontimeout=()=>r([0,0]);x.send(body)});
const here=async id=>{try{const a=await fetch('at/'+id,{cache:'no-store'});return a.ok?+await a.text():-1}catch{return -1}};
async function send(f,say){
const id=Array.from(crypto.getRandomValues(new Uint8Array(16)),b=>b.toString(16).padStart(2,'0')).join('');let at=0,lost=0;
for(;;){
const [what,n]=await put('in/'+encodeURIComponent(f.name)+'?id='+id+'&at='+at+'&of='+f.size,f.slice(at,at+PIECE),l=>say(Math.floor(Math.min(1,(at+l)/(f.size||1))*100)+'%'));
if(what==200||what==409){at=n;lost=0;if(at>=f.size)return SENT;continue}
if(what||++lost>TRIES)return FAILED;
say(GONE);await wait(2000);const n2=await here(id);if(n2>=0){at=n2;if(f.size&&at>=f.size)return SENT}
}}
i.onchange=async()=>{const all=[...i.files].map(f=>{const d=make('div'),b=make('b'),s=make('i');d.className='f';b.textContent=f.name;s.textContent='…';d.append(b,s);o.append(d);return[f,w=>s.textContent=w]});i.value='';for(const[f,say]of all)say(await send(f,say))}
</script></body></html>"#;

/// The address as a code for a phone's camera: which of its squares are dark.
pub fn code(url: &str) -> Vec<Vec<bool>> {
    qrcodegen::QrCode::encode_text(url, qrcodegen::QrCodeEcc::Medium).map(|q| (0..q.size()).map(|y| (0..q.size()).map(|x| q.get_module(x, y)).collect()).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::os::windows::fs::OpenOptionsExt;

    /// Asks as a browser would, and gives back all that comes.
    fn ask(url: &str, method: &str, path: &str, more: &str, body: &[u8]) -> (String, Vec<u8>) {
        let host = url.strip_prefix("http://").unwrap().split('/').next().unwrap();
        let mut s = TcpStream::connect(host).unwrap();
        write!(s, "{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n{more}\r\n", body.len()).unwrap();
        s.write_all(body).unwrap();
        let mut all = Vec::new();
        let _ = s.read_to_end(&mut all);
        let at = all.windows(4).position(|w| w == b"\r\n\r\n").map_or(all.len(), |i| i + 4);
        (String::from_utf8_lossy(&all[..at]).into_owned(), all[at..].to_vec())
    }

    #[test]
    fn another_device_takes_files_and_sends_some() {
        let dir = TestDir::new("share");
        let (photo, folder, inbox) = (dir.0.join("ছবি & <b>.jpg"), dir.0.join("Trip"), dir.0.join("in"));
        let photo = if std::fs::write(&photo, b"").is_ok() { photo } else { dir.0.join("ছবি & b.jpg") };
        let data: Vec<u8> = (0..200_000u32).map(|i| (i * 31 % 251) as u8).collect();
        std::fs::write(&photo, &data).unwrap();
        std::fs::create_dir_all(folder.join("deep")).unwrap();
        std::fs::create_dir(&inbox).unwrap();
        std::fs::write(folder.join("deep/a.txt"), "deep").unwrap();
        let news = Arc::new(Mutex::new(Vec::new()));
        let told = news.clone();
        let share = start_at("127.0.0.1".parse().unwrap(), vec![photo.clone(), folder], inbox.clone(), move |n| told.lock().unwrap().push(n)).unwrap();
        let top = format!("/{}", share.url.splitn(4, '/').nth(3).unwrap());
        assert_eq!(top.len(), 34);
        let get = |path: &str, more: &str| ask(&share.url, "GET", &format!("{top}{path}"), more, b"");
        let (head, page) = get("", "");
        let page = String::from_utf8(page).unwrap();
        assert!(head.starts_with("HTTP/1.1 200") && page.contains("&amp;") && !page.contains("<b>.jpg") && page.contains("href=\"all\""));
        assert!(get("0/x", "").1 == data);
        let (head, part) = get("0/x", "Range: bytes=100-199\r\n");
        assert!(head.starts_with("HTTP/1.1 206") && part == data[100..200]);
        for what in ["1/Trip", "all"] {
            let zip = dir.0.join("got.zip");
            std::fs::write(&zip, get(what, "").1).unwrap();
            let names: Vec<String> = archive::list(&zip, None).unwrap().into_iter().map(|i| i.name).collect();
            assert!(names.contains(&"Trip/deep/a.txt".to_string()), "{names:?}");
        }
        // From there to here, twice under the same name.
        for _ in 0..2 {
            assert!(ask(&share.url, "PUT", &format!("{top}in/{}", encoded("নোট 1.txt")), "", b"hello").0.starts_with("HTTP/1.1 200"));
        }
        let mut came: Vec<String> = std::fs::read_dir(&inbox).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        came.sort();
        assert_eq!(came, ["নোট 1 (2).txt", "নোট 1.txt"]);
        assert_eq!(std::fs::read_to_string(inbox.join("নোট 1.txt")).unwrap(), "hello");
        // Nobody gets anything else, or puts it anywhere else.
        for path in ["/", "/etc", &format!("/{}/0/x", "0".repeat(32)), &format!("{top}9/x"), &format!("{top}../../x"), &format!("{top}-1/x")] {
            assert!(ask(&share.url, "GET", path, "", b"").0.starts_with("HTTP/1.1 404"), "{path}");
        }
        for name in ["..%2F..%2Fout.txt", "C:%5Cout.txt", "a%2Fb.txt", ""] {
            assert!(!ask(&share.url, "PUT", &format!("{top}in/{name}"), "", b"bad").0.starts_with("HTTP/1.1 200"), "{name}");
        }
        assert_eq!((std::fs::read_dir(&inbox).unwrap().count(), dir.0.join("out.txt").exists()), (2, false));
        let news = news.lock().unwrap().clone();
        assert!(news.iter().any(|n| matches!(n, News::Sent(s) if s.ends_with("jpg"))) && news.iter().filter(|n| matches!(n, News::Came(_))).count() == 2);
        // A file nobody can read: the ZIP doesn't end as if it were whole.
        let held = File::options().read(true).write(true).share_mode(0).open(dir.0.join("Trip/deep/a.txt")).unwrap();
        let cut = dir.0.join("cut.zip");
        std::fs::write(&cut, get("1/Trip", "").1).unwrap();
        assert!(archive::list(&cut, None).is_err());
        drop(held);
        // Closed is closed, also for one that was there before and asks only now.
        let url = share.url.clone();
        let mut early = TcpStream::connect(url.strip_prefix("http://").unwrap().split('/').next().unwrap()).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        drop(share);
        let _ = write!(early, "GET {top}all HTTP/1.1\r\n\r\n");
        let mut got = Vec::new();
        let _ = early.read_to_end(&mut got);
        assert!(got.is_empty());
        let end = Instant::now() + Duration::from_secs(5);
        while TcpStream::connect(url.strip_prefix("http://").unwrap().split('/').next().unwrap()).is_ok() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn it_is_known_what_is_on_its_way_and_how_far() {
        let dir = TestDir::new("share way");
        let film = dir.0.join("film.mp4");
        std::fs::write(&film, vec![7; 30 << 20]).unwrap();
        let share = start(vec![film], dir.0.clone(), |_| ()).unwrap();
        let (host, top) = share.url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        const LONG: Duration = Duration::from_secs(60);
        assert_eq!((share.way.words(), share.way.is_used(LONG)), (None, false), "nobody was here");
        let until = |what: &str, done: &dyn Fn() -> bool| {
            let end = Instant::now() + Duration::from_secs(20);
            while !done() {
                assert!(Instant::now() < end, "never: {what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        // There: it isn't taken yet, so it stands still.
        let mut phone = TcpStream::connect(host).unwrap();
        write!(phone, "GET /{top}0/film.mp4 HTTP/1.1\r\n\r\n").unwrap();
        until("it goes there", &|| share.way.words() == Some(format!("Sending {}", named("film.mp4"))));
        assert!(share.way.progress.part() < 1.0 && share.way.is_used(LONG));
        // And here at the same time: half of it has come.
        let mut other = TcpStream::connect(host).unwrap();
        write!(other, "PUT /{top}in/a.bin HTTP/1.1\r\nContent-Length: 1000\r\n\r\n").unwrap();
        other.write_all(&[1; 500]).unwrap();
        until("both are counted", &|| share.way.progress.total.load(Ordering::Relaxed) == (30 << 20) + 1000);
        let mut all = Vec::new();
        phone.read_to_end(&mut all).unwrap();
        assert!(all.len() > 30 << 20);
        until("only that one is left", &|| share.way.words() == Some(format!("Getting {}", named("a.bin"))));
        other.write_all(&[1; 500]).unwrap();
        let mut said = String::new();
        other.read_to_string(&mut said).unwrap();
        assert!(said.starts_with("HTTP/1.1 200"));
        until("nothing is on its way", &|| share.way.words().is_none());
        assert!(share.way.is_used(LONG) && !share.way.is_used(Duration::ZERO), "somebody was here a moment ago");
        assert_eq!(std::fs::metadata(dir.0.join("a.bin")).unwrap().len(), 1000);
    }

    /// 9 MB that no two pieces of are alike.
    fn film() -> Vec<u8> {
        (0..9u32 << 18).flat_map(|i| (i.wrapping_mul(2_654_435_761)).to_le_bytes()).collect()
    }

    /// The part of the page that sends: a piece from `at` on. Only so much of it goes
    /// out before the line breaks; None: nobody answers then.
    fn piece(share: &Share, id: &str, (at, of): (usize, usize), body: &[u8], sent: usize) -> Option<(u16, usize)> {
        let (host, key) = share.url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut s = TcpStream::connect(host).unwrap();
        write!(s, "PUT /{key}in/{}?id={id}&at={at}&of={of} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n", encoded("ছবি 1.mp4"), body.len()).unwrap();
        s.write_all(&body[..sent]).unwrap();
        if sent < body.len() {
            return None;
        }
        let mut said = String::new();
        s.read_to_string(&mut said).unwrap();
        Some((said[9..12].parse().unwrap(), said.rsplit("\r\n").next().unwrap().parse().unwrap_or(0)))
    }

    fn here(share: &Share, id: &str) -> usize {
        let key = share.url.splitn(4, '/').nth(3).unwrap();
        String::from_utf8(ask(&share.url, "GET", &format!("/{key}at/{id}"), "", b"").1).unwrap().parse().unwrap()
    }

    const PIECE: usize = 4 << 20;
    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn a_film_from_a_phone_goes_on_where_the_line_broke() {
        let dir = TestDir::new("share pieces");
        let news = Arc::new(Mutex::new(Vec::new()));
        let told = news.clone();
        let share = start(Vec::new(), dir.0.clone(), move |n| held(&told).push(n)).unwrap();
        let (data, len) = (film(), film().len());
        assert_eq!(piece(&share, ID, (0, len), &data[..PIECE], PIECE), Some((200, PIECE)));
        // The Wi-Fi goes in the middle of the second.
        assert_eq!(piece(&share, ID, (PIECE, len), &data[PIECE..2 * PIECE], 1_500_000), None);
        let now = here(&share, ID);
        assert!((PIECE..=PIECE + 1_500_000).contains(&now), "{now}");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(here(&share, ID), now, "what the old line still brings isn't taken any more");
        assert_eq!(share.way.half().as_deref(), Some("ছবি 1.mp4"));
        assert_eq!(share.way.moved_within(Duration::ZERO), None, "it stands still");
        assert!((share.way.progress.part() - now as f32 / len as f32).abs() < 0.001);
        // Whoever is wrong about how much is here is told, and nothing is spoiled.
        assert_eq!(piece(&share, ID, (0, len), &data[..100], 100), Some((409, now)));
        assert_eq!(piece(&share, ID, (now, len), &vec![0; len - now + 1], len - now + 1), Some((409, now)), "more than there is");
        assert_eq!(piece(&share, "another0another0", (now, len), &data[now..now + 10], 10), Some((409, 0)), "that one was never begun");
        let mut at = now;
        while at < len {
            let end = (at + PIECE).min(len);
            assert_eq!(piece(&share, ID, (at, len), &data[at..end], end - at), Some((200, end)));
            at = end;
        }
        let film = dir.0.join("ছবি 1.mp4");
        assert!(std::fs::read(&film).unwrap() == data);
        assert!(std::fs::read_to_string(format!("{}:Zone.Identifier", film.display())).unwrap().contains("ZoneId=3"));
        // The last answer didn't arrive there: it isn't taken twice.
        assert_eq!((here(&share, ID), piece(&share, ID, (len - 10, len), &data[len - 10..], 10)), (len, Some((409, len))));
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
        assert_eq!(held(&news).iter().filter(|n| matches!(n, News::Came(_))).count(), 1);
        assert!(!held(&news).iter().any(|n| matches!(n, News::Trouble(_))) && share.way.half().is_none());
        // Nothing at all is a file too.
        assert_eq!(piece(&share, "empty0empty0empty0", (0, 0), b"", 0), Some((200, 0)));
        assert_eq!(std::fs::metadata(dir.0.join("ছবি 1 (2).mp4")).unwrap().len(), 0);
    }

    #[test]
    fn a_line_that_hangs_gives_way_and_what_is_half_goes_with_the_window() {
        let dir = TestDir::new("share hangs");
        let share = start(Vec::new(), dir.0.clone(), |_| ()).unwrap();
        let (data, len) = (film(), film().len());
        let (host, key) = share.url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        // The phone was carried away: its old line neither goes on nor ends.
        let mut old = TcpStream::connect(host).unwrap();
        write!(old, "PUT /{key}in/{}?id={ID}&at=0&of={len} HTTP/1.1\r\nContent-Length: {PIECE}\r\n\r\n", encoded("ছবি 1.mp4")).unwrap();
        old.write_all(&data[..1_000_000]).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while share.way.progress.done.load(Ordering::Relaxed) < 1_000_000 {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        }
        let asked = Instant::now();
        assert_eq!(here(&share, ID), 1_000_000);
        assert!(asked.elapsed() < Duration::from_secs(5), "it isn't waited for: {:?}", asked.elapsed());
        assert_eq!(piece(&share, ID, (1_000_000, len), &data[1_000_000..2_000_000], 1_000_000), Some((200, 2_000_000)));
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
        // It never comes back, and PixelR ends: nothing half is left.
        let ends = Instant::now();
        share.end();
        assert!(ends.elapsed() < Duration::from_millis(1500), "{:?}", ends.elapsed());
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 0);
    }

    #[test]
    fn a_browser_goes_on_with_a_file_only_if_it_is_the_same() {
        let dir = TestDir::new("share again");
        let file = dir.0.join("a.bin");
        std::fs::write(&file, film()).unwrap();
        let share = start(vec![file.clone()], dir.0.clone(), |_| ()).unwrap();
        let key = share.url.splitn(4, '/').nth(3).unwrap();
        let get = |more: &str| ask(&share.url, "GET", &format!("/{key}0/a.bin"), more, b"");
        let (head, all) = get("");
        let mark = head.lines().find_map(|l| l.strip_prefix("ETag: ")).unwrap().to_string();
        assert!(head.contains("Accept-Ranges: bytes") && mark.starts_with('"') && all == film());
        let rest = format!("Range: bytes=5000000-\r\nIf-Range: {mark}\r\n");
        let (head, part) = get(&rest);
        assert!(head.starts_with("HTTP/1.1 206") && part == film()[5_000_000..]);
        // It was changed meanwhile: half the old one and half the new one would be neither.
        std::fs::write(&file, vec![1; 9 << 20]).unwrap();
        let (head, all) = get(&rest);
        assert!(head.starts_with("HTTP/1.1 200") && all == vec![1; 9 << 20]);
    }

    #[test]
    fn a_piece_says_which_it_is_or_it_is_the_whole_file() {
        let of = |q: &str| Piece::read(q);
        assert_eq!(of("id=0123456789abcdef&at=5&of=9"), Piece { id: Some("0123456789abcdef".into()), at: 5, all: Some(9) });
        for bad in ["", "at=5&of=9", "id=0123456789abcdef", "id=..%2Fwindows&at=5&of=9", "id=short&at=5&of=9", "id=0123456789abcdef&at=5&of=-1", "id=0123456789abcdef&of=99999999999999999999999"] {
            assert_eq!(of(bad), Piece::default(), "{bad}");
        }
    }

    #[test]
    #[ignore = "for a real browser: PIXELR_PAGE names a folder with the files, `in` and nothing else"]
    fn live_page() {
        let Some(dir) = std::env::var_os("PIXELR_PAGE").map(PathBuf::from) else { return };
        let files = vec![dir.join("to phone.bin")];
        let share = start(files, dir.join("in"), |n| println!("{n:?}")).unwrap();
        std::fs::write(dir.join("address.txt"), &share.url).unwrap();
        let end = Instant::now() + Duration::from_secs(90);
        while !dir.join("enough").exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(100));
        }
        share.end();
    }

    #[test]
    fn whoever_asks_too_long_or_too_much_gets_nothing() {
        let head = |text: &str| read_head(&mut text.as_bytes()).unwrap().map(|a| (a.method, a.path, a.length));
        assert_eq!(head("PUT /a HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello"), Some(("PUT".into(), "/a".into(), Some(5))));
        assert_eq!((head(""), head("GET /a"), head("GET /a HTTP/1.1\r\nHost: x\r\n")), (None, None, None), "cut off");
        assert_eq!(head(&format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(HEAD))), None);
        assert_eq!(head(&format!("GET / HTTP/1.1\r\n{}\r\n", "X: y\r\n".repeat(HEAD))), None);
        let late = next_line(&mut "GET /\r\n".as_bytes(), &mut 100, Instant::now() - Duration::from_secs(1)).unwrap();
        assert_eq!(late, None);
    }

    #[test]
    fn the_part_asked_for_is_never_more_than_there_is() {
        assert_eq!((part_of(Some("bytes=5-9"), 100), part_of(Some("bytes=90-"), 100), part_of(Some("bytes=-10"), 100), part_of(Some("bytes=50-900"), 100)), (Some((5, 9)), Some((90, 99)), Some((90, 99)), Some((50, 99))));
        assert_eq!((part_of(Some("bytes=100-"), 100), part_of(Some("bytes=9-5"), 100), part_of(Some("x"), 100), part_of(Some("bytes=0-0"), 0), part_of(None, 9)), (None, None, None, None, None));
    }

    #[test]
    fn every_address_has_a_key_of_its_own_and_fits_a_code() {
        let (a, b) = (random_key().unwrap(), random_key().unwrap());
        assert!(a.len() == 32 && a != b);
        let code = code(&format!("http://192.168.100.200:65535/{a}/"));
        assert!(code.len() >= 25 && code.iter().all(|r| r.len() == code.len()) && code[0][0]);
    }
}
