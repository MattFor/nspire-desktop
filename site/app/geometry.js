// Geometry: the program's own figures (geo/, from its nspire-geo) with their tools and a pointer to drag them.
import { Steps, ask, make, number, popup, shown } from './pages.js';
import init, { Plane, sides } from './geo.js';

await init({ module_or_path: new URL('geo_bg.wasm', import.meta.url) });

const TURN = 2 * Math.PI;
const SKY = '#1e91ff';
const [POINT, LINE, RAY, SEGMENT, VECTOR, CIRCLE, ARC, POLYGON, ELLIPSE, CURVE] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
const STRAIGHT = [LINE, RAY, SEGMENT, VECTOR];
const ROUND = [CIRCLE, ARC, ELLIPSE];
const CLOSED = [CIRCLE, ELLIPSE, POLYGON];
const still = matchMedia('(prefers-reduced-motion: reduce)');
const dark = matchMedia('(prefers-color-scheme: dark)');
const clamp = (v, low, high) => Math.min(Math.max(v, low), high);
const range = (n) => Array.from({ length: n }, (_, i) => i);
const ending = (n) => (typeof n === 'number' ? n : NaN);

/**
 * The tools. `takes` tells what each click takes: a point (made where there is none), or an object of these kinds.
 * `makes` gives the objects for the picks: `[kind, on, numbers]`.
 */
const three = (name, hint, kind) => ({ name, hint, takes: ['point', 'point', 'point'], makes: (on) => [[kind, on]] });
const two = (name, hint, kind) => ({ name, hint, takes: ['point', 'point'], makes: (on) => [[kind, on]] });
/** Two points, or the ends of a segment. */
const ends = (name, hint, kind) => ({
    name,
    hint,
    takes: ['point', 'point'],
    short: true,
    makes: (on) => [[kind, on]]
});
const image = (name, hint, kind, second) => ({ name, hint, takes: ['object', second], makes: (on) => [[kind, on]] });
const TOOLS = {
    point: { name: 'Point', hint: 'click a place or an object', takes: ['point'], makes: () => [] },
    'point-on': { name: 'Point On', hint: 'click a place on an object', takes: ['on'], makes: () => [] },
    intersection: { name: 'Intersection Point(s)', hint: 'click two objects', takes: ['path', 'path'] },
    line: two('Line', 'click two points', 'line'),
    segment: two('Segment', 'click two endpoints', 'segment'),
    ray: two('Ray', 'click the start, then a second point', 'ray'),
    tangent: { name: 'Tangent', hint: 'click a circle, an arc or a conic', takes: ['round'] },
    vector: two('Vector', 'click the start, then the end', 'vector'),
    'circle-arc': three('Circle arc', 'click the start, a point on the arc and the end', 'circle-arc'),
    circle: { name: 'Circle', hint: 'click the centre, then the radius', takes: ['point', 'radius'] },
    triangle: three('Triangle', 'click three corners', 'triangle'),
    rectangle: three('Rectangle', 'click two corners, then the height', 'rectangle'),
    polygon: { name: 'Polygon', hint: 'click the corners, then the first one again', takes: [] },
    'regular-polygon': {
        name: 'Regular Polygon',
        hint: 'click the centre and a corner, then turn for the sides',
        takes: ['point', 'point', 'turn']
    },
    ellipse: three('Ellipse', 'click both foci, then a point on the ellipse', 'ellipse'),
    parabola: {
        name: 'Parabola',
        hint: 'click the focus, then the vertex or a line',
        takes: ['point', 'line or point']
    },
    hyperbola: three('Hyperbola', 'click both foci, then a point on the hyperbola', 'hyperbola'),
    conic: {
        name: 'Conic by Five Points',
        hint: 'click five points',
        takes: Array(5).fill('point'),
        makes: (on) => [['conic', on]]
    },
    length: { ...ends('Length', 'click a segment, a circle or a polygon, or two points'), measures: true },
    area: { name: 'Area', hint: 'click a circle, an ellipse or a polygon', takes: ['closed'], measures: true },
    slope: { name: 'Slope', hint: 'click a line, a ray, a segment or a vector', takes: ['straight'], measures: true },
    angle: { ...three('Angle', 'click three points, the corner second'), measures: true },
    perpendicular: {
        name: 'Perpendicular',
        hint: 'click a line, then a point',
        takes: ['straight', 'point'],
        makes: (on) => [['perpendicular', on]]
    },
    parallel: {
        name: 'Parallel',
        hint: 'click a line, then a point',
        takes: ['straight', 'point'],
        makes: (on) => [['parallel', on]]
    },
    bisector: ends('Perpendicular Bisector', 'click a segment or two points', 'bisector'),
    'angle-bisector': three('Angle Bisector', 'click three points, the corner second', 'angle-bisector'),
    midpoint: ends('Midpoint', 'click a segment or two points', 'midpoint'),
    locus: {
        name: 'Locus',
        hint: 'click the point or object to follow, then the point that runs along its path',
        takes: ['object', 'driver'],
        makes: ([traced, driver]) => [['locus', [driver, traced]]]
    },
    compass: {
        name: 'Compass',
        hint: 'click a segment for the radius, then the centre',
        takes: ['segment', 'point'],
        makes: ([segment, centre]) => [['circle-segment', [centre, segment]]]
    },
    symmetry: image('Symmetry', 'click the object, then the centre', 'symmetry', 'point'),
    reflection: {
        name: 'Reflection',
        hint: 'click the line, then the object',
        takes: ['straight', 'object'],
        makes: ([line, of]) => [['reflection', [of, line]]]
    },
    translation: image('Translation', 'click the object, then a vector', 'translation', 'vector'),
    rotation: {
        ...image('Rotation', 'click the object, then the centre', 'rotation', 'point'),
        asks: 'Angle in degrees:'
    },
    dilation: { ...image('Dilation', 'click the object, then the centre', 'dilation', 'point'), asks: 'Factor:' },
    text: { name: 'Text', hint: 'click a place, then type the text', takes: ['place'] },
    'hide-show': { name: 'Hide/Show', hint: 'click objects to hide them or to show them again', takes: ['object'] }
};
const TAKES = {
    straight: STRAIGHT,
    round: ROUND,
    closed: CLOSED,
    segment: [SEGMENT],
    vector: [VECTOR],
    path: [...STRAIGHT, ...ROUND, POLYGON],
    on: [...STRAIGHT, ...ROUND, POLYGON]
};

