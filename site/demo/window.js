// The window of the front page: Nspire Desktop with a document to use. engine.js holds the program's own entry line,
// typesetting, numbers and graphs
import { ask, popup } from '../app/pages.js';
import { DEMOS, Demo, SOFT, TURN, calm, make, shown, written } from './demo.js';
import {
    Entries,
    Entry,
    digits,
    evaluate,
    label,
    marks,
    names,
    note,
    open_book,
    spelled,
    glyphs,
    typeset,
    value_of
} from './engine.js';
import icons from './icons.js';
import prepared from './prepared.js';
import { calculatorMenu, keypad } from './tables.js';
import { utilities } from './utilities.js';

/**
 * The algebra engine, or null: then the page answers with the program's numbers alone. Its large files are not in git
 * (app/giac/README.md), so a page on the own computer loads it only with `?engine` in the address.
 */
const HERE = /^(localhost|127\.|\[::1\])/.test(location.host);
const ENGINE = HERE && !location.search.includes('engine') ? null : '../app/engine.js';
const NEEDS = 'Needs the algebra engine of Nspire Desktop';
const KEPT = 'calculator_ans';

const COLOURS = [0x0000ff, 0xff0000, 0x000000, 0xff00ff, 0x008000, 0xff8000, 0x993300];

const icon = (name) => {
    const box = make('span', { className: 'nw-icon' });
    box.innerHTML = `<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">${icons[name]}</svg>`;
    return box;
};

/** An expression as the program sets it. */
function maths(text, size, width = 0) {
    const box = make('span', { className: 'nw-maths' });
    box.innerHTML = typeset(text, size, width);
    return box;
}

/** What a menu shows and the page cannot do: grey. */
const no = (label) => ({ label, enabled: false });

let docs = 0;

/** A problem of a document: its variables, and the settings of the document. */
export class Doc {
    constructor() {
        this.id = ++docs;
        this.angle = 'Radian';
        this.display = 'Float 6';
        this.mode = 'Auto';
        this.listeners = new Set();
        this.lists = new Map();
        // What the engine does not know yet, in its order: values by name, and entries that were answered without it
        this.pending = new Map();
        this.turn = Promise.resolve();
        this.waits = 0;
    }

    on(_, listener) {
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
    }

    off(_, listener) {
        this.listeners.delete(listener);
    }

    /** The algebra engine, once ENGINE names it: only for somebody who uses the window, as it is large. */
    load() {
        if (!ENGINE) return null;
        this.engine ??= import(ENGINE)
            .then(async ({ engine }) => {
                engine.onprogress = (part) => this.onprogress?.(part);
                engine.load();
                await engine.ready;
                this.onprogress?.(1);
                this.ready = engine;
                this.onbusy?.(this.waits);
                return engine;
            })
            .catch(() => {
                this.onprogress?.(1);
                return null;
            });
        return this.engine;
    }

    /** The answer to an entry, one after the other. `own`: an entry of the Calculator, whose answer is the next `Ans`. */
    evaluate(typed, settings = {}, own = false) {
        const text = written(typed);
        const all = { angle: this.angle, display: this.display, mode: this.mode, ...settings };
        this.onbusy?.(++this.waits);
        const turn = this.turn.then(() => this.answer(text, all, own)).finally(() => this.onbusy?.(--this.waits));
        this.turn = turn.catch(() => {});
        return turn;
    }

    async answer(text, all, own) {
        const engine = this.ready;
        if (!engine) {
            const answer = this.numbers(text, all);
            const loads = this.load();
            if (answer.error === NEEDS && loads && (await loads)) return this.answer(text, all, own);
            if (!answer.ok) return answer;
            this.pending.set(Symbol('entry'), [text, all, own]);
            this.learn(text, answer.linear, undefined, own);
            return answer;
        }
        try {
            // A slider may store newer values during a wait: the newest one counts, and one of each name is enough
            for (const name of [...this.pending.keys()]) {
                const what = this.pending.get(name);
                if (!this.pending.delete(name)) continue;
                if (typeof what === 'string') await engine.define(name, what, this.id);
                else await this.ask(engine, ...what);
            }
            const answer = await this.ask(engine, text, all, own);
            if (answer.ok) this.learn(text, answer.linear, undefined, own);
            await this.follow(engine);
            return answer;
        } catch {
            // Its files are gone: the program's own numbers go on
            this.ready = null;
            this.engine = Promise.resolve(null);
            return this.answer(text, all, own);
        }
    }

    /** The engine has one `Ans` for all pages: that of the Calculator waits in a variable while others ask. */
    async ask(engine, text, all, own = false) {
        if (own && this.kept) await engine.evaluate(KEPT, {}, this.id);
        if (own) this.kept = false;
        else this.kept ||= (await engine.define(KEPT, 'Ans', this.id)).ok;
        const answer = await engine.evaluate(text, all, this.id);
        return { ...answer, error: answer.error?.replace(/ \(at byte \d+\)$/, '') };
    }

    /** Commands and programs store names of their own, such as `stat.m`: the pages learn what has changed. */
    async follow(engine) {
        const all = (await engine.variables(this.id)).filter(({ name }) => name !== KEPT);
        const now = new Map(all.map(({ name, linear }) => [name, linear]));
        for (const [name, linear] of now) {
            if (this.known?.get(name) === linear || this.pending.has(name)) continue;
            if (name.includes('(')) this.learn(`Define ${name}=${linear}`, 'Done');
            else this.learn(`${name}:=${linear}`, linear);
        }
        for (const name of this.known?.keys() ?? [])
            if (!now.has(name)) this.learn(`DelVar ${name.replace(/\(.*/, '')}`, 'Done');
        this.known = now;
    }

    /** The Calculator opens with entries: the last answer is `Ans`. */
    last(answer) {
        this.pending.set(Symbol('entry'), [answer, {}, true]);
        this.open();
        note(answer, answer, true);
    }

    /** Ends the entry that the engine works on. */
    break() {
        this.ready?.break();
    }

    /** The names that the program's own numbers read and change are those of this problem. */
    open() {
        open_book(this.id);
    }

