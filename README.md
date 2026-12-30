<div align="center">

<img src="docs/pictures/logo.png" width="96" alt="PixelR's logo">

# PixelR

**A fast file explorer and task manager for Windows 11 and 10.<br>One small program, written in Rust, with no framework.**

[![Build](https://github.com/Rover1218/PixelR/actions/workflows/build.yml/badge.svg)](https://github.com/Rover1218/PixelR/actions/workflows/build.yml)
[![Latest release](https://img.shields.io/github/v/release/Rover1218/PixelR?include_prereleases)](https://github.com/Rover1218/PixelR/releases)
[![Licence: Apache 2.0](https://img.shields.io/badge/licence-Apache%202.0-blue)](LICENSE)
![Windows 11 and 10](https://img.shields.io/badge/Windows-11%20%7C%2010%20%C2%B7%20x64-0078D4)
![20 languages](https://img.shields.io/badge/languages-20-7C3AED)
[![Discord](https://img.shields.io/badge/Discord-join%20us-5865F2?logo=discord&logoColor=white)](https://discord.gg/HwNubv9J5U)
![Being built right now](https://img.shields.io/badge/status-being%20built%20right%20now-F59E0B)

### [⬇ Download](https://github.com/Rover1218/PixelR/releases) · [Wiki](https://github.com/Rover1218/PixelR/wiki) · [Discussions](https://github.com/Rover1218/PixelR/discussions) · [Discord](https://discord.gg/HwNubv9J5U) · [Sponsor](https://github.com/sponsors/Rover1218)

![A PC hangs, three keys open the task manager, and it ends what hangs; files are found while one types; a map shows what fills the drive; and a file goes to a friend far away with a code](docs/pictures/film.webp)

</div>

> [!WARNING]
> **PixelR is being built right now.** This is an early version: it works and is
> tested, but new parts come almost every day and some haven't met many PCs yet.
> Keep a backup of what matters to you, and please
> [tell us](https://github.com/Rover1218/PixelR/issues/new/choose) what goes wrong.

![The task manager: apps and background processes with processor, memory, disk and graphics card](docs/pictures/processes.png)

## What it does

**PixelR Files**

- Tabs, two panes, preview, undo and redo, renaming many files at once
- **Search over all drives** while you type, narrowed by kind, size, day or colour
- A **picture map** of what fills a drive, and a finder for **duplicates**
- **Two folders kept in sync**, for example with a pendrive
- **PixelR's own window** where other programs open or save a file, if you switch it on
- Opens ZIP, 7z, RAR, tar and many more like folders; packs with passwords
- **Send and get files**: a phone or PC nearby needs no app, **someone far away** needs a code
- What is on its way goes on **when the window is closed**
- SFTP and FTP servers, and cloud drives (Google Drive, OneDrive, Dropbox, Box, pCloud)

**PixelR Task Manager**

- Waits out of sight, so **it opens even when the PC is stuck**
- Every app and process, as a list or as a tree; end, pause, or set rules that stay
- Processor, memory, every disk, network and graphics card, and temperatures
- **30 days of history**: what each app used, day by day
- **Which app holds this file?** Drop it on the window
- Connections, services, startup and scheduled tasks

It speaks 20 languages, tells screen readers what is on the window, and can stand
in for Windows' own Explorer and Task Manager. Both are switches, and turned off
they give you Windows' own back.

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

<a href="https://discord.gg/HwNubv9J5U"><img src="docs/pictures/discord.webp" alt="Join our Discord: get help, tell us your idea, and build PixelR with us"></a>

## Everything it can do

<details>
<summary><b>Files</b>: the whole list</summary>

- Tabs that can be moved and pulled out into a window, and that come back next time
- Two panes, a preview with pictures, text, films and music
- List or pictures, grouped by day, kind, size, letter or colour; each folder keeps its own
- Undo and redo, also for moving, renaming and deleting
- Rename many files at once by a pattern
- Pinned folders, a terminal here, new empty file
- Search over all drives, narrowed by kind, size, day or colour
- Picture map of a drive, folder sizes, duplicates compared byte for byte
- Colour tags that stay when a file is renamed or moved
- Compare two folders and copy what is new
- Convert pictures (JPG, PNG, TIFF, BMP), films (MP4, a smaller MP4, only the sound) and sound (MP3, M4A, FLAC, WAV)
- Two folders kept in sync, both ways
- Says which app holds a file that can't be moved or deleted
- Archives: look inside, pack, unpack, add to and delete from a ZIP, passwords, parts
- Unpack an archive and free its room at the same time, where the drive is nearly full
- Send files to a phone or PC on the same Wi-Fi and get some from there, without an app; or to and from someone far away with a code
- Sending, packing, copying and converting go on when the window is closed, with an icon by the clock
- SFTP, FTPS and FTP servers, Google Drive, OneDrive, Dropbox, Box and pCloud
- Phones, network computers, drag and drop in and out
- PixelR's own window where other programs open or save a file, as a switch in Settings

</details>

<details>
<summary><b>Task Manager</b>: the whole list</summary>

- Always ready: it waits out of sight, and opens when the PC is stuck
- Apps and processes as a list or a tree, with the columns you choose
- End, force, end with all it started, pause, restart Explorer, run something new
- Network speed of each app
- Rules that stay: priority, processors and efficiency mode for an app
- Threads and libraries of a process, and every file and connection it has open
- Pull the aim onto a window to find its process
- Marks apps that may be leaking memory
- Processor, memory, every disk, network, graphics card and NPU by itself, with graphs
- Temperatures, where they can be read without a driver
- 24 hours and 30 days of history, and who was busy at a moment
- Which app talks to whom, on which port
- Which app holds which file: drop a file on the window
- Startup, services and scheduled tasks: switch, start, stop, run now
- Health, warmth and hours of each drive

</details>

<details>
<summary><b>Both</b></summary>

- For Windows 11, and for Windows 10 from version 2004 (May 2020) on
- 20 languages, light and dark, screen readers
- Can stand in for Windows' Explorer and Task Manager, and gives them back
- Installs without an administrator, or runs from a folder

</details>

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
| **Ctrl+Tab**, **Ctrl+1** to **9** | the next tab, or that one |
| just type, or **Ctrl+F** | search |
| **Ctrl+L** or **Alt+D** | type an address |
| **Ctrl+C**, **Ctrl+X**, **Ctrl+V** | copy, cut, paste |
| **Ctrl+A** | choose all |
| **Ctrl+Z**, **Ctrl+Y** | undo, redo |
| **Ctrl+Shift+N** | new folder |
| **Ctrl+G** | pictures or a list |
| **Ctrl+H** | show or hide hidden files |
| **F2**, **F5** | rename (several at once too), refresh |
| **Delete**, **Shift+Delete** | to the Recycle Bin, or for good |
| **Enter**, **Backspace** | open, up |
| **Alt+←**, **Alt+→**, **Alt+↑** | back, forward, up |
| **Shift+F10** or **Shift+right-click** | Windows' own menu |

**In PixelR Task Manager**

| Keys | What they do |
|---|---|
| just type, or **Ctrl+F** | find an app or a PID |
| **Ctrl+1** to **9**, **Ctrl+Tab** | the pages |
| **Ctrl+N** | run something |
| **Delete**, **Shift+Delete** | end the task, or end it at once |
| **Enter**, **Esc** | open a process, go back |

## How fast is it?

Measured on one laptop with 12 logical processors, in December 2026. Yours will
differ.

| | |
|---|---|
| The window is there | in less than 0.1 s |
| A folder with 100,000 files opens | in 0.10 to 0.12 s |
| A search over 2.5 million names | in 0.003 to 0.11 s, once the drives were read |
| The task manager, while 12 programs crowd one processor core | in 0.03 s, as it waits already; started from nothing it took 15 s |
| Memory of the explorer's window | about 80 MB |

## Installing

1. Download `pixelr.exe` from the [releases](https://github.com/Rover1218/PixelR/releases) and start it.
2. It isn't signed yet, so Windows warns you: **More info**, then **Run anyway**.
3. It offers to install itself for you alone, without an administrator, or to be used from the folder it is in.

Windows' list of installed apps has it, and takes it off again. More in the
[wiki](https://github.com/Rover1218/PixelR/wiki/Installing).

## Private

No account, no advertising, no tracking. The only thing that goes online by itself
is a look for a newer version, once a day, and you can turn it off. What goes online
when you send files or add a server is in [PRIVACY.md](PRIVACY.md).

## Building it yourself

```powershell
git clone https://github.com/Rover1218/PixelR
cd PixelR
cargo build --release
```

You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools.
[CONTRIBUTING.md](CONTRIBUTING.md) says how to help, and
[docs/how-it-works.md](docs/how-it-works.md) how the code is put together.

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
