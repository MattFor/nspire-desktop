const still = matchMedia('(prefers-reduced-motion: reduce)').matches;

const SOFT = { duration: 300, easing: 'cubic-bezier(0.2, 0, 0, 1)' };
const appear = (node) => still || node.animate({ opacity: [0.2, 1] }, SOFT);

/** The mark of the item that is chosen now comes from the place of the mark before. */
function slide(from, to) {
    if (still || !from || from === to) return;
    const [a, b] = [from, to].map((item) => item.getBoundingClientRect());
    if (!a.width || !b.width) return;
    const start = `translate(${a.left - b.left}px, ${a.top - b.top}px) scaleX(${a.width / b.width})`;
    to.animate({ transform: [start, 'none'] }, { ...SOFT, pseudoElement: '::after' });
}

/** A box goes from its height before to the one that it has now. */
function resize(box, before, now = box.offsetHeight) {
    if (still || before === now) return;
    return box.animate({ height: [`${before}px`, `${now}px`], overflow: ['clip', 'clip'] }, SOFT);
}

const closing = new WeakSet();

function fold(part) {
    const before = part.offsetHeight;
    const opens = !part.open || closing.has(part);
    part.getAnimations().forEach((one) => one.cancel());
    part.open = opens;
    const now = part.offsetHeight;
    part.open = true;
    closing[opens ? 'delete' : 'add'](part);
    const move = resize(part, before, now);
    const end = () => {
        closing.delete(part);
        part.open = false;
    };
    if (opens) return;
    if (move) move.onfinish = end;
    else end();
}

// One way of a choice is shown at a time
const chosen = new WeakMap();

document.addEventListener('change', ({ target }) => {
    const choice = target.closest('fieldset');
    if (!choice) return;
    const labels = [...choice.querySelectorAll('label')];
    const ways = choice.parentElement.querySelectorAll('.way');
    const [before, now] = [chosen.get(choice) ?? 0, labels.findIndex((label) => label.contains(target))];
    chosen.set(choice, now);
    // The way before shows once more, for its height
    ways[before].style.display = 'flow-root';
    const height = ways[before].offsetHeight;
    ways[before].style.display = '';
    resize(ways[now], height);
    appear(ways[now]);
    slide(labels[before], labels[now]);
});

// "Copy: flatpak install" becomes "Copied: flatpak install"
function say(button, word) {
    if (button.textContent === word) return;
    button.setAttribute('aria-label', button.getAttribute('aria-label').replace(/^[^:]*/, word));
    button.textContent = word;
    appear(button);
}

async function copy(button) {
    const text = button.previousElementSibling;
    try {
        await navigator.clipboard.writeText(text.textContent.trim());
        say(button, 'Copied');
        setTimeout(say, 2000, button, 'Copy');
    } catch {
        // No access to the clipboard: the text is selected for Ctrl+C
        getSelection().selectAllChildren(text);
    }
}

// One film runs at a time: the one in the middle of the view or under the mouse, unless Pause stopped it
const stopped = new WeakSet();
const middle = new Set();
let running;
const pause = (film) => film.closest('figure').querySelector('.pause');

function run(film) {
    film.play().catch(({ name }) => {
        if (name === 'NotAllowedError') say(pause(film), 'Play');
        if (name !== 'NotSupportedError') return;
        // A browser without the codec keeps the still
        pause(film).remove();
        film.remove();
    });
}

function next(film = [...middle].find((one) => !stopped.has(one))) {
    if (film === running) return;
    running?.pause();
    running = film;
    if (film) run(film);
}

function hold(button) {
    const film = button.closest('figure').querySelector('video');
    if (film.paused) {
        stopped.delete(film);
        running = null;
        next(film);
    } else {
        stopped.add(film);
        film.pause();
    }
}

const films = new IntersectionObserver(
    (entries) => {
        for (const { target, isIntersecting } of entries) middle[isIntersecting ? 'add' : 'delete'](target);
        next();
    },
    { rootMargin: '-49% 0px' }
);