/** A paper circle, a point, and the fold that brings a point of the edge to it; the folds together wrap a conic. */
const FOLDS = [
    { kind: 'point', on: [], n: [0, 0] },
    { kind: 'circle-radius', on: [0], n: [3] },
    { kind: 'point', on: [], n: [1.5, 0], big: true },
    { kind: 'point-on', on: [1], n: [1.05] },
    { kind: 'bisector', on: [2, 3], n: [], hidden: true },
    { kind: 'locus', on: [3, 4], n: [], colour: SKY }
];

const states = new WeakMap();

class Page {
    constructor(root, doc, empty) {
        this.doc = doc;
        this.first = !empty && !states.has(doc);
        const fresh = (items) => ({ items, notes: [], centre: [0, 0], half: 5.8, scale: true });
        if (this.first) states.set(doc, fresh(structuredClone(doc.first?.items ?? FOLDS)));
        this.state = empty ? fresh([]) : states.get(doc);
        this.steps = this.state.steps ??= new Steps(
            () => structuredClone([this.state.items, this.state.notes]),
            ([items, notes]) => Object.assign(this.state, { items, notes })
        );
        this.canvas = make('canvas', { role: 'img', tabIndex: 0 });
        this.ctx = this.canvas.getContext('2d');
        this.hint = make('div', { className: 'nd-hint', role: 'status' });
        this.root = make('div', { className: 'nd-page nd-geometry' }, this.canvas, this.hint);
        root.append(this.root);
        this.picks = [];
        this.look = () => this.resize();
        dark.addEventListener('change', this.look);
        this.listen();
        this.rebuild();
        this.resize();
        if (this.first && !still.matches) this.grow();
    }

    // The figure

    /** Makes the figure again from the page's objects; a removed one leaves its place, so the numbers stay. */
    rebuild(extra = []) {
        const old = this.plane;
        this.plane = new Plane();
        old?.free();
        for (const { kind, on, n, gone } of [...this.state.items, ...extra])
            this.enter(gone ? 'point' : kind, gone ? [] : on, gone ? [0, 0] : n);
        this.read();
    }

    enter(kind, on, n = []) {
        return this.plane.add(kind, Uint32Array.from(on), Float64Array.from(n));
    }

    /** The shapes of now, by the number of their object. */
    read() {
        const flat = this.plane.shapes();
        this.shapes = new Map();
        for (let i = 0; i < flat.length;) {
            const [id, kind, size] = flat.subarray(i, i + 3);
            this.shapes.set(id, { kind, n: flat.subarray(i + 3, i + 3 + size) });
            i += 3 + size;
        }
    }

    add(kind, on = [], n = [], more = {}) {
        const id = this.enter(kind, on, n);
        this.state.items.push({ kind, on, n, ...more, born: performance.now() });
        this.read();
        return id;
    }

    remove(ids) {
        for (const id of ids) {
            const all = [id, ...this.plane.children(id)];
            all.forEach((k) => (this.state.items[k].gone = true));
        }
        this.state.notes = this.state.notes.filter(({ on }) => !on?.some((k) => this.state.items[k].gone));
        this.over = this.chosen = null;
        this.rebuild();
        this.draw();
    }

    /** Where a free point or a point on an object is now, for the page's own list. */
    keep(id) {
        const item = this.state.items[id];
        const { n } = this.shapes.get(id) ?? {};
        if (!n) return;
        if (item.kind === 'point') item.n = [n[0], n[1]];
        else if (item.kind === 'point-on') item.n = [this.plane.place(item.on[0], n[0], n[1]) ?? item.n[0]];
    }

    // The view

    get unit() {
        return Math.min(this.width, (this.height * 53) / 36) / 2 / this.state.half;
    }

    px(x, y) {
        const [cx, cy] = this.state.centre;
        return [this.width / 2 + (x - cx) * this.unit, this.height / 2 - (y - cy) * this.unit];
    }

    at(px, py) {
        const [cx, cy] = this.state.centre;
        return [cx + (px - this.width / 2) / this.unit, cy - (py - this.height / 2) / this.unit];
    }

    resize() {
        const { canvas, root } = this;
        const [width, height] = [root.clientWidth, root.clientHeight];
        if (!width || !height) return;
        const sharp = devicePixelRatio || 1;
        if (canvas.width !== Math.round(width * sharp) || canvas.height !== Math.round(height * sharp)) {
            canvas.width = Math.round(width * sharp);
            canvas.height = Math.round(height * sharp);
        }
        Object.assign(this, { width, height, sharp });
        const style = getComputedStyle(root);
        this.text = style.color;
        this.page = style.backgroundColor;
        this.font = style.fontFamily;
        this.mark = style.getPropertyValue('--teal').trim();
        this.draw();
    }

