# PixelR: for GitHub Copilot

Read [AGENTS.md](../AGENTS.md) first: the commands, a map of the code and the rules. How each part works, and
the traps that were already found, is in [docs/how-it-works.md](../docs/how-it-works.md).

The shortest version of the rules:

- Never lose or write over a file. Names from elsewhere pass through `archive::inside`.
- `View` and `Files` are pure: they answer with a `Want`; `window.rs` does it, and what takes time runs on a thread.
- Every text on the screen has to be in `src/lang/words.rs` and in all files `src/lang/*.txt`.
- Tests first; no visible window, no network but 127.0.0.1, no real content of anybody's PC in tests.
