# Security policy

## Supported versions

PixelR is being built right now. Only the
[latest release](https://github.com/Rover1218/PixelR/releases) gets fixes.

## Reporting a problem

Please **don't** open a public issue for a security problem.

Report it privately instead:
[Security → Report a vulnerability](https://github.com/Rover1218/PixelR/security/advisories/new).
Only the maintainer can see it.

Please include:

- what the problem is and what someone could do with it;
- the steps to show it, and your PixelR and Windows versions.

You'll get a reply as soon as possible. Once a fix is out, the report can be
made public, with credit to you if you'd like.

## Worth a close look

These parts take in things from somebody else, so problems there matter most:

- `src/files/away.rs`: files from another PC over the internet
- `src/files/share.rs`: the small web server for devices on the same network
- `src/files/archive.rs`, `eat.rs`, `edit.rs`: archives
- `src/files/server.rs`: FTP servers
- `src/defaults.rs`, `src/setup.rs`: what is written into the registry