    /** `by` times the width of the window, the place under the pointer stays. */
    zoom(by, [x, y] = [this.width / 2, this.height / 2]) {
        const { state } = this;
        const [from, to] = [state.half, clamp(state.half * by, 0.05, 2000)];
        const [u, v] = this.at(x, y);
        const start = performance.now();
        const step = () => {
            const part = still.matches ? 1 : clamp((performance.now() - start) / 200, 0, 1);
            state.half = from * (to / from) ** (1 - (1 - part) ** 3);
            const [u1, v1] = this.at(x, y);
            state.centre = [state.centre[0] + u - u1, state.centre[1] + v - v1];
            this.draw();
            if (part < 1) requestAnimationFrame(step);
        };
        step();
    }

    /** The first look: the folds come one after the other. */
    grow() {
        const start = performance.now();
        const step = () => {
            this.part = clamp((performance.now() - start) / 1100, 0, 1);
            if (this.part === 1 || !this.root.isConnected) this.part = null;
            this.draw();
            if (this.part !== null) requestAnimationFrame(step);
        };
        step();
    }

    // Drawing

    /** One drawing for each frame, however many changes ask for it. */
    draw() {
        this.waits ||= requestAnimationFrame(() => {
            this.waits = 0;
            if (this.width) this.paint();
        });
    }

    paint() {
        const { ctx, state } = this;
        ctx.setTransform(this.sharp, 0, 0, this.sharp, 0, 0);
        ctx.clearRect(0, 0, this.width, this.height);
        ctx.lineJoin = 'round';
        let young = false;
        const order = [...this.shapes.keys()].sort(
            (a, b) => (this.shapes.get(a).kind === POINT) - (this.shapes.get(b).kind === POINT) || a - b
        );
        for (const id of order) {
            const item = state.items[id];
            if (item?.gone || (item?.hidden && this.tool !== 'hide-show')) continue;
            const age = item?.born && !still.matches ? clamp((performance.now() - item.born) / 160, 0, 1) : 1;
            young ||= age < 1;
            // What a tool would make now is not on the page yet
            ctx.globalAlpha = item ? (item.hidden ? 0.3 : 0.15 + 0.85 * age) : 0.55;
            this.shape(id, item);
        }
        ctx.globalAlpha = 1;
        this.path();
        state.items.forEach((item, id) => item.label && !item.gone && !item.hidden && this.label(id, item.label));
        this.places = state.notes.map((note, k) => this.note(note, k));
        if (state.scale) this.scaleBar();
        if (this.keyed) this.cross();
        this.describe();
        if (young) this.draw();
    }

    shape(id, item) {
        const { ctx } = this;
        const { kind, n } = this.shapes.get(id);
        const on = id === this.over || id === this.chosen || this.picks.includes(id);
        ctx.strokeStyle = ctx.fillStyle = on ? this.mark : (item?.colour ?? this.text);
        ctx.lineWidth = on ? 3 : 1.5;
        if (kind === POINT) {
            const [x, y] = this.px(n[0], n[1]);
            ctx.beginPath();
            ctx.arc(x, y, (item?.big ? 6.5 : 4) + (on ? 2 : 0), 0, TURN);
            ctx.fill();
            return;
        }
        ctx.beginPath();
        if (STRAIGHT.includes(kind)) {
            const [a, b] = [this.px(n[0], n[1]), this.px(n[2], n[3])];
            const long = Math.hypot(b[0] - a[0], b[1] - a[1]);
            const far = (this.width + this.height + Math.hypot(a[0], a[1])) / long;
            const to = (s) => [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s];
            if (!(long > 0)) return;
            ctx.moveTo(...to(kind === LINE ? -far : 0));
            ctx.lineTo(...to(kind === LINE || kind === RAY ? far : 1));
            if (kind === VECTOR) {
                const angle = Math.atan2(b[1] - a[1], b[0] - a[0]);
                for (const side of [-0.45, 0.45]) {
                    ctx.moveTo(...b);
                    ctx.lineTo(b[0] - 13 * Math.cos(angle + side), b[1] - 13 * Math.sin(angle + side));
                }
            }
        } else if (kind === CIRCLE || kind === ARC) {
            const r = n[2] * this.unit;
            if (kind === CIRCLE) ctx.arc(...this.px(n[0], n[1]), r, 0, TURN);
            else ctx.arc(...this.px(n[0], n[1]), r, -n[3], -n[3] - n[4], n[4] > 0);
        } else if (kind === ELLIPSE) {
            const size = (i) => Math.hypot(n[i], n[i + 1]) * this.unit;
            ctx.ellipse(...this.px(n[0], n[1]), size(2), size(4), -Math.atan2(n[3], n[2]), 0, TURN);
        } else {
            // The folds of the first look: a part of the pieces
            const last = this.part != null && kind === CURVE ? 6 * Math.ceil((n.length / 6) * this.part) : n.length;
            let pen = false;
            for (let i = 0; i < last; i += 2) {
                if (Number.isNaN(n[i])) {
                    pen = false;
                    continue;
                }
                ctx[pen ? 'lineTo' : 'moveTo'](...this.px(n[i], n[i + 1]));
                pen = true;
            }
            if (kind === POLYGON) ctx.closePath();
        }
        ctx.stroke();
    }

