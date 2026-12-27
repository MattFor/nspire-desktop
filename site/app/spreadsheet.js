// Lists & Spreadsheet: a sheet that computes with the engine, and its page.
import { Steps, ask, entries, make, number, popup, shown } from './pages.js';

const COLUMNS = 26;
const ROWS = 2500;
const WIDTH = 96;
/** The rows above the data, as the program counts them. */
const [COLUMN, NAME, FORMULA] = [-2, -1, 0];

const letter = (c) => String.fromCharCode(97 + c);
const blank = () => ({ name: '', formula: '', list: null, width: WIDTH, cells: [] });
const typed = (text) => ({ text, value: text.startsWith('=') ? '' : text });
const cell = (c, r) => (r < 1 ? letter(c) : letter(c) + r).toUpperCase();
const validName = (name) => /^[\p{L}_][\p{L}\p{N}_]*$/u.test(name) && !/^[a-z]\d+$/i.test(name);

const TOKEN =
    /"[^"]*"?|(\$?)([a-z])(\$?)(\d{1,4})(?::(\$?)([a-z])(\$?)(\d{1,4}))?(?![\p{L}\p{N}_(])|([a-z])\[(\d*)\]|'?[\p{L}_][\p{L}\p{N}_.]*|\d+\.?\d*(?:E[-−]?\d+)?/giu;

/** `formula` with each reference replaced by `cells(reference)` and each other name by `name(name)`. */
function rewrite(formula, cells, name = (n) => n) {
    return formula.replace(TOKEN, (all, ca, c, ra, r, ca2, c2, ra2, r2, whole, element, at) => {
        const column = (l) => l.toLowerCase().charCodeAt(0) - 97;
        if (whole) {
            const c0 = column(whole);
            return element
                ? cells({ c0, c1: c0, r0: +element, r1: +element, one: true, text: all })
                : cells({ c0, c1: c0, r0: 1, r1: ROWS, whole: true, text: all });
        }
        if (c) {
            const [a, b, p, q] = [column(c), +r, c2 ? column(c2) : column(c), r2 ? +r2 : +r];
            return cells({
                c0: Math.min(a, p),
                c1: Math.max(a, p),
                r0: Math.min(b, q),
                r1: Math.max(b, q),
                one: !c2,
                text: all,
                // The parts with their dollar signs, for a copy to another place
                parts: [[ca, a, ra, b], ...(c2 ? [[ca2, p, ra2, q]] : [])]
            });
        }
        return /^['"\d]/.test(all) ? all.replace(/^'/, '') : name(all, formula[at + all.length]);
    });
}

/** `formula` with its references moved: `to(column, row, fixed column, fixed row)` gives the new place. */
const moved = (formula, to) =>
    formula.startsWith('=')
        ? rewrite(formula, ({ parts, text }) =>
              parts
                  ? parts
                        .map(([ca, c, ra, r]) => {
                            const [c1, r1] = to(c, r, ca, ra);
                            return `${ca}${letter(Math.min(Math.max(c1, 0), COLUMNS - 1))}${ra}${Math.min(Math.max(r1, 1), ROWS)}`;
                        })
                        .join(':')
                  : text
          )
        : formula;

const reads = (refs, [c, r]) => refs.some((f) => c >= f.c0 && c <= f.c1 && (r === 0 || (r >= f.r0 && r <= f.r1)));

// The table of a pendulum: the lengths in metres and the times that a watch gave, in seconds
const LENGTHS = [0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1, 1.1, 1.2];
const PERIODS = [0.91, 1.09, 1.28, 1.41, 1.57, 1.67, 1.81, 1.89, 2.02, 2.09, 2.21];
const THEORY = '0.89714 1.09877 1.26875 1.4185 1.55389 1.6784 1.79428 1.90312 2.00607 2.10398 2.19754'.split(' ');
const BOBS = 'steel steel brass steel wood brass steel wood steel brass wood'.split(' ');

/** The columns of a sheet and their values; it lives as long as its document, with or without a page. */
class Sheet {
    constructor(doc, empty) {
        this.doc = doc;
        this.columns = Array.from({ length: COLUMNS }, blank);
        this.seen = {};
        this.dirty = new Map();
        this.exact = new Map();
        this.steps = new Steps(
            () => structuredClone(this.columns),
            (columns) => {
                const names = this.columns.map((c) => c.name);
                this.columns = columns;
                names.filter((n) => n && !this.named(n)).forEach((n) => this.tell(n));
                this.changed();
            }
        );
        if (!empty && doc.first?.columns) this.fill(doc.first.columns);
        else if (!empty) this.pendulum();
        doc.on('change', (name) => this.follow(name));
        this.columns.forEach((_, c) => this.publish(c));
    }

    /** Named columns: `{ name: [values] }`. */
    fill(columns) {
        Object.entries(columns).forEach(([name, values], c) => {
            const cells = [, ...values.map((v) => typed(typeof v === 'string' ? `"${v}"` : String(v)))];
            Object.assign(this.columns[c], { name, cells });
        });
    }

    /** The first sheet of a document: the lengths and the periods of a pendulum. */
    pendulum() {
        const [length, period, theory, words, answers, bob] = this.columns;
        length.name = 'length';
        length.cells = [, ...LENGTHS.map((v) => typed(String(v)))];
        period.name = 'period';
        period.cells = [, ...PERIODS.map((v) => typed(String(v)))];
        theory.name = 'theory';
        theory.width = 150;
        theory.formula = '=2*π*√(length/9.81)';
        // The answers of the engine, as a saved document keeps them
        theory.list = THEORY;
        words.cells = [, ...['mean', 'median', 'longest', 'spread'].map((v) => typed(`"${v}"`))];
        answers.cells = [
            ,
            { text: '=mean(period)', value: '1.63182' },
            { text: '=median(period)', value: '1.67' },
            { text: '=max(b1:b11)', value: '2.21' },
            { text: '=e3-min(b1:b11)', value: '1.3' }
        ];
        bob.name = 'bob';
        bob.cells = [, ...BOBS.map((v) => typed(`"${v}"`))];
    }

    named(name) {
        return this.columns.find((c) => c.name && c.name.toLowerCase() === String(name).toLowerCase());
    }

