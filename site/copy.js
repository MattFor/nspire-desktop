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
