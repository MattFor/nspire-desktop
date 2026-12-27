// The demos of the website. engine.js holds the mathematics: the program's own code, built from src/lib.rs
import init, { Entries, colour, folds, label, marks } from './engine.js';

const calm = matchMedia('(prefers-reduced-motion: reduce)');
const dark = matchMedia('(prefers-color-scheme: dark)');
const TURN = 2 * Math.PI;
const BLUE = 0x0000ff;
const SKY = 0x1e90ff;
const css = (rgb) => `#${rgb.toString(16).padStart(6, '0')}`;
const shown = (rgb) => css(colour(rgb, dark.matches));
const number = (v) => label(v);

function make(name, props = {}, ...children) {
    const node = Object.assign(document.createElement(name), props);
    node.append(...children);
    return node;
}

const SOFT = { duration: 350, easing: 'cubic-bezier(0.2, 0, 0, 1)' };

/** The picture before fades out over the new one. */
function blend({ canvas, width }, stage) {
    if (calm.matches || !width) return;
    const before = make('canvas', { className: 'before', width: canvas.width, height: canvas.height });
    before.setAttribute('aria-hidden', 'true');
    before.getContext('2d').drawImage(canvas, 0, 0);
    stage.append(before);
    before.animate({ opacity: [1, 0] }, SOFT).onfinish = () => before.remove();
}

/** A drawing area in graph units. It shows at least `half` to each side and 36/53 of it up and down. */
class Board {
    constructor(place, half) {
        this.half = half;
        this.centre = [0, 0];
        this.canvas = place.appendChild(make('canvas'));
        this.canvas.setAttribute('role', 'img');
        this.ctx = this.canvas.getContext('2d');
    }

    fit() {
        const { clientWidth, clientHeight } = this.canvas;
        // More than two points a pixel cost much and do not show
        const sharp = Math.min(devicePixelRatio || 1, 2);
        const { color, backgroundColor, fontFamily } = getComputedStyle(this.canvas);
        Object.assign(this, { ink: color, paper: backgroundColor, font: fontFamily });
        this.width = clientWidth;
        this.height = clientHeight;
        this.canvas.width = Math.round(clientWidth * sharp);
        this.canvas.height = Math.round(clientHeight * sharp);
        this.ctx.setTransform(sharp, 0, 0, sharp, 0, 0);
    }

    get scale() {
        return Math.min(this.width, (this.height * 53) / 36) / 2 / this.half;
    }

    get window() {
        const [xmin, ymax] = this.at(0, 0);
        const [xmax, ymin] = this.at(this.width, this.height);
        return [xmin, xmax, ymin, ymax];
    }

    px(x, y) {
        return [
            this.width / 2 + (x - this.centre[0]) * this.scale,
            this.height / 2 - (y - this.centre[1]) * this.scale
        ];
    }

    at(px, py) {
        return [
            this.centre[0] + (px - this.width / 2) / this.scale,
            this.centre[1] - (py - this.height / 2) / this.scale
        ];
    }

    clear() {
        this.ctx.clearRect(0, 0, this.width, this.height);
    }

    /** Curves as `x, y, …` with NaN between them, the first `part` of each. */
    curves(points, stroke, part = 1, width = 2) {
        const { ctx } = this;
        ctx.beginPath();
        for (let from = 0; from < points.length;) {
            let to = from;
            while (to < points.length && !Number.isNaN(points[to])) to += 2;
            const end = from + 2 * Math.ceil(((to - from) / 2) * part);
            for (let i = from; i < end; i += 2)
                ctx[i === from ? 'moveTo' : 'lineTo'](...this.px(points[i], points[i + 1]));
            from = to + 2;
        }
        ctx.strokeStyle = stroke;
        ctx.lineWidth = width;
        ctx.lineJoin = 'round';
        ctx.stroke();
    }

    dot(x, y, radius, fill) {
        this.ctx.beginPath();
        this.ctx.arc(...this.px(x, y), radius, 0, TURN);
        this.ctx.fillStyle = fill;
        this.ctx.fill();
    }

