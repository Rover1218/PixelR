# Changelog

## 0.3.0 (3 January 2027)

- **Smooth movement:** menus and windows open softly, tabs slide, another folder comes from the side it lies
  on, files glide into their new place, one that was deleted fades, and the wheel scrolls smoothly. It has a
  switch of its own in Settings. Until somebody uses that, it is as Windows' own animations are set.
- The preview springs open also where Windows' animations are off, once that switch is on.
- **Typing:** in every box (renaming, the address, the search, passwords) the arrow keys, Home, End and the
  mouse put the caret where you want it, Shift and the mouse choose a part, a double click a word. Ctrl+C,
  Ctrl+X and Ctrl+V work in all of them, and so does a right click.
- In the search, Delete is about the text once you have gone into it, and no longer about a file.
- Renaming a file chooses its name without the ending.
- **How full the drives are**, and what the Recycle Bin holds, is seen as it changes, on Home and in the
  sidebar: also when another program deletes or copies something.
- A click on a file or folder no longer ticks it: it is only marked. The tick is for what you tick, or for several.
- **Hidden files** have a button of their own, an eye beside the one for pictures (Ctrl+H).
- A folder that was copied can be pasted into the address: that is its path.
- **Sending to someone far away can be paused**, on both sides, and goes on from where it was. Each sees when the
  other one has paused it. With several PCs at once each has its own pause and stop; the others aren't held up.
  It also works with somebody who still has 0.2.0, only that they don't see why nothing comes.

## 0.2.0 (1 January 2027)

- The task manager that waits out of sight gives back the memory it needed while it was used: about
  47 MB instead of up to 160 MB on a PC with Intel's graphics. The open windows need less, too.
- After opening or saving a file in PixelR's window, the program that asked is in front again, and not
  some other window.
- A switch changed in the settings of one window changes in the other one, too. When a virus scanner
  has taken away the part for administrators, the settings say so.
- The program says its name and version in Windows.
- **Properties** is in the right-click menu, for files, folders and drives, and on Alt+Enter.
- The right-click menu is shorter: what is wanted now and then stands in groups, like *Pack*, *Picture*
  and *Tools*.
- **Tabs:** a middle click opens a folder in a tab beside this one and closes a tab; Ctrl+Shift+T opens
  the last closed one again.
- **Files:** *Open with…*, *Run as administrator*, *Copy to…* and *Move to…* with the folders used last,
  *Make a copy* (Ctrl+D), *New folder with these*, *Make a link*, *Shortcut on the desktop*, *Copy name*,
  *Choose the others* and a *Checksum* that is compared with the one from the download page.
- **Pictures:** turn them without losing anything, a slideshow, one PDF of several, the text in a picture
  onto the clipboard, as desktop background. In a folder they have four sizes, with Ctrl and the wheel.
- A screenshot on the clipboard can be pasted into a folder: it becomes a PNG.
- **Home** shows what was opened lately, and can empty the Recycle Bin.
- **Drives:** an ISO opens like a drive; pendrives, cards and discs can be taken out safely, and PixelR
  says which app still uses them.
- A search can be kept in the sidebar. A folder opens when files are held over it for a second.
- In a folder of code it is marked what has changed or is new since Git wrote it down.
- While something is copied, packed or sent the PC doesn't go to sleep, and the button on the taskbar
  lights up when it is over.
- The preview springs open and closed.
- Task Manager: *Search online* in the right-click menu. On the page *In use* the buttons work for a
  program that holds something several times, and say so when it has ended already.
- Temperatures are green, yellow and red.
- Home shows how full the drives are now: after something was deleted, with Refresh, and when one comes
  back to the window.
- A day in the History has 24 hours, so four busy hours no longer look like a whole day.
- Hard disks and SATA drives say how long they were on, how warm and how worn they are, as far as they
  tell. Before only NVMe drives did.
- The picture map shows after half a second and fills up while a drive is measured. The next time it
  begins with the last one.
- The picture map has more colours: code and data are kinds of their own, for the search as well, and
  room that is too small to show single files has the colour of what most of it is.

## 0.1.0 (31 December 2026)

The first version that can be downloaded.

### Files

- Tabs, two panes, preview (pictures, text, coloured code, PDFs, films and music), undo and redo,
  renaming many files at once, colours, groups, Home with all drives.
- Search over all drives while you type, narrowed by kind, size, day or colour.
- Archives: ZIP, 7z, RAR, tar and more open like folders; packing with a password and in parts, on
  every processor at once; unpacking that frees the archive's room meanwhile.
- **Send** and **Get**: to and from a phone or PC on the same network without an app, and to or
  from someone far away with a code, encrypted and straight from PC to PC.
  - It goes on by itself when the internet was gone, and when PixelR's window is closed.
  - **After a crash or a restart of either PC it goes on with the same code.** What is there is
    compared first, so nothing broken stays.
  - When a file changes meanwhile, only that one is sent again.
  - Up to four PCs get it at the same time, each with a bar of its own.
- Two folders kept in sync, both ways, for example with a pendrive.
- A picture map of what fills a drive, folder sizes, and duplicates, which show while they are
  still being looked for.
- Pictures, films and sound into other formats.
- SFTP, FTPS and FTP servers; Google Drive, OneDrive, Dropbox, Box and pCloud.
- PixelR's own window where other programs open or save a file, as a switch in Settings.
- Which app holds a file that can't be moved or deleted.

### Task Manager

- Always ready: it waits out of sight, so it opens when the PC is stuck.
- Apps and processes as a list or a tree; end, pause, rules that stay.
- Performance of processor, memory, every disk, network and graphics card, and temperatures.
- 30 days of history, network speed of each app, connections, which app holds which file, startup,
  services, scheduled tasks, drives.
- Who has signed a program.

### Both

- Windows 11, and Windows 10 from version 2004 on; x64 and ARM64.
- 20 languages, light and dark, screen readers.
- One file that installs itself without an administrator, or runs from its folder; a window of its
  own for uninstalling.
- Looks for a newer version once a day and puts it in place when you say so. Only what is signed
  with the project's own key is taken.
