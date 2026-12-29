// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Files for another device on the same network: a phone or another PC opens an
//! address in its browser, and takes them or sends some here. Only while the
//! window for it is open, only these very files, and only for whoever has the
//! address, which can't be guessed.

use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};

use super::archive;
use crate::lang::tr;
use crate::taskmgr::words;

/// What goes on, for whoever has the window open.
#[derive(Clone, PartialEq, Debug)]
pub enum News {
    /// The other device has it.
    Sent(String),
    /// It came from there.
    Came(PathBuf),
    Trouble(String),
}

/// Ends when it is dropped.
pub struct Share {
    pub url: String,
    stop: Arc<AtomicBool>,
}

impl Drop for Share {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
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
    stop: Arc<AtomicBool>,
    tell: Box<dyn Fn(News) + Send + Sync>,
}

/// The address other devices reach this PC by. Nothing is sent for that.
fn own_address() -> Option<IpAddr> {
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
    let (key, stop) = (random_key()?, Arc::new(AtomicBool::new(false)));
    let url = format!("http://{}/{key}/", door.local_addr()?);
    let shop = Arc::new(Shop { key, files, inbox, guests: AtomicUsize::new(0), stop: stop.clone(), tell: Box::new(tell) });
    std::thread::Builder::new().name("share".into()).spawn(move || {
        while !shop.stop.load(Ordering::Relaxed) {
            match door.accept() {
                Ok((guest, _)) if shop.guests.load(Ordering::Relaxed) < GUESTS => {
                    shop.guests.fetch_add(1, Ordering::Relaxed);
                    let own = shop.clone();
                    let begun = std::thread::Builder::new().name("guest".into()).spawn(move || {
                        if let Err(e) = serve(&own, guest) {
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
    Ok(Share { url, stop })
}

struct Asked {
    method: String,
    path: String,
    length: Option<u64>,
    /// "bytes=100-"
    range: Option<String>,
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
    let mut asked = Asked { method: method.into(), path: path.into(), length: None, range: None };
    loop {
        let Some(line) = next_line(from, &mut left, end)? else { return Ok(None) };
        let Some((name, value)) = line.trim_end().split_once(':') else { return Ok(Some(asked)) };
        match name.to_lowercase().as_str() {
            "content-length" => asked.length = value.trim().parse().ok(),
            "range" => asked.range = Some(value.trim().into()),
            _ => {}
        }
    }
}

fn serve(shop: &Shop, guest: TcpStream) -> io::Result<()> {
    guest.set_nonblocking(false)?;
    guest.set_read_timeout(Some(PATIENCE))?;
    guest.set_write_timeout(Some(PATIENCE))?;
    let mut from = BufReader::new(guest.try_clone()?);
    let mut to = BufWriter::with_capacity(1 << 16, guest);
    let Some(asked) = read_head(&mut from)? else { return Ok(()) };
    // The window may have been closed while this one was still asking.
    if shop.stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let path = asked.path.split('?').next().unwrap_or_default();
    let mut parts = path.trim_start_matches('/').splitn(3, '/');
    let (key, what, name) = (parts.next().unwrap_or_default(), parts.next(), parts.next().unwrap_or_default());
    // All of it is compared, so the time it takes says nothing.
    let same = key.len() == shop.key.len() && key.bytes().zip(shop.key.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
    if !same {
        // Whoever only tries has to wait.
        std::thread::sleep(Duration::from_millis(500));
        return answer(&mut to, "404 Not Found", "text/plain", b"");
    }
    match (asked.method.as_str(), what) {
        ("GET", Some("")) => answer(&mut to, "200 OK", "text/html; charset=utf-8", page(shop).as_bytes()),
        ("GET", Some("all")) => send_zip(shop, &mut to, &shop.files, "PixelR.zip"),
        ("GET", Some(n)) => match n.parse::<usize>().ok().and_then(|n| shop.files.get(n)) {
            Some(file) if file.is_dir() => send_zip(shop, &mut to, std::slice::from_ref(file), &format!("{}.zip", name_of(file))),
            Some(file) => send_file(shop, &mut to, file, asked.range.as_deref()),
            None => answer(&mut to, "404 Not Found", "text/plain", b""),
        },
        ("PUT", Some("in")) => match take(shop, &mut from, &decoded(name), asked.length) {
            Ok(there) => {
                (shop.tell)(News::Came(there));
                answer(&mut to, "200 OK", "text/plain", b"ok")
            }
            Err(e) => {
                (shop.tell)(News::Trouble(e.to_string()));
                answer(&mut to, "500 Internal Server Error", "text/plain", b"")
            }
        },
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

fn send_file(shop: &Shop, to: &mut impl Write, path: &Path, range: Option<&str>) -> io::Result<()> {
    let mut file = File::open(super::folder::long(path))?;
    let len = file.metadata()?.len();
    let part = part_of(range, len);
    let (from, end) = part.unwrap_or((0, len.saturating_sub(1)));
    let size = if len == 0 { 0 } else { end - from + 1 };
    let status = if part.is_some() { format!("206 Partial Content\r\nContent-Range: bytes {from}-{end}/{len}") } else { "200 OK".into() };
    write!(to, "HTTP/1.1 {status}\r\n{ALWAYS}Accept-Ranges: bytes\r\nContent-Type: application/octet-stream\r\nContent-Length: {size}\r\nContent-Disposition: attachment; filename*=UTF-8''{}\r\n\r\n", encoded(&name_of(path)))?;
    file.seek(SeekFrom::Start(from))?;
    let sent = io::copy(&mut Until(file.take(size), &shop.stop), to)?;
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

/// Reads on until it is stopped.
struct Until<'a, R>(R, &'a AtomicBool);

impl<R: Read> Read for Until<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.1.load(Ordering::Relaxed) { Err(io::Error::other("stopped")) } else { self.0.read(buf) }
    }
}

/// Several at once, packed on the way: nothing is written to this PC.
fn send_zip(shop: &Shop, to: &mut impl Write, files: &[PathBuf], name: &str) -> io::Result<()> {
    let other = |e: archive::Fail| io::Error::other(e.words());
    let jobs = archive::gather(files).map_err(other)?;
    // How long it will be isn't known: it ends when the line does.
    write!(to, "HTTP/1.1 200 OK\r\n{ALWAYS}Content-Type: application/zip\r\nContent-Disposition: attachment; filename*=UTF-8''{}\r\n\r\n", encoded(name))?;
    let bad = AtomicBool::new(false);
    let mut zip = zip::ZipWriter::new_stream(Pipe { to, stop: &shop.stop, bad: &bad });
    let done = one_by_one(shop, &mut zip, &jobs);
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
fn one_by_one<W: Write + Seek>(shop: &Shop, zip: &mut zip::ZipWriter<W>, jobs: &[archive::Job]) -> io::Result<()> {
    let how = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
    for j in jobs {
        if j.is_dir {
            zip.add_directory(j.name.as_str(), how).map_err(io::Error::other)?;
            continue;
        }
        let file = File::open(super::folder::long(j.path()))?;
        zip.start_file(j.name.as_str(), how).map_err(io::Error::other)?;
        io::copy(&mut Until(file, &shop.stop), zip)?;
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

/// Takes a file that comes from there, into a new one with a name that is free.
fn take(shop: &Shop, from: &mut impl Read, name: &str, length: Option<u64>) -> io::Result<PathBuf> {
    let length = length.ok_or_else(|| io::Error::other("The other device didn't say how much it sends."))?;
    let name = archive::inside(name).filter(|p| p.components().count() == 1).ok_or_else(|| io::Error::other("This name isn't safe here."))?;
    if archive::free_room(&shop.inbox).is_some_and(|free| length > free) {
        return Err(io::Error::other("There isn't enough room on the drive."));
    }
    let name = name.to_string_lossy();
    let half = archive::unused(&shop.inbox, &name, ".part");
    let write = || {
        let mut file = File::create_new(&half)?;
        let n = io::copy(&mut Until(from.take(length), &shop.stop), &mut file)?;
        if n == length { file.sync_all() } else { Err(io::Error::other("Only a part of it came.")) }
    };
    let mut write = write;
    if let Err(e) = write() {
        let _ = std::fs::remove_file(&half);
        return Err(e);
    }
    // Windows is to know that it isn't from here.
    if let Err(e) = archive::note(&half, archive::FROM_ELSEWHERE) {
        // Without the note Windows wouldn't warn of a program.
        let _ = std::fs::remove_file(&half);
        return Err(e);
    }
    let (stem, end) = name.rfind('.').filter(|i| *i > 0).map_or((&name[..], ""), |i| name.split_at(i));
    let to = archive::unused(&shop.inbox, stem, end);
    Ok(if archive::renamed(&half, &to, archive::PATIENCE) { to } else { half })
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
    PAGE.replace("{list}", &list).replace("{send}", &plain(&tr("Send files to this PC"))).replace("{choose}", &plain(&tr("Choose files"))).replace("{sent}", &plain(&tr("Sent"))).replace("{failed}", &plain(&tr("It didn't arrive")))
}

const PAGE: &str = r#"<!doctype html><html><head><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1"><title>PixelR</title><style>
:root{color-scheme:light dark}body{font:16px/1.4 system-ui,sans-serif;max-width:34rem;margin:0 auto;padding:24px 16px}h1{font-size:22px}h2{font-size:16px;margin:28px 0 8px;opacity:.75}
.f{display:flex;gap:12px;justify-content:space-between;padding:14px 16px;margin:8px 0;border-radius:10px;background:#8882;color:inherit;text-decoration:none}.f b{overflow-wrap:anywhere;font-weight:600}.f i{font-style:normal;opacity:.7;white-space:nowrap}
.go{display:block;text-align:center;padding:14px;margin:14px 0;border-radius:10px;background:#0e8f9e;color:#fff;text-decoration:none;font-weight:600}input{display:none}progress{width:100%}
</style></head><body><h1>PixelR</h1>{list}<h2>{send}</h2><label class=go>{choose}<input type=file multiple id=i></label><div id=o></div><script>
i.onchange=async()=>{for(const f of i.files){const d=document.createElement('div');d.className='f';const b=document.createElement('b');b.textContent=f.name;const s=document.createElement('i');s.textContent='…';d.append(b,s);o.append(d);
await new Promise(r=>{const x=new XMLHttpRequest();x.open('PUT','in/'+encodeURIComponent(f.name));x.upload.onprogress=e=>{s.textContent=Math.round(e.loaded/e.total*100)+'%'};x.onload=()=>{s.textContent=x.status==200?'{sent}':'{failed}';r()};x.onerror=()=>{s.textContent='{failed}';r()};x.send(f)})}i.value=''}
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
    use std::sync::Mutex;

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
        write!(early, "GET {top}all HTTP/1.1\r\n\r\n").unwrap();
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
