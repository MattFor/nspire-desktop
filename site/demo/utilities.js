// Utilities of the Documents Toolbox: the program's templates, symbols and catalog, one section open at a time.
import { ask, make } from '../app/pages.js';
import { glyphs, symbols, templates, wizard_of } from './engine.js';

/** The program's mark for a name with a dialog. */
const WAND =
    '<svg viewBox="0 0 14 14" width="14" height="14" fill="none" stroke="currentColor" role="img" aria-label="Wizard"><path stroke-width="2" d="M1.5 12.5 8.4 5.6"/><path d="M7.4 3.5h6.2M10.5.4v6.2M9.2 2.2l2.6 2.6M9.2 4.8l2.6-2.6"/></svg>';

let rows;
/** The rows of the program's catalog, loaded with the first section that needs them. */
const catalog = () =>
    (rows ??= fetch(new URL('catalog.tsv', import.meta.url))
        .then((answer) => (answer.ok ? answer.text() : Promise.reject(answer.status)))
        .then((text) => {
            const shown = glyphs(text).split('\n');
            return text
                .split('\n')
                .map((line, i) => {
                    const [tab, category, , insert] = line.split('\t');
                    const [, , name, , , syntax = ''] = shown[i].split('\t');
                    return { tab, category, name, insert, syntax: syntax.replaceAll('\\n', '\n') };
                })
                .slice(1, -1);
        })
        // The next look at the section tries again
        .catch(() => (rows = undefined)));

/** Names that open and close by category, with the syntax of the chosen one below. */
function tree(win, name, all) {
    const list = make('div', { className: 'nw-list', role: 'tree', tabIndex: 0 });
    list.setAttribute('aria-label', name);
    const says = make('p', { className: 'nw-syntax' });
    says.setAttribute('aria-live', 'polite');
    const wizards = all.some(({ insert }) => wizard_of(insert));
    const items = [];
    const add = (text, level, inside, more) => {
        const el = make('div', { id: `nw-${name.replaceAll(' ', '-')}-${items.length}`, role: 'treeitem' }, text);
        el.setAttribute('aria-level', level + 1);
        el.style.setProperty('--level', level);
        const item = { el, text, inside, ...more };
        items.push(item);
        list.append(el);
        return item;
    };
    const heads = new Map();
    for (const row of all) {
        const names = row.category ? row.category.split(' ▸ ') : [];
        const inside = names.map((text, i) => {
            const key = names.slice(0, i + 1).join();
            if (!heads.has(key))
                heads.set(
                    key,
                    add(
                        text,
                        i,
                        [...names.keys()].slice(0, i).map((k) => heads.get(names.slice(0, k + 1).join())),
                        { open: false }
                    )
                );
            return heads.get(key);
        });
        const item = add(row.name, names.length, inside, { row });
        if (!wizards) continue;
        item.el.classList.add('nw-plain');
        if (wizard_of(row.insert)) item.el.insertAdjacentHTML('afterbegin', WAND);
    }
    let now;
    const seen = () => items.filter(({ inside }) => inside.every(({ open }) => open));
    const draw = () => {
        const there = new Set(seen());
        for (const item of items) {
            item.el.hidden = !there.has(item);
            if (item.open !== undefined) item.el.setAttribute('aria-expanded', item.open);
        }
    };
    const choose = (item) => {
        now?.el.removeAttribute('aria-selected');
        now = item;
        now.el.setAttribute('aria-selected', true);
        list.setAttribute('aria-activedescendant', now.el.id);
        now.el.scrollIntoView({ block: 'nearest' });
        says.textContent = now.row?.syntax ?? '';
    };
    const run = (item) => {
        if (item.row) {
            const id = win.wizards && win.app.dialog && wizard_of(item.row.insert);
            if (id) win.app.dialog(id);
            else win.put(item.row.insert);
            return;
        }
        item.open = !item.open;
        draw();
    };
    const at = (e) => items.find(({ el }) => el === e.target.closest('[role=treeitem]'));
    // The entry line keeps the focus
    list.onpointerdown = (e) => e.target.closest('[role=treeitem]') && e.preventDefault();
    list.onclick = (e) => {
        const item = at(e);
        if (!item) return;
        choose(item);
        if (!item.row) run(item);
    };
    list.ondblclick = (e) => at(e)?.row && run(now);
    list.onkeydown = (e) => {
        if (e.ctrlKey || e.metaKey || e.altKey) return;
        const all = seen();
        const i = all.indexOf(now);
        const next = (test) => [...all.slice(i + 1), ...all.slice(0, i + 1)].find(test);
        const to = {
            ArrowDown: () => all[Math.min(i + 1, all.length - 1)],
            ArrowUp: () => all[Math.max(i - 1, 0)],
            Home: () => all[0],
            End: () => all.at(-1),
            ArrowRight: () => (now?.open === false ? run(now) : null),
            ArrowLeft: () => (now?.open ? run(now) : now?.inside.at(-1)),
            Enter: () => now && run(now)
        }[e.key];
        const letter = e.key.length === 1 && e.key !== ' ' && e.key.toLowerCase();
        if (!to && !letter) return;
        e.preventDefault();
        const item = to ? to() : next(({ text }) => text.toLowerCase().startsWith(letter));
        if (item) choose(item);
    };
    draw();
    const parts = [list, says];
    if (wizards) {
        const check = make('input', { type: 'checkbox', checked: Boolean(win.wizards) });
        check.onchange = () => (win.wizards = check.checked);
        parts.splice(1, 0, make('label', { className: 'nw-check' }, check, 'Wizards On'));
    }
    return parts;
}

