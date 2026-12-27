// Data & Statistics: the lists of the document as plots, with fits, movable lines and values.
import { ask, make, number, popup, shown } from './pages.js';
import { sheetOf } from './spreadsheet.js';
import { FITS, deviation, mean, median } from './fits.js';

const COLOURS = ['#1e91ff', '#ff9a33', '#008100', '#ff0100', '#fffe00', '#ff01ff', '#0001ff'];
const ONE = ['dot', 'box', 'histogram', 'normal'];
const TWO = ['scatter', 'line'];
const NAMED = ['dots', 'bars', 'pie'];
const KINDS = {
    dot: 'Dot Plot',
    box: 'Box Plot',
    histogram: 'Histogram',
    normal: 'Normal Probability Plot',
    scatter: 'Scatter Plot',
    line: 'XY Line Plot',
    dots: 'Dot Chart',
    bars: 'Bar Chart',
    pie: 'Pie Chart'
};
const SCALES = ['Frequency', 'Percent', 'Density'];
const PROMPT = 'Click to add variable';
const TURN = 2 * Math.PI;
const still = matchMedia('(prefers-reduced-motion: reduce)');
const dark = matchMedia('(prefers-color-scheme: dark)');

const mix = (a, b, t) => a + (b - a) * t;
const clamp = (v, low, high) => Math.min(Math.max(v, low), high);
const range = (n) => Array.from({ length: n }, (_, i) => i);
/** A place between 0 and 1 for a case, always the same. */
const spread = (i, k) => (Math.sin((i + 1) * 127.1 + k * 311.7) * 43758.5453) % 1;

/** `v` rounded down to 1, 2 or 5 × 10ⁿ. */
function nice(v) {
    const p = 10 ** Math.floor(Math.log10(v) + 1e-9);
    return (v / p >= 5 - 1e-9 ? 5 : v / p >= 2 - 1e-9 ? 2 : 1) * p;
}

/** Marks on an axis, at least `room` pixels apart. */
function marks(low, high, pixels, room, smallest = 0) {
    const least = Math.max(((high - low) * room) / pixels, smallest);
    const step = [1, 2, 2.5, 5, 10].map((k) => k * nice(least)).find((s) => s >= least * 0.999);
    if (!(step > 0) || !Number.isFinite(step)) return [];
    const first = Math.ceil(low / step - 1e-9);
    return range(Math.max(0, Math.floor(high / step + 1e-9) - first + 1)).map((k) =>
        Number(((first + k) * step).toPrecision(12))
    );
}

/** The window of an axis: the data and a tenth of its range at each end. */
function around(values) {
    const [low, high] = [Math.min(...values), Math.max(...values)];
    const pad = high > low ? (high - low) / 10 : Math.max(Math.abs(low), 1) / 10;
    return [low - pad, high + pad];
}

/** The default bins, width and first edge: a tenth of the range, rounded down to 1, 2 or 5 × 10ⁿ. */
function bins(values) {
    const [low, high] = [Math.min(...values), Math.max(...values)];
    const whole = values.every(Number.isInteger);
    if (high === low) return { width: 1, edge: low - 0.5 };
    const raw = (high - low) / 10;
    const width = nice(whole ? Math.max(1, Math.floor(raw)) : raw);
    const align = low >= 0 && low - width < 0 && !(whole && width === 1) ? 0 : low - width;
    return { width, edge: align + Math.floor((low - align) / width + 1e-9) * width };
}

/** The inverse of the standard normal distribution (Acklam), to about 1E−9. */
function quantile(p) {
    const a = [
        -39.69683028665376, 220.9460984245205, -275.9285104469687, 138.357751867269, -30.66479806614716,
        2.506628277459239
    ];
    const b = [-54.47609879822406, 161.5858368580409, -155.6989798598866, 66.80131188771972, -13.28068155288572, 1];
    const c = [
        -0.007784894002430293, -0.3223964580411365, -2.400758277161838, -2.549732539343734, 4.374664141464968,
        2.938163982698783
    ];
    const d = [0.007784695709041462, 0.3224671290700398, 2.445134137142996, 3.754408661907416, 1];
    const at = (k, x) => k.reduce((s, v) => s * x + v, 0);
    if (p > 0.5) return -quantile(1 - p);
    if (p < 0.02425) {
        const q = Math.sqrt(-2 * Math.log(p));
        return at(c, q) / at(d, q);
    }
    const q = p - 0.5;
    return (at(a, q * q) * q) / at(b, q * q);
}

const states = new WeakMap();
const first = () => ({
    x: 'length',
    y: 'period',
    kind: 'scatter',
    window: null,
    objects: [{ type: 'fit', name: 'Power' }],
    selected: 0,
    scale: 'Frequency',
    bins: null,
    whiskers: false,
    joined: false
});

class Page {
    constructor(root, doc, empty) {
        this.doc = doc;
        this.sheet = sheetOf(doc);
        if (!states.has(doc)) states.set(doc, { ...first(), ...doc.first?.plot });
        this.state = empty ? { ...first(), x: null, y: null, kind: 'cases', objects: [] } : states.get(doc);
        this.canvas = make('canvas', { role: 'img', tabIndex: 0 });
        this.ctx = this.canvas.getContext('2d');
        const axis = (name, side) =>
            make('button', {
                type: 'button',
                className: `nd-axis nd-${side}`,
                'aria-haspopup': 'menu',
                onclick: () => this.pick(name)
            });
        this.names = { x: axis('x', 'below'), y: axis('y', 'beside') };
        this.says = make('div', { className: 'nd-said', role: 'status' });
        this.root = make('div', { className: 'nd-page nd-stats' }, this.canvas, this.names.x, this.names.y, this.says);
        root.append(this.root);
        this.off = doc.on('change', () => this.root.isConnected && this.changed());
        this.look = () => this.resize();
        dark.addEventListener('change', this.look);
        this.listen();
        this.resize();
    }

    // Data

    /** The lists of the document by name, those of the spreadsheet first. */
    get lists() {
        const names = [...this.sheet.columns.map((c) => c.name), ...(this.doc.names?.() ?? [])].filter(Boolean);
        return [...new Map(names.map((n) => [n.toLowerCase(), n])).values()].filter((n) => this.list(n)?.length);
    }

    list(name) {
        const list = name ? this.doc.get(name) : null;
        return Array.isArray(list) ? list : null;
    }

    /** What the page plots now. */
    read() {
        const { state } = this;
        for (const axis of ['x', 'y']) if (state[axis] && !this.list(state[axis])) state[axis] = null;
        const [x, y] = [this.list(state.x), this.list(state.y)];
        const one = x && y ? null : (x ?? y);
        const words = (list) => list?.some((v) => typeof v === 'string');
        this.upright = Boolean(!x && y);
        if (!x && !y) state.kind = 'cases';
        else if (one) {
            if (words(one)) state.kind = NAMED.includes(state.kind) ? state.kind : 'dots';
            else if (!ONE.includes(state.kind)) state.kind = 'dot';
        } else if (!TWO.includes(state.kind)) state.kind = 'scatter';
        const { kind } = state;
        const cases = [];
        if (kind === 'cases') {
            const n = Math.min(200, Math.max(0, ...this.lists.map((l) => this.list(l).length)));
            for (const i of range(n)) cases.push({ i });
        } else if (one)
            one.forEach(
                (v, i) =>
                    v !== null && (words(one) || Number.isFinite(v)) && cases.push({ i, x: words(one) ? String(v) : v })
            );
        else x.forEach((v, i) => Number.isFinite(v) && Number.isFinite(y[i]) && cases.push({ i, x: v, y: y[i] }));
        this.cases = cases;
        this.xs = cases.map((c) => c.x);
        this.ys = cases.map((c) => c.y);
        this.arrange();
        this.window ??= state.window ?? this.whole();
        state.window = this.window;
        for (const o of state.objects) o.now = this.compute(o);
    }

