// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Files for somebody far away: straight from this PC to theirs, over the
//! internet. A code of 16 letters is all the other one needs. From it both PCs
//! make the keys they know each other by; nobody between them can read anything,
//! and nothing is kept anywhere. iroh finds the way: mostly a straight one, or
//! through a relay when neither side can be reached.
//!
//! What makes it fast: several lines at once, as one alone slows down with every
//! packet that is lost; room for much that is on its way; many small files in
//! one answer; and what can be made smaller is packed on the way.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{File, OpenOptions};
use std::future::Future;
use std::io::{self, Read, Write};
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime};

use iroh::endpoint::{Connection, ConnectionError, Incoming, QuicTransportConfig, RecvStream, SendStream, VarInt, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use serde::{Deserialize, Serialize};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::{JoinSet, spawn_blocking};
use tokio::time::{interval, sleep, timeout};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};

use super::archive::{self, Fail, Progress};
use super::folder::long;

/// What the two programs speak. A later version that speaks otherwise gets another.
const SPEAKS: &[u8] = b"pixelr/away/1";
/// So much is asked for at a time. Small: what is on its way when a line breaks
/// has to come again.
const PIECE: usize = 256 << 10;
/// So many of them at once, on a fast line; a slow one gets fewer, see `Gate`.
const AT_ONCE: usize = 56;
const AT_FIRST: usize = 4;
const AT_LEAST: usize = 2;
/// Small files go together, but never more than this in one answer.
const FILES_AT_ONCE: usize = 256;
/// Each line slows down by itself when something is lost.
const LINES: usize = 4;
/// So many people may take the files at the same time.
const GUESTS: usize = 4;
/// So many lines may be about to show that they have the code, and so long.
const STRANGERS: usize = 32;
const SHOWS_IT_IN: Duration = Duration::from_secs(10);
/// What one of ours asks for at once, on one line.
const ASKS: u32 = 64;
/// A list longer than this isn't one of ours.
const LONGEST_LIST: usize = 64 << 20;
const MOST_FILES: usize = 1_000_000;
const PATIENCE: Duration = Duration::from_secs(20);
/// How long the first try to find the other PC takes.
const LOOKS_FOR: Duration = Duration::from_secs(45);
const TRIES_AGAIN: Duration = Duration::from_secs(3);

/// Why a line was closed.
const DONE: u32 = 0;
const WRONG_CODE: u32 = 1;
const STOPPED: u32 = 2;
const FULL: u32 = 3;

/// What is asked for, as its first byte.
const LIST: u8 = 1;
const PIECES: u8 = 2;
const HAVE_ALL: u8 = 3;

/// What an answer is, as its first byte.
const PLAIN: u8 = 0;
const PACKED: u8 = 1;
const TROUBLE: u8 = 2;

/// 80 bits by chance: nobody guesses that, also not with a lot of computers.
#[derive(Clone, PartialEq, Eq)]
pub struct Code([u8; Code::BYTES]);

impl std::fmt::Debug for Code {
    // It is a secret: it stands in no log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Code")
    }
}

impl Code {
    const BYTES: usize = 10;
    /// Without those that are taken for one another.
    const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

    fn new() -> io::Result<Code> {
        let mut bytes = [0u8; Code::BYTES];
        // SAFETY: fills the bytes it is given.
        unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(|e| io::Error::other(e.message()))?;
        Ok(Code(bytes))
    }

    /// `7K2M-9QXD-4TRB-HW3E`
    pub fn text(&self) -> String {
        let all = self.0.iter().fold(0u128, |n, b| n << 8 | u128::from(*b));
        let letter = |i: usize| char::from(Code::LETTERS[(all >> (75 - 5 * i) & 31) as usize]);
        (0..16).flat_map(|i| (i > 0 && i % 4 == 0).then_some('-').into_iter().chain([letter(i)])).collect()
    }

    /// However somebody has typed it, also with words around it from a message.
    pub fn read(text: &str) -> Option<Code> {
        let value = |c: char| {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            Code::LETTERS.iter().position(|l| char::from(*l) == c)
        };
        let whole = |s: &str| {
            let letters: Vec<char> = s.chars().filter(|c| !c.is_whitespace() && !"-–—".contains(*c)).collect();
            let values: Vec<usize> = letters.iter().filter_map(|c| value(*c)).collect();
            (letters.len() == 16 && values.len() == 16).then_some(values)
        };
        let values = whole(text).or_else(|| text.split_whitespace().filter(|w| w.matches('-').count() == 3).find_map(whole))?;
        let all = values.iter().fold(0u128, |n, v| n << 5 | *v as u128);
        let mut bytes = [0u8; Code::BYTES];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (all >> (72 - 8 * i)) as u8;
        }
        Some(Code(bytes))
    }

    /// The key of whoever sends. The other one makes it too, and so knows whom
    /// to look for, and that it is the right one who answers.
    fn key(&self) -> SecretKey {
        SecretKey::from_bytes(&blake3::derive_key("PixelR 2026-12-30 away: the key of the one who sends", &self.0))
    }

    /// Shows the one who sends that this is somebody who has the code.
    fn proof(&self) -> [u8; 32] {
        blake3::derive_key("PixelR 2026-12-30 away: whoever has the code knows this", &self.0)
    }
}

/// Where what somebody sends goes, once the user has chosen a folder for it.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Kept {
    into: Option<PathBuf>,
}

fn kept_file() -> PathBuf {
    crate::kept::data_dir().join("receive.json")
}

/// None: nowhere in particular. Not asked whether it is still there: that may
/// take long for a folder on another computer.
pub fn kept_place() -> Option<PathBuf> {
    crate::kept::load::<Kept>(&kept_file()).unwrap_or_default().into
}

pub fn keep_place(dir: &Path) -> io::Result<()> {
    crate::kept::save(&kept_file(), &Kept { into: Some(dir.to_path_buf()) })
}

/// What goes on, for whoever has the window open.
#[derive(Clone, PartialEq, Debug)]
pub enum News {
    /// It can be found now; so many files, so many bytes.
    Ready(usize, u64),
    /// The other PC is there: on a straight way, or through a relay.
    Here { straight: bool },
    /// The line is gone; it is tried again.
    Gone,
    /// They have everything.
    Taken,
    Trouble(String),
    /// Nothing is sent any more.
    Ended,
}

/// How the other PC is found.
#[derive(Clone)]
enum Net {
    World,
    /// Over the internet too, but only through a relay: opens no door here.
    #[cfg(test)]
    Relayed,
    /// Only on this PC, for tests: where the one who sends can be reached.
    #[cfg(test)]
    Here(Arc<Local>),
}

#[cfg(test)]
#[derive(Default)]
struct Local {
    at: Mutex<Option<EndpointAddr>>,
    /// The line that is used next breaks.
    cut: AtomicBool,
}

/// Files that wait to be taken. Ends when it is dropped.
pub struct Offer {
    pub code: Code,
    pub progress: Arc<Progress>,
    /// When somebody left who has only a part of it.
    half: Arc<Mutex<Option<Instant>>>,
}

impl Offer {
    /// Whether somebody whose line broke `within` this time may come back for the
    /// rest. It isn't known whether they only stopped it.
    pub fn may_come_back(&self, within: Duration) -> bool {
        self.half.lock().unwrap_or_else(PoisonError::into_inner).is_some_and(|t| t.elapsed() < within)
    }

    /// One without a line to anywhere.
    #[cfg(test)]
    pub fn as_if(code: Code) -> Offer {
        Offer { code, progress: Arc::default(), half: Arc::default() }
    }
}

impl Drop for Offer {
    fn drop(&mut self) {
        self.progress.stop.store(true, Ordering::Relaxed);
    }
}

/// Room for what is on its way: a fast line to the other end of the world. The
/// one who sends takes in little: whoever knows where this PC is can come to the
/// door, also without the code, and is not to fill its memory.
fn how(sends: bool) -> QuicTransportConfig {
    let (one, all) = if sends { (16 << 10, 64 << 10) } else { (8 << 20, 96 << 20) };
    QuicTransportConfig::builder()
        .stream_receive_window(VarInt::from_u32(one))
        .receive_window(VarInt::from_u32(all))
        .send_window(48 << 20)
        // More only for those who have the code; and nobody asks the one who gets.
        .max_concurrent_bidi_streams(VarInt::from_u32(u32::from(sends)))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .build()
}