    /** The corners taken so far and the way to the pointer. */
    path() {
        const { ctx, tool, picks, ghost } = this;
        if (!tool || !ghost?.open) return;
        const points = [
            ...picks
                .map((id) => this.shapes.get(id))
                .filter((s) => s?.kind === POINT)
                .map(({ n }) => this.px(n[0], n[1])),
            ghost.open
        ];
        if (points.length < 2) return;
        ctx.beginPath();
        points.forEach((p, i) => ctx[i ? 'lineTo' : 'moveTo'](...p));
        ctx.setLineDash([5, 4]);
        ctx.lineWidth = 1;
        ctx.strokeStyle = this.text;
        ctx.stroke();
        ctx.setLineDash([]);
    }

    write(text, x, y, side = 'left', on = false) {
        const { ctx } = this;
        ctx.font = `15px ${this.font}`;
        ctx.textAlign = side;
        ctx.textBaseline = 'middle';
        const wide = ctx.measureText(text).width;
        const left = side === 'right' ? x - wide : x;
        ctx.globalAlpha = 0.82;
        ctx.fillStyle = this.page;
        ctx.fillRect(left - 3, y - 10, wide + 6, 20);
        ctx.globalAlpha = 1;
        ctx.fillStyle = on ? this.mark : this.text;
        ctx.fillText(text, x, y);
        return [left - 3, y - 10, wide + 6, 20];
    }

    label(id, text) {
        const { kind, n } = this.shapes.get(id) ?? {};
        if (kind !== POINT) return;
        const [x, y] = this.px(n[0], n[1]);
        this.write(text, x + 9, y - 13);
    }

    note(note, k) {
        const text = this.told(note);
        if (note.hidden || text === null) return null;
        return this.write(text, ...this.px(...note.at), 'left', this.held?.note === k);
    }

    /** A measurement of now, or a text. */
    told({ type, on, text }) {
        if (type === 'text') return text;
        const places = on.map((id) => this.shapes.get(id));
        if (places.some((s) => !s)) return null;
        const ids = Uint32Array.from(on);
        const say = (v, unit) => (Number.isFinite(v) ? `${shown(v, 4)}${unit}` : null);
        if (type === 'length') return say(ending(this.plane.length(ids)), ' cm');
        if (type === 'area') return say(ending(this.plane.area(on[0])), ' cm²');
        const n = places[0].n;
        if (type === 'slope') return n[2] === n[0] ? 'undef' : say((n[3] - n[1]) / (n[2] - n[0]), '');
        const [a, v, b] = places.map((s) => s.n);
        const turn = Math.atan2(a[1] - v[1], a[0] - v[0]) - Math.atan2(b[1] - v[1], b[0] - v[0]);
        return say((Math.abs(Math.atan2(Math.sin(turn), Math.cos(turn))) * 360) / TURN, '°');
    }

    scaleBar() {
        const { ctx } = this;
        const step =
            [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01].find(
                (s) => s * this.unit >= 36 && s * this.unit <= 110
            ) ?? 1;
        const [right, top] = [this.width - 14, 30];
        const long = step * this.unit;
        ctx.beginPath();
        ctx.moveTo(right - long, top - 4);
        ctx.lineTo(right - long, top + 4);
        ctx.moveTo(right - long, top);
        ctx.lineTo(right, top);
        ctx.moveTo(right, top - 4);
        ctx.lineTo(right, top + 4);
        ctx.lineWidth = 1;
        ctx.strokeStyle = this.text;
        ctx.stroke();
        this.write(`${step} cm`, right - 2, top - 15, 'right');
    }

    cross() {
        const { ctx, keyed } = this;
        ctx.beginPath();
        for (const [dx, dy] of [
            [9, 0],
            [0, 9]
        ]) {
            ctx.moveTo(keyed[0] - dx, keyed[1] - dy);
            ctx.lineTo(keyed[0] + dx, keyed[1] + dy);
        }
        ctx.lineWidth = 2;
        ctx.strokeStyle = this.mark;
        ctx.stroke();
    }

    describe() {
        const { items } = this.state;
        const count = items.filter((i) => !i.gone && !i.hidden).length;
        const [, circle, point] = items;
        let text = `Geometry, ${count} objects`;
        // The page as it opens tells what the folds wrap
        if (
            items[5]?.kind === 'locus' &&
            !items[5].gone &&
            point?.kind === 'point' &&
            circle?.kind === 'circle-radius'
        ) {
            const d = Math.hypot(...point.n) / circle.n[0];
            const what =
                Math.abs(d - 1) < 0.02
                    ? 'meet in one point'
                    : d < 0.01
                      ? 'wrap a circle'
                      : d < 1
                        ? 'wrap an ellipse'
                        : 'wrap a hyperbola';
            text = `Folds of a paper circle: they ${what}`;
        }
        if (this.canvas.getAttribute('aria-label') !== text) this.canvas.setAttribute('aria-label', text);
    }

    // What lies where

    /** The object nearest to a pixel, a point before a line, among those that `fits` takes. */
    under(x, y, near, fits = () => true) {
        const [u, v] = this.at(x, y);
        const best = { 1: [near + 3, null], 0: [near, null], 2: [near, null] };
        for (const [id, { kind, n }] of this.shapes) {
            const item = this.state.items[id];
            if (!item || item.gone || (item.hidden && this.tool !== 'hide-show') || !fits(id, kind)) continue;
            const away =
                kind === POINT ? Math.hypot(n[0] - u, n[1] - v) * this.unit : this.plane.distance(id, u, v) * this.unit;
            // A locus covers the page: everything else comes first
            const rank = kind === POINT ? 1 : item.kind === 'locus' ? 2 : 0;
            // The last of two points in one place, a free one before a fixed one
            if (away <= best[rank][0]) best[rank] = [away, id];
        }
        return best[1][1] ?? best[0][1] ?? best[2][1];
    }

