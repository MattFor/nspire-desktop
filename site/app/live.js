// A document of the program in a page of the website: a bar with its tools over one or two applications.
// /demo/demo.js opens it in `<div data-demo="page" data-page="folds">` when that comes near the view.
import { Doc } from '../demo/window.js';
import { ready } from '../demo/demo.js';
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

/** The nine-point circle of a triangle, its circumcircle, and the Euler line through their centres. */
const point = (...n) => ({ kind: 'point', on: [], n, big: true });
const made = (kind, ...on) => ({ kind, on, n: kind === 'intersection' ? [0] : [] });
const helper = (...of) => ({ ...made(...of), hidden: true });
const TRIANGLE = [
    point(-3.08, -1.44),
    point(2.88, -1.8),
    point(-1.27, 3.15),
    made('triangle', 0, 1, 2),
    // 4 to 6: the centre of the circumcircle
    helper('bisector', 0, 1),
    helper('bisector', 1, 2),
    made('intersection', 4, 5),
    // 7 to 13: the sides, the altitudes, and the point where these meet
    helper('line', 0, 1),
    helper('line', 1, 2),
    helper('line', 2, 0),
    helper('perpendicular', 7, 2),
    helper('perpendicular', 8, 0),
    helper('perpendicular', 9, 1),
    made('intersection', 10, 11),
    // The nine points: 14 to 16 the middles of the sides, then the feet, then half-way to the altitudes' point
    made('midpoint', 0, 1),
    made('midpoint', 1, 2),
    made('midpoint', 2, 0),
    made('intersection', 7, 10),
    made('intersection', 8, 11),
    made('intersection', 9, 12),
    made('midpoint', 0, 13),
    made('midpoint', 1, 13),
    made('midpoint', 2, 13),
    // Its centre: 23
    made('midpoint', 6, 13),
    { ...made('circle', 23, 14), colour: '#ff9933' },
    { ...made('circle', 6, 0), colour: '#1e91ff' },
    { ...made('line', 6, 13), colour: '#008000' }
];

/** Every document has its applications; `first` is what they show in place of the examples of the front page. */
const DOCUMENTS = {
    folds: { apps: ['geometry'] },
    triangle: { apps: ['geometry'], first: { items: TRIANGLE } },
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
    const letters = (apps.includes('notes') ? ['', 'italic '] : []).map((style) =>
        document.fonts.load(`${style}17px 'DejaVu Serif Web'`)
    );
    const modules = await Promise.all(apps.map((name) => import(`./${name}.js`)));
    await Promise.allSettled(letters);
    // The variables of the document are in the wasm of the demos. Geometry and Python show without them
    const quick = apps.every((name) => name === 'geometry' || name === 'python');
    if (!quick) await ready();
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
    const empty = !place.firstElementChild;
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
    ready();
    if (empty && !still.matches) root.animate({ opacity: [0, 1] }, { duration: 350, easing: 'ease-out' });
}