    /** The height of each case over the axis, the bars and the quartiles. */
    arrange() {
        const { state, cases, xs } = this;
        const order = cases.map((_, k) => k).sort((a, b) => (xs[a] < xs[b] ? -1 : xs[a] > xs[b] ? 1 : a - b));
        this.words = [];
        this.bars = [];
        if (NAMED.includes(state.kind)) {
            this.words = [...new Set(xs)].sort();
            this.bars = this.words.map((name, k) => ({ low: k, high: k + 1, all: 0, colour: COLOURS[k % 7], name }));
            for (const c of cases) {
                c.at = this.words.indexOf(c.x);
                c.level = this.bars[c.at].all++;
            }
        } else if (state.kind === 'histogram' && cases.length) {
            const { width, edge } = state.bins ?? bins(xs);
            const from = edge + Math.floor((Math.min(...xs) - edge) / width + 1e-9) * width;
            for (const k of order) {
                const at = Math.floor((xs[k] - from) / width + 1e-9);
                while (this.bars.length <= at && this.bars.length < 2000) {
                    const low = from + this.bars.length * width;
                    this.bars.push({ low, high: low + width, all: 0, colour: COLOURS[0] });
                }
                if (this.bars[at]) cases[k].level = this.bars[at].all++;
                cases[k].at = at;
            }
            const per = { Frequency: 1, Percent: 100 / cases.length, Density: 1 / (cases.length * width) }[state.scale];
            this.per = per;
            this.bins = { width, edge };
        } else if (state.kind === 'normal') {
            order.forEach((k, i) => (cases[k].level = quantile((i + 0.5) / cases.length)));
        } else if (state.kind === 'box' && cases.length) {
            const sorted = order.map((k) => xs[k]);
            const half = sorted.length >> 1;
            const [q1, q3] =
                sorted.length > 1
                    ? [median(sorted.slice(0, half)), median(sorted.slice(-half))]
                    : [sorted[0], sorted[0]];
            const reach = state.whiskers ? Infinity : 1.5 * (q3 - q1);
            const inside = sorted.filter((v) => v >= q1 - reach && v <= q3 + reach);
            this.box = [inside[0], q1, median(sorted), q3, inside.at(-1)];
            cases.forEach((c) => (c.out = c.x < inside[0] || c.x > inside.at(-1)));
        }
    }

    /** The window around all data. */
    whole() {
        const { state, xs, ys, cases, bars } = this;
        const top = Math.max(1, ...bars.map((b) => b.all));
        if (!cases.length || state.kind === 'cases' || state.kind === 'pie') return [0, 1, 0, 1];
        if (state.kind === 'histogram') {
            const { width } = this.bins;
            const normal = state.objects.find((o) => o.type === 'normal');
            const peak = Math.max(
                top * this.per,
                (cases.length > 1 && normal && this.compute(normal).f(mean(xs))) || 0
            );
            return [bars[0].low - width / 2, bars.at(-1).high + width / 2, 0, 1.15 * peak];
        }
        if (NAMED.includes(state.kind)) return [0, bars.length, 0, 1.1 * top];
        if (state.kind === 'normal') return [...around(xs), ...around(cases.map((c) => c.level))];
        return TWO.includes(state.kind) ? [...around(xs), ...around(ys)] : [...around(xs), 0, 1];
    }

    compute(object) {
        const { type, name } = object;
        const { xs, ys } = this;
        if (type === 'fit') return FITS[name](xs, ys);
        if (type === 'line') {
            const { m, b } = object;
            const tail = shown(b);
            return { f: (x) => m * x + b, text: `${name}(x):=${shown(m)}·x${b ? `+${tail}`.replace('+−', '−') : ''}` };
        }
        if (type === 'function') return { f: (x) => this.sampled(object, x), text: `${name}(x):=${object.text}` };
        if (type === 'normal') {
            if (this.state.kind !== 'histogram') return null;
            const [m, s] = [mean(xs), deviation(xs)];
            const factor = this.per * xs.length * this.bins.width;
            return {
                f: (x) => (factor * Math.exp(-((x - m) ** 2) / (2 * s * s))) / (s * Math.sqrt(TURN)),
                text: `${shown(factor)}·normPdf(x,${shown(m)},${shown(s)})`
            };
        }
        const at = object.of === 'mean' ? mean(xs) : object.of === 'median' ? median(xs) : object.at;
        return { at, text: `${object.text ?? `${object.of}(${this.state.x ?? this.state.y})`} := ${shown(at)}` };
    }

    get sums() {
        return this.state.objects.filter((o) => o.squares && o.now?.f);
    }

    // Changes

    /** The document has other lists. */
    changed() {
        if (this.waits) return;
        this.waits = requestAnimationFrame(() => {
            this.waits = 0;
            this.refresh(this.held ? 0 : 160);
        });
    }

    refresh(time = 420) {
        this.read();
        this.label();
        this.animate(time);
    }

    /** The plot goes to other data or another type; `keep` leaves the window. */
    plot(change, keep = false) {
        const before = [this.state.x, this.state.y, this.state.kind].join();
        Object.assign(this.state, change);
        if (before !== [this.state.x, this.state.y, this.state.kind].join()) {
            const two = this.list(this.state.x) && this.list(this.state.y);
            if ('x' in change || 'y' in change) {
                this.state.bins = null;
                this.state.objects = this.state.objects.filter(
                    (o) => (two ? ['fit', 'line', 'function'] : ['value']).includes(o.type) && !o.at
                );
                this.state.selected = null;
            }
            this.case = null;
        }
        if (!keep) this.window = this.state.window = null;
        this.refresh();
    }

    add(object) {
        this.state.selected = this.state.objects.push(object) - 1;
        this.case = null;
        this.refresh();
    }

    remove() {
        this.state.objects.splice(this.state.selected, 1);
        this.state.selected = null;
        this.refresh();
    }

    choose(k) {
        this.state.selected = k;
        this.animate(120);
    }

    get chosen() {
        return this.state.objects[this.state.selected];
    }

    zoom(win, time = 260) {
        if (!(win[1] > win[0] && win[3] > win[2]) || !win.every(Number.isFinite)) return;
        this.window = this.state.window = win;
        this.state.objects.filter((o) => o.type === 'function').forEach((o) => this.sample(o));
        this.animate(time);
    }

    /** Twice or half the window, `at` in place. */
    scale(by, [u, v] = this.middle, sides = [true, this.free]) {
        const [a, b, c, d] = this.window;
        const about = (low, high, at, on) => (on ? [at - (at - low) * by, at + (high - at) * by] : [low, high]);
        const up = this.free ? about(c, d, v, sides[1]) : [c, sides[1] ? mix(c, d, by) : d];
        this.zoom([...about(a, b, u, sides[0]), ...up]);
    }

    /** The vertical axis has numbers of its own, not counts from 0. */
    get free() {
        return TWO.includes(this.state.kind) || this.state.kind === 'normal';
    }

    get middle() {
        const [a, b, c, d] = this.window;
        return [(a + b) / 2, (c + d) / 2];
    }