    value(c, r) {
        const column = this.columns[c];
        return (column.formula ? column.list?.[r - 1] : column.cells[r]?.value) ?? '';
    }

    last(c) {
        const { formula, list, cells } = this.columns[c];
        if (formula) return list?.length ?? 0;
        let r = cells.length - 1;
        while (r > 0 && !cells[r]?.text) r--;
        return Math.max(r, 0);
    }

    /** What the editor of a cell starts with. */
    text(c, r) {
        const column = this.columns[c];
        if (r === NAME) return column.name;
        if (r === FORMULA) return column.formula;
        return r < 1 ? '' : column.formula ? this.value(c, r) : (column.cells[r]?.text ?? '');
    }

    /** Stores typed text in a data cell. */
    put(c, r, text) {
        const { cells } = this.columns[c];
        if (text) cells[r] = typed(text);
        else delete cells[r];
    }

    /** The whole sheet may differ: every formula computes again. */
    changed() {
        this.order = null;
        for (let c = 0; c < COLUMNS; c++) this.dirty.set(`${c},0`, [c, 0]);
        this.columns.forEach((_, c) => this.publish(c));
        this.compute();
    }

    /** These cells changed; `[c, 0]` is a whole column. */
    touch(cells) {
        this.order = null;
        for (const at of cells) this.dirty.set(at.join(), at);
        for (const c of new Set(cells.map(([c]) => c))) this.publish(c);
        this.compute();
    }

    /** The formulas, each after those that it reads. */
    formulas() {
        const nodes = [];
        this.columns.forEach((column, c) => {
            const add = (r, text) => {
                const [refs, names] = [[], new Set()];
                rewrite(
                    text,
                    (ref) => refs.push(ref) && '',
                    (name, next) => {
                        const at = next === '(' ? -1 : this.columns.indexOf(this.named(name));
                        if (at < 0) names.add(name.toLowerCase());
                        else refs.push({ c0: at, c1: at, r0: 1, r1: ROWS });
                        return '';
                    }
                );
                nodes.push({ c, r, text, refs, names });
            };
            if (column.formula) add(0, column.formula);
            else column.cells.forEach((x, r) => x.text.startsWith('=') && add(r, x.text));
        });
        const order = [];
        const open = [];
        const visit = (node) => {
            if (node.done) return;
            const from = open.indexOf(node);
            if (from >= 0) {
                open.slice(from).forEach((n) => (n.circular = true));
                return;
            }
            open.push(node);
            for (const other of nodes) if (reads(node.refs, [other.c, other.r])) visit(other);
            open.pop();
            node.done = true;
            order.push(node);
        };
        nodes.forEach(visit);
        return order;
    }

    async compute() {
        if (this.busy) return;
        this.busy = true;
        while (this.dirty.size) {
            const dirty = [...this.dirty.values()];
            this.dirty.clear();
            this.order ??= this.formulas();
            const { order } = this;
            for (const node of order) {
                const own = dirty.some(([c, r]) => c === node.c && r === node.r);
                if (!own && !dirty.some((at) => (at[2] ? node.names.has(at[2]) : reads(node.refs, at)))) continue;
                const answer = node.circular ? 'Error: Circular definition' : await this.answer(node);
                // The sheet changed during the answer: the next round has it
                if (this.order !== order) {
                    dirty.forEach((at) => this.dirty.set(at.join(), at));
                    break;
                }
                this.store(node, answer);
                dirty.push([node.c, node.r]);
            }
            this.view?.paint();
        }
        this.busy = false;
        this.settled?.();
    }

    async answer({ text }) {
        const list = (f) => {
            const last = f.whole ? this.last(f.c0) : f.r1;
            const out = [];
            for (let r = f.r0; r <= last; r++) for (let c = f.c0; c <= f.c1; c++) out.push(this.read(c, r));
            return f.one ? out[0] : `{${out}}`;
        };
        const plain = rewrite(text.slice(1), list, (name, next) => {
            const at = next === '(' ? -1 : this.columns.indexOf(this.named(name));
            return at < 0 ? name : list({ c0: at, c1: at, r0: 1, whole: true });
        });
        if (!plain.trim()) return '';
        try {
            const { ok, linear, error } = await this.doc.evaluate(plain);
            return ok ? linear : `Error: ${String(error?.message ?? error).replace(/^Error: /, '')}`;
        } catch (e) {
            return `Error: ${e.message}`;
        }
    }

    /** A cell's value inside a formula. */
    read(c, r) {
        const value = this.value(c, r);
        return !value ? '_' : value.startsWith('Error: ') ? 'undef' : /^[\d.]+$|^"/.test(value) ? value : `(${value})`;
    }

    store({ c, r }, answer) {
        const column = this.columns[c];
        if (r === 0) column.list = answer.startsWith('{') ? entries(answer) : answer ? [answer] : [];
        else if (column.cells[r]) column.cells[r].value = answer;
        this.publish(c);
    }

    /** A named column is a list of the document. */
    publish(c) {
        const column = this.columns[c];
        if (!column.name) return;
        const unknown = [];
        const out = Array.from({ length: this.last(c) }, (_, i) => {
            const text = this.value(c, i + 1);
            if (!text || text === '_') return null;
            if (text.startsWith('"')) return text.replace(/^"|"$/g, '');
            const value = this.exact.get(text) ?? number(text);
            if (Number.isNaN(value) && !this.exact.has(text) && !text.startsWith('Error: ')) unknown.push(text);
            return Number.isNaN(value) ? (this.exact.has(text) ? text : null) : value;
        });
        if (column.formula) out.computed = true;
        const same = JSON.stringify(out);
        if (this.seen[column.name] === same) return;
        this.seen[column.name] = same;
        this.tell(column.name, out);
        if (unknown.length) this.approximate(c, unknown);
    }

    /** The decimal of an exact value such as √(2). */
    async approximate(c, texts) {
        for (const text of texts) {
            const { ok, linear } = await this.doc.evaluate(`approx(${text})`).catch(() => ({}));
            this.exact.set(text, ok ? number(linear) : NaN);
        }
        this.publish(c);
    }

