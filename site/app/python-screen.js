// The drawing screen of a Python program, pixel by pixel: 318 × 212, as crates/nspire-python/src/canvas.rs has it.

export const WIDTH = 318;
export const HEIGHT = 212;
const WHITE = 0xffffffff;
const PENS = [1, 3, 5];
const TURN = 2 * Math.PI;
/** Half the width of the rows of a `plot_xy` symbol, from the middle one down. */
const SYMBOLS = {
    1: [2, 2, 1],
    3: [1, 1],
    7: [0],
    8: [3, 3, 3, 2],
    10: [5, 5, 5, 4, 3, 2],
    12: [7, 7, 7, 7, 6, 6, 5, 3]
};
const HALF = { 1: 1, 2: 1, 3: 3, 4: 3, 5: 1, 6: 1, 7: 7, 8: 8, 9: 8, 10: 10, 11: 10, 12: 12, 13: 12 };

const whole = (list) => list.every(Number.isInteger);

export class Screen {
    pixels = new Uint32Array(WIDTH * HEIGHT).fill(WHITE);
    back = null;
    colour = 0xff000000;
    pen = [1, 0];

    get to() {
        return this.back ?? this.pixels;
    }

    dot(x, y) {
        if (x >= 0 && y >= 0 && x < WIDTH && y < HEIGHT) this.to[y * WIDTH + x] = this.colour;
    }

    /** The pixels from `a` to before `b` in a row. */
    row(y, a, b, colour = this.colour) {
        if (y < 0 || y >= HEIGHT) return;
        a = Math.max(0, a);
        b = Math.min(WIDTH, b);
        if (a < b) this.to.fill(colour, y * WIDTH + a, y * WIDTH + b);
    }

    box(x, y, w, h, colour) {
        for (let v = Math.max(0, y); v < Math.min(HEIGHT, y + h); v++) this.row(v, x, x + w, colour);
    }

    /** A path of points with the pen of now; the dashes go on over its corners. */
    stroke(points) {
        const [width, style] = this.pen;
        const [on, all] = [
            [Infinity, Infinity],
            [width, 3 * width],
            [3 * width, 5 * width]
        ][style];
        let along = 0;
        let way = null;
        for (let i = 1; i < points.length; i++) {
            const [x, y] = points[i - 1];
            const [dx, dy] = [points[i][0] - x, points[i][1] - y];
            const long = Math.hypot(dx, dy);
            const count = Math.ceil(Math.max(Math.abs(dx), Math.abs(dy)));
            // A line far outside the screen is as long as a program wants it: only the part near the screen counts
            let [from, to] = [0, 1];
            for (const [at, d, size] of [
                [x, dx, WIDTH],
                [y, dy, HEIGHT]
            ]) {
                if (d) {
                    const ends = [(-9 - at) / d, (size + 9 - at) / d].sort((a, b) => a - b);
                    [from, to] = [Math.max(from, ends[0]), Math.min(to, ends[1])];
                } else if (at < -9 || at > size + 9) to = -1;
            }
            if (width > 1 && long) {
                const [u, v] = [dx / long, dy / long];
                const first = on === Infinity ? along : Math.floor((along + from * long) / all) * all;
                for (let dash = first; dash < along + to * long; dash += all) {
                    const [a, b] = [Math.max(from * long, dash - along), Math.min(to * long, dash + on - along)];
                    if (a >= b) continue;
                    const corner = (s, side) => [
                        x + u * s - (side * v * width) / 2,
                        y + v * s + (side * u * width) / 2
                    ];
                    this.fill([corner(a, 1), corner(b, 1), corner(b, -1), corner(a, -1)]);
                }
                // The outside of a corner
                const reach = (width - 1) / 2;
                if (way && on === Infinity && way[0] * u + way[1] * v < 0.9)
                    this.box(Math.round(x) - reach, Math.round(y) - reach, width, width);
                way = [u, v];
                along += long;
                continue;
            }
            for (let k = Math.floor(from * count); k <= Math.ceil(to * count); k++) {
                const s = count ? k / count : 0;
                if ((along + s * long) % all >= on) continue;
                this.dot(Math.round(x + dx * s), Math.round(y + dy * s));
            }
            along += long;
        }
    }

    /** Points of an ellipse around (x, y), the angles in radians, anticlockwise. */
    round(x, y, a, b, start = 0, span = TURN) {
        // Longer pieces under a thick pen: its edge stays smooth
        const step = this.pen[0] > 1 ? 4 : 1;
        const count = Math.min(720, Math.max(16, Math.ceil((Math.abs(span) * Math.max(a, b)) / step)));
        return Array.from({ length: count + 1 }, (_, i) => {
            const angle = start + (span * i) / count;
            return [x + a * Math.cos(angle), y - b * Math.sin(angle)];
        });
    }

