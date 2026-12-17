'use strict';

const find = id => document.getElementById(id);

// Text goes in as text, never as HTML: most of it comes from agents and scripts.
function make(tag, words = '', text = '', ...children) {
  const element = document.createElement(tag);
  if (words) element.className = words;
  if (text) element.textContent = text;
  element.append(...children);
  return element;
}

const marks = { idle: '○', running: '●', asking: '?', done: '✓', failed: '✕', stopped: '–' };
const said = { idle: '', running: 'Running', asking: 'Waiting for you', done: 'Done', failed: "Didn't work", stopped: 'Stopped' };

// The key is after the # in the address, so it was never sent anywhere. Reloading the page finds it again.
let key = location.hash.slice(1);
if (key) {
  sessionStorage.setItem('key', key);
  history.replaceState(null, '', location.pathname);
} else {
  key = sessionStorage.getItem('key') ?? '';
}

const steps = new Map();
let started = null;
let ended = false;
let tokens = 0;
let going = false;
let pictures = null;

const call = (path, body) =>
  fetch(path, { method: 'POST', headers: { 'X-Braki-Key': key }, body: JSON.stringify(body ?? {}) });

// --- The diagram ---

const DRAWN = `
  body { margin: 0; min-height: 100vh; display: grid; place-items: center; }
  body > svg { display: block; max-width: 100%; height: auto; }
  [data-step] { transition: opacity .25s; }
  [data-step].known { cursor: pointer; }
  .going [data-step][data-state=idle], .going [data-edge]:not(.on) { opacity: .45; }
  .ring { fill: none; stroke-width: 3; opacity: 0; }
  [data-state=running] > .ring { stroke: #2f7bf0; opacity: 1; animation: breathe 1.6s ease-in-out infinite; }
  [data-state=asking] > .ring { stroke: #e09a13; opacity: 1; }
  [data-state=failed] > .ring { stroke: #d64545; opacity: 1; }
  .badge { opacity: 0; }
  .badge text { fill: #fff; font: 700 11px system-ui, sans-serif; text-anchor: middle; }
  [data-state=running].again > .badge, [data-state=asking] > .badge,
  [data-state=done] > .badge, [data-state=failed] > .badge { opacity: 1; }
  [data-state=running] > .badge circle { fill: #2f7bf0; }
  [data-state=asking] > .badge circle { fill: #b87400; }
  [data-state=done] > .badge circle { fill: #1f8a4c; }
  [data-state=failed] > .badge circle { fill: #c93a3a; }
  [data-edge].on path[fill=none] { stroke: #2f7bf0; stroke-width: 2.5; }
  [data-edge].on path:not([fill=none]) { fill: #2f7bf0; }
  @keyframes breathe { 50% { opacity: .35; } }
  @media (prefers-reduced-motion: reduce) { .ring { animation: none !important; } }
`;
const dark = matchMedia('(prefers-color-scheme: dark)');
const frame = find('diagram');
const followed = new Set();
const drawn = () => frame.contentDocument;

function draw() {
  const picture = dark.matches ? pictures.dark : pictures.light;
  frame.srcdoc = `<!doctype html><meta charset="utf-8"><style>${DRAWN}</style>${picture}`;
}

frame.addEventListener('load', () => {
  const page = drawn();
  const svg = page?.querySelector('svg');
  if (!svg) return;
  page.body.style.background = svg.querySelector('rect')?.getAttribute('fill') ?? '';
  const shape = (name, attributes, parent) => {
    const element = page.createElementNS('http://www.w3.org/2000/svg', name);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
    return parent.appendChild(element);
  };
  for (const box of svg.querySelectorAll('[data-step]')) {
    const { x, y, width, height } = box.getBBox();
    shape('rect', { class: 'ring', x: x - 5, y: y - 5, width: width + 10, height: height + 10, rx: 13 }, box);
    const badge = shape('g', { class: 'badge', transform: `translate(${x + width} ${y})` }, box);
    shape('circle', { r: 9 }, badge);
    shape('text', { y: 4 }, badge);
    const number = +box.dataset.step;
    // Boxes that do nothing aren't in the list, but the run passes them.
    if (!steps.has(number)) steps.set(number, { state: 'idle', time: 0 });
    box.classList.toggle('known', !!steps.get(number).card);
  }
  page.addEventListener('click', event => {
    const link = event.target.closest?.('a');
    if (link) {
      event.preventDefault();
      const address = link.getAttribute('href') ?? '';
      if (/^https?:\/\//i.test(address)) window.open(address, '_blank', 'noopener');
      return;
    }
    const step = steps.get(+event.target.closest?.('[data-step]')?.dataset.step);
    if (step?.card) {
      step.card.open = true;
      step.chosen = true;
      step.card.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    }
  });
  for (const number of steps.keys()) mark(number);
  for (const edge of followed) light(edge);
  page.body.classList.toggle('going', going);
});
dark.addEventListener('change', () => pictures && draw());

function light(edge) {
  followed.add(edge);
  for (const part of drawn()?.querySelectorAll(`[data-edge="${edge}"]`) ?? []) part.classList.add('on');
}

/** Shows how a step is doing, in the diagram and in the list. */
function mark(number) {
  const step = steps.get(number);
  const box = drawn()?.querySelector(`[data-step="${number}"]`);
  if (box) {
    box.dataset.state = step.state;
    box.classList.toggle('again', step.time > 1);
    const text = box.querySelector(':scope > .badge text');
    if (text) text.textContent = step.state === 'running' ? step.time : marks[step.state];
  }
  if (!step.card) return;
  step.card.dataset.state = step.state;
  step.mark.textContent = marks[step.state];
  step.how.textContent = [said[step.state], step.note].filter(Boolean).join(' · ');
}

function set(number, state, note = '') {
  if (!steps.has(number)) steps.set(number, { state: 'idle', time: 0 });
  Object.assign(steps.get(number), { state, note });
  mark(number);
}

function look(number) {
  const box = drawn()?.querySelector(`[data-step="${number}"]`);
  box?.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'smooth' });
}