    tell(name, value) {
        if (value === undefined) delete this.seen[name];
        this.telling = name;
        this.doc.set(name, value);
        this.telling = null;
    }

    /** Another page or the Calculator stored a variable. */
    follow(name) {
        if (!name || name === this.telling) return;
        const c = this.columns.indexOf(this.named(name));
        if (c < 0) {
            this.dirty.set(name, [-1, -1, name.toLowerCase()]);
            this.compute();
            return;
        }
        const column = this.columns[c];
        const list = this.doc.get(name);
        delete this.seen[column.name];
        if (column.formula || !Array.isArray(list)) {
            this.publish(c);
            return;
        }
        const now = [];
        const { cells } = column;
        for (let r = 1; r <= Math.max(list.length, this.last(c)); r++) {
            const v = list[r - 1];
            const text = v == null ? '' : typeof v === 'number' ? shown(v, 14) : `"${v}"`;
            if (number(this.value(c, r)) === v || this.value(c, r) === text) continue;
            if (text) cells[r] = { text, value: text };
            else delete cells[r];
            now.push([c, r]);
        }
        if (now.length) this.touch(now);
        this.view?.paint();
    }

    /** Moves the cells of the columns `c0` to `c1` from `row` on, by `by` rows, with every reference to them. */
    shift(c0, c1, row, by) {
        for (let c = c0; c <= c1; c++) {
            const { cells } = this.columns[c];
            if (by > 0) cells.splice(row, 0, ...Array(by));
            else cells.splice(row, -by);
            // splice fills with undefined; the sheet keeps holes
            cells.forEach((x, r) => x === undefined && delete cells[r]);
        }
        this.move((c, r) => (c < c0 || c > c1 || r < row ? [c, r] : [c, Math.max(row, r + by)]));
    }

    move(to) {
        for (const column of this.columns) {
            column.formula = moved(column.formula, to);
            column.cells.forEach((x, r) => (column.cells[r] = { ...x, text: moved(x.text, to) }));
        }
    }
}

const sheets = new WeakMap();

/** The sheet of a document, made at its first use. */
export function sheetOf(doc) {
    if (!sheets.has(doc)) sheets.set(doc, new Sheet(doc));
    return sheets.get(doc);
}

let sheetsSeen = 0;

class Page {
    constructor(root, sheet) {
        this.sheet = sheet;
        this.id = `nd${++sheetsSeen}`;
        sheet.view = this;
        this.at = { c: 0, r: 1 };
        this.from = this.at;
        this.where = make('input', { className: 'nd-where', type: 'text', 'aria-label': 'Go To', spellcheck: false });
        this.entry = make('input', {
            className: 'nd-entry',
            type: 'text',
            'aria-label': 'Entry line',
            autocomplete: 'off',
            spellcheck: false,
            autocapitalize: 'off'
        });
        this.grid = make('div', {
            className: 'nd-sheet',
            role: 'grid',
            tabIndex: 0,
            'aria-label': 'Lists & Spreadsheet',
            'aria-rowcount': ROWS + 2,
            'aria-colcount': COLUMNS + 1
        });
        this.body = make('div', { className: 'nd-rows', role: 'none' });
        this.range = make('div', { className: 'nd-range' });
        this.cursor = make('div', { className: 'nd-cursor' });
        this.fill = make('div', { className: 'nd-fill' });
        this.grid.append(this.body);
        this.cells = new Map();
        this.heads = new Map();
        this.rows = 0;
        this.row(NAME);
        this.row(FORMULA);
        this.body.append(this.range, this.cursor, this.fill);
        this.root = make(
            'div',
            { className: 'nd-page' },
            this.grid,
            make('div', { className: 'nd-line' }, this.where, this.entry)
        );
        root.append(this.root);
        this.listen();
        this.grow();
        this.widths();
        this.paint();
        this.select(this.at);
    }

    // Drawing

    row(r) {
        const name = r === NAME ? '' : r === FORMULA ? '=' : String(r);
        const head = make('div', { role: 'rowheader' }, name);
        if (r < 1) head.setAttribute('aria-label', r === NAME ? 'Column' : 'Column formula');
        const row = make('div', { className: 'nd-row', role: 'row', 'aria-rowindex': r + 2 }, head);
        if (r < 1) row.classList.add(r === NAME ? 'nd-names' : 'nd-formulas');
        Object.assign(head, { c: -1, r });
        this.heads.set(r, head);
        for (let c = 0; c < COLUMNS; c++) {
            const cell = make('div', { role: r === NAME ? 'columnheader' : 'gridcell', id: `${this.id}-${c}-${r}` });
            cell.style.width = `var(--c${c})`;
            Object.assign(cell, { c, r });
            if (r === NAME) {
                cell.append(
                    make('span', { className: 'nd-letter' }, letter(c).toUpperCase()),
                    make('span'),
                    make('span', { className: 'nd-grip' })
                );
            }
            this.cells.set(`${c},${r}`, cell);
            row.append(cell);
        }
        this.body.append(row);
    }

    /** Rows are made as the sheet scrolls to them. */
    grow(to = 0) {
        const last = Math.max(...this.sheet.columns.map((_, c) => this.sheet.last(c)));
        const { scrollTop, clientHeight } = this.grid;
        const wanted = Math.min(ROWS, Math.max(to, last, Math.ceil((scrollTop + clientHeight) / 24)) + 30);
        const first = this.rows + 1;
        while (this.rows < wanted) this.row(++this.rows);
        if (this.rows >= first) this.paint(first);
    }

    widths() {
        this.sheet.columns.forEach(({ width }, c) => this.body.style.setProperty(`--c${c}`, `${width}px`));
    }

