// The tables of the program (src/menus.rs) in the window: the menu of the Calculator, its dialogs and the keypad.
import { ask, make, popup } from '../app/pages.js';
import {
    calculator_menu,
    equation_template,
    graphs_menu,
    template_relation,
    coefficients,
    de_solve_command,
    dialog,
    dialog_command,
    keys,
    roots_command
} from './engine.js';

/** Asks until `take` can use the values. What it throws says what is wrong. */
export async function form(home, title, fields, take) {
    for (let values; ;) {
        const now = values ?? [];
        values = await ask(home, title, { fields: fields.map((f, i) => ({ ...f, value: now[i] ?? f.value })) });
        if (!values) return null;
        try {
            return take(values.map((v, i) => fields[i].choices?.find(([label]) => label === v)?.[1] ?? v));
        } catch (error) {
            await ask(home, 'Input Error', { text: String(error) });
        }
    }
}

const pick = (label, choices) => ({ label, choices, options: choices.map(([name]) => name) });

/** One of the program's statistics dialogs: the command that it enters, or null after Cancel. */
async function statistics(id, home, doc) {
    const [title, first] = JSON.parse(dialog(id, []));
    const number = (v) => Number(v.replace('−', '-'));
    const stages = first.length
        ? await form(
              home,
              title,
              first.map(([label, choices]) => pick(label, choices)),
              (values) => Int32Array.from(values, number)
          )
        : new Int32Array();
    if (!stages) return null;
    const names = doc.names();
    const lists = names.filter((name) => Array.isArray(doc.get(name)));
    const taken = new Set([...doc.held().keys()].map((name) => name.replace(/\(.*/, '')));
    let free = 1;
    while (taken.has(`f${free}`)) free++;
    const fields = JSON.parse(dialog(id, stages))[2].map(([label, kind, value, hint, choices]) => {
        if (kind === 'choice') return pick(label, choices);
        if (kind === 'note') return { label, note: true };
        const known = { list: lists, function: [`f${free}`], value: names }[kind];
        return { label, value: kind === 'function' ? `f${free}` : value, hint: hint && '(optional)', known };
    });
    return form(home, title, fields, (values) => dialog_command(id, stages, values));
}

/** The dialogs with a template or a command that waits in the entry line. */
const WAITING = {
    async polyRoots(home, field) {
        const kinds = [
            ['Real', ''],
            ['Complex', 'yes']
        ];
        const degree = Array.from({ length: 30 }, (_, i) => [String(i + 1), String(i + 1)]);
        const first = [{ ...pick('Degree:', degree), value: '2' }, pick('Roots:', kinds)];
        const answer = await form(home, 'Find Roots of a Polynomial', first, (values) => values);
        if (!answer) return;
        const [head, ...labels] = coefficients(Number(answer[0]));
        const fields = [{ label: head, note: true }, ...labels.map((label) => ({ label }))];
        const take = ([, ...values]) => roots_command(values, answer[1] === 'yes');
        const command = await form(home, 'Roots of a Polynomial', fields, take);
        if (command) field.paste(command);
    },
    async deSolve(home, field) {
        const fields = [
            { label: 'Equation:' },
            { label: "Example: y' = 2y", note: true },
            { label: 'Independent Var:' },
            { label: 'Dependent Var:' },
            { label: 'Condition:', hint: '(Optional)' },
            { label: 'Condition:', hint: '(Optional)' },
            { label: 'Example: y(0) = 1', note: true }
        ];
        const take = ([equation, , x, y, one, two]) => de_solve_command(equation, x, y, [one, two]);
        const command = await form(home, 'Differential Equation Solver', fields, take);
        if (command) field.paste(command);
    },
    system(home, field, linear) {
        const count = Array.from({ length: 9 }, (_, i) => [String(i + 1), String(i + 1)]);
        const fields = [
            { ...pick('Number of equations:', count), value: '2' },
            { label: 'Variables:', value: 'x,y' },
            { label: 'Enter variable names separated by commas', note: true }
        ];
        const title = `Solve a System of ${linear ? 'Linear ' : ''}Equations`;
        return form(home, title, fields, ([n, names]) => {
            field.change((entry) => entry.system(Number(n), names, linear));
            return true;
        });
    },
    solveSystem: (home, field) => WAITING.system(home, field, false),
    linSolveSystem: (home, field) => WAITING.system(home, field, true),
    derivativeAt(home, field) {
        const orders = [
            ['1st Derivative', '1'],
            ['2nd Derivative', '2']
        ];
        const fields = [{ label: 'Variable:', value: 'x' }, { label: 'Value:' }, pick('Derivative:', orders)];
        return form(home, 'Derivative at a Point', fields, ([name, value, order]) => {
            field.change((entry) => entry.derivative(name, value, Number(order)));
            return true;
        });
    }
};

/**
 * The menu of the Calculator, as `popup` takes it. `enter` runs a command, `actions` has the items that belong to the
 * window. What the page cannot do is grey.
 */
export function calculatorMenu({ home, doc, field, enter, actions }) {
    const open = async (id) => {
        if (id === 'addNewLine') return field.change((entry) => entry.add_line());
        if (id === 'ClearAZ') {
            const sure = await ask(home, 'Clear a-z', { text: 'Clear 1-character variables a-z?', agree: true });
            return sure && enter('ClearAZ');
        }
        if (WAITING[id]) return WAITING[id](home, field);
        const command = await statistics(id, home, doc);
        if (command) enter(command);
    };
    const read = (item) => {
        if (item === '-') return item;
        const [label, what, spec] = item;
        if (Array.isArray(what)) return { label, items: what.map(read) };
        if (what === 'insert') return { label, run: () => field.change((entry) => entry.menu(spec)) };
        const [, id] = spec?.match(/^calc-dialog::(.*)$/) ?? [];
        if (id) return { label, run: () => open(id) };
        const [, plate] = spec?.match(/^math-template\((\d+)\)$/) ?? [];
        if (plate) return { label, run: () => field.change((entry) => entry.template(Number(plate))) };
        return { label, run: actions[spec], enabled: Boolean(actions[spec]) };
    };
    return { menus: JSON.parse(calculator_menu(false)).map(read), open };
}

/**
 * A menu of Graphs from the program's own table. `work` gives what a command does here: a function, `true` for a state that
 * is so now, or nothing, which is grey. `names` has other names of commands.
 */
export function graphsMenu(of, work, names = {}) {
    const read = (item) => {
        if (item === '-') return item;
        const [label, what, spec] = item;
        if (Array.isArray(what)) {
            const items = what.map(read);
            // "Settings..." holds itself alone
            if (items.length === 1 && items[0].label === label) return items[0];
            return { label, items, enabled: items.some((i) => i.enabled) };
        }
        const run = spec && work(spec);
        const now = run === true ? { checked: true } : {};
        return { label: names[spec] ?? label, run, enabled: typeof run === 'function', ...now };
    };
    return JSON.parse(graphs_menu(of)).map(read);
}

/** The dialog of an equation template gives its equation. */
export function templateDialog(home, command) {
    const [equation, ...names] = equation_template(command);
    const fields = names.map((name) => ({ label: `${name} =` }));
    return form(home, equation, fields, (values) => template_relation(command, values));
}

/** The keypad: each key does on the entry line what the keyboard does there. */
export function keypad(win) {
    const latch = { shift: false, ctrl: false, caps: false };
    const root = make('div', { className: 'nw-keypad' });
    const type = (text) => {
        if (win.line) win.line.change((entry) => [...text].forEach((c) => entry.write(c)));
        else win.put(text, true);
    };
    const after = (put) => {
        const { line } = win;
        if (line?.owner === win.app && win.app.rows && line.entry.empty()) type('Ans');
        put();
    };
    const acts = {
        type,
        operator: (text) => after(() => type(text)),
        literal: (text) =>
            after(() => (win.line ? win.line.change((entry) => entry.literal(text)) : win.put(text, true))),
        key: (...key) => win.press(...key),
        template: (n) => win.line.change((entry) => entry.template(n)),
        clear: () => (win.line.text = ''),
        quote: () => win.put('"▮"'),
        click: () => win.press('Enter')
    };
    const actions = {
        undo: () => win.app.undo(false),
        redo: () => win.app.redo?.() ?? win.app.undo(true),
        'next-page': () => win.show(win.at + 1),
        'prev-page': () => win.show(win.at - 1)
    };
    const popups = {
        Menu: (b) => win.under(b, win.app.menus),
        Variables: (b) => win.under(b, win.variables()),
        Doc: (b) => win.under(b, win.Insert()),
        Sorter: () => win.toolbox('Page Sorter'),
        Templates: () => win.utility('Math Templates'),
        Catalog: () => win.utility('Catalog')
    };
    const can = ([what, first, items]) => {
        if (what === 'action') return actions[first];
        if (what === 'popup') return items.length ? win.takes : popups[first];
        if (what === 'template' || what === 'clear') return win.line;
        if (['shift', 'ctrl', 'caps', 'key', 'click'].includes(what)) return true;
        return acts[what] && win.takes;
    };
    const latched = () =>
        root.querySelectorAll('[aria-pressed]').forEach((b) => b.setAttribute('aria-pressed', latch[b.dataset.latch]));
    const draw = () => {
        for (const b of root.querySelectorAll('button')) b.disabled = !can(b.act());
        latched();
    };
    const sections = [0, 1, 2].map((n) => make('div', { className: `nw-keys-${n}` }));
    for (const [id, label, above, tip, section, col, row, width, look, plain, shift, ctrl] of JSON.parse(keys())) {
        const long = label.length > 3 && look !== 'letter' && width === 1;
        const name = make('span', { className: long ? 'nw-long' : '' }, label);
        const b = win.button(tip, [above && make('small', {}, above), name].filter(Boolean), () => {
            const [what, ...more] = b.act();
            if (what === 'shift' || what === 'ctrl') latch[what] = !latch[what];
            else {
                if (what === 'caps') latch.caps = !latch.caps;
                else if (what === 'action') actions[more[0]]();
                else if (what === 'popup' && more[1].length)
                    win.under(
                        b,
                        more[1].map((text) => ({ label: text, run: () => type(text) }))
                    );
                else if (what === 'popup') popups[more[0]](b);
                else acts[what](...more);
                latch.shift = latch.ctrl = false;
            }
            draw();
        });
        b.act = () => (latch.ctrl ? ctrl : latch.shift || (latch.caps && look === 'letter') ? shift : plain);
        b.className = look ? `nw-key-${look}` : '';
        b.style.gridArea = `${row + 1} / ${col + 1} / auto / span ${width}`;
        if (id === 'shift' || id === 'ctrl') {
            b.dataset.latch = id;
            b.setAttribute('aria-pressed', false);
        }
        sections[section].append(b);
    }
    root.append(...sections);
    root.refresh = draw;
    draw();
    return [root];
}
