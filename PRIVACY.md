# Privacy

**In short:** PixelR has no account, no advertising and no tracking. Its maker,
Rover1218, receives nothing about you. What the app keeps stays on your PC.

## What it keeps

All of it is in the folder `data` beside the program:

| What | What for |
|---|---|
| What each app used: processor time, bytes read and written | the 30 days in History |
| The names, sizes and dates of the files on your drives | the search over all drives |
| Pinned folders, kept searches, tabs, colours, rules, columns, language | so they are there next time |
| The last 40 files you opened in PixelR and the last 20 folders you put something into | to show them on Home and under *Copy to…*. **Forget these** on Home deletes the list |
| Addresses of servers you add | to show them on Home. Their passwords are kept by Windows, not by PixelR |
| What is on its way to or from someone far away: names, sizes, and the code, which only your own Windows account can read | so that it can go on after a crash. Gone as soon as everything has arrived, or when you give it up |

Uninstalling asks whether this is to be deleted too.

## What goes online

One thing goes online by itself: once a day PixelR asks GitHub whether there is a
newer version, and fetches it if there is one. GitHub sees your IP address and
the name and version of the program, as with any download; nothing about you or
your PC is sent. Nothing is installed until you press the button. Turn it off under Settings,
About PixelR.

These go online when you use them:

| When you | What goes where |
|---|---|
| send to someone far away, or get files with a code | the files go to the other PC, encrypted. To find each other, both PCs ask servers of the [iroh](https://www.iroh.computer) project, which see your IP address and random numbers made for this one sending. When no direct way is found, the encrypted files pass through one of their relays, which can't read them |
| send to a phone or PC nearby, or get files from there | the files go over your own network, not encrypted, only to whoever has the address on your screen. Nothing leaves your network |
| add a server | your name, password and files go to that server. With `ftp://` they aren't encrypted, with `ftps://` and `sftp://` they are. The key of an SFTP server you said yes to is kept on this PC, so that another one can't take its place |
| add a cloud drive | [rclone](https://rclone.org), a program of its own, talks to the cloud you chose |
| press **Search online** on a program | your browser asks Google for the program's name, like `notepad.exe`. Where it lies on your PC isn't sent |
| press a link on the About page | your browser opens it: Discord, GitHub |
