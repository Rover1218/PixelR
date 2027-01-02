# How PixelR is put together

For people and for coding agents who want to change something. Short notes on what
does what, and on the traps that were already found. Where to begin, a map of the
files and the rules in short are in [AGENTS.md](../AGENTS.md).

## Commands

`cargo test` runs all tests; `cargo build --release` builds the app. Tests called
`live_...` measure on the real PC, print only numbers and run only when asked for
(`--ignored`). `python scripts/shots.py` draws every page with made-up content into
`.tmp/shots`: look at those after changing anything that is drawn.

## How it is put together

- **One UI thread** in each window (`window.rs`). It turns messages into calls on `View`
  (`taskmgr/view.rs`) or `Files` (`files/view.rs`), which are pure: they touch
  nothing and answer with a `Want`, which `carry_out` / `explore` do. Whatever
  takes time runs on a thread and answers with `News` through `Post`.
- `BUSY` keeps one `&mut Win` at a time; what comes in meanwhile waits in `LATER`.
- **Drawing** (`ui/painter.rs`, `ui/controls.rs`, `ui/charts.rs`) is Direct2D on one
  composition surface over Mica, in DIPs. While drawing, pages push hit regions. The device forbids the driver threads of its
  own, and `RenderDevice::send_off` follows each drawing: without both, Intel's driver keeps twice the memory (139 MB, not 79).
  On integrated graphics all of that is ordinary memory of ours.
- **Movement** (`ui/motion.rs`, pure): whoever draws a thing asks there where it is by now, by a key it goes by from one picture to the
  next (`appears`, `glides`, `rows` for what is gone), and draws it with `Painter::moved`. Nobody has to say that something begins.
  **What can be clicked is always where it will be**, never where it is on its way. While `is_busy`, `Beat` in `window.rs` asks for the next
  picture each time the screen shows one (`DwmFlush` on a thread); then nothing is drawn any more, and after three seconds `RenderDevice::let_go` gives back what things seen through needed.
  Two that go by the same key in one picture: only the first moves. A key that has the width in it makes things
  follow a new size at once. Off in pictures and tests (`View::smooth`), out of sight, and for whoever uses a screen reader. The choice is in
  `data/motion.json`; without one it is as Windows is set. The list of processes stands still on purpose: it changes each second.
- **Boxes to type into** (`ui/field.rs`): `Field` has the text, the caret and what is chosen (pure); where the letters stand is known only
  once it was drawn (`Boxes` in `TextCache`), so the mouse asks that. `View::box_now` says which box is typed into, `box_key` which keys
  are about its text. In the search Delete is about the list below until somebody has gone into the text (`is_only_typed`). A new box
  needs a hit that `View::is_box` knows; what is in a password's box is never copied.
- **Sampling** (`taskmgr/sampler.rs`) once a second; `taskmgr/sys.rs` reads.
- **30 days** (`taskmgr/usage.rs`, `counter.rs`): one look a minute. Windows counts
  from each process's start, so little is missed. Whoever holds the mutex counts:
  the window, or `pixelr --count` in the background, which starts at sign-in only
  when the user switched it on (History page). Network figures are Windows' own
  (`network.rs`).
- **What holds what** (`holding.rs`): all processes are asked for their handles, program
  and libraries first (0.2 s); FileProcessIdsUsingFileInformation, which takes 20 ms and
  more for each file, only for 1.5 s after that, for services that can't be looked into.
  An empty answer is an answer: `Looked` says how far it has come.
- **Performance**: `parts.rs` says what parts there are and what they do now (pure),
  `about.rs` what they are (asked for when the page opens, on a thread).
- **Thermals** (`heat.rs` pure, `heat_draw.rs`): the firmware's zones and the energy meters
  through PDH, the cards as below, the drives by property 52, asked every 5 s and only
  while the Performance page shows. A sleeping card says its last temperature for ever, so
  only one that is busy is asked. One figure an hour is kept in `Load::heat`.
- **Drives** (`disks.rs`), all without an administrator: an NVMe one tells its health page (property 50), one behind Intel's driver for
  several drives too. The others (SATA) say it through IOCTL_STORAGE_PREDICT_FAILURE, whose 512 bytes are the drive's own SMART values
  (`smart`): only those are taken that mean the same with every maker. Tried on NVMe drives only so far.
- **Preview** (`peek.rs`): code gets its colours from `code.rs` (a small reader of our own, pure), the pages of a PDF are drawn by
  Windows (`render/pdf.rs`), one at a time, in a process of its own (`pixelr --page`) that ends the hard way: Windows' part for it
  keeps a graphics device, and with Intel's driver a program that had loaded it never ended. Never load it into the window's process. The wheel over it scrolls lines or turns pages.