async fn bind(net: &Net, key: Option<SecretKey>) -> Result<Endpoint, String> {
    let begin = match net {
        Net::World => Endpoint::builder(presets::N0),
        #[cfg(test)]
        Net::Relayed => Endpoint::builder(presets::N0).clear_ip_transports(),
        #[cfg(test)]
        Net::Here(_) => Endpoint::builder(presets::Minimal).relay_mode(iroh::RelayMode::Disabled).clear_ip_transports().bind_addr("127.0.0.1:0").map_err(|e| e.to_string())?,
    };
    let begin = begin.transport_config(how(key.is_some()));
    let begin = match key {
        Some(key) => begin.secret_key(key).alpns(vec![SPEAKS.to_vec()]),
        None => begin,
    };
    begin.bind().await.map_err(|e| e.to_string())
}

/// Two threads are enough: they only pass on what is read and written elsewhere.
fn on_own_thread(name: &str, work: impl Future<Output = ()> + Send + 'static) -> io::Result<()> {
    let own = tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name(name).enable_all().build()?;
    std::thread::Builder::new().name(name.into()).spawn(move || {
        own.block_on(work);
        // A read that hangs is not waited for.
        own.shutdown_timeout(Duration::from_secs(2));
    })?;
    Ok(())
}

async fn stopped(progress: &Progress) {
    while !progress.stop.load(Ordering::Relaxed) {
        sleep(Duration::from_millis(100)).await;
    }
}

/// One line of the list: short names, as there may be very many.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Item {
    #[serde(rename = "n")]
    name: String,
    #[serde(rename = "s", default)]
    size: u64,
    /// Seconds since 1970.
    #[serde(rename = "m", default)]
    modified: u64,
    #[serde(rename = "d", default)]
    is_dir: bool,
}

fn seconds(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

// ---------------------------------------------------------------------------
// Sending
// ---------------------------------------------------------------------------

struct Guest {
    lines: usize,
    straight: Option<bool>,
    has_all: bool,
}

struct Shop {
    proof: [u8; 32],
    items: Vec<Item>,
    /// The same as it goes out.
    listed: (u8, Vec<u8>),
    files: Vec<PathBuf>,
    progress: Arc<Progress>,
    guests: Mutex<HashMap<EndpointId, Guest>>,
    half: Arc<Mutex<Option<Instant>>>,
    tell: Box<dyn Fn(News) + Send + Sync>,
}

/// Offers these files to whoever has the code.
pub fn offer(files: Vec<PathBuf>, tell: impl Fn(News) + Send + Sync + 'static) -> io::Result<Offer> {
    offer_in(Net::World, files, tell)
}

fn offer_in(net: Net, files: Vec<PathBuf>, tell: impl Fn(News) + Send + Sync + 'static) -> io::Result<Offer> {
    let (code, progress, half) = (Code::new()?, Arc::new(Progress::default()), Arc::default());
    let (own, its, left) = (code.clone(), progress.clone(), Arc::clone(&half));
    on_own_thread("away", async move {
        let tell: Box<dyn Fn(News) + Send + Sync> = Box::new(tell);
        let last = match serve(&net, &own, files, its, left, tell).await {
            Ok(tell) => tell,
            Err((why, tell)) => {
                tell(News::Trouble(why));
                tell
            }
        };
        last(News::Ended);
    })?;
    Ok(Offer { code, progress, half })
}

type Tell = Box<dyn Fn(News) + Send + Sync>;

async fn serve(net: &Net, code: &Code, files: Vec<PathBuf>, progress: Arc<Progress>, half: Arc<Mutex<Option<Instant>>>, tell: Tell) -> Result<Tell, (String, Tell)> {
    let listed = spawn_blocking(move || list(&files)).await;
    let Listed { items, files, sent } = match listed {
        Ok(Ok(all)) => all,
        Ok(Err(why)) => return Err((why, tell)),
        Err(e) => return Err((e.to_string(), tell)),
    };
    let size = items.iter().map(|i| i.size).sum();
    progress.total.store(size, Ordering::Relaxed);
    let door = match bind(net, Some(code.key())).await {
        Ok(door) => door,
        Err(why) => return Err((why, tell)),
    };
    let count = items.iter().filter(|i| !i.is_dir).count();
    let shop = Arc::new(Shop { proof: code.proof(), items, listed: sent, files, progress, guests: Mutex::default(), half, tell });
    match net {
        Net::World => {
            // Without the internet it goes on trying: one may only have to wait.
            tokio::select! {
                () = door.online() => {}
                () = async { sleep(PATIENCE).await; (shop.tell)(News::Trouble("This PC isn't online.".into())); door.online().await } => {}
                () = stopped(&shop.progress) => {}
            }
        }
        #[cfg(test)]
        Net::Relayed => drop(timeout(PATIENCE, door.online()).await),
        #[cfg(test)]
        Net::Here(own) => *own.at.lock().unwrap() = door.bound_sockets().first().map(|s| EndpointAddr::new(door.id()).with_ip_addr(*s)),
    }
    (shop.tell)(News::Ready(count, size));
    let mut all = JoinSet::new();
    let strangers = Arc::new(Semaphore::new(STRANGERS));
    loop {
        tokio::select! {
            () = stopped(&shop.progress) => break,
            guest = door.accept() => match (guest, strangers.clone().try_acquire_owned()) {
                (Some(guest), Ok(place)) => drop(all.spawn(host(shop.clone(), guest, place))),
                (Some(guest), Err(_)) => guest.refuse(),
                (None, _) => break,
            },
            Some(_) = all.join_next() => {}
        }
    }
    // They are told that it wasn't the line.
    let _ = timeout(Duration::from_secs(1), async { while all.join_next().await.is_some() {} }).await;
    all.shutdown().await;
    let _ = timeout(Duration::from_secs(3), door.close()).await;
    match Arc::try_unwrap(shop) {
        Ok(shop) => Ok(shop.tell),
        // A read still has it: nobody has to hear anything more.
        Err(shop) => {
            (shop.tell)(News::Ended);
            Ok(Box::new(|_| {}))
        }
    }
}

/// What is offered, where each of them lies, and the list as it goes out.
struct Listed {
    items: Vec<Item>,
    files: Vec<PathBuf>,
    sent: (u8, Vec<u8>),
}

fn list(files: &[PathBuf]) -> Result<Listed, String> {
    let mut jobs = archive::gather(files).map_err(|e| e.words())?;
    // Folders have their names first: a file beside one gives way.
    jobs.sort_by_key(|j| !j.is_dir);
    let (mut items, mut files) = (Vec::with_capacity(jobs.len()), Vec::with_capacity(jobs.len()));
    let mut taken = HashSet::new();
    for j in jobs {
        let known = if j.is_dir { None } else { Some(std::fs::metadata(long(j.path())).map_err(|e| format!("{}: {e}", crate::lang::named(&j.name)))?) };
        items.push(Item { name: name_there(&j.name, j.is_dir, &mut taken), size: known.as_ref().map_or(0, |m| m.len()), modified: known.and_then(|m| m.modified().ok()).map_or(0, seconds), is_dir: j.is_dir });
        files.push(j.path().to_path_buf());
    }
    let sent = serde_json::to_vec(&items).map_err(|e| e.to_string())?;
    if items.len() > MOST_FILES || sent.len() > LONGEST_LIST {
        return Err("These are too many files for one time. Pack them first.".into());
    }
    Ok(Listed { items, files, sent: shrunk(sent) })
}

/// The name it gets on the other PC. `a.` and `a` are two files here and would
/// be one there: the second gets a number.
fn name_there(name: &str, is_dir: bool, taken: &mut HashSet<String>) -> String {
    let as_it_lands = |n: &str| archive::inside(n).map_or_else(|| n.to_lowercase(), |p| p.to_string_lossy().to_lowercase());
    // What two folders of one name hold comes together.
    if taken.insert(as_it_lands(name)) || is_dir {
        return name.to_string();
    }
    let (folder, file) = name.rsplit_once('/').map_or(("", name), |(d, f)| (&name[..=d.len()], f));
    let file = file.trim_end_matches(['.', ' ']);
    let (stem, end) = file.rfind('.').filter(|i| *i > 0).map_or((file, ""), |i| file.split_at(i));
    (2..).map(|n| format!("{folder}{stem} ({n}){end}")).find(|n| taken.insert(as_it_lands(n))).unwrap_or_default()
}

fn guests(shop: &Shop) -> std::sync::MutexGuard<'_, HashMap<EndpointId, Guest>> {
    shop.guests.lock().unwrap_or_else(PoisonError::into_inner)
}