    paint(from = NAME) {
        if (from === NAME) {
            this.sheet.columns.forEach(({ name, formula }, c) => {
                this.write(this.cells.get(`${c},${NAME}`).children[1], name);
                this.write(this.cells.get(`${c},${FORMULA}`), formula);
            });
        }
        for (let r = Math.max(from, 1); r <= this.rows; r++) {
            for (let c = 0; c < COLUMNS; c++) {
                const cell = this.cells.get(`${c},${r}`);
                const value = this.sheet.value(c, r);
                if (cell.shows === value) continue;
                cell.shows = value;
                const text = value === 'undef' ? '#UNDEF' : value === '_' ? '_' : value.replace(/^"(.*)"$/, '$1');
                this.write(cell, text);
                cell.title = value.startsWith('Error: ') ? value : '';
                cell.classList.toggle('nd-wrong', value.startsWith('Error: '));
                cell.classList.toggle('nd-number', !Number.isNaN(number(value)));
            }
        }
        if (from === NAME && !this.input) this.entry.value = this.sheet.text(this.at.c, this.at.r);
    }

    write(node, text) {
        const { firstChild } = node;
        if (firstChild?.nodeType === 3) firstChild.data = text;
        else if (text) node.prepend(text);
    }

    // The selection

    /** The selected cells: columns, then rows. */
    get rect() {
        const { at, from } = this;
        const [c0, c1] = [Math.min(at.c, from.c), Math.max(at.c, from.c)];
        const [r0, r1] = [Math.min(at.r, from.r), Math.max(at.r, from.r)];
        if (at.r === COLUMN) return { c0, c1, r0: 1, r1: ROWS, columns: true };
        if (at.c < 0) return { c0: 0, c1: COLUMNS - 1, r0: Math.max(r0, 1), r1, rows: true };
        return { c0, c1, r0, r1 };
    }

    get several() {
        const { c0, c1, r0, r1 } = this.rect;
        return c1 > c0 || r1 > r0;
    }

    select(at, extend = false) {
        this.at = at;
        if (!extend || at.r < 1 !== this.from.r < 1) this.from = at;
        this.grow(at.r);
        const { rect } = this;
        const { columns } = this.sheet;
        const left = (c) => columns.slice(0, c).reduce((sum, { width }) => sum + width, 0);
        const height = this.cells.get('0,1').offsetHeight;
        const head = this.heads.get(1).offsetWidth;
        const place = (node, c0, c1, r0, r1) => {
            const show = r1 >= 1;
            node.hidden = !show;
            if (!show) return;
            node.style.transform = `translate(${head + left(c0) - 1}px, ${(r0 + 1) * height - (r0 > 1)}px)`;
            node.style.width = `${left(c1 + 1) - left(c0) + 1}px`;
            node.style.height = `${(r1 - r0 + 1) * height + 1}px`;
        };
        const last = Math.min(rect.r1, this.rows);
        place(this.range, rect.c0, rect.c1, Math.max(rect.r0, 1), this.several ? last : 0);
        place(this.cursor, at.c, at.c, at.r, at.c < 0 ? 0 : at.r);
        const fills = !rect.columns && !rect.rows && rect.r0 > 0;
        this.fill.hidden = !fills;
        this.fill.style.transform = `translate(${head + left(rect.c1 + 1) - 6}px, ${(last + 2) * height - 6}px)`;
        for (let c = 0; c < COLUMNS; c++) {
            const inside = c >= rect.c0 && c <= rect.c1;
            const name = this.cells.get(`${c},${NAME}`);
            name.classList.toggle('nd-on', inside && Boolean(rect.columns));
            name.classList.toggle('nd-at', c === at.c && at.r === NAME);
            this.cells.get(`${c},${FORMULA}`).classList.toggle('nd-at', c === at.c && at.r === FORMULA);
        }
        this.marked?.forEach((h) => h.classList.remove('nd-on'));
        this.marked = [];
        if (rect.rows) for (let r = rect.r0; r <= last; r++) this.marked.push(this.heads.get(r));
        this.marked.forEach((h) => h.classList.add('nd-on'));
        const cell = this.cells.get(`${Math.max(at.c, 0)},${Math.max(at.r, NAME)}`);
        cell.scrollIntoView?.call && this.reveal(cell, at);
        this.grid.setAttribute('aria-activedescendant', cell.id);
        this.where.value = cellName(at);
        this.entry.value = this.sheet.text(Math.max(at.c, 0), at.r);
    }

    /** Scrolls the sheet, never the page around it. */
    reveal(cell, at) {
        const { grid } = this;
        const [box, all] = [cell.getBoundingClientRect(), grid.getBoundingClientRect()];
        const head = this.heads.get(1).offsetWidth;
        if (at.c >= 0) {
            const [over, under] = [box.right - all.left - grid.clientWidth, all.left + head - box.left];
            if (under > 0) grid.scrollLeft -= under;
            else if (over > 0) grid.scrollLeft += Math.min(over, -under);
        }
        if (at.r > 0) {
            const top = all.top + 2 * cell.offsetHeight;
            if (box.top < top) grid.scrollTop -= top - box.top;
            else grid.scrollTop += Math.max(0, box.bottom - all.top - grid.clientHeight);
        }
    }

    step(dc, dr, extend) {
        const { c, r } = this.at;
        const low = extend && r >= 1 ? 1 : COLUMN;
        const c1 = Math.min(Math.max(c + dc, r >= 1 ? -1 : 0), COLUMNS - 1);
        this.select(
            { c: extend && c >= 0 ? Math.max(c1, 0) : c1, r: Math.min(Math.max(r + dr, c1 < 0 ? 1 : low), ROWS) },
            extend
        );
    }

    // Typing

    /** Opens the cell at the cursor, in its place or in the entry line. */
    edit(text, input) {
        const { c, r } = this.at;
        if (this.input || c < 0 || r === COLUMN) return;
        const start = text ?? (this.sheet.text(c, r) || (r === FORMULA ? '=' : ''));
        const cell = this.cells.get(`${c},${r}`);
        this.input = make('input', {
            type: 'text',
            'aria-label': `${r === NAME ? 'Name of column' : r === FORMULA ? 'Formula of column' : 'Cell'} ${cellName(this.at)}`,
            autocomplete: 'off',
            spellcheck: false,
            autocapitalize: 'off'
        });
        cell.classList.add('nd-editing');
        cell.append(this.input);
        this.input.value = this.entry.value = this.start = start;
        this.input.oninput = () => (this.entry.value = this.input.value);
        this.input.onkeydown = (e) => this.typing(e);
        this.input.onblur = (e) => e.relatedTarget !== this.entry && this.close(true);
        if (input === this.entry) return;
        this.input.focus({ preventScroll: true });
        this.input.setSelectionRange(start.length, start.length);
    }

