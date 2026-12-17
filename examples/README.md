# Examples

Draw any of these with `braki <file>`, which writes an `.svg` next to it.

| File                                 | What it shows                                                               |
| ------------------------------------ | --------------------------------------------------------------------------- |
| [checkout.braki](checkout.braki)     | a flowchart with a decision; a good one to start with                       |
| [login.braki](login.braki)           | a sequence diagram                                                          |
| [signup.braki](signup.braki)         | a user flow: what someone sees, does and decides                            |
| [orders.braki](orders.braki)         | an event-driven backend                                                     |
| [platform.braki](platform.braki)     | groups, shared looks and nodes from templates; needs `--allow-code`          |
| [services.braki](services.braki)     | placing things yourself, with a column and a grid                           |
| [shop-tables.braki](shop-tables.braki) | database tables and how they relate                                      |
| [elements.braki](elements.braki)     | every built-in element                                                      |
| [kit.braki](kit.braki)               | types and looks for other diagrams to share, with `use("./kit.braki")`      |
| [sketch.braki](sketch.braki)         | the sketch that braki grew from; its templates need `--allow-code`          |

## Ones that run

These also do what they show. Both ask before they start anything.

| File                               | What it does                                                             | What it needs                                                                   |
| ---------------------------------- | ------------------------------------------------------------------------ | ------------------------------------------------------------------------------- |
| [first-run.braki](first-run.braki) | an agent describes the folder you're in, and you say if that's right      | `claude`, `codex` or `grok`                                                     |
| [ticket.braki](ticket.braki)       | investigates a ticket, fixes it, tests it, reviews it, and asks you      | all three, and a git repository with Rust code; change `cargo test` for others  |

```sh
braki run first-run.braki --live
```

`--live` shows it on a page in your browser. Agents use your own accounts, so a run counts towards your usage.

## Templates

[custom-nodes](custom-nodes) has nodes made from HTML, TSX and another diagram. Only the TSX one needs anything installed: run `npm ci` in this folder, then draw with `--allow-code`.