    /** Axes with arrows, their names at the ends, and numbers. */
    axes([across, up] = ['𝑥', '𝑦']) {
        const { ctx, width, height } = this;
        const [xmin, xmax, ymin, ymax] = this.window;
        const [ox, oy] = this.px(0, 0).map((v) => Math.round(v) + 0.5);
        ctx.strokeStyle = ctx.fillStyle = this.ink;
        ctx.lineWidth = 1;
        ctx.font = `13px ${this.font}`;
        ctx.beginPath();
        ctx.moveTo(0, oy);
        ctx.lineTo(width, oy);
        ctx.moveTo(ox, 0);
        ctx.lineTo(ox, height);
        ctx.moveTo(width - 9, oy - 4);
        ctx.lineTo(width - 1, oy);
        ctx.lineTo(width - 9, oy + 4);
        ctx.moveTo(ox - 4, 9);
        ctx.lineTo(ox, 1);
        ctx.lineTo(ox + 4, 9);
        // The numbers stand beside the axis, or at the edge when the axis is out of the window
        const row = Math.min(Math.max(oy + 17, 14), height - 6);
        const column = Math.min(Math.max(ox - 7, 30), width - 4);
        const each = (min, max, paint) => {
            const all = marks(min, max, max === xmax ? width * 0.6 : height * 0.6);
            const step = all[1] - all[0];
            // Round numbers: every 1, 2, 5 or 10 marks, or 4 where the marks are 5 apart
            const five = Math.round(step / 10 ** Math.floor(Math.log10(step) + 1e-9)) === 5;
            const every = (five ? [1, 2, 4, 10, 20] : [1, 2, 5, 10, 20]).find((n) => n * step * this.scale >= 46) ?? 20;
            all.forEach((v) => paint(v, Math.abs(v) > step / 2 && Math.round(v / step) % every === 0));
        };
        const write = (text, x, y) => {
            ctx.strokeText(text, x, y);
            ctx.fillText(text, x, y);
        };
        const names = [];
        each(xmin, xmax, (v, named) => {
            const x = Math.round(this.px(v, 0)[0]) + 0.5;
            ctx.moveTo(x, oy - 3);
            ctx.lineTo(x, oy + 3);
            if (named && x > 12 && x < width - 24) names.push(['center', number(v), x, row]);
        });
        each(ymin, ymax, (v, named) => {
            const y = Math.round(this.px(0, v)[1]) + 0.5;
            ctx.moveTo(ox - 3, y);
            ctx.lineTo(ox + 3, y);
            if (named && y > 24 && y < height - 10) names.push(['right', number(v), column, y + 4.5]);
        });
        ctx.stroke();
        ctx.strokeStyle = this.paper;
        ctx.lineWidth = 4;
        for (const [side, ...name] of names) {
            ctx.textAlign = side;
            write(...name);
        }
        ctx.font = "17px 'DejaVu Math'";
        ctx.textAlign = 'right';
        write(across, width - 5, oy - 10);
        ctx.textAlign = 'left';
        write(up, ox + 9, 15);
    }

    /**
     * Dragging with a mouse, a pen or a finger. `holds` tells whether a press there starts a drag in every direction; a finger
     * elsewhere still scrolls the page up and down. `fling` gets the speed at the end of a drag, in pixels a millisecond.
     */
    drag({ holds = () => false, move, tap, fling }) {
        const { canvas } = this;
        const place = (e) => {
            const box = canvas.getBoundingClientRect();
            return [e.clientX - box.left - canvas.clientLeft, e.clientY - box.top - canvas.clientTop];
        };
        let last = null;
        let far = false;
        let when = 0;
        let speed = [0, 0];
        canvas.addEventListener('touchstart', (e) => holds(place(e.touches[0])) && e.preventDefault(), {
            passive: false
        });
        canvas.addEventListener('pointerdown', (e) => {
            if (e.button) return;
            last = place(e);
            far = false;
            when = e.timeStamp;
            speed = [0, 0];
            this.caught?.();
            this.held = holds(last);
            canvas.setPointerCapture(e.pointerId);
        });
        canvas.addEventListener('pointermove', (e) => {
            const now = place(e);
            if (!last) {
                canvas.style.cursor = holds(now) ? 'grab' : '';
                return;
            }
            const [dx, dy] = [now[0] - last[0], now[1] - last[1]];
            // A finger that goes up or down scrolls the page
            const scrolls = e.pointerType === 'touch' && !this.held && Math.abs(dy) > Math.abs(dx);
            far ||= Math.hypot(dx, dy) > 4 && !scrolls;
            if (!far) return;
            this.dragged = true;
            this.used?.();
            move?.(now, [dx, dy], this.held);
            const passed = Math.max(e.timeStamp - when, 1);
            speed = [dx, dy].map((way, i) => (speed[i] + way / passed) / 2);
            when = e.timeStamp;
            last = now;
        });
        const end = () => {
            last = null;
            this.dragged = false;
            this.freed?.();
        };
        canvas.addEventListener('pointerup', (e) => {
            if (last && !far) {
                this.used?.();
                tap?.(last);
            } else if (last && e.timeStamp - when < 60) fling?.(speed);
            end();
        });
        canvas.addEventListener('pointercancel', end);
    }
}

