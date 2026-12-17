# Writing braki

Braki describes diagrams with brackets. Each bracket has one job:

| Write   | It means             | Example            |
| ------- | -------------------- | ------------------ |
| `[ ]`   | what it says         | `[Web app]`        |
| `{ }`   | which one            | `{web}`            |
| `( )`   | how it looks         | `(blue dashed)`    |
| `" "`   | text, word for word  | `"a [b] > c"`      |
| `-  >`  | an arrow             | `{a} -saves> {b}`  |

```braki
diagram[Checkout](down)

web    = [Web app | Next.js]
valid  = if[cart valid?]
orders = db[Orders]

user[Shopper] -clicks buy> {web} > {valid}
{valid:yes} -save> {orders}
{valid:no} > err[Show what's wrong]
```

One statement per line. Order doesn't matter: a node can be used above the line that defines it.

## Nodes

- `[label]` is a plain node. `type[label]` is a typed one.
- `name = type[label]` names it, and `{name}` refers to it afterwards.
- **Every `type[label]` makes a new node.** To connect one node twice, name it.
- `[label | detail | detail]` adds small text under the label, or rows in a `table`.

Names use letters, digits and `_`. Labels are free text; quote one that contains an unmatched bracket or a `|`.

## Types

| For                       | Types |
| ------------------------- | ----- |
| Steps                     | `start` `end` `if` `ok` `err` `io` `process` `approve` `wait` `timer` `goal` |
| Steps that can run        | `input` `prompt` `claude` `gpt` `grok` `run` `ask` |
| Writing                   | `note` `text` `table` |
| People and places         | `user` `team` `bot` `store` `office` `home` `place` `truck` |
| Devices                   | `phone` `tablet` `laptop` `desktop` `watch` `tv` `printer` `camera` `sensor` `device` |
| What people see and do    | `screen` `browser` `app` `web` `form` `click` `login` `search` `cart` `payment` `edit` `upload` `download` `settings` `review` `calendar` `help` `image` `video` |
| Reaching people           | `email` `chat` `call` `alert` |
| What runs                 | `api` `server` `service` `container` `cluster` `function` `worker` `gateway` `balancer` `network` `ai` `cloud` |
| Messages between programs | `queue` `event` `topic` `stream` `webhook` |
| Data                      | `db` `cache` `bucket` `warehouse` `doc` `docs` `file` `folder` `log` `chart` |
| Keeping things safe       | `lock` `key` `shield` `firewall` |
| Building software         | `code` `terminal` `repo` `pipeline` `package` `deploy` `test` `bug` `monitor` |

```braki
phone  = phone[Mobile app]
orders = service[Orders]
{phone} > {orders} ~order placed~> queue[Jobs] > worker[Mailer]
```

A type's name is also a look, so anything can have its icon and colour: `db[Passwords](lock)`, `if[too late?](timer yellow)`, `group[Our network](network blue)`.

## Arrows

| Write                 | It draws                        |
| --------------------- | ------------------------------- |
| `{a} > {b}`           | an arrow                        |
| `{a} -label> {b}`     | a labelled arrow                |
| `{a} <label- {b}`     | a labelled arrow from b to a    |
| `{a} <label> {b}`     | an arrow both ways              |
| `{a} -label- {b}`     | a line without arrowheads       |
| `{a} ~label~> {b}`    | dashed: use `~` instead of `-`  |
| `{a} >(red) {b}`      | an arrow with a look            |
| `{a}, {b} > {c}, {d}` | every combination               |

The label goes **before** the arrowhead. Arrows chain: `{a} > {b} > {c}`. A line that starts with an arrow continues the one above.

`{decision:outcome}` labels the arrow that leaves a decision:

```braki
ok = if[in stock?]
{ok:yes} > [ship it]
{ok:no} -notify> [buyer]
```

## Looks

Looks are plain words, in any order. Later words win. There are no `property: value` pairs.

- Colours: `gray` `red` `orange` `yellow` `green` `teal` `blue` `purple` `pink`, or `#5b21b6`
- Shapes: `box` `round` `pill` `circle` `diamond` `triangle` `hexagon` `octagon` `slant` `cylinder` `tube` `page` `pages` `window` `bubble` `frame` `cloud` `person` `badge` `table` `plain`
- Style: `solid` `outline` `soft` `dashed` `thick` `faded`
- Icons: the name of any type that has one, such as `server` or `lock`
- Minimum size: `220x90`
- Link: `https://example.com`

```braki
service = (hexagon purple)      // a new type
db(green)                       // change a type everywhere
urgent = (red thick)            // types work as words too

api = service[Orders](urgent)   // change one node
{api} >(urgent) db[Orders]
```

## Groups

A group holds the nodes created inside it, and any listed on a line of their own. Arrows can point at a group.

```braki
web = [Web]
backend = group[Backend](blue) {
  api = api[API]
  {api} > db[Data]
}
{web} > {backend}
```

## Position

Left alone, nodes follow the arrows and line up with what they connect to. A `note` goes beside the one thing it is about. To decide yourself, list nodes inside a `row`, `column` or `grid`:

```braki
shop  = user[Shopper]
web   = [Web app]
api   = api[API]
queue = queue[Jobs]
data  = db[Data]

grid {
  {shop}, {web},   .
  .,      {api},   {data}
  .,      {queue}, .
}

{shop} > {web} > {api} > {data}
{api} ~later~> {queue}
```