    /** The values of a typed function over the window, all from the engine in one answer. */
    async sample(object) {
        const [a, b] = this.window;
        const steps = 240;
        const [from, by] = [a - (b - a) / 2, (2 * (b - a)) / steps];
        const plain = (v) => shown(v, 10);
        // With complex answers a place without a real value is one gap, not an error of the whole list
        const { ok, linear, error } = await this.doc.evaluate(
            `seq(approx(${object.text}),x,${plain(from)},${plain(from + steps * by)},${plain(by)})`,
            { complex: 'Rectangular' }
        );
        if (!ok) return error;
        object.points = { from, by, values: linear.slice(1, -1).split(',').map(number) };
        this.animate(0);
        return null;
    }

    sampled({ points }, x) {
        if (!points) return NaN;
        const at = (x - points.from) / points.by;
        const k = Math.floor(at);
        return mix(points.values[k] ?? NaN, points.values[k + 1] ?? NaN, at - k);
    }

    // Drawing

    resize() {
        const { canvas, root } = this;
        const [width, height] = [root.clientWidth, root.clientHeight];
        if (!width || !height) return;
        const sharp = devicePixelRatio || 1;
        if (canvas.width !== Math.round(width * sharp) || canvas.height !== Math.round(height * sharp)) {
            canvas.width = Math.round(width * sharp);
            canvas.height = Math.round(height * sharp);
        }
        this.width = width;
        this.height = height;
        this.sharp = sharp;
        const style = getComputedStyle(root);
        this.text = style.color;
        this.page = style.backgroundColor;
        this.font = style.fontFamily;
        this.refresh(0);
    }

    /** The plot's place: left, right and bottom; its top is 0. */
    get frame() {
        const { kind } = this.state;
        const small = this.width < 520;
        const side = this.free || (this.bars.length && kind !== 'pie' && kind !== 'dots') || this.upright;
        const foot = kind !== 'cases' && kind !== 'pie';
        // Room for the longest number beside the axis
        const numbers =
            side && !this.upright ? marks(...this.window.slice(2), this.height, 44).map((v) => shown(v)) : [];
        const long = Math.max(0, ...numbers.map((text) => text.length)) * 7.5 + 14;
        return {
            left: (small ? 26 : 32) + (side ? Math.max(small ? 34 : 42, long) : 0),
            right: this.width,
            foot:
                this.height -
                (small ? 26 : 30) -
                (foot && !(this.upright && !this.bars.length && kind !== 'normal') ? 24 : 0)
        };
    }

    animate(time = 0) {
        this.goal = this.window;
        this.from = this.shows ?? this.window;
        this.was = this.places ?? [];
        this.wasBars = this.drawnBars ?? [];
        // A new number of cases or bars has no old places to come from
        this.start = performance.now();
        this.time = still.matches ? 0 : time;
        this.running ||= requestAnimationFrame(() => this.step());
        if (!this.time) {
            cancelAnimationFrame(this.running);
            this.running = 0;
            this.draw(1);
        }
    }

    step() {
        this.running = 0;
        const part = this.time ? clamp((performance.now() - this.start) / this.time, 0, 1) : 1;
        this.draw(1 - (1 - part) ** 3);
        if (part < 1) this.running ||= requestAnimationFrame(() => this.step());
    }

    /** A place in the window, `u` along the axis of the list, as pixels. */
    px(u, v) {
        const { left, right, foot } = this.room;
        const [a, b, c, d] = this.shows;
        if (this.upright) return [left + ((v - c) / (d - c)) * (right - left), foot - ((u - a) / (b - a)) * foot];
        return [left + ((u - a) / (b - a)) * (right - left), foot - ((v - c) / (d - c)) * foot];
    }

    /** The place in the window at a pixel. */
    at(x, y) {
        const { left, right, foot } = this.room;
        const [a, b, c, d] = this.shows;
        const [over, up] = [(x - left) / (right - left), (foot - y) / foot];
        return this.upright ? [mix(a, b, up), mix(c, d, over)] : [mix(a, b, over), mix(c, d, up)];
    }

    ink(part) {
        this.ctx.globalAlpha = part;
        return this.text;
    }

