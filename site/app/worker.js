// The worker of engine.js: the Calculator (calc.js, calc_bg.wasm) and Giac (giac/) in two WebAssembly modules.
/* global wasm_bindgen */
importScripts('calc.js');

const GIAC_BYTES = 23670000; // of giac.wasm, for the progress: the server sends it compressed
const PAGE = 1 << 16;
const MUCH = 256 << 20; // memory of Giac that a phone should not keep

let printed = [];
let giac; // the exports of giac.wasm
let caseval;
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
    const words = new Int32Array(giac.memory.buffer);
    fresh = [];
    for (let at = 0; at < words.length; at += PAGE / 4) {
        const page = words.subarray(at, at + PAGE / 4);
        if (page.some((w) => w !== 0)) fresh.push([at, page.slice()]);
    }
    fresh.stack = giac.emscripten_stack_get_current();
}

function restartGiac() {
    const words = new Int32Array(giac.memory.buffer).fill(0);
    for (const [at, page] of fresh) words.set(page, at);
    giac._emscripten_stack_restore(fresh.stack);
    caseval('print("")'); // ends a line that was half written
    return '';
}

async function compile(url, onBytes) {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`${url}: ${response.status}`);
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
                WebAssembly.instantiate(module, imports).then((instance) => {
                    giac = instance.exports;
                    done(instance);
                }, reject);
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
    await wasm_bindgen({ module_or_path: calc });
}

async function startEngine({ kept, state }) {
    let bytes = 0;
    const count = (n) => postMessage({ progress: Math.min((bytes += n) / GIAC_BYTES, 1) });
    const module = kept.giac ?? (await compile('giac/giac.wasm', count));
    postMessage({ kept: { giac: module } });
    await startGiac(module);
    await calculator;
    wasm_bindgen.prepare();
    keepGiac();
    if (state.length) wasm_bindgen.restore(state);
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
        calculator = start(data.start);
        engine = startEngine(data.start);
        engine.catch(() => {}); // told to each call that needs it
        return;
    }
    const { id, call, args } = data;
    try {
        await calculator;
        if (!WITHOUT_GIAC.includes(call)) await engine;
    } catch (e) {
        postMessage({ id, failed: String(e) });
        return;
    }
    try {
        const value = calls[call](...args);
        const state = call === 'evaluate' ? wasm_bindgen.state() : undefined;
        postMessage({ id, value, state, large: giac?.memory.buffer.byteLength > MUCH });
    } catch (e) {
        // The calculator is in an unknown state.
        console.error(e);
        postMessage({ id, crashed: e instanceof RangeError ? 'Error: Recursion too deep' : 'Error: Internal error' });
    }
};