    noteAt(x, y) {
        return (
            this.places?.findLastIndex((p) => p && x >= p[0] && x <= p[0] + p[2] && y >= p[1] && y <= p[1] + p[3]) ?? -1
        );
    }

    // Tools

    use(tool) {
        this.cancel();
        this.tool = tool;
        this.over = this.chosen = null;
        const { name, hint } = TOOLS[tool] ?? {};
        this.hint.textContent = name ? `${name}: ${hint}` : '';
        this.canvas.style.cursor = tool ? 'crosshair' : '';
        this.canvas.focus({ preventScroll: true });
        this.draw();
    }

    /** Leaves an object that is not complete. */
    cancel() {
        const open = this.picks.length > 0;
        this.picks = [];
        this.ghost = null;
        if (open) {
            this.steps.undo();
            this.steps.future.pop();
        }
        this.rebuild();
    }

    /** The point for a click: one that is there, a crossing, a place on an object, or a free one. */
    pointFor(x, y, near) {
        const [u, v] = this.at(x, y);
        const id = this.under(x, y, near, (_, kind) => kind === POINT);
        if (id !== null) return { id };
        const paths = (_, kind) => TAKES.path.includes(kind);
        const a = this.under(x, y, near, (id_, kind) => paths(id_, kind));
        if (a === null) return { make: ['point', [], [u, v]] };
        const b = this.under(x, y, near, (id_, kind) => id_ !== a && paths(id_, kind));
        if (b !== null) {
            const all = this.plane.crossings(a, b);
            const at = range(all.length / 2).find(
                (i) => Math.hypot(all[2 * i] - u, all[2 * i + 1] - v) * this.unit < near * 1.5
            );
            if (at !== undefined) return { make: ['intersection', [a, b], [at]] };
        }
        const t = this.plane.place(a, u, v);
        return { make: t == null ? ['point', [], [u, v]] : ['point-on', [a], [t]] };
    }

    /** What the next click of the tool takes at a pixel: `{id}`, `{make}`, or null where nothing fits. */
    take(x, y, near) {
        const { takes } = TOOLS[this.tool];
        const what = takes[this.picks.length] ?? 'point';
        if (this.tool === 'length' || TOOLS[this.tool].short) {
            const kinds = this.tool === 'length' ? [SEGMENT, VECTOR, ...CLOSED, ARC] : [SEGMENT, VECTOR];
            const point = this.under(x, y, near, (_, kind) => kind === POINT);
            const id =
                this.picks.length || point !== null
                    ? null
                    : this.under(
                          x,
                          y,
                          near,
                          (k, kind) => kinds.includes(kind) && (this.tool === 'length' || this.ends(k))
                      );
            if (id !== null) return { id, whole: true };
        }
        if (what === 'point' || what === 'radius') return this.pointFor(x, y, near);
        if (what === 'place' || what === 'turn') return {};
        if (what === 'object') {
            const id = this.under(x, y, near);
            return id === null ? null : { id };
        }
        if (what === 'line or point') {
            const point = this.under(x, y, near, (_, kind) => kind === POINT);
            const id = point === null ? this.under(x, y, near, (_, kind) => STRAIGHT.includes(kind)) : null;
            return id === null ? this.pointFor(x, y, near) : { id, whole: true };
        }
        const driver = what === 'driver' && ((id) => this.state.items[id].kind === 'point-on');
        const id = this.under(x, y, near, driver || ((_, kind) => TAKES[what].includes(kind)));
        if (id === null) return null;
        if (what !== 'on' && what !== 'round') return { id };
        const t = this.plane.place(id, ...this.at(x, y));
        return t == null ? null : { make: ['point-on', [id], [t]], on: id };
    }

    /** The two points of a segment or a vector. */
    ends(id) {
        const { kind, on } = this.state.items[id];
        return kind === 'segment' || kind === 'vector' ? on : null;
    }

    /** The objects that the picks make, or null while clicks are left. `pointer` is the place of the last one. */
    result(picks, taken, [u, v]) {
        const { tool } = this;
        const { takes, makes, short, measures } = TOOLS[tool];
        if (tool === 'polygon')
            return picks.length > 3 && picks.at(-1) === picks[0] ? [['polygon', picks.slice(0, -1)]] : null;
        if (taken.whole && tool === 'parabola') return [['parabola-line', picks]];
        if (taken.whole && measures) return [];
        if (taken.whole && short) return makes(this.ends(taken.id));
        if (picks.length < takes.length) return null;
        if (measures) return tool === 'angle' ? [['angle', picks]] : [];
        if (tool === 'circle') {
            if (taken.id !== undefined) return [['circle', picks]];
            const { n } = this.shapes.get(picks[0]);
            const radius = Math.hypot(u - n[0], v - n[1]);
            return radius > 0 ? [['circle-radius', [picks[0]], [radius]]] : null;
        }
        if (tool === 'parabola') return [['parabola', picks]];
        if (tool === 'tangent') return [['tangent', [taken.on, picks[0]]]];
        if (tool === 'intersection') {
            const count = this.plane.crossings(...picks).length / 2;
            return range(count).map((i) => ['intersection', picks, [i]]);
        }
        if (tool === 'regular-polygon') {
            const [c, p] = picks.map((id) => this.shapes.get(id)?.n);
            const angle = (q) => Math.atan2(q[1] - c[1], q[0] - c[0]);
            const turn = ((angle(p) - angle([u, v])) * 360) / TURN;
            const got = sides(turn > 180 ? turn - 360 : turn < -180 ? turn + 360 : turn);
            return got.length ? [['regular', picks.slice(0, 2), [...got]]] : null;
        }
        return makes(picks);
    }