    draw(part) {
        const { ctx, state, cases, width, height } = this;
        const { kind } = state;
        this.room = this.frame;
        const { left, right, foot } = this.room;
        const long = this.upright ? foot : right - left;
        this.shows = this.goal.map((v, i) => mix(this.from[i], v, part));
        ctx.setTransform(this.sharp, 0, 0, this.sharp, 0, 0);
        ctx.clearRect(0, 0, width, height);
        ctx.fillStyle = this.ink(0.11);
        ctx.fillRect(0, 0, left, height);
        ctx.fillRect(left, foot, width - left, height - foot);
        ctx.globalAlpha = 1;
        ctx.lineWidth = 1;
        this.axes();
        ctx.save();
        ctx.beginPath();
        ctx.rect(left, 0, right - left, foot);
        ctx.clip();

        // Bars, boxes and slices
        const { drawnBars } = this;
        this.drawnBars = [];
        if (kind === 'histogram' || kind === 'bars') this.columns(part);
        if (kind === 'pie') this.slices(part);
        const middle = 0.5;
        const thick = clamp((this.upright ? right - left : foot) * 0.22, 24, 80);
        if (kind === 'box' && cases.length) {
            const [low, q1, half, q3, high] = this.box;
            const grown = drawnBars && !drawnBars.box ? part : 1;
            this.drawnBars.box = true;
            const line = (u0, s0, u1, s1) => {
                const [p, q] = [this.px(u0, middle), this.px(u1, middle)];
                const shift = this.upright ? [1, 0] : [0, 1];
                ctx.moveTo(p[0] + shift[0] * s0, p[1] + shift[1] * s0);
                ctx.lineTo(q[0] + shift[0] * s1, q[1] + shift[1] * s1);
            };
            const h = (thick / 2) * grown;
            const [p, q] = [this.px(q1, middle), this.px(q3, middle)];
            ctx.fillStyle = COLOURS[0];
            if (this.upright) ctx.fillRect(p[0] - h, q[1], 2 * h, p[1] - q[1]);
            else ctx.fillRect(p[0], p[1] - h, q[0] - p[0], 2 * h);
            ctx.beginPath();
            line(q1, -h, q3, -h);
            line(q1, h, q3, h);
            line(q1, -h, q1, h);
            line(q3, -h, q3, h);
            line(low, 0, q1, 0);
            line(q3, 0, high, 0);
            line(low, -h / 3, low, h / 3);
            line(high, -h / 3, high, h / 3);
            ctx.strokeStyle = this.text;
            ctx.stroke();
            ctx.beginPath();
            line(half, -h, half, h);
            ctx.lineWidth = 2;
            ctx.stroke();
            ctx.lineWidth = 1;
        }

        // The place of each case, and on the way to it
        const radius = clamp(Math.min(width / 95, 700 / (4 * Math.sqrt(cases.length + 1))), 3, 8);
        this.radius = radius;
        const stacks = {};
        const slots = Math.max(8, Math.floor(long / (2 * radius)));
        const deep = kind === 'dot' ? {} : null;
        if (deep) {
            for (const c of cases) {
                const [a, b] = this.goal;
                c.slot = Math.round(((c.x - a) / (b - a)) * slots);
                c.level = deep[c.slot] ??= 0;
                deep[c.slot]++;
            }
        }
        const room = (this.upright ? right - left : foot) - 2 * radius;
        const tall = Math.max(
            1,
            ...Object.values(deep ?? stacks),
            ...(kind === 'dots' ? this.bars.map((b) => b.all) : [])
        );
        const rise = Math.min(2 * radius, room / tall);
        const target = (c) => {
            if (kind === 'cases')
                return [
                    mix(left + 20, right - 90, Math.abs(spread(c.i, 1))),
                    mix(20, foot - 20, Math.abs(spread(c.i, 2))),
                    1
                ];
            if (TWO.includes(kind) || kind === 'normal') return [...this.px(c.x, c.y ?? c.level), 1];
            if (kind === 'dot' || kind === 'dots') {
                const [x, y] = this.px(kind === 'dots' ? c.at + 0.5 : c.x, 0);
                const up = radius + 1 + c.level * rise;
                return this.upright ? [x + up, y, 1] : [x, y - up, 1];
            }
            if (kind === 'box') return [...this.px(c.x, middle), c.out ? 1 : 0];
            if (kind === 'pie') return [...(this.wedge?.[c.at] ?? [left, foot]), 0];
            const bar = this.bars[c.at];
            return bar
                ? [...this.px((bar.low + bar.high) / 2, (c.level + 0.5) * (kind === 'bars' ? 1 : this.per)), 0]
                : [left, foot, 0];
        };
        this.places = [];
        for (const c of cases) {
            const to = target(c);
            const old = this.was[c.i];
            this.places[c.i] =
                old && part < 1 ? to.map((v, k) => mix(old[k], v, part)) : part < 1 ? [to[0], to[1], to[2] * part] : to;
        }

        if ((kind === 'line' || state.joined) && TWO.includes(kind)) {
            ctx.beginPath();
            cases.forEach((c, k) => ctx[k ? 'lineTo' : 'moveTo'](...this.places[c.i]));
            ctx.strokeStyle = this.text;
            ctx.stroke();
        }
        if (kind === 'normal' && cases.length > 1) {
            const [m, s] = [mean(this.xs), deviation(this.xs)];
            this.curve((x) => (x - m) / s, 2);
            this.write(`y = (x−${shown(m)})/${shown(s)}`.replace('−−', '+'), right - 10, foot * 0.62, 'right');
        }

        // Fits, lines and values; the selected one thick, with its label
        state.objects.forEach((o, k) => {
            if (!o.now) return;
            const on = k === state.selected;
            o.seen = Math.max(o.seen ?? 0, part);
            ctx.globalAlpha = o.seen;
            if (o.now.f) this.curve(o.now.f, on ? 2 : 1);
            else {
                const [p, q] = [this.px(o.now.at, this.shows[2]), this.px(o.now.at, this.shows[3])];
                ctx.beginPath();
                ctx.moveTo(...p);
                ctx.lineTo(...q);
                ctx.lineWidth = on ? 2 : 1;
                ctx.strokeStyle = this.text;
                ctx.stroke();
                ctx.lineWidth = 1;
            }
            ctx.globalAlpha = 1;
        });
        for (const o of this.sums) this.squares(o);

        const chosen = this.case;
        ctx.strokeStyle = this.text;
        cases.forEach((c) => {
            const [x, y, alpha] = this.places[c.i];
            if (alpha < 0.01 && c.i !== chosen) return;
            const on = c.i === chosen;
            ctx.globalAlpha = on ? 1 : alpha;
            ctx.beginPath();
            ctx.arc(x, y, on ? radius + 2.5 : radius, 0, TURN);
            ctx.fillStyle = kind === 'dots' ? this.bars[c.at].colour : COLOURS[0];
            ctx.fill();
            ctx.lineWidth = on ? 2 : 1;
            ctx.stroke();
        });
        ctx.lineWidth = 1;
        ctx.globalAlpha = 1;
        const placed = this.objectLabel();
        this.caseLabel(placed);
        ctx.restore();
        if (kind === 'cases' && !cases.length)
            this.write('No lists in this problem', (left + right) / 2, foot / 2, 'center');
    }

    axes() {
        const { ctx, state } = this;
        const { left, right, foot } = this.room;
        const [a, b, c, d] = this.shows;
        const { kind } = state;
        if (kind === 'cases' || kind === 'pie') return;
        const [strong, thin, middle] = [[], [], []];
        ctx.font = `13px ${this.font}`;
        ctx.textBaseline = 'middle';
        const flat = (y, zero) => (zero ? middle : thin).push([left, y, right, y]);
        const steep = (x, zero) => (zero ? middle : thin).push([x, 0, x, foot]);
        const names = [];
        const along = (u, text, grid = true) => {
            const [x, y] = this.px(u, c);
            if (this.upright) {
                if (y < 6 || y > foot - 4) return;
                if (grid) flat(Math.round(y) + 0.5, u === 0);
                strong.push([left - 5, Math.round(y) + 0.5, left, Math.round(y) + 0.5]);
                names.push([text, left - 9, y, 'right']);
            } else {
                if (x < left + 2 || x > right - 4) return;
                if (grid) steep(Math.round(x) + 0.5, u === 0);
                strong.push([Math.round(x) + 0.5, foot, Math.round(x) + 0.5, foot + 5]);
                names.push([text, clamp(x, left, right - ctx.measureText(text).width / 2 - 3), foot + 15, 'center']);
            }
        };
        const long = this.upright ? foot : right - left;
        if (NAMED.includes(kind)) this.words.forEach((name, k) => along(k + 0.5, name, false));
        else for (const v of marks(a, b, long, this.upright ? 44 : 70)) along(v, shown(v));
        const counts = kind === 'histogram' || kind === 'bars';
        if (this.free || counts) {
            const whole = kind === 'bars' || (counts && state.scale === 'Frequency') ? 1 : 0;
            for (const v of marks(c, d, this.upright ? right - left : foot, this.upright ? 70 : 44, whole)) {
                const [x, y] = this.px(a, v);
                const text = shown(v) + (kind === 'histogram' && state.scale === 'Percent' ? '%' : '');
                if (this.upright) {
                    if (x < left + 2 || x > right - 8) continue;
                    steep(Math.round(x) + 0.5, false);
                    strong.push([Math.round(x) + 0.5, foot, Math.round(x) + 0.5, foot + 5]);
                    names.push([text, x, foot + 15, 'center']);
                } else {
                    if (y < 6 || y > foot + 1) continue;
                    flat(Math.round(y) + 0.5, v === 0 && this.free);
                    strong.push([left - 5, Math.round(y) + 0.5, left, Math.round(y) + 0.5]);
                    names.push([text, left - 9, y, 'right']);
                }
            }
        }
        strong.push([left - 0.5, 0, left - 0.5, foot], [left, foot + 0.5, right, foot + 0.5]);
        for (const [part, lines] of [
            [0.12, thin],
            [0.45, middle],
            [0.85, strong]
        ]) {
            ctx.beginPath();
            for (const [x0, y0, x1, y1] of lines) {
                ctx.moveTo(x0, y0);
                ctx.lineTo(x1, y1);
            }
            ctx.strokeStyle = this.ink(part);
            ctx.stroke();
        }
        ctx.globalAlpha = 0.85;
        ctx.fillStyle = this.text;
        for (const [text, x, y, side] of names) {
            ctx.textAlign = side;
            ctx.fillText(text, x, y);
        }
        ctx.globalAlpha = 1;
    }