/** What every demo has: the drawing, the controls under or beside it, and one loop for everything that moves. */
class Demo {
    constructor(place, half) {
        this.stage = place.appendChild(make('div', { className: 'stage' }));
        this.controls = place.appendChild(make('div', { className: 'controls' }));
        this.board = new Board(this.stage, half);
        this.board.caught = () => ['x', 'y'].forEach((name) => this.glides.delete(name));
        this.board.freed = () => this.redraw();
        this.glides = new Map();
        this.part = calm.matches ? 1 : 0;
        this.says = make('p', { className: 'fault' });
        this.says.setAttribute('role', 'status');
        this.sized = new ResizeObserver(() => {
            this.board.fit();
            this.paint();
        });
        this.sized.observe(this.board.canvas);
        this.look = () => {
            this.board.fit();
            this.redraw();
        };
        dark.addEventListener('change', this.look);
        this.seen = new IntersectionObserver(([entry]) => entry.isIntersecting && this.grow(), { threshold: 0.3 });
        this.seen.observe(this.board.canvas);
    }

    /** The first drawing, from its start to its end. */
    grow() {
        this.seen.disconnect();
        if (this.part === 1) return;
        this.born = performance.now();
        this.redraw();
    }

    /** A number goes to its goal, fast at first, and is two thirds of the way there after `time` milliseconds. */
    glide(name, get, set, goal, time = 110) {
        const way = Math.abs(goal - get());
        if (calm.matches || !way || !time) {
            this.glides.delete(name);
            set(goal);
        } else this.glides.set(name, { get, set, goal, time, near: way / 300 });
        this.redraw();
    }

    /** All numbers are at their goals at once. */
    settle() {
        this.glides.forEach(({ set, goal }) => set(goal));
        this.glides.clear();
    }

    /** One picture. It asks for the next one only while something moves. */
    frame(now) {
        this.asked = 0;
        if (this.over) return;
        const passed = this.last ? Math.min(now - this.last, 50) : 0;
        if (this.born) {
            const t = Math.min(Math.max((now - this.born) / 1400, 0), 1);
            this.part = t * t * (3 - 2 * t);
            if (t === 1) this.born = 0;
        }
        const moves = this.moving && this.central;
        if (moves && this.part === 1) this.move(passed / 1000);
        for (const [name, { get, set, goal, time, near }] of this.glides) {
            const left = (get() - goal) * Math.exp(-passed / time);
            const there = Math.abs(left) < near;
            set(there ? goal : goal + left);
            if (there) this.glides.delete(name);
        }
        this.paint();
        const more = this.born || moves || this.glides.size;
        this.last = more ? now : 0;
        if (more) this.redraw();
    }

    /** On the stage a drawing moves by itself, in the middle of the view only, until somebody touches it. */
    play() {
        const button = make('button', { type: 'button', className: 'motion' });
        const turn = (on) => {
            this.moving = on;
            button.textContent = on ? 'Pause' : 'Play';
            // A text that changes all the time is not read out
            this.says.setAttribute('aria-live', on ? 'off' : 'polite');
            if (on) this.says.textContent = '';
            else this.rest();
            this.redraw();
        };
        this.middle = new IntersectionObserver(
            ([entry]) => {
                this.central = entry.isIntersecting;
                this.redraw();
            },
            { rootMargin: '-49% 0px' }
        );
        this.middle.observe(this.board.canvas);
        this.board.used = () => this.moving && turn(false);
        button.addEventListener('click', () => turn(!this.moving));
        for (const event of ['pointerdown', 'input'])
            this.controls.addEventListener(event, ({ target }) => target !== button && this.board.used(), true);
        this.controls.append(button);
        turn(!calm.matches);
    }

    /** To and fro between two values, slower near them. */
    sweep(value, [min, max], seconds, passed) {
        const half = (max - min) / 2;
        const side = (value - min - half) / half;
        this.way ??= 1;
        const next = value + this.way * passed * (TURN / seconds) * half * Math.sqrt(Math.max(1 - side * side, 0.02));
        if (next >= max) this.way = -1;
        if (next <= min) this.way = 1;
        return Math.min(Math.max(next, min), max);
    }

    /** After the motion: the drawing goes to what the sliders say. */
    rest() {}