- **Who has signed a program** (`signed.rs`): Windows' own check, in the file or in a catalog, without the internet. Shown in the
  bar of a chosen app, in the Startup list and in the preview; asked on a thread, once for each program.
- **Newer versions** (`update.rs`): once a day, from the newest release on GitHub: `update.json` names version, size and sum and is
  signed with the project's key (`scripts/sign-update.ps1`; the public half is `res/update-key.txt`). Checked when fetched and again
  before `setup::renew` puts it in place, which happens only on a press; `--after <pid>` starts the new one once the old one is gone.
  An installed copy believes this one key only, so a lost key ends all updates.
- **Right-click menu** (`files/menu.rs`): `offers` in `files/draw.rs` is the flat list of all that can be done, `menu::lines` puts what
  belongs together behind one line (`Part`). A part with one line in it is no part. A new command needs its place in `Part::of`.
- **Pictures** (`turn.rs`, `onepdf.rs`, `slides.rs`, `render/words_in.rs`): a JPG and a TIFF are turned by their note how they are held, so
  all else in them stays to the last bit. PNG and BMP are written anew, only where 8 bits a colour are enough; a PNG's other parts go along one by
  one, and one that moves (`acTL`) or has a part we don't know is refused. The new file takes the old one's place with ReplaceFileW once it is
  whole. That is no loss, so undo turns it back (`Undo::Turn`) and the Recycle Bin has nothing to do with it.
- **Marks in folders of code** (`git.rs`): reads `.git/index` and the `.gitignore` files itself. **Never start `git` for it**: a project's
  own settings can name programs to run (fsmonitor, filters), and a folder that was only looked at must not run anything. Nor ask another
  computer (it would hear who is asking): `is_on_a_drive` looks at the kind of the path, not at how it is written. All it reads is limited.
- **Drives that come and go** (`disc.rs`): an ISO through virtdisk, which takes no administrator; taking out through the device manager for what
  is plugged in, and by locking the volume for discs and cards. Whatever we have open there goes first (`Want::TakeOut`). No test does it.
- **How full the drives are** (`room.rs`): a thread asks Windows once a second while the window is seen (`is_seen`), and at once after something
  was done here (`look_at_room`). Told is only what would look different, so nothing is drawn for a few bytes. The bin is added up (`bin::held`, which
  can take long) only after something came into its folder or went out of it, which the folder's own time says. Drives in the network aren't asked:
  one that is away takes half a minute. It ends before a drive is taken out.
- **Kept lists**: `recent.rs` (what was opened, where something was put) and `searches.rs` (the sidebar has them as `search:<text>`, which is no
  path: ask `searches::text_of` before a `Hit::Shortcut` is taken for a folder).
- **Awake** (`Win::keep_awake`): looked at with each drawing, so it follows whatever goes on. `Win::call_back` lights up the taskbar's button.
- **About** (`about_draw.rs`): every address the program opens in a browser stands in `Link`; `shell::browse` takes only what is fixed in the code.
- **Hints** (`hints.rs`): what a button without words is for, 450 ms after the pointer rests. A new symbol needs a line there.
- **Right click in lists**: `open_row_menu` offers what the bar below offers, and keeps the acts it was opened with.
- **Choosing several**: files by `Files::pick` and by a box (`Band`; it begins on
  `FileHit::Blank` or `Beside`, the room next to a name); processes by `picked` and
  `also`, table rows by `Table::choose`. What can't be ended is left out of `end_all`.
- **Many files** (`files/copy.rs`): 16 at a time with CopyFileEx, into new names only;
  whatever isn't that simple goes to Windows' engine. Windows Defender lets a program it
  doesn't know make about a thousand files and then holds it back at each, so ZIPs with
  more than that are unpacked by Windows' tar or 7-Zip, and checked afterwards.
- **Files**: `folder.rs` reads with GetFileInformationByHandleEx into one text;
  `index.rs` searches all names and follows the drives' journals (`journal.rs`); `ops.rs`
  changes files through IFileOperation and writes down how to undo it (`Undo`); `archive.rs` packs and
  unpacks, `foreign.rs` has 7-Zip or Windows' tar open the rest as a process of
  its own. Never pack with Windows' tar: it crashes on names outside its code page.