    columns(part) {
        const { ctx, state } = this;
        const per = state.kind === 'bars' ? 1 : this.per;
        const gap = state.kind === 'bars' ? 0.18 : 0;
        const same = this.wasBars.length === this.bars.length;
        ctx.strokeStyle = this.text;
        this.bars.forEach((bar, k) => {
            const tall = mix(same ? this.wasBars[k] : 0, bar.all, part);
            this.drawnBars.push(tall);
            const [x0, y0] = this.px(bar.low + gap, 0);
            const [x1, y1] = this.px(bar.high - gap, tall * per);
            const box = [Math.min(x0, x1), Math.min(y0, y1), Math.abs(x1 - x0), Math.abs(y1 - y0)].map(Math.round);
            ctx.fillStyle = bar.colour;
            ctx.fillRect(...box);
            ctx.lineWidth = this.bar === k ? 3 : 1;
            ctx.strokeRect(box[0] + 0.5, box[1] + 0.5, box[2], box[3]);
        });
        ctx.lineWidth = 1;
        if (this.bar != null && this.bars[this.bar]) {
            const bar = this.bars[this.bar];
            const [x, y] = this.px((bar.low + bar.high) / 2, bar.all * per);
            const text = bar.name ? `${bar.name}: ${bar.all}` : `[${shown(bar.low)}, ${shown(bar.high)}): ${bar.all}`;
            this.write(text, clamp(x, this.room.left + 60, this.room.right - 60), Math.max(12, y - 12), 'center');
        }
    }

    slices(part) {
        const { ctx } = this;
        const { left, right, foot } = this.room;
        const [x, y] = [(left + right) / 2, foot / 2];
        const r = 0.35 * Math.min(right - left, foot);
        const all = this.cases.length;
        const grown = this.wasBars.pie ? 1 : part;
        this.drawnBars.pie = true;
        this.wedge = [];
        let angle = 0;
        this.bars.forEach((bar, k) => {
            const end = angle + (bar.all / all) * TURN * grown;
            ctx.beginPath();
            ctx.moveTo(x, y);
            ctx.arc(x, y, r, angle, end);
            ctx.closePath();
            ctx.fillStyle = bar.colour;
            ctx.fill();
            ctx.lineWidth = this.bar === k ? 3 : 1;
            ctx.strokeStyle = this.text;
            ctx.stroke();
            ctx.lineWidth = 1;
            const half = (angle + end) / 2;
            this.wedge.push([x + 0.6 * r * Math.cos(half), y + 0.6 * r * Math.sin(half)]);
            const text = this.bar === k ? `${bar.name}: ${bar.all} (${shown((100 * bar.all) / all, 4)}%)` : bar.name;
            const over = Math.cos(half);
            if (grown === 1)
                this.write(
                    text,
                    x + (r + 12) * over,
                    y + (r + 14) * Math.sin(half),
                    over < -0.2 ? 'right' : over > 0.2 ? 'left' : 'center'
                );
            angle = end;
        });
        this.pie = { x, y, r };
    }

    curve(f, thick) {
        const { ctx } = this;
        const [a, b] = this.shows;
        const steps = Math.ceil((this.upright ? this.room.foot : this.room.right - this.room.left) / 2);
        ctx.beginPath();
        let pen = false;
        for (let i = 0; i <= steps; i++) {
            const u = mix(a, b, i / steps);
            const v = f(u);
            if (!Number.isFinite(v)) {
                pen = false;
                continue;
            }
            const [x, y] = this.px(u, v);
            ctx[pen ? 'lineTo' : 'moveTo'](clamp(x, -1e4, 1e5), clamp(y, -1e4, 1e5));
            pen = true;
        }
        ctx.lineWidth = thick;
        ctx.lineJoin = 'round';
        ctx.strokeStyle = this.text;
        ctx.stroke();
        ctx.lineWidth = 1;
    }

    /** A square from each point to the line, on the side where it stays clear of the line. */
    squares({ now }) {
        const { ctx } = this;
        ctx.beginPath();
        for (const { x, y } of this.cases) {
            const [px, py] = this.px(x, y);
            const [, line] = this.px(x, now.f(x));
            const side = Math.abs(py - line);
            const rising = now.f(x + 1e-6 * (Math.abs(x) || 1)) > now.f(x);
            const right = rising === py > line;
            ctx.rect(right ? px : px - side, Math.min(py, line), side, side);
        }
        ctx.strokeStyle = this.ink(0.6);
        ctx.stroke();
        ctx.globalAlpha = 1;
    }

    /** Text over the plot, with the page's colour behind it. */
    write(text, x, y, side) {
        const { ctx } = this;
        ctx.font = `14px ${this.font}`;
        ctx.textAlign = side;
        ctx.textBaseline = 'middle';
        const wide = ctx.measureText(text).width;
        ctx.globalAlpha = 0.86;
        ctx.fillStyle = this.page;
        ctx.fillRect(x - 4 - { left: 0, center: wide / 2, right: wide }[side], y - 10, wide + 8, 20);
        ctx.globalAlpha = 1;
        ctx.fillStyle = this.text;
        ctx.fillText(text, x, y);
    }

    /** The label of the selected line at the right edge, on the free side of the curve. */
    objectLabel() {
        const { ctx, chosen } = this;
        const { left, right, foot } = this.room;
        if (!chosen?.now) return null;
        const { now } = chosen;
        const lines = [now.text];
        if (chosen.squares && now.f)
            lines.push(`Sum of squares = ${shown(this.cases.reduce((s, { x, y }) => s + (y - now.f(x)) ** 2, 0))}`);
        else if (now.score) lines.push(now.score);
        ctx.font = `14px ${this.font}`;
        const wide = Math.max(...lines.map((l) => ctx.measureText(l).width));
        if (!now.f) {
            const [x, y] = this.px(now.at, this.shows[3]);
            if (this.upright) this.write(lines[0], right - 10, clamp(y - 12, 12, foot - 12), 'right');
            else {
                const fits = x + 10 + wide < right;
                this.write(
                    lines[0],
                    fits ? x + 10 : x - 10,
                    18 + 20 * (this.state.selected % 3),
                    fits ? 'left' : 'right'
                );
            }
            return null;
        }
        // The height with the fewest points and curves behind the label, near the end of its own curve
        const tall = 20 * lines.length;
        const [start, end] = [this.at(right - wide - 20, 0)[0], this.at(right - 4, 0)[0]];
        const curves = this.state.objects
            .filter((o) => o.now?.f)
            .map((o) => range(12).map((k) => this.px(0, o.now.f(mix(start, end, k / 11)))[1]));
        const own = clamp(this.px(0, now.f(end))[1], 0, foot) || 0;
        const cost = (y) => {
            const inside = (h) => h > y - 16 && h < y + tall - 4;
            const dots = this.cases.filter(
                ({ i }) => this.places[i][0] > right - wide - 24 && inside(this.places[i][1])
            ).length;
            return 4 * dots + curves.flat().filter(inside).length + Math.abs(y - own) / 150;
        };
        const ys = range(Math.max(1, Math.floor((foot - tall) / 8))).map((k) => 14 + 8 * k);
        const y = ys.reduce((best, h) => (cost(h) < cost(best) ? h : best));
        lines.forEach((l, i) => this.write(l, right - 10, y + 20 * i, 'right'));
        return [Math.max(left, right - wide - 10), y - 12, right, y + tall];
    }