    redraw() {
        this.asked ||= requestAnimationFrame((now) => this.frame(now));
    }

    paint() {
        if (this.over || !this.board.width) return;
        this.board.clear();
        this.draw(this.board, this.part);
    }

    describe(text) {
        this.board.canvas.setAttribute('aria-label', text);
    }

    end() {
        this.over = true;
        this.sized.disconnect();
        this.seen.disconnect();
        this.middle?.disconnect();
        dark.removeEventListener('change', this.look);
        this.entries?.free();
    }

    slider(name, [min, max, step, value], change) {
        const out = make('output', { value: number(value) });
        const input = make('input', { type: 'range', min, max, step, value });
        input.addEventListener('input', () => {
            out.value = number(input.valueAsNumber);
            change(input.valueAsNumber);
            this.redraw();
        });
        const row = make('label', { className: 'slider' }, make('span', { textContent: name }), input, out);
        row.set = (v) => {
            if (Math.abs(v - input.valueAsNumber) < step / 2) return;
            input.value = v;
            out.value = number(input.valueAsNumber);
        };
        row.get = () => input.valueAsNumber;
        return row;
    }

    /** One slider for each letter of the entries; a letter keeps its value. */
    letters(ranges) {
        this.values ??= {};
        this.sliders ??= this.controls.appendChild(make('div', { className: 'sliders' }));
        this.knobs = this.entries.letters().map((name, i) => {
            const range = ranges[name] ?? [-5, 5, 0.1, 1];
            this.values[name] ??= range[3];
            const knob = this.slider(name, [...range.slice(0, 3), this.values[name]], () => knob.go());
            // `at` is what the drawing shows, on its way to the value of the slider
            const put = (v) => {
                knob.at = v;
                this.entries.set(i, v);
            };
            const go = () => {
                this.values[name] = knob.get();
                this.changed?.();
                this.glide(name, () => knob.at, put, knob.get());
            };
            put(this.values[name]);
            return Object.assign(knob, { name, put, go, range });
        });
        this.sliders.replaceChildren(...this.knobs);
    }
}

/** An entry to type, with other entries to choose, its letters and the zoom. */
const WIDER = 1.4;

class Typed extends Demo {
    constructor(place, { name, kind, choices, draw, note, axes = true }) {
        super(place, choices[0].half);
        Object.assign(this, { kind, draw: (board, part) => this.graph(board, part, draw, axes), note, ranges: {} });
        this.input = make('input', { type: 'text', spellcheck: false, autocomplete: 'off', maxLength: 120 });
        this.input.setAttribute('autocapitalize', 'off');
        this.input.addEventListener('input', () => {
            this.settle();
            blend(this.board, this.stage);
            this.read();
        });
        const entry = make('label', { className: 'entry' }, this.input);
        if (name) entry.prepend(make('span', { textContent: name }));
        else this.input.setAttribute('aria-label', 'Equation');
        this.controls.append(entry, this.says);
        this.choose(choices[0]);
        const zoom = (text, name, by) => {
            const button = make('button', { type: 'button', textContent: text });
            button.setAttribute('aria-label', name);
            button.addEventListener('click', () => {
                const { board } = this;
                const goal = (this.glides.get('zoom')?.goal ?? Math.log(board.half)) + Math.log(by);
                this.glide(
                    'zoom',
                    () => Math.log(board.half),
                    (v) => (board.half = Math.exp(v)),
                    Math.min(Math.max(goal, Math.log(0.01)), Math.log(1e4))
                );
            });
            return button;
        };
        this.controls.append(make('p', { className: 'zoom' }, zoom('−', 'Zoom Out', 2), zoom('+', 'Zoom In', 0.5)));
        if (choices.length > 1) {
            const others = make('p', { className: 'others' }, 'Examples: ');
            for (const choice of choices) {
                const button = make('button', { type: 'button', textContent: choice.text });
                button.addEventListener('click', () => this.choose(choice));
                others.append(button, ' ');
            }
            this.controls.append(others);
        }
        const { board } = this;
        board.drag({
            move: (_, [dx, dy]) => {
                board.centre[0] -= dx / board.scale;
                board.centre[1] += dy / board.scale;
                this.redraw();
            },
            fling: ([vx, vy]) =>
                [-vx, vy].forEach((v, i) =>
                    this.glide(
                        'xy'[i],
                        () => board.centre[i],
                        (to) => (board.centre[i] = to),
                        board.centre[i] + (v * 180) / board.scale,
                        180
                    )
                )
        });
    }