- **Deleting** (`ops::remove`): `bin.rs` moves into `$Recycle.Bin` by a rename beside a
  `$I` file, only where nothing can go otherwise than with Windows' engine; `erase.rs`
  deletes for good after our own question, each folder held and checked by its number.
  What they leave goes to Windows' engine.
- **Names ending in a dot or space** (`folder::is_mistaken`): Win32 takes `a.` for `a`, and
  Windows' engine then deletes the wrong file. Use `folder::long`, and never hand such a
  path to the shell.
- **Windows' own menu** (`more.rs`) is shown by `pixelr --menu`, a process of its own: other
  programs' code runs in it. Properties (`more::properties`) is the same process, which does that one line without showing the menu.
- **Places on no drive** (`far.rs`, `Place::Far`): phones, the network, `shell:` places. Their
  things go by the shell's names (`Listing::far`). Only what is on a device can be deleted.
- **Words**: English in the code; `Painter::text` looks them up (`lang.rs`, `lang/words.rs`),
  `Painter::name` draws names as they are. What is missing:
  `PIXELR_LANG=bangla PIXELR_WORDS=file cargo test picture_ -- --test-threads 1`. Bangla and Hindi stand in
  `words.rs`, the other 17 languages in `lang/<code>.txt` (English, tab, translation); a new line has to go into all of
  them, a test says which is missing. `{1}`, `{2}` where a language has another order. No language written from right to left yet.
- **Screen readers** (`reader.rs`, `taskmgr/spoken.rs`): while one listens, all texts are written
  down as they are drawn and put together with the hit regions.
- **Rows are drawn from the last folder while the next one is read, but nothing may
  be done with them** (`Tab::listed`, `Files::entry`). Drawing uses `drawn`.
- **Two panes**: `View::files` is always the one in use, `View::other` the other;
  a click there swaps them. Their tabs have numbers of their own.
- **Dragging out** (`drag.rs`) runs its own message loop, so it starts from
  `WM_DRAG`, outside `run`. Its picture is drawn by `draw_dragged`; over our own window it
  only shows because `Target` hands everything on to IDropTargetHelper. Dropped moves are done by us and reported as nothing.
- **Two windows** (`start.rs`, `Role` in `taskmgr/view.rs`): the explorer and the task
  manager are processes of their own with the same `Win` and `View`; the role decides the
  sidebar, and only the task manager measures. A second start of a kind sends what it wants
  (`Begin`) with `WM_COPYDATA`; one window opens the other with `start::another`.
  `links.rs` makes the two entries, with the names the windows go by on the taskbar.
- **Downloads** has an order of its own (`By::Recent`) with headings between the rows:
  numbers beyond every file in `Tab::shown`, so ask `entry` or `drawn`, never index it.
- **Processor time** is kept as Windows counts it, all processors added up, and shown
  divided by their number (`PastView::time`).
- **Home** (`Place::Home`) has tiles instead of rows, and no folder: nothing can be pasted
  or made there. Scroll bars are hits too (`Bar`, `View::hold`).
- **In place of Windows' own** (`defaults.rs`): folders through `HKCU\Software\Classes`
  (`Directory` and `Drive` only: never `Folder`, or the Recycle Bin and the like break),
  Task Manager through Image File Execution Options (HKLM, asks for permission). The
  `PixelR` value beside each text repeats it: only what is still that text is ours to
  take away, value by value, never a whole key.
- **Where other programs open or save a file** (`pickers.rs`, `dialog/`): the library in `dialog/` stands in HKCU as
  Windows' own file window, so it runs *inside other programs*: no panic may leave it, and whenever PixelR can't be reached it hands
  over to Windows' own. It starts `pixelr --pick <pipe>`, which shows the explorer with a bar below (`pick_draw.rs`); `pick.rs` decides
  (pure), `asker.rs` has the pipe and each program's last folder. The release build builds the library too (`build.rs`) and carries it;
  `pickers::switch` puts it beside the kept things and registers it, value by value, and only after `--pick-check` has said it loads.
  Never register it in a test. The program's window is switched off while it waits, in browsers until after we are gone: so
  `Win::answer` brings it to the front first and answers then, or Windows goes to any other window. `on_an_unseen_desktop` tests such things.
- **Connections** (`sockets.rs`): never use Windows' table of all TCP rows, its states
  are wrong on some builds of Windows 11. Ports that wait and connections are read apart.
- **Lists of files from many folders** (`Listing::whole`: what was found, duplicates, the map): `far`
  holds whole paths, `Files::path_of` says where a row lies; never join a name to the open folder.
  A list's own headings are `heads`; headings are rows from `styles::HEADINGS` on. `styles.rs` decides on rows.