    /** The values of the case at hand. */
    caseLabel(taken) {
        const c = this.cases.find(({ i }) => i === this.case);
        if (!c || this.state.kind === 'cases') return;
        const [x, y] = this.places[c.i];
        const text = this.told(c);
        const { ctx } = this;
        ctx.font = `14px ${this.font}`;
        const wide = ctx.measureText(text).width;
        const { left, right } = this.room;
        const at = clamp(x, left + wide / 2 + 8, right - wide / 2 - 8);
        const hits = (h) => taken && at + wide / 2 > taken[0] && h + 10 > taken[1] && h - 10 < taken[3];
        const over = y - this.radius - 16;
        this.write(text, at, over < 12 || hits(over) ? y + this.radius + 18 : over, 'center');
    }

    told(c) {
        const text = (v) => (typeof v === 'number' ? shown(v) : v);
        return c.y === undefined ? text(c.x) : `(${text(c.x)}, ${text(c.y)})`;
    }

    /** The names on the axes and the text for a screen reader. */
    label() {
        const { state, names } = this;
        const counts = state.kind === 'histogram' ? state.scale : state.kind === 'bars' ? 'Frequency' : null;
        const free = this.upright ? 'x' : 'y';
        for (const axis of ['x', 'y']) {
            const title = !state[axis] && axis === free ? counts : null;
            names[axis].textContent = state[axis] ?? title ?? PROMPT;
            names[axis].classList.toggle('nd-unset', !state[axis]);
            names[axis].setAttribute(
                'aria-label',
                `${axis === 'x' ? 'Horizontal' : 'Vertical'} axis: ${state[axis] ?? PROMPT}`
            );
        }
        const of = [state.x, state.y].filter(Boolean).join(', ');
        const now = this.chosen?.now;
        const kind = KINDS[state.kind] ?? 'Cases';
        this.canvas.setAttribute(
            'aria-label',
            `${kind}${of && ` of ${of}`}, ${this.cases.length} cases${now ? `. ${now.text}` : ''}`
        );
    }

    // Input

    pick(axis) {
        const { state } = this;
        const box = this.names[axis].getBoundingClientRect();
        const items = this.lists.map((name) => ({
            label: name,
            checked: state[axis] === name,
            run: () => this.variable(axis, name)
        }));
        if (state[axis]) items.unshift({ label: '<none>', run: () => this.variable(axis, null) });
        if (!items.length) items.push({ label: '<none>', enabled: false });
        popup(
            this.root,
            axis === 'x' ? box.left : box.right + 4,
            axis === 'x' ? box.top - 34 * items.length - 14 : box.top,
            items
        );
    }

    variable(axis, name) {
        const { state } = this;
        const other = axis === 'x' ? 'y' : 'x';
        const words = (n) => this.list(n)?.some((v) => typeof v === 'string');
        const change = { [axis]: name };
        // Names on one axis and a second list have no plot here: the older list goes
        if (name && state[other] && (words(name) || words(state[other]))) change[other] = null;
        this.plot(change);
    }

    /** What lies at a pixel: a case, a line or a bar. */
    under(x, y, near) {
        const { state } = this;
        const { left, foot } = this.room;
        if (x < left || y > foot) return { band: y > foot && x >= left ? 'x' : x < left && y <= foot ? 'y' : null };
        let best = near + this.radius;
        let found = null;
        for (const { i } of this.cases) {
            const [px, py, alpha] = this.places[i];
            const away = Math.hypot(px - x, py - y);
            if (alpha > 0.5 && away < best) [best, found] = [away, i];
        }
        if (found !== null) return { case: found };
        const [u] = this.at(x, y);
        const object = state.objects.findLastIndex(({ now }) => {
            if (!now) return false;
            if (!now.f) {
                const p = this.px(now.at, 0);
                return Math.abs(this.upright ? p[1] - y : p[0] - x) < near;
            }
            const [d0, d1] = [-2, 2].map((d) => this.px(this.at(x + d, y)[0], now.f(this.at(x + d, y)[0])));
            const slope = (d1[1] - d0[1]) / 4;
            return Math.abs(this.px(u, now.f(u))[1] - y) / Math.hypot(1, slope) < near;
        });
        if (object >= 0) return { object };
        if (state.kind === 'pie') {
            const { x: cx, y: cy, r } = this.pie;
            if (Math.hypot(x - cx, y - cy) > r) return {};
            const share = (((Math.atan2(y - cy, x - cx) + TURN) % TURN) / TURN) * this.cases.length;
            let all = 0;
            return { bar: this.bars.findIndex((b) => (all += b.all) >= share) };
        }
        if (this.drawnBars.length) {
            const v = this.at(x, y)[1];
            const per = state.kind === 'bars' ? 1 : this.per;
            const bar = this.bars.findIndex((b) => u >= b.low && u < b.high && v <= b.all * per);
            if (bar >= 0) return { bar };
        }
        return {};
    }

    /** Whether the list of an axis takes other values; a list from a formula does not. */
    movable(axis) {
        const list = this.list(this.state[axis]);
        return Boolean(list && !list.computed);
    }

    /** A value with the digits that a pixel can tell apart. */
    rounded(value, perPixel) {
        const digits = clamp(-Math.floor(Math.log10(Math.abs(perPixel)) + 1e-9), 0, 12);
        return Number(value.toFixed(digits));
    }

    move(i, u, v) {
        const { state } = this;
        const [a, b, c, d] = this.shows;
        const { left, right, foot } = this.room;
        const two = TWO.includes(state.kind);
        const along = this.upright ? 'y' : 'x';
        const set = (axis, value, perPixel) => {
            if (!this.movable(axis)) return;
            const list = [...this.list(state[axis])];
            list[i] = this.rounded(value, perPixel);
            this.doc.set(state[axis], list);
        };
        set(along, u, (b - a) / (this.upright ? foot : right - left));
        if (two) set('y', v, (d - c) / foot);
    }

    listen() {
        const { canvas } = this;
        const place = (e) => {
            const box = canvas.getBoundingClientRect();
            return [e.clientX - box.left, e.clientY - box.top];
        };
        const near = (e) => (e.pointerType === 'mouse' ? 6 : 18);
        const holds = (hit) => {
            const { type } = this.state.objects[hit.object] ?? {};
            return (
                hit.band ||
                type === 'line' ||
                type === 'value' ||
                (hit.case !== undefined && (this.movable('x') || this.movable('y')))
            );
        };
        canvas.addEventListener(
            'touchstart',
            (e) => {
                const hit = this.under(...place(e.touches[0]), 18);
                if ((holds(hit) && !hit.band) || this.tool) e.preventDefault();
            },
            { passive: false }
        );
        canvas.addEventListener('pointerdown', (e) => {
            if (e.button || this.held) return;
            const [x, y] = place(e);
            const hit = this.under(x, y, near(e));
            canvas.setPointerCapture(e.pointerId);
            if (this.tool) {
                const sides = hit.band
                    ? [(hit.band === 'x') !== this.upright, (hit.band === 'y') !== this.upright]
                    : [true, true];
                this.scale(this.tool === 'in' ? 0.5 : 2, this.at(x, y), sides);
                return;
            }
            this.case = hit.case ?? null;
            this.bar = hit.bar ?? null;
            if (!hit.band)
                this.choose(
                    hit.object ?? (hit.case === undefined && hit.bar === undefined ? null : this.state.selected)
                );
            if (hit.case !== undefined) this.say(hit.case);
            if (holds(hit))
                this.held = {
                    ...hit,
                    x,
                    y,
                    window: this.window,
                    object: this.state.objects[hit.object],
                    first: true,
                    at: this.at(x, y)
                };
            this.animate(0);
        });
        canvas.addEventListener('pointermove', (e) => {
            const [x, y] = place(e);
            if (this.held) {
                this.next = [x, y];
                this.pulls ||= requestAnimationFrame(() => {
                    this.pulls = 0;
                    if (this.held) this.pull(...this.next);
                });
                return;
            }
            if (this.tool || e.pointerType !== 'mouse') return;
            const hit = this.under(x, y, 6);
            canvas.style.cursor = holds(hit)
                ? hit.band === 'x'
                    ? 'ew-resize'
                    : hit.band === 'y'
                      ? 'ns-resize'
                      : 'grab'
                : '';
            const over = hit.case ?? null;
            if (over !== this.case && (over !== null || !this.kept)) {
                this.case = over;
                this.animate(0);
            }
        });
        const end = () => {
            if (this.held && this.next && !this.pulls) this.next = null;
            this.held = null;
            canvas.style.cursor = this.tool ? `zoom-${this.tool}` : '';
        };
        canvas.addEventListener('pointerup', end);
        canvas.addEventListener('pointercancel', end);
        canvas.addEventListener('contextmenu', (e) => {
            e.preventDefault();
            const hit = this.under(...place(e), 8);
            if (hit.object !== undefined) this.choose(hit.object);
            popup(this.root, e.clientX, e.clientY, this.context(hit));
        });
        canvas.addEventListener('keydown', (e) => this.key(e));
    }