fn close(line: &Connection, why: u32) {
    line.close(VarInt::from_u32(why), b"");
}

/// One line of somebody who may have the code.
async fn host(shop: Arc<Shop>, guest: Incoming, place: OwnedSemaphorePermit) {
    let Ok(Ok(line)) = timeout(SHOWS_IT_IN, async { guest.await }).await else { return };
    if !knows(&shop, &line).await {
        // Whoever only tries has to wait.
        sleep(Duration::from_millis(500)).await;
        return close(&line, WRONG_CODE);
    }
    drop(place);
    line.set_max_concurrent_bi_streams(VarInt::from_u32(ASKS));
    let who = line.remote_id();
    let welcome = {
        let mut all = guests(&shop);
        let others = all.values().filter(|g| g.lines > 0).count();
        let is_there = all.get(&who).is_some_and(|g| g.lines > 0);
        if !is_there && others == 0 && !all.contains_key(&who) {
            // Somebody new: the bar begins anew.
            shop.progress.done.store(0, Ordering::Relaxed);
        }
        let fits = is_there || others < GUESTS;
        if fits {
            all.entry(who).or_insert(Guest { lines: 0, straight: None, has_all: false }).lines += 1;
        }
        fits
    };
    if !welcome {
        return close(&line, FULL);
    }
    let mut answers = JoinSet::new();
    // Also while there is always something to do.
    let mut now_and_then = interval(Duration::from_millis(500));
    loop {
        tokio::select! {
            () = stopped(&shop.progress) => {
                close(&line, STOPPED);
                break;
            }
            asked = line.accept_bi() => match asked {
                Ok((to, from)) => drop(answers.spawn(answer(shop.clone(), who, to, from))),
                Err(_) => break,
            },
            _ = now_and_then.tick() => tell_the_way(&shop, who, &line),
            Some(_) = answers.join_next() => {}
        }
    }
    answers.shutdown().await;
    let (gone, others_have_it) = {
        let mut all = guests(&shop);
        let gone = all.get_mut(&who).is_some_and(|g| {
            g.lines = g.lines.saturating_sub(1);
            g.straight = g.straight.filter(|_| g.lines > 0);
            g.lines == 0 && !g.has_all
        });
        (gone, all.values().all(|g| g.lines == 0 || g.has_all) && all.values().any(|g| g.has_all))
    };
    if gone {
        *shop.half.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    }
    if gone && !shop.progress.stop.load(Ordering::Relaxed) {
        // Perhaps they only stopped it: then those who have it were the last.
        (shop.tell)(if others_have_it { News::Taken } else { News::Gone });
    }
}

/// The first thing on every line. All of it is compared, so the time it takes
/// says nothing.
async fn knows(shop: &Shop, line: &Connection) -> bool {
    let first = async {
        let (mut to, mut from) = line.accept_bi().await.ok()?;
        let mut said = [0u8; 32];
        from.read_exact(&mut said).await.ok()?;
        let same = said.iter().zip(shop.proof).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
        if same {
            to.write_all(&[PLAIN]).await.ok()?;
            to.finish().ok()?;
        }
        Some(same)
    };
    timeout(SHOWS_IT_IN, first).await.ok().flatten().unwrap_or(false)
}

fn is_straight(line: &Connection) -> Option<bool> {
    line.paths().iter().find(|p| p.is_selected()).map(|p| p.is_ip())
}

fn tell_the_way(shop: &Shop, who: EndpointId, line: &Connection) {
    let Some(straight) = is_straight(line) else { return };
    let is_news = guests(shop).get_mut(&who).is_some_and(|g| !g.has_all && g.straight.replace(straight) != Some(straight));
    if is_news {
        (shop.tell)(News::Here { straight });
    }
}

async fn answer(shop: Arc<Shop>, who: EndpointId, mut to: SendStream, mut from: RecvStream) {
    let Ok(asked) = from.read_to_end(1 + FILES_AT_ONCE * Part::LONG).await else { return };
    let (kind, body) = match asked.split_first() {
        Some((&LIST, _)) => {
            reply(&mut to, shop.listed.0, &shop.listed.1).await;
            return;
        }
        Some((&PIECES, rest)) => {
            let (own, parts) = (shop.clone(), Part::read(rest));
            match spawn_blocking(move || parts.ok_or_else(String::new).and_then(|p| read(&own, &p))).await {
                Ok(Ok((len, data))) => {
                    if reply(&mut to, data.0, &data.1).await && to.stopped().await.is_ok_and(|why| why.is_none()) {
                        shop.progress.done.fetch_add(len, Ordering::Relaxed);
                    }
                    return;
                }
                Ok(Err(why)) => {
                    if !why.is_empty() {
                        (shop.tell)(News::Trouble(why.clone()));
                    }
                    (TROUBLE, why.into_bytes())
                }
                Err(_) => return,
            }
        }
        Some((&HAVE_ALL, _)) => {
            // Somebody else may be in the middle of it: then it isn't over yet.
            let is_over = {
                let mut all = guests(&shop);
                if let Some(g) = all.get_mut(&who) {
                    g.has_all = true;
                }
                if all.values().all(|g| g.has_all) {
                    *shop.half.lock().unwrap_or_else(PoisonError::into_inner) = None;
                }
                all.values().all(|g| g.lines == 0 || g.has_all)
            };
            if is_over {
                shop.progress.done.store(shop.progress.total.load(Ordering::Relaxed), Ordering::Relaxed);
                (shop.tell)(News::Taken);
            }
            (PLAIN, Vec::new())
        }
        _ => return,
    };
    reply(&mut to, kind, &body).await;
}

async fn reply(to: &mut SendStream, kind: u8, body: &[u8]) -> bool {
    to.write_all(&[kind]).await.is_ok() && to.write_all(body).await.is_ok() && to.finish().is_ok()
}

/// A part of a file: which one, from where on, and how much.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Part {
    file: u32,
    from: u64,
    len: u32,
}

impl Part {
    const LONG: usize = 16;

    fn write(all: &[Part]) -> Vec<u8> {
        all.iter().fold(vec![PIECES], |mut out, p| {
            out.extend_from_slice(&p.file.to_le_bytes());
            out.extend_from_slice(&p.from.to_le_bytes());
            out.extend_from_slice(&p.len.to_le_bytes());
            out
        })
    }

    /// None: not what one of ours asks for.
    fn read(bytes: &[u8]) -> Option<Vec<Part>> {
        let one = |b: &[u8]| Some(Part { file: u32::from_le_bytes(b.get(..4)?.try_into().ok()?), from: u64::from_le_bytes(b.get(4..12)?.try_into().ok()?), len: u32::from_le_bytes(b.get(12..16)?.try_into().ok()?) });
        let all: Vec<Part> = bytes.chunks(Part::LONG).map(one).collect::<Option<_>>()?;
        let size: u64 = all.iter().map(|p| u64::from(p.len)).sum();
        (!all.is_empty() && all.len() <= FILES_AT_ONCE && size <= PIECE as u64).then_some(all)
    }
}

/// How much these are, and them as they go out.
fn read(shop: &Shop, parts: &[Part]) -> Result<(u64, (u8, Vec<u8>)), String> {
    let mut all = Vec::with_capacity(parts.iter().map(|p| p.len as usize).sum());
    for p in parts {
        let (item, path) = shop.items.get(p.file as usize).zip(shop.files.get(p.file as usize)).filter(|(i, _)| !i.is_dir).ok_or_else(String::new)?;
        let changed = || format!("{} was changed meanwhile, so it can't be sent.", crate::lang::named(&item.name));
        let file = File::open(long(path)).map_err(|_| changed())?;
        let is_same = file.metadata().is_ok_and(|m| m.len() == item.size && m.modified().map_or(0, seconds) == item.modified);
        if !is_same || p.from.saturating_add(u64::from(p.len)) > item.size {
            return Err(changed());
        }
        let begin = all.len();
        all.resize(begin + p.len as usize, 0);
        read_at(&file, &mut all[begin..], p.from).map_err(|_| changed())?;
    }
    Ok((all.len() as u64, shrunk(all)))
}