- **Search** (`query.rs`): the text is the only truth, the buttons write into it. The index keeps sizes in
  two bytes and days; files are asked themselves before they are shown.
- **Colours** (`tags.rs`) go by the drive's number for a file and by path; `Files::tagged_here` follows them.
- **Duplicates** (`same.rs`) come in while it is looked (`News::SoFar`, `Files::read_so_far`): rows only come below, nothing can be deleted until
  it is over or stopped (`Tab::finding`), and what is chosen stays where it is (`as_before`). Opening is what takes long, as Windows Defender
  looks at each file. Folders with a CACHEDIR.TAG are left out. They are compared to the last byte, and once more by size and time right before
  they are deleted (`Want::DoIf`). **Map** (`map.rs`): the first entry is the folder itself and no row.
  Half a million folders take Windows 10 s and more, however many threads ask, so what is known by then is told every half second (what isn't
  read yet keeps its room, in grey), and the next time the last map (`data/maps.json`) shows until the new one is whole (`Listing::before`).
  Stopped, what was found stays (`part`) and isn't measured again before Refresh. Opening a folder in it stops the rest. `Listing::kinds` has the
  colours; a folder's is what most of that is which is too small to be shown (`Tile::rest`). Nothing can be deleted before it is over.
- **In sync** (`sync.rs` pure and careful, `syncing.rs` the thread, `sync_draw.rs`): two folders kept the same both ways, while the explorer is open.
  `Base` is what both had when they were last the same; what differs from it on one side is news for the other. What couldn't be looked at
  is `closed`, never gone. A file comes as `.pixelr-sync-*.part`, is flushed, and gets its name only after the old one went aside (bin, or
  `Deleted by PixelR` where a drive has none). Written down is what was copied, never what is there by then. Much gone at once: it asks
  (`is_much`), file by file agreed to (`Going`). Pairs never lie in each other. Drives that can be taken out aren't watched, only looked at.
  One window at a time does it (mutex). Tests never use the real bin.
- **Changing a ZIP** (`edit.rs`): always a new file, checked, then the old one to the Recycle Bin. **Freeing
  unpacking** (`eat.rs`): sync the file, note it, sync the note, then give its part back, never in another
  order; an archive that holds anything its list doesn't name is refused.
- **Films and sound** (`render/film.rs`, `convert.rs`): Windows' MediaTranscoder in a process of its own (`pixelr --film`), which says
  line by line how far it is and is ended to stop it. It writes into a new `.part`, which gets its name only when it is whole.
- **SFTP** (`sftp.rs`, russh): the server's key comes before the password. A key nobody said yes to is a question (`Fail::NewKey`,
  `Asked::Trust`), another one than last time is a refusal (`Fail::OtherKey`). Links are shown and never followed when deleting.
- **Packing** (`archive.rs`, `squeeze.rs`): a large file is cut into pieces of 1 MB that are squeezed side by side and are one stream
  again; small ones go into a 7z in blocks. What doesn't get smaller at sixteen places (`is_worth`) is stored, except with Best.
