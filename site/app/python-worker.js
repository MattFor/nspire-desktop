// MicroPython in a worker: the programs of the Python page, with the app's own ti_* modules.
//
// A worker cannot wait for the page while a program runs. So `input()` and other questions work like this: the
// worker sends the question and stops there; the page ends it, and a new one runs everything again with the answer.
// Clocks, random seeds and answers come from a tape, so the second run is the same as the first, only silent.
import { loadMicroPython } from './micropython/micropython.mjs';
import { HEIGHT, Screen, WIDTH } from './python-screen.js';

const clock = performance.now.bind(performance);
const date = Date.now;
const chance = crypto.getRandomValues.bind(crypto);
let tape = [];
let at = 0;
// The start is the same in each worker of a session: the page names the worker after its first moment
let started = false;
const known = () => at < tape.length;
function taped(get) {
    // shortcut: 5 million clock readings, after them a question is an error; a shared buffer needs the header COEP
    if (!known() && at < 5e6) tape.push(get());
    return at < 5e6 ? tape[at++] : get();
}
Date.now = () => (started ? taped(date) : Number(self.name));
crypto.getRandomValues = (array) => array.map(() => taped(() => chance(new Uint32Array(1))[0]));

let screen = new Screen();
let [output, painted, last, burst] = [[], false, 0, 0];
const text = new TextDecoder();

function flush() {
    last = clock();
    if (known()) output = [];
    const out = output.length ? text.decode(Uint8Array.from(output), { stream: true }) : '';
    output = [];
    if (out) postMessage({ out });
    if (!painted || known()) return;
    painted = false;
    const pixels = screen.pixels.slice();
    postMessage({ pixels, width: WIDTH, height: HEIGHT }, [pixels.buffer]);
}

/** Shows the first changes at once, and those of a flood 60 times a second. */
function changed() {
    const now = clock();
    if (now - last > 200) burst = 0;
    if (burst++ < 20 || now - last > 16) flush();
}

const parse = (json) => {
    try {
        return JSON.parse(json);
    } catch {
        // Infinity and NaN
        return null;
    }
};
const say = (value) => JSON.stringify({ value });
const refuse = (error, message) => JSON.stringify({ error, message });
const isNumber = (v) => typeof v === 'number';
let vars = {};
const past = [];

function question(...need) {
    return taped(() => {
        flush();
        if (at >= 5e6) return refuse('RuntimeError', 'too many clock readings before a question');
        postMessage({ need, commands: past, tape });
        // The page ends this worker
        for (;;);
    });
}

const host = {
    msg(json) {
        const [kind, ...args] = parse(json) ?? [];
        if (kind === 'd') {
            screen.apply(args);
            painted = true;
            changed();
        } else if (kind === 'h') {
            flush();
            if (!known()) postMessage({ clear: true });
        }
    },
    call(json) {
        const [op, name, value] = parse(json) ?? [];
        if (op === 'input') return question('input', name);
        if (op === 'store' || op === 'store_list') {
            if (!value && value !== 0) return refuse('ValueError', `${name ?? 'The value'} cannot be stored`);
            vars[name.toLowerCase()] = value;
            if (!known()) postMessage({ store: [name, value] });
            return say(null);
        }
        if (op === 'recall' || op === 'recall_list') {
            const got = vars[name.toLowerCase()];
            if (got === undefined) return question(op, name);
            const fits = op === 'recall' ? isNumber(got) : Array.isArray(got) && got.every(isNumber);
            return fits ? say(got) : refuse('TypeError', `Variable must be a ${op === 'recall' ? 'number' : 'list'}`);
        }
        if (op === 'eval') return question('eval', name, value);
        if (op === 'image') return say(null);
        return refuse(
            'RuntimeError',
            `${{ key: 'get_key', mouse: 'get_mouse' }[op] ?? op}() does not work in the browser`
        );
    },
    sleep(ms) {
        if (known()) return;
        flush();
        const end = clock() + ms;
        while (clock() < end);
    }
};

const FILES = ['_app', 'ti_draw', 'ti_image', 'ti_plotlib', 'ti_system', 'time'];
const start = (async () => {
    const sources = await Promise.all(
        FILES.map(async (name) => {
            const got = await fetch(new URL(`micropython/${name}.py`, import.meta.url));
            if (!got.ok) throw new Error(`${name}.py: ${got.status}`);
            return got.text();
        })
    );
    const python = await loadMicroPython({
        heapsize: 16 << 20,
        pystack: 32 << 10,
        linebuffer: false,
        stdout: (bytes) => {
            if (isNumber(bytes)) output.push(bytes);
            else output.push(...bytes);
            if (output.at(-1) === 10) changed();
        }
    });
    python.registerJsModule('_host', host);
    python.FS.mkdirTree('/lib');
    FILES.forEach((name, i) => {
        const head = name === '_app' ? '' : 'from _app import _msg, _call, _utime\n';
        python.FS.writeFile(`/lib/${name}.py`, head + sources[i]);
    });
    // Before `.frozen`, which has a `time` of its own
    python.runPython('import sys\nsys.path.insert(1, "/lib")');
    return [python, python.pyimport('_app')];
})();

let turn = Promise.resolve();
onmessage = ({ data }) => {
    turn = turn.then(async () => {
        try {
            const [python, app] = await start;
            started = true;
            tape = data.tape ?? tape;
            for (const command of data.commands) {
                past.push(command);
                const { kind, name, source, files = {} } = command;
                vars = { ...vars, ...command.vars };
                for (const [file, code] of Object.entries(files)) python.FS.writeFile(`/${file}.py`, code);
                if (kind === 'run') screen = new Screen();
                const error = app.command(kind, name ?? '', source);
                const final = command === data.commands.at(-1);
                flush();
                if (final) postMessage({ done: kind, error, names: JSON.parse(app.names()) });
            }
        } catch (e) {
            postMessage({ crash: String(e.message ?? e) });
        }
    });
};
