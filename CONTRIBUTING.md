# Contributing to braki

Bug reports, ideas and pull requests are welcome. For a bug, the smallest `.braki` file that shows it helps most. For a bigger change, open an issue first, so that we can agree on it before you put the work in.

If you find a way around one of the [safety rules](README.md#what-keeps-it-safe), such as a script that runs without being allowed, please report it privately under **Security** on GitHub instead of in an issue.

## Set up

You need [Rust](https://rustup.rs) 1.88 or newer. Some tests also need [Node.js](https://nodejs.org) 22 and git.

```sh
git clone https://github.com/kbrock84/braki
cd braki
cargo run -- examples/checkout.braki
```

## Test

```sh
cargo test                           # the quick ones; also draws every example, and every one in the docs
cargo fmt --check
cargo clippy --all-targets
```

The rest covers TSX templates and `braki run`. It uses pretend agents, so it needs no accounts and costs nothing:

```sh
npm ci --prefix examples
cargo test -- --include-ignored
cargo bench                          # fails if anything gets much slower
```

Pull requests run all of these on Windows, macOS and Linux, except for `fmt` and `clippy`.

If you change how a real agent is started, also try it with that agent, on a cheap model and in a scratch folder. Check that it can read, that it can't write without `can edit`, and that with `can edit` it can't write outside its folder. Pretend agents can't show that.

## How it fits together

Drawing goes through these, in order:

| File                                                      | What it does                                             |
| --------------------------------------------------------- | -------------------------------------------------------- |
| [parse.rs](src/parse.rs)                                  | turns text into brackets and arrows                      |
| [resolve.rs](src/resolve.rs)                              | works out names, types and looks                         |
| [arrange.rs](src/arrange.rs), [layout.rs](src/layout.rs)  | places the boxes, from the inside out                    |
| [route.rs](src/route.rs)                                  | finds a way for the arrows and their labels              |
| [render.rs](src/render.rs)                                | writes SVG or HTML                                       |

Running a diagram is separate, and drawing never goes there:

| File                                                                                | What it does                                  |
| ----------------------------------------------------------------------------------- | --------------------------------------------- |
| [workflow/plan.rs](src/workflow/plan.rs)                                            | turns the diagram into steps                  |
| [workflow/runner.rs](src/workflow/runner.rs)                                        | decides what goes next                        |
| [workflow/agents.rs](src/workflow/agents.rs)                                        | starts agents and scripts                     |
| [running/approvals.rs](src/running/approvals.rs)                                    | remembers what was allowed                    |
| [running/terminal.rs](src/running/terminal.rs), [running/live.rs](src/running/live.rs) | ask and show, in the terminal or on the page |
| [running/server.rs](src/running/server.rs)                                          | serves that page                              |

The built-in types are written in braki, in [types.braki](src/types.braki), and most new ones only need a line there. Their icons are in [icons.rs](src/icons.rs). Text is measured by estimate, so no browser is involved.

## What to aim for

- **Easy to read first.** New syntax has to make sense to someone who has never seen braki. If a feature can be a word in `( )`, it doesn't need new punctuation.
- **Helpful mistakes.** An error points at the spot and says what to write instead.
- **Safe by default.** Drawing never runs anything. Results are data, and never become commands.
- **Update the docs with the code.** [The guide](docs/guide.md) is also what `braki guide` prints for LLMs, so keep it short.

## Dependencies

Braki has few, and each should earn its place. Their licences must be permissive, such as MIT, Apache 2.0, BSD or Zlib. Nothing under the GPL, AGPL, LGPL or another copyleft licence can go in, unless it also offers a permissive one. This lists them all:

```sh
cargo tree --target all --prefix none -f "{p}: {l}"
```

The tests on GitHub fail if a licence isn't one of those. Icons and other art have to be your own work, or come with a licence that permissive too.

## Release

Set the version in `Cargo.toml` and push a matching tag, such as `v0.1.0`. [The workflow](.github/workflows/release.yml) builds Windows, macOS and Linux, for x64 and ARM, and publishes to npm with the `NPM_TOKEN` secret. Each platform is its own small package, with the licences of everything built into it, and `braki` pulls in the one that fits.

To try the packages locally, run `cargo build --release`, then `node npm/build.mjs`.

## License

Braki is under [Apache 2.0](LICENSE), and so is anything you contribute to it.