fn read_at(file: &File, mut to: &mut [u8], mut at: u64) -> io::Result<()> {
    while !to.is_empty() {
        match file.seek_read(to, at)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => {
                to = &mut to[n..];
                at += n as u64;
            }
        }
    }
    Ok(())
}

/// Packed where that makes it clearly smaller: a first bit of it tells. Films,
/// pictures and archives go as they are, and cost no time.
fn shrunk(all: Vec<u8>) -> (u8, Vec<u8>) {
    const TRY: usize = 32 << 10;
    let pack = |what: &[u8]| {
        let mut out = flate2::write::DeflateEncoder::new(Vec::with_capacity(what.len() / 2), flate2::Compression::fast());
        out.write_all(what).and_then(|()| out.finish()).ok()
    };
    let is_worth_it = |small: usize, of: usize| small * 10 < of * 8;
    if all.len() < 256 || pack(&all[..all.len().min(TRY)]).is_none_or(|t| !is_worth_it(t.len(), all.len().min(TRY))) {
        return (PLAIN, all);
    }
    match pack(&all) {
        Some(small) if is_worth_it(small.len(), all.len()) => (PACKED, small),
        _ => (PLAIN, all),
    }
}

/// The other way. `most`: what it may become, however little came.
fn grown(kind: u8, body: Vec<u8>, most: usize) -> Option<Vec<u8>> {
    match kind {
        PLAIN => (body.len() <= most).then_some(body),
        PACKED => {
            let mut out = Vec::new();
            let mut from = flate2::read::DeflateDecoder::new(&body[..]).take(most as u64 + 1);
            (from.read_to_end(&mut out).is_ok() && out.len() <= most).then_some(out)
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Getting
// ---------------------------------------------------------------------------

/// Why something didn't come.
enum Miss {
    /// The line: it is tried again.
    Line,
    /// For good.
    Never(Fail),
}

fn never(why: &str) -> Miss {
    Miss::Never(Fail::Other(why.into()))
}

const NOT_RIGHT: &str = "The other PC sent something that isn't right.";

/// Takes what waits behind the code into `dir`, and says what came. Nothing
/// that is there is written over; what isn't whole goes away again.
pub fn fetch(code: &Code, dir: &Path, progress: &Arc<Progress>, tell: impl Fn(News) + Send + Sync + 'static) -> Result<Vec<PathBuf>, Fail> {
    fetch_in(Net::World, code, dir, progress, tell)
}

fn fetch_in(net: Net, code: &Code, dir: &Path, progress: &Arc<Progress>, tell: impl Fn(News) + Send + Sync + 'static) -> Result<Vec<PathBuf>, Fail> {
    let own = tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("away").enable_all().build().map_err(|e| Fail::Other(e.to_string()))?;
    let made = Arc::new(OnceLock::new());
    let done = own.block_on(async {
        let me = bind(&net, None).await.map_err(Fail::Other)?;
        let whole = tokio::select! {
            whole = take(&net, &me, code, dir, progress.clone(), Arc::new(tell), made.clone()) => whole,
            () = stopped(progress) => Err(Fail::Cancelled),
        };
        // Once all of it is here nothing throws it away again, also not Stop.
        let done = match whole {
            Ok((plan, line)) => {
                let to = dir.to_path_buf();
                let half = plan.half.clone();
                let there = spawn_blocking(move || plan.settle(&to)).await.unwrap_or_else(|_| vec![half]);
                // They hear that it is all here. If they don't, it is here all the same.
                let _ = timeout(Duration::from_secs(3), asked_for(&line, &[HAVE_ALL], 16)).await;
                close(&line, DONE);
                Ok(there)
            }
            Err(why) => Err(why),
        };
        let _ = timeout(Duration::from_secs(3), me.close()).await;
        done
    });
    // Whatever is being written ends first: then what isn't whole can go.
    own.shutdown_timeout(Duration::from_secs(10));
    if let Some(half) = made.get().filter(|_| done.is_err()) {
        // Only the one that was made for this, a moment ago.
        let _ = std::fs::remove_dir_all(long(half));
    }
    done
}

type Teller = Arc<dyn Fn(News) + Send + Sync>;

/// `made`: the folder where all of it goes until it is whole, once it is there.
async fn take(net: &Net, me: &Endpoint, code: &Code, dir: &Path, progress: Arc<Progress>, tell: Teller, made: Arc<OnceLock<PathBuf>>) -> Result<(Arc<Plan>, Connection), Fail> {
    let until = Instant::now() + LOOKS_FOR;
    let first = loop {
        match reach(net, me, code).await {
            Ok(line) => break line,
            Err(Miss::Never(why)) => return Err(why),
            Err(Miss::Line) if Instant::now() > until => return Err(Fail::Other("Nobody offers files with this code now. Is PixelR still open there?".into())),
            Err(Miss::Line) => sleep(TRIES_AGAIN).await,
        }
    };
    let items = match asked_for(&first, &[LIST], LONGEST_LIST).await {
        Ok(list) => serde_json::from_slice::<Vec<Item>>(&list).map_err(|_| Fail::Other(NOT_RIGHT.into()))?,
        Err(Miss::Never(why)) => return Err(why),
        Err(Miss::Line) => return Err(Fail::Other("The line to the other PC broke.".into())),
    };
    let room = dir.to_path_buf();
    let plan = Arc::new(spawn_blocking(move || Plan::new(items, &room, &made)).await.map_err(|e| Fail::Other(e.to_string()))??);
    progress.total.store(plan.items.iter().map(|i| i.size).sum(), Ordering::Relaxed);
    (tell)(News::Ready(plan.items.iter().filter(|i| !i.is_dir).count(), progress.total.load(Ordering::Relaxed)));
    let left = Arc::new(Mutex::new(plan.batches()));
    let mut line = first;
    loop {
        match all_of_it(net, me, code, line, &plan, &left, &progress, &tell).await {
            Ok(last) => return Ok((plan, last)),
            Err(Miss::Never(why)) => return Err(why),
            Err(Miss::Line) => {}
        }
        (tell)(News::Gone);
        line = loop {
            match reach(net, me, code).await {
                Ok(line) => break line,
                Err(Miss::Never(why)) => return Err(why),
                // For as long as the user wants: Stop ends it.
                Err(Miss::Line) => sleep(TRIES_AGAIN).await,
            }
        };
    }
}

/// A line to the other PC that knows we have the code.
async fn reach(net: &Net, me: &Endpoint, code: &Code) -> Result<Connection, Miss> {
    let to = match net {
        Net::World => EndpointAddr::from(code.key().public()),
        #[cfg(test)]
        Net::Relayed => EndpointAddr::from(code.key().public()),
        #[cfg(test)]
        Net::Here(own) => own.at.lock().unwrap().clone().filter(|a| a.id == code.key().public()).ok_or(Miss::Line)?,
    };
    let line = timeout(PATIENCE, me.connect(to, SPEAKS)).await.map_err(|_| Miss::Line)?.map_err(|_| Miss::Line)?;
    match timeout(PATIENCE, asked_for(&line, &code.proof(), 16)).await {
        Ok(Ok(_)) => Ok(line),
        Ok(Err(why)) => Err(why),
        Err(_) => Err(Miss::Line),
    }
}

/// What a broken line means.
fn why(line: &Connection) -> Miss {
    match line.close_reason() {
        Some(ConnectionError::ApplicationClosed(c)) => match u32::try_from(c.error_code.into_inner()).unwrap_or(DONE) {
            STOPPED => never("They stopped sending."),
            WRONG_CODE => never("This code isn't right."),
            FULL => never("Too many are taking these files now. Try again later."),
            _ => Miss::Line,
        },
        _ => Miss::Line,
    }
}

/// Asks, and gives back what was answered.
async fn asked_for(line: &Connection, what: &[u8], most: usize) -> Result<Vec<u8>, Miss> {
    let talk = async {
        let (mut to, mut from) = line.open_bi().await.ok()?;
        to.write_all(what).await.ok()?;
        to.finish().ok()?;
        // Packed it is never longer than plain: more than that isn't ours.
        from.read_to_end(most + 1).await.ok()
    };
    let Some(mut all) = talk.await else { return Err(why(line)) };
    if all.is_empty() {
        return Err(why(line));
    }
    let kind = all[0];
    all.drain(..1);
    if kind == TROUBLE {
        return Err(Miss::Never(Fail::Other(if all.is_empty() { NOT_RIGHT.into() } else { String::from_utf8_lossy(&all).chars().take(400).collect() })));
    }
    grown(kind, all, most).ok_or_else(|| never(NOT_RIGHT))
}

/// How many pieces are asked for at once: more as long as they come quickly,
/// fewer when they take long. So a line is full, and never far behind.
struct Gate {
    lets: AtomicUsize,
    /// The line is gone: nobody waits any more.
    over: AtomicBool,
}

impl Gate {
    fn new() -> Gate {
        Gate { lets: AtomicUsize::new(AT_FIRST), over: AtomicBool::new(false) }
    }

    const QUICK: Duration = Duration::from_secs(2);
    const SLOW: Duration = Duration::from_secs(6);

    fn came_in(&self, took: Duration) {
        let next = |n: usize| {
            if took < Gate::QUICK {
                (n + 1).min(AT_ONCE)
            } else if took > Gate::SLOW {
                n.saturating_sub(1).max(AT_LEAST)
            } else {
                n
            }
        };
        let _ = self.lets.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| Some(next(n)));
    }

    fn lets(&self, which: usize) -> bool {
        which < self.lets.load(Ordering::Relaxed)
    }
}

/// Everything that is left, over several lines. Ends with one of them, or when
/// they broke; what didn't come is in `left` again.
#[allow(clippy::too_many_arguments)]
async fn all_of_it(net: &Net, me: &Endpoint, code: &Code, first: Connection, plan: &Arc<Plan>, left: &Arc<Mutex<VecDeque<Vec<Part>>>>, progress: &Arc<Progress>, tell: &Teller) -> Result<Connection, Miss> {
    let lines = Arc::new(RwLock::new(vec![first.clone()]));
    let turn = Arc::new(AtomicUsize::new(0));
    let gate = Arc::new(Gate::new());
    let mut work = JoinSet::new();
    for which in 0..AT_ONCE {
        let (lines, turn, plan, left, progress, gate) = (lines.clone(), turn.clone(), plan.clone(), left.clone(), progress.clone(), gate.clone());
        #[cfg(test)]
        let net = net.clone();
        work.spawn(async move {
            loop {
                while !gate.lets(which) {
                    if gate.over.load(Ordering::Relaxed) || left.lock().unwrap_or_else(PoisonError::into_inner).is_empty() {
                        return Ok(());
                    }
                    sleep(Duration::from_millis(20)).await;
                }
                let begun = Instant::now();
                let Some(batch) = left.lock().unwrap_or_else(PoisonError::into_inner).pop_front() else { return Ok(()) };
                let line = {
                    let all = lines.read().unwrap_or_else(PoisonError::into_inner);
                    all[turn.fetch_add(1, Ordering::Relaxed) % all.len()].clone()
                };
                #[cfg(test)]
                if let Net::Here(own) = &net
                    && own.cut.swap(false, Ordering::Relaxed)
                {
                    close(&line, DONE);
                }
                let size: usize = batch.iter().map(|p| p.len as usize).sum();
                match asked_for(&line, &Part::write(&batch), size).await {
                    Ok(data) if data.len() == size => {
                        gate.came_in(begun.elapsed());
                        let (own, count) = (plan.clone(), progress.clone());
                        match spawn_blocking(move || own.write(&batch, &data).map(|()| count.done.fetch_add(size as u64, Ordering::Relaxed))).await {
                            Ok(Ok(_)) => {}
                            Ok(Err(e)) => return Err(Miss::Never(e)),
                            Err(e) => return Err(Miss::Never(Fail::Other(e.to_string()))),
                        }
                    }
                    Ok(_) => return Err(never(NOT_RIGHT)),
                    Err(miss) => {
                        left.lock().unwrap_or_else(PoisonError::into_inner).push_front(batch);
                        return Err(miss);
                    }
                }
            }
        });
    }
    let mut more = JoinSet::new();
    let mut way = None;
    let mut wanted = LINES - 1;
    let mut now_and_then = interval(Duration::from_millis(300));
    let done = loop {
        tokio::select! {
            one = work.join_next() => match one {
                None => break Ok(first.clone()),
                Some(Ok(Ok(()))) => {}
                Some(Ok(Err(miss))) => break Err(miss),
                Some(Err(e)) => break Err(Miss::Never(Fail::Other(e.to_string()))),
            },
            Some(line) = more.join_next() => if let Ok(Ok(line)) = line {
                lines.write().unwrap_or_else(PoisonError::into_inner).push(line);
            },
            _ = now_and_then.tick() => {
                let now = is_straight(&first);
                if now.is_some() && now != way {
                    way = now;
                    (tell)(News::Here { straight: now == Some(true) });
                }
                // Through a relay more lines bring nothing: it lets through what it lets through.
                if now == Some(true) && wanted > 0 {
                    wanted -= 1;
                    let (net, me, code) = (net.clone(), me.clone(), code.clone());
                    more.spawn(async move { reach(&net, &me, &code).await });
                }
            }
        }
    };
    // Those that still wait for an answer give back what they had asked for.
    if done.is_err() {
        gate.over.store(true, Ordering::Relaxed);
        for line in lines.read().unwrap_or_else(PoisonError::into_inner).iter() {
            close(line, DONE);
        }
        while work.join_next().await.is_some() {}
    }
    more.shutdown().await;
    done
}

/// What comes, and where it goes until it is whole.
struct Plan {
    items: Vec<Item>,
    half: PathBuf,
    paths: Vec<PathBuf>,
    /// How many parts of each file are still to come.
    missing: Vec<AtomicU32>,
}

impl Plan {
    /// Looks through what the other PC says it has, and makes room for it: the
    /// names come from somebody else, so none leads out of the folder.
    fn new(items: Vec<Item>, dir: &Path, made: &OnceLock<PathBuf>) -> Result<Plan, Fail> {
        if items.is_empty() || items.len() > MOST_FILES {
            return Err(Fail::Other(NOT_RIGHT.into()));
        }
        let size = items.iter().try_fold(0u64, |n, i| n.checked_add(i.size)).ok_or_else(|| Fail::Other(NOT_RIGHT.into()))?;
        if archive::free_room(dir).is_some_and(|free| size > free) {
            return Err(Fail::NoRoom);
        }
        let half = archive::unused(dir, "PixelR", ".part");
        let paths = items.iter().map(|i| archive::inside(&i.name).filter(|p| !p.as_os_str().is_empty()).map(|p| half.join(p))).collect::<Option<Vec<_>>>().ok_or(Fail::Escapes)?;
        let other = |e: io::Error| Fail::Other(e.to_string());
        // Not one that is there already: whatever is in that isn't ours.
        std::fs::create_dir(long(&half)).map_err(other)?;
        let _ = made.set(half.clone());
        for (item, path) in items.iter().zip(&paths) {
            let folder = if item.is_dir { Some(path.as_path()) } else { path.parent() };
            if let Some(folder) = folder {
                std::fs::create_dir_all(long(folder)).map_err(other)?;
            }
            // Those that come in several parts are there from the beginning.
            if item.size > PIECE as u64 {
                File::create_new(long(path)).and_then(|f| f.set_len(item.size)).map_err(other)?;
            }
        }
        let missing = items.iter().map(|i| AtomicU32::new(u32::try_from(i.size.div_ceil(PIECE as u64)).unwrap_or(u32::MAX).max(1))).collect();
        Ok(Plan { items, half, paths, missing })
    }

    /// What is asked for, one after the other: small files together.
    fn batches(&self) -> VecDeque<Vec<Part>> {
        let (mut out, mut now, mut size) = (VecDeque::new(), Vec::new(), 0);
        for (i, item) in self.items.iter().enumerate().filter(|(_, i)| !i.is_dir) {
            let file = i as u32;
            if item.size > PIECE as u64 {
                let parts = item.size.div_ceil(PIECE as u64);
                out.extend((0..parts).map(|n| {
                    let from = n * PIECE as u64;
                    vec![Part { file, from, len: (item.size - from).min(PIECE as u64) as u32 }]
                }));
                continue;
            }
            if now.len() == FILES_AT_ONCE || size + item.size > PIECE as u64 {
                out.push_back(std::mem::take(&mut now));
                size = 0;
            }
            now.push(Part { file, from: 0, len: item.size as u32 });
            size += item.size;
        }
        out.extend((!now.is_empty()).then_some(now));
        out
    }

    fn write(&self, batch: &[Part], data: &[u8]) -> Result<(), Fail> {
        let mut at = 0;
        for p in batch {
            let (i, len) = (p.file as usize, p.len as usize);
            let (item, path) = (&self.items[i], &self.paths[i]);
            let some = &data[at..at + len];
            at += len;
            let written = if item.size > PIECE as u64 {
                OpenOptions::new().write(true).open(long(path)).and_then(|f| write_at(&f, some, p.from))
            } else {
                File::create_new(long(path)).and_then(|mut f| f.write_all(some))
            };
            written.map_err(|e| Fail::Other(e.to_string()))?;
            if self.missing[i].fetch_sub(1, Ordering::Relaxed) == 1 {
                self.finish(item, path).map_err(|e| Fail::Other(e.to_string()))?;
            }
        }
        Ok(())
    }

    /// Its time as it was there, and the note that it isn't from here: without
    /// that Windows wouldn't warn of a program, so it is no small thing.
    fn finish(&self, item: &Item, path: &Path) -> io::Result<()> {
        archive::note(&long(path), archive::FROM_ELSEWHERE)?;
        let when = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(item.modified)).filter(|_| item.modified > 0);
        if let Some(when) = when {
            let _ = OpenOptions::new().write(true).open(long(path)).and_then(|f| f.set_modified(when));
        }
        Ok(())
    }

    /// All of it is there: into the folder itself, under names that are free.
    /// What can't be moved is whole too, and stays where it is.
    fn settle(&self, dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stays = false;
        let Ok(tops) = std::fs::read_dir(long(&self.half)) else { return vec![self.half.clone()] };
        let mut tops: Vec<PathBuf> = tops.filter_map(|e| Some(self.half.join(e.ok()?.file_name()))).collect();
        tops.sort();
        for top in tops {
            let name = top.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let (stem, end) = if top.is_dir() { (name.as_str(), "") } else { name.rfind('.').filter(|i| *i > 0).map_or((name.as_str(), ""), |i| name.split_at(i)) };
            let to = archive::unused(dir, stem, end);
            if archive::renamed(&long(&top), &long(&to), archive::PATIENCE) {
                out.push(to);
            } else {
                stays = true;
            }
        }
        if stays {
            out.push(self.half.clone());
        } else {
            // Only when it is empty.
            let _ = std::fs::remove_dir(long(&self.half));
        }
        out
    }
}

fn write_at(file: &File, mut from: &[u8], mut at: u64) -> io::Result<()> {
    while !from.is_empty() {
        let n = file.seek_write(from, at)?;
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        from = &from[n..];
        at += n as u64;
    }
    Ok(())
}

/// How fast it goes, over the last few seconds, and how long it still takes.
#[derive(Default, Clone, Debug)]
pub struct Pace(VecDeque<(Instant, u64)>);

impl Pace {
    const OVER: Duration = Duration::from_secs(4);

    pub fn see(&mut self, now: Instant, done: u64) {
        // Somebody new begins at nothing.
        if self.0.back().is_some_and(|(_, d)| *d > done) {
            self.0.clear();
        }
        self.0.push_back((now, done));
        while self.0.len() > 2 && self.0.front().is_some_and(|(t, _)| now.duration_since(*t) > Pace::OVER) {
            self.0.pop_front();
        }
    }

    /// Bytes in a second; None: nothing came lately, or it only began.
    pub fn speed(&self) -> Option<u64> {
        let ((t0, d0), (t1, d1)) = (self.0.front()?, self.0.back()?);
        let t = t1.duration_since(*t0).as_secs_f64();
        (t >= 0.8 && d1 > d0).then(|| ((d1 - d0) as f64 / t) as u64)
    }

    /// In seconds.
    pub fn left(&self, total: u64) -> Option<u64> {
        let (speed, done) = (self.speed()?, self.0.back()?.1);
        Some(total.saturating_sub(done) / speed.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn a_code_is_read_however_it_was_typed() {
        for _ in 0..50 {
            let code = Code::new().unwrap();
            let text = code.text();
            assert!(text.len() == 19 && Code::read(&text) == Some(code.clone()), "{text}");
            assert!(Code::read(&text.to_lowercase().replace('-', " ")) == Some(code.clone()));
            assert!(Code::read(&format!("Take it with {text} please")) == Some(code));
        }
        let one = Code::read("0123-4567-89AB-CDEF").unwrap();
        assert!(Code::read("oi23 4567 89ab cdef").unwrap() == one && one.text() == "0123-4567-89AB-CDEF");
        for wrong in ["", "0123", "0123-4567-89AB-CDE", "0123-4567-89AB-CDEFG", "0123-4567-89AB-CD!F", "ছবি"] {
            assert!(Code::read(wrong).is_none(), "{wrong}");
        }
        assert_eq!(format!("{one:?}"), "Code", "it is a secret");
    }

    #[test]
    fn both_make_the_same_keys_and_only_from_the_same_code() {
        let (a, b) = (Code::new().unwrap(), Code::new().unwrap());
        assert_eq!(a.key().public(), Code::read(&a.text()).unwrap().key().public());
        assert!(a.key().public() != b.key().public() && a.proof() != b.proof() && a.proof() != a.key().to_bytes());
    }

    #[test]
    fn only_what_gets_smaller_is_packed() {
        let words = b"the same words again and again, ".repeat(4000);
        let (kind, small) = shrunk(words.clone());
        assert!(kind == PACKED && small.len() < words.len() / 10);
        assert!(grown(kind, small.clone(), words.len()) == Some(words.clone()));
        assert!(grown(kind, small, words.len() - 1).is_none(), "more than was asked for");
        let mut noise = vec![0u8; 100_000];
        unsafe { BCryptGenRandom(None, &mut noise, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().unwrap();
        assert!(shrunk(noise.clone()) == (PLAIN, noise));
        assert!(shrunk(Vec::new()) == (PLAIN, Vec::new()) && grown(7, vec![1], 9).is_none());
    }

    #[test]
    fn nobody_can_ask_for_more_than_a_piece() {
        let part = |file, from, len| Part { file, from, len };
        let some = [part(1, 5, 100), part(7, 1 << 40, 1)];
        assert_eq!(Part::read(&Part::write(&some)[1..]), Some(some.to_vec()));
        assert!(Part::read(&[]).is_none() && Part::read(&[1, 2, 3]).is_none());
        assert!(Part::read(&Part::write(&[part(0, 0, PIECE as u32), part(1, 0, 1)])[1..]).is_none());
        assert!(Part::read(&Part::write(&vec![part(0, 0, 0); FILES_AT_ONCE + 1])[1..]).is_none());
    }

    fn item(name: &str, size: u64) -> Item {
        Item { name: name.into(), size, modified: 0, is_dir: false }
    }

    #[test]
    fn a_list_from_somebody_else_never_leads_out_of_the_folder() {
        let dir = TestDir::new("away names");
        let made = OnceLock::new();
        let plan = |items: Vec<Item>| Plan::new(items, &dir.0, &made);
        for bad in ["../out.txt", "a/../../out.txt", "C:/out.txt", "/out.txt", "", "\\\\pc\\share\\x"] {
            assert!(plan(vec![item("fine.txt", 1), item(bad, 1)]).is_err(), "{bad}");
        }
        assert!(plan(Vec::new()).is_err());
        assert!(matches!(plan(vec![item("a", 1 << 60)]), Err(Fail::NoRoom)));
        assert!(plan(vec![item("a", u64::MAX), item("b", 2)]).is_err());
        assert!(made.get().is_none() && std::fs::read_dir(&dir.0).unwrap().count() == 0, "nothing was made for those");
        // A folder that is called like ours is somebody's: it stays.
        std::fs::create_dir(dir.0.join("PixelR.part")).unwrap();
        std::fs::write(dir.0.join("PixelR.part/mine.txt"), "mine").unwrap();
        // The same name twice, as nobody honest would send it.
        let plan = plan(vec![item("a.txt", 1), item("A.TXT", 1)]).unwrap();
        assert!(made.get().is_some_and(|m| m.ends_with("PixelR (2).part")) && dir.0.join("PixelR.part/mine.txt").exists());
        assert!(plan.write(&plan.batches()[0], b"xy").is_err());
    }

    #[test]
    fn two_names_that_would_be_one_there_stay_two() {
        let mut taken = HashSet::new();
        let mut name = |n: &str, is_dir| name_there(n, is_dir, &mut taken);
        assert_eq!((name("Trip", true), name("Trip/a.txt", false), name("Trip/A.TXT", false)), ("Trip".into(), "Trip/a.txt".into(), "Trip/A (2).TXT".into()));
        assert_eq!((name("Trip/note", false), name("Trip/note.", false), name("Trip/note. ", false)), ("Trip/note".into(), "Trip/note (2)".into(), "Trip/note (3)".into()));
        assert_eq!((name("Trip.", true), name(".git", false), name(".GIT", false)), ("Trip.".into(), ".git".into(), ".GIT (2)".into()));
    }

    #[test]
    fn what_is_whole_is_never_thrown_away() {
        let b = Both::new("away whole");
        let file = b.dir.0.join("a.bin");
        std::fs::write(&file, noise(3 * PIECE, 5)).unwrap();
        let offer = b.offer(vec![file]);
        let progress = Arc::new(Progress::default());
        let its = progress.clone();
        // Stop is pressed the moment the last of it is here.
        std::thread::spawn(move || {
            while its.done.load(Ordering::Relaxed) < 3 * PIECE as u64 {
                std::thread::yield_now();
            }
            its.stop.store(true, Ordering::Relaxed);
        });
        let inbox = b.dir.0.join("in");
        match fetch_in(b.net.clone(), &offer.code, &inbox, &progress, |_| {}) {
            Ok(there) => assert_eq!((there, std::fs::metadata(inbox.join("a.bin")).unwrap().len()), (vec![inbox.join("a.bin")], 3 * PIECE as u64)),
            Err(why) => assert!(matches!(why, Fail::Cancelled) && std::fs::read_dir(&inbox).unwrap().count() == 0, "either all of it or nothing"),
        }
    }

    #[test]
    fn small_files_go_together_and_large_ones_in_pieces() {
        let dir = TestDir::new("away batches");
        let big = PIECE as u64 * 2 + 5;
        let mut items: Vec<Item> = (0..600).map(|i| item(&format!("s/{i}"), 10)).collect();
        items.insert(3, item("big", big));
        items.push(Item { is_dir: true, ..item("empty", 0) });
        let plan = Plan::new(items, &dir.0, &OnceLock::new()).unwrap();
        let all = plan.batches();
        let sizes: Vec<(usize, u64)> = all.iter().map(|b| (b.len(), b.iter().map(|p| u64::from(p.len)).sum())).collect();
        assert_eq!(sizes, [(1, PIECE as u64), (1, PIECE as u64), (1, 5), (256, 2560), (256, 2560), (88, 880)]);
        assert!(all.iter().all(|b| Part::read(&Part::write(b)[1..]).is_some()));
        assert!(dir.0.join("PixelR.part/empty").is_dir());
    }

    #[test]
    fn a_slow_line_is_asked_for_less() {
        let gate = Gate::new();
        (0..200).for_each(|_| gate.came_in(Duration::from_millis(50)));
        assert!(gate.lets(AT_ONCE - 1));
        gate.came_in(Duration::from_secs(4));
        assert!(gate.lets(AT_ONCE - 1), "neither quick nor slow");
        (0..200).for_each(|_| gate.came_in(Duration::from_secs(9)));
        assert!(gate.lets(AT_LEAST - 1) && !gate.lets(AT_LEAST));
    }

    #[test]
    fn the_speed_is_that_of_the_last_seconds() {
        let (t, mut p) = (Instant::now(), Pace::default());
        assert_eq!((p.speed(), p.left(10)), (None, None));
        for i in 0..=100u64 {
            p.see(t + Duration::from_millis(100 * i), i * 1000 * if i > 50 { 1 } else { 0 });
        }
        for i in 101..=150u64 {
            p.see(t + Duration::from_millis(100 * i), i * 1000);
        }
        assert_eq!((p.speed(), p.left(250_000)), (Some(10_000), Some(10)));
        p.see(t + Duration::from_secs(16), 0);
        assert_eq!(p.speed(), None, "somebody new");
    }

    /// Sends over this very PC, without anybody else's.
    struct Both {
        dir: TestDir,
        net: Net,
        news: Arc<Mutex<Vec<News>>>,
    }

    impl Both {
        fn new(name: &str) -> Both {
            let dir = TestDir::new(name);
            std::fs::create_dir(dir.0.join("in")).unwrap();
            Both { dir, net: Net::Here(Arc::default()), news: Arc::default() }
        }

        fn offer(&self, files: Vec<PathBuf>) -> Offer {
            let told = self.news.clone();
            let offer = offer_in(self.net.clone(), files, move |n| told.lock().unwrap().push(n)).unwrap();
            self.until("it is ready", |n| n.iter().any(|n| matches!(n, News::Ready(..))));
            offer
        }

        fn until(&self, what: &str, done: impl Fn(&[News]) -> bool) {
            let end = Instant::now() + Duration::from_secs(40);
            while !done(&self.news.lock().unwrap()) {
                assert!(Instant::now() < end, "never: {what}: {:?}", self.news.lock().unwrap());
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        fn get(&self, code: &Code) -> Result<Vec<PathBuf>, Fail> {
            fetch_in(self.net.clone(), code, &self.dir.0.join("in"), &Arc::default(), |_| {})
        }
    }

    fn noise(len: usize, seed: u32) -> Vec<u8> {
        let mut x = seed | 1;
        (0..len).map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        }).collect()
    }

    #[test]
    fn files_and_folders_arrive_as_they_were() {
        let b = Both::new("away");
        let (film, trip) = (b.dir.0.join("film ছবি.bin"), b.dir.0.join("Trip"));
        let data = noise(5 * PIECE + 123, 7);
        std::fs::write(&film, &data).unwrap();
        std::fs::create_dir_all(trip.join("deep/empty")).unwrap();
        for i in 0..700 {
            std::fs::write(trip.join(format!("deep/{i}.txt")), format!("number {i} ").repeat(i % 40)).unwrap();
        }
        let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        OpenOptions::new().write(true).open(&film).unwrap().set_modified(then).unwrap();
        // One of that name is there already.
        std::fs::write(b.dir.0.join("in/film ছবি.bin"), "mine").unwrap();
        let offer = b.offer(vec![film.clone(), trip.clone()]);
        let there = b.get(&offer.code).map_err(|e| e.words()).unwrap();
        let inbox = b.dir.0.join("in");
        assert_eq!(there, [inbox.join("Trip"), inbox.join("film ছবি (2).bin")]);
        assert_eq!(std::fs::read(inbox.join("film ছবি.bin")).unwrap(), b"mine", "what is there stays");
        let came = inbox.join("film ছবি (2).bin");
        assert!(std::fs::read(&came).unwrap() == data);
        assert_eq!(std::fs::metadata(&came).unwrap().modified().unwrap(), then);
        assert!(std::fs::read_to_string(format!("{}:Zone.Identifier", came.display())).unwrap().contains("ZoneId=3"));
        assert!(inbox.join("Trip/deep/empty").is_dir());
        for i in 0..700 {
            assert_eq!(std::fs::read(inbox.join(format!("Trip/deep/{i}.txt"))).unwrap(), std::fs::read(trip.join(format!("deep/{i}.txt"))).unwrap());
        }
        assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 3, "nothing else is left");
        b.until("they have it", |n| n.contains(&News::Taken));
        assert_eq!(offer.progress.part(), 1.0);
        // Once more, for somebody else.
        assert!(b.get(&offer.code).is_ok());
        drop(offer);
        b.until("it ended", |n| n.contains(&News::Ended));
    }

    #[test]
    fn it_is_over_when_everybody_who_takes_it_has_it() {
        let b = Both::new("away two");
        let file = b.dir.0.join("a.bin");
        std::fs::write(&file, noise(3 * PIECE, 5)).unwrap();
        let offer = b.offer(vec![file]);
        // One is in the middle of it, and slow.
        let own = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let (me, line) = own.block_on(async {
            let Net::Here(there) = &b.net else { panic!() };
            let to = there.at.lock().unwrap().clone().unwrap();
            let me = bind(&b.net, None).await.unwrap();
            let line = me.connect(to, SPEAKS).await.unwrap();
            assert!(asked_for(&line, &offer.code.proof(), 16).await.is_ok() && asked_for(&line, &[LIST], 1 << 20).await.is_ok());
            (me, line)
        });
        assert!(b.get(&offer.code).is_ok(), "another one is quicker");
        std::thread::sleep(Duration::from_millis(300));
        assert!(!b.news.lock().unwrap().contains(&News::Taken), "the first one still needs it");
        own.block_on(async {
            assert!(asked_for(&line, &[HAVE_ALL], 16).await.is_ok());
            close(&line, DONE);
            me.close().await;
        });
        b.until("both have it", |n| n.contains(&News::Taken));
        assert!(!offer.may_come_back(PATIENCE), "nobody needs anything more");
        // A third one begins, and leaves in the middle: it isn't waited for as if
        // nobody had it, but it may come back.
        b.news.lock().unwrap().clear();
        own.block_on(async {
            let Net::Here(there) = &b.net else { panic!() };
            let to = there.at.lock().unwrap().clone().unwrap();
            let me = bind(&b.net, None).await.unwrap();
            let line = me.connect(to, SPEAKS).await.unwrap();
            assert!(asked_for(&line, &offer.code.proof(), 16).await.is_ok() && asked_for(&line, &[LIST], 1 << 20).await.is_ok());
            me.close().await;
        });
        b.until("the others have it all the same", |n| n.contains(&News::Taken));
        assert!(!b.news.lock().unwrap().contains(&News::Gone));
        assert!(offer.may_come_back(PATIENCE) && !offer.may_come_back(Duration::ZERO));
    }

    #[test]
    fn without_the_code_nobody_gets_anything() {
        let b = Both::new("away code");
        let file = b.dir.0.join("a.txt");
        std::fs::write(&file, "secret").unwrap();
        let offer = b.offer(vec![file]);
        // Somebody who knows where it is, but not the code.
        let own = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        own.block_on(async {
            let Net::Here(own) = &b.net else { return };
            let to = own.at.lock().unwrap().clone().unwrap();
            let me = bind(&b.net, None).await.unwrap();
            for first in [vec![LIST], Code::new().unwrap().proof().to_vec()] {
                let line = me.connect(to.clone(), SPEAKS).await.unwrap();
                assert!(asked_for(&line, &first, 1 << 20).await.is_err());
                assert!(asked_for(&line, &[LIST], 1 << 20).await.is_err());
            }
            me.close().await;
        });
        assert!(!b.news.lock().unwrap().iter().any(|n| matches!(n, News::Here { .. } | News::Taken)));
        drop(offer);
    }

    #[test]
    fn it_goes_on_where_it_was_when_the_line_breaks() {
        let b = Both::new("away again");
        let file = b.dir.0.join("big.bin");
        let data = noise(200 * PIECE, 3);
        std::fs::write(&file, &data).unwrap();
        let offer = b.offer(vec![file]);
        let (net, code, inbox, progress) = (b.net.clone(), offer.code.clone(), b.dir.0.join("in"), Arc::new(Progress::default()));
        let its = progress.clone();
        let gone = Arc::new(AtomicUsize::new(0));
        let seen = gone.clone();
        let own = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let there = own.block_on(async move {
            let to = inbox.clone();
            let Net::Here(local) = net.clone() else { unreachable!() };
            let me = bind(&net, None).await.unwrap();
            let getting = take(&net, &me, &code, &inbox, its.clone(), Arc::new(move |n| {
                if n == News::Gone {
                    seen.fetch_add(1, Ordering::Relaxed);
                }
            }), Arc::default());
            // Cuts a line once a part of it is here.
            let cut = async {
                while its.done.load(Ordering::Relaxed) < 5 * PIECE as u64 {
                    sleep(Duration::from_millis(1)).await;
                }
                local.cut.store(true, Ordering::Relaxed);
                std::future::pending::<()>().await;
            };
            let (plan, line) = tokio::select! { done = getting => done.map_err(|e| e.words()).unwrap(), () = cut => unreachable!() };
            close(&line, DONE);
            plan.settle(&to)
        });
        assert!(std::fs::read(&there[0]).unwrap() == data);
        assert_eq!(gone.load(Ordering::Relaxed), 1, "the line was gone once");
        assert_eq!(progress.done.load(Ordering::Relaxed), data.len() as u64, "nothing was written twice");
    }

    #[test]
    fn a_file_that_changes_meanwhile_is_not_half_the_old_one() {
        let b = Both::new("away changed");
        let file = b.dir.0.join("a.bin");
        std::fs::write(&file, noise(3 * PIECE, 1)).unwrap();
        let offer = b.offer(vec![file.clone()]);
        std::fs::write(&file, noise(2 * PIECE, 2)).unwrap();
        let why = b.get(&offer.code).err().map(|e| e.words()).unwrap_or_default();
        assert!(why.contains("was changed meanwhile"), "{why}");
        assert_eq!(std::fs::read_dir(b.dir.0.join("in")).unwrap().count(), 0, "nothing half stays");
    }

    #[test]
    fn whoever_stops_leaves_nothing_half() {
        let b = Both::new("away stop");
        let file = b.dir.0.join("a.bin");
        std::fs::write(&file, noise(300 * PIECE, 1)).unwrap();
        let offer = b.offer(vec![file]);
        let progress = Arc::new(Progress::default());
        let its = progress.clone();
        std::thread::spawn(move || {
            while its.done.load(Ordering::Relaxed) == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
            its.stop.store(true, Ordering::Relaxed);
        });
        let done = fetch_in(b.net.clone(), &offer.code, &b.dir.0.join("in"), &progress, |_| {});
        assert!(matches!(done, Err(Fail::Cancelled)));
        assert_eq!(std::fs::read_dir(b.dir.0.join("in")).unwrap().count(), 0);
    }

    /// Once around over the internet, with nothing in it but noise: is the other
    /// one found by the code alone, and what does a relay let through? On
    /// 2026-12-30: found after 1.1 s, then 48 KB in a second, which is the free
    /// relays' limit.
    #[test]
    #[ignore = "goes through somebody else's servers"]
    fn live_relay() {
        let b = Both { net: Net::Relayed, ..Both::new("away relay") };
        let (file, data) = (b.dir.0.join("a.bin"), noise(1 << 20, 11));
        std::fs::write(&file, &data).unwrap();
        let t = Instant::now();
        let offer = b.offer(vec![file]);
        println!("ready after {} ms: {:?}", t.elapsed().as_millis(), b.news.lock().unwrap());
        let (t, progress) = (Instant::now(), Arc::new(Progress::default()));
        let found = Arc::new(OnceLock::new());
        let seen = found.clone();
        let its = progress.clone();
        std::thread::spawn(move || {
            for _ in 0..20 {
                std::thread::sleep(Duration::from_secs(3));
                println!("after {} s: {} KB", t.elapsed().as_secs(), its.done.load(Ordering::Relaxed) >> 10);
            }
        });
        let there = fetch_in(b.net.clone(), &offer.code, &b.dir.0.join("in"), &progress, move |n| {
            println!("after {} ms: {n:?}", t.elapsed().as_millis());
            if matches!(n, News::Ready(..)) {
                let _ = seen.set(Instant::now());
            }
        });
        let there = there.map_err(|e| e.words()).unwrap();
        assert!(std::fs::read(&there[0]).unwrap() == data);
        let found = *found.get().unwrap();
        println!("found after {} ms, then {:.1} MB in a second through the relay", (found - t).as_millis(), 1.05 / found.elapsed().as_secs_f64());
    }

    /// How fast it is on this PC alone, so what the program itself lets through:
    /// cargo test --release live_away -- --ignored --nocapture
    #[test]
    #[ignore = "measures on the real PC"]
    fn live_away() {
        for (what, data) in [("a film", noise(200 << 20, 9)), ("text", b"the same words, again and again. ".repeat((200 << 20) / 33))] {
            let b = Both::new("away live");
            let file = b.dir.0.join("a.bin");
            std::fs::write(&file, &data).unwrap();
            let offer = b.offer(vec![file]);
            let t = Instant::now();
            b.get(&offer.code).map_err(|e| e.words()).unwrap();
            println!("{what}: {:.0} MB in a second", data.len() as f64 / 1e6 / t.elapsed().as_secs_f64());
        }
    }
}
