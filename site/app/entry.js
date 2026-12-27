// The line under the terminal of the Compute page that computes. The first entry loads engine.js, and with it Giac.
import { make } from './pages.js';

// The compiled engine is not in git (giac/README.md), so a page on the own computer asks for it with `?engine`
const HERE = /^(localhost|127\.|\[::1\])/.test(location.host);

export function open(place) {
    if (HERE && !location.search.includes('engine')) return;
    const log = make('div', { role: 'log' });
    const input = make('input', {
        'aria-label': 'Expression',
        autocapitalize: 'off',
        autocomplete: 'off',
        enterKeyHint: 'go',
        spellcheck: false,
        value: 'factor(2^67-1)'
    });
    const send = make('button', {}, 'Evaluate');
    const form = make('form', {}, make('i', {}, '$ '), make('b', {}, 'nspire-compute eval'), input, send);
    let engine;
    let runs = false;

    const answered = async (text, out) => {
        out.textContent = 'The engine loads';
        ({ engine } = await import('./engine.js'));
        const before = engine.onprogress;
        engine.onprogress = (part) => {
            before?.(part);
            out.textContent = `The engine loads: ${Math.round(part * 100)} %`;
        };
        try {
            engine.load();
            await engine.ready;
        } finally {
            engine.onprogress = before;
        }
        out.textContent = '…';
        [send.textContent, send.disabled] = ['Break', false];
        const { ok, linear, error, warnings } = await engine.evaluate(text, {}, 'compute');
        return [ok ? linear : error.replace(/ \(at byte \d+\)$/, ''), ...warnings].join('\n');
    };

    form.onsubmit = async (e) => {
        e.preventDefault();
        if (runs) return send.disabled || engine.break();
        const text = input.value.trim();
        if (!text) return;
        const out = make('span', { className: 'out' });
        const quote = text.includes("'") ? '"' : "'";
        log.append(
            make('div', {}, make('i', {}, '$ '), make('b', {}, `nspire-compute eval ${quote}${text}${quote}`), out)
        );
        [runs, send.disabled] = [true, true];
        try {
            out.textContent = await answered(text, out);
        } catch {
            out.textContent = 'The engine did not load.';
        }
        [runs, send.textContent, send.disabled] = [false, 'Evaluate', false];
        // Only there: select() takes the focus, and a phone then opens its keyboard
        if (document.activeElement === input) input.select();
    };
    place.replaceChildren(log, form);
}
