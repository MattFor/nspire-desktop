// What the pages of the live window share: elements, menus, dialogs and their look.

const look = document.createElement('link');
look.rel = 'stylesheet';
look.href = new URL('pages.css', import.meta.url);
await new Promise((done) => {
    look.onload = look.onerror = done;
    document.head.append(look);
});

export function make(name, props = {}, ...children) {
    const node = document.createElement(name);
    for (const [key, value] of Object.entries(props)) {
        if (key.includes('-') || key === 'role' || key === 'list') node.setAttribute(key, value);
        else node[key] = value;
    }
    node.append(...children);
    return node;
}

/** A number as an answer shows it (`−2.5`, `1/3`, `1.2E5`), or NaN. */
export function number(text) {
    if (typeof text === 'number') return text;
    const plain = String(text ?? '')
        .trim()
        .replaceAll('−', '-')
        .replaceAll('\u{F000}', 'E');
    const [, top, foot] = plain.match(/^(-?\d+)\/(\d+)$/) ?? [];
    if (foot) return top / foot;
    return /^-?(\d+\.?\d*|\.\d+)(E-?\d+)?$/i.test(plain) ? Number(plain) : NaN;
}

/** Six significant digits, as the program writes its numbers. */
export function shown(value, digits = 6) {
    if (!Number.isFinite(value)) return 'undef';
    let text = String(Number(value.toPrecision(digits)));
    const size = Math.abs(value);
    if (size !== 0 && (size < 1e-3 || size >= 1e6)) {
        text = Number(value.toPrecision(digits)).toExponential().replace('e+', 'E').replace('e', 'E');
    }
    return text.replaceAll('-', '−');
}

/** The entries of a list as an answer shows it: `{1,"a,b",{2,3}}` gives three. */
export function entries(text) {
    const inside = text.trim().slice(1, -1);
    const out = [];
    let [from, depth, quoted] = [0, 0, false];
    for (let i = 0; i < inside.length; i++) {
        const c = inside[i];
        if (c === '"') quoted = !quoted;
        else if (quoted) continue;
        else if ('([{'.includes(c)) depth++;
        else if (')]}'.includes(c)) depth--;
        else if (c === ',' && depth === 0) {
            out.push(inside.slice(from, i));
            from = i + 1;
        }
    }
    if (inside.trim()) out.push(inside.slice(from));
    return out;
}

const live = ({ enabled = true }) => (typeof enabled === 'function' ? enabled() : enabled);

function rows(items, close) {
    return items.map((item) => {
        if (item === '-') return make('hr');
        const button = make('button', { type: 'button', role: 'menuitem', disabled: !live(item) }, item.label);
        if (!item.items) {
            if (item.checked !== undefined) button.setAttribute('aria-checked', item.checked);
            if (item.checked !== undefined) button.setAttribute('role', 'menuitemradio');
            button.onclick = () => {
                close();
                item.run();
            };
            return button;
        }
        const inner = make('div', { className: 'nd-inner', role: 'group', 'aria-label': item.label });
        inner.append(...rows(item.items, close));
        inner.hidden = true;
        button.className = 'nd-more';
        button.setAttribute('aria-expanded', false);
        button.onclick = () => {
            inner.hidden = !inner.hidden;
            button.setAttribute('aria-expanded', !inner.hidden);
        };
        return make('div', { role: 'none' }, button, inner);
    });
}

/** A menu at a point of the view. `items` as in a menu of the window: `{label, run, enabled}`, `{label, items}` or `'-'`. */
export function popup(home, x, y, items) {
    const menu = make('div', { className: 'nd-menu', popover: 'auto', role: 'menu', tabIndex: -1 });
    const back = document.activeElement;
    menu.append(...rows(items, () => menu.hidePopover()));
    home.append(menu);
    menu.addEventListener('toggle', (e) => {
        if (e.newState !== 'closed') return;
        if (menu.contains(document.activeElement) || document.activeElement === document.body)
            back?.focus?.({ preventScroll: true });
        menu.remove();
    });
    menu.addEventListener('keydown', (e) => {
        const all = [...menu.querySelectorAll('button:enabled')].filter((b) => b.offsetParent);
        const at = all.indexOf(document.activeElement);
        const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: all.length - 1 }[e.key];
        if (to === undefined) return;
        e.preventDefault();
        all.at(to % all.length)?.focus();
    });
    menu.showPopover();
    const place = () => {
        const { offsetWidth, offsetHeight } = menu;
        // Without the scroll bar of the page
        const { clientWidth } = document.documentElement;
        menu.style.left = `${Math.max(4, Math.min(x, clientWidth - offsetWidth - 4))}px`;
        menu.style.top = `${Math.max(4, Math.min(y, innerHeight - offsetHeight - 4))}px`;
    };
    place();
    // An opened submenu makes it wider and longer
    new ResizeObserver(place).observe(menu);
    menu.querySelector('button:enabled')?.focus({ preventScroll: true });
    return menu;
}

