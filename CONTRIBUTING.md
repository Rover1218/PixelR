# Contributing to PixelR

Thanks for wanting to help! Bug reports, ideas, translations and code are all
welcome. **PixelR is young**, so things change quickly: please
ask before you start on something big.

## Before you start

- **Found a bug?** [Open an issue](https://github.com/Rover1218/PixelR/issues/new/choose)
  with what you did, what happened, and your Windows version.
- **Have an idea or a question?** Start a
  [discussion](https://github.com/Rover1218/PixelR/discussions) first, or talk to us
  on [Discord](https://discord.gg/HwNubv9J5U).
- **Found a security problem?** Don't open an issue; see [SECURITY.md](SECURITY.md).

## Building

You need Windows 11 or 10, [Rust](https://rustup.rs) and the Visual Studio C++
build tools.

```powershell
git clone https://github.com/Rover1218/PixelR
cd PixelR
cargo test
cargo build --release
```

`target\release\pixelr.exe` is the app. The release build takes several minutes.
How the code is put together is in [docs/how-it-works.md](docs/how-it-works.md).

## Making a change

- Keep each pull request to one fix or one feature.
- `cargo test` must pass. Write the test first where you can: work out positions
  and decisions in plain functions and test those.
- `python scripts/shots.py` draws every page with made-up content. Look at those
  after changing anything that is drawn.
- Keep the style of the code around you. Comments are short, plain English that
  says *why*.
- New files need PixelR's note at the top: `python scripts/headers.py` writes it.
- Commit messages start with `feat:`, `fix:`, `docs:`, `test:`, `chore:` or
  `refactor:`.
- Never put anything from your own PC (names, files, networks, window titles)
  into screenshots, tests or logs.

## Rules that never bend

- **Never lose a file.** Nothing is written over without a question. What comes
  in goes into a new file or folder first.
- **Never end the wrong process.** Always by its number *and* start time.
- **Nothing goes online by itself**, but the look for a newer version once a day, which can be
  switched off.

## Translations

English, Bangla and Hindi are in `src/lang/words.rs`; the other 17 languages have
a file each in `src/lang`. Each line is the English text, a Tab, and the
translation. A new English text needs a line in all of them: a test says which is
missing.

**None of the translations was checked by a native speaker yet.** If you read one
of them, correcting it is the easiest way to help.

## Licence

PixelR is under the [Apache License 2.0](LICENSE). What you contribute is under
the same licence. If you build something with PixelR, keep the [NOTICE](NOTICE)
file and say that it comes from PixelR.

## Code of conduct

Please be kind and patient with everyone here. See
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