/** The units that the Conversion Assistant starts with, by category, as in the program. */
const ASSISTANT = {
    Length: '_m',
    Area: '_m^2',
    Volume: '_m^3',
    Time: '_s',
    Velocity: '_m/_s',
    Temperature: '_°C',
    Mass: '_kg',
    Force: '_N',
    Energy: '_J',
    Power: '_W',
    Pressure: '_Pa'
};

async function convert(win, all) {
    const units = (category) => {
        const start = ASSISTANT[category];
        const known = all
            .filter((row) => row.category === category && row.insert.startsWith('_'))
            .map(({ insert, name, syntax }) => {
                const about = syntax
                    .split('\n')[0]
                    .replace(/^degrees /, '')
                    .replace(/ temperature$/, '');
                return [insert, `${name.replace(/^_/, '')} (${about})`];
            });
        // The catalog has no m², m³ and m/s
        if (!known.some(([insert]) => insert === start))
            known.unshift([start, start.replace('^2', '²').replace('^3', '³').replaceAll('_', '')]);
        return { known, first: known.find(([insert]) => insert === start)[1] };
    };
    const pick = (label, { known, first }) => ({ label, value: first, options: known.map(([, name]) => name) });
    const length = units('Length');
    const values = await ask(win.el, 'Unit Conversion Assistant', {
        fields: [{ label: 'Category:', options: Object.keys(ASSISTANT) }, pick('From:', length), pick('To:', length)],
        change([category, ...sides], changed) {
            if (changed !== category) return;
            const { known, first } = units(category.value);
            for (const side of sides) {
                side.replaceChildren(...known.map(([, name]) => make('option', { value: name }, name)));
                side.value = first;
            }
        }
    });
    if (!values) return;
    const unit = (name) => units(values[0]).known.find(([, shown]) => shown === name)[0];
    win.put(`Ans ${unit(values[1])}▶${unit(values[2])}`);
}

function grid(win, all) {
    return make(
        'div',
        { className: 'nw-grid' },
        ...all.map(([name, inside, run]) => {
            const b = win.button(name, [], run);
            if (inside.startsWith('<svg')) {
                b.innerHTML = inside;
                b.firstChild.setAttribute('aria-hidden', 'true');
            } else b.textContent = inside;
            return b;
        })
    );
}

const MISSING = 'The Catalog did not load.';

const tab = async (name) => (await catalog())?.filter((row) => row.tab === name);

async function listed(win, name, from) {
    const all = await tab(from);
    return all ? tree(win, name, all) : [make('p', {}, MISSING)];
}

const SECTIONS = {
    'Math Templates'(win) {
        const all = templates(13);
        const cells = [];
        for (let i = 0; i < all.length; i += 2)
            cells.push([all[i], all[i + 1], () => win.line?.change((entry) => entry.template(i / 2))]);
        const el = grid(win, cells);
        el.refresh = () => (el.inert = !win.line);
        return [el];
    },
    Symbols(win) {
        const el = grid(
            win,
            [...symbols()].map((c) => [glyphs(c).trim() || 'Space', glyphs(c), () => win.put(c)])
        );
        el.classList.add('nw-symbols');
        return [el];
    },
    Catalog: (win) => listed(win, 'Catalog', 'All'),
    'Math Operators': (win) => listed(win, 'Math Operators', 'Math'),
    async 'Unit Conversions'(win) {
        const all = await tab('Units');
        if (!all) return [make('p', {}, MISSING)];
        const [assistant, symbol] = all;
        const line = ({ name }, what, run) =>
            make('div', { className: 'nw-line' }, name, win.button(`${name}: ${what}`, what, run));
        return [
            line(assistant, 'Open', () => convert(win, all)),
            line(symbol, 'Insert', () => win.put(symbol.insert)),
            ...tree(
                win,
                'Unit Conversions',
                all.filter(({ category }) => category)
            )
        ];
    },
    Libraries: null
};

export function utilities(win) {
    const root = make('div', { className: 'nw-utilities' });
    const parts = Object.entries(SECTIONS).map(([name, fill]) => {
        const head = make('button', { type: 'button', className: 'nw-head', disabled: !fill }, name);
        const body = make('div', { className: 'nw-section' });
        // The page keeps the focus
        head.onpointerdown = (e) => e.preventDefault();
        head.onclick = () => {
            win.section = name;
            open();
        };
        return { name, fill, head, body };
    });
    const refresh = () => {
        for (const { body } of parts) {
            body.inert = !win.takes;
            for (const el of body.children) el.refresh?.();
        }
    };
    const open = async () => {
        for (const part of parts) {
            const now = part.name === (win.section ?? 'Math Templates');
            part.head.setAttribute('aria-expanded', now);
            part.body.hidden = !now;
            if (!now || part.body.querySelector('.nw-grid, .nw-list')) continue;
            part.body.replaceChildren(...(await part.fill(win)));
        }
        refresh();
    };
    root.append(...parts.flatMap(({ head, body }) => [head, body]));
    root.refresh = refresh;
    open();
    return [root];
}
