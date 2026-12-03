# Tooling

## Layout

```
<year>/<impl>/aoc.toml     how this implementation is built and run (see below)
<year>/<impl>/...          the solutions
tools/aoc/                 the `aoc` CLI (Rust)
results.json               verified status per solution (written by CI; no answers)
```

An implementation is any directory `<year>/<impl>/` with an `aoc.toml`. The
directory name is its id, so a year can have several (`rust`, `rust-simd`,
`haskell`, ...).

### The solution contract

* The puzzle input arrives on **stdin**. `AOC_YEAR`, `AOC_DAY` and `AOC_PART`
  are also set.
* The answer is the **last non-empty line of stdout**, so debug output printed
  before it is fine. stderr is free-form, and the place for debug output:
  `cargo aoc run` shows it as it's printed, and `cargo aoc test --stderr`
  under each result.
* Exit with status 0.
* Runs have **no network access**, read-only source, an 8 GB memory limit and a
  timeout (60s by default).

### `aoc.toml`

```toml
language = "rust"
# The toolchain, pinned by digest (`cargo aoc toolchain pin 2025/rust` fills it in)...
image = "docker.io/library/rust:1.91.1-slim@sha256:..."
# ...or built from a Dockerfile in this directory: dockerfile = "Dockerfile"

# Which solutions exist. Placeholders: {day} = 7, {dd} = 07, {part} = 1 or 2.
# Without {part}, each day has both parts. A trailing / matches directories.
discover = "{dd}/part{part}/Cargo.toml"
# ...or list them: days = [1, 2, 3]

# Commands run with `sh -c` in the container, in this directory (mounted at
# /src). {cache} is a per-implementation directory that persists between runs.
# Builds may use the network; a build without {day}/{dd}/{part} runs once.
build = "cargo install --locked --path {dd}/part{part} --root {cache}/out/{dd}-{part}"
run = "{cache}/out/{dd}-{part}/bin/*"

sources = "{dd}/part{part}"   # files that make up one solution (cache keys); default: everything
timeout = "60s"
# platform = "linux/amd64"    # if the image has no build for your machine

[env]
CARGO_HOME = "{cache}/cargo-home"

[day.12]                       # per-day overrides
timeout = "5m"
# parts = [1]                  # when `discover` has no {part}

[new]                          # how `cargo aoc new` scaffolds a solution (optional)
template = "template"          # copied in first (see below)
command = "cargo init --vcs none --name part{part} {dd}/part{part}"  # then run like `build`
```

### Scaffolding: `[new]`

`cargo aoc new YEAR DAY [PART]` creates a solution from the implementation's
`[new]` section, then downloads the day's input and any answers you've already
submitted, as `fetch` would. Use `--no-fetch` to skip the download, for example
when offline. A failed download never undoes the scaffold.

1. **`template`** names a folder that mirrors the implementation's layout. Its
   files are copied in, with `{{year}} {{day}} {{dd}} {{part}}` expanded in both
   file names and contents. The double braces keep code like Rust's
   `println!("{day}")` or Python's `f"{day}"` intact. A Python implementation
   whose `discover` is `{dd}/{part}.py` needs just one file:
   `template/{{dd}}/{{part}}.py`.
2. **`command`** (optional) then runs exactly like `build`: in the
   implementation's pinned toolchain container, with network access and the
   `{day} {dd} {part}` placeholders. Use it for anything a file copy can't do.
   The Rust implementations copy `template/{{dd}}/part{{part}}/src/main.rs`,
   then run `cargo init` and `cargo generate-lockfile`. Because the pinned `cargo`
   does this, the edition and lockfile format always suit that toolchain.

`new` never overwrites anything. If the command fails, everything it created is
removed, so you can fix the problem and re-run. Templates belong to an
implementation because they depend on its toolchain. For example, Bun 1.0.15's
`Bun.stdin.text()` fails on piped input, so the 2023 template avoids it. When
you start a new implementation, copy the previous one's `aoc.toml` and
`template/` and adjust them.

Implementations without `[new]`, such as the 2021/2022 Haskell projects (each new
day also has to be registered in `Main.hs`), are set up by hand.

Upgrading a toolchain is a deliberate edit to one implementation's manifest;
nothing else moves. Start a new year (or a new compiler version) by adding a new
implementation with a new image.

## The `aoc` CLI