    /** Whether a click makes its point only for the object: the radius of a circle and the last turn are places. */
    bare(taken) {
        const what = TOOLS[this.tool].takes[this.picks.length];
        return what === 'turn' || (what === 'radius' && taken.id === undefined);
    }

    async click(x, y, near) {
        const { tool, state } = this;
        const at = this.at(x, y);
        const clean = () => {
            this.ghost = null;
            this.rebuild();
        };
        clean();
        const taken = this.take(x, y, near);
        if (!taken) return;
        if (tool === 'text') {
            const got = await ask(this.root, 'Text', { fields: [{ label: 'Text:' }] });
            if (!got?.[0]) return;
            this.steps.mark();
            state.notes.push({ type: 'text', text: got[0], at });
            this.draw();
            return;
        }
        if (tool === 'hide-show') {
            this.steps.mark();
            const item = state.items[taken.id];
            item.hidden = !item.hidden;
            this.draw();
            return;
        }
        if (
            this.picks.includes(taken.id) &&
            !(tool === 'polygon' && taken.id === this.picks[0] && this.picks.length > 2)
        )
            return;
        if (!this.picks.length) this.steps.mark();
        const bare = this.bare(taken);
        const id = bare ? null : (taken.id ?? this.add(...taken.make));
        if (!bare) this.picks.push(id);
        // The name typed after a point is its label
        this.named = taken.make && !bare ? id : null;
        const result = this.result(bare ? [...this.picks, null] : this.picks, taken, at);
        if (!result) {
            this.draw();
            return;
        }
        const { asks, measures } = TOOLS[tool];
        const picks = this.picks;
        this.picks = [];
        let values = [];
        if (asks) {
            const got = await ask(this.root, TOOLS[tool].name, {
                fields: [{ label: asks, value: tool === 'rotation' ? '60' : '0.5' }]
            });
            values = got ? [number(got[0])] : [NaN];
            if (Number.isNaN(values[0]) || (tool === 'dilation' && values[0] === 0)) {
                this.steps.undo();
                this.rebuild();
                this.draw();
                return;
            }
        }
        try {
            for (const [kind, on, n] of result) this.add(kind, on, n ?? values);
            if (measures) this.measure(tool, picks, at);
        } catch (e) {
            // The figure does not take it: a locus of a point that does not follow, for one
            this.steps.undo();
            this.rebuild();
            this.hint.textContent = `${TOOLS[tool].name}: ${e.message ?? e}`;
        }
        this.draw();
    }

    measure(type, on, [u, v]) {
        const gap = 14 / this.unit;
        let at = [u + gap, v + gap];
        if (type === 'length' && on.length === 2) {
            // Beside the middle of the two points
            const [a, b] = on.map((id) => this.shapes.get(id).n);
            at = [(a[0] + b[0]) / 2 + gap / 2, (a[1] + b[1]) / 2 - gap];
        }
        if (type === 'angle') {
            const [a, c, b] = on.map((id) => this.shapes.get(id).n);
            const way = (p) => [p[0] - c[0], p[1] - c[1]].map((d) => d / Math.hypot(p[0] - c[0], p[1] - c[1]));
            const [p, q] = [way(a), way(b)];
            const long = Math.hypot(p[0] + q[0], p[1] + q[1]) || 1;
            at = [c[0] + (1.25 * (p[0] + q[0])) / long, c[1] + (1.25 * (p[1] + q[1])) / long];
        }
        this.state.notes.push({ type, on, at });
    }

    /** What the click would make, drawn before it. */
    preview(x, y) {
        const { tool } = this;
        if (!tool || tool === 'text' || tool === 'hide-show') return;
        this.rebuild();
        this.ghost = null;
        const taken = this.take(x, y, 7);
        this.over = taken?.id ?? taken?.on ?? null;
        this.canvas.style.cursor = taken ? 'crosshair' : 'default';
        if (taken && this.picks.length) {
            const bare = this.bare(taken);
            try {
                const id = bare ? null : (taken.id ?? this.enter(...taken.make));
                if (!bare) this.read();
                const picks = [...this.picks, id];
                const result = this.result(picks, taken, this.at(x, y));
                for (const [kind, on, n] of result ?? []) this.enter(kind, on, n ?? [1]);
                this.read();
                this.ghost = { open: result && !TOOLS[tool].measures ? null : [x, y] };
            } catch {
                this.rebuild();
            }
        }
        this.draw();
    }

    // The pointer

    grab(x, y, near) {
        const note = this.noteAt(x, y);
        if (note >= 0) return { note, from: this.at(x, y), at: this.state.notes[note].at };
        const id = this.under(x, y, near);
        if (id === null) return null;
        const item = this.state.items[id];
        const from = this.at(x, y);
        if (item.kind === 'circle-radius') return { id, radius: true, from };
        if (item.kind === 'point-on') return { id, points: [id], from, starts: [from] };
        const points = [...this.plane.free(id)];
        // A locus follows; there is nothing to hold
        if (item.kind === 'locus' || !points.length) return { id, fixed: true };
        if (this.shapes.get(id).kind === POINT && item.kind !== 'point') return { id, fixed: true };
        return { id, points, from, starts: points.map((p) => [...this.shapes.get(p).n]) };
    }