- `row { {a}, {b} }` puts things side by side, with their middles in line.
- `column { {a}, {b} }` stacks them, with their centres in line.
- `grid { ... }` makes each line a row, and lines up the columns too. `.` is an empty cell.

These positions are exact: arrows go around them, and never move them. Rows, columns and grids aren't drawn. They nest, and can hold groups. A name works too, and an arrow to a row goes to everything in it: `top = row { {a}, {b} }`.

Words in parentheses adjust them:

| Word                     | It means                                        | Works in        |
| ------------------------ | ----------------------------------------------- | --------------- |
| `top` `middle` `bottom`  | which edges line up                             | `row` `grid`    |
| `left` `center` `right`  | which edges line up                             | `column` `grid` |
| `gap 40` `gap 40x20`     | least space between things, or across and down  | all             |
| `compact` `roomy`        | less or more space                              | all             |
| `equal`                  | everything directly inside gets the same size   | all             |

A group takes the same words, and so does `diagram`. A group can also have its own direction for arrows to follow:

```braki
group[Services](blue row equal gap 30) { [Orders], [Payments], [Mail] }
group[Steps](right) { [Read] > [Check] > [Write] }
```

A node has one place, so put a row inside the group that holds its nodes. To line things up both ways, use a grid.

## The whole diagram

`diagram[Title](words)`, with any of:

- direction: `down` (default) `right` `left` `up`, or `row` `column` `grid`
- theme: `light` `dark`
- spacing: `compact` `roomy` `gap 40`
- layout: `flow` (default) or `sequence`

In a `sequence`, nodes stand across the top and arrows happen in the order written. Groups frame a stretch of the conversation. A `row` sets the order of the nodes.

```braki
diagram[Log in](sequence)
user = user[User]
app  = [App]

{user} -password> {app}
{app} -check> {app}
group[it matches](green) {
  {app} ~welcome~> {user}
}
```

## Steps that run

With `" "` in parentheses instead of `[ ]`, a step does something. `braki flow.braki` still only draws it; `braki run flow.braki` runs it, after showing what it does, and `braki run flow.braki --live` does that on a page where the diagram lights up as it goes.

```braki
ticket = input("Which ticket?")
find   = claude("Investigate", "Investigate ticket ${ticket} and summarise the cause")
fix    = gpt("Fix it", "Fix only this: ${find}")(can edit)
tests  = run("Run the tests", "cargo test")

{find} > {fix} > {tests}
{tests:ok} > ask("Ship it?")
{tests:failed} > {fix}
```

| Step                             | What it does                                                         |
| -------------------------------- | -------------------------------------------------------------------- |
| `input("Question?", "default")`  | asks for a value before anything runs; the default is optional       |
| `claude("Label", "what to do")`  | asks Claude; `gpt` and `grok` ask those, and `prompt` the usual one  |
| `run("Label", "command")`        | runs a program, after asking                                         |
| `ask("Question?", "details")`    | lets a person choose; `yes` or `no` unless the arrows say otherwise  |

- The first text is the label and the second is the work. One text is both.
- `{find}` is the step and `${find}` is what it returned, which is empty until it has run. `[find]` is only a box.
- **Arrows set the order.** Two arrows out of a step start both at once, and a step waits for everything on its way to it.
- **Outcomes decide.** `{tests:ok}` is followed only if that was the answer, and a plain `{tests} >` means otherwise. An agent or a person has to pick one of the outcomes you wrote. Labels on arrows decide nothing.
- Words after a step: `can edit` lets an agent change files, `model gpt-6-luna` picks a model, and `up to 5` allows that many rounds of a loop instead of 3. Looks work too: `(can edit, red)`.

### Scripts

A `run` step starts one program with its arguments, and never goes through a shell. So `|`, `&&` and `>` don't work, and neither do commands that only exist inside a shell. Anything longer goes in a script file, in any language:

```braki
look  = run("Look it up", "node lookup.js")
check = run("Check", "python check.py ${look.owner.name}")

{look} > {check}
{check:ok} > [Carry on]
{check:failed} > claude("Explain", "It ended with ${check.code}: ${check.err}")
```

| Write                 | It means                                                               |
| --------------------- | ---------------------------------------------------------------------- |
| `${check}`            | what it printed, also as `${check.out}`                                |
| `${check.err}`        | what it printed as errors                                              |
| `${check.code}`       | the number it ended with; 0 means it worked                            |
| `${look.owner.name}`  | a field, if it printed JSON; `${look.tags.0}` is the first in a list   |
| `{check:ok}`          | it worked                                                              |
| `{check:failed}`      | it didn't; without this arrow, the whole run stops                     |
| `{check:anything}`    | it worked, and `anything` was the last line it printed                 |

A script also gets every result so far as JSON on stdin, such as `{"ticket": "T-1", "look": {"owner": {"name": "Ana"}}}`. What a step returned is always handed over as one argument, and never becomes part of a command.

## Text and files

```braki
env = "production"
[Running in ${env}]
card = open("./custom-nodes/anotherNode.html")
card[Invoices | 30 days]
```

- `name = open("./file")` makes a type from an `.html`, `.svg`, `.tsx`, image or other `.braki` file.
- `use("./kit.braki")` brings in another file's types, text and looks.
- `//` starts a comment. `\` escapes a character, and `\n` breaks a line.
