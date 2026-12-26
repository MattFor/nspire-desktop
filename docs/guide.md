# Nspire Desktop Guide

Nspire Desktop opens and edits TI-Nspire documents (`.tns`) and manages the files, screen and OS of a connected
handheld. This guide is built into the app: Help ▸ Nspire Desktop Help (F1) shows it.

## The window

- The menu bar and the toolbar are at the top. Press F10 to go to the menu bar with the keyboard, or
  Alt with a menu's letter: Alt+F opens File.
- The Documents Toolbox is on the left. Its five tabs are Document Tools, Page Sorter, Keypad, Utilities and
  Content Explorer.
- The work area is on the right. Its first tab, Handheld, shows the selected handheld. Each open document gets a
  tab of its own.
- The status bar is at the bottom. With a document open it shows the page, the angle mode, Zoom and Boldness.

Press Tab and Shift+Tab to move the keyboard focus. Help ▸ Keyboard Shortcuts lists every key of the app.

## Connect a handheld

1. Connect the handheld with its USB cable and turn it on.
2. Open the Content Explorer tab. The handheld shows in Connected Handhelds.
3. Double-click the handheld to see its folders.

If the handheld does not show:

- The Handheld tab says what is wrong. When Linux does not let the app open the USB device, a udev rule is
  missing. The Handheld tab shows the commands that install it; Copy Command puts them on the clipboard. Run them
  in a terminal, then connect the handheld again.
- Another program can hold the handheld, for example TI's software under Wine. Close it and connect again.
- `nspired`, the daemon from nspire-driver, is optional. With it the handheld also shows in the file manager and
  other programs can use it at the same time. Without it the app opens the handheld itself.

## Move files

- Select files in one pane and drag them to the other pane, or use Copy and Paste.
- A copy to the handheld that would replace a file asks first.
- Delete on the computer moves the file to the trash. Delete on the handheld removes it for good.
- F2 renames, F5 refreshes, Ctrl+A selects all.

## Documents

- File ▸ New TI-Nspire™ Document makes a document, in Handheld or Computer Page Size. Pick what the first page holds:
  Calculator, Graphs, Geometry, Lists & Spreadsheet, Data & Statistics, Notes, Vernier DataQuest™, a widget, Program
  Editor or Python.
- Ctrl+I adds a page. Ctrl+Page Up and Ctrl+Page Down move between pages.
- The Page Sorter tab shows every page. Select a page there to cut, copy, paste or delete it.
- The Keypad tab is the handheld's keypad. Its keys act on the page that has the focus.
- The keypad's scratch key opens the Scratchpad: a Calculator page and a Graphs page outside your documents. The
  Scratchpad keeps its contents until you close the app. Save copies them to a document.
- F6 goes to the Document Tools of the page and back. There, the digit or letter before an item takes it.
- Ctrl+S saves. Parts of a document that you did not change are saved byte for byte as they were.
- Save to Handheld sends the open document to a connected handheld.

## Results and programs

- Calculator and Notes use Giac for symbolic results such as `solve` and `factor`. Without Giac, numeric entries
  still work and symbolic ones show an error. The Calculator page says which package to install.
- Python pages run in MicroPython, which comes with the app. Lua pages and widgets run in the Lua host, which also
  comes with the app. When one of them is missing, the page says so: install the app again from its package.

## Screen capture and OS updates

- Ctrl+J captures the current page. Tools ▸ Screen Capture ▸ Capture Selected Handheld captures the handheld's
  screen. The Screen Capture window keeps the captures until you save them.
- Help ▸ Check for OS Updates compares the handheld's OS with TI's latest one. Tools ▸ Install OS sends an OS file
  that you select. The app checks the handheld type, the version and the free space first.

## Settings

- File ▸ Settings ▸ Preferences sets the start folder of the Computer pane, the capture folder and format, the
  folder for OS files, the library folder and the look of empty template fields. TI compatibility mode is under
  Advanced.
- The app follows the desktop's theme, light, dark or high contrast, and its text size.
- The window size, the toolbox width, the recent documents and the settings are kept in
  `~/.config/nspire-desktop/settings.ini`.

## Get help

- Report a problem or a difference from TI's software at <https://github.com/MattFor/nspire-desktop/issues>.
- `nspire-desktop --help` lists the command line options. `nspire-desktop FILE.tns` opens a document.