    choose({ text, half, centre = [0, 0], letters = {} }) {
        this.settle();
        blend(this.board, this.stage);
        this.input.value = text;
        this.board.half = half;
        this.board.centre = [...centre];
        this.ranges = letters;
        this.values = {};
        this.read();
    }

    read() {
        try {
            const entries = Entries[this.kind](written(this.input.value));
            this.entries?.free();
            this.entries = entries;
            this.letters(this.ranges);
            this.changed();
            this.input.removeAttribute('aria-invalid');
        } catch (fault) {
            this.input.setAttribute('aria-invalid', 'true');
            this.says.textContent = typeof fault === 'string' ? fault : 'This entry has no graph.';
        }
        this.redraw();
    }

    move(passed) {
        const [knob] = this.knobs;
        if (!knob) return;
        const v = this.sweep(knob.at, knob.range, knob.range[4] ?? 16, passed);
        knob.put(v);
        knob.set(v);
    }

    rest() {
        this.knobs.forEach((knob) => knob.go());
        this.changed();
    }

    changed() {
        const values = Object.entries(this.values).filter(([name]) => this.entries.letters().includes(name));
        const list = values.map(([name, v]) => `${name} = ${number(v)}`).join(', ');
        this.describe(`Graph of ${this.input.value}${list && ` for ${list}`}`);
        this.says.textContent = this.note?.(this.input.value, this.values) ?? '';
    }

    graph(board, part, draw, axes) {
        if (axes) board.axes();
        if (!this.entries) return;
        const quick = this.moving || this.glides.size > 0 || board.dragged;
        this.map(board, part, quick);
        draw(this.entries, board, part, quick);
    }

    /**
     * The curves for other values of the letter `a`, faint, as on a map. They stand on a sheet wider than the window, which moves
     * and grows with it. A new sheet comes when the window leaves the old one, or stands still at another size.
     */
    map(board, part, quick) {
        const [knob] = this.knobs;
        const others = this.ranges[knob?.name]?.[5];
        if (!others) return;
        const { ctx, width, height, half, centre } = board;
        const key = [this.input.value, width, height, board.canvas.width, dark.matches].join();
        const covers = () => {
            const [xmin, xmax, ymin, ymax] = board.window;
            const [left, right, low, high] = this.sheet.window;
            return xmin >= left && xmax <= right && ymin >= low && ymax <= high;
        };
        if (this.sheet?.key !== key || !covers() || (!quick && this.sheet.half !== half * WIDER)) {
            const canvas = this.sheet?.canvas ?? make('canvas');
            canvas.width = board.canvas.width * WIDER;
            canvas.height = board.canvas.height * WIDER;
            const wide = {
                ctx: canvas.getContext('2d'),
                width: width * WIDER,
                height: height * WIDER,
                half: half * WIDER
            };
            this.sheet = Object.assign(Object.create(board), wide, { canvas, key, centre: [...centre] });
            this.sheet.ctx.scale(canvas.width / wide.width, canvas.height / wide.height);
            const now = knob.at;
            for (const v of others) {
                knob.put(v);
                const curves = this.entries.curves(...this.sheet.window, wide.width, wide.height, 6);
                this.sheet.curves(curves, shown(BLUE), 1, 1);
            }
            knob.put(now);
        }
        const [left, , , top] = this.sheet.window;
        const size = board.scale / this.sheet.scale;
        ctx.globalAlpha = (dark.matches ? 0.4 : 0.28) * part;
        ctx.drawImage(this.sheet.canvas, ...board.px(left, top), this.sheet.width * size, this.sheet.height * size);
        ctx.globalAlpha = 1;
    }
}

/** Common keyboard forms, as the program writes them. */
const written = (text) =>
    text
        .replace(/(?<![\p{L}\p{N}_])e(?=\s*\^)/gu, 'ℯ')
        .replaceAll('**', '^')
        .replaceAll('²', '^2')
        .replaceAll('³', '^3');

/** The petals of the rose cos(k·θ), where k is a whole number of tenths. */
export function petals(k) {
    const divide = (a, b) => (b ? divide(b, a % b) : a);
    const tenths = Math.round(k * 10);
    const [p, q] = [tenths, 10].map((v) => v / divide(tenths, 10));
    return p % 2 && q % 2 ? p : 2 * p;
}

const ROSE = '6*cos(k*θ)';