    /** The answer of the program's own numbers, or a prepared one. An entry for the algebra engine says so. */
    numbers(text, { angle, display, mode }) {
        this.open();
        const [, form, many = 6] = /^(Float|Fix) ?(\d*)$/.exec(display) ?? [];
        const modes = [
            [1, (form === 'Fix' ? 14 : 1) + Number(many)],
            [2, 1 + ['Radian', 'Degree', 'Gradian'].indexOf(angle)],
            [5, 1 + ['Auto', 'Approximate', 'Exact'].indexOf(mode)]
        ];
        try {
            return { ok: true, linear: evaluate(text, Uint8Array.from(modes.flat())) };
        } catch (error) {
            if (error !== 'CAS') return { ok: false, error: String(error) };
            this.prepared ??= new Map(prepared.map(([entry, answer]) => [spelled(entry), answer]));
            // The prepared answers are those of Radian, Auto and Float 6, and of letters without a value
            const held = new Set([...this.held().keys()].map((name) => name.replace(/\(.*/, '')));
            const used = text.toLowerCase().match(/[\p{L}_][\p{L}\p{N}_]*/gu) ?? [];
            const usual =
                angle === 'Radian' && mode === 'Auto' && display === 'Float 6' && !used.some((name) => held.has(name));
            const linear = usual && this.prepared.get(spelled(text));
            return linear ? { ok: true, linear } : { ok: false, error: NEEDS };
        }
    }

    /** What an entry stored goes to the graphs and the other pages. */
    learn(text, linear, from, own = false) {
        const before = this.held();
        note(text, linear, own);
        const now = this.held();
        for (const name of new Set([...before.keys(), ...now.keys()]))
            if (before.get(name) !== now.get(name)) {
                this.lists.delete(name);
                for (const listener of [...this.listeners]) listener(name.replace(/\(.*/, ''), from);
            }
    }

    /** The names, those of functions with their parameters, and what they hold. */
    held() {
        this.open();
        const all = names();
        return new Map(all.flatMap((name, i) => (i % 2 ? [] : [[name.toLowerCase(), all[i + 1]]])));
    }

    /** The number that a name holds, or NaN. */
    value(name) {
        this.open();
        return value_of(name);
    }

    names() {
        return [...this.held().keys()].filter((name) => !name.includes('('));
    }

    /** A value that does not come from the Calculator: the engine learns it before the next entry. */
    store(name, value, from) {
        this.pending.delete(name);
        this.pending.set(name, value);
        this.learn(`${name}:=${value}`, value, from);
    }

    define(head, body, from) {
        this.pending.delete(head);
        this.pending.set(head, body);
        this.learn(`Define ${head}=${body}`, 'Done', from);
    }

    get(name) {
        const key = name.toLowerCase();
        if (this.lists.has(key)) return this.lists.get(key);
        const text = this.held().get(key);
        if (!text?.startsWith('{')) return text;
        const one = (v) =>
            v.startsWith('"') ? v.slice(1, -1) : Number(v.replaceAll('−', '-').replaceAll('\u{F000}', 'e'));
        return text.slice(1, -1).split(',').map(one);
    }

    set(name, value) {
        if (value === undefined) {
            this.pending.delete(name);
            this.pending.set(Symbol('entry'), [`DelVar ${name}`, {}]);
            this.lists.delete(name.toLowerCase());
            this.learn(`DelVar ${name}`, 'Done');
            return;
        }
        const one = (v) => (v == null ? '_' : typeof v === 'number' ? digits(v, 12) : `"${v}"`);
        this.store(name, Array.isArray(value) ? `{${value.map(one).join(',')}}` : one(value));
        if (Array.isArray(value)) this.lists.set(name.toLowerCase(), value);
    }
}

/** An entry line: the program's own editor, with a hidden text field for keys, touch keyboards and paste. */
class Field {
    constructor(owner, { name, enter, leave = () => false, wrap = false }) {
        Object.assign(this, { owner, enter, leave, wrap, entry: new Entry() });
        this.box = make('span', { className: 'nw-maths' });
        this.area = make('textarea', { rows: 1, spellcheck: false, autocomplete: 'off' });
        this.area.setAttribute('autocapitalize', 'off');
        this.area.setAttribute('autocorrect', 'off');
        this.area.setAttribute('aria-label', name);
        this.el = make('div', { className: 'nw-field' }, this.box, this.area);
        const { area, el } = this;
        area.addEventListener('keydown', (e) => this.key(e));
        area.addEventListener('input', (e) => this.typed(e));
        area.addEventListener('compositionend', () => this.reset());
        area.addEventListener('focus', () => {
            this.owner.win.used(this);
            this.reset();
        });
        for (const kind of ['copy', 'cut'])
            area.addEventListener(kind, (e) => {
                const text = kind === 'copy' ? this.selected : this.entry.cut();
                e.preventDefault();
                if (text) e.clipboardData.setData('text/plain', text);
                this.draw();
            });
        const point = (e, select) => {
            const svg = this.box.firstChild;
            const at = svg.getBoundingClientRect();
            const { x, y } = svg.viewBox.baseVal;
            this.entry.point(e.clientX - at.left + x, e.clientY - at.top + y, select);
            this.draw();
        };
        el.addEventListener('pointerdown', (e) => {
            if (e.button) return;
            e.preventDefault();
            area.focus({ preventScroll: true });
            point(e, e.shiftKey);
            this.held = true;
            el.setPointerCapture(e.pointerId);
        });
        el.addEventListener('pointermove', (e) => this.held && point(e, true));
        for (const end of ['pointerup', 'pointercancel']) el.addEventListener(end, () => (this.held = false));
        this.reset();
    }

    /** The marked part of the line, or the marked entry of the history. */
    get selected() {
        return this.entry.copy() ?? this.owner.marked?.dataset.text;
    }

    get text() {
        return this.entry.text();
    }

    set text(text) {
        this.entry.set(text);
        this.draw();
    }

    /** Two blanks stand in the hidden field, so a touch keyboard has something to delete. */
    reset() {
        this.area.value = this.was = '\u00a0\u00a0';
        this.area.setSelectionRange(2, 2);
    }

    typed({ isComposing, inputType }) {
        const [before, now] = [this.was, this.area.value];
        let same = 0;
        while (same < before.length && before[same] === now[same]) same++;
        for (let i = same; i < before.length; i++) this.entry.key('Backspace', false);
        const text = now.slice(same);
        const line = text.includes('\n') && inputType !== 'insertFromPaste';
        this.owner.keys?.('');
        if (inputType === 'insertFromPaste') this.entry.write(text.trim());
        else for (const letter of text.replaceAll('\n', '')) this.entry.write(letter);
        if (isComposing) this.was = now;
        else this.reset();
        this.draw();
        if (line) this.enter();
    }

    key(e) {
        const { key, shiftKey, altKey } = e;
        const control = e.ctrlKey || e.metaKey;
        const done = () => {
            e.preventDefault();
            this.draw();
        };
        if (e.isComposing || altKey) return;
        if (key === 'Enter') {
            e.preventDefault();
            this.enter(control);
        } else if (control) {
            const letter = key.toLowerCase();
            if (letter === 'a') this.entry.select_all();
            else if (letter === 'z' || letter === 'y') this.entry.undo(letter === 'y' || shiftKey);
            else return;
            done();
        } else if (key.length > 1 && this.owner.keys?.(key)) done();
        else if (this.entry.key(key, shiftKey) || (/^Arrow(Up|Down)$/.test(key) && this.leave(key))) done();
        // Home, End and the arrows stay in the line; Tab goes on when there is no field left
        else if (/^(Arrow|Home|End|Backspace|Delete)/.test(key)) e.preventDefault();
    }

    /** Something that is not a key changes the line: `put` gets the program's editor. */
    change(put) {
        this.area.focus({ preventScroll: true });
        put(this.entry);
        this.draw();
    }

    /** A command that waits for Enter. */
    paste(text) {
        this.change((entry) => entry.write(text));
    }

    /** Text as if typed; `back` steps before its end the caret stands. */
    insert(text, back = 0) {
        this.area.focus({ preventScroll: true });
        this.entry.insert(text, back);
        this.draw();
    }

    draw() {
        const size = this.owner.win.size;
        const { el } = this;
        this.box.innerHTML = this.entry.draw(size, this.wrap ? Math.max(el.clientWidth - 24, 0) : 0);
        el.classList.toggle('empty', this.entry.empty());
        const caret = this.box.querySelector('.caret');
        if (!caret || !el.clientWidth) return;
        const { x } = caret.getBBox();
        if (x < el.scrollLeft) el.scrollLeft = x - 20;
        else if (x > el.scrollLeft + el.clientWidth - 24) el.scrollLeft = x - el.clientWidth + 40;
        this.area.style.left = `${Math.max(x, 0)}px`;
    }
}

/** The Calculator. */
class Calculator {
    constructor(win, place, { ready = [] } = {}) {
        this.win = win;
        this.doc = win.doc;
        this.rows = [];
        this.list = make('div', { className: 'nw-history' });
        this.list.setAttribute('role', 'log');
        this.list.setAttribute('aria-label', 'Entries and answers');
        this.field = new Field(this, {
            name: 'Entry line of the Calculator',
            enter: (approximate) => this.enter(approximate),
            leave: (key) => key === 'ArrowUp' && this.mark(this.items.length - 1),
            wrap: true
        });
        place.append(this.list, this.field.el);
        this.list.addEventListener('click', (e) => e.target.closest('button') || this.focus());
        for (const [entry, answer] of ready) this.add(entry).answer(answer);
        if (ready.length) this.doc.last(ready.at(-1)[1]);
        this.sized = new ResizeObserver(() => this.fit());
        this.sized.observe(this.list);
    }

    get items() {
        return this.rows.flatMap(({ asked, told }) => [asked, told]).filter((b) => b.dataset.text);
    }

    fit() {
        const { clientWidth, clientHeight, scrollTop, scrollHeight } = this.list;
        const ended = scrollTop + this.height > scrollHeight - 2;
        this.height = clientHeight;
        if (!clientWidth) return;
        if (clientWidth === this.width && this.win.size === this.size) return ended && this.last();
        Object.assign(this, { width: clientWidth, size: this.win.size });
        for (const row of this.rows) row.fit();
        this.field.draw();
        this.last();
    }

    /** The newest entry stands at the lower end. */
    last() {
        this.list.scrollTop = this.list.scrollHeight;
    }

    add(entry) {
        const button = (name) => {
            const b = make('button', {
                type: 'button',
                className: name,
                tabIndex: -1,
                title: 'Copy to the entry line'
            });
            b.addEventListener('click', () => b.dataset.text && this.take(b.dataset.text));
            return b;
        };
        const row = { asked: button('asked'), told: button('told') };
        row.el = make('div', { className: 'nw-row' }, row.asked, row.told);
        row.asked.dataset.text = entry;
        const set = (b) => {
            const width = Math.max(this.list.clientWidth - 24, 0);
            if (b.dataset.text) b.replaceChildren(maths(b.dataset.text, this.win.size, width));
        };
        row.fit = () => [row.asked, row.told].forEach(set);
        row.answer = (text) => {
            row.told.dataset.text = text;
            set(row.told);
        };
        row.fault = (text) => {
            row.told.removeAttribute('title');
            row.told.classList.add('fault');
            row.told.textContent = text;
        };
        row.fit();
        this.rows.push(row);
        this.list.append(row.el);
        this.last();
        return row;
    }

    async enter(approximate) {
        if (this.marked) {
            this.take(this.marked.dataset.text);
            return;
        }
        // An empty line takes the last entry again
        const text = written(this.field.text) || this.rows.at(-1)?.asked.dataset.text;
        if (!text) return;
        this.field.text = '';
        const row = this.add(text);
        row.told.textContent = '…';
        const answer = await this.doc
            .evaluate(text, approximate ? { mode: 'Approximate' } : {}, true)
            .catch(() => ({ ok: false, error: 'The exact algebra did not load.' }));
        if (answer.ok) row.answer(answer.linear);
        else row.fault(answer.error);
        for (const line of answer.warnings ?? []) row.told.append(make('small', { textContent: line }));
        for (const line of [...(answer.output ?? [])].reverse()) row.el.after(make('p', { textContent: line }));
        if (!calm.matches) row.told.animate({ opacity: [0, 1] }, SOFT);
        this.last();
    }

    take(text) {
        this.mark(-1);
        this.field.area.focus({ preventScroll: true });
        this.field.entry.write(text);
        this.field.draw();
    }

    mark(at) {
        this.marked?.classList.remove('marked');
        this.marked = this.items[at];
        const { list, marked } = this;
        if (!marked) return true;
        marked.classList.add('marked');
        const [a, b] = [marked.getBoundingClientRect(), list.getBoundingClientRect()];
        if (a.top < b.top) list.scrollTop += a.top - b.top - 8;
        if (a.bottom > b.bottom) list.scrollTop += a.bottom - b.bottom + 8;
        return true;
    }

    /** Keys while an entry or an answer of the history is marked; any other key ends that. */
    keys(key) {
        if (!this.marked) return false;
        const at = this.items.indexOf(this.marked);
        if (key === 'ArrowUp') return this.mark(Math.max(at - 1, 0));
        if (key === 'ArrowDown') return this.mark(at + 1);
        this.mark(-1);
        return key === 'Escape';
    }

    clear() {
        this.mark(-1);
        this.list.replaceChildren();
        this.rows = [];
    }

    focus() {
        this.field.area.focus({ preventScroll: true });
    }

    get tables() {
        const { win, doc, field } = this;
        return (this.menu ??= calculatorMenu({
            home: win.el,
            doc,
            field,
            enter: (command) => {
                field.text = command;
                this.enter();
            },
            actions: {
                variables: () => win.under(field.el, win.variables()),
                'calc-clear-history': () => this.clear()
            }
        }));
    }

    get menus() {
        return this.tables.menus;
    }

    /** Opens a dialog of the menu by its name. */
    dialog(id) {
        this.tables.open(id);
    }

    undo(again) {
        this.field.entry.undo(again);
        this.field.draw();
    }
}

const KINDS = {
    function: { heads: (n) => [`f${n}(x)`], read: (t) => Entries.function(t) },
    relation: { heads: () => [''], read: (t) => Entries.relation(t) },
    parametric: { heads: (n) => [`x${n}(t)`, `y${n}(t)`], read: (x, y) => Entries.parametric(x, y) },
    polar: { heads: (n) => [`r${n}(θ)`], read: (t) => Entries.polar(t) }
};

/** What Analyze Graph can find, as the engine counts them. */
const FINDS = ['Zero', 'Minimum', 'Maximum', 'Intersection', 'Inflection'];

/** Graphs. */
class Graphs extends Demo {
    constructor(win, place, { lines = [], half = 10, centre = [0, 0], letters = {} }) {
        super(place, half);
        Object.assign(this, { win, doc: win.doc, ranges: letters, lines: [], knobs: [], home: { half, centre } });
        const { board } = this;
        board.centre = [...centre];
        // The letters of all graphs that have a slider
        this.sliding = new Set();
        const letter = () => [
            ...new Set(this.lines.flatMap((line) => line.entries.letters()).filter((name) => this.sliding.has(name)))
        ];
        this.entries = {
            letters: letter,
            set: (i, v) => this.give(letter()[i], v),
            curves: (...window) => this.lines[0].entries.curves(...window),
            free: () => this.lines.forEach((line) => line.entries.free())
        };
        this.names = make('div', { className: 'nw-names' });
        this.point = make('output', { className: 'nw-point' });
        this.asks = make('output', { className: 'nw-asks' });
        this.table = make('div', { className: 'nw-table', hidden: true, tabIndex: 0 });
        this.table.setAttribute('aria-label', 'Table of the functions');
        this.stage.append(this.names, this.point, this.asks);
        place.append(this.table);
        this.found = [];
        this.fields = [0, 1].map(
            (i) =>
                new Field(this, {
                    name: 'Entry line of the graph',
                    enter: () => this.enter(),
                    leave: (key) => this.step(key === 'ArrowUp' ? -1 : 1, i)
                })
        );
        this.heads = [0, 1].map(() => make('span', { className: 'nw-head' }));
        this.entry = make('div', { className: 'nw-entry' });
        this.fields.forEach((field, i) => this.entry.append(this.heads[i], field.el));
        this.controls.append(this.entry, this.says);
        for (const { kind = 'function', texts } of lines) this.put(kind, this.free(kind), texts);
        this.edit(this.lines[0]?.kind ?? 'function', this.lines[0]?.n ?? this.free('function'));
        this.off = this.doc.on('change', (name, from) => from !== this && this.follow(name));
        board.axes = () => axes(board);
        board.canvas.tabIndex = 0;
        board.canvas.addEventListener('keydown', (e) => this.press(e));
        const ways = (goals, time) =>
            goals.forEach((goal, i) =>
                this.glide(
                    'xy'[i],
                    () => board.centre[i],
                    (v) => (board.centre[i] = v),
                    goal,
                    time
                )
            );
        this.ways = ways;
        board.drag({
            move: (at, [dx, dy]) => {
                if (this.trace) return this.aim(board.at(...at)[0]);
                if (this.tool) return this.reach(at);
                board.centre[0] -= dx / board.scale;
                board.centre[1] += dy / board.rise;
                this.redraw();
            },
            tap: (at) => {
                if (this.trace) return this.aim(board.at(...at)[0]);
                if (!this.tool) return;
                this.reach(at);
                this.next();
            },
            fling: ([vx, vy]) =>
                !this.trace &&
                !this.tool &&
                ways([board.centre[0] - (vx * 180) / board.scale, board.centre[1] + (vy * 180) / board.rise], 180)
        });
        board.canvas.addEventListener('pointermove', (e) => {
            const box = board.canvas.getBoundingClientRect();
            if (this.tool) this.reach([e.clientX - box.left, e.clientY - box.top]);
        });
        board.canvas.addEventListener(
            'wheel',
            (e) => {
                if (!e.ctrlKey) return;
                e.preventDefault();
                this.zoom(e.deltaY > 0 ? 1.25 : 0.8);
            },
            { passive: false }
        );
        if (this.knobs.length) this.play();
    }

    get text() {
        return this.lines[0]?.texts[0];
    }

    line(kind, n) {
        return this.lines.find((line) => line.kind === kind && line.n === n);
    }

    /** The next name that neither the page nor the document uses. */
    free(kind) {
        const held = this.doc.held();
        for (let n = 1; ; n++) {
            const [head] = KINDS[kind].heads(n);
            if (!this.line(kind, n) && !(head && held.has(head))) return n;
        }
    }

    /** Draws an entry; throws its fault as text. */
    put(kind, n, texts) {
        this.doc.open();
        const entries = KINDS[kind].read(...texts.map(written));
        const old = this.line(kind, n);
        old?.entries.free();
        const line = old ?? { kind, n, colour: COLOURS[this.lines.length % COLOURS.length] };
        Object.assign(line, { texts, entries });
        if (!old) this.lines.push(line);
        for (const name of entries.letters()) {
            const value = this.doc.value(name);
            if (this.sliding.has(name)) continue;
            if (Number.isNaN(value)) this.sliding.add(name);
            else entries.set(entries.letters().indexOf(name), value);
        }
        KINDS[kind].heads(n).forEach((head, i) => head && this.doc.define(head, written(texts[i]), this));
        this.letters(this.ranges);
        this.tell();
        this.show();
        this.redraw();
    }

    /** A letter gets its value in every graph. */
    give(name, v) {
        for (const { entries } of this.lines) {
            const at = entries.letters().indexOf(name);
            if (at >= 0) entries.set(at, v);
        }
    }

    /** The document learns the values of the sliders. */
    tell() {
        for (const knob of this.knobs) this.doc.store(knob.name, digits(knob.get(), 6), this);
    }

    changed() {
        if (!this.moving && !this.following) this.tell();
    }

    rest() {
        this.knobs.forEach((knob) => knob.go());
    }

    /** A variable of the document has changed. */
    follow(name) {
        const value = this.doc.value(name);
        const knob = this.knobs.find((k) => k.name.toLowerCase() === name);
        if (knob && !Number.isNaN(value)) {
            // The slider stops where it is, and that is no new value
            this.following = true;
            this.board.used?.();
            this.following = false;
            const { at, range } = knob;
            this.ranges = {
                ...this.ranges,
                [knob.name]: [Math.min(range[0], value), Math.max(range[1], value), ...range.slice(2)]
            };
            this.values[knob.name] = value;
            this.letters(this.ranges);
            const now = this.knobs.find((k) => k.name === knob.name);
            now.put(at);
            this.glide(knob.name, () => now.at, now.put, value);
        } else if (!knob) this.give(name, value);
        const held = this.doc.held();
        for (const { kind, n, texts } of [...this.lines]) {
            const now = KINDS[kind].heads(n).map((head, i) => (head && held.get(head)) || texts[i]);
            const uses = texts.some((text) => text.toLowerCase().includes(`${name}(`));
            if (
                !uses &&
                now.every((text, i) => text === written(texts[i]) || !KINDS[kind].heads(n)[i].startsWith(name))
            )
                continue;
            try {
                this.put(kind, n, now);
                if (this.at.kind === kind && this.at.n === n) this.edit(kind, n);
            } catch {
                // The Calculator holds something without a graph: the drawing stays
            }
        }
        this.redraw();
    }

    /** The names of the graphs, in their colours. */
    show() {
        this.names.replaceChildren(
            ...this.lines.map((line) => {
                const button = make('button', { type: 'button', title: 'Edit' });
                button.style.color = shown(line.colour);
                KINDS[line.kind].heads(line.n).forEach((head, i) => {
                    const text = written(line.texts[i]);
                    button.append(maths(head ? `${head}=${text}` : text, this.win.size));
                });
                button.addEventListener('click', () => {
                    this.edit(line.kind, line.n);
                    this.focus();
                });
                return button;
            })
        );
        this.describe(`Graph of ${this.lines.map((line) => line.texts.join(', ')).join('; ')}`);
    }

    /** The entry line shows a graph or a free name. */
    edit(kind, n) {
        this.at = { kind, n };
        const heads = KINDS[kind].heads(n);
        const line = this.line(kind, n);
        this.fields.forEach((field, i) => {
            field.el.hidden = this.heads[i].hidden = i >= heads.length;
            if (i >= heads.length) return;
            this.heads[i].replaceChildren(...(heads[i] ? [maths(heads[i], this.win.size), '='] : []));
            this.heads[i].style.color = line ? shown(line.colour) : '';
            field.area.setAttribute('aria-label', heads[i] ? `${heads[i]}=` : 'Relation');
            field.text = line?.texts[i] ?? '';
        });
        this.says.textContent = '';
    }

    step(by, i) {
        const { kind, n } = this.at;
        if (kind === 'parametric' && i !== (by > 0 ? 1 : 0)) this.fields[i + by].area.focus({ preventScroll: true });
        else if (n + by >= 1 && n + by <= 99) this.edit(kind, n + by);
        return true;
    }

    enter() {
        const { kind, n } = this.at;
        const texts = this.fields.slice(0, KINDS[kind].heads(n).length).map((field) => field.text);
        const old = this.line(kind, n);
        if (texts.every((text) => !text)) {
            if (old) this.remove(old);
            return;
        }
        if (kind === 'parametric' && !texts[1]) {
            this.fields[1].area.focus({ preventScroll: true });
            return;
        }
        this.board.used?.();
        this.settle();
        try {
            this.put(kind, n, texts);
            // A new graph is ready: the line waits for the next one
            this.edit(kind, old ? n : this.free(kind));
        } catch (fault) {
            this.says.textContent = typeof fault === 'string' ? fault : 'This entry has no graph.';
        }
    }

    remove(line) {
        line.entries.free();
        this.lines = this.lines.filter((other) => other !== line);
        this.trace = this.tool = null;
        this.found = this.found.filter((f) => f.line !== line && f.other !== line);
        this.asks.value = this.point.value = '';
        this.letters(this.ranges);
        this.show();
        this.redraw();
    }

    draw(board, part) {
        const { ctx, width, height } = board;
        const quick = this.moving || this.glides.size > 0 || board.dragged;
        board.axes();
        if (this.lines[0]?.kind === 'relation' && this.knobs.length) this.map(board, part, quick);
        for (const { kind, entries, colour } of this.lines) {
            const paint = shown(colour);
            if (kind === 'function') board.curves(entries.graph(...board.window, Math.ceil(width)), paint, part);
            if (kind === 'relation')
                board.curves(entries.curves(...board.window, width, height, quick ? 5 : 3), paint, part);
            if (kind === 'parametric') board.curves(entries.path(TURN * part, 600), paint);
            if (kind === 'polar') board.curves(entries.turn(10 * TURN * Math.max(part, 0.001), 4000), paint, 1, 1.75);
        }
        for (const one of this.found) this.result(board, one);
        if (this.tool) this.bounds(board);
        if (this.trace) this.cross(board);
        if (!this.table.hidden) this.fill();
    }

    /** What Analyze Graph has found: it stays true while the graph changes. */
    result(board, { kind, line, other, lower, upper }) {
        const { ctx } = board;
        const f = (x) => line.entries.value(x);
        const write = (text, x, y) => {
            ctx.font = `14px ${board.font}`;
            ctx.textAlign = x > board.width * 0.7 ? 'right' : 'left';
            ctx.lineWidth = 4;
            ctx.strokeStyle = board.paper;
            ctx.fillStyle = board.ink;
            ctx.strokeText(text, x, y);
            ctx.fillText(text, x, y);
        };
        if (kind === 'Integral') {
            const steps = 200;
            const xs = Array.from({ length: steps + 1 }, (_, i) => lower + ((upper - lower) * i) / steps);
            ctx.beginPath();
            ctx.moveTo(...board.px(lower, 0));
            for (const x of xs) ctx.lineTo(...board.px(x, f(x)));
            ctx.lineTo(...board.px(upper, 0));
            ctx.globalAlpha = 0.2;
            ctx.fillStyle = board.ink;
            ctx.fill();
            ctx.globalAlpha = 1;
            // Simpson's rule on the steps of the area
            const sum = xs.reduce((all, x, i) => all + f(x) * (i % steps ? (i % 2 ? 4 : 2) : 1), 0);
            const [px, py] = board.px((lower + upper) / 2, 0);
            write(digits((sum * (upper - lower)) / steps / 3, 4).replace(/\.$/, ''), px, py + 34);
            return;
        }
        const x =
            kind === 'dy/dx' ? lower : line.entries.locate(FINDS.indexOf(kind), (other ?? line).entries, lower, upper);
        const y = f(x);
        if (Number.isNaN(y)) return;
        board.dot(x, y, 4.5, board.ink);
        const [px, py] = board.px(x, y);
        const near = (v) => digits(Math.abs(v) < board.half * 1e-9 ? 0 : v, 4).replace(/\.$/, '');
        const step = board.half * 1e-5;
        const text = kind === 'dy/dx' ? near((f(x + step) - f(x - step)) / (2 * step)) : `(${near(x)}, ${near(y)})`;
        write(text, px + (px > board.width * 0.7 ? -8 : 8), py + 20);
    }

    /** Analyze Graph asks for the graphs and the bounds, one after the other. */
    analyze(kind) {
        this.follows(false);
        const lines = this.lines.filter((line) => line.kind === 'function');
        const two = kind === 'Intersection';
        // With one function, or two for an intersection, there is nothing to choose
        const line = lines.length === (two ? 2 : 1) ? lines[0] : null;
        this.tool = { kind, line, other: line && two ? lines[1] : null, at: this.board.centre[0] };
        this.board.used?.();
        this.board.canvas.focus({ preventScroll: true });
        this.prompt();
    }

    prompt() {
        const { kind, line, other, lower } = this.tool;
        this.asks.value = !line
            ? 'graph?'
            : kind === 'Intersection' && !other
              ? '2nd graph?'
              : kind === 'dy/dx'
                ? 'position?'
                : lower === undefined
                  ? 'lower bound?'
                  : 'upper bound?';
        this.redraw();
    }

    /** The place under the pointer: its x, and the graph next to it. */
    reach([px, py]) {
        const [x] = this.board.at(px, py);
        const away = (line) => Math.abs(this.board.px(x, line.entries.value(x))[1] - py);
        const lines = this.lines.filter((line) => line.kind === 'function' && line !== this.tool.line);
        this.tool.at = x;
        this.tool.near = lines.sort((a, b) => (away(a) || 0) - (away(b) || 0))[0];
        this.redraw();
    }

    /** A click or Enter answers the question. */
    next() {
        const { tool } = this;
        const lines = this.lines.filter((line) => line.kind === 'function' && line !== tool.line);
        if (!tool.line) tool.line = tool.near ?? lines[0];
        else if (tool.kind === 'Intersection' && !tool.other) tool.other = tool.near ?? lines[0];
        else if (tool.lower === undefined && tool.kind !== 'dy/dx') tool.lower = tool.at;
        else {
            const [lower, upper] = [tool.lower ?? tool.at, tool.at].sort((a, b) => a - b);
            const one = { ...tool, lower, upper };
            const { kind, line, other } = one;
            const find = FINDS.indexOf(kind);
            this.tool = null;
            const none = find >= 0 && Number.isNaN(line.entries.locate(find, (other ?? line).entries, lower, upper));
            this.asks.value = none ? `No ${kind.toLowerCase()} found within the specified bounds` : '';
            if (!none) this.found.push(one);
            this.redraw();
            return;
        }
        this.prompt();
    }

    bounds(board) {
        const { ctx, height } = board;
        ctx.strokeStyle = board.ink;
        ctx.lineWidth = 1;
        ctx.setLineDash([2, 4]);
        ctx.beginPath();
        for (const x of [this.tool.lower, this.tool.at].filter((v) => v !== undefined)) {
            const [px] = board.px(x, 0);
            ctx.moveTo(px, 0);
            ctx.lineTo(px, height);
        }
        ctx.stroke();
        ctx.setLineDash([]);
    }

    /** The table beside the graph: whole x from −50 to 100, first seen from 0. */
    tabulate() {
        const { table } = this;
        table.hidden = !table.hidden;
        this.stage.parentElement.classList.toggle('tabled', !table.hidden);
        this.filled = '';
        if (table.hidden) return;
        this.fill();
        table.scrollTop = 50 * (table.querySelector('tbody tr')?.offsetHeight ?? 0);
    }

    fill() {
        const lines = this.lines.filter((line) => line.kind === 'function');
        const key = JSON.stringify([lines.map((l) => [l.n, l.texts, l.colour]), this.knobs.map((k) => k.at)]);
        if (key === this.filled) return;
        this.filled = key;
        const cells = this.table.querySelectorAll('td');
        const xs = Array.from({ length: 151 }, (_, i) => i - 50);
        const values = xs.flatMap((x) =>
            lines.map(({ entries }) => {
                const y = entries.value(x);
                return Number.isNaN(y) ? 'undef' : digits(y, 6);
            })
        );
        if (cells.length === values.length && this.columns === lines.map((l) => l.n).join()) {
            cells.forEach((cell, i) => (cell.textContent = values[i]));
            return;
        }
        this.columns = lines.map((l) => l.n).join();
        const head = lines.map((line) => {
            const th = make('th', {}, maths(`f${line.n}(x)`, 15));
            th.style.color = shown(line.colour);
            return th;
        });
        const rows = xs.map((x, i) =>
            make(
                'tr',
                {},
                make('th', { textContent: String(x).replace('-', '−') }),
                ...lines.map((_, j) => make('td', { textContent: values[i * lines.length + j] }))
            )
        );
        const { scrollTop } = this.table;
        this.table.replaceChildren(
            make(
                'table',
                {},
                make('thead', {}, make('tr', {}, make('th', { textContent: 'x' }), ...head)),
                make('tbody', {}, ...rows)
            )
        );
        this.table.scrollTop = scrollTop;
    }

    /** Window Settings, and the window that a zoom item needs. */
    show4([xmin, xmax, ymin, ymax]) {
        const { board } = this;
        const across = board.width / (xmax - xmin);
        const half = (board.scale * board.half) / across;
        this.view(half, [(xmin + xmax) / 2, (ymin + ymax) / 2], board.height / (ymax - ymin) / across);
    }

    async windowSettings() {
        const [xmin, xmax, ymin, ymax] = this.board.window.map((v) => digits(v, 4).replace(/\.$/, ''));
        const answer = await ask(this.win.el, 'Window Settings', {
            fields: [
                { label: 'XMin:', value: xmin },
                { label: 'XMax:', value: xmax },
                { label: 'YMin:', value: ymin },
                { label: 'YMax:', value: ymax }
            ]
        });
        if (!answer) return;
        const [a, b, c, d] = answer.map((text) => Number(text.replaceAll('−', '-') || NaN));
        if (a < b && c < d) this.show4([a, b, c, d]);
        else
            ask(this.win.el, 'Error', {
                text: 'Invalid value(s). Minimums must be smaller than maximums'
            });
    }

    zoomFit() {
        const [xmin, xmax] = this.board.window;
        const values = this.lines
            .filter((line) => line.kind === 'function')
            .flatMap(({ entries }) =>
                Array.from({ length: 200 }, (_, i) => entries.value(xmin + ((xmax - xmin) * i) / 199))
            )
            .filter(Number.isFinite);
        const [low, high] = [Math.min(...values), Math.max(...values)];
        const more = (high - low) * 0.05 || 1;
        this.show4([xmin, xmax, low - more, high + more]);
    }

    /** The trace point: a circle with a cross, and its place in words. */
    cross(board) {
        const { ctx } = board;
        const { line, x } = this.trace;
        const y = line.entries.value(x);
        this.point.style.color = ctx.strokeStyle = shown(line.colour);
        this.point.value = `f${line.n}: ( ${digits(x, 4)} , ${Number.isNaN(y) ? 'undef' : digits(y, 4)} )`;
        if (Number.isNaN(y)) return;
        const [px, py] = board.px(x, y);
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.arc(px, py, 6, 0, TURN);
        ctx.moveTo(px - 6, py - 6);
        ctx.lineTo(px + 6, py + 6);
        ctx.moveTo(px - 6, py + 6);
        ctx.lineTo(px + 6, py - 6);
        ctx.stroke();
    }

    follows(on) {
        const line = this.lines.find((l) => l.kind === 'function');
        this.trace = on && line ? { line, x: this.board.centre[0] } : null;
        this.point.value = '';
        if (this.trace) this.board.canvas.focus({ preventScroll: true });
        this.redraw();
    }

    aim(x) {
        this.glide(
            'trace',
            () => this.trace?.x ?? x,
            (v) => this.trace && (this.trace.x = v),
            x,
            30
        );
    }

    press(e) {
        if (this.tool) return this.answers(e);
        const { board } = this;
        const across = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
        const up = { ArrowDown: -1, ArrowUp: 1 }[e.key];
        if (this.trace && across)
            this.aim((this.glides.get('trace')?.goal ?? this.trace.x) + across * board.half * 0.03);
        else if (this.trace && up) {
            const all = this.lines.filter((l) => l.kind === 'function');
            this.trace.line = all.at((all.indexOf(this.trace.line) + up) % all.length);
            this.redraw();
        } else if (this.trace && e.key === 'Escape') this.follows(false);
        else if (across || up)
            this.ways(
                [across ?? 0, up ?? 0].map(
                    (by, i) => (this.glides.get('xy'[i])?.goal ?? board.centre[i]) + by * board.half * 0.2
                )
            );
        else if (e.key === '+' || e.key === '-') this.zoom(e.key === '+' ? 0.5 : 2);
        else return;
        e.preventDefault();
    }

    /** Keys while Analyze Graph asks: the arrows move the line, Enter answers, Escape ends. */
    answers(e) {
        const { tool, board } = this;
        const across = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
        if (across) tool.at += across * board.half * 0.03;
        else if (e.key === 'Enter') this.next();
        else if (e.key === 'Escape') {
            this.tool = null;
            this.asks.value = '';
        } else return;
        e.preventDefault();
        this.redraw();
    }

    zoom(by) {
        const now = Math.exp(this.glides.get('zoom')?.goal ?? Math.log(this.board.half));
        this.view(Math.min(Math.max(now * by, 0.01), 1e4));
    }

    view(half, centre, tall = centre ? 1 : (this.board.tall ?? 1)) {
        const { board } = this;
        this.glide(
            'tall',
            () => Math.log(board.tall ?? 1),
            (v) => (board.tall = Math.exp(v)),
            Math.log(tall)
        );
        this.glide(
            'zoom',
            () => Math.log(board.half),
            (v) => (board.half = Math.exp(v)),
            Math.log(half)
        );
        if (centre) this.ways(centre);
    }

    /** Another size of the letters. */
    fit() {
        this.show();
        this.edit(this.at.kind, this.at.n);
    }

    focus() {
        this.entry.hidden = false;
        this.fields[0].area.focus({ preventScroll: true });
    }

    end() {
        this.off();
        super.end();
    }

    get menus() {
        const add = (label, kind) => ({
            label,
            run: () => {
                this.edit(kind, this.free(kind));
                this.focus();
            }
        });
        const window = (label, run) => ({ label, run });
        const { board, entry } = this;
        const some = this.lines.some((l) => l.kind === 'function');
        return [
            {
                label: 'Actions',
                items: [
                    no('Pointer'),
                    no('Attributes'),
                    {
                        label: 'Delete all',
                        enabled: this.lines.length > 0,
                        run: () => [...this.lines].forEach((line) => this.remove(line))
                    },
                    {
                        label: 'Delete Results',
                        enabled: this.found.length > 0,
                        run: () => {
                            this.found = [];
                            this.redraw();
                        }
                    },
                    no('Text'),
                    no('Insert Slider')
                ]
            },
            {
                label: 'View',
                items: [
                    {
                        label: entry.hidden ? 'Show Entry Line' : 'Hide Entry Line',
                        run: () => (entry.hidden = !entry.hidden)
                    },
                    {
                        label: board.plain ? 'Show Axes' : 'Hide Axes',
                        run: () => {
                            board.plain = !board.plain;
                            this.redraw();
                        }
                    },
                    {
                        label: 'Grid',
                        items: ['No Grid', 'Dot Grid', 'Lined Grid'].map((label) => ({
                            label,
                            checked: (board.grid ?? 'No Grid') === label,
                            run: () => {
                                board.grid = label;
                                this.redraw();
                            }
                        }))
                    }
                ]
            },
            {
                label: 'Graph Entry/Edit',
                items: [
                    add('Function', 'function'),
                    add('Relation', 'relation'),
                    no('Equation Templates'),
                    add('Parametric', 'parametric'),
                    add('Polar', 'polar'),
                    no('Scatter Plot'),
                    no('Sequence'),
                    no('Diff Eq')
                ]
            },
            {
                label: 'Window / Zoom',
                items: [
                    window('Window Settings...', () => this.windowSettings()),
                    window('Zoom – In', () => this.zoom(0.5)),
                    window('Zoom – Out', () => this.zoom(2)),
                    window('Zoom – Standard', () => this.view(10, [0, 0])),
                    window('Zoom – User', () => this.view(this.home.half, this.home.centre)),
                    window('Zoom – Trig', () => this.view(TURN, [0, 0])),
                    { label: 'Zoom – Fit', enabled: some, run: () => this.zoomFit() }
                ]
            },
            {
                label: 'Trace',
                items: [
                    {
                        label: 'Graph Trace',
                        enabled: some,
                        checked: Boolean(this.trace),
                        run: () => this.follows(!this.trace)
                    },
                    no('Trace All'),
                    no('Trace Step...')
                ]
            },
            {
                label: 'Analyze Graph',
                enabled: some,
                items: ['Zero', 'Minimum', 'Maximum', 'Intersection', 'Inflection', 'dy/dx', 'Integral'].map(
                    (kind) => ({
                        label: kind,
                        enabled: kind !== 'Intersection' || this.lines.filter((l) => l.kind === 'function').length > 1,
                        run: () => this.analyze(kind)
                    })
                )
            },
            {
                label: 'Table',
                items: [
                    {
                        label: this.table.hidden ? 'Split-screen Table' : 'Remove Table',
                        enabled: some || !this.table.hidden,
                        run: () => this.tabulate()
                    }
                ]
            },
            no('Geometry'),
            no('Settings...')
        ];
    }

    undo(again) {
        const field = this.fields.find((f) => f === this.win.field) ?? this.fields[0];
        field.entry.undo(again);
        field.draw();
    }
}

/** Axes as in the program: ticks, the values of the first tick and of the ends, filled arrows. */
function axes(board) {
    if (board.plain) return;
    const { ctx, width, height, ink, paper } = board;
    const [xmin, xmax, ymin, ymax] = board.window;
    const [ox, oy] = board.px(0, 0).map((v) => Math.round(v) + 0.5);
    ctx.strokeStyle = ctx.fillStyle = ink;
    ctx.lineWidth = 1;
    ctx.beginPath();
    // A page of the program is so many of its own pixels wide
    const across = marks(xmin, xmax, width * 0.4);
    const up = marks(ymin, ymax, height * 0.4);
    if (board.grid === 'Lined Grid') {
        ctx.globalAlpha = 0.15;
        for (const v of across) {
            const x = Math.round(board.px(v, 0)[0]) + 0.5;
            ctx.moveTo(x, 0);
            ctx.lineTo(x, height);
        }
        for (const v of up) {
            const y = Math.round(board.px(0, v)[1]) + 0.5;
            ctx.moveTo(0, y);
            ctx.lineTo(width, y);
        }
        ctx.stroke();
        ctx.beginPath();
        ctx.globalAlpha = 1;
    } else if (board.grid === 'Dot Grid') {
        ctx.globalAlpha = 0.5;
        for (const v of across) for (const w of up) ctx.fillRect(...board.px(v, w).map((p) => p - 0.75), 1.5, 1.5);
        ctx.globalAlpha = 1;
    }
    ctx.moveTo(0, oy);
    ctx.lineTo(width, oy);
    ctx.moveTo(ox, 0);
    ctx.lineTo(ox, height);
    for (const v of across) {
        const x = Math.round(board.px(v, 0)[0]) + 0.5;
        ctx.moveTo(x, oy - 3.5);
        ctx.lineTo(x, oy + 3.5);
    }
    for (const v of up) {
        const y = Math.round(board.px(0, v)[1]) + 0.5;
        ctx.moveTo(ox - 3.5, y);
        ctx.lineTo(ox + 3.5, y);
    }
    ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(width, oy);
    ctx.lineTo(width - 10, oy - 4.5);
    ctx.lineTo(width - 10, oy + 4.5);
    ctx.moveTo(ox, 0);
    ctx.lineTo(ox - 4.5, 10);
    ctx.lineTo(ox + 4.5, 10);
    ctx.fill();
    ctx.font = `13px ${board.font}`;
    ctx.strokeStyle = paper;
    ctx.lineWidth = 4;
    const write = (side, text, x, y) => {
        ctx.textAlign = side;
        ctx.strokeText(text, x, y);
        ctx.fillText(text, x, y);
    };
    const row = Math.min(Math.max(oy + 17, 14), height - 6);
    const column = Math.min(Math.max(ox - 7, 40), width - 4);
    const [step, rise] = [across[1] - across[0], up[1] - up[0]];
    const [sx] = board.px(step, 0);
    const [, sy] = board.px(0, rise);
    if (sx > 60 && sx < width - 60) write('center', label(step), sx, row);
    if (sy > 40 && sy < height - 40) write('right', label(rise), column, sy + 4.5);
    const end = (v) => digits(v, 3).replace(/\.$/, '');
    write('left', end(xmin), 3, row);
    write('right', end(xmax), width - 3, row);
    write('right', end(ymax), column - 5, 13);
    write('right', end(ymin), column, height - 5);
    write('right', 'x', width - 4, oy - 9);
    write('left', 'y', ox + 9, 13);
}

/** A page with one of the drawings of the website: a surface or a field of slopes. */
class Drawing {
    constructor(win, place, { demo, menus }) {
        this.demo = DEMOS[demo](place);
        this.demo.play();
        this.menus = menus.map(no);
    }

    end() {
        this.demo.end();
    }

    focus() {}

    undo() {}
}

/** A page of ../app: `mount` gives its menus and its keys. */
class Mounted {
    constructor(win, place, { file, empty }) {
        this.sized = new ResizeObserver(() => this.page?.resize());
        this.ready = import(`../app/${file}.js`).then(({ mount }) => {
            this.page = mount(place, win.doc, empty);
            this.sized.observe(place);
        });
    }

    end() {
        this.sized.disconnect();
        this.page?.destroy();
    }

    get menus() {
        return this.page?.menus ?? [];
    }

    async focus() {
        await this.ready;
        this.page.focus();
    }

    /** A new math box of Notes. */
    async box() {
        await this.ready;
        this.page.box();
    }

    undo(again) {
        this.page?.[again ? 'redo' : 'undo']?.();
    }
}

/** A pane without an application: the list of what it can hold, with the number keys. */
class Empty {
    constructor(win, place) {
        this.run = (kind, state) => win.fill(this, kind, state);
        const can = win.apps(this.run);
        this.menus = can;
        this.list = make(
            'div',
            { className: 'nw-add' },
            ...can.map(({ label, enabled, run, items }, i) => {
                const more = items ? ' ▸' : '';
                const inside = [make('span', { textContent: '123456789A'[i] }), `Add ${label}${more}`];
                const go = (b) => (items ? win.under(b, win.python(this.run)) : run());
                return win.button(`Add ${label}`, inside, go, { disabled: enabled === false });
            })
        );
        place.append(this.list);
        place.addEventListener('keydown', (e) => {
            const b = this.list.children['123456789a'.indexOf(e.key.toLowerCase())];
            if (!b || b.disabled || e.ctrlKey || e.metaKey || e.altKey) return;
            // The key is not the first letter of the new entry
            e.preventDefault();
            b.click();
        });
    }

    focus() {
        this.list.querySelector('button').focus({ preventScroll: true });
    }

    undo() {}
}

const APPS = {
    empty: ['Empty pane', Empty],
    calculator: ['Calculator', Calculator],
    graphs: ['Graphs', Graphs],
    geometry: ['Geometry', Mounted],
    surface: ['3D Graphing', Drawing],
    slopes: ['Graphs', Drawing],
    sheet: ['Lists & Spreadsheet', Mounted],
    statistics: ['Data & Statistics', Mounted],
    notes: ['Notes', Mounted],
    python: ['Python', Mounted]
};

/** The pages of ../app as they are when they come new into the document. */
const FRESH = {
    geometry: { file: 'geometry', empty: true },
    sheet: { file: 'spreadsheet', empty: true },
    statistics: { file: 'statistics', empty: true },
    notes: { file: 'notes', empty: true }
};

/** The applications that ask the algebra engine: it loads when somebody uses one of them. */
const ALGEBRA = ['calculator', 'graphs', 'sheet', 'notes'];

/** The layouts of a page in the program's order, and how many panes each has. */
const LAYOUTS = [
    ['Full Page', 1],
    ['Left and Right', 2],
    ['Top and Bottom', 2],
    ['Wide Top, Two Below', 3],
    ['Two Above, Wide Bottom', 3],
    ['Two Left, Tall Right', 3],
    ['Tall Left, Two Right', 3],
    ['Four Panes', 4]
];

/** The layout after an application has gone: by the layout before and by its pane. */
const AFTER = { 3: [1, 2, 2], 4: [2, 2, 1], 5: [1, 2, 1], 6: [2, 1, 1], 7: [3, 3, 4, 4] };

const GRAPH_MENUS = [
    'Actions',
    'View',
    'Graph Entry/Edit',
    'Window / Zoom',
    'Trace',
    'Analyze Graph',
    'Table',
    'Geometry',
    'Settings...'
];
const SURFACE_MENUS = ['Actions', 'View', '3D Graph Entry/Edit', 'Range / Zoom', 'Trace', 'Settings...'];

/** The document that stands open. A page has a name, its picture for the page sorter and its applications. */
// No name here may be one that people type first, such as a, b, c, k, n or t: it would have a value then
const PAGES = [
    {
        name: 'Roots and waves',
        still: 'waves',
        apps: [
            [
                'calculator',
                {
                    // Answers of the program, which stand there before the exact algebra loads
                    ready: [
                        ['solve(x^2-x=1,x)', 'x=(1-√(5))/2 or x=(√(5)+1)/2'],
                        ['factor(x^6-1)', '(x-1)*(x+1)*(x^2-x+1)*(x^2+x+1)'],
                        ['∫(1/(1+x^2),x,0,1)', 'π/4'],
                        ['√(72)', '6*√(2)']
                    ]
                }
            ],
            [
                'graphs',
                {
                    lines: [{ texts: ['ω*sin(x)+sin(ω*x)'] }],
                    half: 10.5,
                    centre: [3.5, 0],
                    letters: { ω: [0, 4, 0.1, 1.6, 20] }
                }
            ]
        ]
    },
    {
        name: 'Level curves',
        still: 'level',
        apps: [
            [
                'graphs',
                {
                    lines: [{ kind: 'relation', texts: ['x*sin(x)-y*sin(y)=λ'] }],
                    half: 16,
                    letters: { λ: [-12, 12, 0.1, 0, 60, [-9, -3, 3, 9]] }
                }
            ]
        ]
    },
    { name: 'Conics from folds', still: 'folds', apps: [['geometry', { file: 'geometry' }]] },
    { name: 'Möbius strip', still: 'strip', apps: [['surface', { demo: 'strip', menus: SURFACE_MENUS }]] },
    { name: 'Van der Pol equation', still: 'field', apps: [['slopes', { demo: 'field', menus: GRAPH_MENUS }]] },
    {
        name: 'Rose',
        still: 'rose',
        apps: [
            [
                'graphs',
                { lines: [{ kind: 'polar', texts: ['6*cos(κ*θ)'] }], half: 10, letters: { κ: [1, 5, 0.1, 2.4, 60] } }
            ]
        ]
    },
    { name: 'Pendulum', still: 'sheet', apps: [['sheet', { file: 'spreadsheet' }]] },
    { name: 'Period of a pendulum', still: 'plot', apps: [['statistics', { file: 'statistics' }]] },
    { name: 'Text and mathematics', still: 'notes', apps: [['notes', { file: 'notes' }]] },
    { name: 'Python programs', still: 'python', apps: [['python', { file: 'python' }]] }
];

const SIZE = 17;

class Program {
    constructor(place) {
        this.zoom = 100;
        this.busy = new Set();
        this.files = [this.mathematics()];
        this.file = this.files[0];
        this.pages = this.file.pages;
        this.untitled = 0;
        const { button } = this;
        const off = { disabled: true };
        const under = (b, items) => this.under(b, items);
        this.menubar = make(
            'div',
            { className: 'nw-menubar' },
            ...['File', 'Edit', 'View', 'Insert', 'Tools', 'Window', 'Help'].map((name) => {
                const b = button(name, name, () => under(b, this[name]()));
                b.removeAttribute('title');
                b.setAttribute('aria-haspopup', 'menu');
                return b;
            })
        );
        this.menubar.setAttribute('role', 'group');
        this.menubar.setAttribute('aria-label', 'Menu bar');
        const gap = () => make('hr');
        this.tools = make(
            'div',
            { className: 'nw-tools' },
            button('New document', icon('document-new'), () => this.newDocument()),
            button('Opens a document', icon('document-open'), null, off),
            button('Saves a document', icon('document-save'), null, off),
            gap(),
            button('Undo', icon('undo'), () => this.app.undo(false)),
            button('Redo', icon('redo'), () => this.app.undo(true)),
            gap(),
            button('Insert', [icon('insert'), 'Insert'], (b) => under(b, this.Insert())),
            button('Opens Variables menu', 'var', (b) => under(b, this.variables())),
            button('Page Layout', icon('page-layout'), (b) => under(b, this.layouts())),
            gap(),
            button('Take Screen Capture', icon('camera'), null, off),
            button('Select document preview.', [icon('handheld'), 'Document Preview'], null, {
                ...off,
                className: 'nw-preview'
            })
        );
        this.tools.setAttribute('role', 'toolbar');
        this.tools.setAttribute('aria-label', 'Toolbar');
        this.back = button('Go to previous page', icon('previous'), () => this.show(this.at - 1));
        this.on = button('Go to next page', icon('next'), () => this.show(this.at + 1));
        this.place = make('output');
        this.title = make('span', { className: 'nw-title' });
        this.angles = button('Angle', '', (b) => under(b, this.angleMenu()));
        const wrench = button('Document Tools', icon('tools'), (b) => under(b, this.app.menus), {
            className: 'nw-wrench'
        });
        const bar = make(
            'div',
            { className: 'nw-bar' },
            this.back,
            this.place,
            this.on,
            this.title,
            wrench,
            this.angles
        );
        this.sheet = make('div', { className: 'nw-paper' });
        // A document that nobody has touched closes without a question
        for (const event of ['pointerdown', 'keydown', 'input'])
            this.sheet.addEventListener(event, () => (this.file.touched = true), true);
        this.tabs = make('div', { className: 'nw-tabs' });
        this.tabs.setAttribute('role', 'group');
        this.tabs.setAttribute('aria-label', 'Documents');
        this.pane = make('div', { className: 'nw-pane' });
        this.sides = [
            ['Document Tools', 'tools', () => this.toolPane()],
            ['Page Sorter', 'page-sorter', () => this.sorter()],
            ['Keypad', 'keypad', () => keypad(this)],
            ['Utilities', 'utilities', () => utilities(this)],
            ['Content Explorer', 'explorer']
        ].map(([name, mark, fill]) => {
            const b = button(name, icon(mark), () => this.toolbox(name), { disabled: !fill });
            return { name, fill, button: b };
        });
        const side = make(
            'div',
            { className: 'nw-side' },
            make('p', { textContent: 'Documents Toolbox' }),
            make('div', { className: 'nw-sides' }, ...this.sides.map((s) => s.button)),
            this.pane
        );
        this.bar = make('progress', { max: 1, value: 0, hidden: true });
        this.bar.setAttribute('aria-label', 'The exact algebra loads');
        this.stop = button('Break (Escape)', 'Break', () => this.doc.break(), { hidden: true });
        this.where = make('span');
        this.unit = button('Angle', '', (b) => under(b, this.angleMenu()));
        this.scale = make('output');
        const status = make(
            'div',
            { className: 'nw-status' },
            make('span', { className: 'nw-first' }, 'Handheld: Nothing Connected'),
            make('span', { className: 'nw-busy' }, this.bar, this.stop),
            make('span', { className: 'nw-wide', textContent: 'Page Size: Computer' }),
            this.where,
            button('Settings', 'Settings', (b) => under(b, this.settingsMenu())),
            this.unit,
            make(
                'span',
                { className: 'nw-zoom' },
                'Zoom: ',
                this.scale,
                button('Zoom Out', icon('zoom-out'), () => this.resize(this.zoom - 25)),
                button('Zoom In', icon('zoom-in'), () => this.resize(this.zoom + 25))
            )
        );
        this.el = make(
            'div',
            { className: 'nw' },
            this.menubar,
            this.tools,
            make(
                'div',
                { className: 'nw-body' },
                side,
                make('div', { className: 'nw-work' }, bar, this.sheet, this.tabs)
            ),
            status,
            this.keyRow()
        );
        this.el.setAttribute('role', 'group');
        this.el.setAttribute('aria-label', 'Nspire Desktop');
        // The exact algebra comes when somebody uses the window
        const use = () => {
            this.el.classList.add('awake');
            this.wake(this.files[0].pages[0].doc);
            import('../app/python.js').then((programs) => (this.programs = programs));
        };
        for (const event of ['pointerdown', 'keydown'])
            this.el.addEventListener(event, use, { once: true, capture: true });
        this.el.addEventListener('keydown', (e) => e.key === 'Escape' && !this.stop.hidden && this.doc.break());
        this.el.addEventListener('focusout', (e) => {
            if (!e.relatedTarget?.closest('.nw-field')) this.el.classList.remove('typing');
        });
        place.replaceChildren(this.el);
        this.turn('Radian');
        this.toolbox('Page Sorter');
        this.show(0);
        this.resize(100);
        this.label();
    }

    // The documents

    /** The document that the window opens with. */
    mathematics() {
        const doc = this.problem();
        return { name: 'Mathematics', pages: PAGES.map((page) => ({ ...page, doc })), at: 0 };
    }

    /** The columns of its sheet are variables on all pages, also before the page with it was open. */
    wake(doc) {
        doc.sheet ??= import('../app/spreadsheet.js').then(({ sheetOf }) => sheetOf(doc));
    }

    newDocument() {
        const pages = [{ apps: [['empty']], doc: this.problem(this.doc) }];
        this.open({ name: `Document${++this.untitled}`, pages, at: 0 });
        this.app.focus();
    }

    recent() {
        this.open(this.files.find(({ name }) => name === 'Mathematics') ?? this.mathematics());
        this.wake(this.pages[0].doc);
    }

    open(file) {
        if (!this.files.includes(file)) this.files.push(file);
        this.file.at = this.at;
        this.file = file;
        this.pages = file.pages;
        this.at = undefined;
        this.show(file.at);
        this.label();
    }

    async closeDocument(file) {
        if (file.touched) {
            const text = `Close ${file.name}? This page does not save documents.`;
            if (!(await ask(this.el, 'Close', { text, agree: true }))) return;
        }
        const at = this.files.indexOf(file);
        if (at < 0) return;
        // shortcut: the window always has a document; the program can stand without one
        if (this.files.length === 1) this.newDocument();
        else if (file === this.file) this.open(this.files[at + 1] ?? this.files[at - 1]);
        this.files.splice(at, 1);
        for (const { made } of file.pages) for (const { app } of made ?? []) app.end?.();
        this.label();
    }

    /** The tabs of the documents. */
    label() {
        this.el.classList.toggle('nw-many', this.files.length > 1);
        this.tabs.replaceChildren(
            make('span', { className: 'nw-off', textContent: 'Handheld' }),
            ...this.files.map((file) => {
                const name = this.button(file.name, [icon('document'), file.name], () => this.open(file));
                if (file === this.file) name.setAttribute('aria-current', 'true');
                const close = this.button(`Close ${file.name}`, '×', () => this.closeDocument(file));
                return make('span', { className: file === this.file ? 'nw-tab' : '' }, name, close);
            })
        );
        const { offsetLeft, offsetWidth } = this.tabs.querySelector('.nw-tab');
        this.tabs.scrollLeft = offsetLeft + offsetWidth - this.tabs.offsetLeft - this.tabs.clientWidth;
    }

    /** A menu under a button. */
    under(b, items) {
        const { left, bottom } = b.getBoundingClientRect();
        const menu = popup(this.el, left, bottom, items);
        // The menu stands still in the view: it closes when the window goes away under it
        const from = scrollY;
        const away = new AbortController();
        const leave = () => {
            if (menu.isConnected && Math.abs(scrollY - from) < 60) return;
            if (menu.isConnected) menu.hidePopover();
            away.abort();
        };
        addEventListener('scroll', leave, { passive: true, signal: away.signal });
    }

    /** A button of the window. The entry line keeps the focus. */
    button(name, inside, run, more = {}) {
        const b = make('button', { type: 'button', title: name, ...more }, ...[inside].flat());
        b.setAttribute('aria-label', name);
        b.addEventListener('click', () => run?.(b));
        b.addEventListener('pointerdown', (e) => e.preventDefault());
        return b;
    }

    get size() {
        return (SIZE * this.zoom) / 100;
    }

    /** The entry line that has the focus. */
    used(field) {
        this.field = field;
        this.el.classList.add('typing');
        const made = this.pages[this.at]?.made?.find((a) => a.app === field.owner);
        if (made) this.choose(made);
    }

    /** The application that has the blue frame. */
    choose(made) {
        if (this.app === made.app) return;
        for (const other of this.pages[this.at].made) other.el.classList.toggle('now', other === made);
        this.app = made.app;
        this.kind = made.kind;
        if (this.shown === 'Document Tools') this.toolbox(this.shown);
        this.pane.firstElementChild?.refresh?.();
    }

    /** The problem of the page. */
    get doc() {
        return (this.pages[this.at] ?? this.pages[0]).doc;
    }

    problems() {
        return [...new Set(this.pages.map(({ doc }) => doc))];
    }

    /** A new problem with the settings of the document. */
    problem({ angle, display, mode } = new Doc()) {
        const doc = Object.assign(new Doc(), { angle, display, mode });
        doc.onprogress = (part) => {
            this.bar.hidden = part >= 1;
            this.bar.value = part;
        };
        doc.onbusy = (waits) => {
            this.busy[waits ? 'add' : 'delete'](doc);
            clearTimeout(this.long);
            this.stop.hidden = true;
            // Only for an entry that takes a while
            if (this.busy.size) this.long = setTimeout(() => (this.stop.hidden = !doc.ready), 400);
        };
        return doc;
    }

    /** The number of a page: that of its problem, then its own in the problem. */
    number(at) {
        const { doc } = this.pages[at];
        return `${this.problems().indexOf(doc) + 1}.${at - this.pages.findIndex((page) => page.doc === doc) + 1}`;
    }

    /** Shows a page; `app` is the application that gets the frame. */
    show(at, app) {
        const page = this.pages[at];
        if (!page) return;
        const by = Math.sign(at - (this.at ?? at));
        this.at = at;
        page.el ??= make('div');
        if (page.el.parentElement !== this.sheet) this.sheet.replaceChildren(page.el);
        if (!page.made) {
            page.made = [];
            for (const [kind, state] of page.apps) this.host(page, kind, state);
            page.layout = page.made.length - 1;
        }
        page.el.className = `nw-page nw-l${page.layout}`;
        this.app = this.field = null;
        this.choose(page.made.find((made) => made.app === app) ?? page.made[0]);
        this.back.disabled = at === 0;
        this.on.disabled = at === this.pages.length - 1;
        this.place.value = this.where.textContent = this.number(at);
        this.title.textContent = this.named(page);
        if (this.shown === 'Page Sorter') this.toolbox(this.shown);
        if (by && !calm.matches)
            page.el.animate({ opacity: [0, 1], transform: [`translateX(${by * 24}px)`, 'none'] }, SOFT);
    }

    /** Puts an application into a pane of a page, the last one or the one at `at`. */
    host(page, kind, state, at = page.made.length) {
        const [name, App] = APPS[kind];
        const el = make('div', { className: `nw-app nw-${kind}` });
        el.setAttribute('role', 'group');
        el.setAttribute('aria-label', name);
        page.el.insertBefore(el, page.made[at]?.el ?? null);
        const made = { kind, el, app: new App(this, el, state ?? FRESH[kind] ?? {}) };
        made.app.ready?.then(() => this.shown === 'Document Tools' && this.toolbox(this.shown));
        el.addEventListener('pointerdown', () => this.choose(made), true);
        // The menus of Python change with the pane that has the focus
        el.addEventListener('focusin', () => {
            this.choose(made);
            if (ALGEBRA.includes(kind)) this.doc.load();
            const now = made.app.menus.map(({ label }) => label).join();
            if (this.shown === 'Document Tools' && now !== this.listed) this.toolbox(this.shown);
        });
        page.made.splice(at, 0, made);
        return made;
    }

    /** Takes a pane away with its application. */
    close(page, made) {
        page.made.splice(page.made.indexOf(made), 1);
        made.app.end?.();
        made.el.remove();
    }

    /** A page that came new has the names of its applications. */
    named(page) {
        const kinds = (page.made ?? page.apps.map(([kind]) => ({ kind }))).map(({ kind }) => kind);
        return page.name ?? kinds.map((kind) => APPS[kind][0]).join(', ');
    }

    insert(kind, state) {
        this.pages.splice(this.at + 1, 0, { apps: [[kind, state]], doc: this.doc });
        this.show(this.at + 1);
        this.app.focus();
    }

    /** A new problem comes after the one that is open, with an empty page. */
    insertProblem() {
        const at = this.pages.findLastIndex(({ doc }) => doc === this.doc) + 1;
        this.pages.splice(at, 0, { apps: [['empty']], doc: this.problem(this.doc) });
        this.show(at);
        this.app.focus();
    }

    remove() {
        const [page] = this.pages.splice(this.at, 1);
        for (const { app } of page.made) app.end?.();
        const at = Math.min(this.at, this.pages.length - 1);
        this.at = undefined;
        this.show(at);
    }

    // The layout of the page

    /** The page has changed: its picture of before is not its picture now. */
    laid(app) {
        delete this.pages[this.at].still;
        this.show(this.at, app);
    }

    fill(empty, kind, state) {
        const page = this.pages[this.at];
        const at = page.made.findIndex(({ app }) => app === empty);
        const { app } = this.host(page, kind, state, at);
        this.close(page, page.made[at + 1]);
        this.laid(app);
        app.focus();
    }

    layouts() {
        const { made, layout } = this.pages[this.at];
        const needs = made.filter(({ kind }) => kind !== 'empty').length;
        return LAYOUTS.map(([label, panes], i) => ({
            label,
            checked: i === layout,
            enabled: i !== layout && needs <= panes,
            run: () => {
                const page = this.pages[this.at];
                while (made.length > panes)
                    this.close(
                        page,
                        made.findLast(({ kind }) => kind === 'empty')
                    );
                while (made.length < panes) this.host(page, 'empty');
                page.layout = i;
                this.laid(this.app);
            }
        }));
    }

    /** Edit ▸ Page Layout. */
    layoutMenu() {
        const page = this.pages[this.at];
        const { made } = page;
        const next = this.pages[this.at + 1];
        const now = made.findIndex(({ app }) => app === this.app);
        return [
            { label: 'Select Layout', items: this.layouts() },
            '-',
            no('Select Application'),
            {
                label: 'Swap Application',
                enabled: made.length > 1,
                run: () => {
                    const to = (now + 1) % made.length;
                    [made[now], made[to]] = [made[to], made[now]];
                    page.el.append(...made.map(({ el }) => el));
                    for (const { app } of made) if (app instanceof Calculator) app.last();
                    this.laid(this.app);
                }
            },
            {
                label: 'Delete Application',
                run: () => {
                    this.close(page, made[now]);
                    if (!made.length) this.host(page, 'empty');
                    page.layout = AFTER[page.layout]?.[now] ?? 0;
                    this.laid();
                }
            },
            { label: 'Delete Page', enabled: this.pages.length > 1, run: () => this.remove() },
            '-',
            {
                label: 'Group',
                enabled: next?.doc === page.doc && made.length + (next.made ?? next.apps).length <= 4,
                run: () => {
                    // The next page makes its applications when it is shown
                    this.show(this.at + 1);
                    this.pages.splice(this.at, 1);
                    made.push(...next.made);
                    page.el.append(...next.made.map(({ el }) => el));
                    page.layout = [0, 1, 6, 7][made.length - 1];
                    this.at = undefined;
                    this.show(this.pages.indexOf(page));
                    this.laid();
                }
            },
            {
                label: 'Ungroup',
                enabled: made.length > 1,
                run: () => {
                    const rest = made.splice(1).map((one) => ({
                        el: make('div', {}, one.el),
                        made: [one],
                        layout: 0,
                        doc: page.doc
                    }));
                    page.layout = 0;
                    this.pages.splice(this.at + 1, 0, ...rest);
                    this.laid();
                }
            }
        ];
    }

    turn(angle) {
        for (const doc of this.problems()) doc.angle = angle;
        this.angles.textContent = this.unit.textContent = { Radian: 'RAD', Degree: 'DEG', Gradian: 'GRAD' }[angle];
    }

    resize(zoom) {
        this.zoom = Math.min(Math.max(zoom, 75), 250);
        this.scale.value = `${this.zoom}%`;
        this.el.style.setProperty('--size', `${this.size}px`);
        for (const { app } of this.pages.flatMap((page) => page.made ?? [])) app.fit?.();
    }

    // The toolbox at the left

    toolbox(name) {
        this.shown = name;
        for (const side of this.sides) side.button.setAttribute('aria-pressed', side.name === name);
        this.pane.replaceChildren(...this.sides.find((side) => side.name === name).fill());
        const now = this.pane.querySelector('[aria-current]');
        if (now)
            this.pane.scrollTop = now.offsetTop - this.pane.offsetTop - (this.pane.clientHeight - now.offsetHeight) / 2;
    }

    sorter() {
        const list = this.pages.map((page, i) => {
            const picture = make('span', { className: `nw-small nw-l${page.still ? 0 : (page.layout ?? 0)}` });
            if (page.still) {
                const dark = make('source', { srcset: `/images/stage/${page.still}-dark.webp` });
                dark.media = '(prefers-color-scheme: dark)';
                const light = make('img', { src: `/images/stage/${page.still}-light.webp`, alt: '' });
                picture.append(make('picture', {}, dark, light));
            } else picture.append(...page.made.map(({ kind }) => make('span', { textContent: APPS[kind][0] })));
            const b = this.button(
                `Page ${this.number(i)}, ${this.named(page)}`,
                [make('b', { textContent: this.number(i) }), picture],
                () => this.show(i)
            );
            b.title = this.named(page);
            if (i === this.at) b.setAttribute('aria-current', 'page');
            return b;
        });
        return this.problems().flatMap((doc, i) => [
            make('p', { textContent: `Problem ${i + 1}` }),
            make('div', { className: 'nw-sorter' }, ...list.filter((_, at) => this.pages[at].doc === doc))
        ]);
    }

    toolPane() {
        const { app } = this;
        const all = make('div', { className: 'nw-toollist' });
        // What an item says and can do is read when its group opens, and again after each use
        const list = (home, path) => {
            const items = path.reduce((menu, label) => menu.find((i) => i.label === label)?.items ?? [], app.menus);
            home.replaceChildren(
                ...items.map((item) => {
                    if (item === '-') return make('hr');
                    const disabled = typeof item.enabled === 'function' ? !item.enabled() : item.enabled === false;
                    const inner = item.items && make('div', { hidden: true });
                    const b = this.button(
                        item.label,
                        item.label,
                        async () => {
                            if (!inner) {
                                await item.run();
                                if (home.isConnected && path.length) list(home, path);
                                return;
                            }
                            inner.hidden = !inner.hidden;
                            b.setAttribute('aria-expanded', !inner.hidden);
                            if (!inner.hidden) list(inner, [...path, item.label]);
                        },
                        { disabled }
                    );
                    b.removeAttribute('title');
                    if (item.checked !== undefined) b.setAttribute('aria-pressed', item.checked);
                    if (!inner) return b;
                    b.className = 'nw-more';
                    b.setAttribute('aria-expanded', false);
                    return make('div', {}, b, inner);
                })
            );
        };
        list(all, []);
        this.listed = app.menus.map(({ label }) => label).join();
        return [all];
    }

    /** The entry line that a menu writes into. */
    get line() {
        return this.field ?? this.app.field ?? this.app.fields?.[0];
    }

    /** Whether the page takes text. */
    get takes() {
        return Boolean(this.line) || ['notes', 'python', 'sheet'].includes(this.kind);
    }

    /** The element with the caret, when it is a text of the page. */
    get typed() {
        const at = document.activeElement;
        return this.sheet.contains(at) && at.matches('input:not([type=range]), textarea, [contenteditable=true]')
            ? at
            : null;
    }

    /** The page has the keyboard, not the toolbox; for a `text` one of its fields has it, or a cell. */
    async enter(text) {
        if (this.line) this.line.area.focus({ preventScroll: true });
        else if (text && this.kind !== 'sheet' ? !this.typed : !this.sheet.contains(document.activeElement))
            await this.app.focus?.();
    }

    /**
     * Text at the caret (`▮` in it: where the caret goes then): in the program's editor, or in the page's own field.
     * Notes gets a math box for it, unless the text is `plain`.
     */
    async put(text, plain) {
        if (this.line) return this.line.change((entry) => entry.menu(text));
        await this.enter(true);
        if (this.kind === 'notes' && !plain && !document.activeElement.matches('input')) await this.app.box();
        const [before, after = ''] = glyphs(text.replace(/^Ans (?=_)/, '')).split('▮');
        let rest = before + after;
        // A cell opens with the first character
        if (!this.typed) {
            await this.press(rest[0]);
            rest = rest.slice(1);
        }
        if (rest) document.execCommand('insertText', false, rest);
        for (let i = 0; i < after.length; i++) await this.press('ArrowLeft');
    }

    /** A key of the keypad: what the page does with it, else what a browser does. */
    async press(key, shiftKey = false, ctrlKey = false) {
        await this.enter();
        const at = document.activeElement;
        const free = at.dispatchEvent(
            new KeyboardEvent('keydown', { key, shiftKey, ctrlKey, bubbles: true, cancelable: true })
        );
        const { typed } = this;
        if (!free || !typed || this.line) return;
        const by = { ArrowLeft: -1, ArrowRight: 1 }[key];
        if (key === 'Backspace') document.execCommand('delete');
        else if (key === 'Enter' && typed.nodeName !== 'INPUT') document.execCommand('insertLineBreak');
        else if (typed.isContentEditable && by) getSelection().modify('move', by < 0 ? 'left' : 'right', 'character');
        else if (by) typed.setSelectionRange(...Array(2).fill(Math.max(0, typed.selectionStart + by)));
    }

    /** The marked text; to `cut` it, it must not be an answer. */
    selection(cut) {
        if (this.line) return cut ? this.line.entry.copy() : this.line.selected;
        const { typed } = this;
        if (typed?.value !== undefined) return typed.value.slice(typed.selectionStart, typed.selectionEnd);
        if (this.kind === 'sheet') return 'the cells';
        return typed ? String(getSelection()) : '';
    }

    /** Cut, Copy and Paste of the menu do what the keys do: the pages get the same event. */
    async clip(what) {
        await this.enter();
        const at = document.activeElement;
        const data = new DataTransfer();
        const free = () =>
            at.dispatchEvent(
                Object.assign(new Event(what, { bubbles: true, cancelable: true }), { clipboardData: data })
            );
        if (what === 'paste') {
            const text = (await navigator.clipboard?.readText?.().catch(() => '')) || this.copied;
            if (!text) return ask(this.el, 'Paste', { text: 'The clipboard has no text for this page.' });
            data.setData('text/plain', text);
            if (this.line) this.line.paste(text.trim());
            else if (free()) document.execCommand('insertText', false, text);
            return;
        }
        let text = this.selection(what === 'cut');
        if (!free()) text = data.getData('text/plain');
        else if (what === 'cut') document.execCommand('delete');
        if (!text) return;
        this.copied = text;
        await navigator.clipboard?.writeText(text).catch(() => {});
    }

    utility(name) {
        this.section = name;
        this.toolbox('Utilities');
    }

    /** The keys of mathematics, which a touch keyboard hides. */
    keyRow() {
        const row = make('div', { className: 'nw-keys' });
        const key = (name, text, run) => row.append(this.button(name, text, () => this.field && run(this.field)));
        const press = (name) => (line) => line.key(new KeyboardEvent('keydown', { key: name }));
        key('Left', '←', press('ArrowLeft'));
        key('Right', '→', press('ArrowRight'));
        key('Up', '↑', press('ArrowUp'));
        key('Exponent', 'xⁿ', (line) => line.insert('^'));
        key('Fraction', 'a/b', (line) => line.insert('/'));
        key('Square root', '√', (line) => {
            line.entry.template(2);
            line.draw();
        });
        for (const text of ['(', ')', '=', ':=', ',', 'π', '*', '+', '-']) key(text, text, (line) => line.insert(text));
        key('Enter', 'enter', press('Enter'));
        return row;
    }

    // The menus

    File() {
        return [
            { label: 'New TI-Nspire Document', run: () => this.newDocument() },
            no('Open Document...'),
            { label: 'Close', run: () => this.closeDocument(this.file) },
            '-',
            no('Save Document'),
            no('Save As...'),
            no('Save to Handheld...'),
            '-',
            no('Print...'),
            '-',
            { label: 'Settings', items: this.settingsMenu() },
            { label: 'Recent Documents', items: [{ label: 'Mathematics', run: () => this.recent() }] }
        ];
    }

    Edit() {
        return [
            { label: 'Undo', run: () => this.app.undo(false) },
            { label: 'Redo', run: () => this.app.undo(true) },
            '-',
            { label: 'Cut', run: () => this.clip('cut'), enabled: Boolean(this.selection(true)) },
            { label: 'Copy', run: () => this.clip('copy'), enabled: Boolean(this.selection()) },
            { label: 'Paste', run: () => this.clip('paste'), enabled: this.takes },
            '-',
            { label: 'Page Layout', items: this.layoutMenu() }
        ];
    }

    View() {
        return [
            no('Document Preview'),
            {
                label: 'Zoom',
                items: [75, 100, 125, 150, 200, 250].map((zoom) => ({
                    label: `${zoom}%`,
                    checked: zoom === this.zoom,
                    run: () => this.resize(zoom)
                }))
            },
            '-',
            { label: 'Previous Page', enabled: this.at > 0, run: () => this.show(this.at - 1) },
            { label: 'Next Page', enabled: this.at < this.pages.length - 1, run: () => this.show(this.at + 1) }
        ];
    }

    /** The applications of the program in its order; those that are not here yet are grey. */
    apps(run) {
        const here = ['calculator', 'graphs', 'geometry', 'sheet', 'statistics', 'notes'];
        return [
            ...here.map((kind) => ({ label: APPS[kind][0], run: () => run(kind) })),
            ...['Vernier DataQuest', 'Widget', 'Program Editor'].map(no),
            { label: 'Python', items: this.python(run) }
        ];
    }

    python(run) {
        const open = (name) => run('python', { file: 'python', empty: name });
        const names = this.programs ? Object.keys(this.programs.programsOf(this.doc)) : [];
        return [
            {
                label: 'New...',
                run: async () => {
                    const { create } = await import('../app/python.js');
                    const name = await create(this.el, this.doc);
                    if (name) open(name);
                }
            },
            {
                label: 'Open...',
                enabled: names.length > 0,
                items: names.map((name) => ({ label: `${name}.py`, run: () => open(name) }))
            },
            { label: 'Shell', run: () => open('') }
        ];
    }

    Insert() {
        const all = this.apps((kind, state) => this.insert(kind, state));
        return [
            { label: 'Problem', run: () => this.insertProblem() },
            ...all.slice(0, 8),
            '-',
            no('Image...'),
            all[8],
            no('Script Editor'),
            all[9]
        ];
    }

    Tools() {
        return [
            no('Screen Capture'),
            '-',
            { label: 'Variables', items: this.variables() },
            no('Refresh Libraries'),
            no('Install OS')
        ];
    }

    Window() {
        return [
            ...this.sides.map(({ name, fill }) => ({
                label: name,
                checked: name === this.shown,
                enabled: Boolean(fill),
                run: () => {
                    this.el.classList.remove('alone');
                    this.toolbox(name);
                }
            })),
            '-',
            {
                label: 'Autohide Documents Toolbox',
                checked: this.el.classList.contains('alone'),
                run: () => this.el.classList.toggle('alone')
            },
            no('Show Documents in Tiles'),
            '-',
            ...this.files.map((file) => ({
                label: file.name,
                checked: file === this.file,
                run: () => this.open(file)
            }))
        ];
    }

    Help() {
        const go = (label, href) => ({ label, run: () => window.open(href, '_blank', 'noopener') });
        return [
            go('Documentation', 'https://github.com/MattFor/nspire-desktop#readme'),
            go('Source code', 'https://github.com/MattFor/nspire-desktop'),
            no('Check for OS Updates')
        ];
    }

    variables() {
        const all = [...this.doc.held().keys()];
        if (!all.length) return [no('No variables')];
        return all.map((name) => ({
            label: name,
            enabled: Boolean(this.line),
            run: () => this.line.insert(name.replace(/\(.*/, '('))
        }));
    }

    angleMenu() {
        return ['Radian', 'Degree', 'Gradian'].map((angle) => ({
            label: angle,
            checked: angle === this.doc.angle,
            run: () => this.turn(angle)
        }));
    }

    settingsMenu() {
        const choice = (name, key, values) => ({
            label: name,
            items: values.map((value) => ({
                label: value,
                checked: this.doc[key] === value,
                run: () => this.problems().forEach((doc) => (doc[key] = value))
            }))
        });
        return [
            choice('Display Digits', 'display', [
                'Float',
                'Float 3',
                'Float 6',
                'Float 9',
                'Float 12',
                'Fix 2',
                'Fix 4'
            ]),
            { label: 'Angle', items: this.angleMenu() },
            choice('Calculation Mode', 'mode', ['Auto', 'Exact', 'Approximate'])
        ];
    }
}

/** The width, the height and the depth of a text of 100 pixels, for the typesetting. */
const pen = make('canvas').getContext('2d');
globalThis.nspireMeasure = (text, italic, bold) => {
    pen.font = `${italic ? 'italic ' : ''}${bold ? 'bold ' : ''}100px 'DejaVu Serif Web'`;
    const { width, fontBoundingBoxAscent, fontBoundingBoxDescent } = pen.measureText(text);
    return Float64Array.of(width, fontBoundingBoxAscent, fontBoundingBoxDescent);
};

export async function open(place) {
    // The typesetting measures with the real letters
    await Promise.allSettled(['', 'italic '].map((style) => document.fonts.load(`${style}17px 'DejaVu Serif Web'`)));
    new Program(place);
}