    pull(x, y) {
        const { held, state } = this;
        const [u, v] = this.at(x, y);
        if (!held.moved) {
            if (Math.hypot(x - held.x, y - held.y) < 3) return;
            held.moved = true;
            if (!held.pan && !held.fixed) this.steps.mark();
        }
        if (held.fixed) return;
        if (held.pan) {
            const [cx, cy] = held.centre;
            state.centre = [cx - (x - held.x) / this.unit, cy + (y - held.y) / this.unit];
        } else if (held.note !== undefined) {
            state.notes[held.note].at = [held.at[0] + u - held.from[0], held.at[1] + v - held.from[1]];
        } else if (held.radius) {
            const { n } = this.shapes.get(held.id);
            const radius = Math.hypot(u - n[0], v - n[1]);
            if (radius * this.unit > 4) state.items[held.id].n = [radius];
            this.rebuild();
        } else {
            held.points.forEach((p, i) =>
                this.plane.drag(p, held.starts[i][0] + u - held.from[0], held.starts[i][1] + v - held.from[1])
            );
            this.read();
            held.points.forEach((p) => this.keep(p));
        }
        this.draw();
    }

    listen() {
        const { canvas } = this;
        const place = (e) => {
            const box = canvas.getBoundingClientRect();
            return [e.clientX - box.left, e.clientY - box.top];
        };
        const near = (e) => (e.pointerType === 'mouse' ? 7 : 20);
        canvas.addEventListener(
            'touchstart',
            (e) => {
                // A finger on an object that moves drags it; elsewhere it scrolls the page
                const held = this.grab(...place(e.touches[0]), 20);
                if (this.tool || (held && !held.fixed)) e.preventDefault();
            },
            { passive: false }
        );
        canvas.addEventListener('pointerdown', (e) => {
            if (e.button || this.held) return;
            canvas.setPointerCapture(e.pointerId);
            const [x, y] = place(e);
            this.keyed = null;
            if (this.tool) {
                this.pressed = [x, y];
                return;
            }
            this.held = {
                ...(this.grab(x, y, near(e)) ?? {
                    pan: true,
                    centre: this.state.centre,
                    touch: e.pointerType === 'touch'
                }),
                x,
                y
            };
            this.chosen = this.held.id ?? null;
            this.over = null;
            canvas.style.cursor = this.held.fixed ? '' : 'grabbing';
            this.draw();
        });
        canvas.addEventListener('pointermove', (e) => {
            this.next = place(e);
            const mouse = e.pointerType === 'mouse';
            this.follows ||= requestAnimationFrame(() => {
                this.follows = 0;
                if (this.held) this.pull(...this.next);
                else if (this.tool && (mouse || this.pressed)) this.preview(...this.next);
                else if (mouse && !this.tool) this.hover(...this.next);
            });
        });
        const end = (e) => {
            if (this.held && this.next && this.follows && e.type === 'pointerup') this.pull(...place(e));
            this.held = null;
            if (this.pressed && e.type === 'pointerup') this.click(...place(e), near(e));
            this.pressed = null;
            canvas.style.cursor = this.tool ? 'crosshair' : '';
            this.draw();
        };
        canvas.addEventListener('pointerup', end);
        canvas.addEventListener('pointercancel', end);
        canvas.addEventListener('pointerleave', () => {
            if (this.held || !this.over) return;
            this.over = null;
            this.draw();
        });
        canvas.addEventListener(
            'wheel',
            (e) => {
                // The wheel alone scrolls the page around the window
                if (!e.ctrlKey) return;
                e.preventDefault();
                const [x, y] = place(e);
                const [u, v] = this.at(x, y);
                this.state.half = clamp(this.state.half * Math.exp(e.deltaY / 400), 0.05, 2000);
                const [u1, v1] = this.at(x, y);
                this.state.centre = [this.state.centre[0] + u - u1, this.state.centre[1] + v - v1];
                this.draw();
            },
            { passive: false }
        );
        canvas.addEventListener('contextmenu', (e) => {
            e.preventDefault();
            this.context(...place(e), e.clientX, e.clientY);
        });
        canvas.addEventListener('keydown', (e) => this.key(e));
    }

    hover(x, y) {
        const id = this.under(x, y, 7);
        const hit = this.noteAt(x, y) >= 0 || (id !== null && !this.grab(x, y, 7)?.fixed);
        this.canvas.style.cursor = hit ? 'grab' : '';
        const over = hit ? id : null;
        if (over === this.over) return;
        this.over = over;
        this.draw();
    }