class Folds extends Demo {
    constructor(place) {
        super(place, 6);
        this.point = [1.5, 0];
        this.radius = 3;
        this.away = this.slider('Distance', [0, 6, 0.05, 1.5], (goal) => {
            const angle = Math.atan2(this.point[1], this.point[0]);
            this.glide(
                'distance',
                () => Math.hypot(...this.point),
                (d) => {
                    this.point = [d * Math.cos(angle), d * Math.sin(angle)];
                    this.tell();
                },
                goal
            );
        });
        this.controls.append(make('div', { className: 'sliders' }, this.away), this.says);
        const put = (p, time) =>
            this.board.at(...p).forEach((goal, i) =>
                this.glide(
                    'xy'[i],
                    () => this.point[i],
                    (v) => {
                        this.point[i] = v;
                        this.away.set(Math.hypot(...this.point));
                        this.tell();
                    },
                    goal,
                    time
                )
            );
        this.board.drag({
            holds: ([x, y]) => {
                const [px, py] = this.board.px(...this.point);
                return Math.hypot(x - px, y - py) < 28;
            },
            move: (p, _, held) => held && put(p, 20),
            tap: (p) => put(p)
        });
        this.tell();
    }

    move(passed) {
        const [x, y] = this.point;
        const d = this.sweep(Math.hypot(x, y), [0.4, 5.2], 22, passed);
        const angle = Math.atan2(y, x) + passed * 0.22;
        this.point = [d * Math.cos(angle), d * Math.sin(angle)];
        this.away.set(d);
        this.tell();
    }

    tell() {
        const d = Math.hypot(...this.point) / this.radius;
        const text =
            d < 0.01
                ? 'The point is the centre: the folds wrap a circle.'
                : Math.abs(d - 1) < 0.01
                  ? 'The point is on the circle: all folds meet in the centre.'
                  : d < 1
                    ? 'The point is inside the circle: the folds wrap an ellipse.'
                    : 'The point is outside the circle: the folds wrap a hyperbola.';
        if (this.says.textContent !== text) this.says.textContent = text;
        this.describe(text);
    }

    draw(board, part) {
        const text = board.ink;
        const lines = folds(this.radius, ...this.point);
        board.curves(lines.subarray(0, 6 * Math.ceil((lines.length / 6) * part)), shown(SKY), 1, 1.5);
        board.curves(
            Float64Array.from(
                { length: 242 },
                (_, i) => this.radius * (i % 2 ? Math.sin : Math.cos)(((i >> 1) * TURN) / 120)
            ),
            text
        );
        board.dot(0, 0, 4, text);
        board.dot(...this.point, 8, text);
    }
}

/** An angle from −180° to 180°. */
const around = (v) => ((((v + 180) % 360) + 360) % 360) - 180;

class Strip extends Demo {
    constructor(place) {
        super(place, 1);
        this.view = [35, 160];
        this.entries = Entries.surface('(3.4+u*cos(n*t/2))*cos(t)', '(3.4+u*cos(n*t/2))*sin(t)', 'u*sin(n*t/2)');
        this.letters({ n: [0, 5, 1, 1] });
        this.sliders.querySelector('span').textContent = 'Half turns n';
        this.eyes = [
            this.slider('Turn', [-180, 180, 1, 35], (v) => {
                this.view[0] = around(this.view[0]);
                this.turn(0, v);
            }),
            this.slider('Tilt', [90, 180, 1, 160], (v) => this.turn(1, v))
        ];
        this.sliders.append(...this.eyes);
        this.controls.append(this.says);
        const turned = ([dx, dy]) => [this.view[0] + dx * 0.6, Math.min(Math.max(this.view[1] - dy * 0.4, 90), 180)];
        const put = (goals, time) =>
            goals.forEach((goal, i) => {
                this.turn(i, goal, time);
                this.eyes[i].set(i ? goal : around(goal));
            });
        this.board.drag({
            move: (_, way) => put(turned(way), 0),
            fling: (speed) => put(turned(speed.map((v) => v * 250)), 250)
        });
        this.changed();
    }

    /** The turn (0) or the tilt (1) goes to `goal`. */
    turn(i, goal, time) {
        this.glide(
            'xy'[i],
            () => this.view[i],
            (v) => (this.view[i] = v),
            goal,
            time
        );
    }

    move(passed) {
        this.view[0] += 24 * passed;
        this.eyes[0].set(around(this.view[0]));
        if (!this.says.textContent) this.changed();
    }

    changed() {
        const { n } = this.values;
        this.says.textContent =
            n % 2
                ? `${n === 1 ? 'The Möbius strip' : 'An odd number of half turns'}: one side and one edge.`
                : 'An even number of half turns: two sides and two edges.';
        this.describe(`A closed strip with ${n} half turns`);
    }

