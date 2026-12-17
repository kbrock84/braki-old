# braki

Diagrams from brackets. Easy to read, easy to write, and easy for an LLM to get right.

```braki
diagram[Checkout]

web    = [Web app]
valid  = if[cart valid?]
orders = db[Orders]

user[Shopper] -clicks buy> {web} > {valid}
{valid:yes} -save> {orders}
{valid:no} > err[Show what's wrong]
```

`[ ]` is what it says, `{ }` is which one, `( )` is how it looks. That's most of the language; [the guide](docs/guide.md) is the rest.

<img src="examples/checkout.svg" alt="A checkout flowchart" height="520"> <img src="examples/login.svg" alt="A login sequence" height="520">

Those two are [checkout.braki](examples/checkout.braki) and [login.braki](examples/login.braki).

## Put things where you want them

Nodes line up by themselves. When you want a say, list them in a `row`, `column` or `grid`, and they go exactly there:

```braki
shop = user[Shopper]
web  = [Web app]
api  = api[API]
data = db[Data]

grid {
  {shop}, {web}
  .,      {api}, {data}
}

{shop} > {web} > {api} > {data}
```

<img src="examples/services.svg" alt="An order platform, with services in a grid" width="720">

[services.braki](examples/services.braki) uses a column, a grid of equal sizes, and a group that is a column. [The guide](docs/guide.md#position) covers alignment, gaps and nesting.

## Use it

Braki is one small program with nothing else to install. It isn't on npm or crates.io yet, so for now build it with [Rust](https://rustup.rs) 1.88 or newer:

```sh
cargo install --git https://github.com/kbrock84/braki
```

The examples below are in [this repository](examples), so clone it to follow along.

```sh
braki examples/checkout.braki              # writes examples/checkout.svg
braki examples/checkout.braki -o out.html
braki check examples/checkout.braki        # only report mistakes
braki guide                                # print the guide, e.g. for a prompt
```

Once it's on npm, `npm install braki` will fetch the same program, ready built.

It's a Rust library too:

```rust
let result = braki::render("[a] -hello> [b]", &braki::Options::default());
println!("{}", result.output.unwrap());
```

## What's in the box

Over 90 ready-made elements for engineering diagrams and user flows: queues, events, servers, documents, devices, screens, payments and more. Each name is a type, as in `server[Orders]`, and also a look, as in `db[Passwords](lock)`.

<img src="examples/elements.svg" alt="Every built-in element, by kind" width="820">

[orders.braki](examples/orders.braki) is an event-driven backend and [signup.braki](examples/signup.braki) is a user flow.

<img src="examples/orders.svg" alt="An event-driven backend" width="720">

## Run it

A diagram can also do what it shows. Steps in `("...")` call agents, run scripts or ask you, and arrows decide what comes next:

```braki
ticket      = input("Which ticket?")
investigate = claude("Investigate", "Investigate ticket ${ticket} and summarise the cause")
fix         = gpt("Fix it", "Fix only this: ${investigate}")(can edit)
tests       = run("Run the tests", "cargo test")

{investigate} > {fix} > {tests}
{tests:ok} > ask("Ship it?")
{tests:failed} > {fix}
```

```sh
braki run examples/first-run.braki --live    # a small one to try first, on a page in your browser
braki run examples/ticket.braki --plan       # only show what it would do
braki run examples/ticket.braki              # ask and answer in the terminal
```

The first only needs one of the agents. The ticket example needs all three, and a git repository, because one of its steps changes files. Braki checks that before it starts, and lists what's missing.

<img src="examples/ticket.svg" alt="An agent workflow that investigates, fixes, tests and reviews" height="620">

It uses the command lines you already have and are signed in to: `claude`, `codex` and `grok`. [The guide](docs/guide.md#steps-that-run) covers the steps, and what a script can return.

### Watch it live

With `--live`, the diagram opens in your browser and lights up as the run moves through it. You see what each agent and script is doing while it works, and you answer questions, allow scripts or stop the run with a click. Reloading the page is fine: the run carries on, and the page catches up. `--no-open` only prints the address, for another browser.

The page is for you alone. It's served on this computer only, on a new port with a new key for each run, and both are gone once the run ends. Scripts in a diagram's HTML templates don't run there, so they can't press the buttons.

### What keeps it safe

- **Drawing never runs anything.** Only `braki run` does, and it first shows every prompt, command and permission in full.
- **You're asked about each script**, with its arguments filled in: yes, no or always. Always covers that command in that folder, as long as the script files it names stay the same. Delete `~/.braki/approved` to forget them all.
- **Agents can only read**, unless a step says `can edit`. Those work in a separate copy of your repository, on a branch of its own, so your files stay as they are. Each agent's own limits keep it in there, though some can still write to your temp folder. `--here` edits your files directly instead.
- **What a step returns is only ever data.** It's one argument or part of a prompt, never a command, and can't turn into an option.
- **Everything has a limit**: 3 rounds for a loop, 30 minutes for a step, and 5 million tokens, after which no new agent starts. Ctrl+C ends everything that's running.

Know what it doesn't do:

- A script you allow can do anything you can. Braki asks; it doesn't sandbox. "Always" also doesn't notice changes in files that a script loads by itself, so `npm test` may run something new tomorrow.
- Agents can read files outside the folder, and send what they read to their provider.
- An agent can be talked into things by what it reads. Keep an `ask` in front of anything you can't undo.
- Codex is held to its permissions by the operating system. Claude, and Grok on Windows, are held to them only by the tools they're given.

Without anyone there to answer, such as in CI, pass `--yes` for the plan and `--allow "cargo test"` for each script. `--json` prints what happens as JSON lines. Everything the steps said is kept in `~/.braki/runs`.

## With an LLM

Put `braki guide` in the prompt, run `braki check` on what comes back, and return any complaints. Messages point at the spot and say what to write instead:

```
flow.braki:4:13 error: there is no node called 'ordrs'
  4 | {valid:yes}>{ordrs}
                  ^^^^^^^
  hint: did you mean {orders}?
```

Likely slips that still draw, such as a node that nothing connects to, are warnings.

## Extend it

**In braki.** A type is just a name for some looks, and the built-in types are written the same way. Put shared ones in a file and load it with `use("./kit.braki")`.

```braki
service = (hexagon purple)
if(triangle)
service[Orders] > if[paid?]
```

**With a template.** `name = open("./file")` turns a file into a type:

| File            | What it gets                                                                                   |
| --------------- | ---------------------------------------------------------------------------------------------- |
| `.html`, `.svg` | `${label}` `${details}` `${name}` `${type}` and the colours `${fill}` `${stroke}` `${text}`     |
| `.tsx`, `.jsx`  | the same as props, with `details` as an array; the default export is drawn once, as static HTML |
| `.braki`        | `${label}` and `${details}`; the whole diagram is drawn inside the node                         |
| images          | nothing; the label goes underneath                                                             |

Set the size with `data-size="200x64"` in HTML, `export const size = [200, 64]` in TSX, or a look such as `(200x64)`. HTML that ends up in an `.svg` file has to be well-formed XML.

TSX runs in your own Node.js, with the `react`, `react-dom` and `esbuild` installed next to your diagrams; [examples/package.json](examples/package.json) has all three. Nothing else needs Node.

**In Rust.** New shapes, icons, layouts and colour words go in a `Plugin`, passed in `Options`:

```rust
use braki::{Color, Plugin, Shape, point};

let wedge = Shape {
    size: |w, h| (w + 60.0, h + 24.0),
    outline: |w, h| vec![point(0.0, 0.0), point(w, h / 2.0), point(0.0, h)],
    ..Shape::default()
};
let plugin = Plugin {
    shapes: vec![("wedge".to_string(), wedge)],
    colors: vec![("brand".to_string(), Color([0x5b, 0x21, 0xb6]))],
    types: "lambda = (wedge brand)".to_string(),
    ..Plugin::default()
};
```

A layout is a function from sizes to positions, chosen with `diagram(name)`; see `Layout` in [layout.rs](src/layout.rs).

## Opening files safely

A diagram can only open files inside its own folder, or inside `--root`. `.tsx` and `.jsx` templates are programs, so they run only with `--allow-code`. HTML and SVG templates are copied into the output as they are, scripts included, so treat them like any other code you publish. Labels are always escaped.

## Speed

The checkout example takes under a millisecond, and 1,000 connected steps about a tenth of a second. Arrows in very crowded diagrams get a good route instead of the very best one, so that time stays in proportion.

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) covers how the code is laid out, how to test it, and how releases work.

## License

[Apache 2.0](LICENSE). Everything braki is built from has a permissive licence too.