    key(e) {
        if ((e.ctrlKey || e.metaKey) && this.steps.key(e)) {
            this.picks = [];
            this.chosen = this.over = null;
            this.rebuild();
            this.draw();
            return;
        }
        const way = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
        if (way) {
            const by = e.shiftKey ? 1 : 5;
            this.keyed ??= [this.width / 2, this.height / 2];
            this.keyed = [
                clamp(this.keyed[0] + way[0] * by, 0, this.width),
                clamp(this.keyed[1] + way[1] * by, 0, this.height)
            ];
            if (this.held) this.pull(...this.keyed);
            else if (this.tool) this.preview(...this.keyed);
            else this.hover(...this.keyed);
        } else if (e.key === 'Enter' && this.keyed) {
            // Enter clicks at the cross: with the pointer it takes an object and lets it go
            if (this.tool) this.click(...this.keyed, 9);
            else if (this.held) this.held = null;
            else {
                const held = this.grab(...this.keyed, 9);
                if (held) this.held = { ...held, x: this.keyed[0], y: this.keyed[1] };
            }
        } else if (e.key === 'Escape') {
            this.held = this.keyed = this.chosen = null;
            if (this.picks.length) this.cancel();
            else if (this.tool) this.use(null);
            else if (this.over === null) return;
            this.over = null;
        } else if ((e.key === 'Delete' || e.key === 'Backspace') && this.chosen !== null && this.chosen !== undefined) {
            this.steps.mark();
            this.remove([this.chosen]);
        } else if (e.key.length === 1 && /\p{L}|\d/u.test(e.key) && !e.ctrlKey && !e.altKey && this.named != null) {
            const item = this.state.items[this.named];
            item.label = `${item.label ?? ''}${e.key}`.slice(0, 12);
        } else return;
        e.preventDefault();
        this.draw();
    }

    // Menus

    async deleteAll() {
        const sure = await ask(this.root, 'Delete all', { text: 'Delete every object of the page?', agree: true });
        if (!sure) return;
        this.steps.mark();
        Object.assign(this.state, { items: [], notes: [] });
        this.chosen = this.over = null;
        this.rebuild();
        this.draw();
    }

    async name(id) {
        const item = this.state.items[id];
        const got = await ask(this.root, 'Label', { fields: [{ label: 'Label:', value: item.label ?? '' }] });
        if (!got) return;
        this.steps.mark();
        item.label = got[0];
        this.draw();
    }

    get menus() {
        const { state } = this;
        const tool = (id) => ({ label: TOOLS[id].name, checked: this.tool === id, run: () => this.use(id) });
        const tools = (...ids) => ids.map((id) => (id === '-' ? '-' : tool(id)));
        return [
            {
                label: 'Actions',
                items: [
                    { label: 'Pointer', checked: !this.tool, run: () => this.use(null) },
                    ...tools('hide-show'),
                    {
                        label: 'Delete all',
                        run: () => this.deleteAll(),
                        enabled: state.items.some((i) => !i.gone) || state.notes.length > 0
                    },
                    '-',
                    ...tools('text')
                ]
            },
            {
                label: 'View',
                items: [
                    {
                        label: state.scale ? 'Hide Scale' : 'Show Scale',
                        run: () => {
                            state.scale = !state.scale;
                            this.draw();
                        }
                    },
                    { label: 'Zoom – In', run: () => this.zoom(0.6) },
                    { label: 'Zoom – Out', run: () => this.zoom(1 / 0.6) }
                ]
            },
            {
                label: 'Points & Lines',
                items: tools(
                    'point',
                    'point-on',
                    'intersection',
                    '-',
                    'line',
                    'segment',
                    'ray',
                    'tangent',
                    'vector',
                    'circle-arc'
                )
            },
            {
                label: 'Shapes',
                items: tools(
                    'circle',
                    'triangle',
                    'rectangle',
                    'polygon',
                    'regular-polygon',
                    'ellipse',
                    'parabola',
                    'hyperbola',
                    'conic'
                )
            },
            { label: 'Measurement', items: tools('length', 'area', 'slope', 'angle') },
            {
                label: 'Construction',
                items: tools(
                    'perpendicular',
                    'parallel',
                    'bisector',
                    'angle-bisector',
                    'midpoint',
                    '-',
                    'locus',
                    'compass'
                )
            },
            { label: 'Transformation', items: tools('symmetry', 'reflection', 'translation', 'rotation', 'dilation') }
        ];
    }

    context(x, y, left, top) {
        const note = this.noteAt(x, y);
        const id = note < 0 ? this.under(x, y, 9) : null;
        this.chosen = id;
        this.draw();
        const change = (work) => () => {
            this.steps.mark();
            work();
            this.draw();
        };
        const zoom = [
            { label: 'Zoom – In', run: () => this.zoom(0.6, [x, y]) },
            { label: 'Zoom – Out', run: () => this.zoom(1 / 0.6, [x, y]) }
        ];
        const items =
            note >= 0
                ? [{ label: 'Delete', run: change(() => this.state.notes.splice(note, 1)) }]
                : id !== null
                  ? [
                        { label: 'Label', run: () => this.name(id), enabled: this.shapes.get(id).kind === POINT },
                        { label: 'Hide', run: change(() => (this.state.items[id].hidden = true)) },
                        { label: 'Delete', run: change(() => this.remove([id])) }
                    ]
                  : zoom;
        popup(this.root, left, top, items);
    }

    destroy() {
        cancelAnimationFrame(this.waits);
        cancelAnimationFrame(this.follows);
        if (this.picks.length) this.cancel();
        dark.removeEventListener('change', this.look);
        this.plane.free();
        this.root.remove();
    }
}

/** `empty`: a new page, not the first one of the document. */
export function mount(root, doc, empty) {
    const page = new Page(root, doc, empty);
    const go = (key) => () => page.key(new KeyboardEvent('keydown', { key, ctrlKey: true }));
    return {
        resize: () => page.resize(),
        focus: () => page.canvas.focus({ preventScroll: true }),
        get menus() {
            return page.menus;
        },
        undo: go('z'),
        redo: go('y'),
        destroy: () => page.destroy()
    };
}
