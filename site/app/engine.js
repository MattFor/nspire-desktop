// The Calculator of Nspire Desktop on a web page. A worker computes, so the page stays responsive; Break ends the
// worker and starts one with the same variables.

const MODES = {
    angle: [2, ['Radian', 'Degree', 'Gradian']],
    exponential: [3, ['Normal', 'Scientific', 'Engineering']],
    complex: [4, ['Real', 'Rectangular', 'Polar']],
    mode: [5, ['Auto', 'Approximate', 'Exact']],
    vector: [6, ['Rectangular', 'Cylindrical', 'Spherical']],
    base: [7, ['Decimal', 'Hex', 'Binary']],
    units: [8, ['SI', 'Eng/US']]
};
const LIMIT = 60_000; // ms for one entry

/** Settings as the pairs of numbers of TI's setMode. */
function modes({ display = 'Float 6', ...settings } = {}) {
    const [, form, digits] = /^(Float|Fix) ?(\d*)$/.exec(display) ?? [];
    const pairs = [1, form === 'Fix' ? 14 + Number(digits) : 1 + Number(digits ?? 6)];
    for (const [name, value] of Object.entries(settings)) {
        const [mode, values] = MODES[name] ?? [];
        const at = values?.indexOf(value) ?? -1;
        if (at < 0) throw new RangeError(`Unknown setting ${name}: ${value}`);
        pairs.push(mode, at + 1);
    }
    return new Uint8Array(pairs);
}

let worker;
let state = [];
const kept = {};
const waiting = new Map(); // by number, in the order of the calls
let last = 0;
let timer;

function start() {
    worker = new Worker(new URL('worker.js', import.meta.url));
    worker.onmessage = ({ data }) => receive(data);
    worker.onerror = (e) => fail(e.message);
    worker.postMessage({ start: { kept, state } });
    for (const [id, { call, args }] of waiting) worker.postMessage({ id, call, args });
}

function restart() {
    worker.terminate();
    clearTimeout(timer);
    timer = undefined;
    start();
}

/** Every call that waits ends with the reason: the files did not load. */
function fail(reason) {
    worker?.terminate();
    worker = undefined;
    for (const { reject } of waiting.values()) reject(new Error(reason));
    waiting.clear();
}

function receive({ id, value, state: now, progress, kept: module, failed, crashed, large }) {
    if (progress !== undefined) return engine.onprogress?.(progress);
    if (module) return Object.assign(kept, module);
    if (failed) return fail(failed);
    state = now ?? state;
    settle(id, crashed ? stopped(crashed, waiting.get(id)) : value);
    if (crashed || large) restart();
}

function settle(id, value) {
    waiting.get(id)?.resolve(value);
    waiting.delete(id);
    clearTimeout(timer);
    timer = undefined;
    watch();
}

/** The limit counts from the start of an entry, not while Giac loads. */
function watch() {
    if (loaded && !timer && running()) timer = setTimeout(() => engine.break(), LIMIT);
}

const running = () => [...waiting].find(([, { call }]) => call === 'evaluate' || call === 'functionValues');

const stopped = (error, { call, args } = {}) =>
    call === 'functionValues'
        ? args[1].fill(NaN)
        : { ok: false, linear: '', mathml: '', warnings: [], error, output: [], ms: 0 };

function ask(call, ...args) {
    if (!worker) start();
    return new Promise((resolve, reject) => {
        const id = ++last;
        waiting.set(id, { call, args, resolve, reject });
        worker.postMessage({ id, call, args });
        watch();
    });
}

let loaded = false;
let load;
const ready = new Promise((resolve, reject) => {
    load = () => {
        load = () => {};
        ask('ready').then(() => {
            loaded = true;
            watch();
            resolve();
        }, reject);
    };
});
ready.catch(() => {}); // the calls that wait tell it too

export const engine = {
    /** Settled once Giac is loaded: when the page is idle, or after the first call. */
    ready,
    /** Called with the loaded part of Giac, 0 to 1. */
    onprogress: undefined,
    load: () => load(),

    evaluate(text, settings) {
        load();
        return ask('evaluate', text, modes(settings));
    },
    /** Ends the entry that runs; its answer is TI's error. */
    break() {
        const [id, asked] = running() ?? [];
        if (!id || !loaded) return;
        asked.resolve(stopped('Error: Break', asked));
        waiting.delete(id);
        restart();
        watch();
    },
    /** `define("f(x)", "x^2")`, `define("a", "5")` */
    define: (name, text) => engine.evaluate(`Define ${name}=${text}`),
    variables: () => ask('variables'),
    /** The value of a defined function or of a built-in one; NaN where it has none. */
    functionValue: async (name, x, settings) => (await engine.functionValues(name, [x], settings))[0],
    /** The points of a graph in one call. */
    functionValues(name, xs, settings) {
        load();
        return ask('functionValues', name, Float64Array.from(xs), modes(settings));
    },
    /** MathML of an entry as typed; "" while it cannot be read. */
    typeset: (text) => ask('typeset', text),
    /** The entry in the program's spelling; "" while it cannot be read. */
    spelled: (text) => ask('spelled', text)
};

(globalThis.requestIdleCallback ?? setTimeout)(() => load());
