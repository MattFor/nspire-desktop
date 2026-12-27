// Python: an editor and the Shell beside it. The programs run in MicroPython (python-worker.js).
import { ask, make, number, popup } from './pages.js';
import { SNIPPETS } from './python-menus.js';
import { sheetOf } from './spreadsheet.js';

const RULE = `#${'='.repeat(32)}`;
const head = (title, ...lines) => [`# ${title}`, RULE, ...lines, RULE, ''].join('\n');
/** The types of a new program. */
const TYPES = {
    'Blank Program': '',
    'Math Calculations': head('Math Calculations', 'from math import *'),
    'Random Simulations': head('Random Simulations', 'from math import *', 'from random import *'),
    'Geometry Graphics': head('Geometry Graphics', 'from ti_draw import *'),
    'Image Processing': head('Image Processing', 'from ti_image import *', 'from ti_draw import get_screen_dim'),
    'Plotting (x, y) & Text': `${head('Plotting (x,y) & Text', 'import ti_plotlib as plt')}plt.window(-10,10,-6.67,6.67)
plt.grid(1,1,"dotted")
plt.axes("on")
`,
    'Data Sharing': head('Data Sharing', 'from ti_system import *')
};

const PROGRAMS = {
    sunflower: `${head('Sunflower', 'from math import *', 'from time import sleep_ms', 'from ti_draw import *')}
# Each seed turns by the golden angle
turn = pi * (3 - sqrt(5))
w, h = get_screen_dim()

for n in range(200):
  r = 7 * sqrt(n)
  x = w / 2 + r * cos(n * turn)
  y = h / 2 + r * sin(n * turn)
  part = n / 199
  set_color(int(90 + 150 * part), int(45 + 130 * part), 25)
  fill_circle(x, y, 2 + n // 55)
  sleep_ms(6)
`,
    pendulum: `${head('Pendulum', 'import ti_plotlib as plt', 'from ti_system import *', 'from math import pi')}
# The lists of the spreadsheet: length in m, period in s
length = recall_list("length")
period = recall_list("period")
squares = [t ** 2 for t in period]

# T² = 4π²/g · length
slope = sum([a * b for a, b in zip(length, squares)]) / sum([a ** 2 for a in length])
g = 4 * pi ** 2 / slope
store_value("gravity", g)
print("g =", round(g, 3), "m/s²")

plt.cls()
plt.window(-0.2, 1.4 * max(length), -0.6, 1.4 * max(squares))
plt.axes("on")
plt.color(30, 145, 255)
plt.pen("medium", "solid")
plt.line(0, 0, max(length), slope * max(length), "")
plt.color(255, 0, 0)
plt.scatter(length, squares, "o")
plt.color(0, 0, 0)
plt.text_at(2, "g = " + str(round(g, 3)) + " m/s²", "center")
`,
    guess: `${head('Guess the number', 'from random import *')}
number = randint(1, 100)
tries = 0
guess = 0

while guess != number:
  guess = int(input("1 to 100: "))
  tries += 1
  if guess < number:
    print("More")
  elif guess > number:
    print("Less")

print("Found with", tries, "tries")
`
};