    pull(x, y) {
        const { held } = this;
        if (held.first && Math.hypot(x - held.x, y - held.y) < 3) return;
        const first = held.first;
        held.first = false;
        this.canvas.style.cursor = 'grabbing';
        const [u, v] = this.at(x, y);
        if (held.band) {
            this.axis(held, x, y);
        } else if (held.case !== undefined) {
            if (first) this.sheet.steps.mark();
            this.move(held.case, u, v);
        } else {
            const { object, at } = held;
            const [a, b] = this.window;
            if (object.type === 'value') {
                delete object.of;
                delete object.text;
                object.text = 'v1';
                object.at = this.rounded(u, (b - a) / 1000);
            } else {
                held.line ??= {
                    m: object.m,
                    b: object.b,
                    end: at[0] < mix(a, b, 1 / 3) ? b : at[0] > mix(a, b, 2 / 3) ? a : null
                };
                const { m, b: height, end } = held.line;
                if (end === null) object.b = height + v - at[1] - m * (u - at[0]);
                else if (Math.abs(u - end) > (b - a) / 50) {
                    // Near an end the line turns about the other one
                    const pivot = m * end + height;
                    object.m = (v - pivot) / (u - end);
                    object.b = pivot - object.m * end;
                }
            }
            this.refresh(0);
        }
    }

    /** A drag on an axis: its middle moves the window, its ends stretch it. */
    axis(held, x, y) {
        const { left, right, foot } = this.room;
        const [a, b, c, d] = held.window;
        const flat = held.band === 'x';
        const along = flat !== this.upright;
        if (!along && !this.free) return;
        const [low, high] = along ? [a, b] : [c, d];
        const [from, to] = flat
            ? [(held.x - left) / (right - left), (x - left) / (right - left)]
            : [1 - held.y / foot, 1 - y / foot];
        const size = high - low;
        let now = [low - (to - from) * size, high - (to - from) * size];
        if (from > 0.75 && to > 0.05) now = [low, low + (size * from) / to];
        if (from < 0.25 && to < 0.95) now = [high - (size * (1 - from)) / (1 - to), high];
        this.zoom(along ? [...now, c, d] : [a, b, ...now], 0);
    }

    say(i) {
        const c = this.cases.find((k) => k.i === i);
        if (c && this.state.kind !== 'cases') this.says.textContent = this.told(c);
    }

