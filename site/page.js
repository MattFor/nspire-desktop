// A Copy button beside each command and each entry
for (const pre of document.querySelectorAll('#download pre, #install pre, #agents pre, .plates pre')) {
    const box = document.createElement('div');
    const button = document.createElement('button');
    const say = (word) => {
        button.textContent = word;
        button.setAttribute('aria-label', `${word}: ${pre.textContent.trim().split('\n')[0]}`);
    };
    box.className = 'copy';
    button.type = 'button';
    say('Copy');
    button.addEventListener('click', async () => {
        try {
            await navigator.clipboard.writeText(pre.textContent.trim());
            say('Copied');
            setTimeout(say, 2000, 'Copy');
        } catch {
            // No access to the clipboard: the text is selected for Ctrl+C
            getSelection().selectAllChildren(pre);
        }
    });
    pre.replaceWith(box);
    box.append(pre, button);
}

// The demos load when they come near the view. Without them the still picture stays
const near = new IntersectionObserver(
    (entries) => {
        for (const { target, isIntersecting } of entries) {
            if (!isIntersecting) continue;
            near.unobserve(target);
            import('/demo/demo.js').then((demo) => demo.start(target)).catch(console.warn);
        }
    },
    { rootMargin: '600px' }
);
document.querySelectorAll('[data-demo]').forEach((place) => near.observe(place));