Needs Docker and Rust. Podman (`AOC_CONTAINER_RUNTIME=podman`) is untested, and
`toolchain pin` needs Docker. `cargo aoc` is an alias (`.cargo/config.toml`)
that compiles the CLI on first use and incrementally after that, so it works
from anywhere in the repository.

```sh
cargo aoc list                       # implementations and their solutions
cargo aoc new 2025 8                 # scaffold day 8 part 1 and download its input
cargo aoc new 2025 8 2               # ...and part 2 (--impl ID if the year has several)
cargo aoc test 2025/7                # build, run and check day 7 (all implementations)
cargo aoc test 2025 --impl rust      # one implementation
cargo aoc test 2025/7/2 --examples   # against the examples instead of the real input
cargo aoc test 2025/7/2 --example 2  # ...just one, by number or name
cargo aoc test 2025/7 --stderr       # show each solution's stderr under its result
cargo aoc run 2025 7 1               # print the answer (checks it if one is recorded)
cargo aoc run 2025 7 1 --input -     # ...on input from stdin
cargo aoc run 2025 7 1 --example 1   # ...on an example, checking its answer
cargo aoc examples 2025              # list the examples (--json for editors)
cargo aoc run 2025 7 1 --native      # use the host toolchain: fast, not reproducible
cargo aoc build --since main         # build implementations changed since a git ref
cargo aoc fetch 2025 7               # download input + your submitted answers
cargo aoc readme                     # rebuild the progress table from results.json
cargo aoc toolchain pin 2025/rust    # resolve an image tag to a digest
cargo aoc setup --data-repo URL      # one-time: clone the data repo, install hooks
cargo aoc data sync                  # sync the data repo now (normally automatic)
cargo aoc doctor                     # check the setup
```

Selectors are `YEAR`, `YEAR/DAY` or `YEAR/DAY/PART`. Run `cargo aoc help <command>`
for all options.

## Workflow

After one-time setup (below) you only ever work in this repository: `cargo aoc`
commits and pushes the private data repository itself.

**One-time setup on each machine:**

1. Create an empty **private** repository on GitHub for the puzzle data, e.g.
   `AdventOfCode-data` (once; not per machine).