/** Opens the steps that matter now, and leaves alone what somebody opened. */
function focusOn(number) {
  for (const [other, step] of steps) {
    if (step.card && !step.chosen) step.card.open = other === number || step.state === 'running';
  }
  look(number);
}

// --- The list ---

function addStep({ step: number, label, what, text, edits, next }) {
  const mark = make('span', 'mark', marks.idle);
  const how = make('span', 'how');
  const top = make('summary', '', '', mark, make('span', 'label', label), how, make('span', edits ? 'what edits' : 'what', what));
  const inside = make('div', 'inside');
  if (text) inside.append(make('pre', '', text));
  if (next.length) inside.append(make('p', 'next', 'Then: ' + next.join(', ')));
  const card = make('details', 'step', '', top, inside);
  card.dataset.state = 'idle';
  card.open = true;
  top.addEventListener('click', () => { steps.get(number).chosen = true; });
  steps.set(number, { state: 'idle', time: 0, card, mark, how, inside });
  find('steps').append(card);
}

/** Where one round of a step goes. Earlier rounds are folded away. */
function round(step, time) {
  step.rounds ??= new Map();
  if (!step.rounds.has(time)) {
    for (const earlier of step.rounds.values()) {
      earlier.open = false;
      earlier.firstChild.textContent = earlier.firstChild.textContent.replace('What it did', 'Round 1');
    }
    const part = make('details', 'round', '', make('summary', '', time > 1 ? `Round ${time}` : 'What it did'));
    part.open = true;
    step.rounds.set(time, part);
    step.inside.append(part);
  }
  return step.rounds.get(time);
}

function addLine({ step: number, time, text }) {
  const part = round(steps.get(number), time);
  part.lines ??= part.appendChild(make('pre', 'lines'));
  const atEnd = part.lines.scrollHeight - part.lines.scrollTop - part.lines.clientHeight < 30;
  part.lines.append(text + '\n');
  if (atEnd) part.lines.scrollTop = part.lines.scrollHeight;
}

// --- Questions ---

function ask(question) {
  const card = find('question');
  const heading = make('h2', '', question.question);
  heading.tabIndex = -1;
  const buttons = make('div', 'buttons');
  const answer = async value => {
    for (const button of card.querySelectorAll('button')) button.disabled = true;
    await call('/answer', { id: question.id, answer: value }).catch(() => {});
  };
  const button = (label, value, words = '') => {
    const button = make('button', words, label);
    button.type = 'button';
    button.addEventListener('click', () => answer(value));
    buttons.append(button);
  };
  card.replaceChildren();
  if (question.kind === 'permission') {
    if (question.about) card.append(make('p', 'about', question.about), make('pre', '', question.command));
    else card.append(make('p', 'about', 'Below is everything this would do.'));
    card.append(heading);
    button('Yes, this once', 'yes', 'main');
    button('Always', 'always');
    button('No, stop', 'no');
    card.append(buttons, make('p', 'always', `Always covers ${question.always}`));
  } else if (question.kind === 'choice') {
    card.append(heading);
    if (question.details) card.append(make('pre', '', question.details));
    for (const { label, value } of question.answers) button(label, value);
    card.append(buttons);
  } else {
    heading.id = 'asked';
    const input = make('input');
    input.value = question.default ?? '';
    input.required = question.default === null;
    input.setAttribute('aria-labelledby', 'asked');
    const go = make('button', 'main', 'Continue');
    const form = make('form', '', '', input, make('div', 'buttons', '', go));
    form.addEventListener('submit', event => { event.preventDefault(); answer(input.value); });
    card.append(heading, form);
  }
  card.hidden = false;
  card.dataset.id = question.id;
  // A click that was meant for something else must not answer this.
  const all = [...card.querySelectorAll('button')];
  for (const one of all) one.disabled = true;
  setTimeout(() => { if (card.dataset.id === String(question.id)) for (const one of all) one.disabled = false; }, 500);
  (card.querySelector('input') ?? heading).focus({ preventScroll: true });
  document.querySelector('aside').scrollTo({ top: 0 });
  if (question.step !== null) {
    const { state, note } = steps.get(question.step) ?? {};
    card.before_ = { step: question.step, state, note };
    set(question.step, 'asking');
    focusOn(question.step);
  }
  show('asking', 'Waiting for you');
}

