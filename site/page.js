const still = matchMedia('(prefers-reduced-motion: reduce)').matches;

// "Copy: flatpak install" becomes "Copied: flatpak install"
function say(button, word) {
    button.setAttribute('aria-label', button.getAttribute('aria-label').replace(/^[^:]*/, word));
    button.textContent = word;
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

const start = (place) => import('/demo/demo.js').then((demo) => demo.start(place));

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
    film.hidden = on;
    place.hidden = !on;
    // The row stays under the picture, above the controls of the drawing
    (on ? place.querySelector('.stage') : film).after(row);
    say(button, !on ? 'Try it live' : still || !film.querySelector('video') ? 'Show the picture' : 'Show the film');
    button.focus({ preventScroll: true });
}

document.addEventListener('click', ({ target }) => {
    const button = target.closest('.copy button, .switch button, .pause');
    if (!button) return;
    if (button.matches('.pause')) hold(button);
    else if (button.matches('.switch button')) live(button);
    else copy(button);
});

for (const event of ['play', 'pause']) {
    document.addEventListener(event, ({ target }) => say(pause(target), event === 'play' ? 'Pause' : 'Play'), true);
}

/** What changes from page to page. It is kept, so a page comes back as it was left. */
function parts(page) {
    const nodes = [...page.querySelectorAll('main, body > footer')];
    for (const node of nodes) {
        if (node.ownerDocument !== document) document.adoptNode(node);
        node.querySelectorAll('[data-demo]').forEach((place) => demos.observe(place));
        if (!still) node.querySelectorAll('.film video').forEach((film) => films.observe(film));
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
    const change = () => {
        if (event.signal.aborted) return;
        document.querySelectorAll('main, body > footer').forEach((node, i) => node.replaceWith(nodes[i]));
        document.title = title;
        document.querySelector('link[rel="canonical"]').href = address;
        for (const link of document.querySelectorAll('nav a')) {
            if (link.pathname === pathname) link.setAttribute('aria-current', 'page');
            else link.removeAttribute('aria-current');
        }
        document.querySelector('#pages').hidePopover?.();
        // Firefox restores a place in the layout of the page before, so the places are kept here
        const place = places.get(event.destination.key);
        if (place === undefined) event.scroll();
        else scrollTo({ top: place, behavior: 'instant' });
        const heading = (hash && document.getElementById(hash.slice(1))) || document.querySelector('h1');
        heading.tabIndex = -1;
        heading.focus({ preventScroll: true });
        return pictures();
    };
    if (!document.startViewTransition) return change();
    const { ready, updateCallbackDone } = document.startViewTransition(change);
    ready.catch(() => {});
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