    draw(board, part) {
        const size = Math.min(board.width, board.height * 1.45);
        const [theta, phi] = this.view.map((v) => (v * Math.PI) / 180);
        const things = this.entries.paint(Math.max(part, 0.02) * TURN, 1.5, theta, phi, size, dark.matches);
        const { ctx } = board;
        ctx.save();
        // The engine puts the middle at 0.4 of the height
        ctx.translate((board.width - size) / 2, board.height / 2 - size * 0.4);
        ctx.lineWidth = 0.75;
        for (let i = 0; i < things.length;) {
            const corners = things[i];
            const paint = css(things[i + 1]);
            ctx.beginPath();
            for (let c = 0; c < corners; c++) ctx.lineTo(things[i + 2 + 2 * c], things[i + 3 + 2 * c]);
            if (corners === 2) {
                ctx.strokeStyle = paint;
                ctx.stroke();
            } else {
                ctx.fillStyle = paint;
                ctx.fill();
            }
            i += 2 + 2 * corners;
        }
        ctx.restore();
    }
}

class Field extends Demo {
    constructor(place) {
        super(place, 5.2);
        this.start = [0.1, 0];
        this.entries = Entries.system('y2', 'a*(1-y1^2)*y2-y1');
        this.letters({ a: [0, 4, 0.1, 1] });
        const go = (i, goal, time) =>
            this.glide(
                'xy'[i],
                () => this.start[i],
                (v) => (this.start[i] = v),
                goal,
                time
            );
        this.from = ['y1', 'y2'].map((name, i) =>
            this.slider(`Start ${name}`, [-4, 4, 0.1, this.start[i]], (v) => go(i, v))
        );
        this.sliders.append(...this.from);
        this.controls.prepend(make('p', { className: 'rule', textContent: 'y1′ = y2,  y2′ = a·(1 − y1²)·y2 − y1' }));
        const put = (p, time) =>
            this.board.at(...p).forEach((goal, i) => {
                go(i, goal, time);
                this.from[i].set(goal);
            });
        this.board.drag({
            holds: ([x, y]) => {
                const [px, py] = this.board.px(...this.start);
                return Math.hypot(x - px, y - py) < 28;
            },
            move: (p, _, held) => held && put(p, 20),
            tap: (p) => put(p)
        });
        this.describe('A field of arrows and the solution through the start point');
    }

    move(passed) {
        const [x, y] = this.start;
        const d = this.sweep(Math.hypot(x, y), [0.1, 3.2], 26, passed);
        const angle = Math.atan2(y, x) - passed * 0.5;
        this.start = [d * Math.cos(angle), d * Math.sin(angle)];
        this.from.forEach((slider, i) => slider.set(this.start[i]));
    }

    draw(board, part) {
        const { ctx, width, height } = board;
        const cell = Math.min(Math.max(width / 26, 18), 30);
        const places = [];
        for (let y = cell / 2; y < height; y += cell) for (let x = cell / 2; x < width; x += cell) places.push([x, y]);
        const slopes = this.entries.field(Float64Array.from(places.flatMap(([x, y]) => board.at(x, y))));
        ctx.strokeStyle = board.ink;
        ctx.globalAlpha = 0.5;
        ctx.lineWidth = 1.25;
        ctx.beginPath();
        places.forEach(([x, y], i) => {
            const [dx, dy] = [slopes[2 * i], -slopes[2 * i + 1]];
            const size = Math.hypot(dx, dy);
            if (!size) return;
            const [ux, uy] = [(dx / size) * cell * 0.31, (dy / size) * cell * 0.31];
            ctx.moveTo(x - ux, y - uy);
            ctx.lineTo(x + ux, y + uy);
            ctx.moveTo(x + ux * 0.2 - uy * 0.45, y + uy * 0.2 + ux * 0.45);
            ctx.lineTo(x + ux, y + uy);
            ctx.lineTo(x + ux * 0.2 + uy * 0.45, y + uy * 0.2 - ux * 0.45);
        });
        ctx.stroke();
        ctx.globalAlpha = 1;
        board.axes(['𝑦₁', '𝑦₂']);
        board.curves(this.entries.solution(...this.start, 40), shown(BLUE), part);
        board.dot(...this.start, 7, shown(BLUE));
    }
}