/**
 * A dialog over the page. `fields` are `{label, value, options}`, with a `hint` for an empty one and `known` values to
 * choose from, or `{label, note}` for a line of text; the answer is the list of their values, or null after Cancel.
 * `change` gets the inputs and the one that changed. Without fields it says `text` and has the button OK; `agree` gives
 * it a second one, Cancel.
 */
let lists = 0;
export function ask(home, title, { text, fields = [], agree = fields.length > 0, change } = {}) {
    return new Promise((done) => {
        const form = make('form', { method: 'dialog' });
        const ok = make('button', { value: 'ok' }, 'OK');
        const inputs = fields.map(({ value, options, hint, known }) => {
            const input = options
                ? make('select', {}, ...options.map((o) => make('option', { value: o }, o)))
                : make('input', { type: 'text', autocomplete: 'off', spellcheck: false, autocapitalize: 'off' });
            if (value !== undefined) input.value = value;
            if (hint) input.placeholder = hint;
            if (known?.length) {
                const list = make('datalist', { id: `nd-known-${++lists}` });
                list.append(...known.map((name) => make('option', { value: name })));
                form.append(list);
                input.setAttribute('list', list.id);
            }
            input.onkeydown = (e) => {
                if (e.key !== 'Enter') return;
                e.preventDefault();
                form.requestSubmit(ok);
            };
            return input;
        });
        form.onchange = (e) => change?.(inputs, e.target);
        const dialog = make('dialog', { className: 'nd-dialog', 'aria-label': title }, make('h2', {}, title), form);
        if (text) form.append(make('p', {}, text));
        fields.forEach(({ label, note }, i) =>
            form.append(note ? make('p', {}, label) : make('label', {}, make('span', {}, label), inputs[i]))
        );
        const buttons = make('div', { className: 'nd-buttons' }, ok);
        if (agree)
            buttons.append(make('button', { value: '', type: 'button', onclick: () => dialog.close('') }, 'Cancel'));
        form.append(buttons);
        home.append(dialog);
        dialog.onclose = () => {
            dialog.remove();
            done(dialog.returnValue === 'ok' ? inputs.map((i) => i.value.trim()) : null);
        };
        // In the middle of the page, not of the browser's window
        const box = home.getBoundingClientRect();
        dialog.showModal();
        const { offsetWidth, offsetHeight } = dialog;
        const inside = (at, size, all) => Math.max(8, Math.min(at, all - size - 8));
        dialog.style.left = `${inside(box.left + (box.width - offsetWidth) / 2, offsetWidth, innerWidth)}px`;
        dialog.style.top = `${inside(box.top + (box.height - offsetHeight) / 2, offsetHeight, innerHeight)}px`;
        inputs[0]?.select?.();
    });
}

/** Undo and redo over whole states: `take` gives the state of now, `put` goes to one. */
export class Steps {
    constructor(take, put) {
        Object.assign(this, { take, put, past: [], future: [] });
    }

    /** Before a change. */
    mark() {
        this.past.push(this.take());
        if (this.past.length > 100) this.past.shift();
        this.future = [];
    }

    undo() {
        if (!this.past.length) return;
        this.future.push(this.take());
        this.put(this.past.pop());
    }

    redo() {
        if (!this.future.length) return;
        this.past.push(this.take());
        this.put(this.future.pop());
    }

    /** Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z. */
    key(e) {
        if (!(e.ctrlKey || e.metaKey) || e.altKey) return false;
        const key = e.key.toLowerCase();
        if (key !== 'z' && key !== 'y') return false;
        e.preventDefault();
        if (key === 'y' || e.shiftKey) this.redo();
        else this.undo();
        return true;
    }
}