    typing(e) {
        const go = { Enter: [0, 1], Tab: [e.shiftKey ? -1 : 1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
        if (e.key !== 'Escape' && (!go || e.isComposing)) return;
        // From an entry line without a change, Tab goes on through the page
        if (e.key === 'Tab' && e.target === this.entry && this.entry.value === this.start) return this.close(false);
        e.preventDefault();
        e.stopPropagation();
        this.close(e.key !== 'Escape');
        this.grid.focus({ preventScroll: true });
        if (go) this.step(...go);
    }

    close(keep) {
        const { input } = this;
        if (!input) return;
        this.input = null;
        input.parentNode.classList.remove('nd-editing');
        input.remove();
        const { c, r } = this.at;
        if (keep) this.store(c, r, input.value.trim());
        else this.entry.value = this.sheet.text(c, r);
    }

    async store(c, r, text) {
        const { sheet } = this;
        const column = sheet.columns[c];
        if (text === sheet.text(c, r) || (r === FORMULA && text === '=')) return;
        if (r === NAME) {
            const twice = sheet.named(text);
            if (text && twice && twice !== column)
                return this.say('Link Error', 'Cannot link to same list/variable twice');
            if (text && !validName(text)) return this.say('Error', 'Invalid variable name');
            sheet.steps.mark();
            if (column.name) sheet.tell(column.name);
            column.name = text;
            sheet.changed();
        } else if (r === FORMULA) {
            sheet.steps.mark();
            const kept = Array.from({ length: sheet.last(c) }, (_, i) => sheet.value(c, i + 1));
            column.formula = text && !text.startsWith('=') ? `=${text}` : text;
            // Without its formula a column keeps nothing, as in the program
            if (text && !kept.length) column.list = [];
            if (!text) column.cells = [];
            sheet.touch([[c, 0]]);
        } else {
            if (!(await this.over([c]))) return;
            sheet.steps.mark();
            this.free([c]);
            sheet.put(c, r, text);
            sheet.touch([[c, r]]);
        }
        this.paint();
    }

    /** A column with a formula loses it when a cell takes an entry. */
    over(columns) {
        if (!columns.some((c) => this.sheet.columns[c].formula)) return true;
        return ask(this.root, 'Data Loss', {
            text: 'The column formula goes when a cell of the column changes.',
            agree: true
        });
    }

    free(columns) {
        for (const c of columns) {
            const column = this.sheet.columns[c];
            if (!column.formula) continue;
            column.cells = [, ...(column.list ?? []).map(typed)];
            Object.assign(column, { formula: '', list: null });
        }
    }

    async say(title, text) {
        await ask(this.root, title, { text });
        this.grid.focus({ preventScroll: true });
    }

    // Commands

    /** The part of the selection that can hold cells. */
    get data() {
        const { rect, sheet } = this;
        const last = Math.max(1, ...sheet.columns.slice(rect.c0, rect.c1 + 1).map((_, i) => sheet.last(rect.c0 + i)));
        return { ...rect, r0: Math.max(rect.r0, 1), r1: Math.min(rect.r1, rect.columns ? last : ROWS) };
    }

    get list() {
        return Array.from({ length: this.rect.c1 - this.rect.c0 + 1 }, (_, i) => this.rect.c0 + i);
    }

    change(work) {
        this.sheet.steps.mark();
        work();
        this.sheet.changed();
        this.widths();
        this.paint();
        this.select(this.at, true);
        this.grid.focus({ preventScroll: true });
    }

    async clear() {
        const { r } = this.at;
        const { r0, r1 } = this.data;
        if (r === NAME || r === FORMULA) return this.store(this.at.c, r, '');
        if (!(await this.over(this.list))) return;
        this.change(() => {
            this.free(this.list);
            for (const c of this.list) for (let row = r0; row <= r1; row++) this.sheet.put(c, row, '');
        });
    }

    remove() {
        const { c0, c1, r0, r1, columns, rows } = this.rect;
        const { sheet } = this;
        this.change(() => {
            if (columns) {
                const many = c1 - c0 + 1;
                sheet.columns.splice(c0, many).forEach(({ name }) => name && sheet.tell(name));
                sheet.columns.push(...Array.from({ length: many }, blank));
                sheet.move((c, r) => [c < c0 ? c : Math.max(c0, c - many), r]);
            } else {
                sheet.shift(rows ? 0 : c0, rows ? COLUMNS - 1 : c1, r0, r0 - r1 - 1);
            }
        });
    }

    insert(what) {
        const { sheet } = this;
        const { c0, r0 } = this.rect;
        this.change(() => {
            if (what === 'column') {
                const gone = sheet.columns.pop();
                if (gone.name) sheet.tell(gone.name);
                sheet.columns.splice(c0, 0, blank());
                sheet.move((c, r) => [c < c0 ? c : c + 1, r]);
            } else {
                sheet.shift(what === 'row' ? 0 : c0, what === 'row' ? COLUMNS - 1 : c0, r0, 1);
            }
        });
    }

    /** The cells of the first row go down to `to`, with their references. */
    async down(to = this.data.r1) {
        const { c0, c1, r0 } = this.data;
        const { sheet } = this;
        if (to <= r0 || !(await this.over(this.list))) return;
        this.change(() => {
            this.free(this.list);
            for (let c = c0; c <= c1; c++) {
                const text = sheet.text(c, r0);
                for (let r = r0 + 1; r <= to; r++) {
                    sheet.put(
                        c,
                        r,
                        moved(text, (a, b, ca, ra) => [a, ra ? b : b + r - r0])
                    );
                }
            }
        });
        this.from = { c: c0, r: r0 };
        this.select({ c: c1, r: to }, true);
    }

    async sequence() {
        const c = Math.max(this.at.c, 0);
        const labels = ['Formula: u(n)=', 'Initial Terms:', 'n0:', 'nMax:', 'nStep:', 'Ceiling Value:'];
        const values = ['', '', '1', '20', '1', ''];
        const got = await ask(this.root, 'Sequence', {
            fields: labels.map((label, i) => ({ label, value: values[i] }))
        });
        if (!got) return;
        const [formula, first, n0, max, step, ceiling] = got;
        if (!formula || !n0 || !max) return this.say('Sequence Error', 'Type values for Formula, n0 and nMax.');
        const start = first.replace(/^\{|\}$/g, '');
        await this.store(
            c,
            FORMULA,
            `=seqgen(${formula},n,u,{${n0},${max}},{${start}},${step || 1}${ceiling && `,${ceiling}`})`
        );
        this.grid.focus({ preventScroll: true });
    }

    async sort() {
        const { sheet } = this;
        const several = this.several && !this.rect.rows;
        const { c0, c1, r0, r1 } = several ? this.data : { ...this.rect, r0: 1, r1: sheet.last(this.at.c) };
        const names = this.list.map((c) => letter(c));
        const got = await ask(this.root, 'Sort', {
            text: `Range: ${several && !this.rect.columns ? `${letter(c0)}${r0}:${letter(c1)}${r1}` : names.map((n) => `${n}[]`)}`,
            fields: [
                { label: 'Sort By:', options: names, value: names[0] },
                { label: 'Sort:', options: ['Ascending', 'Descending'], value: 'Ascending' }
            ]
        });
        if (!got || !(await this.over(this.list))) return;
        const by = got[0].charCodeAt(0) - 97;
        const sign = got[1] === 'Ascending' ? 1 : -1;
        this.change(() => {
            this.free(this.list);
            const lines = [];
            for (let r = r0; r <= r1; r++)
                lines.push({ key: sheet.value(by, r), row: this.list.map((c) => sheet.columns[c].cells[r]) });
            const kind = (v) => (v === '' || v === '_' ? 2 : Number.isNaN(number(v)) ? 1 : 0);
            lines.sort(({ key: a }, { key: b }) => {
                const [x, y] = [kind(a), kind(b)];
                if (x !== y || x === 2) return x - y;
                return sign * (x ? a.localeCompare(b) : number(a) - number(b));
            });
            lines.forEach(({ row }, i) =>
                this.list.forEach((c, k) => {
                    if (row[k]) sheet.columns[c].cells[r0 + i] = row[k];
                    else delete sheet.columns[c].cells[r0 + i];
                })
            );
        });
    }

    async width(how) {
        const { sheet, list } = this;
        const { columns } = sheet;
        let size = { max: 260, min: 48 }[how];
        if (!size) {
            const got = await ask(this.root, 'Resize Column Width', {
                fields: [{ label: 'Width:', value: String(columns[list[0]].width) }]
            });
            size = number(got?.[0]);
            if (Number.isNaN(size)) return;
        }
        for (const c of list) columns[c].width = Math.min(Math.max(Math.round(size), 48), 480);
        this.widths();
        this.select(this.at, true);
    }

    /** Types a function into the cell, the caret at `▮`. */
    type(text) {
        const at = text.indexOf('▮');
        const open = this.input;
        if (!open) this.edit('=');
        const { input } = this;
        if (!input) return;
        input.focus({ preventScroll: true });
        input.setRangeText(text.replace('▮', ''));
        const caret = input.selectionStart + at;
        input.setSelectionRange(caret, caret);
        this.entry.value = input.value;
    }

    // Clipboard

    copied() {
        const { c0, c1, r0, r1 } = this.at.r === NAME || this.at.r === FORMULA ? this.rect : this.data;
        const { sheet } = this;
        const lines = [];
        const texts = [];
        for (let r = r0; r <= r1; r++) {
            const row = [];
            for (let c = c0; c <= c1; c++) row.push(sheet.text(c, r));
            texts.push(row);
            lines.push(row.map((t, i) => (r < 1 ? t : sheet.value(c0 + i, r).replace(/^"(.*)"$/, '$1'))).join('\t'));
        }
        this.clip = { text: lines.join('\n'), texts, c0, r0 };
        return this.clip.text;
    }

    async paste(text) {
        const { c, r } = this.at;
        const { sheet } = this;
        const { clip } = this;
        if (!text) return;
        if (r === NAME || r === FORMULA) return this.store(c, r, text.trim());
        const own = clip?.text === text.replaceAll('\r', '');
        const lines = own
            ? clip.texts
            : text
                  .replaceAll('\r', '')
                  .replace(/\n$/, '')
                  .split('\n')
                  .map((l) => l.split('\t'));
        const [left, top] = [Math.max(c, 0), Math.max(r, 1)];
        const wide = Math.min(Math.max(...lines.map((l) => l.length)), COLUMNS - left);
        const list = Array.from({ length: wide }, (_, i) => left + i);
        if (!(await this.over(list))) return;
        this.change(() => {
            this.free(list);
            lines.slice(0, ROWS - top + 1).forEach((line, i) =>
                line.slice(0, wide).forEach((t, k) => {
                    const by = own ? [left - clip.c0, top - clip.r0] : [0, 0];
                    const word = !own && t && !t.startsWith('=') && Number.isNaN(number(t)) && !/^["{]/.test(t);
                    const now = moved(word ? `"${t}"` : t, (a, b, ca, ra) => [ca ? a : a + by[0], ra ? b : b + by[1]]);
                    sheet.put(left + k, top + i, now);
                })
            );
        });
        this.from = { c: left, r: top };
        this.select({ c: left + wide - 1, r: Math.min(top + lines.length - 1, ROWS) }, true);
    }

    // Input

    /** The cell under a point; a header gives a whole row or column. */
    under(e) {
        const cell = document.elementFromPoint(e.clientX, e.clientY)?.closest('.nd-row > *');
        if (!cell || !this.body.contains(cell)) return null;
        const { c, r } = cell;
        if (c < 0) return r < 1 ? null : { c: -1, r };
        const whole = r === NAME && e.target.closest?.('.nd-letter');
        return { c, r: whole ? COLUMN : r };
    }

    drag(e, move, end) {
        const target = e.target;
        target.setPointerCapture(e.pointerId);
        const stop = () => {
            target.removeEventListener('pointermove', move);
            target.removeEventListener('pointerup', stop);
            target.removeEventListener('pointercancel', stop);
            end?.();
        };
        target.addEventListener('pointermove', move);
        target.addEventListener('pointerup', stop);
        target.addEventListener('pointercancel', stop);
    }

    listen() {
        const { grid, sheet } = this;
        grid.addEventListener('scroll', () => this.grow(), { passive: true });
        grid.addEventListener('pointerdown', (e) => {
            if (this.input?.contains(e.target)) return;
            if (e.button) return;
            if (e.target.classList.contains('nd-grip')) return this.resizing(e);
            if (e.target === this.fill) return this.filling(e);
            // A finger scrolls; its tap selects
            if (e.pointerType === 'touch') return;
            const at = this.under(e);
            if (!at) return;
            e.preventDefault();
            this.close(true);
            grid.focus({ preventScroll: true });
            this.select(at, e.shiftKey);
            this.drag(e, (m) => {
                const to = this.under(m);
                if (!to || (to.c === this.at.c && to.r === this.at.r)) return;
                if (at.r === COLUMN) this.select({ c: Math.max(to.c, 0), r: COLUMN }, true);
                else if (at.c < 0) this.select({ c: -1, r: Math.max(to.r, 1) }, true);
                else if (at.r >= 1) this.select({ c: Math.max(to.c, 0), r: Math.max(to.r, 1) }, true);
            });
        });
        grid.addEventListener('click', (e) => {
            if (e.pointerType !== 'touch' || this.input?.contains(e.target)) return;
            const at = this.under(e);
            if (!at) return;
            const again = at.c === this.at.c && at.r === this.at.r && !this.several;
            this.close(true);
            this.select(at);
            if (again) this.edit();
            else grid.focus({ preventScroll: true });
        });
        grid.addEventListener('dblclick', (e) => e.target !== this.input && this.edit());
        grid.addEventListener('contextmenu', (e) => {
            if (this.input?.contains(e.target)) return;
            e.preventDefault();
            const at = this.under(e);
            const { c0, c1, r0, r1, columns, rows } = this.rect;
            const inside =
                at &&
                (columns ? at.r === COLUMN : rows ? at.c < 0 : true) &&
                at.c <= c1 &&
                at.r <= r1 &&
                at.r >= r0 &&
                at.c >= c0;
            if (at && !inside) this.select(at);
            this.context(e.clientX, e.clientY);
        });
        grid.addEventListener('keydown', (e) => e.target === grid && this.key(e));
        const own = (work) => (e) => {
            if (document.activeElement !== grid) return;
            e.preventDefault();
            work(e.clipboardData);
        };
        this.clipboard = {
            copy: own((data) => data.setData('text/plain', this.copied())),
            cut: own((data) => {
                data.setData('text/plain', this.copied());
                this.clear();
            }),
            paste: own((data) => this.paste(data.getData('text/plain')))
        };
        for (const [name, work] of Object.entries(this.clipboard)) document.addEventListener(name, work);
        this.entry.onfocus = () => {
            if (!this.input) this.edit(undefined, this.entry);
        };
        this.entry.oninput = () => this.input && (this.input.value = this.entry.value);
        this.entry.onkeydown = (e) => this.typing(e);
        this.entry.onblur = (e) => e.relatedTarget !== this.input && this.close(true);
        this.where.onfocus = () => this.where.select();
        this.where.onblur = () => (this.where.value = cellName(this.at));
        this.where.onkeydown = (e) => {
            if (e.key !== 'Enter' && e.key !== 'Escape') return;
            e.preventDefault();
            const [, c, r] = this.where.value.trim().match(/^([a-z])(\d{0,4})$/i) ?? [];
            grid.focus({ preventScroll: true });
            if (e.key === 'Enter' && c && r !== '0') {
                this.select({ c: c.toLowerCase().charCodeAt(0) - 97, r: Math.min(+r || 1, ROWS) });
            }
        };
        sheet.settled = () => {
            if (!this.input) this.entry.value = sheet.text(Math.max(this.at.c, 0), this.at.r);
        };
    }

    resizing(e) {
        const { c } = e.target.parentNode;
        const column = this.sheet.columns[c];
        const [start, from] = [e.clientX, column.width];
        this.drag(e, (m) => {
            column.width = Math.min(Math.max(from + Math.round(m.clientX - start), 48), 480);
            this.widths();
            this.select(this.at, true);
        });
    }

    filling(e) {
        e.preventDefault();
        const { c0, c1, r0 } = this.data;
        let to = this.data.r1;
        this.drag(
            e,
            (m) => {
                const at = this.under(m);
                if (!at || at.r < r0) return;
                to = at.r;
                this.from = { c: c0, r: r0 };
                this.select({ c: c1, r: to }, true);
            },
            () => this.down(to)
        );
    }

    key(e) {
        if (this.sheet.steps.key(e)) {
            this.widths();
            this.paint();
            this.select(this.at, true);
            return;
        }
        const ctrl = e.ctrlKey || e.metaKey;
        const page = Math.max(1, Math.floor(this.grid.clientHeight / this.cells.get('0,1').offsetHeight) - 3);
        const go = {
            ArrowUp: [0, -1],
            ArrowDown: [0, 1],
            ArrowLeft: [-1, 0],
            ArrowRight: [1, 0],
            PageUp: [0, -page],
            PageDown: [0, page]
        }[e.key];
        if (go) this.step(...go, e.shiftKey);
        else if (e.key === 'Home' && ctrl) this.select({ c: 0, r: 1 });
        else if (ctrl && e.key.toLowerCase() === 'g') this.where.focus();
        else if (e.key === 'Enter' || e.key === 'F2') this.edit();
        else if (e.key === 'Delete') this.clear();
        else if (e.key === 'Backspace') this.edit('');
        else if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) {
            const box = this.cells
                .get(`${Math.max(this.at.c, 0)},${Math.max(this.at.r, NAME)}`)
                .getBoundingClientRect();
            this.context(box.left, box.bottom);
        } else if (e.key.length === 1 && !ctrl && !e.altKey) this.edit(e.key);
        else return;
        e.preventDefault();
    }

    // Menus

    get resize() {
        return {
            label: 'Resize',
            items: [
                { label: 'Resize Column Width', run: () => this.width() },
                { label: 'Maximize Column Width', run: () => this.width('max') },
                { label: 'Minimize Column Width', run: () => this.width('min') }
            ]
        };
    }

    get dataItems() {
        const call = (label, text) => ({
            label,
            run: () => this.type(text),
            enabled: this.at.r >= FORMULA && this.at.c >= 0
        });
        const one = this.rect.c0 === this.rect.c1;
        return [
            { label: 'Generate Sequence', run: () => this.sequence(), enabled: one && this.at.c >= 0 },
            {
                label: 'Fill',
                run: () => this.down(),
                enabled: this.rect.r0 >= 1 && !this.rect.columns && this.rect.r1 > this.rect.r0
            },
            { label: 'Clear Data', run: () => this.clear(), enabled: this.at.r !== NAME },
            {
                label: 'Random',
                items: [
                    call('Number', 'rand(▮)'),
                    call('Integer', 'randInt(▮)'),
                    call('Binomial', 'randBin(▮)'),
                    call('Normal', 'randNorm(▮)'),
                    call('Sample', 'randSamp(▮)')
                ]
            },
            {
                label: 'List Math',
                items: [
                    call('Minimum', 'min(▮)'),
                    call('Maximum', 'max(▮)'),
                    call('Mean', 'mean(▮)'),
                    call('Median', 'median(▮)'),
                    call('Sum of Elements', 'sum(▮)'),
                    call('Product of Elements', 'product(▮)'),
                    call('Sample Standard Deviation', 'stDevSamp(▮)'),
                    call('Sample Variance', 'varSamp(▮)'),
                    call('Population Standard Deviation', 'stDevPop(▮)'),
                    call('Population Variance', 'varPop(▮)')
                ]
            },
            {
                label: 'List Operations',
                items: [
                    call('Cumulative Sum List', 'cumulativeSum(▮)'),
                    call('Difference List', 'ΔList(▮)'),
                    call('Augment', 'augment(▮,)'),
                    call('Left', 'left(▮)'),
                    call('Mid', 'mid(▮)'),
                    call('Right', 'right(▮)')
                ]
            }
        ];
    }

    get menus() {
        const { c, r } = this.at;
        const { rect } = this;
        const whole = rect.columns || rect.rows;
        return [
            {
                label: 'Actions',
                items: [
                    this.resize,
                    {
                        label: 'Select',
                        items: [
                            { label: 'Select Row', run: () => this.pick({ c: -1, r }), enabled: r >= 1 },
                            { label: 'Select Column', run: () => this.pick({ c, r: COLUMN }), enabled: c >= 0 }
                        ]
                    },
                    { label: 'Go To', run: () => this.where.focus() },
                    { label: 'Recalculate', run: () => this.sheet.changed() },
                    {
                        label: 'Sort',
                        run: () => this.sort(),
                        enabled: !rect.rows && (this.several || this.sheet.last(Math.max(c, 0)) > 1)
                    }
                ]
            },
            {
                label: 'Insert',
                items: [
                    { label: 'Insert Cell', run: () => this.insert('cell'), enabled: r >= 1 && !whole },
                    { label: 'Insert Row', run: () => this.insert('row'), enabled: r >= 1 },
                    { label: 'Insert Column', run: () => this.insert('column'), enabled: !rect.rows }
                ]
            },
            { label: 'Data', items: this.dataItems }
        ];
    }

    pick(at) {
        this.select(at);
        this.grid.focus({ preventScroll: true });
    }

    context(x, y) {
        const { rect } = this;
        const { r } = this.at;
        const many = this.several;
        const reading = navigator.clipboard?.readText;
        const items = [
            { label: 'Cut', run: () => this.toClipboard(true), enabled: r !== COLUMN },
            { label: 'Copy', run: () => this.toClipboard(false) },
            {
                label: 'Paste',
                run: async () => this.paste((await navigator.clipboard.readText().catch(() => '')) || this.clip?.text),
                enabled: Boolean(reading || this.clip)
            },
            '-'
        ];
        if (rect.columns) {
            items.push(
                { label: 'Insert Column', run: () => this.insert('column') },
                { label: rect.c1 > rect.c0 ? 'Delete Columns' : 'Delete Column', run: () => this.remove() },
                this.resize,
                { label: 'Data', items: this.dataItems }
            );
        } else if (rect.rows) {
            items.push(
                { label: 'Insert Row', run: () => this.insert('row') },
                { label: rect.r1 > rect.r0 ? 'Delete Rows' : 'Delete Row', run: () => this.remove() }
            );
        } else if (r >= 1) {
            items.push(
                { label: 'Insert Cell', run: () => this.insert('cell') },
                { label: many ? 'Delete Cells' : 'Delete Cell', run: () => this.remove() },
                { label: 'Fill', run: () => this.down(), enabled: rect.r1 > rect.r0 },
                '-',
                this.resize
            );
        } else {
            if (r === FORMULA)
                items.push(
                    { label: 'Generate Sequence', run: () => this.sequence() },
                    { label: 'Clear Data', run: () => this.clear() }
                );
            items.push(this.resize);
        }
        popup(this.root, x, y, items);
    }

    async toClipboard(cut) {
        const text = this.copied();
        await navigator.clipboard?.writeText(text).catch(() => {});
        if (cut) this.clear();
    }

    destroy() {
        for (const [name, work] of Object.entries(this.clipboard)) document.removeEventListener(name, work);
        this.close(true);
        this.sheet.view = this.sheet.settled = null;
        this.root.remove();
    }
}

const cellName = ({ c, r }) => (c < 0 ? String(r) : cell(c, r));

/** `empty`: a new sheet, not the first one of the document. */
export function mount(root, doc, empty) {
    const page = new Page(root, empty ? new Sheet(doc, true) : sheetOf(doc));
    return {
        resize: () => {
            page.grow();
            page.select(page.at, true);
        },
        focus: () => page.grid.focus({ preventScroll: true }),
        get menus() {
            return page.menus;
        },
        undo: () => page.key(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true })),
        redo: () => page.key(new KeyboardEvent('keydown', { key: 'y', ctrlKey: true })),
        destroy: () => page.destroy()
    };
}