function answered() {
  const card = find('question');
  card.hidden = true;
  if (card.before_) set(card.before_.step, card.before_.state ?? 'idle', card.before_.note);
  card.before_ = null;
  show('running', 'Running');
}

// --- What happens ---

function show(state, text) {
  const status = find('status');
  status.dataset.state = state;
  status.textContent = text;
  document.title = `${state === 'asking' ? '(?) ' : ''}${find('title').textContent} - ${text}`;
}

const pages = {
  plan(message) {
    find('title').textContent = message.title;
    find('folder').textContent = message.folder;
    find('terms').replaceChildren(...message.terms.map(term => make('li', '', term)));
    message.steps.forEach(addStep);
    pictures = message;
    draw();
    show('running', 'Starting');
  },
  running({ at }) {
    going = true;
    started = at;
    find('stop').hidden = false;
    for (const step of steps.values()) if (step.card) step.card.open = false;
    drawn()?.body?.classList.add('going');
    show('running', 'Running');
  },
  input({ step: number, value }) {
    set(number, 'done', value.length > 24 ? '' : value);
    steps.get(number).inside.append(make('h3', '', 'Value'), make('pre', '', value));
  },
  started({ step: number, time }) {
    steps.get(number).time = time;
    set(number, 'running', time > 1 ? `round ${time}` : '');
    focusOn(number);
  },
  line: addLine,
  finished({ step: number, time, seconds, result, errors, code, answer, tokens: used }) {
    const step = steps.get(number);
    const part = round(step, time);
    // A script has already shown what it printed.
    if (result && code === null) part.append(make('h3', '', 'Result'), make('pre', '', result));
    if (errors && !part.lines) part.append(make('h3', '', 'Errors'), make('pre', 'errors', errors));
    tokens += used;
    const note = [answer, code ? `code ${code}` : '', `${seconds.toFixed(1)}s`].filter(Boolean).join(' · ');
    if (part.firstChild) part.firstChild.textContent += ` · ${note}`;
    set(number, 'done', note);
  },
  failed({ step: number, message }) {
    const step = steps.get(number);
    if (step.state === 'failed') return;
    set(number, 'failed');
    step.inside?.append(make('h3', '', "Why it didn't work"), make('pre', 'errors', message));
    step.chosen = true;
    if (step.card) step.card.open = true;
    look(number);
  },
  left({ step: number, answer, arrows }) {
    const step = steps.get(number);
    // A question may have had another answer before. Steps that worked already show more than their answer.
    if (step?.state !== 'done' || (answer && !step.rounds)) set(number, 'done', answer ?? '');
    for (const arrow of arrows) light(arrow);
  },
  question: ask,
  answered,
  ended({ worked, said }) {
    ended = true;
    find('question').hidden = true;
    find('stop').hidden = true;
    for (const [number, { state }] of steps) if (state === 'running' || state === 'asking') set(number, 'stopped');
    const [first, ...rest] = said.split('\n');
    find('end').replaceChildren(make('p', '', first[0].toUpperCase() + first.slice(1)), make('p', '', rest.join('\n')));
    find('end').hidden = false;
    show(worked ? 'done' : 'failed', worked ? 'Done' : 'Stopped');
    document.querySelector('aside').scrollTo({ top: 0 });
  },
};

setInterval(() => {
  if (!started || ended) return;
  const seconds = Math.floor((Date.now() - started) / 1000);
  const time = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
  find('numbers').textContent = tokens ? `${time} · ${tokens.toLocaleString()} tokens` : time;
}, 500);

find('stop').addEventListener('click', () => {
  find('stop').disabled = true;
  call('/stop').catch(() => {});
});

/** Follows the run. After a break, everything comes again from the start, so what was there already is skipped. */
let seen = 0;
async function follow() {
  const response = await fetch('/events', { headers: { 'X-Braki-Key': key } });
  if (response.status === 403) throw new Error('key');
  const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
  let [rest, number] = ['', 0];
  for (;;) {
    const { value, done } = await reader.read();
    if (done) return;
    const lines = (rest + value).split('\n');
    rest = lines.pop();
    for (const line of lines.filter(Boolean)) {
      number += 1;
      if (number <= seen) continue;
      seen = number;
      const message = JSON.parse(line);
      pages[message.type]?.(message);
    }
  }
}

(async () => {
  for (let failures = 0; !ended && failures < 5; failures += 1) {
    const before = seen;
    try {
      await follow();
    } catch (error) {
      if (error.message === 'key') {
        show('failed', 'Open the address that braki shows in the terminal');
        return;
      }
    }
    if (seen > before) failures = 0;
    if (!ended) await new Promise(next => setTimeout(next, 700));
  }
  if (!ended) pages.ended({ worked: false, said: "braki isn't running any more" });
})();
