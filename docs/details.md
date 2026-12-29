# loc details

Reference material for `loc`: building from a clone, library usage, flags, frontends, counting rules, languages, known limitations, cognitive-load scoring, and JSON integration.

For a short install and usage guide, see the [README](../README.md).

Fast, `.gitignore`-aware lines-of-code counter with pluggable frontends and relative cognitive-load scoring.

`loc` walks a tree in parallel (ripgrep's `ignore` crate), classifies each line as **code**, **comment**, or **blank** with a language-aware state machine, and scores every file's cognitive load relative to the rest of the repository. The same engine is available as a library (`loc`) and as the `loc` CLI.

## Build from a clone

Requires Rust **1.88** or newer.

```bash
git clone https://github.com/notTGY/loc.git
cd loc
cargo build --release
# binary: target/release/loc
```

Install onto your `PATH`:

```bash
cargo install --path .
```

To install from GitHub without cloning first:

```bash
cargo install --locked --git https://github.com/notTGY/loc
```

## Library usage

Library consumers can depend on the crate and call `loc::scan` directly. The library is the core engine. The `loc` binary is a thin CLI over the same `scan` entry point and frontend implementations. External tools can embed this crate directly or consume `--frontend json`.

## Usage

```text
loc [PATH] [OPTIONS]

Arguments:
  [PATH]  Directory or file to scan (default: .)

Options:
  -f, --frontend <cloc|tree|json>  Output frontend (default: cloc)
      --include-lockfiles          Count lockfiles that are skipped by default
      --no-color                   Disable ANSI colors
      --sort <code|files|name>     Sort key for the cloc table (default: code)
      --strict                     Exit non-zero if any walk/read warning occurred
  -h, --help                       Print help
  -V, --version                    Print version
```

Walk and read problems (permission denied, I/O errors) are printed to stderr as `loc: warning: <path>: <reason>`. Scanning continues for the rest of the tree. If the path you pass on the command line is itself unreadable, `loc` exits non-zero. `--strict` also exits non-zero when any warning was emitted.

### Frontends

**`cloc`** (default) prints an aligned summary table sorted by code lines:

```bash
loc
loc -f cloc --sort name
loc src --sort files
```

**`tree`** prints a box-drawing file tree with per-file code LOC, directory rollups, and color-coded cognitive-load badges (`[1]` / `[2]` / `[3]`). Color is suppressed by `--no-color`, a non-empty `NO_COLOR` environment variable, or non-TTY stdout.

```bash
loc -f tree
loc -f tree --no-color
loc src/main.rs -f tree
```

**`json`** emits stable, versioned JSON (`"schema_version": 1`) with repo stats, the code-line distribution, per-language totals, and the full annotated file tree (`code`, `comment`, `blank`, `language`, `cognitive_load` per file):

```bash
loc -f json
loc -f json --include-lockfiles > loc.json
```

## What gets counted

The walker respects `.gitignore`, nested `.gitignore` files, `.ignore` files, `.git/info/exclude`, and global gitignore rules, and always skips `.git/`. Symbolic links are not followed (`follow_links(false)`).

Additional skip rules:

- **Binary files**: a NUL byte in the first 8 KiB.
- **Lockfiles** (unless `--include-lockfiles`): `Cargo.lock`, `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lock`, `bun.lockb`, `uv.lock`, `poetry.lock`, `go.sum`, `Gemfile.lock`, `composer.lock`, `Podfile.lock`, `flake.lock`. When included, `go.sum`, `yarn.lock`, and `Gemfile.lock` are labeled `Lockfile`; other lockfiles keep the language of their actual format (TOML, JSON, or YAML).
- **Unrecognized extensions**: like `cloc` / `tokei`, files whose extension or special filename is not in the built-in language table are skipped so generated noise, assets, and unknown formats do not pollute counts. There is no "Unknown" bucket.

Non-binary files that are not valid UTF-8 (for example Latin-1 source without NUL bytes) are counted after a lossy UTF-8 conversion (`String::from_utf8_lossy`). Replacement characters may appear in the scanned text, but line classification still runs.

Languages recognized out of the box: Rust, Go, C, C++, C/C++ headers, Python, JavaScript, TypeScript, JSX, TSX, Zig, Java, Kotlin, Swift, Ruby, PHP, Shell, SQL, HTML, CSS, SCSS, JSON, YAML, TOML, Markdown, Dockerfile, Makefile, CMake, Lua, Nix, Protobuf, Lockfile. Special filenames such as `Dockerfile`, `Makefile`, and `CMakeLists.txt` are detected without an extension.

The line counter handles blank lines, single-line comments, block comments (including nested `/* ... */` in Rust, Kotlin, and Swift), string literals with escapes, backslash-continued strings, a leading UTF-8 BOM, TOML `"""` / `'''` strings, multi-line quoted strings in Shell/YAML/TOML, Lua `[[ ]]` / `[=[ ]=]` long strings and leveled comments, and mixed code+comment lines (counted as **code**, matching `cloc` / `tokei`).

### v0.1 counter limitations

The parser is a practical state machine, not a full language grammar. Known gaps:

- JavaScript / TypeScript regular-expression literals such as `/[/*]/;` can be mistaken for comments or division.
- Python docstrings (`"""..."""` / `'''...'''`) are counted as **code**, because they are string literals.
- JSX/TSX embedded markup is counted with JavaScript/TypeScript comment rules.
- C++ raw-string delimiters that span unusual character sets are handled for the common `R"delim(...)delim"` form.

## Cognitive load (1–3)

Each file receives a score in `{1, 2, 3}` relative to **this repository's** `code`-line distribution:

| Score | Meaning |
| ----- | ------- |
| `1` | At or below the 60th percentile (bottom 60%) |
| `2` | Above p60 and at or below the 85th percentile |
| `3` | Above the 85th percentile (largest / highest-bloat hotspots) |

Percentiles use linear interpolation on the sorted per-file `code` counts. The report stores `min`, `median`, `p60`, `p85`, `max`, and `mean` so frontends can display the distribution.

Small-file floors keep tiny repositories honest:

- fewer than **30** code lines → always `1`
- fewer than **80** code lines → at most `2`

A 15-line file is never flagged as load `3`.

## External frontends

`--frontend json` is the integration surface for tools that should not reimplement walking or counting. A 3D interactive bloat visualizer, editor plugin, or CI annotator can:

1. Run `loc -f json [PATH]`
2. Parse `schema_version` (currently `1`)
3. Walk `tree` for hierarchy and directory `code` rollups
4. Color or size nodes by `cognitive_load` and `code`

The JSON document is self-contained: `stats`, `distribution`, `languages`, `files`, and `tree`. Rust tools can skip the CLI and depend on the `loc` library crate instead.

## License

MIT. See [LICENSE](../LICENSE). Copyright (c) 2026 notTGY.
