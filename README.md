# loc

Counts lines of code in a project and shows which files are the heaviest.

## Install

**Step 0:** Install Rust (1.88 or newer) from https://rustup.rs

**Step 1:** Install loc:

```sh
cargo install --locked --git https://github.com/notTGY/loc
```

## Use

```sh
loc           # totals per language
loc -f tree   # file tree with line counts and a 1–3 load score
loc -f json   # everything as JSON, for building your own frontend
```

`loc` respects `.gitignore` and skips binaries and lockfiles.
Load is relative to the project: 1 is light, 3 is among its biggest files.

Run `loc --help` for all options, or read [the details](docs/details.md).

MIT licensed.
