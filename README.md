<div align="center">

<img src="docs/pictures/logo.png" width="96" alt="PixelR's logo">

# PixelR

**A fast file explorer and task manager for Windows 11 and 10.<br>One small program, written in Rust, with no framework.**

[![Build](https://github.com/Rover1218/PixelR/actions/workflows/build.yml/badge.svg)](https://github.com/Rover1218/PixelR/actions/workflows/build.yml)
[![Latest release](https://img.shields.io/github/v/release/Rover1218/PixelR?include_prereleases)](https://github.com/Rover1218/PixelR/releases)
[![Licence: Apache 2.0](https://img.shields.io/badge/licence-Apache%202.0-blue)](LICENSE)
![Windows 11 and 10](https://img.shields.io/badge/Windows-11%20%7C%2010%20%C2%B7%20x64%20%7C%20ARM64-0078D4)
![20 languages](https://img.shields.io/badge/languages-20-7C3AED)
[![Discord](https://img.shields.io/badge/Discord-join%20us-5865F2?logo=discord&logoColor=white)](https://discord.gg/HwNubv9J5U)

### [⬇ Download](https://github.com/Rover1218/PixelR/releases/latest) · [Wiki](https://github.com/Rover1218/PixelR/wiki) · [Discussions](https://github.com/Rover1218/PixelR/discussions) · [Discord](https://discord.gg/HwNubv9J5U) · [Sponsor](https://github.com/sponsors/Rover1218)

![A PC hangs, three keys open the task manager, and it ends what hangs; files are found while one types; a map shows what fills the drive; and a file goes to a friend far away with a code](docs/pictures/film.webp)

</div>

![The task manager: apps and background processes with processor, memory, disk and graphics card](docs/pictures/processes.png)

## What it is

PixelR is two programs in one file.

**PixelR Files**, a file explorer:

- tabs, two panes, preview, undo and redo
- finds any file on all drives while you type
- opens and packs ZIP, 7z, RAR and many more
- **sends files to a phone, a PC nearby, or a friend far away**, and goes on after a crash
- keeps two folders in sync, finds duplicates, and shows what fills a drive

**PixelR Task Manager**:

- **opens even when the PC is stuck**
- shows what every app needs now, and what it used in the last 30 days
- says which app holds a file that can't be deleted

It has no account, no advertising and no tracking. It speaks 20 languages, and it can
stand in for Windows' own Explorer and Task Manager if you want that.

<table>
<tr>
<td width="50%"><img src="docs/pictures/files.png" alt="The explorer with a folder open"></td>
<td width="50%"><img src="docs/pictures/files-map.png" alt="The picture map: everything is as large as it is on the drive"></td>
</tr>
<tr>
<td><img src="docs/pictures/away-goes.png" alt="Sending files to someone far away with a code"></td>
<td><img src="docs/pictures/files-twice.png" alt="Files that are there more than once"></td>
</tr>
<tr>
<td><img src="docs/pictures/performance.png" alt="Performance of the processor"></td>
<td><img src="docs/pictures/history.png" alt="What every app used in the last 30 days"></td>
</tr>
</table>

All pictures show made-up files and programs.

**On this page:** [Installing](#installing-step-by-step) ·
[Sending and getting files](#sending-and-getting-files) ·
[Everything it can do](#everything-it-can-do) ·
[How fast](#how-fast-is-it) ·
[What it needs](#what-it-needs) ·
[Shortcuts](#shortcuts) ·
[Uninstalling](#uninstalling-step-by-step) ·
[Private](#private) ·
[Code signing policy](#code-signing-policy) ·
[For developers and AI helpers](#for-developers-and-ai-helpers)

<a href="https://discord.gg/HwNubv9J5U"><img src="docs/pictures/discord.webp" alt="Join our Discord: get help, tell us your idea, and build PixelR with us"></a>

## Installing, step by step

1. **Download** one file from the [latest release](https://github.com/Rover1218/PixelR/releases/latest):
   `pixelr.exe` for nearly every PC, `pixelr-arm64.exe` for one with a Snapdragon or
   another ARM processor.
2. **Start it.** Windows shows a blue box, "Windows protected your PC", because PixelR has
   no paid certificate yet. Click **More info**, then **Run anyway**.
3. **PixelR's own window opens** with two choices:
   - **Install PixelR**: for you alone, without an administrator. It takes a moment.
   - **Use it from this folder instead**: nothing is installed. Good for a pendrive. There are
     also ZIP files for that in the release.
4. **"Welcome to PixelR"** shows what it can do for you, as switches:

   | Switch | At first | What it does |
   |---|---|---|
   | Open folders in PixelR | off | folders, drives, Win+E and the taskbar's folder icon open PixelR |
   | Replace Task Manager 🛡 | off | Ctrl+Shift+Esc opens PixelR's |
   | Network speed of each app 🛡 | off | shows it without asking each time |
   | Task Manager is always ready | **on** | it waits out of sight, so it opens when the PC is stuck |
   | Keep counting in the background | off | the 30 days of history have no gaps |
   | Open and save files in PixelR | off | where other programs open or save a file, PixelR's window comes up |
   | Pin to the taskbar | off | |
   | Open with the tabs from last time | **on** | |
   | Language | as Windows is | 20 of them |

   🛡 = Windows asks for an administrator when you switch it. Everything else works without one.
5. Press **Done**. That's all. Every switch is in **Settings** later, too, and turned off
   it gives you Windows' own back.

**A newer version** is found by itself, once a day, and put in place only when you say so.
Only what is signed with the project's own key is taken.

## Sending and getting files

Two buttons above the list: **Send** and **Get**. Each asks where the other one is.

| | A phone or PC nearby | Someone far away |
|---|---|---|
| Needs | the same Wi-Fi or network | the internet on both sides |
| PixelR on the other side? | no, the browser is enough | yes |
| How they get in | they scan a code or type an address | they type a code of 16 letters |
| Several at once | yes | yes, up to 4, each with a bar of its own |

### From the PC to a phone

1. Choose the files, press **Send**, then **To a phone or PC nearby**.
2. Point the phone's camera at the square code on the screen and open the address.
3. On the page that opens, tap the files. They are downloaded to the phone.

The first time Windows' firewall asks: let PixelR through.

### From a phone to the PC

1. On the PC press **Get**, then **From a phone or PC nearby**.
2. Scan the code with the phone.
3. On the page choose photos, films or files and send them. They land in **Downloads**.

No app is needed on the phone, Android or iPhone.

### To someone far away

**You:** choose the files or folders, press **Send**, then **To someone far away**. PixelR
shows a code, for example `7K2M-9QXD-4TRB-HW3E`. Send it to your friend by any messenger.

**Your friend:** opens PixelR, presses **Get**, then **From someone far away**, and types it.
Below the box stands where the files go; **Change…** takes another folder.

The files go **straight from your PC to theirs**. Nothing is uploaded to a cloud, and
there is no limit on size. A whole game folder is fine.

### When something goes wrong in the middle

| What happens | What PixelR does |
|---|---|
| **You close the window** | it goes on, with an icon by the clock that says how far it is |
| **The internet is gone for a while** | it waits and goes on by itself, from where it was. On a phone, too |
| **Your PC crashes or restarts while sending** | open PixelR: it says "Game was being sent, 60% has arrived". Press **Go on**. **The same code works again**, and your friend's PC goes on by itself |
| ... and you just send the same files again | it knows them: the same code, and it goes on |
| **Their PC crashes while getting** | they open PixelR and press **Go on**, or type the same code again. What is there is compared with yours first, so a file that the crash left broken comes again |
| **A file changed meanwhile**, for example by a game update | only that file is sent again |
| **You or they press Pause** | it rests as long as you like, and goes on from where it was with **Go on**. Each side sees who has paused it |
| **You press Stop** | it is over for good, and the code no longer works |
| **They press Stop** | what has come stays until they press **Go on** or **Delete it** |

![Below the list stands: Game was being sent, 60% has arrived, with the buttons Go on and Forget it](docs/pictures/go-on.png)

A new sending always has a new code. Until all of it is there, everything lies in a folder
called `PixelR.part`; nothing of yours is ever written over.

### Several PCs at once

Up to four people can use the same code at the same time. The window then shows a bar for
each PC, with how much it has and how long it still takes. They share your upload speed.
Each has its own pause and stop, so one can wait while the others go on. A PC that you stop
gets nothing more, and what it had so far is deleted there.

![Four PCs get the same files, each with a bar of its own](docs/pictures/away-several.png)

### Is it encrypted?

| Way | Encrypted? |
|---|---|
| **Someone far away** | **Yes, from PC to PC** (TLS 1.3, like https). Your PixelR locks the files, and only your friend's PixelR can unlock them. Your internet provider and the relay see nothing but noise. The code proves that both are the right ones; it has 80 random bits, so nobody guesses it. What was changed on the way is thrown away |
| **Phone or PC nearby** | **No**, only by your Wi-Fi's own password, as a browser wants a certificate that a PC at home can't have. Nobody can open the page without its random address. In a café or hotel send secret files as a ZIP with a password |
| **ZIP and 7z with a password** | Yes, AES-256 |
| **SFTP and FTPS servers** | Yes. Plain FTP isn't |

Whoever **has** the code can take the files, so send it only to the one it is for. When no
direct way is found between two networks, the encrypted files go through a free relay of
the [iroh](https://github.com/n0-computer/iroh) project. That works everywhere, but it is slow
(about 50 KB in a second). Then another network on one side helps, for example home Wi-Fi
instead of mobile data.

### How long does it take?

The **upload speed of the one who sends** decides. Calculated:

| Upload | 1 GB | 10 GB | 50 GB |
|---|---|---|---|
| 20 Mbit/s | 7 min | 1 h 10 min | 6 h |
| 50 Mbit/s | 3 min | 28 min | 2 h 20 min |
| 100 Mbit/s | 1.5 min | 14 min | 1 h 10 min |
| 300 Mbit/s | 30 s | 5 min | 25 min |
| a phone on good Wi-Fi | about 1 min | about 10 min | |

PixelR itself isn't in the way: with both ends on one PC it passes on about 240 MB of film in a
second, and more of what can be packed. Hardly any line at home is that fast.

## Everything it can do

### Files

| | |
|---|---|
| **Getting around** | tabs that can be moved and pulled out into a window, and that come back next time; two panes side by side; the address can be typed; pinned folders; a terminal here; Home with your folders, all drives, how full they are and what you opened lately; a middle click opens a folder in a tab beside this one and closes a tab, and a closed tab can be opened again |
| **Search** | over all drives while you type, or in this folder; narrowed by kind, size, day or colour, with buttons or typed, like `type:pictures size:>5mb date:week`; the pin keeps a search in the sidebar |
| **How it looks** | list or pictures in four sizes (Ctrl and the mouse wheel); groups by day, kind, size, letter or colour; each folder keeps its own; Downloads shows what came last first; menus, tabs and files move softly, which has a switch in Settings |
| **Preview** | pictures, text, code with colours and line numbers, PDFs page by page, what is in an archive, films and music with play and mute; who has signed a program |
| **Changing files** | copy and move, thousands of small files quickly; undo and redo, also for moving, renaming and deleting; rename many at once by a pattern; deleted files go to the Recycle Bin, which can be emptied from Home; says which app holds a file that can't be moved |
| **To another folder** | *Copy to…* and *Move to…* with the folders you used last; a copy beside it; a new folder with what is chosen; a link to a file or folder; a shortcut on the desktop; a folder opens by itself when files are held over it; a screenshot is pasted as a PNG |
| **Pictures** | turn them without losing anything (a picture that would lose something is left alone), a slideshow, several as one PDF, the text in a picture onto the clipboard (read on your PC, nothing is sent), as desktop background |
| **Checking a download** | its SHA-256, compared with the one you paste |
| **Folders of code** | what is changed or new since Git wrote it down is marked. Git isn't started for that, so a folder from somebody else can't run anything |
| **Drives that come and go** | an ISO opens like a drive; pendrives, cards and discs are taken out safely, and PixelR says which app still uses them |
| **Archives** | looks into ZIP, 7z, RAR, tar and its kinds like into folders; packs ZIP, 7z, tar, gz, bz2, xz and zst, with a password (AES-256) and in parts; adds to a ZIP and deletes from it; with 7-Zip on the PC also ISO, CAB, WIM, MSI, DMG and more; can **unpack and free the archive's room at the same time** where the drive is nearly full |
| **Finding room** | a picture map of what fills a drive, folder sizes, duplicates compared byte for byte, with one button to choose all but one of each |
| **Two folders in sync** | both ways, for example with a pendrive; what is deleted waits in the Recycle Bin; when both sides changed a file, both versions stay |
| **Comparing** | two folders side by side: what is only here, newer, older or different |
| **Colours** | mark a file red, green or another colour; it stays when the file is renamed or moved |
| **Converting** | pictures (JPG, PNG, TIFF, BMP), films (MP4, a smaller MP4, only the sound), sound (MP3, M4A, FLAC, WAV); the old file stays |
| **Sending** | to a phone, a PC nearby or someone far away: [see above](#sending-and-getting-files). To someone far away it can be paused on both sides, and with several PCs for each of them |
| **Servers and clouds** | SFTP, FTPS and FTP; Google Drive, OneDrive, Dropbox, Box and pCloud through [rclone](https://rclone.org) |
| **Other places** | phones on a cable, computers in the network, drag and drop in and out |
| **For other programs** | PixelR's own window where they open or save a file, if you switch it on |
| **When the window is closed** | sending, getting, packing, copying and converting go on, with an icon by the clock |
| **While something is on its way** | the PC doesn't go to sleep, and the button on the taskbar lights up when it is over |

#### Packing: what the choices mean

Choose files or folders and press **Zip**, or right-click → **Pack…** for more:

| Format | Good for | Password |
|---|---|---|
| **ZIP** | nearly always: every PC and phone opens it without an app | yes |
| **7z** | when it has to be smaller; the other side needs PixelR, 7-Zip or a new Windows 11 | yes |
| **tar** | only puts files together, nothing gets smaller; for Linux | no |
| **tar.gz** | the usual one on Linux and servers | no |
| **tar.bz2** | smaller than gz, slower, old | no |
| **tar.xz** | very small, slow; many Linux downloads | no |
| **tar.zst** | nearly as small as xz, and very fast | no |

| Squeeze | |
|---|---|
| **Not at all** | only packed together, quickest; for films, photos and games, which don't get smaller anyway |
| **Fast** | a bit smaller, very quick |
| **Normal** | the best mix, chosen at first |
| **Smallest** | as small as it gets, takes longest |

| Parts of | For |
|---|---|
| **One piece** | normal |
| **25 MB** | e-mail |
| **100 MB** | chat apps and websites with a limit |
| **700 MB** | a CD |
| **4 GB** | a pendrive with FAT32, which can't hold larger files |

A folder of 10 GB in parts of 4 GB becomes `Game.zip.001`, `Game.zip.002` and `Game.zip.003`. To open it, put
all parts into one folder, right-click the one with **.001** and choose **Unpack here**.

**Password:** without it nobody opens the files (AES-256). If you forget it, they are lost for you, too.

#### Unpacking a ZIP: keep it, or use it up

Right-click a ZIP and choose. As an example, `Game.zip` with 40 GB holds a game of 50 GB:

| | **Unpack here** | **Unpack and free its room…** |
|---|---|---|
| Before | `Game.zip` 40 GB | `Game.zip` 40 GB |
| In the middle | `Game.zip` 40 GB, `Game\` growing | `Game.zip` **shrinking**, `Game\` growing |
| After | `Game.zip` 40 GB **and** `Game\` 50 GB | only `Game\` 50 GB |
| Free room it needs | 50 GB | about 10 GB, and room for the largest file in it |
| Works with | every archive | ZIP only |

The second way is for a drive that is nearly full. It asks first, as it can't be undone. Files come out,
are checked and are safe on the drive before their part of the ZIP is given back. Stopped, or without
power in the middle, it goes on from there the next time.

### Task Manager

| | |
|---|---|
| **When the PC is stuck** | it waits out of sight, already loaded, and goes before other programs |
| **Processes** | apps and what belongs to them, as a list or as a tree of what started what, with the columns you choose; search by name or number; pull the aim onto a window to find its process; *Search online* asks what a program is |
| **Ending** | end, force, end with all it started, pause, restart Explorer, run something new; what Windows needs can't be ended by mistake |
| **One process** | its files, connections, libraries and threads; its priority and processors, and a rule that keeps them so |
| **Performance** | processor, memory, every disk, network, graphics card and NPU by itself, live, over 24 hours or 30 days; click a moment to see who was busy |
| **Temperatures** | graphics card, drives and what else can be read without a driver |
| **30 days of history** | processor time, network and disk of each app, day by day |
| **Network of each app** | how much each sends and receives right now |
| **Connections** | which app talks to whom, on which port |
| **In use** | which app holds which file: drop a file on the window |
| **Memory leaks** | an app whose memory only grows is marked |
| **Startup, services, scheduled tasks** | see them all, switch them, start, stop, run now; who has signed a startup program |
| **Drives** | health, warmth, hours and how much was written |

### Both

- Windows 11, and Windows 10 from version 2004 (May 2020) on; x64 and ARM64
- 20 languages: English, বাংলা, हिन्दी, मराठी, ગુજરાતી, ਪੰਜਾਬੀ, தமிழ், తెలుగు, ಕನ್ನಡ, മലയാളം,
  Español, Português, Français, Deutsch, Русский, Türkçe, Indonesia, 日本語, 한국어, 简体中文
- light and dark, as Windows is; screen readers hear what is on the window
- one file, no installer, no .NET, no browser inside

## How fast is it?

Measured on one laptop (Intel Core i5-12450H, 16 GB, NVMe drive, Windows 11) in December
2026. Yours will differ. Where another program is faster, it says so.

| | PixelR | Others |
|---|---|---|
| A 1 GB file into a ZIP | **7.9 s** (Fast: 2.8 s) | 7-Zip 26.06: 101 s (Fast: 24 s) |
| Out of it again | **3.0 s** | 7-Zip: 6.2 s |
| A film of 150 MB into a ZIP | **0.4 s** | 7-Zip: 3.8 s, Windows: 3.6 s |
| 9,000 small files into a ZIP | 3.2 s | 7-Zip: **2.2 s**, Windows: 4.3 s |
| Out of it again | 4.4 s | 7-Zip: 9.5 s, Windows: **4.1 s** |
| The same 9,000 into a 7z | 4.8 s | 7-Zip: **2.0 s** |
| 1 GB into a 7z | 35 s | 7-Zip: **23 s** |
| Duplicates on a drive with Windows on it | **4.5 s** | Czkawka 12.0.2: 12.8 s |
| Duplicates on a drive with games | 5.9 s | Czkawka: **4.1 s**, fclones 0.35: 151 s |
| A name among 2.5 million files | **0.003 to 0.11 s** | |
| A folder with 100,000 files | 0.10 to 0.12 s | |
| The window is there | less than 0.1 s | |
| The task manager while 12 programs crowd one processor core | **0.03 s**, as it waits already | started from nothing it took 15 s |

A film doesn't get smaller in a ZIP, so PixelR doesn't try for long; that is why it is so quick there.

## What it needs

| | |
|---|---|
| Download | 16.4 MB (ARM64: 13.8 MB; as a ZIP: 7.4 MB) |
| On the drive | that, and the list of all file names for the search: about 40 MB for each million files |
| Memory, explorer open | about 85 MB, and about 100 MB more while it searches all drives |
| Memory, task manager open | about 92 MB |
| Memory, task manager waiting out of sight | about 50 MB (version 0.1.0: up to 160 MB after it was used, on a PC with Intel's graphics) |
| Processor while nothing happens | 0.04 % for the explorer, 0.2 % for the open task manager, nothing while it waits |

## Shortcuts

**Anywhere in Windows**

| Keys | What they do |
|---|---|
| **Ctrl+Alt+Esc** | opens the task manager, also when the PC is stuck (while *Keep counting in the background* is on) |
| **Ctrl+Shift+Esc** | the same, once *Replace Task Manager* is on |

**In PixelR Files**

| Keys | What they do |
|---|---|
| **F7** | two panes, on and off |
| **F6** or **Tab** | to the other pane |
| **Ctrl+P** or **Space** | the preview, on and off |
| **Ctrl+T**, **Ctrl+W** | new tab, close the tab |
| **Ctrl+Shift+T** | opens the tab again that was closed last |
| **middle click** | a folder in a tab beside this one; on a tab: closes it |
| **Ctrl+Tab**, **Ctrl+1** to **9** | the next tab, or that one |
| just type, or **Ctrl+F** | search |
| **Ctrl+L** or **Alt+D** | type an address |
| **Ctrl+C**, **Ctrl+X**, **Ctrl+V** | copy, cut, paste |
| **Ctrl+A**, **Ctrl+Shift+A** | choose all, choose the others |
| **Ctrl+D** | a copy beside it |
| **Ctrl+Z**, **Ctrl+Y** | undo, redo |
| **Ctrl+Shift+N** | new folder |
| **Ctrl+G** | pictures or a list |
| **Ctrl+mouse wheel**, **Ctrl++**, **Ctrl+-** | larger or smaller pictures |
| **←**, **→**, **Space**, **Esc** | in a slideshow: back, on, stand still, end |
| **Ctrl+H**, or the eye at the top right | show or hide hidden files |
| **F2**, **F5** | rename (several at once too), refresh |
| **Delete**, **Shift+Delete** | to the Recycle Bin, or for good |
| **Enter**, **Backspace** | open, up |
| **Alt+←**, **Alt+→**, **Alt+↑** | back, forward, up |
| **Alt+Enter** | properties |
| **Shift+F10** or **Shift+right-click** | Windows' own menu |

**In PixelR Task Manager**

| Keys | What they do |
|---|---|
| just type, or **Ctrl+F** | find an app or a PID |
| **Ctrl+1** to **9**, **Ctrl+Tab** | the pages |
| **Ctrl+N** | run something |
| **Delete**, **Shift+Delete** | end the task, or end it at once |
| **Enter**, **Esc** | open a process, go back |

## Uninstalling, step by step

1. Windows' **Settings → Apps → Installed apps → PixelR → Uninstall**.
2. PixelR asks **"Remove PixelR?"** and says what goes: the program and its entries in the
   Start menu. **Your own files stay as they are.** One switch, off at first, deletes what it
   has kept too: the history, pinned folders and settings.
3. Press **Remove PixelR**. Windows asks for an administrator once, but only if PixelR stood
   in for Task Manager or showed the network speed of each app.
4. **"PixelR is gone"**: folders and Task Manager open with Windows' own programs again.

**Used from a folder, without installing?** Turn off in its Settings what it does in the
place of Windows, then delete the folder.

## Private

No account, no advertising, no tracking. The only thing that goes online by itself
is a look for a newer version, once a day, and you can turn it off. What goes online
when you send files or add a server is in [PRIVACY.md](PRIVACY.md).

## Code signing policy

PixelR's programs aren't signed by a certificate yet, so Windows warns before the first start.
We want to have them signed for free by [SignPath Foundation](https://signpath.org), which signs
open source programs.

- **Who writes and reviews the code:** [Rover1218](https://github.com/Rover1218). What others send
  comes in only as a pull request that Rover1218 has read.
- **Who approves a release:** [Rover1218](https://github.com/Rover1218), each one by hand.
- **Privacy:** what PixelR keeps and what goes online is in [PRIVACY.md](PRIVACY.md).

## What nobody has tried yet

PixelR was built on one PC. These parts are built and tested there, but haven't been tried
in real life, so please tell us how it goes:

- Windows 10, and PCs with an ARM processor
- sending between two homes over the internet, and with many kinds of phones
- cloud drives, and servers on the internet
- photos in the HEIC format
- taking a pendrive or a card out, and opening an ISO like a drive

## For developers and AI helpers

```powershell
git clone https://github.com/Rover1218/PixelR
cd PixelR
cargo test
cargo build --release
```

You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

| File | What is in it |
|---|---|
| [CONTRIBUTING.md](CONTRIBUTING.md) | how to help |
| [docs/how-it-works.md](docs/how-it-works.md) | how the code is put together, and the traps that were already found |
| [AGENTS.md](AGENTS.md) | the same for AI helpers such as Claude, Codex, Copilot, Cursor or Gemini: the commands, a map of the code, the rules |
| [CHANGELOG.md](CHANGELOG.md) | what is new |

Want to help, or stuck somewhere? Come and talk to us on [Discord](https://discord.gg/HwNubv9J5U).

## Built something with PixelR?

Go ahead, that's what it is here for. The [Apache License 2.0](LICENSE) asks you
to keep the [NOTICE](NOTICE) file, and we ask you to say where it comes from:

```markdown
Built with [PixelR](https://github.com/Rover1218/PixelR) by Rover1218
```

## Sponsors

PixelR is free here and stays free. If you or your company want to help pay for
the work, you can [sponsor it on GitHub](https://github.com/sponsors/Rover1218).
If you want, your name (from $100 a month) or your logo (from $500 a month) goes
here with a link while you sponsor.

Sponsors don't decide what gets built.

## Thanks

- [RustyFiles](https://github.com/gelenmedya/rustyfiles) (MIT): the folder `dialog` is taken from it
- [Argus](https://github.com/Ray-lea/Argus): ideas for the task manager. No code was taken
- [iroh](https://github.com/n0-computer/iroh): finds the way to somebody far away
- [rarchive](https://crates.io/crates/rarchive), [zip](https://crates.io/crates/zip), [sevenz-rust2](https://crates.io/crates/sevenz-rust2) and [all the others](THIRD-PARTY-LICENSES.txt)

PixelR's older sibling is [PixelPerch](https://github.com/Rover1218/PixelPerch), a
Dynamic Island and dock for Windows.