    /** The inside of a closed path, by the nonzero rule: the pixels with their centre in it, or on its top or left. */
    fill(points) {
        const ys = points.map(([, y]) => y);
        const [top, foot] = [
            Math.max(0, Math.ceil(Math.min(...ys))),
            Math.min(HEIGHT - 1, Math.floor(Math.max(...ys)))
        ];
        for (let y = top; y <= foot; y++) {
            const cuts = [];
            points.forEach(([x1, y1], i) => {
                const [x2, y2] = points[(i + 1) % points.length];
                if (y1 <= y === y2 <= y) return;
                cuts.push([x1 + ((y - y1) * (x2 - x1)) / (y2 - y1), y1 <= y ? 1 : -1]);
            });
            cuts.sort((a, b) => a[0] - b[0]);
            let turns = 0;
            cuts.forEach(([x, way], i) => {
                turns += way;
                if (turns) this.row(y, Math.ceil(x), Math.ceil(cuts[i + 1][0]));
            });
        }
    }

    text(x, y, text) {
        this.paper ??= new OffscreenCanvas(WIDTH, HEIGHT).getContext('2d', { willReadFrequently: true });
        const { paper } = this;
        paper.clearRect(0, 0, WIDTH, HEIGHT);
        paper.font = '11px sans-serif';
        paper.fillText(text, x, y);
        const { data } = paper.getImageData(0, 0, WIDTH, HEIGHT);
        const { to, colour } = this;
        for (let i = 0; i < to.length; i++) {
            const part = data[4 * i + 3] / 255;
            if (!part) continue;
            const mix = (shift) =>
                Math.round(((to[i] >>> shift) & 255) * (1 - part) + ((colour >>> shift) & 255) * part) << shift;
            to[i] = (0xff000000 | mix(16) | mix(8) | mix(0)) >>> 0;
        }
    }

    symbol(x, y, shape) {
        const half = SYMBOLS[HALF[shape]];
        if (!half) return;
        const inside = (u, v) => Math.abs(u) <= (half[Math.abs(v)] ?? -1);
        const edge = (u, v) => !inside(u + 1, v) || !inside(u - 1, v) || !inside(u, v + 1) || !inside(u, v - 1);
        const size = half[0];
        for (let v = -size; v <= size; v++) {
            for (let u = -size; u <= size; u++) {
                const on =
                    shape === 5
                        ? Math.abs(u) === Math.abs(v)
                        : shape === 6
                          ? u === 0 || v === 0
                          : inside(u, v) && (![2, 4, 9, 11, 13].includes(shape) || edge(u, v));
                if (on) this.dot(x + u, y + v);
            }
        }
    }

    /** One operation of ti_draw or ti_image. What does not fit is left out, as in the app. */
    apply([op, ...a]) {
        const [x, y, w, h] = a;
        const plain = whole(a);
        if (op === 'color' && plain) this.colour = (0xff000000 | (a[2] << 16) | (a[1] << 8) | a[0]) >>> 0;
        else if (op === 'pen') this.pen = [PENS[a[0]], a[1]];
        else if (op === 'buffer') this.back ??= this.pixels.slice();
        else if (op === 'paint') this.back && this.pixels.set(this.back);
        else if (op === 'clear') a.length ? this.box(x, y, w, h, WHITE) : this.to.fill(WHITE);
        else if (op === 'line' && plain)
            this.stroke([
                [x, y],
                [w, h]
            ]);
        else if (op === 'rect' && plain)
            this.stroke([
                [x, y],
                [x + w, y],
                [x + w, y + h],
                [x, y + h],
                [x, y]
            ]);
        else if (op === 'frect' && plain) this.box(x, y, w, h);
        else if (op === 'circle' && plain) this.stroke(this.round(x, y, w, w));
        else if (op === 'fcircle' && plain) {
            // A pixel that the edge only touches counts at the top and on the left, as in the app
            for (let v = Math.max(-w, -y); v < Math.min(w, HEIGHT - y); v++) {
                const half = Math.sqrt(w * w - v * v);
                this.row(y + v, x - Math.floor(half), x + Math.max(1, Math.ceil(half)));
            }
        } else if ((op === 'arc' || op === 'farc') && w > 0 && h > 0 && a.every(Number.isFinite)) {
            const span = Math.min(360, Math.max(-360, a[5]));
            const middle = [x + w / 2, y + h / 2];
            const arc = this.round(...middle, w / 2, h / 2, (a[4] * TURN) / 360, (span * TURN) / 360);
            if (op === 'arc') this.stroke(arc);
            else this.fill([middle, ...arc]);
        } else if (op === 'poly' && whole(x) && whole(y)) this.stroke(x.map((u, i) => [u, y[i]]));
        else if (op === 'fpoly' && whole(x) && whole(y) && x.length) this.fill(x.map((u, i) => [u, y[i]]));
        else if (op === 'text') this.text(x, y, String(w).slice(0, 1024));
        else if (op === 'plot' && plain) this.symbol(x, y, w);
        else if (op === 'image') {
            for (let i = 0; i < w * h; i++) {
                const [u, v] = [x + (i % w), y + Math.floor(i / w)];
                if (u < 0 || v < 0 || u >= WIDTH || v >= HEIGHT) continue;
                const rgb = parseInt(a[4].substr(6 * i, 6), 16);
                this.to[v * WIDTH + u] = (0xff000000 | ((rgb & 255) << 16) | (rgb & 0xff00) | (rgb >> 16)) >>> 0;
            }
        }
    }
}
