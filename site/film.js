// A film runs while it is in view. A button in the page's own look replaces the browser's controls, which cover the picture
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;

function press(name, action) {
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = name;
    button.addEventListener('click', action);
    return button;
}

// The live drawing takes the place of the film, and the same button brings the film back
for (const film of document.querySelectorAll('[data-live]')) {
    const row = document.createElement('p');
    const place = document.createElement('div');
    const title = film.closest('figure').querySelector('h2').textContent;
    const button = press('Try it live', async () => {
        const live = place.hidden;
        if (live && !place.firstChild) {
            button.disabled = true;
            try {
                const demo = await import('/demo/demo.js');
                await demo.start(place);
            } catch {
                row.append('The live drawing did not load.');
                return;
            }
            button.disabled = false;
        }
        film.hidden = live;
        place.hidden = !live;
        // The row stays under the picture, above the controls of the drawing
        (live ? place.querySelector('.stage') : film).after(row);
        button.textContent = !live
            ? 'Try it live'
            : still || !film.querySelector('video')
              ? 'Show the picture'
              : 'Show the film';
        button.setAttribute('aria-label', `${button.textContent}: ${title}`);
        button.focus({ preventScroll: true });
    });
    button.setAttribute('aria-label', `Try it live: ${title}`);
    row.className = 'switch';
    row.append(button);
    place.dataset.demo = film.dataset.live;
    place.hidden = true;
    film.after(row, place);
}

if (!still) {
    const stopped = new Set();
    const play = (film) => film.play().catch(() => {});
    const view = new IntersectionObserver(
        (entries) => {
            for (const { target: film, isIntersecting } of entries) {
                if (!isIntersecting) film.pause();
                else if (!stopped.has(film)) play(film);
            }
        },
        { threshold: 0.25 }
    );
    for (const film of document.querySelectorAll('.film video')) {
        const button = press('', () => {
            if (film.paused) {
                stopped.delete(film);
                play(film);
            } else {
                stopped.add(film);
                film.pause();
            }
        });
        const name = () => {
            button.textContent = film.paused ? 'Play' : 'Pause';
            button.setAttribute('aria-label', `${button.textContent}: ${film.getAttribute('aria-label')}`);
        };
        film.addEventListener('play', name);
        film.addEventListener('pause', name);
        film.controls = false;
        name();
        const figure = film.closest('figure');
        const row = figure.querySelector('.switch');
        if (row) row.append(button);
        else figure.querySelector('figcaption').prepend(button);
        // A browser without the codec keeps the still
        film.lastElementChild.addEventListener('error', () => {
            film.remove();
            button.remove();
        });
        view.observe(film);
    }
}
