// The worker of engine.js: the Calculator (calc.js, calc_bg.wasm) and Giac (giac/) in two WebAssembly modules.
/* global wasm_bindgen */

const GIAC_BYTES = 13657474; // of giac.wasm, for the progress: the server sends it compressed
const PAGE = 1 << 16;
const MUCH = 256 << 20; // memory of Giac that a phone should not keep

let printed = [];
let caseval; // of Giac; its other parts are in self.Module
let fresh; // the pages of Giac's memory after its start that are not empty

// Called by calc.wasm: one line of Giac code; what Giac prints, then its answer.
self.askGiac = (line) => {
    if (line === 'restart') return restartGiac();
    printed = [];
    try {
        const answer = caseval(line);
        return [...printed, answer].join('\n');
    } catch (e) {
        // The stack or the memory ran out: as the end of its process in the program.
        console.warn(e);
        restartGiac();
        return 'died';
    }
};

function keepGiac() {
    const words = new Int32Array(self.Module.wasmMemory.buffer);
    fresh = [];
    for (let at = 0; at < words.length; at += PAGE / 4) {
        const page = words.subarray(at, at + PAGE / 4);
        if (page.some((w) => w !== 0)) fresh.push([at, page.slice()]);
    }
    fresh.stack = self.Module.stackSave();
}

function restartGiac() {
    const words = new Int32Array(self.Module.wasmMemory.buffer).fill(0);
    for (const [at, page] of fresh) words.set(page, at);
    self.Module.stackRestore(fresh.stack);
    caseval('print("")'); // ends a line that was half written
    return '';
}

async function compile(url, onBytes) {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`app/${url} is missing (${response.status})`);
    const counted = new TransformStream({
        transform(chunk, controller) {
            onBytes?.(chunk.length);
            controller.enqueue(chunk);
        }
    });
    const body = response.body.pipeThrough(counted);
    return WebAssembly.compileStreaming(new Response(body, { headers: { 'Content-Type': 'application/wasm' } }));
}

function startGiac(module) {
    return new Promise((resolve, reject) => {
        self.Module = {
            print: (text) => printed.push(text),
            // print() of Giac writes here, next to its remarks; an answer starts with its number.
            printErr: (text) => text.startsWith('@') && printed.push(text),
            instantiateWasm(imports, done) {
                WebAssembly.instantiate(module, imports).then(done, reject);
                return {};
            },
            onAbort: reject,
            onRuntimeInitialized() {
                caseval = self.Module.cwrap('caseval', 'string', ['string']);
                resolve();
            }
        };
        importScripts('giac/giac.js');
    });
}

// `kept`: the compiled modules of an earlier worker.
async function start({ kept }) {
    const calc = kept.calc ?? (await compile('calc_bg.wasm'));
    postMessage({ kept: { calc } });
    importScripts('calc.js');
    await wasm_bindgen({ module_or_path: calc });
}

let states; // of each session, as lines for `restore`
let session;

/** The names of a session take the place of those of another one. */
function open(next) {
    if (next === session) return;
    const names = wasm_bindgen.variables().filter((_, i) => i % 2 === 0);
    const gone = names.map((name) => name.replace(/\(.*/, '')).flatMap((name) => [`Unlock ${name}`, `DelVar ${name}`]);
    wasm_bindgen.restore([...gone, 'Ans=', ...(states[next] ?? [])]);
    session = next;
}

async function startEngine({ kept }) {
    let bytes = 0;
    const count = (n) => postMessage({ progress: Math.min((bytes += n) / GIAC_BYTES, 1) });
    const module = kept.giac ?? (await compile('giac/giac.wasm', count));
    postMessage({ kept: { giac: module } });
    await startGiac(module);
    await calculator;
    wasm_bindgen.prepare();
    keepGiac();
}

const calls = {
    ready: () => true,
    evaluate(text, modes) {
        const start = performance.now();
        const answer = wasm_bindgen.evaluate(text, modes);
        const ms = performance.now() - start;
        const { ok, linear, mathml, warnings, error, output } = answer;
        answer.free();
        return { ok, linear, mathml, warnings, error, output, ms };
    },
    typeset: (text) => wasm_bindgen.typeset(text),
    spelled: (text) => wasm_bindgen.spelled(text),
    variables() {
        const all = wasm_bindgen.variables();
        return Array.from({ length: all.length / 2 }, (_, i) => ({ name: all[2 * i], linear: all[2 * i + 1] }));
    },
    functionValues: (name, xs, modes) => wasm_bindgen.functionValues(name, xs, modes)
};
const WITHOUT_GIAC = ['typeset', 'spelled'];

let calculator;
let engine;
self.onmessage = async ({ data }) => {
    if (data.start) {
        states = data.start.states;
        calculator = start(data.start);
        engine = startEngine(data.start);
        engine.catch(() => {}); // told to each call that needs it
        return;
    }
    const { id, call, args, of } = data;
    try {
        await calculator;
        if (!WITHOUT_GIAC.includes(call)) await engine;
    } catch (e) {
        postMessage({ id, failed: e.message });
        return;
    }
    try {
        if (of !== undefined) open(of);
        const value = calls[call](...args);
        if (call === 'evaluate') states[of] = wasm_bindgen.state();
        const state = call === 'evaluate' ? { [of]: states[of] } : undefined;
        postMessage({ id, value, state, large: self.Module?.wasmMemory?.buffer.byteLength > MUCH });
    } catch (e) {
        // The calculator is in an unknown state.
        console.error(e);
        postMessage({ id, crashed: e instanceof RangeError ? 'Error: Recursion too deep' : 'Error: Internal error' });
    }
};
