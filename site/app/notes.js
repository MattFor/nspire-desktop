// Notes: text with math boxes and sliders in it. A box runs again when a variable that it reads changes.
import { Steps, ask, make, number, popup, shown } from './pages.js';

// The window's typesetting, where the page stands in the window; without it the entry shows as typed
const setting = await import('../demo/engine.js').catch(() => ({}));

const still = matchMedia('(prefers-reduced-motion: reduce)');
const GAP = '\u200b';
const SIGNS = ['None', '▸', '=', '≠', '≈', '≅', '⇒'];

/** The brackets that are still open at the end are closed, as the program's editor does. */
function closed(text) {
    const open = [];
    // Not those in a string
    for (const [c] of text.replace(/"[^"]*("|$)/g, '').matchAll(/[()[\]{}]/g)) {
        const end = { '(': ')', '[': ']', '{': '}' }[c];
        if (end) open.unshift(end);
        else if (c === open[0]) open.shift();
    }
    return text + open.join('');
}
const SHOWS = ['Show Input & Output', 'Hide Input', 'Hide Output', 'No Calculation'];
const DIGITS = [
    'Auto',
    'Float',
    ...Array.from({ length: 12 }, (_, i) => `Float ${i + 1}`),
    ...Array.from({ length: 13 }, (_, i) => `Fix ${i}`)
];
const ANGLES = ['Auto', 'Radian', 'Degree', 'Gradian'];
/** The colours of the program, in the order of its palette. */
const COLOURS = Object.entries({
    Navy: '#000080',
    Blue: '#0000ff',
    Brown: '#993300',
    Red: '#ff0000',
    Magenta: '#ff00ff',
    Green: '#008000',
    'Dodger Blue': '#1e90ff',
    Orange: '#ff9933',
    Yellow: '#ffff00',
    White: '#ffffff',
    'Light Gray': '#e0e0e0',
    'Medium Gray': '#c0c0c0',
    Gray: '#888888',
    'Dark Gray': '#555555',
    Black: '#000000'
});

const escaped = (text) => text.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
const box = (text, more = {}) => {
    const data = Object.entries({ text, ...more }).map(([key, value]) => ` data-${key}="${escaped(String(value))}"`);
    return `<span class="nd-box" contenteditable="false"${data.join('')}></span>${GAP}`;
};
/** A box with the answer of the program, which shows until something changes. */
const answered = (text, linear, more) => box(text, { for: text, linear, ...more });

const FIRST = `<p><b class="nd-title">A ball goes up</b></p>
<p>It leaves the hand with this speed, in m/s:</p>
<p><span class="nd-slide" contenteditable="false" data-name="speed" data-min="0" data-max="30" data-step="0.5" data-value="12"></span>${GAP}</p>
<p>Its height after t seconds is ${answered('height(t):=speed*t-9.81*t^2/2', 'Done', { shows: 2 })}</p>
<p>It turns after ${answered('speed/9.81', '1.22324')} seconds, <i>where the slope is 0</i>.</p>
<p>There it is ${answered('height(speed/9.81)', '7.33945')} metres high.</p>
<p>The hand has it again after ${answered('2*speed/9.81', '2.44648')} seconds.</p>
<p>Exact answers stay exact: ${answered('solve(x^2-x=1,x)', 'x=(1-√(5))/2 or x=(√(5)+1)/2')}</p>
<p><br></p>`;

/** The variable or function that a text defines: `a:=5`, `5→a`, `Define f(x)=x`. */
function defined(text) {
    const [, name, brackets] =
        text.match(/^\s*(?:define\s+)?([\p{L}_][\p{L}\p{N}_]*)\s*(\([^()]*\))?\s*:=/iu) ??
        text.match(/^\s*define\s+([\p{L}_][\p{L}\p{N}_]*)\s*(\([^()]*\))?\s*=/iu) ??
        text.match(/→\s*([\p{L}_][\p{L}\p{N}_]*)\s*(\([^()]*\))?\s*$/u) ??
        [];
    return name && { name: name.toLowerCase(), formula: Boolean(brackets) };
}

const reads = (text, name) => (text.toLowerCase().match(/[\p{L}_][\p{L}\p{N}_]*/gu) ?? []).includes(name.toLowerCase());

/** An expression as the program sets it, or its text. */
function maths(text, mathml) {
    const out = make('span', { role: 'math', 'aria-label': text });
    try {
        out.innerHTML = setting.typeset?.(text, 17, 0) ?? '';
        if (out.childElementCount) out.className = 'nw-maths';
    } catch {
        // Its wasm has not started: this page is not in the window
    }
    if (!out.childElementCount && mathml) out.innerHTML = mathml;
    if (!out.childElementCount) out.textContent = text.replaceAll('*', '·').replaceAll('-', '−');
    return out;
}

const states = new WeakMap();

class Page {
    constructor(doc, text = FIRST) {
        this.doc = doc;
        this.paper = make('div', {
            className: 'nd-text',
            contentEditable: 'true',
            spellcheck: false,
            role: 'textbox',
            'aria-multiline': true,
            'aria-label': 'Notes'
        });
        this.root = make('div', { className: 'nd-page nd-notes' }, this.paper);
        this.queue = new Set();
        this.ran = new Set();
        this.write(text);
        this.steps = new Steps(
            () => ({ html: this.html(), at: this.place() }),
            ({ html, at }) => {
                this.where = null;
                this.write(html);
                this.go(at);
                // The variables go back too
                for (const { dataset } of this.sliders) this.doc.set(dataset.name, Number(dataset.value));
                const makers = this.boxes.filter(
                    ({ dataset: d }) => defined(d.text) && d.for === d.text && d.off === undefined
                );
                this.queued(...makers);
            }
        );
        this.listen();
        for (const slider of this.sliders) {
            const { name, value } = slider.dataset;
            if (doc.get(name) === undefined) doc.set(name, Number(value));
            else this.heard(name);
        }
        this.off = doc.on('change', (name) => this.heard(name));
    }

    // The text

    get boxes() {
        return [...this.paper.querySelectorAll('.nd-box')];
    }

    get sliders() {
        return [...this.paper.querySelectorAll('.nd-slide')];
    }

    /** The page as text for Undo: a box is its data, its look comes from `dress`. */
    html() {
        const copy = this.paper.cloneNode(true);
        for (const el of copy.querySelectorAll('.nd-box, .nd-slide')) el.replaceChildren();
        return copy.innerHTML;
    }

    write(html) {
        this.paper.innerHTML = html;
        this.boxes.forEach((el) => this.dress(el));
        this.sliders.forEach((el) => this.dressSlider(el));
    }

    /** The caret as the way to its node, for Undo. */
    place() {
        const { anchorNode: node, anchorOffset: offset } = getSelection();
        if (!node || !this.paper.contains(node)) return null;
        const way = [];
        for (let n = node; n !== this.paper; n = n.parentNode) way.unshift([...n.parentNode.childNodes].indexOf(n));
        return { way, offset };
    }

    go(at) {
        if (!at) {
            this.paper.focus({ preventScroll: true });
            return;
        }
        let node = this.paper;
        for (const i of at.way) node = node.childNodes[i] ?? node;
        const el = (node.closest ? node : node.parentElement).closest('.nd-box');
        if (el) {
            this.enter(el, true);
            return;
        }
        this.caret(node, Math.min(at.offset, node.length ?? node.childNodes.length));
    }

    caret(node, offset) {
        this.paper.focus({ preventScroll: true });
        getSelection().collapse(node, offset);
    }

    /** Before a change; typing in one place without a pause is one step. */
    mark(where) {
        const now = performance.now();
        if (!where || where !== this.where || now - this.typed > 800) this.steps.mark();
        this.where = where;
        this.typed = now;
    }

    /** Puts nodes in place of the selection. */
    put(...nodes) {
        const range = this.range?.startContainer.isConnected ? this.range : null;
        const at = range?.cloneRange() ?? document.createRange();
        if (!range) {
            at.selectNodeContents(this.paper.lastElementChild ?? this.paper);
            at.collapse(false);
        }
        at.deleteContents();
        const last = nodes.at(-1);
        const all = document.createDocumentFragment();
        all.append(...nodes);
        // An empty paragraph holds a br, which would stand behind what comes
        const home = at.startContainer;
        if (home.nodeType === 1 && home.childNodes.length === 1 && home.firstChild.nodeName === 'BR')
            home.replaceChildren();
        at.insertNode(all);
        this.caret(last, last.length ?? 0);
    }

    // Math boxes

    dress(el) {
        const { text = '', linear, mathml, error, sign = 1, shows = 0, off } = el.dataset;
        const fresh = el.dataset.for === text && text !== '';
        const input = this.entry(el);
        if (input.value !== text) input.value = text;
        input.style.width = `${Math.max(1, [...text].length) + 0.5}ch`;
        const parts = [];
        const tells = fresh && Number(shows) < 2;
        if (tells && error) parts.push(make('span', { className: 'nd-wrong', role: 'status' }, error));
        else if (tells && linear !== undefined) {
            if (Number(sign) && Number(shows) !== 1)
                parts.push(make('span', { className: 'nd-sign', 'aria-hidden': true }, SIGNS[sign]));
            parts.push(make('span', { className: 'nd-out', role: 'status' }, maths(linear, mathml)));
        }
        el.classList.toggle('nd-quiet', Number(shows) === 1 && fresh);
        el.classList.toggle('nd-off', off !== undefined);
        // The field itself stays where it is: one that moves loses the focus
        while (input.nextSibling) input.nextSibling.remove();
        if (text) input.after(maths(text));
        while (el.firstChild.nextSibling) el.firstChild.nextSibling.remove();
        el.append(...parts);
    }

    /** The field of a box, made at the first call. */
    entry(el) {
        if (!el.firstChild) {
            const typed = { spellcheck: false, autocomplete: 'off', autocapitalize: 'off' };
            const input = make('input', { type: 'text', ...typed, 'aria-label': 'Math box' });
            el.append(make('span', { className: 'nd-in' }, input));
        }
        return el.querySelector('input');
    }

    async evaluate(el) {
        const { text = '', digits, angle, shows } = el.dataset;
        if (!text.trim() || Number(shows) === 3) return;
        const settings = {};
        if (el.dataset.mode) settings.mode = el.dataset.mode;
        if (digits) settings.display = digits;
        if (angle) settings.angle = angle;
        this.running = el;
        this.ran.add(el);
        el.classList.add('nd-runs');
        const answer = await this.doc.evaluate(text, settings).catch((e) => ({ ok: false, error: e.message }));
        this.running = null;
        el.classList.remove('nd-runs');
        // It was changed or deleted in the meantime
        if (el.dataset.text !== text || !el.isConnected) return;
        const before = el.dataset.for === text ? el.dataset.linear : undefined;
        el.dataset.for = text;
        for (const key of ['linear', 'mathml', 'error']) delete el.dataset[key];
        if (answer.ok) {
            el.dataset.linear = answer.linear;
            if (answer.mathml) el.dataset.mathml = answer.mathml;
        } else el.dataset.error = answer.error || 'Error';
        el.dataset.notes = (answer.warnings ?? []).join('\n');
        this.dress(el);
        const told = el.querySelector('.nd-out, .nd-wrong');
        if (before === undefined && !still.matches)
            told?.animate({ opacity: [0, 1] }, { duration: 180, easing: 'ease-out' });
    }

    /** Runs the boxes that wait, each once, in the order of the page. */
    async work() {
        if (this.works) return;
        this.works = true;
        while (this.queue.size) {
            const next = this.boxes.find((el) => this.queue.has(el));
            if (!next) this.queue.clear();
            else {
                this.queue.delete(next);
                await this.evaluate(next);
            }
        }
        this.works = false;
        this.ran.clear();
    }

    queued(...boxes) {
        boxes.forEach((el) => this.queue.add(el));
        return this.work();
    }

    /** A variable has a new value, from a box here, a slider or another page. */
    heard(name) {
        const own = this.running && defined(this.running.dataset.text)?.name === name.toLowerCase();
        if (!own) this.ran.clear();
        for (const el of this.sliders) {
            const value = number(this.doc.get(name));
            if (el.dataset.name.toLowerCase() !== name.toLowerCase() || Number.isNaN(value) || el === this.slides)
                continue;
            el.dataset.value = value;
            this.dressSlider(el);
        }
        for (const el of this.boxes) {
            const { text = '', off } = el.dataset;
            if (off !== undefined || el.dataset.for !== text || el === this.running) continue;
            const makes = defined(text);
            if (makes?.name === name.toLowerCase() && !makes.formula) {
                // Another place gave the variable its value: the box keeps only the name, as in the program
                if (own) continue;
                el.dataset.text = el.dataset.for = name;
                this.queue.add(el);
            } else if (reads(text, name) && !this.ran.has(el) && !(makes?.name === name.toLowerCase()))
                this.queue.add(el);
        }
        this.work();
    }

    insertBox(text = '') {
        this.restore();
        this.mark();
        const selected = this.range && !this.range.collapsed ? this.range.toString().replaceAll(GAP, '').trim() : '';
        const holder = make('div');
        holder.innerHTML = box(text || selected);
        const el = holder.firstChild;
        this.dress(el);
        this.put(...holder.childNodes);
        this.enter(el, true);
        return el;
    }

    /** The caret goes into a box, at its end or its start. */
    enter(el, end) {
        const input = this.entry(el);
        input.focus({ preventScroll: true });
        const at = end ? input.value.length : 0;
        input.setSelectionRange(at, at);
    }

    leave(el, after) {
        let next = after ? el.nextSibling : el.previousSibling;
        if (next?.nodeType !== 3) {
            next = document.createTextNode(GAP);
            el[after ? 'after' : 'before'](next);
        }
        this.caret(next, after ? (next.data.startsWith(GAP) ? 1 : 0) : next.length);
    }

    /** Enter in a box: its answer, and at the end of the page a new empty box in the next paragraph. */
    accept(el, mode) {
        this.mark();
        this.calculate(el, mode);
        const rest = document.createRange();
        rest.setStartAfter(el);
        rest.setEndAfter(this.paper.lastChild);
        const more = rest.cloneContents();
        if (more.textContent.replaceAll(GAP, '').trim() || more.querySelector('.nd-box, .nd-slide')) return;
        const holder = make('p');
        holder.innerHTML = box('');
        this.dress(holder.firstChild);
        let line = el;
        while (line.parentNode !== this.paper) line = line.parentNode;
        while (line.nextSibling) line.nextSibling.remove();
        line.after(holder);
        this.enter(holder.firstChild);
        holder.scrollIntoView({ block: 'nearest' });
    }

    /** Evaluates by hand: `mode` is '' for Evaluate and 'Approximate'. */
    async calculate(el, mode = '') {
        if (mode) el.dataset.mode = mode;
        else delete el.dataset.mode;
        el.dataset.text = closed(el.dataset.text ?? '');
        this.ran.delete(el);
        await this.queued(el);
    }

    remove(el) {
        this.mark();
        this.leave(el, false);
        el.remove();
    }

    // Sliders

    dressSlider(el) {
        const { name, min, max, step, value } = el.dataset;
        let [label, input] = el.children;
        if (!input) {
            label = make('span');
            input = make('input', { type: 'range', min, max, step, 'aria-label': name });
            el.replaceChildren(label, input);
        }
        if (Number(input.value) !== Number(value)) input.value = value;
        label.textContent = `${name} = ${shown(Number(value))}`;
    }

    slide(el, value) {
        el.dataset.value = value;
        this.dressSlider(el);
        this.moves ||= requestAnimationFrame(() => {
            this.moves = 0;
            this.slides = el;
            this.doc.set(el.dataset.name, Number(el.dataset.value));
            this.slides = null;
        });
    }

    async insertSlider(old) {
        this.restore();
        const { name = '', value = 1, min = 0, max = 10, step = 0.1 } = old?.dataset ?? {};
        const got = await ask(this.root, 'Slider Settings', {
            fields: [
                { label: 'Variable:', value: name },
                { label: 'Value:', value: shown(Number(value)) },
                { label: 'Minimum:', value: shown(Number(min)) },
                { label: 'Maximum:', value: shown(Number(max)) },
                { label: 'Step Size:', value: shown(Number(step)) }
            ]
        });
        if (!got) return;
        const [variable, ...numbers] = got;
        const [now, low, high, by] = numbers.map(number);
        if (!/^\p{L}[\p{L}\p{N}_]*$/u.test(variable) || !(low < high) || !(by > 0) || Number.isNaN(now)) {
            await ask(this.root, 'Slider Settings', {
                text: 'A slider needs a variable name, a minimum below the maximum, and a step above 0.'
            });
            return;
        }
        this.mark();
        const el = old ?? make('span', { className: 'nd-slide', contentEditable: 'false' });
        Object.assign(el.dataset, {
            name: variable,
            min: low,
            max: high,
            step: by,
            value: Math.min(high, Math.max(low, now))
        });
        el.replaceChildren();
        this.dressSlider(el);
        if (!old) this.put(el, document.createTextNode(GAP));
        this.doc.set(variable, Number(el.dataset.value));
    }

    // Keys

    listen() {
        const { paper } = this;
        const own = (e) => e.target.closest?.('.nd-box');
        paper.addEventListener('beforeinput', (e) => {
            if (own(e) || e.target.closest?.('.nd-slide')) return;
            if (e.inputType.startsWith('history')) {
                e.preventDefault();
                this.steps[e.inputType === 'historyUndo' ? 'undo' : 'redo']();
                return;
            }
            this.mark(/^(insertText|delete)/.test(e.inputType) && paper);
        });
        paper.addEventListener('input', (e) => {
            const el = own(e);
            if (el) {
                this.mark(el);
                el.dataset.text = e.target.value;
                e.target.style.width = `${Math.max(1, [...e.target.value].length) + 0.5}ch`;
                // A changed input loses its result; the old one brings it back
                const stale = el.dataset.for !== el.dataset.text;
                el.querySelectorAll('.nd-out, .nd-sign, .nd-wrong').forEach((n) => (n.hidden = stale));
            } else if (e.target.type === 'range') {
                const slider = e.target.closest('.nd-slide');
                this.mark(slider);
                this.slide(slider, e.target.value);
            } else if (!paper.firstElementChild) {
                // All was deleted: the text needs a paragraph again
                paper.innerHTML = '<p><br></p>';
                this.caret(paper.firstChild, 0);
            }
        });
        paper.addEventListener('focusout', (e) => {
            const el = own(e);
            if (el && !this.works) this.dress(el);
        });
        paper.addEventListener('focusin', (e) => {
            this.box = own(e) ?? null;
        });
        this.remember = () => {
            const s = getSelection();
            if (
                !s.rangeCount ||
                !paper.contains(s.anchorNode) ||
                s.anchorNode.parentElement?.closest('.nd-box, .nd-slide')
            )
                return;
            this.range = s.getRangeAt(0).cloneRange();
            if (document.activeElement === paper) this.box = null;
        };
        document.addEventListener('selectionchange', this.remember);
        paper.addEventListener('paste', (e) => {
            if (e.target.closest?.('input')) return;
            e.preventDefault();
            this.mark();
            document.execCommand('insertText', false, e.clipboardData.getData('text/plain'));
        });
        paper.addEventListener('drop', (e) => e.preventDefault());
        paper.addEventListener('keydown', (e) => this.key(e));
        paper.addEventListener('dblclick', (e) => {
            const slider = e.target.closest('.nd-slide');
            if (slider) this.insertSlider(slider);
        });
        this.root.addEventListener('contextmenu', (e) => this.context(e));
        // A click below the text goes to its end
        this.root.addEventListener('pointerdown', (e) => {
            if (e.target !== this.root) return;
            e.preventDefault();
            this.focus(true);
        });
    }

    key(e) {
        if (this.steps.key(e)) return;
        const control = e.ctrlKey || e.metaKey;
        const el = e.target.closest?.('.nd-box');
        if (control && e.key.toLowerCase() === 'm') {
            e.preventDefault();
            if (!el) this.insertBox();
        } else if (el) this.boxKey(e, el, control);
        else if (e.target === this.paper && !control && !e.altKey && !e.shiftKey) {
            const after = e.key === 'ArrowRight';
            if (!after && e.key !== 'ArrowLeft' && e.key !== 'Backspace') return;
            const next = this.beside(after);
            if (!next) return;
            e.preventDefault();
            if (e.key === 'Backspace') this.remove(next);
            else if (next.matches('.nd-box')) this.enter(next, !after);
            else next.querySelector('input').focus({ preventScroll: true });
        }
    }

    boxKey(e, el, control) {
        const input = e.target;
        const { selectionStart: from, selectionEnd: to, value } = input;
        if (e.isComposing) return;
        if (e.key === 'Enter') this.accept(el, control ? 'Approximate' : '');
        else if (e.key === 'Escape') this.leave(el, true);
        else if (e.key === 'ArrowRight' && from === value.length && !e.shiftKey) this.leave(el, true);
        else if (e.key === 'ArrowLeft' && to === 0) this.leave(el, false);
        else if (e.key === 'Backspace' && !value) this.remove(el);
        else return;
        e.preventDefault();
    }

    /** The box or slider next to the caret, with nothing but a gap between. */
    beside(after) {
        const s = getSelection();
        if (!s.isCollapsed || !this.paper.contains(s.anchorNode)) return null;
        let { anchorNode: node, anchorOffset: at } = s;
        if (node.nodeType === 3) {
            const rest = after ? node.data.slice(at) : node.data.slice(0, at);
            if (rest.replaceAll(GAP, '')) return null;
            node = after ? node.nextSibling : node.previousSibling;
        } else node = node.childNodes[after ? at : at - 1];
        while (node?.nodeType === 3 && !node.data.replaceAll(GAP, ''))
            node = after ? node.nextSibling : node.previousSibling;
        return node?.matches?.('.nd-box, .nd-slide') ? node : null;
    }

    /** The selection before a menu took the focus. */
    restore() {
        // From a box, what comes stands behind it
        if (this.box?.isConnected) this.leave(this.box, true);
        if (document.activeElement === this.paper) this.remember();
        if (!this.range?.startContainer.isConnected) return;
        this.paper.focus({ preventScroll: true });
        const s = getSelection();
        s.removeAllRanges();
        s.addRange(this.range);
    }

    // Menus

    format(what, value) {
        this.restore();
        this.mark();
        document.execCommand('styleWithCSS', false, what.endsWith('Color'));
        document.execCommand(what, false, value);
    }

    comment(who) {
        this.restore();
        this.mark();
        const inside = document.createTextNode(this.range?.toString() || GAP);
        this.put(make('b', {}, `[${who}: `), inside, make('b', {}, ' ]'), document.createTextNode(GAP));
        this.caret(inside, inside.length);
    }

    async attributes(el) {
        const { shows = 0, sign = 1, digits = 'Auto', angle = 'Auto' } = el.dataset;
        const got = await ask(this.root, 'Math Box Attributes', {
            fields: [
                { label: 'Input & Output:', value: SHOWS[shows], options: SHOWS },
                { label: 'Insert Symbol:', value: SIGNS[sign], options: SIGNS },
                { label: 'Display Digits:', value: digits, options: DIGITS },
                { label: 'Angle:', value: angle, options: ANGLES }
            ]
        });
        if (!got) return;
        this.mark();
        Object.assign(el.dataset, {
            shows: SHOWS.indexOf(got[0]),
            sign: SIGNS.indexOf(got[1]),
            digits: got[2],
            angle: got[3]
        });
        for (const key of ['digits', 'angle']) if (el.dataset[key] === 'Auto') delete el.dataset[key];
        this.dress(el);
        if (el.dataset.for === el.dataset.text) await this.queued(el);
    }

    async replace(el) {
        await this.calculate(el);
        if (el.dataset.linear === undefined || el.dataset.for !== el.dataset.text) return;
        this.mark();
        el.dataset.text = el.dataset.linear;
        this.dress(el);
    }

    turn(off, ...boxes) {
        this.mark();
        for (const el of boxes) {
            if (off) el.dataset.off = '';
            else delete el.dataset.off;
            this.dress(el);
        }
        if (!off) this.queued(...boxes.filter((el) => el.dataset.for === el.dataset.text));
    }

    /** Puts a text into the box with the caret, or into a new one. */
    type(text) {
        const el = this.box?.isConnected ? this.box : this.insertBox();
        const input = this.entry(el);
        input.focus({ preventScroll: true });
        input.setRangeText(text, input.selectionStart, input.selectionEnd, 'end');
        input.dispatchEvent(new Event('input', { bubbles: true }));
        // The caret stands in the first brackets
        const at = input.selectionEnd - text.length + text.indexOf('(') + 1;
        if (text.includes('(')) input.setSelectionRange(at, at);
    }

    get menus() {
        const el = this.box?.isConnected ? this.box : null;
        const on = Boolean(el);
        const off = on && el.dataset.off !== undefined;
        const { boxes } = this;
        const call = (label, text) => ({ label, run: () => this.type(text) });
        const format = (label, what) => ({ label, run: () => this.format(what) });
        const colours = (what, none) => [
            ...(none ? [{ label: 'None', run: () => this.format(what, 'transparent') }] : []),
            ...COLOURS.map(([label, value]) => ({ label, run: () => this.format(what, value) }))
        ];
        return [
            {
                label: 'Actions',
                items: [
                    { label: 'Evaluate (Enter)', run: () => this.accept(el), enabled: on },
                    { label: 'Approximate (Ctrl+Enter)', run: () => this.accept(el, 'Approximate'), enabled: on },
                    { label: 'Evaluate & Replace', run: () => this.replace(el), enabled: on },
                    '-',
                    { label: 'Deactivate', run: () => this.turn(true, el), enabled: on && !off },
                    { label: 'Deactivate All', run: () => this.turn(true, ...boxes), enabled: boxes.length > 0 },
                    { label: 'Activate', run: () => this.turn(false, el), enabled: off },
                    { label: 'Activate All', run: () => this.turn(false, ...boxes), enabled: boxes.length > 0 }
                ]
            },
            {
                label: 'Insert',
                items: [
                    { label: 'Math Box (Ctrl+M)', run: () => this.insertBox(), enabled: !on },
                    {
                        label: 'Comment',
                        items: ['Teacher', 'Reviewer'].map((who) => ({ label: who, run: () => this.comment(who) }))
                    },
                    { label: 'Slider', run: () => this.insertSlider() }
                ]
            },
            {
                label: 'Format',
                items: [
                    { label: 'Fill color', items: colours('hiliteColor', true) },
                    { label: 'Text color', items: colours('foreColor') },
                    '-',
                    format('Bold text', 'bold'),
                    format('Italic text', 'italic'),
                    format('Underline text', 'underline'),
                    format('Strikethrough', 'strikeThrough'),
                    format('Superscript', 'superscript'),
                    format('Subscript', 'subscript')
                ]
            },
            {
                label: 'Math Box Options',
                items: [
                    { label: 'Math Box Attributes...', run: () => this.attributes(el), enabled: on },
                    '-',
                    {
                        label: 'Show Warning Info...',
                        run: () => ask(this.root, 'Warning', { text: el.dataset.notes }),
                        enabled: on && Boolean(el.dataset.notes)
                    },
                    {
                        label: 'Show Error...',
                        run: () => ask(this.root, 'Error', { text: el.dataset.error }),
                        enabled: on && Boolean(el.dataset.error)
                    }
                ]
            },
            {
                label: 'Calculations',
                items: [
                    { label: 'Define Variables', items: [call('Define Variables', ':='), call('Define', 'Define ')] },
                    {
                        label: 'Number',
                        items: [
                            call('Factor', 'factor()'),
                            call('Least Common Multiple', 'lcm(,)'),
                            call('Greatest Common Divisor', 'gcd(,)'),
                            call('Remainder', 'remain(,)'),
                            call('Round', 'round(,)')
                        ]
                    },
                    {
                        label: 'Algebra',
                        items: [
                            call('Solve', 'solve(,x)'),
                            call('Factor', 'factor()'),
                            call('Expand', 'expand()'),
                            call('Zeros', 'zeros(,x)')
                        ]
                    },
                    {
                        label: 'Calculus',
                        items: [
                            call('Derivative', 'derivative(,x)'),
                            call('Integral', '∫(,x)'),
                            call('Limit', 'limit(,x,0)'),
                            call('Sum', '∑(,k,1,n)')
                        ]
                    },
                    {
                        label: 'Statistics',
                        items: [
                            call('Mean', 'mean({})'),
                            call('Median', 'median({})'),
                            call('Normal Cdf', 'normCdf(,)')
                        ]
                    }
                ]
            }
        ];
    }

    context(e) {
        const slider = e.target.closest('.nd-slide');
        const el = e.target.closest('.nd-box');
        // A text has the browser's own menu, with Copy and Paste
        if (!slider && !el) return;
        e.preventDefault();
        if (el) this.box = el;
        const gone = { label: 'Delete', run: () => this.remove(slider ?? el) };
        const items = slider
            ? [{ label: 'Settings...', run: () => this.insertSlider(slider) }, gone]
            : [...this.menus[0].items.slice(0, 3), '-', this.menus[3].items[0], gone];
        popup(this.root, e.clientX, e.clientY, items);
    }

    focus(end) {
        if (!end && this.range?.startContainer.isConnected) return this.restore();
        if (matchMedia('(pointer: coarse)').matches && !end) return;
        const last = this.paper.lastElementChild ?? this.paper;
        this.caret(last, last.childNodes.length && last.lastChild.nodeName !== 'BR' ? last.childNodes.length : 0);
    }
}

/** `empty`: a new page, not the first one of the document. */
export function mount(root, doc, empty) {
    // The page of a document stays: it hears the variables while another page is open
    if (!empty && !states.has(doc)) states.set(doc, new Page(doc));
    const page = empty ? new Page(doc, '<p><br></p>') : states.get(doc);
    root.append(page.root);
    document.execCommand('defaultParagraphSeparator', false, 'p');
    return {
        resize() {},
        focus: () => page.focus(),
        box: () => page.insertBox(),
        get menus() {
            return page.menus;
        },
        undo: () => page.steps.undo(),
        redo: () => page.steps.redo(),
        destroy: () => {
            if (empty) page.off();
            page.root.remove();
        }
    };
}