document.addEventListener('pointerover', ({ target, pointerType }) => {
    const film = target.closest('.film')?.querySelector('video');
    if (film && pointerType === 'mouse' && !still && !stopped.has(film)) next(film);
});

const start = (place) => import('/demo/demo.js').then((demo) => demo.start(place, { slide, resize }));

// The demos load when they come near the view. Without them the still picture stays
const demos = new IntersectionObserver(
    (entries) => {
        for (const { target, isIntersecting } of entries) {
            if (!isIntersecting) continue;
            demos.unobserve(target);
            // The still picture comes when the drawing does not, or takes long
            const late = () => target.classList.add('late');
            const clock = setTimeout(late, 2000);
            start(target)
                .catch((fault) => {
                    console.warn(fault);
                    late();
                })
                .finally(() => clearTimeout(clock));
        }
    },
    { rootMargin: '600px' }
);

// The live drawing takes the place of the film, and the same button brings the film back
async function live(button) {
    const row = button.parentElement;
    const figure = button.closest('figure');
    const film = figure.querySelector('[data-live]');
    let place = figure.querySelector('.live');
    if (!place) {
        place = document.createElement('div');
        place.dataset.demo = film.dataset.live;
        place.hidden = true;
        row.after(place);
        button.disabled = true;
        try {
            await start(place);
        } catch {
            row.append('The live drawing did not load.');
            return;
        }
        button.disabled = false;
    }
    const on = place.hidden;
    const height = figure.offsetHeight;
    film.hidden = on;
    place.hidden = !on;
    // The row stays under the picture, above the controls of the drawing
    (on ? place.querySelector('.stage') : film).after(row);
    appear(on ? place : film);
    resize(figure, height);
    say(button, !on ? 'Try it live' : still || !film.querySelector('video') ? 'Show the picture' : 'Show the film');
    button.focus({ preventScroll: true });
}

document.addEventListener('click', (event) => {
    const button = event.target.closest('.copy button, .switch button, .pause, summary');
    if (!button) return;
    if (button.matches('summary')) {
        event.preventDefault();
        fold(button.parentElement);
    } else if (button.matches('.pause')) hold(button);
    else if (button.matches('.switch button')) live(button);
    else copy(button);
});

for (const event of ['play', 'pause']) {
    document.addEventListener(
        event,
        ({ target }) => target.ended || say(pause(target), event === 'play' ? 'Pause' : 'Play'),
        true
    );
}

// The film blends in over the still. At its end it blends out, and starts again
document.addEventListener('playing', ({ target }) => target.classList.add('on'), true);
document.addEventListener(
    'ended',
    ({ target }) => {
        target.classList.remove('on');
        setTimeout(() => target === running && target.ended && run(target), 400);
    },
    true
);

// A block comes in softly when the page is scrolled to it for the first time
const BLOCKS = '.gallery > *, .plates > *, .pages > *, .program > *, .programs > *, .row, .download, main h2';
let scrolled = { at: -1000, y: 0, speed: 0 };
addEventListener(
    'scroll',
    ({ timeStamp: at }) => {
        const y = scrollY;
        scrolled = { at, y, speed: Math.abs(y - scrolled.y) / Math.max(at - scrolled.at, 1) };
    },
    { passive: true }
);

const blocks = new IntersectionObserver(
    (entries) => {
        for (const { target, isIntersecting } of entries) {
            if (!isIntersecting) continue;
            blocks.unobserve(target);
            // On a fast way it would only be pale
            if (performance.now() - scrolled.at > 200 || scrolled.speed > 2) continue;
            target.animate({ opacity: [0.4, 1], transform: ['translateY(16px)', 'none'] }, { ...SOFT, duration: 450 });
        }
    },
    { rootMargin: '0px 0px 24px' }
);

