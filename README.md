# Brew Script

[![CI](https://github.com/gfoiani/brewscript/actions/workflows/ci.yml/badge.svg)](https://github.com/gfoiani/brewscript/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/gfoiani/brewscript)](https://github.com/gfoiani/brewscript/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A small beer-themed scripting language, written from scratch in Rust with no dependencies.

```
recipe ibu(alpha, grams, liters, utilization) {
  serve alpha * grams * utilization * 10 / liters
}

taste ibu(12, 30, 20, 0.23) > 40 {
  cheers("This is an IPA")
} otherwise {
  cheers("It needs more hops")
}
```

Nobody needed it, and that is the point. With AI, rebuilding something from zero can feel
cheaper than looking for what already exists, and a programming language is the extreme
case. An AI agent, Claude Code, wrote the code. It works, it is tested, and it is an
experiment: please do not run your brewery on it.

- [Install](#install)
- [Your first program](#your-first-program)
- [The language in five minutes](#the-language-in-five-minutes)
- [Command line](#command-line)
- [How it works](#how-it-works)
- [Speed](#speed)
- [Limits](#limits)
- [Development](#development)

## Install

### macOS and Linux, with Homebrew

```sh
brew install gfoiani/brewscript/brewscript
```

This downloads a ready-made program, so you do not need Rust. It works on Apple silicon and
Intel Macs, and on 64-bit ARM and Intel/AMD Linux. If you do not have Homebrew yet, get it
from [brew.sh](https://brew.sh).

Check that it is there:

```sh
brewscript --version
```

To update or remove it:

```sh
brew update && brew upgrade gfoiani/brewscript/brewscript
brew uninstall brewscript
```

The command is called `brewscript`, because `brew` is Homebrew itself.

### Windows

Homebrew does not run directly on Windows, so there are two ways:

- **With Homebrew, inside WSL.** [Install WSL](https://learn.microsoft.com/windows/wsl/install)
  and then Homebrew in it, and use the same `brew install` command as above.
- **Without Homebrew.** Download the file ending in `x86_64-pc-windows-msvc.zip` from the
  [latest release](https://github.com/gfoiani/brewscript/releases/latest), extract it, and
  run `brewscript.exe` from a terminal opened in that folder. The program is not signed, so
  Windows may ask you to confirm the first time.

### Without a package manager

Every [release](https://github.com/gfoiani/brewscript/releases/latest) has an archive for
each platform, and a `SHA256SUMS` file to check the download.

### From source

You need [Rust](https://rustup.rs) 1.88 or newer:

```sh
cargo install --git https://github.com/gfoiani/brewscript
```

## Your first program

Save this as `hello.brew`:

```
pour beers = 3
cheers("Beers in the fridge: " + text(beers))
```

Run it:

```console
$ brewscript hello.brew
Beers in the fridge: 3
```

If you forget `text()`, Brew Script does not guess. It tells you where it stopped and what to
do about it:

```
error: '+' does not work between text and number: convert with text()
 --> hello.brew:2:32
  |
2 | cheers("Beers in the fridge: " + beers)
  |                                ^
```

Without a file, `brewscript` starts the interactive mode. It shows the value of what you
type, and Ctrl-D exits:

```console
$ brewscript
> pour n = 3
> n * 2
6
```

There are more programs in [examples/](examples/), each with its expected output. For a
complete project, see [brew-day](https://github.com/gfoiani/brew-day), which turns a beer
recipe into the sheet to follow while brewing.

### History in the interactive mode

The interactive mode does not remember what you typed.
[rlwrap](https://github.com/hanslub42/rlwrap), a separate program, adds that on macOS, Linux
and WSL:

```sh
brew install rlwrap
rlwrap brewscript
```

Now the up and down arrows bring back earlier lines, Ctrl-R searches them, and the left and
right arrows move inside the line. The history is kept in `~/.brewscript_history`, so it is
still there the next time. Only the lines are kept: variables and recipes start from zero in
each session.

To have it every time, add this line to `~/.zshrc`, or to `~/.bashrc` if you use Bash, and
open a new terminal:

```sh
alias brewscript='rlwrap brewscript'
```

Running a file with `brewscript hello.brew` works as before.

## The language in five minutes

| Brew Script | In other languages |
|---|---|
| `pour x = 1` | declare a variable |
| `recipe f(a, b) { }` | define a function |
| `serve value` | return |
| `taste` / `otherwise` | if / else |
| `ferment` | while |
| `fresh` / `stale` | true / false |
| `empty` | null |
| `and`, `or`, `not` | logical operators |

**Variables.** `pour` creates one, and a plain `=` changes it. There are no semicolons: each
statement goes on its own line.

```
pour liters = 20
liters = liters - 2   // two liters for the brewer
```

**Conditions** must be `fresh` or `stale`. A number or a text is not a condition.

```
taste liters > 15 {
  cheers("Plenty")
} otherwise taste liters > 5 {
  cheers("Enough for tonight")
} otherwise {
  cheers("Time to brew")
}
```

**Loops.** There is only one, `ferment`, which repeats while its condition is `fresh`.

```
pour day = 1
ferment day <= 3 {
  cheers("Day", day)
  day = day + 1
}
```

**Lists** start at 0 and never change. `add` gives you a new list, so keep the result:

```
pour beers = ["IPA", "Stout"]
beers = add(beers, "Lager")
cheers(beers[2], size(beers))   // Lager 3
```

**Recipes** are values: you can put them in a variable, pass them around and return them. They
remember the place where they were written.

```
recipe new_tap(name) {
  pour pints = 0
  recipe fill() {
    pints = pints + 1
    serve name + " #" + text(pints)
  }
  serve fill
}

pour ipa = new_tap("IPA")
cheers(ipa())   // IPA #1
cheers(ipa())   // IPA #2
```

**Built-in recipes.** These seven, and no others:

| Recipe | What it does |
|---|---|
| `cheers(a, b, ...)` | prints its arguments separated by a space |
| `text(value)` | turns a value into text |
| `number(text)` | reads a number from a text, or gives `empty` if it cannot |
| `round(number, digits)` | rounds to 0-15 decimal digits |
| `size(value)` | counts the items of a list or the characters of a text |
| `add(list, item)` | gives a new list with the item at the end |
| `kind(value)` | gives the name of the kind of a value, such as `"number"` |

More detail:

- [docs/ONE-PAGE.md](docs/ONE-PAGE.md) has all the rules on one page. Paste it to an AI
  agent that has never seen Brew Script and it can write programs in it.
- [docs/LANGUAGE.md](docs/LANGUAGE.md) is the full specification, with the grammar.

## Command line

```
Usage: brewscript [FILE]

  -h, --help     Show the help
  -V, --version  Show the version
```

| Exit code | Meaning |
|---|---|
| 0 | the program ran to the end |
| 1 | the program has an error, or the file cannot be read |
| 2 | the command was called in the wrong way |

Programs print on standard output, and errors go to standard error.

## How it works

Brew Script reads the text of a program and runs it directly, without compiling it.

| Stage | File | Job |
|---|---|---|
| Lexer | `src/lexer.rs` | splits the text into words and symbols, the tokens |
| Parser | `src/parser.rs` | arranges the tokens in a tree |
| Resolver | `src/resolver.rs` | replaces each name with a numbered place, once |
| Interpreter | `src/interpreter.rs` | walks the tree and runs it |

To follow one line through the stages, clone the repository and run:

```sh
cargo run --example anatomy
```

## Speed

Compared with Python on the six small programs in [benchmarks/](benchmarks/):

| Computer | Python | Brew Script is |
|---|---|---|
| Apple silicon Mac | 3.14 | from 1.3 times faster to 2.1 times slower |
| Intel/AMD Linux, on GitHub Actions | 3.12 | from 1.8 to 3.3 times slower |

The programs are made for this comparison and say nothing about Python's libraries. To
measure it on your machine:

```sh
cargo build --release && python3 benchmarks/compare.py
```

## Limits

Programs cannot read files, use the network or ask the user for input. There are no maps,
classes, modules, `for`, `break` or `continue`. Some are left out on purpose, to keep the
language small.

Nesting, recursion and the size of each value have a maximum, and going over it gives a
readable error instead of a crash. The numbers, and the known weaknesses, are in
[docs/LANGUAGE.md](docs/LANGUAGE.md#limits).

## Development

```sh
git clone https://github.com/gfoiani/brewscript
cd brewscript
cargo run --release -- examples/ibu.brew
```

Before sending a change, run what CI runs:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

CI tests on Linux, macOS and Windows.

To publish a version, change `version` in `Cargo.toml`, run `cargo build` to update
`Cargo.lock`, commit, and push a tag such as `v0.2.0`. GitHub Actions builds every platform
and creates the release. Then update the formula in
[homebrew-brewscript](https://github.com/gfoiani/homebrew-brewscript), as its README explains.

## License

[MIT](LICENSE)
