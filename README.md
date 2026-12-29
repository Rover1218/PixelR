<div align="center">

<img src="docs/pictures/logo.png" width="96" alt="PixelR's logo">

# PixelR

**A fast file explorer and task manager for Windows 11 and 10.<br>One small program, written in Rust, with no framework.**

[![Build](https://github.com/Rover1218/PixelR/actions/workflows/build.yml/badge.svg)](https://github.com/Rover1218/PixelR/actions/workflows/build.yml)
[![Latest release](https://img.shields.io/github/v/release/Rover1218/PixelR?include_prereleases)](https://github.com/Rover1218/PixelR/releases)
[![Licence: Apache 2.0](https://img.shields.io/badge/licence-Apache%202.0-blue)](LICENSE)
![Windows 11 and 10](https://img.shields.io/badge/Windows-11%20%7C%2010%20%C2%B7%20x64-0078D4)
![20 languages](https://img.shields.io/badge/languages-20-7C3AED)
![Being built right now](https://img.shields.io/badge/status-being%20built%20right%20now-F59E0B)

### [⬇ Download](https://github.com/Rover1218/PixelR/releases) · [Wiki](https://github.com/Rover1218/PixelR/wiki) · [Discussions](https://github.com/Rover1218/PixelR/discussions)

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
- Opens ZIP, 7z, RAR, tar and many more like folders; packs with passwords
- **Send files** to a phone or PC nearby, or straight to **someone far away with a code**
- FTP servers and cloud drives (Google Drive, OneDrive, Dropbox, Box, pCloud)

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

No account, no advertising, no tracking. Nothing goes online by itself. What does
go online when you send files or add a server is in [PRIVACY.md](PRIVACY.md).

## Building it yourself

```powershell
git clone https://github.com/Rover1218/PixelR
cd PixelR
cargo build --release
```

You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools.
[CONTRIBUTING.md](CONTRIBUTING.md) says how to help, and
[docs/how-it-works.md](docs/how-it-works.md) how the code is put together.

## Built something with PixelR?

Go ahead, that's what it is here for. The [Apache License 2.0](LICENSE) asks you
to keep the [NOTICE](NOTICE) file, and we ask you to say where it comes from:

```markdown
Built with [PixelR](https://github.com/Rover1218/PixelR) by Rover1218
```

## Thanks

- [RustyFiles](https://github.com/gelenmedya/rustyfiles) (MIT): the folder `dialog` is taken from it
- [Argus](https://github.com/Ray-lea/Argus): ideas for the task manager. No code was taken
- [iroh](https://github.com/n0-computer/iroh): finds the way to somebody far away
- [rarchive](https://crates.io/crates/rarchive), [zip](https://crates.io/crates/zip), [sevenz-rust2](https://crates.io/crates/sevenz-rust2) and [all the others](THIRD-PARTY-LICENSES.txt)

PixelR's older sibling is [PixelPerch](https://github.com/Rover1218/PixelPerch), a
Dynamic Island and dock for Windows.
