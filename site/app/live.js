// A document of the program in a page of the website: a bar with its tools over one or two applications.
// /demo/demo.js opens it in `<div data-demo="page" data-page="folds">` when that comes near the view.
import { Doc } from '../demo/window.js';
import icons from '../demo/icons.js';
import { make, popup } from './pages.js';

const still = matchMedia('(prefers-reduced-motion: reduce)');
const NAMES = {
    geometry: 'Geometry',
    notes: 'Notes',
    python: 'Python',
    spreadsheet: 'Lists & Spreadsheet',
    statistics: 'Data & Statistics'
};

const PASCAL = `from ti_draw import *

set_color(33, 122, 107)
row = [1]
for y in range(6, 198, 3):
  x = 159 - 2 * len(row)
  for odd in row:
    if odd:
      fill_rect(x, y, 3, 2)
    x += 4
  row = [(a + b) % 2 for a, b in zip([0]+row, row+[0])]
`;

/** Every document has its applications; `first` is what they show in place of the examples of the front page. */
const DOCUMENTS = {
    folds: { apps: ['geometry'] },
    ball: { apps: ['notes'] },
    sunflower: { apps: ['python'] },
    pendulum: { apps: ['spreadsheet', 'statistics'] },
    pascal: { apps: ['python'], first: { programs: { pascal: PASCAL } } },
    kepler: {
        apps: ['spreadsheet', 'statistics'],
        first: {
            columns: {
                distance: [0.387, 0.723, 1, 1.524, 5.203, 9.537],
                years: [0.241, 0.615, 1, 1.881, 11.862, 29.457],
                planet: ['Mercury', 'Venus', 'Earth', 'Mars', 'Jupiter', 'Saturn']
            },
            plot: { x: 'distance', y: 'years' }
        }
    },
    collatz: {
        apps: ['statistics'],
        first: { columns: {}, plot: { x: 'step', y: 'number', kind: 'line', objects: [] } },
        slider: { name: 'Start', min: 1, max: 100, value: 27, put: collatz }
    }
};

/** The sequence from `start` to 1 as two lists. */
function collatz(doc, start) {
    const all = [start];
    for (let n = start; n > 1; all.push(n)) n = n % 2 ? 3 * n + 1 : n / 2;
    doc.set(
        'step',
        all.map((_, i) => i)
    );
    doc.set('number', all);
    return `${all.length - 1} steps, up to ${Math.max(...all)}`;
}

function button(label, icon, run) {
    const node = make('button', { type: 'button', title: label, 'aria-label': label });
    node.innerHTML = `<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">${icons[icon]}</svg>`;
    node.onclick = () => run(node);
    return node;
}

export async function open(place) {
    const { apps, first, slider } = DOCUMENTS[place.dataset.page];
    // The typesetting of Notes measures with the real letters
    const letters = ['', 'italic '].map((style) => document.fonts.load(`${style}17px 'DejaVu Serif Web'`));
    const modules = await Promise.all(apps.map((name) => import(`./${name}.js`)));
    await Promise.all(letters);
    const doc = Object.assign(new Doc(), { first });

    const title = make('span', { className: 'nd-of' });
    const root = make('div', { className: `nw nd-live nd-${apps.length}` });
    const bar = make('div', { className: 'nd-bar' });
    let active;
    const use = (pane) => {
        active = pane;
        title.textContent = NAMES[pane.name];
    };
    const tools = (node) => {
        const { left, bottom } = node.getBoundingClientRect();
        popup(root, left, bottom, active.page.menus);
    };
    bar.append(
        button('Undo', 'undo', () => active.page.undo()),
        button('Redo', 'redo', () => active.page.redo()),
        title,
        button('Document Tools', 'tools', tools)
    );
    bar.lastChild.setAttribute('aria-haspopup', 'menu');
    root.append(bar);
    const body = make('div', { className: 'nd-panes' });
    root.append(body);
    place.replaceChildren(root);

    let follow = () => {};
    if (slider) {
        const { name, value, put, ...range } = slider;
        const input = make('input', { type: 'range', ...range, 'aria-label': name });
        const [now, says] = [make('output'), make('span', { role: 'status' })];
        input.value = value;
        const set = () => {
            now.textContent = `${name} = ${input.value}`;
            says.textContent = put(doc, input.valueAsNumber);
        };
        input.oninput = () => {
            set();
            // After the plot has read the new lists
            requestAnimationFrame(follow);
        };
        set();
        body.before(make('label', { className: 'nd-start' }, now, input, says));
    }

    const panes = modules.map(({ mount }, i) => {
        const home = make('div', { className: 'nd-pane' });
        body.append(home);
        const pane = { name: apps[i], page: mount(home, doc) };
        for (const event of ['pointerdown', 'focusin']) home.addEventListener(event, () => use(pane));
        new ResizeObserver(() => home.clientWidth && pane.page.resize()).observe(home);
        return pane;
    });
    use(panes.at(-1));
    // The window of the plot follows the data
    follow = () => {
        const all = active.page.menus.flatMap(({ items }) => items);
        all.find(({ label }) => label === 'Zoom – Data').run();
    };
    if (!still.matches) root.animate({ opacity: [0, 1] }, { duration: 350, easing: 'ease-out' });
}
