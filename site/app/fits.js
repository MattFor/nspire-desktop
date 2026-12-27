// The regressions of Data & Statistics, as the program computes and writes them.
import { shown } from './pages.js';

const sum = (list) => list.reduce((a, b) => a + b, 0);
export const mean = (list) => sum(list) / list.length;
export function median(list) {
    const sorted = [...list].sort((a, b) => a - b);
    const half = sorted.length >> 1;
    return sorted.length % 2 ? sorted[half] : (sorted[half - 1] + sorted[half]) / 2;
}
/** The sample's standard deviation. */
export function deviation(list) {
    const m = mean(list);
    return Math.sqrt(sum(list.map((v) => (v - m) ** 2)) / (list.length - 1));
}

/** The coefficients of the polynomial of least squares, the constant first, or null. */
function polynomial(xs, ys, degree) {
    if (new Set(xs).size <= degree) return null;
    // About the middle and in units of the spread: the equations stay well conditioned
    const middle = mean(xs);
    const unit = Math.max(...xs.map((x) => Math.abs(x - middle)));
    const ts = xs.map((x) => (x - middle) / unit);
    const size = degree + 1;
    const rows = Array.from({ length: size }, (_, i) => [
        ...Array.from({ length: size }, (_, j) => sum(ts.map((t) => t ** (i + j)))),
        sum(ts.map((t, k) => ys[k] * t ** i))
    ]);
    for (let i = 0; i < size; i++) {
        const best = rows.slice(i).reduce((b, row, k) => (Math.abs(row[i]) > Math.abs(rows[b][i]) ? k + i : b), i);
        [rows[i], rows[best]] = [rows[best], rows[i]];
        for (let k = 0; k < size; k++) {
            if (k === i) continue;
            const by = rows[k][i] / rows[i][i];
            for (let j = i; j <= size; j++) rows[k][j] -= by * rows[i][j];
        }
    }
    // Back to powers of x: Horner's scheme with (x − middle) / unit
    let out = [0];
    for (let i = degree; i >= 0; i--) {
        const next = Array(out.length + 1).fill(0);
        out.forEach((c, j) => {
            next[j + 1] += c / unit;
            next[j] -= (c * middle) / unit;
        });
        next[0] += rows[i][size] / rows[i][i];
        out = next;
    }
    out = out.slice(0, size);
    return out.every(Number.isFinite) ? out : null;
}

const value = (c, x) => c.reduceRight((all, k) => all * x + k, 0);

/** The share of the spread of `ys` that `f` explains. */
function share(xs, ys, f) {
    const m = mean(ys);
    return 1 - sum(ys.map((y, i) => (y - f(xs[i])) ** 2)) / sum(ys.map((y) => (y - m) ** 2));
}

const POWERS = ['', '·x', '·x²', '·x³', '·x⁴'];
const written = (c, order = c.map((_, i) => c.length - 1 - i)) =>
    `y = ${order.map((i) => shown(c[i]) + POWERS[i]).join('+')}`.replaceAll('+−', '−');

const fitted = (degree, order) => (xs, ys) => {
    const c = polynomial(xs, ys, degree);
    if (!c) return null;
    const f = (x) => value(c, x);
    return { f, c, text: written(c, order), score: `${degree > 1 ? 'R²' : 'r²'} = ${shown(share(xs, ys, f))}` };
};

/** A line through the points after `onX` and `onY`, as the calculator fits power, exponential and logarithmic curves. */
const straightened = (onX, onY, build) => (xs, ys) => {
    if ((onX && xs.some((x) => x <= 0)) || (onY && ys.some((y) => y <= 0))) return null;
    const us = onX ? xs.map(Math.log) : xs;
    const vs = onY ? ys.map(Math.log) : ys;
    const c = polynomial(us, vs, 1);
    return c && { ...build(...c), score: `r² = ${shown(share(us, vs, (u) => value(c, u)))}` };
};

function medians(xs, ys) {
    const all = xs.map((x, i) => [x, ys[i]]).sort((a, b) => a[0] - b[0]);
    if (all.length < 3) return null;
    // The outer groups are alike: 3k + 1 cases give the middle one more, 3k + 2 the outer ones
    const outer = Math.floor((all.length + 1) / 3);
    const groups = [all.slice(0, outer), all.slice(outer, -outer), all.slice(-outer)];
    const [[x1, y1], [x2, y2], [x3, y3]] = groups.map((g) => [median(g.map((p) => p[0])), median(g.map((p) => p[1]))]);
    if (x3 === x1) return null;
    const m = (y3 - y1) / (x3 - x1);
    const c = [(y1 + y2 + y3 - m * (x1 + x2 + x3)) / 3, m];
    return { f: (x) => value(c, x), c, text: written(c) };
}

/** Each takes the lists and gives `{f, text, score}`, or null where the data has no such fit. */
export const FITS = {
    'Linear (mx+b)': fitted(1),
    'Linear (a+bx)': fitted(1, [0, 1]),
    'Median-Median': medians,
    Quadratic: fitted(2),
    Cubic: fitted(3),
    Quartic: fitted(4),
    Power: straightened(true, true, (a, b) => ({
        f: (x) => Math.exp(a) * x ** b,
        text: `y = ${shown(Math.exp(a))}·x^(${shown(b)})`
    })),
    Exponential: straightened(false, true, (a, b) => ({
        f: (x) => Math.exp(a + b * x),
        text: `y = ${shown(Math.exp(a))}·(${shown(Math.exp(b))})^x`
    })),
    Logarithmic: straightened(true, false, (a, b) => ({
        f: (x) => a + b * Math.log(x),
        text: `y = ${shown(a)}+${shown(b)}·ln(x)`.replace('+−', '−')
    }))
};
