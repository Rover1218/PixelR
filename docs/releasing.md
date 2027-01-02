# Making a release

Only the maintainer does this. GitHub builds the programs, so that everybody can check that
they come from this source. The key for updates stays on the maintainer's PC and never goes
to GitHub: whoever got into the account could send an update to everybody otherwise.

**How far it was tried:** GitHub has built all files once, without a release (31 December 2026), and
`publish-release.ps1` was run on those with a stand-in for GitHub. The draft, GitHub's word for each
file and SignPath are new with the first real release. Versions 0.1.0 to 0.3.0 were built and signed on one PC.

## Step by step

1. Set the version in `Cargo.toml` and write what is new under `## 1.2.3 (day)` in
   `CHANGELOG.md`. Run `cargo test`, and look at the pictures (`python scripts/shots.py`).
2. Push that, and wait until the tests on GitHub are green.
3. Push the tag: `git tag v1.2.3`, then `git push origin v1.2.3`.
4. GitHub (`.github/workflows/release.yml`) runs the tests, builds for x64 and ARM64, has them
   signed where that is set up (below), makes the ZIPs and `SHA256SUMS.txt`, says for each file
   that it was built there, and puts all of it into a **draft** nobody else sees.
5. On the PC with the key: `powershell -ExecutionPolicy Bypass -File scripts\publish-release.ps1`.
   It fetches the draft, checks that every file is what GitHub built from the tag, asks Windows
   Defender, signs `update.json` and `update-arm64.json`, and adds them.
6. Look at the draft on GitHub. Then the same command with `-Publish`.

Installed copies look at the newest release once a day and take only what is signed with the
key they know (`res/update-key.txt`).

To try the building alone, start "Release" by hand on GitHub's Actions page: it makes the files
and no release.

## Built on the PC instead

So 0.2.0 and 0.3.0 were made. After steps 1 and 2: build for both processors from a clean copy of that commit, then
`scripts\package.ps1 -Arm64 -NoBuild`, which packs and signs. Have Windows Defender look at the files, and ask
an older PixelR about them: `PIXELR_AS=0.2.0 PIXELR_FILES=<dist> cargo test live_what_an_older -- --ignored
--nocapture`. The commit the tag is on says `[skip ci]`, or GitHub builds a release of its own beside it.

## Two signatures

| | What for | Who has the key |
|---|---|---|
| Update signature (`update.json`) | an installed PixelR takes only our updates | the maintainer, on one PC |
| Certificate (inside the program) | Windows shows who has made it | SignPath Foundation |

The certificate has to come first: it changes the file, and the update signature is about the
file as it is then.

## When SignPath has said yes

1. In the repository's settings, under Secrets and variables, Actions:
   - variables `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT`, `SIGNPATH_POLICY`;
   - secret `SIGNPATH_API_TOKEN`.
   Without the first one nothing is sent to SignPath, and the programs stay unsigned.
2. At SignPath, link the project to GitHub.com as its trusted build system. What is sent is a
   ZIP with `pixelr.exe` in it: the product name has to be `PixelR`.
3. In the README, under "Code signing policy", put SignPath's own sentence: "Free code signing
   provided by SignPath.io, certificate by SignPath Foundation". Correct what the README and the
   wiki say about Windows' warning.
4. SignPath asks the maintainer to approve each release. GitHub waits five and a half hours for
   that; after it, "Re-run failed jobs" asks once more.

Windows may warn for a while nevertheless: it trusts a program by how many people use it, too.

## When a virus scanner complains

Release nothing it complains about. Microsoft looks at a file that is sent to them:
https://www.microsoft.com/wdsi/filesubmission