    key(e) {
        if (this.sheet.steps.key(e)) return;
        const { cases } = this;
        const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key];
        if (e.key === 'Escape' && (this.tool || this.case != null)) {
            this.use(null);
            this.case = null;
        } else if (e.key === 'Delete' && this.chosen) this.remove();
        else if (by && e.shiftKey && this.case != null) {
            const c = cases.find((k) => k.i === this.case);
            const [a, b, low, high] = this.window;
            this.sheet.steps.mark();
            this.move(c.i, c.x + (by[0] * (b - a)) / 100, (c.y ?? 0) + (by[1] * (high - low)) / 100);
            requestAnimationFrame(() => this.say(c.i));
        } else if (by?.[0] && cases.length) {
            const order = [...cases].sort((p, q) => (p.x < q.x ? -1 : p.x > q.x ? 1 : p.i - q.i));
            const now = order.findIndex((c) => c.i === this.case);
            this.case = order[now < 0 ? 0 : clamp(now + by[0], 0, order.length - 1)].i;
            this.kept = true;
            this.say(this.case);
        } else return;
        e.preventDefault();
        this.animate(0);
    }

    /** Zoom – In and Zoom – Out wait for clicks until Escape. */
    use(tool) {
        this.tool = tool;
        this.canvas.style.cursor = tool ? `zoom-${tool}` : '';
    }

    // Menus

    async value() {
        const name = this.state.x ?? this.state.y;
        const got = await ask(this.root, 'Plot Value', { fields: [{ label: 'v1:=', value: `max(${name})` }] });
        if (!got?.[0]) return;
        const { ok, linear, error } = await this.doc.evaluate(`approx(${got[0]})`);
        const at = number(linear);
        if (!ok || Number.isNaN(at))
            return ask(this.root, 'Error', { text: ok ? 'The value is not a number.' : String(error) });
        this.add({ type: 'value', text: got[0], at });
    }

    async function() {
        const taken = this.state.objects.filter((o) => o.type === 'function').map((o) => o.name);
        const name = range(99)
            .map((k) => `f${k + 1}`)
            .find((n) => !taken.includes(n));
        const got = await ask(this.root, 'Plot Function', { fields: [{ label: `${name}(x):=`, value: '' }] });
        if (!got?.[0]) return;
        const object = { type: 'function', name, text: got[0] };
        const error = await this.sample(object);
        if (error) return ask(this.root, 'Error', { text: String(error) });
        this.add(object);
    }

    line() {
        const [a, b, c, d] = this.window;
        const taken = this.state.objects.map((o) => o.name);
        const name = range(99)
            .map((k) => `m${k + 1}`)
            .find((n) => !taken.includes(n));
        const m = (1.25 * (d - c)) / (b - a);
        this.add({ type: 'line', name, m, b: (c + d) / 2 - (m * (a + b)) / 2 });
    }

    async windowSettings() {
        const names = this.free ? ['XMin:', 'XMax:', 'YMin:', 'YMax:'] : ['XMin:', 'XMax:'];
        const got = await ask(this.root, 'Window Settings', {
            fields: names.map((label, i) => ({ label, value: shown(this.window[i]) }))
        });
        if (!got) return;
        const values = got.map(number);
        if (values.some(Number.isNaN) || values[0] >= values[1] || values[2] >= values[3]) {
            return ask(this.root, 'Error', { text: 'Each maximum must be above its minimum.' });
        }
        this.zoom([...values, ...this.window.slice(values.length)]);
    }

    async binSettings() {
        const { width, edge } = this.bins;
        const got = await ask(this.root, 'Histogram Properties', {
            fields: [
                { label: 'Width:', value: shown(width) },
                { label: 'Alignment:', value: shown(edge) }
            ]
        });
        const [w, at] = (got ?? []).map(number);
        if (!got) return;
        const size = Math.max(...this.xs) - Math.min(...this.xs);
        if (!(w > 0) || Number.isNaN(at) || size / w > 1000)
            return ask(this.root, 'Error', { text: 'The width must be above 0 and give at most 1000 bins.' });
        this.plot({ bins: { width: w, edge: at } });
    }

    get windowItems() {
        const plots = this.cases.length > 0 && !['cases', 'pie', 'bars', 'dots'].includes(this.state.kind);
        return [
            { label: 'Window Settings...', run: () => this.windowSettings(), enabled: plots },
            { label: 'Zoom – Data', run: () => this.zoom(this.whole()), enabled: plots },
            { label: 'Zoom – In', run: () => this.use('in'), enabled: plots },
            { label: 'Zoom – Out', run: () => this.use('out'), enabled: plots }
        ];
    }

    kinds(list) {
        const { state } = this;
        const [x, y] = [this.list(state.x), this.list(state.y)];
        const words = [x, y].some((l) => l?.some((v) => typeof v === 'string'));
        const fits = { one: Boolean(x) !== Boolean(y) && !words, two: Boolean(x && y), named: words };
        return list.map((kind) => ({
            label: KINDS[kind],
            checked: state.kind === kind,
            run: () => this.plot({ kind }),
            enabled: fits[ONE.includes(kind) ? 'one' : TWO.includes(kind) ? 'two' : 'named']
        }));
    }

    get squaresItem() {
        const o = this.chosen;
        const two = TWO.includes(this.state.kind) && Boolean(o?.now?.f);
        return {
            label: o?.squares ? 'Hide Residual Squares' : 'Show Residual Squares',
            enabled: two,
            run: () => {
                o.squares = !o.squares;
                this.animate(0);
            }
        };
    }

    get normalItem() {
        const at = this.state.objects.findIndex((o) => o.type === 'normal');
        return {
            label: at < 0 ? 'Show Normal PDF' : 'Hide Normal PDF',
            enabled: this.state.kind === 'histogram' && this.cases.length > 1,
            run: () => {
                if (at < 0) {
                    this.add({ type: 'normal' });
                    // The whole curve shows
                    const all = this.whole();
                    if (all[3] > this.window[3]) this.zoom([...this.window.slice(0, 3), all[3]]);
                    return;
                }
                this.state.selected = at;
                this.remove();
            }
        };
    }

    get menus() {
        const { state } = this;
        const two = TWO.includes(state.kind);
        const { chosen } = this;
        const one = ONE.includes(state.kind) && state.kind !== 'normal' && this.cases.length > 0;
        const flip = (key) => () => this.plot({ [key]: !state[key] }, true);
        const statistic = (label, of) => ({ label, run: () => this.add({ type: 'value', of }) });
        return [
            { label: 'Plot Type', items: [...this.kinds(ONE), '-', ...this.kinds(TWO), '-', ...this.kinds(NAMED)] },
            {
                label: 'Plot Properties',
                items: [
                    {
                        label: state.joined ? 'Hide Connecting Lines' : 'Connect Data Points',
                        run: flip('joined'),
                        enabled: state.kind === 'scatter'
                    },
                    {
                        label: 'Histogram Properties',
                        enabled: state.kind === 'histogram',
                        items: [
                            {
                                label: 'Histogram Scale',
                                items: SCALES.map((scale) => ({
                                    label: scale,
                                    checked: state.scale === scale,
                                    run: () => this.plot({ scale })
                                }))
                            },
                            {
                                label: 'Bin Settings',
                                items: [{ label: 'Equal Bin Width', run: () => this.binSettings() }]
                            }
                        ]
                    },
                    {
                        label: state.whiskers ? 'Show Box Plot Outliers' : 'Extend Box Plot Whiskers',
                        run: flip('whiskers'),
                        enabled: state.kind === 'box'
                    },
                    '-',
                    { label: 'Add X Variable', run: () => this.pick('x') },
                    { label: 'Remove X Variable', run: () => this.variable('x', null), enabled: Boolean(state.x) },
                    { label: 'Add Y Variable', run: () => this.pick('y') },
                    { label: 'Remove Y Variable', run: () => this.variable('y', null), enabled: Boolean(state.y) },
                    '-',
                    {
                        label: 'Clear All',
                        run: () => this.plot({ x: null, y: null }),
                        enabled: Boolean(state.x || state.y)
                    }
                ]
            },
            {
                label: 'Analyze',
                items: [
                    { label: 'Remove', run: () => this.remove(), enabled: Boolean(chosen) },
                    '-',
                    { label: 'Add Movable Line', run: () => this.line(), enabled: two },
                    {
                        label: 'Lock Intercept at Zero',
                        enabled: chosen?.type === 'line' && chosen.b !== 0,
                        run: () => {
                            chosen.b = 0;
                            this.refresh();
                        }
                    },
                    { label: 'Plot Function', run: () => this.function(), enabled: two },
                    {
                        label: 'Regression',
                        enabled: two,
                        items: Object.keys(FITS).map((name) => {
                            const at = state.objects.findIndex((o) => o.type === 'fit' && o.name === name);
                            return {
                                label: `${at < 0 ? 'Show' : 'Hide'} ${name}`,
                                enabled: at >= 0 || (two && FITS[name](this.xs, this.ys) !== null),
                                run: () => {
                                    if (at < 0) return this.add({ type: 'fit', name });
                                    state.selected = at;
                                    this.remove();
                                }
                            };
                        })
                    },
                    { label: 'Residuals', enabled: this.squaresItem.enabled, items: [this.squaresItem] },
                    '-',
                    {
                        label: 'Plot Value',
                        enabled: one,
                        items: [
                            statistic('Mean', 'mean'),
                            statistic('Median', 'median'),
                            { label: 'Value...', run: () => this.value() }
                        ]
                    },
                    this.normalItem
                ]
            },
            { label: 'Window/Zoom', items: this.windowItems }
        ];
    }

    context(hit) {
        const { state } = this;
        const zoom = { label: 'Zoom', items: this.windowItems };
        if (hit.object !== undefined) return [{ label: 'Remove', run: () => this.remove() }, this.squaresItem];
        if (hit.band) {
            const axis = hit.band;
            return [
                { label: state[axis] ? 'Change Variable' : 'Add Variable', run: () => this.pick(axis) },
                { label: 'Remove Variable', run: () => this.variable(axis, null), enabled: Boolean(state[axis]) },
                zoom
            ];
        }
        const kinds = (list) => this.kinds(list).filter((k) => !k.checked && k.enabled);
        return [...kinds([...ONE, ...TWO, ...NAMED]), '-', zoom];
    }

    destroy() {
        cancelAnimationFrame(this.running);
        cancelAnimationFrame(this.waits);
        this.off?.();
        dark.removeEventListener('change', this.look);
        this.root.remove();
    }
}

/** `empty`: a new page, not the first one of the document. */
export function mount(root, doc, empty) {
    const page = new Page(root, doc, empty);
    return {
        resize: () => page.resize(),
        focus: () => page.canvas.focus({ preventScroll: true }),
        get menus() {
            return page.menus;
        },
        undo: () => page.sheet.steps.undo(),
        redo: () => page.sheet.steps.redo(),
        destroy: () => page.destroy()
    };
}