/** Entries that type themselves, each with its answer after it. */
class Exact {
    constructor(list) {
        if (calm.matches) return;
        this.rows = [...list.querySelectorAll('[data-entry]')];
        this.rows.forEach((row) => row.classList.add('waits'));
        this.seen = new IntersectionObserver(([entry]) => entry.isIntersecting && this.type(), { threshold: 0.3 });
        this.seen.observe(list);
    }

    async type() {
        this.seen.disconnect();
        const wait = (ms) => new Promise((done) => setTimeout(done, ms));
        for (const row of this.rows) {
            const text = make('span', { className: 'typed' });
            text.setAttribute('aria-hidden', 'true');
            row.querySelector('dt').append(text);
            for (const letter of row.dataset.entry) {
                text.textContent += letter;
                await wait(28);
            }
            await wait(250);
            text.remove();
            row.classList.replace('waits', 'answers');
            await wait(350);
            row.classList.remove('answers');
        }
    }
}

const typed =
    (name, kind, draw, rest) =>
    (...choices) =>
    (place) =>
        new Typed(place, { name, kind, choices, draw, ...rest });

const polar = typed(
    'r1(θ) =',
    'polar',
    (entries, board, part) => board.curves(entries.turn(10 * TURN * Math.max(part, 0.001), 4000), shown(BLUE), 1, 1.75),
    { axes: false, note: (text, { k }) => (text === ROSE ? `Petals: ${petals(k)}` : '') }
);

const implicit = typed('', 'relation', (entries, board, part, moving) =>
    board.curves(entries.curves(...board.window, board.width, board.height, moving ? 5 : 3), shown(BLUE), part)
);

// A letter has its smallest and largest value, its step, its first value, and the seconds that the stage takes for a tour
// , and the values of its map
const LEVEL = {
    text: 'x*sin(x)-y*sin(y)=a',
    half: 16,
    letters: { a: [-12, 12, 0.1, 0, 60, [-9, -3, 3, 9]] }
};
const WAVES = {
    text: 'cos(x)+cos(y)=a',
    half: 12,
    letters: { a: [-1.9, 1.9, 0.05, 0.3, 24, [-1.6, -1.2, -0.8, -0.4, 0, 0.4, 0.8, 1.2, 1.6]] }
};
const CUBIC = { text: 'y^2=x^3-a*x+b', half: 6, letters: { a: [-2, 5, 0.1, 3, 18], b: [-5, 5, 0.1, 1] } };

const DEMOS = {
    folds: (place) => new Folds(place),
    strip: (place) => new Strip(place),
    field: (place) => new Field(place),
    rose: polar({ text: ROSE, half: 10, letters: { k: [1, 5, 0.1, 2.4, 60] } }),
    level: implicit(LEVEL),
    relation: implicit(
        { text: 'x*sin(x)=y*sin(y)', half: 21 },
        CUBIC,
        { text: '(x^2+y^2)^2=a^2*(x^2-y^2)', half: 6, letters: { a: [0, 5, 0.1, 4.5] } },
        WAVES,
        { text: 'y=a*sin(x)+sin(a*x)', half: 10, letters: { a: [0, 6, 0.1, 3] } }
    ),
    exact: (place) => new Exact(place)
};

/** The stage: one large drawing that the small pictures under it choose. */
function stage(place, { slide, resize }) {
    const pictures = [...place.parentElement.querySelectorAll('[data-open]')];
    const panel = make('div', { className: 'live' });
    let now;
    const open = (picture) => {
        const before = now;
        const height = place.offsetHeight;
        const marked = pictures.find((other) => other.getAttribute('aria-pressed') === 'true');
        before?.end();
        for (const other of pictures) other.setAttribute('aria-pressed', other === picture);
        panel.replaceChildren();
        now = DEMOS[picture.dataset.open](panel);
        now.play();
        if (!before || calm.matches) return;
        blend(before.board, now.stage);
        now.controls.animate({ opacity: [0, 1] }, SOFT);
        resize(place, height);
        slide(marked, picture);
    };
    for (const picture of pictures) picture.addEventListener('click', () => open(picture));
    place.replaceChildren(panel);
    open(pictures[0]);
}

// One engine for all demos of a page: a second init() would swap the memory under the first
let engine;

/** `motion` has what the page moves with: slide() and resize(). */
export async function start(place, motion) {
    const name = place.dataset.demo;
    if (name !== 'exact') await (engine ??= init());
    if (name === 'stage') return stage(place, motion);
    if (name !== 'exact') {
        place.classList.add('live');
        place.replaceChildren();
    }
    DEMOS[name](place);
}