2. Put your adventofcode.com `session` cookie in `.env` (see [Puzzle data](#puzzle-data)).
3. `cargo aoc setup --data-repo git@github.com:<you>/AdventOfCode-data.git`.
   This clones the data repository into `.aoc-data/`, installs this repository's
   git hooks, and downloads inputs and answers for any existing solutions that
   lack them.

**New implementation** (a language in a year):

1. Create `<year>/<name>/aoc.toml`. The easiest way is to copy the previous one
   in that language, along with its `template/`. Set `image` to a plain tag,
   such as `docker.io/library/rust:1.97.0-slim`.
2. Run `cargo aoc toolchain pin <year>/<name>` to record the image's digest.
3. Commit. `cargo aoc list` shows the new implementation with no days yet. Years
   from 2025 on have 12 days.

**New day:**

1. `cargo aoc new 2026 8` scaffolds part 1, with the stdin boilerplate already
   written, and downloads the input into the data repository.
2. Iterate. `cargo aoc run 2026 8 1 --native` is fast. `cargo aoc test 2026/8/1`
   uses the pinned container, and prints `output: ...` until an answer is recorded.
3. Submit the answer on adventofcode.com. Then run `cargo aoc new 2026 8 2` to
   scaffold part 2; it also records part 1's answer. After submitting part 2,
   run `cargo aoc fetch 2026 8` to record that answer.

**Test cases:** example inputs come from the puzzle text, so they live in the
data repository as well, in `.aoc-data/2026/08/examples.toml`. Write each
example's input in place, with its expected answers:

```toml
[[example]]
text = '''
1abc2
pqr3stu8vwx
'''
part1 = "142"

[[example]]
name = "overlapping words"   # shown in results; "example 2" otherwise
text = '''
eightwothree
'''
part2 = "83"

[[example]]
input = "big.txt"            # or a file next to examples.toml
part1 = "4361"
```

`'''` strings are TOML's literal multi-line strings: backslashes and quotes
are kept as written, the newline after the opening `'''` is dropped, and the
last one is kept, as in an input file. Leave out a part until you know its
answer. Then run `cargo aoc test 2026/8 --examples`. They're committed and
pushed with the next sync, at the latest when you next push. Use `--input FILE`
(or `-` for stdin) with `cargo aoc run` for one-off inputs.

**Pushing:** commit the solution (for Rust, its `Cargo.toml`, `Cargo.lock` and
`src/`) and `git push`.

1. The pre-push hook first records the answers you've submitted for the
   solutions being pushed. It then pushes the data repository, so CI finds
   everything it needs. It never blocks a push.
2. CI verifies the changed solutions. When a result changes, it commits the
   progress table to `main`, so run `git pull --rebase` before you next push.

A pull request from a branch is also checked against your data, but only `main`
updates the README.

## Puzzle data

Puzzle inputs and answers are copyrighted and must not be published, so they
live in a separate **private** repository, laid out as:

```
<year>/<dd>/input.txt
<year>/<dd>/answers.toml     part1 = "1234"  part2 = "5678"
<year>/<dd>/examples.toml    [[example]]  text = '''...'''  part1 = "..."   (optional)
<year>/<dd>/*.txt            example inputs kept in files, as input = "1.txt" (optional)
```

For "read the letters off the ASCII art" puzzles, use `part2_output = """..."""`
in `answers.toml` to compare the full output instead.

`cargo aoc setup --data-repo <url>` clones it to `.aoc-data/` (gitignored), or
to `AOC_DATA_DIR` if that is set. Settings go in a gitignored `.env` file at the
repository root:

```sh
AOC_SESSION=...           # the `session` cookie from adventofcode.com
AOC_USER_AGENT="github.com/DanielPower/AdventOfCode by you@example.com"
# AOC_DATA_DIR=~/src/AdventOfCode-data   # if not .aoc-data/
# AOC_DATA_SYNC=off                      # to manage the data repository yourself
# AOC_EXTRA_CA=/path/to/ca-bundle.crt    # behind a TLS-intercepting proxy: a full
#                                        # bundle (system CAs plus the proxy's), used in builds
```

A data directory inside this repository must be gitignored; `cargo aoc` refuses
to run otherwise.

`cargo aoc fetch YEAR [DAY]` downloads inputs and scrapes the answers you have
already submitted from the puzzle pages. It skips files that exist and waits
between requests. `cargo aoc new` does the same for the day it scaffolds.
`cargo aoc data import` moves files from the old layout (`<year>/data/DD.in`,
`DD.P.out`) into the data directory.

**You never commit to the data repository yourself.** `cargo aoc` keeps it in
sync:

* `new`, `fetch` and `data import` pull first, then commit and push what they wrote.
* `test` and `run` pull (at most every 5 minutes) when an input or answer is
  missing locally, so data recorded on another machine turns up.
* The pre-push hook records answers for the solutions you push (up to 6 days per
  push; for more, run `cargo aoc setup` again) and pushes the data repository.
* Offline, changes are committed locally and pushed by the next sync.
  `cargo aoc data sync` forces one, and `cargo aoc doctor` shows the state.
* If two machines changed the same file, nothing is overwritten:
  the sync stops and prints the `git` command to resolve it.

## Continuous integration

`.github/workflows/verify.yml` runs on pushes to `main`, on pull requests,
weekly, and on demand:

1. It checks out the private data repository with a read-only deploy key.
2. `aoc test --ci --save --changed` builds and runs every solution whose source,
   manifest, toolchain or data changed since the last recorded result. The weekly
   run re-verifies everything to prove old toolchains still work.
3. It regenerates the progress table and commits `README.md` and `results.json`.

`--ci` never prints answers, solution output or solution stderr (build errors
are shown; they contain code, not input), and masks every answer in the log.
Pull requests from forks get no secrets, so they only build.

One-time setup:

1. Set up the data repository (see [Workflow](#workflow)).
2. `ssh-keygen -t ed25519 -f aoc-data-key -N ""`. Add `aoc-data-key.pub` as a
   **read-only deploy key** on the data repository, and the private key as the
   secret `AOC_DATA_DEPLOY_KEY` on this one.
3. If the data repository isn't named `<this repo>-data`, set the Actions
   variable `AOC_DATA_REPO` to `owner/name`.
4. Optional: set the variable `DOCKERHUB_USERNAME` and the secret `DOCKERHUB_TOKEN`
   (a read-only access token) to avoid Docker Hub's anonymous pull limits.
5. If `main` is protected, allow GitHub Actions to push to it.