const WORDS = new Set(
    'False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while'.split(
        ' '
    )
);
const TOKENS =
    /(#.*)|("""|''')(?:\\[^]|(?!\2)[^])*(?:\2|$)|"(?:\\.|[^"\\\n])*"?|'(?:\\.|[^'\\\n])*'?|(\d[\w.]*)|([^\W\d]\w*)/gu;

/** The source as coloured pieces; the spaces at the start of a line show as dots. */
function coloured(source) {
    const out = [];
    const plain = (text) => {
        let from = 0;
        for (const { index, 0: lead } of text.matchAll(/^ +/gm)) {
            // A piece that starts inside a line
            if (index === 0 && out.length && !out.at(-1).textContent.endsWith('\n')) continue;
            out.push(document.createTextNode(text.slice(from, index)));
            out.push(make('i', {}, '·'.repeat(lead.length)));
            from = index + lead.length;
        }
        out.push(document.createTextNode(text.slice(from)));
    };
    let at = 0;
    for (const m of source.matchAll(TOKENS)) {
        const kind = m[1] ? 'note' : m[3] ? 'number' : m[4] ? WORDS.has(m[4]) && 'word' : 'string';
        if (!kind) continue;
        plain(source.slice(at, m.index));
        out.push(make('span', { className: `nd-${kind}` }, m[0]));
        at = m.index + m[0].length;
    }
    plain(source.slice(at));
    return out;
}

const plainError = (e) => e.trim().split('\n').at(-1);

/** The Shell of a document: its text, its interpreter and its drawing outlive the page. */
class Shell {
    constructor(doc) {
        Object.assign(this, { doc, text: '', inputs: [], block: [], names: [], last: null, picture: null, view: null });
        this.fresh();
    }

    /** A new interpreter, without the names of the old one. */
    fresh() {
        this.worker?.terminate();
        this.birth ??= Date.now();
        const url = new URL('python-worker.js', import.meta.url);
        this.worker = new Worker(url, { type: 'module', name: String(this.birth) });
        this.worker.onmessage = ({ data }) => this.hear(data);
        this.worker.onerror = (e) => this.hear({ crash: e.message || 'the interpreter did not load' });
    }

    renew() {
        this.birth = null;
        this.names = [];
        this.waiting = null;
        this.fresh();
    }

    say(text) {
        this.text += text;
        // A flood keeps its last 1000 lines
        const lines = this.text.length > 5000 ? this.text.split('\n') : [];
        if (lines.length > 1000) this.text = lines.slice(-1000).join('\n');
        if (this.text.length > 100000) this.text = this.text.slice(-50000);
        this.view?.change();
    }

    /** A variable of the document. A number comes as a number or as the text of an answer. */
    value(name) {
        const value = this.doc.get(name);
        const plain = number(value);
        return typeof value === 'string' && !Number.isNaN(plain) ? plain : value;
    }

    send(command) {
        const { doc } = this;
        const vars = {};
        // The variables that the texts of the program name; the worker asks for others
        for (const [, , name] of [command.source, ...Object.values(command.files ?? {})]
            .join('\n')
            .matchAll(/(["'])(\p{L}[\p{L}\d_.]*)\1/gu)) {
            const value = this.value(name);
            if (typeof value === 'number' || Array.isArray(value))
                vars[name.toLowerCase()] = Array.isArray(value) ? [...value] : value;
        }
        this.busy = true;
        this.worker.postMessage({ commands: [{ ...command, vars }] });
        this.view?.change();
    }

    run(name, files) {
        this.renew();
        this.last = name;
        this.block = [];
        this.picture = null;
        this.say(
            `${this.text && !this.text.endsWith('\n') ? '\n' : ''}>>>#Running ${name}.py\n>>>from ${name} import *\n`
        );
        this.send({ kind: 'run', name, source: files[name], files });
    }

    /** A line of the Shell: the answer to `input()`, a part of a block, or a command. */
    enter(line) {
        if (this.waiting) {
            this.say(`${line}\n`);
            this.answer({ value: line });
            return;
        }
        if (this.busy) return;
        const { block } = this;
        const open = block.length > 0 || line.trimEnd().endsWith(':');
        this.say(`${block.length ? '...' : '>>>'}${line}\n`);
        if (line.trim()) this.inputs.push(line);
        if (open && line.trim()) {
            block.push(line);
            this.view?.change();
            return;
        }
        const source = block.length ? block.join('\n') : line;
        this.block = [];
        if (source.trim()) this.send({ kind: 'exec', source });
    }

    answer(reply) {
        const { commands, tape } = this.waiting;
        this.waiting = null;
        this.worker.postMessage({ commands, tape: [...tape, JSON.stringify(reply)] });
        this.view?.change();
    }

    stop() {
        if (!this.busy) return;
        this.renew();
        this.busy = false;
        this.say(`${this.text.endsWith('\n') ? '' : '\n'}KeyboardInterrupt\n`);
    }

    async hear(data) {
        if (data.out) this.say(data.out);
        else if (data.pixels) {
            this.picture = new ImageData(new Uint8ClampedArray(data.pixels.buffer), data.width, data.height);
            this.view?.change();
        } else if (data.clear) {
            this.text = '';
            this.view?.change();
        } else if (data.store) this.doc.set(...data.store);
        else if (data.need) this.question(data);
        else if (data.crash) {
            this.renew();
            this.busy = false;
            this.say(`The interpreter stopped: ${data.crash}\n`);
        } else if (data.done) {
            this.busy = false;
            this.names = data.names;
            if (data.done === 'check') this.checked?.(data.error);
            else if (data.error) this.say(`${this.text.endsWith('\n') ? '' : '\n'}${data.error.trimEnd()}\n`);
            else this.view?.change();
        }
    }

    /** A question ends the worker; the next one gets the answer (python-worker.js tells why). */
    async question({ need: [op, name, value], commands, tape }) {
        const waiting = { commands, tape };
        this.fresh();
        this.waiting = waiting;
        if (op === 'input') {
            this.asked = true;
            this.say(name);
            return;
        }
        this.asked = false;
        let reply;
        if (op === 'eval') {
            const known = /^\p{L}[\p{L}\d_.]*(\\[\p{L}\d_.]+)?$/u.test(name);
            const got =
                known && (await this.doc.evaluate(`approx(${name}(${String(value).replace('e', '\u{F000}')}))`));
            const answer =
                got && got.ok ? Number(String(got.linear).replaceAll('−', '-').replace('\u{F000}', 'e')) : NaN;
            reply = Number.isFinite(answer)
                ? { value: answer }
                : { error: 'NameError', message: `${name} is not defined` };
        } else {
            const got = this.value(name);
            const fits = op === 'recall' ? typeof got === 'number' : Array.isArray(got) && got.every(Number.isFinite);
            const message =
                got === undefined
                    ? 'Variable does not exist'
                    : `Variable must be a ${op === 'recall' ? 'number' : 'list'}`;
            reply = fits ? { value: got } : { error: 'TypeError', message };
        }
        // Break came first
        if (this.waiting === waiting) this.answer(reply);
    }
}

const states = new WeakMap();
const all = new WeakMap();

/** The programs of a document by name; all its pages have the same ones. */
export function programsOf(doc) {
    if (!all.has(doc)) all.set(doc, { ...doc.first?.programs, ...PROGRAMS });
    return all.get(doc);
}

/** A dialog for a name that is free; `type` asks for the type too. */
async function nameFor(home, title, value, files, type) {
    const fields = [{ label: 'Name:', value }];
    if (type) fields.push({ label: 'Type:', value: 'Blank Program', options: Object.keys(TYPES) });
    const got = await ask(home, title, { fields });
    if (!got) return null;
    const name = got[0].replace(/\.py$/, '');
    const wrong = !/^[^\W\d]\w*$/u.test(name)
        ? 'A name has letters, digits and _, and starts with a letter.'
        : name in files && `${name}.py exists.`;
    if (!wrong) return [name, got[1]];
    await ask(home, title, { text: wrong });
    return nameFor(home, title, got[0], files, type);
}

/** The dialog of a new program over `home`; the answer is its name, or null after Cancel. */
export async function create(home, doc) {
    const got = await nameFor(home, 'New', '', programsOf(doc), true);
    if (got) programsOf(doc)[got[0]] = TYPES[got[1]];
    return got?.[0] ?? null;
}

class Page {
    /** `name` of a page that comes new: a program to open, or '' for the Shell alone. */
    constructor(root, doc, name) {
        this.first = name === undefined && !states.has(doc);
        // The program "pendulum" reads the lists of the spreadsheet
        sheetOf(doc);
        const fresh = (program) => ({ files: programsOf(doc), name: program, shell: new Shell(doc) });
        if (this.first) states.set(doc, fresh(Object.keys(doc.first?.programs ?? {})[0] ?? 'sunflower'));
        this.state = name === undefined ? states.get(doc) : fresh(name || Object.keys(programsOf(doc))[0]);
        this.shell = this.state.shell;
        this.shell.view = this;
        this.shell.checked = (error) => this.checked(error);

        this.title = make('span', { className: 'nd-name', role: 'status' });
        this.count = make('span', { className: 'nd-count' });
        this.runs = make('button', { type: 'button', onclick: () => this.run() }, 'Run');
        this.numbers = make('div', { className: 'nd-numbers', 'aria-hidden': true });
        this.colours = make('pre', { 'aria-hidden': true });
        const typed = { spellcheck: false, autocapitalize: 'off', autocomplete: 'off' };
        this.area = make('textarea', {
            ...typed,
            wrap: 'off',
            'aria-label': 'Python Editor',
            'aria-description': 'Escape, then Tab, leaves the editor'
        });
        this.scroller = make('div', { className: 'nd-code' }, this.numbers, make('div', {}, this.colours, this.area));
        this.editor = make(
            'section',
            { 'aria-label': 'Python Editor' },
            make('header', {}, this.title, this.count, this.runs),
            this.scroller
        );

        this.stops = make('button', { type: 'button', onclick: () => this.shell.stop() }, 'Break');
        this.shows = make('button', { type: 'button', onclick: () => this.turn() });
        this.log = make('pre', { role: 'log', 'aria-label': 'Python Shell', tabIndex: -1 });
        this.prompt = make('span', { 'aria-hidden': true });
        this.entry = make('input', { ...typed, type: 'text', enterKeyHint: 'enter', 'aria-label': 'Python Shell' });
        this.lines = make('div', { className: 'nd-lines' }, this.log, make('label', {}, this.prompt, this.entry));
        this.canvas = make('canvas', { width: 318, height: 212, role: 'img', 'aria-label': 'Drawing of the program' });
        this.paper = make('div', { className: 'nd-paper' }, this.canvas);
        this.side = make(
            'section',
            { 'aria-label': 'Python Shell' },
            make('header', {}, make('span', { className: 'nd-name' }, 'Python Shell'), this.shows, this.stops),
            make('div', { className: 'nd-shell' }, this.lines, this.paper)
        );
        this.root = make(
            'div',
            { className: 'nd-page nd-python', tabIndex: -1 },
            make('div', {}, this.editor, this.side)
        );
        this.editor.hidden = name === '';
        root.append(this.root);
        this.listen();
        this.open(this.state.name);
        this.change();
        if (this.first) this.run();
    }

    // The editor

    get source() {
        return this.area.value;
    }

    open(name) {
        this.state.name = name;
        this.area.value = this.state.files[name];
        this.area.setSelectionRange(0, 0);
        this.scroller.scrollTo(0, 0);
        this.typed();
    }

    typed() {
        const { source } = this;
        this.state.files[this.state.name] = source;
        this.message = null;
        // The last line of a pre needs something on it
        this.colours.replaceChildren(...coloured(source), '\n');
        const count = source.split('\n').length;
        if (this.numbers.childElementCount !== count) {
            this.numbers.replaceChildren(...Array.from({ length: count }, (_, i) => make('div', {}, String(i + 1))));
        }
        this.placed();
    }

    /** The header: the name, or what the check says, and the line of the caret. */
    placed() {
        const { source, area } = this;
        const line = source.slice(0, area.selectionStart).split('\n').length;
        this.title.textContent = this.message ?? `${this.state.name}.py`;
        this.count.textContent = `${line}/${source.split('\n').length}`;
        this.numbers.querySelector('.nd-here')?.classList.remove('nd-here');
        this.numbers.children[line - 1]?.classList.add('nd-here');
    }

    /** Puts a text in place of a range, as typing does: the browser's own Undo takes it back. */
    put(from, to, text, start = from + text.length, end = start) {
        const { area } = this;
        area.focus({ preventScroll: true });
        area.setSelectionRange(from, to);
        if (text) document.execCommand('insertText', false, text);
        else if (from < to) document.execCommand('delete');
        area.setSelectionRange(start, end);
        this.reveal();
    }

    /** Scrolls the caret's line into the pane. */
    reveal() {
        this.placed();
        this.numbers.querySelector('.nd-here')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }

    line(at = this.area.selectionStart) {
        const { source } = this;
        const from = source.lastIndexOf('\n', at - 1) + 1;
        const end = source.indexOf('\n', at);
        return [from, end < 0 ? source.length : end];
    }

    /** Indent, Dedent or Comment/Uncomment on the lines of the selection. */
    shift(what) {
        const { area, source } = this;
        const [from] = this.line();
        const [, to] = this.line(Math.max(area.selectionStart, area.selectionEnd - 1));
        const lines = source.slice(from, to).split('\n');
        const blank = (l) => !l.trim();
        const off = lines.some((l) => !blank(l)) && lines.every((l) => blank(l) || /^ *#/.test(l));
        const edit = {
            indent: (l) => `  ${l}`,
            dedent: (l) => l.replace(/^ {1,2}/, ''),
            comment: (l) => (off ? l.replace(/^( *)#/, '$1') : lines.length > 1 && blank(l) ? l : `#${l}`)
        }[what];
        const done = lines.map(edit);
        const text = done.join('\n');
        const [first, last] = [area.selectionStart + done[0].length - lines[0].length, from + text.length];
        if (lines.length > 1) this.put(from, to, text, from, last);
        else
            this.put(
                from,
                to,
                text,
                Math.max(from, first),
                Math.max(from, area.selectionEnd + text.length - (to - from))
            );
    }

    /** A snippet with its first empty field selected. */
    insert(template) {
        const shell = this.pane === 'shell';
        const field = shell ? this.entry : this.area;
        const [from, to] = [field.selectionStart, field.selectionEnd];
        const lead = shell ? '' : this.source.slice(this.line()[0], from).match(/^ */)[0];
        const past = template.endsWith('\r\n');
        let text = template.replaceAll('\r\n', '\r').replaceAll('\r', `\n${lead}`);
        if (shell) text = text.trimEnd();
        const [, before, word] = text.match(/^([^‹]*)‹([^›]*)›/) ?? [];
        const gap = text.indexOf('( )');
        text = text.replace(/[‹›]/g, '');
        const at =
            word !== undefined
                ? before.length
                : gap >= 0
                  ? gap + 1
                  : past || !text.endsWith(`\n${lead}`)
                    ? text.length
                    : text.length - lead.length - 1;
        const size = word?.length ?? (gap >= 0 ? 1 : 0);
        if (!shell) return this.put(from, to, text, from + at, from + at + size);
        field.focus({ preventScroll: true });
        field.setRangeText(text, from, to, 'end');
        field.setSelectionRange(from + at, from + at + size);
    }

    run(name = this.state.name) {
        if (this.shell.busy) this.shell.stop();
        this.hidden = false;
        this.shell.run(name, { ...this.state.files });
    }

    check() {
        if (this.shell.busy) return;
        this.shell.send({ kind: 'check', name: this.state.name, source: this.source });
    }

    checked(error) {
        const line = Number(error.match(/line (\d+)/)?.[1]);
        if (line) this.go(line);
        this.message = error
            ? `${plainError(error)}${line ? `, line ${line}` : ''}`
            : `${this.state.name}.py saved successfully`;
        this.placed();
        this.change();
    }

    go(line) {
        const lines = this.source.split('\n');
        const to = Math.min(Math.max(1, line), lines.length);
        const at = lines.slice(0, to - 1).join('\n').length + (to > 1 ? 1 : 0);
        this.area.focus({ preventScroll: true });
        this.area.setSelectionRange(at, at);
        this.reveal();
    }

    async find(replace) {
        const { area } = this;
        const picked = this.source.slice(area.selectionStart, area.selectionEnd);
        const fields = [{ label: 'Find:', value: picked.includes('\n') ? '' : picked || this.sought || '' }];
        if (replace) fields.push({ label: 'Replace with:' });
        const got = await ask(this.root, replace ? 'Replace All' : 'Find', { fields });
        if (!got?.[0]) return;
        this.sought = got[0];
        const { source } = this;
        if (replace) {
            if (source.includes(got[0]))
                this.put(
                    0,
                    source.length,
                    source.replaceAll(got[0], () => got[1]),
                    0
                );
            return;
        }
        const next = source.indexOf(got[0], area.selectionEnd);
        const at = next < 0 ? source.indexOf(got[0]) : next;
        area.focus({ preventScroll: true });
        if (at < 0) this.message = `"${got[0]}" is not in the program`;
        else area.setSelectionRange(at, at + got[0].length);
        this.reveal();
    }

    async goTo() {
        const got = await ask(this.root, 'Go to Line', { fields: [{ label: 'Line:' }] });
        if (Number(got?.[0])) this.go(Math.trunc(Number(got[0])));
    }

    async create() {
        const got = await nameFor(this.root, 'New', '', this.state.files, true);
        if (!got) return;
        this.state.files[got[0]] = TYPES[got[1]];
        this.open(got[0]);
        this.go(Infinity);
    }

    async copy(rename) {
        const { files, name } = this.state;
        const got = await nameFor(this.root, rename ? 'Rename' : 'Create Copy', name, files);
        if (!got) return;
        files[got[0]] = files[name];
        if (rename) delete files[name];
        this.open(got[0]);
    }

    // The Shell

    /** One drawing of the Shell for each frame, however much a program writes. */
    change() {
        this.waits ||= requestAnimationFrame(() => {
            this.waits = 0;
            this.show();
        });
    }

    show() {
        const { shell, lines, entry } = this;
        const asks = shell.waiting && shell.asked;
        const ready = asks || !shell.busy;
        const cut = shell.text.lastIndexOf('\n') + 1;
        if (this.said !== shell.text) {
            this.said = shell.text;
            this.log.textContent = shell.text.slice(0, cut);
        }
        this.prompt.textContent = shell.busy
            ? shell.text.slice(cut)
            : `${shell.text.slice(cut)}${shell.block.length ? '...' : '>>>'}`;
        entry.setAttribute('aria-label', asks ? shell.text.slice(cut) || 'input' : 'Python Shell');
        entry.readOnly = !ready;
        this.stops.hidden = !shell.busy;
        const drawn = shell.picture && !asks;
        if (drawn && this.drew !== shell.picture) this.canvas.getContext('2d').putImageData(shell.picture, 0, 0);
        this.drew = shell.picture;
        const paper = Boolean(drawn && !this.hidden);
        this.paper.classList.toggle('nd-on', paper);
        this.lines.inert = paper;
        this.shows.hidden = !drawn;
        this.shows.textContent = paper ? 'Shell' : 'Drawing';
        lines.scrollTop = lines.scrollHeight;
        if (asks && !this.asking) entry.focus({ preventScroll: true });
        this.asking = asks;
    }

    /** From the drawing to the Shell or back. */
    turn() {
        this.hidden = this.paper.classList.contains('nd-on');
        this.show();
        if (this.hidden) this.entry.focus({ preventScroll: true });
    }

    listen() {
        const { area, entry, shell } = this;
        this.root.addEventListener('focusin', (e) => {
            this.pane = this.side.contains(e.target) ? 'shell' : 'editor';
        });
        area.addEventListener('input', () => this.typed());
        this.moved = () => document.activeElement === area && this.placed();
        document.addEventListener('selectionchange', this.moved);
        area.addEventListener('keydown', (e) => this.key(e));
        // Who comes with Tab goes on with Tab; after any other key it indents
        area.addEventListener('focus', () => (this.fresh = true));
        area.addEventListener('keyup', (e) => e.key === 'Tab' && this.fresh && (this.leaves = true));
        this.root.addEventListener('keydown', (e) => {
            const run = (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'r' && !e.shiftKey;
            if (run) {
                e.preventDefault();
                this.run(this.pane === 'shell' ? (shell.last ?? undefined) : undefined);
            } else if (shell.busy && (e.key === 'F12' || e.key === 'Escape')) {
                e.preventDefault();
                shell.stop();
            } else if (e.key === 'Escape' && this.paper.classList.contains('nd-on')) this.turn();
        });
        entry.addEventListener('keydown', (e) => {
            const { inputs } = shell;
            if (e.key === 'Enter') {
                e.preventDefault();
                if (entry.readOnly || e.isComposing) return;
                const line = entry.value;
                entry.value = '';
                this.past = null;
                shell.enter(line);
                // A block goes on with the indentation of its last line
                const last = shell.block.at(-1);
                if (last) entry.value = last.match(/^ */)[0] + (last.trimEnd().endsWith(':') ? '  ' : '');
            } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
                e.preventDefault();
                this.past = Math.min(
                    inputs.length,
                    Math.max(0, (this.past ?? inputs.length) + (e.key === 'ArrowUp' ? -1 : 1))
                );
                entry.value = inputs[this.past] ?? '';
            }
        });
        // A click beside the entry goes to it, a selection of text stays
        this.lines.addEventListener('click', () => {
            if (getSelection().isCollapsed && document.activeElement !== entry) entry.focus({ preventScroll: true });
        });
        this.side.addEventListener('contextmenu', (e) => this.context(e, 'shell'));
        this.scroller.addEventListener('contextmenu', (e) => this.context(e, 'editor'));
    }

    context(e, pane) {
        // The browser's own menu has Copy and Paste for a selection
        if (!getSelection().isCollapsed || picked(this.area)) return;
        e.preventDefault();
        this.pane = pane;
        const [first] = this.menus.filter(({ label }) => label === (pane === 'shell' ? 'Tools' : 'Run'));
        popup(this.root, e.clientX, e.clientY, first.items);
    }

    key(e) {
        const { area } = this;
        this.fresh = false;
        const control = (e.ctrlKey || e.metaKey) && !e.altKey;
        const key = e.key.toLowerCase();
        const work =
            control &&
            {
                b: () => this.check(),
                f: () => this.find(),
                h: () => this.find(true),
                g: () => this.goTo(),
                enter: () => this.next()
            }[key];
        if (work) {
            e.preventDefault();
            work();
        } else if (e.key === 'Escape') this.leaves = true;
        else if (e.key === 'Tab' && !this.leaves && !control) {
            // Escape and then Tab leaves the editor
            e.preventDefault();
            const { selectionStart: from, selectionEnd: to } = area;
            if (e.shiftKey) this.shift('dedent');
            else if (from !== to) this.shift('indent');
            else this.put(from, to, '  ');
        } else if (e.key === 'Enter' && !control && !e.isComposing) {
            e.preventDefault();
            const { selectionStart: from, selectionEnd: to } = area;
            const line = this.source.slice(this.line()[0], from);
            const opens = /:\s*(#.*)?$/.test(line);
            this.put(from, to, `\n${line.match(/^ */)[0]}${opens ? '  ' : ''}`);
        }
        if (e.key !== 'Escape' && e.key !== 'Shift') this.leaves = false;
    }

    next() {
        const [, end] = this.line();
        this.put(end, end, '\n');
    }

    above() {
        const [from] = this.line();
        this.put(from, from, '\n', from);
    }

    // Menus

    get menus() {
        const { shell, state } = this;
        const other = Object.keys(state.files);
        const snippets = (list) =>
            list.map((one) =>
                one === '-'
                    ? '-'
                    : Array.isArray(one[1])
                      ? { label: one[0], items: snippets(one[1]) }
                      : { label: one[0], run: () => this.insert(one[1]) }
            );
        const lines = [
            { label: 'Indent (TAB)', run: () => this.shift('indent') },
            { label: 'Dedent (Shift +TAB)', run: () => this.shift('dedent') },
            { label: 'Comment/Uncomment', run: () => this.shift('comment') }
        ];
        const shared = snippets(SNIPPETS);
        if (this.pane === 'shell') {
            const type = (line) => () => {
                this.hidden = true;
                shell.enter(line);
                this.change();
            };
            return [
                {
                    label: 'Tools',
                    items: [
                        {
                            label: 'Rerun Last Program  (Ctrl+R)',
                            run: () => this.run(shell.last),
                            enabled: shell.last in state.files
                        },
                        {
                            label: 'Go to Python Editor',
                            run: () => {
                                this.editor.hidden = false;
                                this.area.focus({ preventScroll: true });
                            }
                        },
                        {
                            label: 'Run...',
                            items: other.map((name) => ({ label: `${name}.py`, run: () => this.run(name) }))
                        },
                        { label: 'Break (F12)', run: () => shell.stop(), enabled: () => shell.busy },
                        '-',
                        {
                            label: 'Clear History',
                            run: () => {
                                shell.text = '';
                                this.change();
                            }
                        },
                        {
                            label: 'Reinitialize Shell',
                            run: () => {
                                shell.renew();
                                Object.assign(shell, { text: '', busy: false, block: [], picture: null });
                                this.change();
                            }
                        },
                        { label: 'dir()', run: type('dir()'), enabled: () => !shell.busy }
                    ]
                },
                ...shared,
                {
                    label: 'Variables',
                    items: shell.names.length
                        ? shell.names.slice(0, 200).map((name) => ({ label: name, run: () => this.insert(name) }))
                        : [{ label: 'No variables', enabled: false }]
                }
            ];
        }
        return [
            {
                label: 'Actions',
                items: [
                    { label: 'New...', run: () => this.create() },
                    {
                        label: 'Open...',
                        items: other.map((name) => ({
                            label: `${name}.py`,
                            checked: name === state.name,
                            run: () => this.open(name)
                        }))
                    },
                    { label: 'Create Copy...', run: () => this.copy() },
                    { label: 'Rename...', run: () => this.copy(true) }
                ]
            },
            {
                label: 'Run',
                items: [
                    { label: 'Run (Ctrl+R)', run: () => this.run() },
                    { label: 'Check Syntax & Save (Ctrl+B)', run: () => this.check(), enabled: () => !shell.busy },
                    { label: 'Break (F12)', run: () => shell.stop(), enabled: () => shell.busy },
                    {
                        label: 'Go to Shell',
                        run: () =>
                            this.hidden || !shell.picture ? this.entry.focus({ preventScroll: true }) : this.turn()
                    }
                ]
            },
            {
                label: 'Edit',
                items: [
                    ...lines,
                    { label: 'Insert Multi-line String', run: () => this.insert('"""\r‹comment›\r"""') },
                    '-',
                    { label: 'Find... (Ctrl+F)', run: () => this.find(), enabled: () => this.source !== '' },
                    { label: 'Replace... (Ctrl+H)', run: () => this.find(true), enabled: () => this.source !== '' },
                    '-',
                    { label: 'Go to Line... (Ctrl+G)', run: () => this.goTo() },
                    { label: 'Insert Line Above', run: () => this.above() },
                    { label: 'Go to Next Line (Ctrl+Enter)', run: () => this.next() }
                ]
            },
            ...shared
        ];
    }

    resize() {
        this.show();
    }

    focus() {
        // On a phone the keyboard comes only when a text is touched
        const text = this.editor.hidden ? this.entry : this.area;
        (matchMedia('(pointer: coarse)').matches ? this.root : text).focus({ preventScroll: true });
    }

    history(what) {
        this.area.focus({ preventScroll: true });
        document.execCommand(what);
    }

    destroy() {
        cancelAnimationFrame(this.waits);
        document.removeEventListener('selectionchange', this.moved);
        if (this.shell.busy && !this.shell.asked) this.shell.stop();
        this.shell.view = null;
        this.root.remove();
    }
}

const picked = (area) => document.activeElement === area && area.selectionStart !== area.selectionEnd;

export function mount(root, doc, name) {
    const page = new Page(root, doc, name);
    return {
        resize: () => page.resize(),
        focus: () => page.focus(),
        get menus() {
            return page.menus;
        },
        undo: () => page.history('undo'),
        redo: () => page.history('redo'),
        destroy: () => page.destroy()
    };
}