/** What changes from page to page. It is kept, so a page comes back as it was left. */
function parts(page) {
    const nodes = [...page.querySelectorAll('main, body > footer')];
    for (const node of nodes) {
        if (node.ownerDocument !== document) document.adoptNode(node);
        node.querySelectorAll('[data-demo]').forEach((place) => demos.observe(place));
        if (still) continue;
        node.querySelectorAll('.film video').forEach((film) => films.observe(film));
        node.querySelectorAll(BLOCKS).forEach((block) => blocks.observe(block));
    }
    return { nodes, title: page.title, address: page.querySelector('link[rel="canonical"]').href };
}

const pages = new Map([[location.pathname, parts(document)]]);
const places = new Map();

async function get(path) {
    if (!pages.has(path)) {
        const answer = await fetch(path);
        if (!answer.ok) throw new Error(answer.status);
        const page = new DOMParser().parseFromString(await answer.text(), 'text/html');
        if (!pages.has(path)) pages.set(path, parts(page));
    }
    return pages.get(path);
}

/** The pictures in view, up to 300 ms: the page before stands until they are there. */
function pictures() {
    const seen = [...document.images].filter((image) => {
        const { top, bottom, width } = image.getBoundingClientRect();
        return width && bottom > 0 && top < innerHeight;
    });
    const all = seen.map((image) => {
        image.loading = 'eager';
        return image.decode().catch(() => {});
    });
    return Promise.race([Promise.all(all), new Promise((done) => setTimeout(done, 300))]);
}

async function show(event, { pathname, hash }) {
    const { nodes, title, address } = await get(pathname);
    let marks = [];
    const change = () => {
        if (event.signal.aborted) return;
        document.querySelectorAll('main, body > footer').forEach((node, i) => node.replaceWith(nodes[i]));
        document.title = title;
        document.querySelector('link[rel="canonical"]').href = address;
        const links = [...document.querySelectorAll('nav a')];
        const [before, now] = [
            links.find((link) => link.hasAttribute('aria-current')),
            links.find((link) => link.pathname === pathname)
        ];
        before?.removeAttribute('aria-current');
        now.setAttribute('aria-current', 'page');
        marks = [before, now];
        document.querySelector('#pages').hidePopover?.();
        // Firefox restores a place in the layout of the page before, so the places are kept here
        const place = places.get(event.destination.key);
        const anchor = hash && document.getElementById(hash.slice(1));
        // After a reload only the browser knows the places
        if (place === undefined && event.navigationType === 'traverse') event.scroll();
        else if (place === undefined && anchor) anchor.scrollIntoView({ behavior: 'instant' });
        else scrollTo({ top: place ?? 0, behavior: 'instant' });
        const heading = anchor || document.querySelector('h1');
        heading.tabIndex = -1;
        heading.focus({ preventScroll: true });
        return pictures();
    };
    if (!document.startViewTransition) return change();
    const { ready, updateCallbackDone } = document.startViewTransition(change);
    ready.then(
        () => slide(...marks),
        () => {}
    );
    return updateCallbackDone;
}

// A link to another page of the site changes the page in place: the header, the font and the styles stay, and nothing
// flashes. A browser without the Navigation API loads the page as usual, and so does every browser when this fails
if (window.navigation) {
    const paths = [...document.querySelectorAll('nav a')].map((link) => link.pathname);
    navigation.addEventListener('navigate', (event) => {
        places.set(navigation.currentEntry.key, scrollY);
        const url = new URL(event.destination.url);
        if (
            !event.canIntercept ||
            event.hashChange ||
            event.downloadRequest !== null ||
            event.navigationType === 'reload'
        )
            return;
        if (!paths.includes(url.pathname)) return;
        const handler = () =>
            show(event, url).catch((fault) => {
                if (event.signal.aborted) return;
                console.warn(fault);
                location.reload();
            });
        event.intercept({ handler, scroll: 'manual', focusReset: 'manual' });
    });
    // All pages together are smaller than one film
    addEventListener('load', () => setTimeout(() => paths.forEach((path) => get(path).catch(() => {})), 1000));
}