- **Servers** (`server.rs`): `Place::Server`; one connection is kept. Names from a server go through
  `archive::inside`. **Phones and PCs nearby** (`share.rs`): a page
  for their browser, behind a random key, with only the chosen files, by number. What comes from there comes in pieces of 4 MB
  (`Piece`, `Coming`): when the line breaks the page asks how much is here and goes on from there. A later line wins over an earlier
  one, and one that hangs is `cut` (shutting it down alone doesn't wake a thread that waits for it). `live_page` is for a real browser.
- **Somebody far away** (`away.rs`, `half.rs`, `unfinished.rs`): iroh (QUIC). Both sides make the sender's key and a proof from the
  80-bit code; without the proof as the first thing on a line nobody gets anything. Pieces of 256 KiB, 2 to 56 at once as the line
  allows (`Gate`), over up to four connections. **Every question names the list it is about** by its mark (blake3): a sender that has
  started again, or whose files have changed, has another list, where the same number is another file. It answers `OTHER_LIST`, and
  only what is different comes (`Plan::again`). What comes lies in a new `PixelR.part` and gets out of it only when it is whole.
  **A pause** is kept by the one who wants it: who gets something asks for no more pieces (`Progress::paused`), who sends lets a question
  for pieces wait (`give_in_time`), so an older PixelR there only sees a slow line. Both tell each other with `STANDS`, which an older one
  doesn't answer. `Offer::turn_away` closes one PC's lines with `STOPPED` and lets it in no more; it is never missed (`is_out`).
- **Going on after a crash**: `Book` (`data/unfinished.json`) knows what was on its way, with the code sealed by Windows for this
  user, and beside it the list of what comes. What lies in `PixelR.part` is compared with the sender's marks before it counts
  (`Taker::compare`): after a power cut a file may have the right size and nothing in it. `Offer::leave` ends without a word and keeps
  the note; dropping an `Offer`, which Stop does, is for good. Whoever gets something keeps one key for each code (`Book::secret`),
  so the sender knows it again and `Offer::seen` has one bar for each PC. `half.rs` deletes only what it had put there, by its list.
- Tests for both use 127.0.0.1 only (`Net::Here`), so no firewall asks; `Local::holds` stops one at an exact point. `live_crash`
  kills another program in the middle of it, `live_away` measures what the program itself lets through.
- **Network of each app** (`taskmgr/wire.rs`): `pixelr --listen <pipe>` with more rights writes numbers into a
  pipe, nothing else. Started with "runas", or, once allowed in Settings, by a task of ours (`own_tasks.rs`) that
  starts only the copy in Program Files; the user may start that task, never change it (`is_guarded` reads its rights back:
  Windows words them differently and adds a read right). An older listener is ended by name, so it must not stop a newer one. **Player** (`render/play.rs`): opened only on Play; `stop_playing` before files change.
- **When the PC is stuck** (`ready.rs`): the task manager's window waits hidden (`--ready`), rests after four
  readings (`Win::rest`: no sampler, no counter, no drawing) and is shown with `WM_SHOW`; SC_CLOSE puts it away, a posted
  WM_CLOSE really closes. `Win::put_away` takes a new graphics device first and gives all memory back (`ready::give_back`), as the
  driver keeps for ever what a device once needed; three readings later what is in use then is what is held (one that was only started gives back after its first reading). `live_rest` measures it. The counter sees to it that one waits. One started as administrator never waits, and a hidden
  one of another version is sent away. `live_stuck` measures it: 12 busy programs on one core, 0.03 s instead of 15 s.
- **In Task Manager's place** (`stand_in.rs`): Windows starts it for everybody, and may do so as administrator. So the
  registry names a copy in Program Files, where nobody else can write; it only leads on to the user's own PixelR
  (`HKCU\Software\PixelR`), never with more rights than the desktop has. Never register a program in a folder of the user's there.
- **Installing** (`setup.rs`): the program puts itself into the user's programs. `--uninstall` starts a copy in the
  temp folder with `--leave`, which has a window of its own (`Stage::Leave`) and deletes the rest; `kept::data_dir` is the
  installed one's there. `--settle` sees to the taskbar's icon after a sign-in: started by a task with a logon trigger, as
  Windows runs the Run entries one after another (38 s late on 2026-12-30), and woken by the registry itself. Two copies are told apart by path (`defaults::same`).
- **Redo**: what is new clears it (`begins`, in both panes); an undo answers with how to do it again.
- **Closing** (`goes_on`, `go_unseen`): when whoever uses it closes the window (SC_CLOSE) while something is on its way, that goes on
  without the window, with an icon by the clock (`tray.rs`), and the process ends when it is over; what went wrong stays until somebody
  has seen it. A posted WM_CLOSE (an update, taking PixelR off) and the end of Windows really end it: packing cleans up, copies
  finish (`may_close`), and what goes to or comes from far away is offered again the next time (`View::cut_off`).

## Rules

- **Never lose a file.** Files are changed through Windows' engine; beside it only
  `bin.rs`, `erase.rs`, `sync.rs` and `ops::rename_all` move or delete, never over another file; `turn.rs` puts a turned picture in the
  place of the same picture;
  `half.rs` deletes only what it has put into its own folder, and
  `copy.rs` and `convert.rs` only make new ones. No whole drive or share is ever deleted. Unpacking
  goes into a new folder, never over something, never outside.
- **Never end the wrong process**: always by number *and* start time (`ProcId`), and
  `calc::is_protected` goes by name and place.
- Programs are told apart by path, not by file name.
- Argus (Ray-lea/Argus) is AGPL: ideas only, no code or layouts. rustyfiles is MIT (`dialog/` is taken from
  it, with its license), HatchZip is Apache or MIT.
- Try the real window only out of sight, as the test in `window.rs` does (`Start::shown`):
  a visible one takes the keyboard from whoever is typing.
- Tests first. Never put real content of anybody's PC into pictures, tests or logs.
- Text on screen is short, plain English.
