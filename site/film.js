// A film runs while it is in view. A button in the page's own look replaces the browser's controls, which cover the picture
if (matchMedia('(prefers-reduced-motion: no-preference)').matches) {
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
        const button = document.createElement('button');
        const name = () => {
            button.textContent = film.paused ? 'Play' : 'Pause';
            button.setAttribute('aria-label', `${button.textContent}: ${film.getAttribute('aria-label')}`);
        };
        button.type = 'button';
        button.addEventListener('click', () => {
            if (film.paused) {
                stopped.delete(film);
                play(film);
            } else {
                stopped.add(film);
                film.pause();
            }
        });
        film.addEventListener('play', name);
        film.addEventListener('pause', name);
        film.controls = false;
        name();
        film.closest('figure').querySelector('figcaption').prepend(button);
        // A browser without the codec keeps the still
        film.lastElementChild.addEventListener('error', () => {
            film.remove();
            button.remove();
        });
        view.observe(film);
    }
}
