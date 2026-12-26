# UI reference: TI-Nspire™ CX CAS Student Software

This describes the parts of TI's desktop software that Nspire Desktop will mimic, precisely enough to build
from. It covers the window frame, the Content Explorer (computer and connected-handheld file panes), screen
capture, handheld information, OS update and the preferences and shortcuts around them. Section 12 covers the
document editor: menus, Catalog, Finance Solver, Python, page layouts and Notes as TI 6.3 shows them.
Section 13 gives the recommendation: what to copy 1:1, what to adapt to GTK 4 and Linux, what to leave out,
and what we must not copy.

All layouts are described in words and ASCII. No TI artwork, icons or screenshots are in this repository.

## 0. Sources and conventions

| Tag               | Source                                                                                                                                                                                                                                                                        |
|-------------------|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `[live]`          | TI-Nspire™ CX CAS Student Software **6.3.0.119**, run under Wine on 2026-11-17 on a private 1920×1080 display, menus and dialogs opened by hand. Wine cannot see a USB handheld, so every handheld-dependent item was seen only in its disabled or empty state.               |
| `[SS p.N]`        | _TI-Nspire™ CX Student Software Guidebook_ (EN, © 2025), printed page N.                                                                                                                                                                                                      |
| `[HH p.N]`        | _TI-Nspire™ CX II Handheld Guidebook_ (EN), printed page N.                                                                                                                                                                                                                   |
| `[str: file key]` | English string bundles inside the installed program (`lib/pxconnect.jar` → `resources/pxconnect.properties`, `lib/docfw.jar` → `strings.properties`, `lib/upgrade.jar` → `upgrade.properties`). These are the exact strings the program shows. `{0}`, `{1}` are placeholders. |

Strings in `code` are verbatim, including TI's spelling, spacing and the ™ sign. "Disabled" means greyed out.
Shortcuts are written the Windows/Linux way (TI's Mac build uses Cmd for Ctrl).

Screenshots of every menu and dialog listed here are in the scratch folder of the session that wrote this
document (section 14). That folder is temporary; copy what you need elsewhere first (never into this repo,
they show TI's copyrighted UI).

## 1. Main window frame

### 1.1 Window

- Title: `<document name> - TI-Nspire™ CX CAS Student Software`, e.g. `Document1 - TI-Nspire™ CX CAS Student Software` `[live]`.
- Default client size on first launch: **1006 × 704 px** `[live]`. Resizable; the left sidebar keeps its width, the work area takes the rest.
- One main window. Separate top-level windows: Screen Capture window (section 3), modal dialogs.
- Look: Swing/Synthetica skin. Menu bar is near-black with light text; toolbars and panels light grey; the
  selected list row and the focused pane frame are a medium blue; the sidebar header is dark grey with white text.

### 1.2 Layout

Measured at the default 1006 × 704 client size `[live]`, file `01-startup.png`, `30-content-explorer.png`:

```
y=0    +-----------------------------------------------------------------------------+
       | File  Edit  View  Insert  Tools  Window  Help                  (menu, 20 px) |
y=20   +-----------------------------------------------------------------------------+
       | [New▾][Open][Save] | [Undo][Redo][Cut][Copy][Paste] | [Insert▾][var][Layout▾] |
       |   ...same row: | [Capture▾] | [◀ prev][next ▶]     ...   [Document Preview ▾] |
y=60   +----------------------------+ (main toolbar, 40 px) --------------------------+
       |  Documents Toolbox         | [App▾]|[Fill▾][Line▾][Text▾]|[font▾][size▾]A+A-|
       | [tools][pages][keypad]     |  B I U  sup sub ABC        (format bar, 45 px)  |
       |   [utilities][explorer]    |                    ▲ (hide format bar)          |
y=120  +----------------------------+-----------------------------------------------+
       |                            |                                               |
       |   Toolbox pane             |   Work area (current page of active doc)      |
       |   (300 px wide,            |                                               |
       |    content depends on      |                                               |
       |    the selected tab)       |                                               |
       |                            |                                               |
       |                            +-----------------------------------------------+
       |                            | [Document1 ×]                         ◀ ▶ ≡  |
y=680  +----------------------------+-----------------------------------------------+
       |                            | Page Size: Handheld | 1.1 | Settings | RAD |   |
       |                            | Zoom: [207% ▾] − + [fit] | Boldness: [150%▾] − +|
y=704  +-----------------------------------------------------------------------------+
```

- Sidebar ("Documents Toolbox"): x 6-308, i.e. about **300 px**, fixed when the window grows; the user can drag
  its right edge (splitter) to widen it `[live]` (`72-toolbox-dragged.png`).
- `Window > Autohide Documents Toolbox` hides it; `Window > Reset Workspace Layout` restores it `[live]`.

### 1.3 Menu bar (every menu and item)

Seen live on 6.3.0.119 with a fresh blank document and no handheld. `—` is a separator. `▸` opens a submenu.
State notes are for that situation.

**File** (`02-menu-file.png`, `03`-`07`)

| Item                                           | Shortcut | Notes                                                                                                                                                                                                      |
|------------------------------------------------|----------|------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `New TI-Nspire™ Document - Handheld Page Size` |          | icon: blank page                                                                                                                                                                                           |
| `New TI-Nspire™ Document - Computer Page Size` |          | Guidebook lists Ctrl+N for "Create new document" `[SS p.8]`; the menu shows no accelerator                                                                                                                 |
| `Open Document...`                             | Ctrl+O   |                                                                                                                                                                                                            |
| `Close`                                        | Ctrl+W   |                                                                                                                                                                                                            |
| —                                              |          |                                                                                                                                                                                                            |
| `Save Document`                                | Ctrl+S   |                                                                                                                                                                                                            |
| `Save As...`                                   |          |                                                                                                                                                                                                            |
| `Save to Handheld...`                          |          | always enabled; opens the Save to Handheld dialog (2.9)                                                                                                                                                    |
| `Convert to` ▸                                 |          | `TI-Nspire™ Document - Handheld Page Size` (disabled when already that size), `TI-Nspire™ Document - Computer Page Size`                                                                                   |
| —                                              |          |                                                                                                                                                                                                            |
| `Print...`                                     | Ctrl+P   |                                                                                                                                                                                                            |
| —                                              |          |                                                                                                                                                                                                            |
| `Settings` ▸                                   |          | `Change Language...`, `Handheld Type` ▸ (`TI-Nspire CX CAS / TI-Nspire CX II CAS`, `✓ TI-Nspire CX II-T CAS`), `Document Settings...`, `Keypad Options...`, `Preview Settings...`, `Page size Settings...` |
| —                                              |          |                                                                                                                                                                                                            |
| `Test Mode` ▸                                  |          | `Choose Test Mode Restrictions...`, `Enter Test Code...`, — , `Exit Test Mode` (disabled)                                                                                                                  |
| —                                              |          |                                                                                                                                                                                                            |
| `View Copyright Information`                   |          | disabled for a new document                                                                                                                                                                                |
| —                                              |          |                                                                                                                                                                                                            |
| `Recent Documents` ▸                           |          | numbered list, up to 10: `1 Getting Started`                                                                                                                                                               |
| —                                              |          |                                                                                                                                                                                                            |
| `Exit`                                         | Alt+F4   |                                                                                                                                                                                                            |

**Edit** (`10-menu-Edit.png`, `20`, `21`, `25`)

| Item            | Shortcut | Notes                                                                                                                                                      |
|-----------------|----------|------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `Undo`          | Ctrl+Z   | (guidebook adds Ctrl+Esc)                                                                                                                                  |
| `Redo`          | Ctrl+Y   | (guidebook adds Shift+Esc)                                                                                                                                 |
| —               |          |                                                                                                                                                            |
| `Cut`           | Ctrl+X   |                                                                                                                                                            |
| `Copy`          | Ctrl+C   |                                                                                                                                                            |
| `Paste`         | Ctrl+V   |                                                                                                                                                            |
| —               |          |                                                                                                                                                            |
| `Rename`        | F2       | acts on the focused object (page-sorter problem, Content Explorer file)                                                                                    |
| `Delete`        | Delete   | red X icon                                                                                                                                                 |
| —               |          |                                                                                                                                                            |
| `Page Layout` ▸ |          | `Select Layout` ▸ (8 layout icons), `Select Application` Ctrl+K, `Swap Application`, `Delete Application`, `Delete Page`, `Group` Ctrl+4, `Ungroup` Ctrl+6 |
| `Color` ▸       |          | `Fill Color` ▸, `Line Color` ▸, `Text Color` ▸                                                                                                             |

**View** (`11-menu-View.png`, `17`-`19`)

| Item                 | Shortcut   | Notes                                                                                                     |
|----------------------|------------|-----------------------------------------------------------------------------------------------------------|
| `Document Preview` ▸ |            | `✓ Handheld` Alt+Shift+H, `Computer` Alt+Shift+C                                                          |
| —                    |            |                                                                                                           |
| `Zoom` ▸             |            | `100%`, `150%`, `200%`, `250%`, `300%`, `350%`, `400%`, `450%`, `500%`, `✓ Fit`                           |
| —                    |            |                                                                                                           |
| `Previous Page`      | Ctrl+Left  |                                                                                                           |
| `Next Page`          | Ctrl+Right |                                                                                                           |
| —                    |            |                                                                                                           |
| `Filter by` ▸        |            | radio: `Show TI-Nspire™ content only`, `● Show all content` (default). Filters the Content Explorer lists |

**Insert** (`12-menu-Insert.png`, `22`-`24`)

`Problem`, `Page` Ctrl+I, — , `Calculator`, `Graphs`, `Geometry`, `Lists & Spreadsheet`, `Data & Statistics`,
`Notes`, `Vernier DataQuest™`, `Widget`, — , `Image...` (disabled without an app), — ,
`Program Editor` ▸ (`New...`, `Open...`, `Import...`, `View...`), — , `Script Editor` ▸ (`Insert Script`,
`Edit Script`), — , `Python` ▸ (`New...`, `Open...`, `Shell`). Each application item has its coloured app icon.

**Tools** (`13-menu-Tools.png`, `16`)

| Item                    | Shortcut | Notes                                                                                      |
|-------------------------|----------|--------------------------------------------------------------------------------------------|
| `Screen Capture` ▸      |          | `Capture Page` Ctrl+J, `Capture Selected Handheld` (disabled until a handheld is selected) |
| —                       |          |                                                                                            |
| `Variables...`          | Ctrl+L   |                                                                                            |
| `Refresh Libraries`     |          |                                                                                            |
| `Install OS`            |          | disabled until a handheld is selected in Content Explorer                                  |
| `Exit Press-to-Test...` |          | disabled                                                                                   |

**Window** (`14-menu-Window.png`)

`Reset Workspace Layout`, — , `Document Tools`, `Page Sorter`, `Keypad`, `Utilities`, `Content Explorer`
(these five select the sidebar tab), — , `Autohide Documents Toolbox`, — , `Show Documents in Tiles`, — ,
`Screen Capture Window`, — , then one radio entry per open document: `✓ 1 Document1.tns`.

**Help** (`15-menu-Help.png`)

| Item                                       | Shortcut | Notes                                                                                                                                                                                |
|--------------------------------------------|----------|--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `Online Help`                              | F1       | guidebook also lists F2 "Online Help" `[SS p.7]`, but F2 is Rename in the menus                                                                                                      |
| `Download latest Guidebook`                |          | opens a web page                                                                                                                                                                     |
| —                                          |          |                                                                                                                                                                                      |
| `Visit education.ti.com`                   |          | mnemonic U; opens `http://education.ti.com/go/en` (`ti.education.home` in `upgrade.jar` `links/links.properties`, `/go/de` etc. for other languages) in the default browser **[TI]** |
| `Visit Activities Exchange`                |          |                                                                                                                                                                                      |
| `Explore Online Troubleshooting`           |          |                                                                                                                                                                                      |
| —                                          |          |                                                                                                                                                                                      |
| `Product Improvements...`                  |          | telemetry opt-in                                                                                                                                                                     |
| —                                          |          |                                                                                                                                                                                      |
| `Check for Upgrades and Notifications`     |          | software self-update                                                                                                                                                                 |
| `Check for OS Updates`                     |          | disabled until a handheld is selected `[live]`; guidebooks call it "Check for Handheld OS Update" / "Check for Handheld/Lab Cradle OS Update" `[HH p.84-85]`                         |
| `Check TI-Innovator Hub...`                |          |                                                                                                                                                                                      |
| —                                          |          |                                                                                                                                                                                      |
| `About TI-Nspire™ CX CAS Student Software` |          |                                                                                                                                                                                      |
| —                                          |          |                                                                                                                                                                                      |
| `License Info`                             |          |                                                                                                                                                                                      |
| —                                          |          |                                                                                                                                                                                      |
| `Sign Out`                                 |          | TI account                                                                                                                                                                           |

### 1.4 Main toolbar

Left to right, `|` = separator `[live]` (tooltips hovered one by one):

| #     | Button                                    | Tooltip                                  | Icon (describe, draw our own)   | Dropdown                                                                                  |   |
|-------|-------------------------------------------|------------------------------------------|---------------------------------|-------------------------------------------------------------------------------------------|---|
| 1     | New                                       | `New document`                           | blank page with a green plus    | ▾: the two "New TI-Nspire™ Document - ... Page Size" items                                |   |
| 2     | Open                                      | `Opens a document`                       | folder with green arrow         |                                                                                           |   |
| 3     | Save                                      | `Saves a document`                       | blue floppy disk                |                                                                                           |   |
|       | `                                         | `                                        |                                 |                                                                                           |   |
| 4-5   | Undo, Redo                                | `Undo`, `Redo`                           | curved arrows                   |                                                                                           |   |
| 6-8   | Cut, Copy, Paste                          | `Cut`, `Copy`, `Paste`                   | scissors, two sheets, clipboard |                                                                                           |   |
|       | `                                         | `                                        |                                 |                                                                                           |   |
| 9     | `Insert` (icon + text label)              | `Insert`                                 | page with green plus            | ▾: same list as the Insert menu                                                           |   |
| 10    | var                                       | `Opens Variables menu`                   | round grey "var" button         |                                                                                           |   |
| 11    | Page Layout                               | `Page Layout`                            | 2×2 grid                        | ▾: layouts                                                                                |   |
|       | `                                         | `                                        |                                 |                                                                                           |   |
| 12    | Screen capture                            | `Take Screen Capture`                    | camera                          | ▾: `Capture Page` Ctrl+J, `Capture Selected Handheld` (`27-toolbar-capture-dropdown.png`) |   |
|       | `                                         | `                                        |                                 |                                                                                           |   |
| 13-14 | Previous / next page                      | `Go to previous page`, `Go to next page` | green left / right arrows       |                                                                                           |   |
| right | `Document Preview` (handheld icon + text) | `Select document preview.`               | small handheld                  | ▾: `Handheld`, `Computer`                                                                 |   |

The ▾ part of a split button opens its menu. What a click on the icon part does was not tested (the guidebook
always goes through the menu: "Click [camera], and then click Capture Page").

### 1.5 Documents Toolbox (sidebar)

- Header strip: `Documents Toolbox`, centred, white on dark grey.
- Below it a dark tab strip with five icon-only tabs, centred, in this order `[live]`:

| Tab | Window menu name   | Icon (describe)                | Pane content                                                                             |
|-----|--------------------|--------------------------------|------------------------------------------------------------------------------------------|
| 1   | `Document Tools`   | crossed wrench and screwdriver | menu of the active application; empty state `Insert an application to enable this view.` |
| 2   | `Page Sorter`      | stacked pages                  | problems and page thumbnails (default tab)                                               |
| 3   | `Keypad`           | small handheld                 | TI-SmartView™ keypad (12.4)                                                              |
| 4   | `Utilities`        | open book                      | Math Templates, Symbols, Catalog, Math Operators, Unit Conversions, Libraries            |
| 5   | `Content Explorer` | yellow folder with magnifier   | section 2                                                                                |

- The selected tab has a light background; the others sit on the dark strip.

### 1.6 Work area and document tabs

- Shows the current page of the active document (12.1). Multiple open documents are tabs along the
  **bottom** edge of the work area: document icon, name, `×` close button `[live]` `[SS p.42]`.
- At the right end of that strip: `◀` `▶` (scroll the tabs, enabled only when they overflow) and a list
  button `≡` ("Show List": all open documents) `[SS p.42-43]`.
- `Window > Show Documents in Tiles` replaces the tabs with a scrolling grid of document thumbnails.

### 1.7 Status bar

Left to right, `|` = separator (`01-startup.png`) `[live]` `[SS p.5, p.44]`:

`Page Size: Handheld` | `1.1` (problem.page) | `Settings` (double-click: Document Settings) | `RAD` (angle mode; hover shows
full name) | `Zoom: [207% ▾]` `−` `+` `[zoom-to-fit toggle]` | `Boldness: [150% ▾]` `−` `+`

Zoom is enabled only in Handheld preview, Boldness only in Computer preview. The part of the status bar under
the sidebar is empty.

## 2. Content Explorer

Opened by the fifth sidebar tab or `Window > Content Explorer`. Screenshots `30`-`41`, `71`-`74`.

### 2.1 Layout

Two stacked sections that split the sidebar height **50/50** (verified at 1006 × 704 and 1600 × 1000). Each has
a header bar, a "Look in" row and a two-column list `[live]`.

```
+----------------------------------------+
| Computer                            ⌃⌃ |   header: title left, collapse button right
|  Look in: [ TI-Nspire CX       ▾] [⚙▾] |   combo ~150 px, gear menu button
| +------------------------------+-----+ |
| | Name ▲                       |Size | |   column header row
| | [folder] downloads           |     | |
| | [folder] examples            |     | |
| | [doc]    Getting Started.tns |104 KB |   Size right-aligned
| +------------------------------+-----+ |
+----------------------------------------+
| TI-Nspire™ CX Connected Handhelds   ⌃⌃ |
|  Look in: [ No handheld selected ▾][⚙▾]|   both disabled when nothing is connected
| +------------------------------+-----+ |
| | Name ▲                       |Size | |
| |                                    | |
| |  No handheld selected... please    | |   centred empty-state text
| |        connect a handheld          | |
| +------------------------------------+ |
+----------------------------------------+
```

- Section titles: `Computer` and `TI-Nspire™ CX Connected Handhelds` `[live]` (`[str: docfw gadget.myHandheld.title]`).
  The guidebook calls them the "Computer pane/panel" and "Connected Handhelds pane" `[HH p.73, p.79]`.
- The focused list gets a blue frame.
- Collapse button (double chevron, top-right of each header): hides that section's body and flips the chevron to
  point down. The other section does **not** grow; the space stays empty (`73-computer-collapsed.png`) `[live]`.
- Rows ≈ 18 px; 16 px icons. Name column stretches; Size column is ≈ 60 px at the default width (truncates
  `14,194 K...`) and ≈ 85 px when the sidebar is wider. No other columns, whatever the width `[live]`.

### 2.2 Computer pane

**Look in combo** `[live]` (`31`, `36`):

- Shows the current folder name. The dropdown lists the chain from the current folder up to the virtual root,
  current first: `examples`, `TI-Nspire CX`, `Documents`, `Desktop`. Choosing an entry jumps there.
- Virtual root `Desktop` lists `/` (drive icon), `Documents` (special folder icon), `My Computer` (computer icon).
  This is Windows (Wine) shell structure; see 13.2 for the Linux mapping.
- Default folder at start: `Documents\TI-Nspire CX` for the file dialogs (`[str: pxconnect Prompt.StartDir]`); the
  Content Explorer itself opened at `Desktop` on first use (whether it remembers the last folder across restarts was not checked).

**List** `[live]`:

- Folders and files mixed, sorted by the active column. Click a column header: ascending (▲ after the title); click
  again: descending (▼). One sort column at a time. Default `Name ▲` (`37`-`39`).
- Size: `ceil(bytes / 1024)` with a thousands separator and ` KB` (`105543` B → `104 KB`, `14534018` B →
  `14,194 KB`). Folders show no size.
- Icons by type: folder; `.tns` document (white page with blue top strip); OS images get a coloured "sine wave"
  badge per type: `.tcc2` blue, `.tco2` red, `.tct2` green (`41-ce-downloads-os-files.png`). Other files: generic.
- `View > Filter by` / options `Filter By`: `Show TI-Nspire™ content only` hides non-TI files (exact set of kept
  types not verified); `Show all content` (default) shows everything.
- Double-click a folder: enter it. Double-click a `.tns`: opens it as a new document tab `[SS p.30]`.
  Backspace does nothing (no keyboard "up") `[live]`; going up is the options menu `Up a Level` or the Look in combo.
- Selection: click; Shift+click range; Ctrl+click toggle `[SS p.55, HH p.81]`; `Select All` Ctrl+A.

### 2.3 Options menu (gear ▾) and context menu

The gear button and a right-click on the list open the **same** menu `[live]` (`32`, `35`). Order and accelerators:

| Item                        | Accel  | Icon                   | Enabled when (observed / guidebook)                 |
|-----------------------------|--------|------------------------|-----------------------------------------------------|
| `Open`                      |        |                        | one file or folder selected                         |
| `Up a Level`                |        | folder with up arrow   | not at the root                                     |
| `New Folder`                |        | folder with green plus | inside a real folder                                |
| `New Lesson Bundle`         |        |                        | inside a real folder (disabled at `Desktop`)        |
| `Rename`                    | F2     |                        | one item selected                                   |
| —                           |        |                        |                                                     |
| `Copy`                      | Ctrl+C | two sheets             | selection                                           |
| `Paste`                     | Ctrl+V | clipboard              | something copied                                    |
| `Delete`                    | Delete | red X                  | selection                                           |
| `Select All`                | Ctrl+A |                        | always                                              |
| `Package Lesson`            |        |                        | a lesson bundle selected                            |
| —                           |        |                        |                                                     |
| `Refresh`                   | F5     | green circular arrows  | always                                              |
| —                           |        |                        |                                                     |
| `Capture Selected Handheld` |        | camera on handheld     | a handheld selected                                 |
| `Install OS`                |        |                        | a handheld selected                                 |
| `Exit Press-to-Test...`     |        |                        | a handheld in Press-to-Test selected                |
| —                           |        |                        |                                                     |
| `Filter By` ▸               |        |                        | `Show TI-Nspire™ content only` / `Show all content` |

On the handheld pane, items that the handheld cannot do are disabled `[SS p.29]`. Right-clicking a
handheld's name also offers `Check for OS Update` `[SS p.31-32]`. The guidebook's handheld table also lists
`Save to Computer` (opens a `Save Selected Files` dialog) `[SS p.29]`; it was not visible in 6.3's menu without
a handheld, so treat it as unverified.

Behaviour of the actions `[SS p.29-30]` `[str: pxconnect]`:

- **New Folder**: creates `Folder` (a number is appended to make it unique, `[str: CreateFolder.NewFolderName]`) and
  starts an inline rename; type the name, Enter commits.
- **Rename** (F2): inline edit in the Name cell; Enter commits, Esc cancels.
- **Copy/Paste**: paste into another folder or the other pane. Pasting into the same folder makes
  `Copy of <name>` (then `Copy (2) of <name>`) `[SS p.30]` `[str: DuplicateFileName.*]`.
- **Delete**: confirmation (title `Warning`, buttons Yes / No), then a `Deleting Files` progress dialog
  (`Deleting <name>`). Computer deletions go to the recycle bin; handheld deletions are permanent `[SS p.39]`.
- **Refresh** (F5): re-reads the folder.

### 2.4 Connected Handhelds pane

- Nothing connected: Look in combo disabled with text `No handheld selected`, gear disabled, centred text
  `No handheld selected... please connect a handheld` `[live]`. If the connectivity library failed:
  `Connectivity with TI-Nspire™ handhelds is unavailable` `[str: Filetable.noconnectivity.message]`.
- Connected: the list shows one row per handheld (docking stations can show several) with the handheld icon and
  its name. Double-click a name to list its folders; from then on the Look in combo shows the handheld folder
  chain `[SS p.22-23]`; its top entry is presumably `Connected Handhelds`, returning to the handheld list (inferred
  from `[str: All.connected.handhelds.text]`). The strings also define `Name` and `Nickname` columns for a handheld
  list (inferred, not seen).
- The selected handheld is the target of `Capture Selected Handheld`, `Install OS`, `Check for OS Updates`.
- Handheld storage rules surfaced as errors: the root is the handheld's "My Documents"; older OS versions allowed
  only one folder level and no documents at the top level (2.7).

### 2.5 Transfers and drag and drop

`[SS p.30-31]` `[HH p.73-74, p.79-81]` `[str: pxconnect SendFile.*]`

- **Computer → handheld**: drag file(s) or a folder from the Computer pane onto the handheld's name or onto a
  folder inside it (double-click the name first to see its folders). Files are converted to `.tns` where TI can
  convert them; anything else is skipped with
  `An unsupported file was encountered. Only TI-Nspire™ (.tns) files may be sent to a connected handheld.`
- **Handheld → computer**: drag from the handheld list to a folder in the Computer pane, or `File > Save As`
  (several selected handheld files are then saved as one lesson bundle `.tilb`) `[HH p.81]`.
- **Dragging a handheld file outside the program** is refused:
  `Handheld files and folders can be dragged only from pane to pane within the application.`
- **Drop from the OS file manager**: not described anywhere and not testable under Wine. Unknown.
- **Name clash**: `File "{0}" is already present.  Do you wish to replace it?` with `Yes`, `Yes to All`, `No`, `Cancel`
  (`[str: SendFile.AlreadyPresent.Message, Prompt.*]`); the guidebook words the buttons as Replace / No / Cancel
  `[SS p.31]`.
- **Progress dialog**: title `Preparing to Transfer` while counting, then `Copying {0} of {1}`; body
  `Copying <file>` / `From <source> to <destination>`; a Cancel button. Cancel ends with `Operation was canceled.`
  Nspire Desktop stops between files, and inside a file that it receives (the driver's `Calculator::set_cancel`).
  That writes nothing on the computer, so a file it was to replace stays as it was. A file that it sends runs to its
  end: Cancel takes effect before the next file, and the dialog says `This file is finished first.` TI stops inside
  the file `[TI]`, but nobody has seen what a real handheld then keeps of it and of the file it replaces. When the
  handheld says nothing for 2 s after Cancel, the send of a new file ends with a message to check the file there.
- An OS file must be sent alone: `An operating system file must be sent independently.`

### 2.6 Lesson bundles

`.tilb` containers of several files, created and managed from the same menus (`New Lesson Bundle`,
`Package Lesson`, `Add Files to Lesson Bundle`). Only the `.tns` members are sent to a handheld, as a folder of the
same name `[SS p.54-64]`. Recommended to leave out (13.3).

### 2.7 Error messages (subset worth reusing)

Exact strings, `[str: pxconnect]`; `\n` is a line break:

| Situation              | Message                                                                                                                                                                                                                                                      |
|------------------------|--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| No response            | `The handheld is not responding.`                                                                                                                                                                                                                            |
| Generic link error     | `Experienced a problem while communicating with the handheld.  A retry may be successful.`                                                                                                                                                                   |
| Stale listing          | `The file or folder was not found.\nPlease perform a "refresh" to update your File Browser.`                                                                                                                                                                 |
| Handheld full          | `The transfer cannot be completed because the handheld storage space is full.`                                                                                                                                                                               |
| Computer full          | `The destination location is full. Please choose a different location.`                                                                                                                                                                                      |
| Path too long          | `The transfer cannot be completed because the handheld destination file path is too long. `                                                                                                                                                                  |
| Bad name on computer   | `The transfer cannot be completed.  The computer does not support\none or more characters in the name or the file path is too long.`                                                                                                                         |
| Folder not creatable   | `The folder could not be created.`                                                                                                                                                                                                                           |
| Delete failed          | `The file could not be deleted.\nMake sure the file is not write protected.` / `The folder could not be deleted.`                                                                                                                                            |
| Rename clash           | `A document or folder with the same name already exists.\nPlease modify the name.`                                                                                                                                                                           |
| Rename bad chars       | `The file or folder cannot be renamed because the name contains unsupported characters.`                                                                                                                                                                     |
| Old OS, nested folders | `Unable to transfer the selected folders because the handheld does not support the folder structure you are trying to send.\nThe OS on the handheld may need to be updated. You may check for a new OS by selecting "Check for OS Update" in the Help menu.` |
| Legacy top-level rule  | `Documents must reside within subfolders of the Documents folder. `                                                                                                                                                                                          |
| Busy wait dialog       | title `Processing Request...`, text `Waiting for response`                                                                                                                                                                                                   |

### 2.8 Open and Save dialogs

Swing file choosers (`75-open-dialog.png`, `60-capture-save-dialog.png`): `Look In:` combo with the folder
hierarchy (drives, `users`, `<user>`, `Documents`, `TI-Nspire CX`, ...), buttons Up One Level, Home, Create New
Folder, List / Details view toggles, the file list, `File Name:`, `Files of Type:`, and `Open`/`Save` + `Cancel`.
Open filter: only `TI-Nspire™ Documents (*.tns)`. Start folder `Documents\TI-Nspire CX`; after a save, the next
open starts in the same folder `[SS p.38]`.

### 2.9 Save to Handheld dialog

`File > Save to Handheld...` (`69-save-to-handheld.png`, `70-*`) `[live]` `[HH p.75]`:

```
+-- Save to Handheld ----------------------------------------- ^ x --+
|  Look in: [ No handheld selected            ▾]  [up] [new folder]   |
| +-----------------------------------------------------------------+ |
| | Name ▲              | Size        | Type          | Date ...    | |
| |                                                                 | |
| |        No handheld selected... please connect a handheld        | |
| +-----------------------------------------------------------------+ |
|  Document name: [ Document1.tns                                 ]   |
|                                              [ Save ] [ Cancel ]    |
+---------------------------------------------------------------------+
```

- About 530 × 400 px. Columns `Name`, `Size`, `Type`, and a fourth truncated to `Date ...` even when the
  dialog is 900 px wide. Tooltips: `Up a Level`, (new folder). `Save` is disabled until a handheld folder is chosen.
- Columns **[TI]** (`pxconnect.jar`: `FileTable.*` in `resources/pxconnect.properties`, `FileTableModel`, `PXFile`):
  `Name`, `Size`, `Type`, `Date Modified`. Type is `Folder` or `File`, fixed English words (`getTypeString`). Date
  Modified is the handheld's file time formatted by `DateFormat.getDateTimeInstance()` (`FileItemCellRenderer`), the
  JVM's medium style; TI 6.3 ships Java 22, so US English reads `Dec 12, 2026, 7:35:12 PM` with a narrow space
  before PM **[inferred]**. Nspire Desktop writes that form in local time, blank where the handheld's clock was
  never set, and opens the dialog 600 px wide so the whole date shows.
- Workflow: double-click the handheld name, navigate to a folder, Save `[HH p.75]`.
- Lost handheld: `{0} is unavailable.\nMake sure the handheld has not lost connection.`

## 3. Screen capture

### 3.1 Triggers

| Action                      | Where                                                                     | Shortcut | Captures                                                                 |
|-----------------------------|---------------------------------------------------------------------------|----------|--------------------------------------------------------------------------|
| `Capture Page`              | `Tools > Screen Capture`, camera ▾, camera button                         | Ctrl+J   | the active page of the open document, as rendered                        |
| `Capture Selected Handheld` | `Tools > Screen Capture`, camera ▾, Content Explorer options/context menu | none     | the live screen of the handheld selected in the Connected Handhelds pane |

Disabled tooltip for the handheld action: `To capture an image of a handheld, connect your handheld to the computer and turn it on.`
`[str: docfw action.captureSelectedHandheld.desc]`. There is no auto-refresh or live view: one click, one image
`[SS p.65-67]`. (TI's older Computer Link program had `Capture a Screen` on Ctrl+G
`[str: pxconnect Action.TakeScreenCapture]`.)

### 3.2 After a capture

`[live]` (`50-after-capture-page.png`, `50b-capture-toast-zoom.png`, `77`):

1. The image goes to the clipboard (the newest capture always replaces the clipboard) and is appended to the
   Screen Capture window's list. The window does **not** open by itself.
2. A small toast appears in the **bottom-right corner of the screen** (not of the app window), ≈ 250 × 40 px:
   camera icon, bold `Screen Capture taken.` then a bold blue link `View it.` (underlined on hover) and a small `×`
   top-right (`[str: docfw alert.screenCapture.text]`). It disappears by itself after a few seconds (gone within
   10 s).
3. `View it.` (or `Window > Screen Capture Window`) opens the Screen Capture window in its last view mode.

### 3.3 Screen Capture window

Separate top-level window, title `TI-Nspire™ CX CAS Student Software Screen Capture`, default client **847 × 621 px**
(`55`, `59`, `63`, `79`-`82`) `[live]`.

```
+-- TI-Nspire™ CX CAS Student Software Screen Capture ----------- ^ _ □ x --+
| File  Edit  View                                                          |
| [save][copy][delete] | [zoom+][zoom-][single][thumbs][border] | ◀ 1 of 3 ▶ |
+---------------------------------------------------------------------------+
| +----------------+  +----------------+  +================+                |
| |  capture 1     |  |  capture 2     |  ||  capture 3   ||  <- selected:  |
| |  (black frame) |  |                |  ||              ||     red frame  |
| +----------------+  +----------------+  +================+                |
|  11-17-2026 Image001  11-17-2026 Image002  11-17-2026 Image003            |
|                                                                           |
+---------------------------------------------------------------------------+
```

Toolbar, left to right, with tooltips:

| Button        | Tooltip                                                              | Icon (describe)                                    |   |
|---------------|----------------------------------------------------------------------|----------------------------------------------------|---|
| Save          | `Save Selected Screen(s)`                                            | floppy                                             |   |
| Copy          | `Copy Screen`                                                        | two sheets                                         |   |
| Delete        | `Delete Screen`                                                      | red X                                              |   |
| `             | `                                                                    |                                                    |   |
| Zoom in / out | `Zoom In`, `Zoom Out`                                                | magnifier + / − (Zoom Out disables at the minimum) |   |
| Single        | `Single Screen View`                                                 | one framed screen                                  |   |
| Thumbnails    | `Thumbnail View`                                                     | 3×3 grid (disabled while in that view)             |   |
| Border        | `Remove Border from Screen(s)`, toggles to `Add Border to Screen(s)` | screen with red X / green plus                     |   |
| `             | `                                                                    |                                                    |   |
| ◀             | `Previous Screen`                                                    | green left arrow                                   |   |
| counter       | `1 of 1`, `3 of 3` (selected index of total)                         | text                                               |   |
| ▶             | `Next Screen`                                                        | green right arrow                                  |   |

Menus:

- **File**: `Save Selected Screen(s)` Ctrl+S, `Save All Screens...`, — , `Close` Ctrl+W.
- **Edit**: `Copy` Ctrl+C, `Delete` Delete, — , `Select All` Ctrl+A, — , `Remove Border` (becomes `Add Border`).
- **View**: `Thumbnail View`, `Single Screen View`, — , `Previous` Left, `Next` Right, — , `Zoom In` Ctrl+Plus,
  `Zoom Out` Ctrl+Minus.
- **Context menu on a capture** (`81`): `Save Selected Screen(s)` Ctrl+S, `Save All Screens...`, — , `Copy` Ctrl+C,
  `Delete` Delete, `Select All` Ctrl+A, — , `Remove Border`, — , `Previous` Left, `Next` Right, — , `Zoom In`,
  `Zoom Out`.

Behaviour:

- Thumbnail View: captures flow left to right and wrap, ≈ 15 px gaps, caption centred under each:
  `MM-DD-YYYY ImageNNN` (e.g. `11-17-2026 Image001`, number zero-padded to 3, counting per session). The newest
  capture is selected. Selection = thin red rectangle around image + caption. Shift/Ctrl multi-select
  `[SS p.69]`.
- Single Screen View: one capture scaled up in the window, caption below, ◀ ▶ / Left Right step through.
- Border: each capture is drawn with a black double-line frame by default; Remove/Add Border toggles it for the
  selected captures. Whether the frame is included in saved and copied images was not verified.
- Close (Ctrl+W) only hides the window; captures stay for the session (a later `View it.` showed all three).
- Leaving with unsaved captures: `Screens that have been added have not been saved.\nDo you want to save the screen shots?`
  with `Save All` / `No` / `Cancel` `[str: docfw ScreenCapture.ClosingMessage*]` (not seen live; the program was
  stopped from outside).
- Dragging a capture into another program works as copy and paste `[SS p.70]`.
- Memory limit message: `Cannot copy screen shot. Please save and move, or delete some screen shots first, then try again.`

### 3.4 Saving captures

`[live]` (`60`-`62`) `[SS p.68-70]`:

- `Save Selected Screen(s)` with one selected: `Save as` dialog. `Save In:` defaults to
  `Documents\TI-Nspire CX\Screen Captures` (created on demand), `File Name:` `11-17-2026 Image001`,
  `Files of Type:` `*.gif`, `*.png`, `*.tiff, *.tif`, `*.jpg, *.jpeg` (**JPEG is the default**). Buttons Save / Cancel.
- Several selected or `Save All Screens...`: the File Name becomes a **new folder name**, default
  `MM-DD-YYYY Image`; the images go into it as `MM-DD-YYYY Image 001.jpg`, `... 002.jpg` `[SS p.69-70]`.
- Clash: `File "{0}" already present.  Do you wish to replace it?` with `Replace`, `Replace All`, `Skip`, `Cancel`.
- Wrong extension: `{0} is not supported.\nA screen image can only be saved as .png, .jpg, .tiff or .gif.`
- Unwritable folder: title `Error Saving ScreenShot(s)`, `There was an error saving {0} The save location is either full, write protected or no longer accessible. Please try saving to a different location.`

## 4. Handheld properties / information

- TI-Nspire CX CAS Student Software 6.3 has **no handheld-information dialog** in any menu (all menus checked
  `[live]`). The guidebook's only handheld info is on the handheld itself.
- The shared connectivity library still carries the older Computer Link dialog `TI-Nspire™ Device Information`
  (accelerator Ctrl+I, action `Show device info`) with these rows and a `Close` button `[str: pxconnect DeviceInfoDialog.*]`:
  `Device Type`, `Device ID`, `OS Version`, `Boot1 Version`, `Boot2 version`, `Storage Capacity`, `Space Used`,
  `Free Space`, `Battery Status`.
- The same library has a status-bar pane: `Handheld:` `<name>` or `Nothing Connected`, `Battery:` `Good` / `Low` /
  `Critical` / `Unknown`, `Storage:` `{0} of {1} KB` `[str: ConnectionStatus.*, BatteryLevel.*, MemoryLevel.Text]`.
- On the handheld, `Home > Settings > Status` (keys 5 4) shows Battery, software version, storage capacity and
  `Storage Available`, network, login; its `About` adds handheld type, OS version, product ID `[HH p.68, p.78]`.

Our driver's `DeviceInfo` provides every one of these fields (name, id, model, CAS, OS/Boot1/Boot2 versions,
free/total storage and RAM, battery and charging, LCD size, accepted OS extension).

## 5. OS update for a connected handheld

### 5.1 Entry points (handheld must be selected in the Connected Handhelds pane)

1. `Help > Check for OS Updates` (disabled otherwise) `[live]` `[SS p.437]`.
2. Right-click the handheld name > `Check for OS Update` `[SS p.31-32]`.
3. Content Explorer options/context menu > `Install OS` `[live]` `[HH p.85]`.
4. `Tools > Install OS` `[live]`.

Before you begin (guidebook wording to reuse): close all documents on the handheld; updating does not delete
documents; battery at least 25 percent; OS images are not interchangeable between models and cannot be
downgraded `[SS p.32-33]` `[HH p.83, p.86-89]`.

### 5.2 "Check for OS Update" flow (online)

Title for all of these: `Check for OS Update` `[str: upgrade.properties]`.

- Up to date: `Your {0} operating system is up to date.` + `OK`.
- Nothing newer in the download folder: `No updates found in download folder.` and the link line
  `Newer versions may be available at www.education.ti.com`.
- Newer available:

```
+-- Check for OS Update -------------------------------------------+
|  A newer version of the OS (6.4.0.74) is available.              |
|  You are currently running 6.3.0.119.                            |
|                                                                  |
|  [x] Install OS on my handheld                                   |
|  [x] Save a copy of the OS to: [ ...\TI-Nspire CX\Downloads ] [Browse]
|                                                                  |
|                                        [ Continue ] [ Close ]    |
+------------------------------------------------------------------+
```

(strings: `A newer version of the OS ({0}) is available. You are currently running {1}.`,
`Install OS on my handheld`, `Save a copy of the OS to:`, `Browse`, `Continue`, `Close`; mnemonics I, S, B, O, C.
Layout reconstructed from the strings; not seen live.)

- Continue: licence dialog `License Agreement`, `The license agreement applies to the following downloads:`,
  radios `I accept the terms of the license agreement.` / `I do not accept the terms of the license agreement.`,
  `Continue` / `Cancel`; then download progress `Downloading OS Update` / `Downloading the latest OS. Please wait...`
  / `Downloading...`; then `{0} saved to {1}.`; then the install sequence 5.3 if the box was ticked.
- Offline: `Connection Error` / `Cannot connect to the update web site. Check your Internet connection and try again.` / `Close`.
- Existing file: `File {0} already present. Do you wish to replace it?` Yes / No.

### 5.3 "Install OS" flow (from a file)

`[HH p.85-86]` `[str: pxconnect InstallOS.*, SendFile.*]`:

1. File chooser titled `Select Handheld OS File`, filter `Handheld OS File`, accept button `Install OS`, starting in
   the `Downloads` folder (`Documents\TI-Nspire CX\downloads`). The filter pre-selects the extension the selected
   handheld needs: CX `.tco`, CX CAS `.tcc`, CX II `.tco2`, CX II CAS `.tcc2`, CX II-T `.tct2` `[SS p.34-35]`.
2. Confirmation (Warning, Yes / No):
   `You are about to upgrade your Handheld/Lab Cradle operating system.` / `Any unsaved data will be lost.` /
   `Do you want to continue?` (the handheld guidebook drops "/Lab Cradle").
3. Progress dialog `Installing OS`: first `Copying OS file` with a progress bar; then heading `Installing OS...` and
   `IMPORTANT! Do not disconnect during OS installation.` (variant: `Currently installing handheld operating system.` /
   `Do not disconnect the handheld.`).
4. Information dialog, OK:
   `The OS file has been successfully transferred to the handheld.` /
   `The handheld will take a few moments to install the OS and restart.` /
   `If you wish, you can disconnect the handheld from the computer now.`
5. The handheld reboots, asks for language and font size, then shows the Welcome screen `[HH p.86]`.

Errors `[str: pxconnect Error.DeviceInstallOS.*, transfertool]`:

| Case              | Message                                                                                                                      |
|-------------------|------------------------------------------------------------------------------------------------------------------------------|
| Corrupt file      | `The operating system file is corrupt or invalid.\nPlease go to education.ti.com to get a new OS file.`                      |
| Wrong model       | `Wrong handheld type for the OS being sent.`                                                                                 |
| No space          | `The handheld storage space is not large enough for the OS update.\nPlease delete documents to free up an additional {0}KB.` |
| Battery           | `The handheld battery is low so an operating system cannot be installed at this time.`                                       |
| Busy              | `The handheld is busy and cannot install an operating system at this time.`                                                  |
| Downgrade         | `You cannot install a version of the OS that is older than the currently installed version.` (TI prefixes `[M7]`)            |
| Selection missing | `Please select a handheld/lab cradle.`                                                                                       |

Several handhelds at once (`OS Installation` dialog with `Add OS file`, `Install OS for all connected handhelds/lab cradles.`)
is Teacher Software only `[SS p.33-35]`.

### 5.4 Handheld-to-handheld messages (for reference)

On the handhelds themselves `[HH p.87-90]`: `You are receiving an OS Upgrade. Unsaved changes will be lost. Would you like to continue?`,
`Receiving OS. Do not unplug cable.`, `Installing OS <version>`, `OS <version> has been installed. Handheld will now restart.`,
`Install was corrupted. Handheld will reboot. You will need to retry OS upgrade.`

## 6. Backup and transfer tools

- Student Software has **none**. The Transfer Tool (Ctrl+Shift+T, send files/OS to many handhelds, "Delete all files
  and folders before transfer") is Teacher Software only `[SS p.10]`.
- The connectivity library contains Computer Link's `Backup` / `Restore` (`Select Backup File`, `Backing up {0} of {1}`,
  `Restore will replace your Documents folder.\nAny unsaved data will be lost.\nAre you sure you want to restore?`)
  but nothing in Student Software reaches it `[str: pxconnect Backup.*, Restore.*]`.
- The handheld guidebook's advice is manual: drag files to the computer before deleting or resetting storage
  `[HH p.78-82]`.

## 7. Preferences relevant to us

There is no single Preferences dialog; settings live under `File > Settings` and elsewhere `[live]`:

| Setting           | Where                                         | Dialog content                                                                                                                                                                                                                                                                                 |
|-------------------|-----------------------------------------------|------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| Language          | `File > Settings > Change Language...`        | `Choose a language`, combo `Choose language`, `Please restart the application for language changes to take effect.`, buttons `Quit Now` / `Quit Later` (and `Cancel`) `[SS p.6]` `[str: changeLocaleDialog.*]`                                                                                 |
| Handheld type     | `File > Settings > Handheld Type` ▸           | radio menu; confirmation offers `Cancel` / `Quit Now` `[SS p.3]`                                                                                                                                                                                                                               |
| Document settings | `File > Settings > Document Settings...`      | group `General Settings`: Display Digits `Float6`, Angle `Radian`, Exponential Format `Normal`, Real or Complex Format `Real`, Calculation Mode `Auto`, CAS Mode `On`, Vector Format `Rectangular`, Base `Decimal`, Unit System `SI`; buttons `Make Default`, `Restore`, `OK`, `Cancel` (`64`) |
| Keypad            | `File > Settings > Keypad Options...`         | `TI-SmartView Folder:` [path] `Browse...`; `Faceplate:` `Dark` / `Light` / `Outline`; OK / Cancel (`65`)                                                                                                                                                                                       |
| Preview           | `File > Settings > Preview Settings...`       | `Always open documents in:` radios `Handheld Preview`, `Computer Preview`, `● Document Default Setting` (`66`)                                                                                                                                                                                 |
| Page size         | `File > Settings > Page size Settings...`     | title `Default Page Size Settings`, `Create all new documents in:` `● Handheld page size` / `Computer page size` (`67`)                                                                                                                                                                        |
| Content filter    | `View > Filter by`                            | 2.2                                                                                                                                                                                                                                                                                            |
| Update check      | `Help > Check for Upgrades and Notifications` | checkbox `Automatically check for updates.` `[SS p.437]`                                                                                                                                                                                                                                       |
| Telemetry         | `Help > Product Improvements...`              | `Yes, I want to help` / `No thanks` `[SS p.439]`                                                                                                                                                                                                                                               |

Default folders: documents `Documents\TI-Nspire CX`, captures `...\Screen Captures`, OS images `...\downloads`,
libraries `...\MyLib`, `...\PyLib`, widgets `...\MyWidgets`, examples `...\examples`, images `...\images`.

## 8. Keyboard shortcuts

Relevant to the first phase (menus `[live]`, list `[SS p.7-10]`):

| Action                                                           | Shortcut                                                  |
|------------------------------------------------------------------|-----------------------------------------------------------|
| Open document                                                    | Ctrl+O                                                    |
| Close document                                                   | Ctrl+W                                                    |
| New document                                                     | Ctrl+N (guidebook only)                                   |
| Save                                                             | Ctrl+S                                                    |
| Print                                                            | Ctrl+P                                                    |
| Exit                                                             | Alt+F4                                                    |
| Cut / Copy / Paste                                               | Ctrl+X / Ctrl+C / Ctrl+V                                  |
| Undo / Redo                                                      | Ctrl+Z (Ctrl+Esc) / Ctrl+Y (Shift+Esc)                    |
| Rename (Content Explorer)                                        | F2                                                        |
| Delete                                                           | Delete                                                    |
| Select all (Content Explorer)                                    | Ctrl+A                                                    |
| Refresh (Content Explorer)                                       | F5                                                        |
| Capture Page                                                     | Ctrl+J                                                    |
| Online Help                                                      | F1                                                        |
| Handheld / Computer preview                                      | Alt+Shift+H / Alt+Shift+C                                 |
| Previous / next page                                             | Ctrl+Left / Ctrl+Right (guidebook: Ctrl+PgUp / Ctrl+PgDn) |
| Insert page / select application                                 | Ctrl+I / Ctrl+K                                           |
| Variables                                                        | Ctrl+L                                                    |
| Screen Capture window: save / close / delete / select all / copy | Ctrl+S / Ctrl+W / Delete / Ctrl+A / Ctrl+C                |
| Screen Capture window: previous / next / zoom                    | Left / Right / Ctrl+Plus, Ctrl+Minus                      |

The guidebook's full list (document editing, page sorter Ctrl+Up / Ctrl+6, matrix templates, app-specific keys,
handheld-emulator keys) is `[SS p.7-15]`.

## 9. About

`Help > About TI-Nspire™ CX CAS Student Software` (`68-about.png`) `[live]`: dialog without a title, ≈ 510 × 560 px.
Top: red line `Visit education.ti.com for the latest version.` (link). Centre: bold product name, red
`Version:6.3.0.119`. A scrolling bordered text box with copyright and third-party credits. A full-width red banner
with the TI logo. Bottom: link `Software Data Policy` left, `OK` right. No internet needed `[SS p.438]`.

## 10. Messages and dialog conventions

- Dialog titles: `Warning`, `Error`, `Information` `[str: Warning.Title ...]`.
- Buttons: `Yes`, `Yes to All`, `No`, `Cancel`, `OK`, `Close`, `Replace`, `Replace All`, `Skip`.
- Wording style: sentence case, full stops, "handheld" (never "calculator") in UI text, "OS" for operating system,
  "Connected Handhelds" capitalised as a pane name.

## 11. What the student software does not have

No device-info dialog (section 4), no backup, no live screen view, no folder tree (only the Look in chain),
no Type or Modified column in Content Explorer, no drag out of the program for handheld files.

## 12. Document editor and emulator

### 12.1 Documents

- A document (`.tns`) has up to 30 problems; each problem up to 50 pages; each page up to 4 applications in one
  of 8 layouts `[SS p.45-49]`. Page sizes: Handheld 320 × 217 px (fixed), Computer 640 × 434 px (minimum) `[SS p.36, p.41]`.
- The page frame mimics the handheld: dark title bar with a `1.1` tab between `◀ ▶`, the document name centred,
  angle mode (`RAD`), a battery icon and `×`; content below. An empty page reads `Press menu` and offers the
  numbered app list `1 Add Calculator`, `2 Add Graphs`, `3 Add Geometry`, `4 Add Lists & Spreadsheet`,
  `5 Add Data & Statistics`, `6 Add Notes`, `7 Add Vernier DataQuest™`, `8 Add Widget`, `9 Add Program Editor ▸`,
  `A Add Python ▸`, each with a coloured square icon (`01-startup.png`).
- `.tns` files are TI's encrypted container (they start with `*TIMLP`); editing needs a format and renderer we do not
  have. Transfer and capture do not.

### 12.2 Page Sorter

Tree of problems (`Problem 1`, expand/collapse box and triangle) with page thumbnails numbered in the corner;
drag to reorder, Cut/Copy/Paste/Delete/Rename via Edit menu; double-click a problem name collapses it `[SS p.18, p.47-51]`.

### 12.3 Applications

Calculator, Graphs (incl. 3D), Geometry, Lists & Spreadsheet, Data & Statistics, Notes, Vernier DataQuest™ (data
collection), Widgets, Program Editor (TI-Basic), Python (editor and shell). Each has its own menu in Document Tools
and a CAS-backed engine; all of it is TI's math software, far outside a transfer tool.

### 12.4 Keypad / TI-SmartView™ emulator

The Keypad tab shows a full CX II keypad image (faceplate Dark / Light / Outline from a ▾ button above it,
`44-toolbox-keypad.png`); clicks on keys drive the document in the work area, keys light up when pressed, the
touchpad area accepts clicks and drags `[SS p.19-21, p.430-435]`. In the student software only the keypad is shown;
the screen is the work area in Handheld preview, scale 100-200 % (default 150 %).

Keys on an empty Calculator entry line, observed with `drv-keypad-pass.sh` (6.3, 2026-12-05). `[id]` marks a
function known only from the key's id in TI's keypad image (`NSPIRE_KEY_<PLAIN>_<SHIFT>_<CTRL>`); nothing
visible happened on the entry line.

| Key       | Plain                                                                             | shift                                  | ctrl                                                                          |
|-----------|-----------------------------------------------------------------------------------|----------------------------------------|-------------------------------------------------------------------------------|
| `esc`     | Escape                                                                            | Redo `[id]`                            | Undo                                                                          |
| `tab`     | next field                                                                        | previous field `[id]`                  | next application on the page `[id]`                                           |
| `var`     | Variables popup                                                                   |                                        | `Ans→`                                                                        |
| `del`     | Backspace                                                                         |                                        | clear the line, also a one-line note                                          |
| `doc`     | Documents popup                                                                   |                                        | insert a page `[id]`                                                          |
| `menu`    | application menu popup                                                            |                                        | context menu popup                                                            |
| `◀` `▶`   | move                                                                              | select `[id]`                          | previous / next page `[id]`                                                   |
| `▲` `▼`   | move, select history                                                              | select `[id]`                          | `▲` page sorter inside the screen; `▼` back from it to the page, else nothing |
| `=`       | `Ans=`                                                                            |                                        | relations popup `>` `<` `≠` `≥` `≤`                                           |
| `trig`    | popup of the 12 trig functions                                                    |                                        | an in-page window of TI's hints                                               |
| `7 9 1 3` | digit                                                                             |                                        | Home, Page Up, End, Page Down `[id]`                                          |
| `4` `6`   | digit                                                                             |                                        | group / ungroup pages `[id]`                                                  |
| `⊞`       | Math Templates popup                                                              |                                        | `:=`                                                                          |
| `catalog` | Catalog popup                                                                     |                                        | symbols popup                                                                 |
| `^`       | `Ans^()`, caret in the exponent                                                   |                                        | nth root template                                                             |
| `x²`      | `Ans^(2)`, caret after the 2                                                      |                                        | square root template                                                          |
| `×`       | `Ans*`                                                                            |                                        | `""` in the Calculator, `"` in Notes text                                     |
| `÷`       | `Ans/`: a plain slash, no fraction                                                | `\`                                    | fraction template                                                             |
| `eˣ`      | U+F03F and an exponent                                                            |                                        | `ln()`                                                                        |
| `10ˣ`     | `10^()`                                                                           |                                        | `log()`                                                                       |
| `+` `−`   | `Ans+`, `Ans-`                                                                    | `∫(,)`, the derivative                 | nothing (the handheld's contrast)                                             |
| `(` `)`   | `()`                                                                              |                                        | `[]`, `{}`                                                                    |
| `(−)`     | `−` (U+2212)                                                                      |                                        | `Ans`                                                                         |
| `enter`   | evaluate                                                                          | `[id]`                                 | approximate; `approx(` in Notes text                                          |
| `EE`      | U+F000                                                                            |                                        | `[id]`                                                                        |
| letters   | lower case                                                                        | upper case                             | the Ctrl+letter shortcut `[id]`                                               |
| `↵`       | nothing in the Calculator, also on `12`; a new row in a matrix; new line in Notes | a new column in a matrix, else nothing |                                                                               |
| `space`   | space                                                                             |                                        | `_`                                                                           |
| `⚑`       | nothing                                                                           |                                        | template palette `[id]`                                                       |
| `on`      | home screen; again: back to the page                                              | nothing (`[id]` page bar)              | nothing (`[id]` off)                                                          |
| `scratch` | Scratchpad; again: its other page                                                 |                                        | save `[id]`                                                                   |
| `●`       | click                                                                             |                                        | nothing on a Calculator (`[id]` grab)                                         |
| `.`       | decimal point                                                                     |                                        | nothing without a running collection (`[id]` data sample trigger)             |

The popups are grids the keypad drives: arrows move, `enter` takes, `esc` closes. `trig` is 6 × 2 (`sin(` …
`cot(`, then the `⁻¹` forms), `π▸` holds π, e, ∞, i, θ, °, ʳ, ᵍ and ′, `?!▸` 11 punctuation marks, and
`ctrl catalog` 55 symbols in 11 columns. Menus (`menu`, `ctrl menu`, `doc`) take an item's number or letter.

Nspire Desktop draws its own keypad (no TI faceplate) and replays each key on the field with the keyboard.
`ctrl trig` opens the app's own guide. The keys that do nothing in TI's software do nothing here either: `ctrl +`,
`ctrl −`, `ctrl .`, `ctrl ●`, `shift on`, `ctrl on` and `⚑`.

#### 12.4.1 Home screen, page sorter and Scratchpad

Observed 2026-12-21 in 6.3 **[TI]**, with the keypad's keys on a Calculator page. All three take the place of the page
in the work area; the toolbox, the menus and the document's tab stay as they are.

- **Home screen** (`on`): under `Scratchpad` the items `A Calculate` and `B Graph`; under `Documents` the items `1 New`,
  `2 Browse`, `3 Recent...` (grey without a recent document), `4 Current` and `5 Settings...`. Seven application icons
  stand below: Calculator, Graphs, Geometry, Lists & Spreadsheet, Data & Statistics, Notes, Vernier DataQuest.
- **Page sorter** (`ctrl ▲`): the document's name with `*` when it has changes, then each problem as a heading that
  folds, with a picture of each of its pages and their number.
- **Scratchpad** (`scratch`): a Calculator page and a Graphs page outside the document, with a tab for each and an X
  that closes it. `scratch` changes between the two. The contents stay when the X closes it. `on`, `scratch` and
  `ctrl ▲` do nothing in the Computer view.
- **Scratchpad menus.** The `Calculate` menu has the Calculator's items 1 to 8, without `9 Functions & Programs`.
  `ctrl scratch` (`save`) opens the dialog `Save to Document...`: `Select Scratchpad contents to save to a document:`
  with the check boxes `Calculate` and `Graph` (both checked), then `Save to:` with `New Document` and
  `Current Document` (chosen while a document is open); buttons `Save`, `Cancel`. The `Graph` menu has the items
  `1 Actions` to `7 Table` and `8 Settings...`, without `Geometry`. In the `doc` menu `4 Insert` is grey, and two items
  stand at the end: `A Save to Document...` and `B Clear Scratchpad`. The second empties the page at once, without a
  question. A variable of the open document is not defined in the Scratchpad.
- **Save to Document** with `Current Document`: the pages become a new problem at the end of the document (`2.1`
  Calculate, `2.2` Graph). The document shows at `2.2`, the page the Scratchpad was on; ours shows `2.1`. The Scratchpad
  keeps its contents. Not observed: what `New Document` leaves.

Nspire Desktop shows the home screen and the page sorter as keypad popups over the page. The keypad's arrows, `enter`,
`esc` and TI's keys drive them. An application of the home screen goes on a page of the document shown last. The Scratchpad
is a document tab of its own with the two pages `Calculate` and `Graph`. It never asks to be saved, and closing its tab
keeps its contents until the app ends. File ▸ Save opens `Save to Document`. It copies the pages chosen to a new document,
or to the document shown last as a new problem, so no variable of that document changes. The keypad's `doc` menu has both
Scratchpad items while the Scratchpad shows. Undo takes `Clear Scratchpad` back.

A realistic later phase for us: a "Handheld view" pane that mirrors the real handheld's screen by repeated
screenshots, with an on-screen keypad that sends key presses (the protocol has a key-press service, 0x4042, see
the driver's `docs/protocol.md` §11). That gives the SmartView workflow without a document engine.

### 12.5 Utilities, formatting toolbar, Document Preview

Utilities is an accordion: `Math Templates` (grid, `Double-click on icon to insert item`, checkbox `Wizards On`),
`Symbols`, `Catalog`, `Math Operators`, `Unit Conversions`, `Libraries` (`45`). The formatting toolbar (app menu,
fill/line/text colour, font, size, A+/A−, B I U, superscript, subscript, strike) sits above the work area and
collapses with `▲`. Document Preview switches Handheld/Computer rendering without changing the page size.

### 12.6 How the editor sections were observed

Sections 12.6-12.14 were written on 2026-11-28 from 6.3.0.119 itself and from its resource files, for the
editor of Nspire Desktop. Tags:

| Tag                  | Source                                                                                                                                                                                                                                                                                                                                                                                                 |
|----------------------|--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| **[TI]**             | seen in the running program (private 1600 × 1000 display, Handheld page size, default document settings); inserted text read back through the clipboard (Ctrl+A, Ctrl+C after typing a marker at the caret); saved forms decoded from documents TI saved                                                                                                                                               |
| `[str: phoenix/APP]` | the native string tables `res/res.zip` → `phoenix/<app>/locales/en/strings.res` (`scpd` Calculator, `ntpd` Notes, `pyed` Python, `ctlg` Catalog, `math` inserted names, `mwiz` math wizards, `syst` system). Format: u32 string count, u32 byte total, then per string a u32 byte length and UTF-8 bytes. The Catalog indexes `ctlg/locales/en/{all,math,units,2dtemplates}.res` are described in 12.8 |

- The applications (everything inside the page) take their strings from the `en` tables: US spelling,
  `Greatest Common Divisor`. The Java frame around them follows `locale.properties`, which is `locale=en`,
  `country=GB` on this install, so the Utilities bars read `Maths Templates`, `Catalogue`, `Maths Operators`
  **[TI]**; the US strings (`docfw.jar` → `strings.properties`) say `Math Templates`, `Catalog`,
  `Math Operators`. This document gives the US strings. `phoenix/*/locales/en_GB` has the British variants
  (`Highest Common Factor`, `Maths Box`, `Programme`).
- Private Use Area characters are written `{U+F008}`. TI draws them with its own fonts. From the Catalog
  `[str: phoenix/ctlg]`: U+F008 is the derivative d, U+F001 the radian mark, U+F040 the gradian mark, U+F021
  the statistics F (as in `F Pdf`), U+F042 a number the user fills in (the template name `{U+F042}th root`).
  U+F002 is what `Transpose` inserts **[TI]**, U+F000 the EE mark (`tns-format.md` §7.13).
- In inserted text `▮` marks where the caret is left; `⏎` is a line break.

### 12.7 Application menus

**Common to every application [TI].** The wrench button `▾` at the left end of the format bar opens the menu of
the application that has the focus; the Document Tools tab (12.5) shows the same tree as an expandable list headed
by the application name (`Calculator`, with a collapse chevron). Menu items read `N:Label`: digits `1`-`9`, then
`A`, `B`, … in capitals. Top-level items have a 16 px icon, submenu items none; a submenu has `▸`. Pressing the
item's digit or letter selects it. A submenu opens with its first item selected, and Up on the first item wraps
to the last. In TI's Swing menus a key that no item of the open submenu has acts on the parent menu's item with
that key; do not copy that. Items ending in `...` open a dialog drawn inside the page in the handheld style
(title in bold, labelled fields, `OK` and `Cancel`), not a separate window; Escape closes it.

**Context menu [TI].** A handheld-style numbered menu drawn in the page. In the Calculator, right-click in the
history area or on the entry line, with text in the entry line and an empty history: `1 Math Actions ▸`,
`2 Clear History`, `3 Cut`, `4 Copy`, `5 Paste`, `6 Delete`, `7 Select Variable ▸`, `8 Symbols...`,
`9 Math Templates...`, with a separator after `Clear History`; `Clear History`, `Cut`, `Copy` and `Delete`
greyed. The keyboard's Menu key, pressed with an empty entry line, gave the same list without `Math Actions`,
from `1 Clear History` to `8 Math Templates...`; which of the two differences removes `Math Actions` was not
separated.

### 12.8 Calculator menu

The whole tree below was walked key by key on an empty Calculator **[TI]**. A leaf shows what it put in the
entry line, with the caret as `▮`; `(dialog)` opens an in-page dialog; `(action, inserts nothing)` runs at once.
Labels are exact; the `...` of dialog items is three full stops.

What the insertions have in common **[TI]**:

- Functions come with both parentheses and the caret between them (`factor(▮)`); commands end in a space
  (`Define ▮`, `DelVar ▮`, `SortA ▮`).
- A postfix operator on an empty entry line is preceded by `Ans` (`Ans▶Decimal▮`, `Ans!▮`, `Ans▶ln▮`).
- Templates are 2D: the linear text below is what Ctrl+C copies, with empty fields. The caret starts in the field
  TI asks for first, which is not the first argument: the variable of the derivative (`{U+F008}(,▮)`, drawn
  d/d▮(□)), of the limit and of sum and product, and the lower limit of the integral.
- `Approximate to Fraction` brings its default tolerance: `Ans▶approxFraction(5.{U+F000}−14)▮`.
- With the entry line's text selected, a function item wraps the selection: `Zeros` on a selected `Q` gave
  `zeros(Q)`, all of it selected. Ctrl+A, Delete on `factor(Q)` left `Q` (Delete removes the function and keeps
  its argument); a second Ctrl+A, Delete emptied the line.
- `Recall Definition` with no variables opens a small list at the caret holding a grey `<none>`.
- `Clear a-z...` opens the in-page dialog `Clear a-z` with the text `Clear 1-character variables a-z?` and the
  buttons `OK` (default, blue) and `Cancel`.
- `Derivative at a Point...` opens `Derivative at a Point` with `Variable:` (preset `x`, selected), `Value:`,
  `Derivative:` (a choice showing `1st Derivative`, with `▸`), `OK`, `Cancel`.

- `1:Actions`
  - `1:Define` → `Define ▮`
  - `2:Recall Definition` (a list of the defined names at the caret; a grey `<none>` when there are none)
  - `3:Delete Variable` → `DelVar ▮`
  - `4:Clear a-z...` (dialog)
  - `5:Clear History` (action, inserts nothing)
  - `6:Insert Comment` → `©▮`
  - `7:Library`
    - `1:Refresh Libraries` (action, inserts nothing)
    - `2:Insert "\" character` → `\▮`
    - `3:Create Library Shortcut` → `libShortcut(▮)`
    - `4:Define LibPriv` → `Define LibPriv ▮`
    - `5:Define LibPub (Show in Catalog)` → `Define LibPub ▮`
  - `8:Lock`
    - `1:Lock Variable` → `Lock ▮`
    - `2:Unlock Variable` → `Unlock ▮`
    - `3:Get Lock Info` → `getLockInfo(▮)`
- `2:Number`
  - `1:Convert to Decimal` → `Ans▶Decimal▮`
  - `2:Approximate to Fraction` → `Ans▶approxFraction(5.{U+F000}−14)▮`
  - `3:Factor` → `factor(▮)`
  - `4:Least Common Multiple` → `lcm(▮)`
  - `5:Greatest Common Divisor` → `gcd(▮)`
  - `6:Remainder` → `remain(▮)`
  - `7:Fraction Tools`
    - `1:Proper Fraction` → `propFrac(▮)`
    - `2:Get Numerator` → `getNum(▮)`
    - `3:Get Denominator` → `getDenom(▮)`
    - `4:Common Denominator` → `comDenom(▮)`
  - `8:Number Tools`
    - `1:Round` → `round(▮)`
    - `2:Integer Part` → `iPart(▮)`
    - `3:Fractional Part` → `fPart(▮)`
    - `4:Sign` → `sign(▮)`
    - `5:Mod` → `mod(▮)`
    - `6:Floor` → `floor(▮)`
    - `7:Ceiling` → `ceiling(▮)`
  - `9:Complex Number Tools`
    - `1:Complex Conjugate` → `conj(▮)`
    - `2:Real Part` → `real(▮)`
    - `3:Imaginary Part` → `imag(▮)`
    - `4:Polar Angle` → `angle(▮)`
    - `5:Magnitude` → `abs(▮)`
    - `6:Convert to Polar` → `Ans▶Polar▮`
    - `7:Convert to Rectangular` → `Ans▶Rect▮`
- `3:Algebra`
  - `1:Solve` → `solve(▮)`
  - `2:Factor` → `factor(▮)`
  - `3:Expand` → `expand(▮)`
  - `4:Zeros` → `zeros(▮)`
  - `5:Complete the Square` → `completeSquare(▮)`
  - `6:Numerical Solve` → `nSolve(▮)`
  - `7:Solve System of Equations`
    - `1:Solve System of Equations...` (dialog)
    - `2:Solve System of Linear Equations...` (dialog)
  - `8:Polynomial Tools`
    - `1:Find Roots of Polynomial...` (dialog)
    - `2:Real Roots of Polynomial` → `polyRoots(▮)`
    - `3:Complex Roots of Polynomial` → `cPolyRoots(▮)`
    - `4:Remainder of Polynomial` → `polyRemainder(▮)`
    - `5:Quotient of Polynomial` → `polyQuotient(▮)`
    - `6:Greatest Common Divisor` → `polyGcd(▮)`
    - `7:Coefficients of Polynomial` → `polyCoeffs(▮)`
    - `8:Degree of Polynomial` → `polyDegree(▮)`
  - `9:Fraction Tools`
    - `1:Proper Fraction` → `propFrac(▮)`
    - `2:Get Numerator` → `getNum(▮)`
    - `3:Get Denominator` → `getDenom(▮)`
    - `4:Common Denominator` → `comDenom(▮)`
  - `A:Convert Expression`
    - `1:Convert to ln` → `Ans▶ln▮`
    - `2:Convert to logbase` → `Ans▶logbase(▮)`
    - `3:Convert to exp` → `Ans▶exp▮`
    - `4:Convert to sin` → `Ans▶sin▮`
    - `5:Convert to cos` → `Ans▶cos▮`
  - `B:Trigonometry`
    - `1:Expand` → `tExpand(▮)`
    - `2:Collect` → `tCollect(▮)`
  - `C:Complex`
    - `1:Solve` → `cSolve(▮)`
    - `2:Factor` → `cFactor(▮)`
    - `3:Zeros` → `cZeros(▮)`
  - `D:Extract`
    - `1:Left` → `left(▮)`
    - `2:Right` → `right(▮)`
- `4:Calculus`
  - `1:Derivative` → `{U+F008}(,▮)`
  - `2:Derivative at a Point...` (dialog)
  - `3:Integral` → `∫(,,▮,)`
  - `4:Limit` → `lim(,▮,)`
  - `5:Sum` → `∑(,▮,,)`
  - `6:Product` → `∏(,▮,,)`
  - `7:Function Minimum` → `fMin(▮)`
  - `8:Function Maximum` → `fMax(▮)`
  - `9:Tangent Line` → `tangentLine(▮)`
  - `A:Normal Line` → `normalLine(▮)`
  - `B:Arc Length` → `arcLen(▮)`
  - `C:Series`
    - `1:Taylor Polynomial` → `taylor(▮)`
    - `2:Generalized Series` → `series(▮)`
    - `3:Dominant Term` → `dominantTerm(▮)`
  - `D:Differential Equation Solver...` (dialog)
  - `E:Implicit Differentiation` → `impDif(▮)`
  - `F:Numerical Calculations`
    - `1:Numerical Derivative at a Point` → `nDerivative(▮)`
    - `2:Central Difference Quotient with Step` → `centralDiff(▮)`
    - `3:Numerical Integral` → `nInt(▮)`
    - `4:Numerical Function Minimum` → `nfMin(▮)`
    - `5:Numerical Function Maximum` → `nfMax(▮)`
- `5:Probability`
  - `1:Factorial (!)` → `Ans!▮`
  - `2:Permutations` → `nPr(▮)`
  - `3:Combinations` → `nCr(▮)`
  - `4:Random`
    - `1:Number` → `rand(▮)`
    - `2:Integer` → `randInt(▮)`
    - `3:Binomial` → `randBin(▮)`
    - `4:Normal` → `randNorm(▮)`
    - `5:Sample` → `randSamp(▮)`
    - `6:Seed` → `RandSeed ▮`
  - `5:Distributions`
    - `1:Normal Pdf...` (dialog)
    - `2:Normal Cdf...` (dialog)
    - `3:Inverse Normal...` (dialog)
    - `4:t Pdf...` (dialog)
    - `5:t Cdf...` (dialog)
    - `6:Inverse t...` (dialog)
    - `7:χ² Pdf...` (dialog)
    - `8:χ² Cdf...` (dialog)
    - `9:Inverse χ²...` (dialog)
    - `A:Binomial Pdf...` (dialog)
    - `B:Binomial Cdf...` (dialog)
    - `C:Inverse Binomial...` (dialog)
    - `D:Inverse Binomial N...` (dialog)
    - `E:{U+F021} Pdf...` (dialog)
    - `F:{U+F021} Cdf...` (dialog)
    - `G:Inverse {U+F021}...` (dialog)
    - `H:Geometric Pdf...` (dialog)
    - `I:Geometric Cdf...` (dialog)
    - `J:Poisson Pdf...` (dialog)
    - `K:Poisson Cdf...` (dialog)
- `6:Statistics`
  - `1:Stat Calculations`
    - `1:One-Variable Statistics...` (dialog)
    - `2:Two-Variable Statistics...` (dialog)
    - `3:Linear Regression (mx+b)...` (dialog)
    - `4:Linear Regression (a+bx)...` (dialog)
    - `5:Median-Median Line...` (dialog)
    - `6:Quadratic Regression...` (dialog)
    - `7:Cubic Regression...` (dialog)
    - `8:Quartic Regression...` (dialog)
    - `9:Power Regression...` (dialog)
    - `A:Exponential Regression...` (dialog)
    - `B:Logarithmic Regression...` (dialog)
    - `C:Sinusoidal Regression...` (dialog)
    - `D:Logistic Regression (d=0)...` (dialog)
    - `E:Logistic Regression (d≠0)...` (dialog)
    - `F:Multiple Linear Regression...` (dialog)
    - `G:Correlation Matrix` → `corrMat(▮)`
  - `2:Stat Results` → `Stat.results▮`
  - `3:List Math`
    - `1:Minimum` → `min(▮)`
    - `2:Maximum` → `max(▮)`
    - `3:Mean` → `mean(▮)`
    - `4:Median` → `median(▮)`
    - `5:Sum of Elements` → `sum(▮)`
    - `6:Product of Elements` → `product(▮)`
    - `7:Sample Standard Deviation` → `stDevSamp(▮)`
    - `8:Sample Variance` → `varSamp(▮)`
    - `9:Population Standard Deviation` → `stDevPop(▮)`
    - `A:Population Variance` → `varPop(▮)`
  - `4:List Operations`
    - `1:Sort Ascending` → `SortA ▮`
    - `2:Sort Descending` → `SortD ▮`
    - `3:Cumulative Sum List` → `cumulativeSum(▮)`
    - `4:Fill` → `Fill ▮`
    - `5:Sequence` → `seq(▮)`
    - `6:Difference List` → `ΔList(▮)`
    - `7:Augment` → `augment(▮)`
    - `8:Convert List to Matrix` → `list▶mat(▮)`
    - `9:Convert Matrix to List` → `mat▶list(▮)`
    - `A:Left` → `left(▮)`
    - `B:Mid` → `mid(▮)`
    - `C:Right` → `right(▮)`
  - `5:Distributions`
    - `1:Normal Pdf...` (dialog)
    - `2:Normal Cdf...` (dialog)
    - `3:Inverse Normal...` (dialog)
    - `4:t Pdf...` (dialog)
    - `5:t Cdf...` (dialog)
    - `6:Inverse t...` (dialog)
    - `7:χ² Pdf...` (dialog)
    - `8:χ² Cdf...` (dialog)
    - `9:Inverse χ²...` (dialog)
    - `A:Binomial Pdf...` (dialog)
    - `B:Binomial Cdf...` (dialog)
    - `C:Inverse Binomial...` (dialog)
    - `D:Inverse Binomial N...` (dialog)
    - `E:{U+F021} Pdf...` (dialog)
    - `F:{U+F021} Cdf...` (dialog)
    - `G:Inverse {U+F021}...` (dialog)
    - `H:Geometric Pdf...` (dialog)
    - `I:Geometric Cdf...` (dialog)
    - `J:Poisson Pdf...` (dialog)
    - `K:Poisson Cdf...` (dialog)
  - `6:Confidence Intervals`
    - `1:z Interval...` (dialog)
    - `2:t Interval...` (dialog)
    - `3:2-Sample z Interval...` (dialog)
    - `4:2-Sample t Interval...` (dialog)
    - `5:1-Prop z Interval...` (dialog)
    - `6:2-Prop z Interval...` (dialog)
    - `7:Linear Reg t Intervals...` (dialog)
    - `8:Multiple Reg Intervals...` (dialog)
  - `7:Stat Tests`
    - `1:z Test...` (dialog)
    - `2:t Test...` (dialog)
    - `3:2-Sample z Test...` (dialog)
    - `4:2-Sample t Test...` (dialog)
    - `5:1-Prop z Test...` (dialog)
    - `6:2-Prop z Test...` (dialog)
    - `7:χ² GOF...` (dialog)
    - `8:χ² 2-way Test...` (dialog)
    - `9:2-Sample {U+F021} Test...` (dialog)
    - `A:Linear Reg t Test...` (dialog)
    - `B:Multiple Reg Tests...` (dialog)
    - `C:ANOVA...` (dialog)
    - `D:ANOVA 2-Way...` (dialog)
- `7:Matrix & Vector`
  - `1:Create`
    - `1:Matrix...` (dialog)
    - `2:Zero Matrix` → `newMat(▮)`
    - `3:Identity` → `identity(▮)`
    - `4:Diagonal` → `diag(▮)`
    - `5:Random Matrix` → `randMat(▮)`
    - `6:Fill` → `Fill ▮`
    - `7:Submatrix` → `subMat(▮)`
    - `8:Augment` → `augment(▮)`
    - `9:Column Augment` → `colAugment(▮)`
    - `A:Construct Matrix` → `constructMat(▮)`
  - `2:Transpose` → `Ans{U+F002}▮`
  - `3:Determinant` → `det(▮)`
  - `4:Row-Echelon Form` → `ref(▮)`
  - `5:Reduced Row-Echelon Form` → `rref(▮)`
  - `6:Simultaneous` → `simult(▮)`
  - `7:Norms`
    - `1:Norm` → `norm(▮)`
    - `2:Row` → `rowNorm(▮)`
    - `3:Column` → `colNorm(▮)`
  - `8:Dimensions`
    - `1:Matrix` → `dim(▮)`
    - `2:Row` → `rowDim(▮)`
    - `3:Column` → `colDim(▮)`
  - `9:Row Operations`
    - `1:Swap Rows` → `rowSwap(▮)`
    - `2:Row Add` → `rowAdd(▮)`
    - `3:Multiply Row` → `mRow(▮)`
    - `4:Multiply Row & Add` → `mRowAdd(▮)`
  - `A:Element Operations`
    - `1:Dot Add` → `Ans.+▮`
    - `2:Dot Subtract` → `Ans.-▮`
    - `3:Dot Multiply` → `Ans.*▮`
    - `4:Dot Divide` → `Ans./▮`
    - `5:Dot Power` → `Ans.^▮`
  - `B:Advanced`
    - `1:Trace` → `trace(▮)`
    - `2:LU Decomposition` → `LU ▮`
    - `3:QR Decomposition` → `QR ▮`
    - `4:Eigenvalues` → `eigVl(▮)`
    - `5:Eigenvectors` → `eigVc(▮)`
    - `6:Characteristic Polynomial` → `charPoly(▮)`
  - `C:Vector`
    - `1:Unit Vector` → `unitV(▮)`
    - `2:Cross Product` → `crossP(▮)`
    - `3:Dot Product` → `dotP(▮)`
    - `4:Convert to Polar` → `Ans▶Polar▮`
    - `5:Convert to Rectangular` → `Ans▶Rect▮`
    - `6:Convert to Cylindrical` → `Ans▶Cylind▮`
    - `7:Convert to Spherical` → `Ans▶Sphere▮`
- `8:Finance`
  - `1:Finance Solver...` (dialog)
  - `2:TVM Functions`
    - `1:Number of Periods` → `tvmN(▮)`
    - `2:Interest Rate per Year` → `tvmI(▮)`
    - `3:Present Value` → `tvmPV(▮)`
    - `4:Payment Amount` → `tvmPmt(▮)`
    - `5:Future Value` → `tvmFV(▮)`
  - `3:Amortization`
    - `1:Amortization Table` → `amortTbl(▮)`
    - `2:Balance` → `bal(▮)`
    - `3:Interest Paid` → `ΣInt(▮)`
    - `4:Principal Paid` → `ΣPrn(▮)`
  - `4:Cash Flows`
    - `1:Net Present Value` → `npv(▮)`
    - `2:Internal Rate of Return` → `irr(▮)`
    - `3:Modified Internal Rate of Return` → `mirr(▮)`
  - `5:Interest Conversion`
    - `1:Nominal Interest Rate` → `nom(▮)`
    - `2:Effective Interest Rate` → `eff(▮)`
  - `6:Days between Dates`
    - `1:Month Day Format` → `dbd_MDY({▮},{})`
    - `2:Day Month Format` → `dbd_DMY({▮},{})`
- `9:Functions & Programs`
  - `1:Program Editor`
    - `1:New...` (dialog)
    - `2:Open...` (dialog)
    - `3:Import...` (dialog)
    - `4:View...` (dialog)
  - `2:Func...EndFunc` → `Func⏎:  ▮⏎:EndFunc`
  - `3:Prgm...EndPrgm` → `Prgm⏎:  ▮⏎:EndPrgm`
  - `4:Local` → `Local ▮`
  - `5:Control`
    - `1:If` → `If ▮`
    - `2:If...Then...EndIf` → `If ▮ Then::EndIf`
    - `3:If...Then...Else...EndIf` → `If ▮ Then::Else::EndIf`
    - `4:ElseIf...Then` → `ElseIf ▮ Then:`
    - `5:For...EndFor` → `For ▮,,::EndFor`
    - `6:While...EndWhile` → `While ▮::EndWhile`
    - `7:Loop...EndLoop` → `Loop:▮:EndLoop`
    - `8:Try...Else...EndTry` → `Try:▮:Else::EndTry`
    - `9:ClrErr` → `ClrErr▮`
    - `A:PassErr` → `PassErr▮`
    - `B:errCode` → `errCode▮`
    - `C:warnCodes` → `warnCodes(▮)`
    - `D:Wait` → `Wait ▮`
  - `6:Transfer`
    - `1:Return` → `Return ▮`
    - `2:Cycle` → `Cycle▮`
    - `3:Exit` → `Exit▮`
    - `4:Lbl` → `Lbl ▮`
    - `5:GoTo Lbl` → `Goto ▮`
    - `6:Stop` → `Stop▮`
  - `7:I/O`
    - `1:Disp` → `Disp ▮`
    - `2:DispAt` → `DispAt ▮`
    - `3:Request` → `Request ▮`
    - `4:RequestStr` → `RequestStr ▮`
    - `5:Text` → `Text ▮`
    - `6:getKey` → `getKey(▮)`
    - `7:Get` → `Get ▮`
    - `8:GetStr` → `GetStr ▮`
    - `9:Send` → `Send ▮`
    - `A:RefreshProbeVars` → `RefreshProbeVars ▮`
  - `8:Mode`
    - `1:Display Digits`: `1:Float`, `2:Float1` … `D:Float12`, `E:Fix0` … `Q:Fix12` (26 items)
    - `2:Angle`: `1:Radian`, `2:Degree`, `3:Gradian`
    - `3:Exponential Format`: `1:Normal`, `2:Scientific`, `3:Engineering`
    - `4:Real or Complex`: `1:Real`, `2:Rectangular`, `3:Polar`
    - `5:Auto or Approx`: `1:Auto`, `2:Approximate`, `3:Exact`
    - `6:Vector Format`: `1:Rectangular`, `2:Cylindrical`, `3:Spherical`
    - `7:Base`: `1:Decimal`, `2:Hex`, `3:Binary`
    - `8:Unit System`: `1:SI`, `2:Eng/US`
    - Each item of submenus 1-8 inserts `setMode(m,v)▮`, m being the submenu's number and v the item's
      position: seen `setMode(1,1)▮` (Float), `setMode(1,2)▮` (Float1), `setMode(1,15)▮` (Fix1),
      `setMode(1,26)▮` (Fix12), `setMode(2,1)▮` to `setMode(2,3)▮`, `setMode(4,3)▮` (Polar), `setMode(8,2)▮`
      (Eng/US). Labels of 3-8 `[str: phoenix/scpd]`. `Exact` alone breaks the rule: TI's program has `setMode(5,4)`
      for it, which its own engine refuses (`Domain error`). The app inserts `setMode(5,3)`.
    - `9:Get Mode` → `getMode(▮)`
    - `A:Get Language Info` → `getLangInfo()▮`
    - `B:Get Platform Info` → `getPlatform(▮)`
  - `9:Add New Line` (action, inserts nothing)

#### 12.8.1 The history

Observed 2026-12-21 in 6.3 **[TI]** (1500 × 950 window, Handheld page size).

- **Place of a result.** A result stands at the right end of its entry's line. When the two do not fit in one line,
  the result goes under the entry, still at the right end (`1+2+…+28`, then `406`).
- **Wider than the page.** An entry or a result wider than the page shows its beginning and a black `▶` at its right
  end. The rest is cut, not wrapped (`expand((a+b)^12)`, `2^400`). The entry line does the same while an entry is
  typed: its end shows, with a black `◀` at the left end.
- **Selection.** `▲` from the entry line selects the newest result, then its entry, then the result before. The
  selection covers the item, or the page's width when the item is wider. The empty entry line then shows a dashed
  field.
- **Caret.** `▶` on a selected item puts the caret at the item's end, and a wide item scrolls there: `◀` at its left
  end, no `▶`. The item stays scrolled after the caret leaves it. `End` in an item goes to the entry line.
- **Mouse.** A click puts the caret in the item, a triple click selects all of it. A drag selects a part of it; a drag
  that leaves a template takes the whole template.
- **Keys.** With an item selected, `Home` selects the oldest one. `Enter` copies what is selected to the entry line, a
  whole item or a part of it. `Esc` goes back to the entry line.
- **Look.** Names of variables are italic, functions and `Ans` upright, `*` shows as `·`; the entry line does the same.

Nspire Desktop does all of this. `Enter` with only the caret in an item copies the whole item. The page shows its whole
history; only the rows near the visible part have widgets, so a history of 50 000 entries opens at once.

**Locked variables [TI].** The document stores a lock, also one that a program sets. A change to a locked variable gives
`Variable is locked.`. `DelVar` with several names or a group, and `ClearAZ`, give the same error, but delete all that
is not locked. `ClearAZ` takes the names `a` to `z`, functions and programs too, and no other letter. `Lock` and
`UnLock` of a name that is not defined answer `Done`; with `stat.` or `tvm.` they give `System variable cannot be
locked.`. `Lock` ends the Undo history, `UnLock` does not.

### 12.9 Catalog

The handheld's Catalog has numbered tabs; the desktop shows the same lists as separate bars of the Utilities
accordion (12.5). The data is in `docs/catalog.tsv` (columns `tab`, `category`, `name`, `insert`, `wizard`,
`syntax`; one row per entry; a line break inside a field is written as the two characters `\n`; U+2009 thin
spaces and Private Use Area characters are kept byte for byte).

| `tab` in the TSV | Handheld tab `[str: phoenix/ctlg]` | Desktop bar (US / this install) **[TI]** | Rows | Index file        |
|------------------|------------------------------------|------------------------------------------|------|-------------------|
| `All`            | `All`                              | `Catalog` / `Catalogue`                  | 443  | `all.res`         |
| `Math`           | `Math`                             | `Math Operators` / `Maths Operators`     | 447  | `math.res`        |
| `Units`          | `Units`                            | `Unit Conversions`                       | 156  | `units.res`       |
| `2D`             | `2D`                               | `Math Templates` / `Maths Templates`     | 28   | `2dtemplates.res` |
| (none)           | `Symbols`                          | `Symbols`                                | —    | not in the files  |
| (none)           | `Libs`                             | `Libraries`                              | —    | the libraries     |

**Desktop Catalog bar [TI]:** a white strip on top reading `Double-click on icon to insert item`, then one
alphabetical list without tabs or categories: `abs(`, `amortTbl(`, `and`, `angle(`, `ANOVA`, `ANOVA2way`, `Ans`,
`approx(`, `▶approxFraction(`, `approxRational(`, `arccos(`, … Entries with a wizard (`wizard` = 1, 71 of 443)
carry a small magic-wand icon left of the name. Below the list a checkbox `Wizards On` (unchecked by default).
The list is sorted case-insensitively, ignoring a leading `▶`; operators and symbols (`→`, `:=`, `_`, `▶`, `°`,
…, `⇔`, `^−1`) come last. The list shows `name`, the inserted text minus a trailing space (`ANOVA` inserts
`ANOVA `), or its own label where TI has one (`and` for `and`, `solve( system` for `solve(`).

**Index format `[str: phoenix/ctlg]`:** u16 entry count, u16 0, 25 u16 indexes of the first entry for each
letter B to Z (`all.res`; zero in the others), then one 12-byte record per entry: u16 index of the inserted text in
the `phoenix/math` table, u16 index of a label in the `ctlg` table (0 = none), u16 index of the syntax text (Units:
the description; 2D: the template's name), u16 index of the category name in `ctlg` (values below 514 are first
level; 515 and above are second level, under the last first-level category), u16 template variant (2D) or 1 on
some CAS entries (meaning not settled), u16 wizard flag.

- **Math** (`Math Operators`): 17 first-level categories and 39 second-level ones, in this order: `Number`
  (▸ `Fraction Tools`, `Number Tools`, `Complex Number Tools`), `Angle`, `List` (▸ `Math`, `Operations`, `Logic`),
  `Matrix` (▸ `Create`, `Norms`, `Dimensions`, `Row Operations`, `Element Operations`, `Advanced`), `Vector`,
  `Algebra` (▸ `Solve System of Equations`, `Polynomial Tools`, `Fraction Tools`, `Convert Expression`,
  `Trigonometry`, `Complex`, `Extract`), `Trigonometry`, `Hyperbolic`, `Calculus` (▸ `Series`,
  `Numerical Calculations`), `Probability` (▸ `Random`, `Distributions`), `Statistics` (▸ `Stat Calculations`,
  `List Math`, `List Operations`, `Distributions`, `Confidence Intervals`, `Stat Tests`), `Finance`
  (▸ `TVM Functions`, `Amortization`, `Cash Flows`, `Interest Conversion`, `Days Between Dates`), `Test`, `Base`,
  `Functions & Programs` (▸ `Control`, `Transfer`, `I/O`, `Mode`, `Draw`), `String`, `Math Operators`. Where an
  entry has a Calculator menu item (12.8) its label is the menu's without the trailing `...`, except
  `Complete The Square` (menu: `Complete the Square`), `Go to Lbl` (menu: `GoTo Lbl`) and the category
  `Days Between Dates` (menu: `Days between Dates`); 112 labels, in categories the menu lacks (`List`,
  `Hyperbolic`, `Test`, `String`, …), have no menu item.
- **Units**: 27 categories (`Constants`, `Length`, `Area`, `Volume`, `Time`, `Velocity`, `Temperature`,
  `Luminous Intensity`, `Amount of Substance`, `Mass`, `Force`, `Energy`, `Power`, `Pressure`,
  `Viscosity, Kinematic`, `Viscosity, Dynamic`, `Frequency`, `Electric Current`, `Charge`, `Potential`,
  `Resistance`, `Conductance`, `Capacitance`, `Mag Field Strength`, `Mag Flux Density`, `Magnetic Flux`,
  `Inductance`) after two entries without one, `Conversion Assistant` and `Conversion Symbol (▶)`. Units have no
  syntax; their `syntax` column holds instead the short description TI shows for the unit (`speed of light`,
  and for constants a second line with the value: `299792458 _m/_s`).
- **2D**: the 28 records of `2dtemplates.res` in grid order; `name` is TI's tooltip name (`fraction`,
  `exponent`, `square root`, `{U+F042}th root`, … ; U+F042 stands for the number the user enters), `insert` the
  linear text. Three pairs share a name and differ in the variant field (`th derivative`, `indefinite
  integral`, `limit`). The grid itself shows 25 (below).

**Math Templates grid [TI]** (observed 2026-12-05 on a Calculator, Wizards On cleared). The grid shows 25 icons,
7 per row at the toolbox's default width: the records in order with one `th derivative`, one `indefinite
integral` and one `limit`; the three second variants are not shown. Double-click inserts into the entry line.
What Ctrl+C copied after a marker `▮` was typed at the caret:

| #  | Name                                | Copy               |
|----|-------------------------------------|--------------------|
| 1  | fraction                            | `((▮)/())`         |
| 2  | exponent                            | `Ans^(▮)`          |
| 3  | square root                         | `√(▮)`             |
| 4  | `{U+F042}`th root                   | `root(,▮)`         |
| 5  | natural exponential to a power      | `{U+F03F}^(▮)`     |
| 6  | log to any base                     | `log(,▮)`          |
| 7  | 2-piece piecewise function          | `piecewise(▮,,)`   |
| 8  | n-piece piecewise function (dialog) | `piecewise(▮,,,,)` |
| 9  | system of 2 equations               | `system(▮,)`       |
| 10 | system of n equations (dialog)      | `system(▮,,)`      |
| 11 | absolute value                      | `abs(▮)`           |
| 12 | `dd°mm'ss.ss''`                     | `▮°`               |
| 13 | 2-by-2 matrix                       | `[[▮,][,]]`        |
| 14 | 1-by-2 matrix                       | `[▮,]`             |
| 15 | 2-by-1 matrix                       | `[[▮][]]`          |
| 16 | m-by-n matrix (dialog)              | `[[▮,,][,,][,,]]`  |
| 17 | sum                                 | `∑(,▮,,)`          |
| 18 | product                             | `∏(,▮,,)`          |
| 19 | derivative                          | `{U+F008}(,▮)`     |
| 20 | 2nd derivative                      | `{U+F008}(,▮,2)`   |
| 21 | `{U+F042}`th derivative             | `{U+F008}(,▮)`     |
| 22 | definite integral                   | `∫(,,▮,)`          |
| 23 | indefinite integral                 | `∫(▮,)`            |
| 24 | limit                               | `lim(,▮,)`         |
| 25 | subscript                           | `▮`                |

The copy drops empty trailing fields: the last condition of
a piecewise function, the order of the nth derivative, the minutes and seconds of `dd°mm'ss.ss''` (drawn
`▮°□'□''`, three fields) and the subscript of `subscript` (drawn as a base with a field below right). On an
empty line the exponent takes `Ans` as its base. The caret starts in the root's index, the log's base, the
variable of sum, product, derivatives and limit, the lower limit of the definite integral and the integrand of
the indefinite one. The three dialogs (OK, Cancel, numbers in spin fields, default 3): `Create Piecewise
Function` (heading `Piecewise Function`, `Number of function pieces`), `Create a System of Equations` (heading
`System of Equations`, `Number of equations`), `Create a Matrix` (`Number of rows:`, `Number of columns:`).

- **Symbols**: the names of 529 symbols are in `ctlg` (strings 1187-1715, e.g. `exclamation mark, factorial`,
  `superscript small r, radians`), grouped as `Basic Latin`, `Latin-1`, `Latin Extended-A`, `Basic Greek`,
  `General Punctuation`, `Currency`, `Letterlike`, `Arrows`, `Math Operators`, `TI Custom`; the characters
  themselves are not in the resource files and were not recorded.
- **Syntax only.** TI's syntax strings also carry explanatory sentences (`Test H0: μ = μ0, against:`,
  `For P(X≤upBound), set lowBound=0`, `Returns: "dt" on desktop software …`, parameter notes such as
  `Tol=5.−14 (Default)`). The TSV keeps the lines that contain the entry's name (case ignored; `angle(` for `∠`)
  and the block-structure lines of `Func`/`If`/`For`/… templates; the other lines were dropped. `Cycle`, `Exit`,
  `true` and `false` are left without syntax (TI shows only a sentence). Math entries whose string is a template
  name keep that name as their syntax (`Integral` shows `definite integral`). The full strings are in TI's files.

#### 12.9.1 How TI draws the Math Templates icons

Observed 2026-12-05 in 6.3 **[TI]** and compared with Nspire Desktop in Adwaita-dark with a dark user gtk.css.

- Each icon is a small black drawing on white in an equal cell, 7 cells per row, about 37 px apart, no frame.
- An empty field is a hollow box, taller than wide, with an edge as heavy as the glyph stems (2 px). The hole
  is about half the box width, so at 1:1 the box reads almost solid. At 400 %: `□/□` fields 8 × 9 px with a
  4 × 5 hole, the base of `□^□` 10 × 13, the radicand 9 × 12. A field in a script (a limit, a root index) is
  smaller, 5 × 7 with a 1 px edge. The text (`log`, `d`, `lim`, `∑`) is bold.
- Icon forms that differ from the 2D display: `log` has no brackets; the nth derivative shows `n` as its order;
  `dd°mm'ss.ss''` is a degree circle and two primes above three boxes; `subscript` is a large box with a small
  filled box at its lower right.
- After a double-click the icon stays selected (light blue background) and its name (`definite integral`)
  shows in a box below the grid. The checkbox `Wizards On` is at the bottom of the section.
- Empty brackets hold no rectangle, while they are typed and in the history: `p()`.
- In the entry line an empty field is a dashed black rectangle, about 0.65 em wide and 0.95 em high. Some are
  light grey: the two limits of the definite integral, the minutes and seconds of `dd°mm'ss.ss''`.
- Filled, `dd°mm'ss.ss''` copies as `12°30'15.5''` and evaluates to `0.218241` (Radian). In `subscript` the
  subscript's digits become subscript characters: base `a`, subscript `1` copies as `a₁`, which evaluates to
  `a₁`. Tab and Right both move from the base to the subscript. A letter in the subscript was not tried.

Nspire Desktop draws its own icons from the 2D layout (`nspire_math::layout::layout_icon`): fields of about
0.54 × 0.7 em with an edge of 0.13 em (2 px at the icon size), bold text, strokes on whole pixels, each
template shrunk to fit one cell size. `File > Settings > Preferences...` has `Math Templates fields:` with
`TI-Nspire boxes` (the default) and `Faint outlines`: the entry line's faint fields the size of a glyph, regular
text. The change shows at once in the grid and in the keypad's Templates popup. TI has no such setting. The
`log` icon has no brackets and the derivative icons put the order over `d` only (`dⁿ/d□`), as TI's do. Empty fields
in the entry line are TI's dashed rectangles, fainter where TI's are grey. The empty entry line shows one while it
does not have the keyboard.

#### 12.9.2 The other Utilities sections

Observed 2026-12-05 in 6.3 **[TI]** (sessions U1 and U2, 1500 × 950 window).

- **Accordion.** One section is open at a time. The bars of the sections above it stay at the top, the bars
  below it go to the bottom. Every section has the checkbox `Wizards On` and, under it, a box that shows the
  selected entry's name, syntax or description.
- **Catalog.** The list scrolls on its own. A click shows the entry's full syntax text in the box, explanation
  lines too (`ANOVA List1, List2 [,… [,List20]] [,Flag]`, then `Flag=0 for Data, Flag=1 for Stats`). With
  `Wizards On` checked, a double-click on `ANOVA` opens an in-page dialog `ANOVA`: `Data Input Method:`
  (`Data`, a ▸ picker), `Number of Groups:` (spin field, `2`), `OK`, `Cancel`.
- **Math Operators.** Each category is a collapsed button with a ▾ mark. Opened, it lists its entries indented,
  then its second-level categories as buttons of their own (`Number` ▸ `Convert to Decimal` … `Remainder`, then
  `Fraction Tools`, `Number Tools`, `Complex Number Tools`).
- **Unit Conversions.** At the top `Conversion Assistant` with an `Open` button and `Conversion Symbol (▶)` with
  an `Insert` button; then the categories as collapsed buttons. An opened category lists only the unit names
  (`_c`, `_Cc`, …); the description shows in the box. `Open` shows `Unit Conversion Assistant`: `Category:`
  (`Length`), `From:` and `To:` (`m (meter)`; the list reads `Å (angstrom)`, `au (astronomical unit)`, `cm
  (centimeter)`, … in the Catalog's order), `OK`, `Cancel`. With To `µm`, OK puts `Ans _m▶_µm` on an empty
  Calculator line and `3 _m▶_µm` after a `3` (session u5 of 2026-12-12). `Category:` has 11 entries: `Length`,
  `Area`, `Volume`, `Time`, `Velocity`, `Temperature`, `Mass`, `Force`, `Energy`, `Power`, `Pressure`. Each starts
  From and To on `m (meter)`, `m²`, `m³`, `s (second)`, `m/s`, `°C (Celsius)`, `kg (kilogram)`, `N (newton)`,
  `J (joule)`, `W (watt)`, `Pa (pascal)` (session Y of 2026-12-12).
- **Libraries.** `Refresh Libraries` at the top, then one collapsed button per library: `Current Problem`, then
  the libraries in MyLib (`linalgcas`, `numtheory` on this install). Opened (session u4 of 2026-12-12),
  `numtheory` lists its `LibPub` objects by name (`bezout`, `contfrac2real`, `divisors`, … `sort_desc`); a click
  shows the object's help comment in the box (`contfrac2real(list): contfrac▶num`), a double-click pastes
  `numtheory\contfrac2real()`. `Current Problem` is library 0 of TI's engine **[TI]** (`CatalogLibraryGadget`):
  its `LibPub` objects, or the grey line `No public library variables defined`. In session Y of 2026-12-12 it
  showed the grey line after `Define LibPub f(x)=x^2` on a Calculator page of that problem.
- **Symbols.** A grid of 543 cells, 7 to a row: 535 characters and 8 of TI's own icons (U+F100 and up). It
  starts with the most used math characters (`π`, `ℯ`, `𝒊`, the EE mark, `∞`, `θ`, `→`, `_`, `▶`, `°`, the
  radian and gradian marks, `'`, `∠`, `=`, `≠`, …). Then come Greek, arrows, shapes, currency, math operators,
  TI's icons, the digits, a blank cell, `A`-`Z`, `a`-`z`, Latin-1 and Latin Extended-A letters, then
  superscripts, subscripts and punctuation. Some characters show twice (`π`, `θ`, `σ`, `→`, `▶`, `$`, `∠`, `²`,
  `⁻¹`, `₁`). The box below the grid stays empty, also with a symbol selected.

Nspire Desktop has the accordion: a click on a closed section's bar opens it and closes the open one, and a click
on the open one's bar does nothing. Without an open document the pane reads `Open a document to enable this view.`,
as the Page Sorter does. It has the wand mark (its own drawing: a stick with a spark), the box under the Catalog, Math
Operators and Unit Conversions lists and under the Math Templates grid, and lists that scroll on their own. It
has Symbols with TI's 535 characters in TI's order, without TI's 8 icons. The Math Operators and Unit
Conversions categories open and close as in TI, all closed at first. Unit Conversions has TI's two buttons
above its list; the units show only their names, the description shows in the box. `Wizards On` sits under the
Math Templates grid and the Catalog and Math Operators lists, one setting for all three, off at first. The three
templates with a dialog open it in both states (**[TI]**: seen with the check cleared). Checked, a double-click on an entry with a wand opens its
Calculator dialog (`normCdf(` opens `Normal Cdf`). With the caret in a Notes math box the dialog's command goes in the
box, which evaluates it; elsewhere the text goes in as before. TI does the same **[TI]**, seen with `ANOVA`, and leaves
the caret in an empty math box under the result; ours stays in the box. The Finance Solver opens from a math box too.
Libraries has `Refresh Libraries` and one closed category per MyLib library with its `LibPub` objects by name;
the list is read again when the section opens and on Refresh. The Conversion Assistant has TI's three fields;
TI's 11 categories each start on TI's unit. `Current Problem` comes first, closed: the current problem's `LibPub`
objects by name (a function inserts `f(`), else TI's grey line. TI did not list a
`Define LibPub` made on the Calculator page; Nspire Desktop lists every `LibPub` object of the problem.

### 12.10 Finance Solver

`8:Finance` ▸ `1:Finance Solver...` in the Calculator opens an in-page dialog titled `Finance Solver` that fills
the page, with a vertical scrollbar; it scrolls to keep the focused field in view **[TI]**.

| Field    | Control                                    | Default | Status line while focused (`[str: phoenix/mwiz]`)    |
|----------|--------------------------------------------|---------|------------------------------------------------------|
| `N:`     | text field with a `▸` button at its right  | `0.`    | `Press ENTER to calculate` / `Number of Payments, N` |
| `I(%):`  | same                                       | `0.`    | `Press ENTER to calculate` / `Interest Rate, I(%)`   |
| `PV:`    | same                                       | `0.`    | `Press ENTER to calculate` / `Present Value, PV`     |
| `Pmt:`   | same                                       | `0.`    | `Press ENTER to calculate` / `Payment, Pmt`          |
| `FV:`    | same                                       | `0.`    | `Press ENTER to calculate` / `Future Value, FV`      |
| `PpY:`   | spin field, value centred, `▲` `▼` buttons | `1`     | `Edit Payments / Yr, PpY`                            |
| `CpY:`   | spin field                                 | `1`     | `Edit Compound Periods / Yr, CpY`                    |
| `PmtAt:` | choice with a `▸` button (`END`, `BEGIN`)  | `END`   | `Set Annuity, PmtAt`                                 |

- The `▸` button opens a list under the field with the problem's variables that hold an integer, a decimal or a
  fraction, but not `tvm.n` and the like. The chosen name goes into the field.
- The value of what is typed or chosen takes its place when the field is left: `30*12` becomes `360`, `a` its value,
  while `1/3` and `√(2)` stay exact.
- Labels are right-aligned and grey; the status area under a rule at the bottom shows one or two centred lines.
  While a value is typed it reads `Edit <name>` (`Edit Number of Payments, N`). There is no `OK` button.
- Focus starts in `N:` with its text selected; Tab moves to the next field and selects its text; typing replaces
  the selection.
- Enter in `N:`, `I(%):`, `PV:`, `Pmt:` or `FV:` calculates that field from the others and stores all eight
  values. Example: N `60`, I(%) `5`, PV `20000`, FV `0.`, PpY `1`, CpY `1`, END; Enter in `Pmt:` shows
  `-1056.5636905448` (selected); after that every label is bold, the solved label is framed (`Pmt:` in a box),
  the status reads `Finance Solver info stored into` / `tvm.n, tvm.i, tvm.pv, tvm.pmt, ...`, and once the focus
  leaves the field it shows `-1056.56`.
- A value that is no number is refused when its field loses the focus: `Error` / `Input argument must be numeric` /
  `Only inputs containing numeric values are allowed.` After `OK` the field has the focus and its text is selected.
  Enter without a solution says `Error` and, in `I(%):`, `No sign change.`, in `N:` `Domain error` / `An argument must
  be in a specified domain.`, in the others `No solution found`.
- Escape closes the dialog. Opening it again shows the stored values, focus in `N:`.
- Saved form: section 6.2 of the driver's `tns-format.md` (eight `tvm.*` variables in the problem).

### 12.11 Python editor and Shell

**New program [TI].** `A Add Python ▸` on an empty page offers `1 New...`, `2 Open...` (disabled without
programs), `3 Shell`. `New...` opens the in-page dialog `New`: `Name:` (empty text field, focused), `Type:` (a
choice with `▸`, showing `Blank Program`), buttons `OK` and `Cancel`. The editor page then shows a header with the
Python icon, the file name (`zzobsblank.py`) and the line counter `1/1` at the right; a Blank Program is empty.

**Types [TI].** The `Type:` list opens upward over the dialog, five rows high with a scrollbar, in this order
(labels `[str: phoenix/pyed]`): `Blank Program`, `Math Calculations`, `Random Simulations`, `Geometry Graphics`,
`Image Processing`, `Plotting (x, y) & Text`, `Data Sharing`, `Hub Project`, `Rover Coding`. A new program of each
type, saved with Ctrl+B, holds exactly this text (`⏎` = LF, every file ends with one; the rule is `#` and 32 `=`;
`{U+E046}` … are empty snippet fields, see below):

| Type                     | Program text                                                                                                                                                                                                         |
|--------------------------|----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `Blank Program`          | (empty, 0 bytes)                                                                                                                                                                                                     |
| `Math Calculations`      | `# Math Calculations⏎#================================⏎from math import *⏎#================================⏎`                                                                                                        |
| `Random Simulations`     | `# Random Simulations⏎#================================⏎from math import *⏎from random import *⏎#================================⏎`                                                                                  |
| `Geometry Graphics`      | `# Geometry Graphics⏎#================================⏎from ti_draw import *⏎#================================⏎`                                                                                                     |
| `Image Processing`       | `# Image Processing⏎#================================⏎from ti_image import *⏎from ti_draw import get_screen_dim⏎#================================⏎`                                                                  |
| `Plotting (x, y) & Text` | `# Plotting (x,y) & Text⏎#================================⏎import ti_plotlib as plt⏎#================================⏎plt.window({U+E046},{U+E047},{U+E044},{U+E045})⏎plt.grid(1,1,"dotted")⏎plt.axes("on")⏎`        |
| `Data Sharing`           | `# Data Sharing⏎#================================⏎from ti_system import *⏎#================================⏎`                                                                                                        |
| `Hub Project`            | `# Hub Project⏎#================================⏎from ti_hub import *⏎from math import *⏎from time import sleep⏎from ti_plotlib import text_at,cls⏎from ti_system import get_key⏎#================================⏎` |
| `Rover Coding`           | `# Rover Coding⏎#================================⏎import ti_rover as rv⏎from math import *⏎import ti_plotlib as plt⏎from ti_system import *⏎from time import *⏎#================================⏎`                   |

The comment line of the Plotting type reads `(x,y)`; the list label has a U+2009 thin space after the comma. The editor opens with the
caret on the empty line after the text (`5/5` for Math Calculations). Ctrl+B (Check Syntax & Save) on such a
program replaces the file name in the header with `zzobsu2.py saved successfully` and shows no dialog; the `*`
before the name (unsaved changes) goes away. Each leading space is drawn as a light grey diamond.

**Editor menu [TI]**, 11 top-level items: `1:Actions`, `2:Run`, `3:Edit`, `4:Built-ins`, `5:Math`, `6:Random`,
`7:TI PlotLib`, `8:TI Hub`, `9:TI Rover`, `A:More Modules`, `B:TI Draw`. There is no `Variables` item in the
editor. The last item is a module from `More Modules`: `B:TI Draw` in a new program; after the walk below had
used the `More Modules` entries it read `B:Complex Math`.

- `1:Actions`: `1:New...`, `2:Open...`, `3:Create Copy...`, `4:Rename...`, `5:Close`, `6:Settings...`,
  `7:Install as Python module`.
- `2:Run`: `1:Run (Ctrl+R)`, `2:Check Syntax & Save (Ctrl+B)`, `3:Go to Shell`.

**Shell menu [TI]**, 10 top-level items: `1:Tools`, `2:Edit`, `3:Built-ins`, `4:Math`, `5:Random`,
`6:TI PlotLib`, `7:TI Hub`, `8:TI Rover`, `9:More Modules`, `A:Variables` (icon `var`). `TI Draw` is only
under `More Modules` here.

- `1:Tools`: `1:Rerun Last Program  (Ctrl+R)` (two spaces in TI's string), `2:Go to Python Editor`, `3:Run...`,
  `4:Clear History`, `5:Reinitialize Shell`, `6:dir()`, `7:From PROGRAM import *...`,
  `8:Install as Python module`; 1-3, 7 and 8 were disabled on a Shell page added to a document whose program had
  never run.
- `2:Edit`: `1:Indent (TAB)`, `2:Dedent (Shift +TAB)`, `3:Comment/Uncomment (Ctrl+T)`,
  `4:Beginning of Line (Ctrl+8)`, `5:End of Line (Ctrl+2)`, `6:Jump to Top (Ctrl+7)`, `7:Jump to Bottom (Ctrl+1)`.
- `A:Variables`: `1:Vars: Last Run Program ▸`, `2:Vars: All ▸`.
- `3:Built-ins` to `9:More Modules` show the same labels as the editor's menus of the same names (compared for
  `Math` and `More Modules`, below).

**Snippet menus [TI].** Walked key by key in a Blank Program, as for the Calculator (12.8). The caret, or the
selection of the first field, is at `▮`; `⏎` is a line break and indentation is two spaces. Each empty field of a
snippet is one Private Use Area character in the text, kept in the saved file, which the editor draws as a grey
hint word: `for i in range(size):` with `size` and `block` in grey is `for i in range({U+E003}):⏎  {U+E001}`.
The hint is the label's word at that place; from the labels **[inferred]**: `{U+E000}` `BooleanExpr`,
`{U+E004}` `start`, `{U+E005}` `stop`, `{U+E006}` `step`, `{U+E007}` `list`, `{U+E044}`-`{U+E047}` `ymin`,
`ymax`, `xmin`, `xmax`; the others are written as found. A field for a quoted choice opens a list at the caret.
50 fields have such a list **[TI, phoenix.dll]**. The text put in is the label, with these exceptions: `gradians` gives `grads`,
`grid units` gives `units`, and the names of the micro:bit module get their class (`HAPPY` gives `Image.HAPPY`).
`3:Edit ▸ 1` read `Indent (TAB)` in one empty program and `Indent` in another. Labels keep TI's U+2009 thin
space after commas.

**Enter [TI].** The new line keeps the indentation of the line, also of an empty one, and gets two spaces more after
a colon, a comment behind it or not. TI adds none where blanks stand between the colon and the caret; this app does.
Backspace in the indentation removes one space.

- `3:Edit`
  - `1:Indent (TAB)` → `  ▮`
  - `2:Dedent (Shift +TAB)` (action, inserts nothing)
  - `3:Comment/Uncomment (Ctrl+T)` → `#▮`
  - `4:Insert Multi-line String` → `"""⏎▮⏎"""`
  - `5:Find... (Ctrl+F)` (dialog; disabled in an empty program)
  - `6:Replace... (Ctrl+H)` (dialog; disabled in an empty program)
  - `7:Go to Line... (Ctrl+G)` (dialog)
  - `8:Insert Line Above` (action, inserts nothing)
  - `9:Paste Line Below` (pastes the clipboard as a new line below; disabled with an empty clipboard)
  - `A:Go to Next Line (Ctrl+Enter)` → `⏎▮`
- `4:Built-ins`
  - `1:Functions`
    - `1:def function():` → `def ▮({U+E010}):⏎  {U+E001}`
    - `2:return` → `return ▮`
  - `2:Control`
    - `1:if..` → `if ▮:`
    - `2:if..else..` → `if ▮:⏎  {U+E001}⏎else:⏎  {U+E001}`
    - `3:if..elif..else..` → `if ▮:⏎  {U+E001}⏎elif {U+E000}:⏎  {U+E001}⏎else:⏎  {U+E001}`
    - `4:for index in range(size):` → `for ▮ in range({U+E003}):⏎  {U+E001}`
    - `5:for index in range(start, stop):` → `for ▮ in range({U+E004},{U+E005}):⏎  {U+E001}`
    - `6:for index in range(start, stop, step):` → `for ▮ in range({U+E004},{U+E005},{U+E006}):⏎  {U+E001}`
    - `7:for index in list:` → `for ▮ in {U+E007}:⏎  {U+E001}`
    - `8:while..` → `while ▮:⏎  {U+E001}`
    - `9:elif:` → `elif ▮:⏎  {U+E001}`
    - `A:else:` → `else:⏎  ▮`
  - `3:Ops`
    - `1:x=y` → `=▮`
    - `2:x==y` → `==▮`
    - `3:x!=y` → `!=▮`
    - `4:x>y` → `>▮`
    - `5:x>=y` → `>=▮`
    - `6:x<y` → `<▮`
    - `7:x<=y` → `<=▮`
    - `8: and ` → ` and ▮`
    - `9: or ` → ` or ▮`
    - `A:not ` → `not ▮`
    - `B:True` → `True▮`
    - `C:False` → `False▮`
  - `4:Lists`
    - `1:[]` → `[]▮`
    - `2:list()` → `list(▮)`
    - `3:len()` → `len(▮)`
    - `4:max()` → `max(▮)`
    - `5:min()` → `min(▮)`
    - `6:.append()` → `.append(▮)`
    - `7:.remove()` → `.remove(▮)`
    - `8:range(start, stop, step)` → `range(▮,{U+E005},{U+E006})`
    - `9:for index in range(start, stop, step)` → `for ▮ in range({U+E004},{U+E005},{U+E006})`
    - `A:.insert()` → `.insert(▮,{U+E012})`
    - `B:.split()` → `.split(▮)`
    - `C:sum()` → `sum(▮)`
    - `D:sorted()` → `sorted(▮)`
    - `E:.sort()` → `.sort()▮`
  - `5:Type`
    - `1:int()` → `int(▮)`
    - `2:float()` → `float(▮)`
    - `3:round(x, ndigits)` → `round(▮)`
    - `4:str()` → `str(▮)`
    - `5:complex()` → `complex(▮)`
    - `6:type()` → `type(▮)`
  - `6:I/O`
    - `1:print()` → `print(▮)`
    - `2:input()` → `input(▮)`
    - `3:eval()` → `eval(▮)`
    - `4:.format()` → `.format(▮)`
- `5:Math`
  - `1:from math import *` → `from math import *⏎▮`
  - `2:Const`
    - `1:e` → `e▮`
    - `2:pi` → `pi▮`
  - `3:Trig`
    - `1:radians()` → `radians(▮)`
    - `2:degrees()` → `degrees(▮)`
    - `3:sin()` → `sin(▮)`
    - `4:cos()` → `cos(▮)`
    - `5:tan()` → `tan(▮)`
    - `6:asin()` → `asin(▮)`
    - `7:acos()` → `acos(▮)`
    - `8:atan()` → `atan(▮)`
    - `9:atan2(y, x)` → `atan2(▮,{U+E073})`
  - `4:fabs()` → `fabs(▮)`
  - `5:sqrt()` → `sqrt(▮)`
  - `6:exp()` → `exp(▮)`
  - `7:pow(x, y)` → `pow(▮,{U+E074})`
  - `8:log(x, base)` → `log(▮,{U+E00A})`
  - `9:fmod(x, y)` → `fmod(▮,{U+E074})`
  - `A:ceil()` → `ceil(▮)`
  - `B:floor()` → `floor(▮)`
  - `C:trunc()` → `trunc(▮)`
  - `D:frexp()` → `frexp(▮)`
- `6:Random`
  - `1:from random import *` → `from random import *⏎▮`
  - `2:random()` → `random()▮`
  - `3:uniform(min, max)` → `uniform(▮,{U+E00C})`
  - `4:randint(min, max)` → `randint(▮,{U+E00C})`
  - `5:choice(sequence)` → `choice(▮)`
  - `6:randrange(start, stop, step)` → `randrange(▮,{U+E005},{U+E006})`
  - `7:seed()` → `seed(▮)`
- `7:TI PlotLib`
  - `1:import ti_plotlib as plt` → `import ti_plotlib as plt⏎▮`
  - `2:Setup`
    - `1:cls()` → `plt.cls()▮`
    - `2:window(xmin, xmax, ymin, ymax)` → `plt.window(▮,{U+E047},{U+E044},{U+E045})`
    - `3:auto_window(x-list, y-list)` → `plt.auto_window(▮,{U+E041})`
    - `4:grid(x-scale, y-scale, "style")` → `plt.grid(▮,{U+E042},"{U+E056}")`
    - `5:axes("mode")` → `plt.axes("▮")`, with a list at the field: `off`, `on`, `axes`, … (top of the list seen)
    - `6:labels("x-label", "y-label", x-row, y-row)` → `plt.labels("▮","{U+E04B}",{U+E07F},{U+E080})`
    - `7:title("title")` → `plt.title("▮")`
    - `8:show_plot()` → `plt.show_plot()▮`
    - `9:use_buffer()` → `plt.use_buffer()▮`
  - `3:Draw`
    - `1:color(red, green, blue)` → `plt.color(▮,{U+E021},{U+E022})`
    - `2:cls()` → `plt.cls()▮`
    - `3:show_plot()` → `plt.show_plot()▮`
    - `4:scatter(x-list, y-list, "mark")` → `plt.scatter(▮,{U+E041},"{U+E01C}")`
    - `5:plot(x-list, y-list, "mark")` → `plt.plot(▮,{U+E041},"{U+E01C}")`
    - `6:plot(x, y, "mark")` → `plt.plot(▮,{U+E049},"{U+E01C}")`
    - `7:line(x1, y1, x2, y2, "mode")` → `plt.line(▮,{U+E04E},{U+E04F},{U+E050},"{U+E055}")`
    - `8:lin_reg(x-list, y-list, "display")` → `plt.lin_reg(▮,{U+E041},"{U+E051}")`
    - `9:pen("size", "style")` → `plt.pen("▮","…")`, with a list at the field: `thin`, `medium`, `thick`
    - `A:text_at(row, "text", "align")` → `plt.text_at(▮,"{U+E054}","{U+E052}")`
  - `4:Properties`
    - `1:xmin` → `plt.xmin▮`
    - `2:xmax` → `plt.xmax▮`
    - `3:ymin` → `plt.ymin▮`
    - `4:ymax` → `plt.ymax▮`
    - `5:m` → `plt.m▮`
    - `6:b` → `plt.b▮`
- `8:TI Hub`
  - `1:from ti_hub import *` → `from ti_hub import *⏎▮`
  - `2:Hub Built-in Devices`
    - `1:Color Output`
      - `1:rgb(red, green, blue)` → `color.rgb(▮,{U+E021},{U+E022})`
      - `2:blink(frequency, time)` → `color.blink(▮,{U+E023})`
      - `3:off()` → `color.off()▮`
    - `2:Light Output`
      - `1:on()` → `light.on()▮`
      - `2:off()` → `light.off()▮`
      - `3:blink(frequency, time)` → `light.blink(▮,{U+E023})`
    - `3:Sound Output`
      - `1:tone(frequency, time)` → `sound.tone(▮,{U+E023})`
      - `2:note("note", time)` → `sound.note("▮",{U+E023})`
      - `3:tone(frequency, time, tempo)` → `sound.tone(▮,{U+E023},{U+E084})`
      - `4:note("note", time, tempo)` → `sound.note("▮",{U+E023},{U+E084})`
    - `4:Brightness Input`
      - `1:measurement()` → `brightness.measurement()▮`
      - `2:range(min, max)` → `brightness.range(▮,{U+E064})`
  - `3:Add Input Device`
    - `1:DHT (Digital Humidity & Temp)` → `▮=dht("{U+E07E}")`
    - `2:Ranger` → `▮=ranger("{U+E07E}")`
    - `3:Light Level` → `▮=light_level("{U+E018}")`
    - `4:Temperature` → `▮=temperature("{U+E018}")`
    - `5:Moisture` → `▮=moisture("{U+E018}")`
    - `6:Magnetic` → `▮=magnetic("{U+E018}")`
    - `7:Vernier` → `▮=vernier("{U+E018}","{U+E027}")`
    - `8:Analog In` → `▮=analog_in("{U+E061}")`
    - `9:Digital In` → `▮=digital("{U+E062}")`
    - `A:Potentiometer` → `▮=potentiometer("{U+E061}")`
    - `B:Thermistor` → `▮=thermistor("{U+E061}")`
    - `C:Loudness` → `▮=loudness("{U+E018}")`
    - `D:Color Input` → `▮=color_input("{U+E01A}")`
    - `E:BB Port` → `▮=bb_port({U+E03F})`
    - `F:Hub Time` → `▮=hub_time()`
    - `G:TI-RGB Array` → `▮=rgb_array()`
  - `4:Add Output Device`
    - `1:LED` → `▮=led("{U+E019}")`
    - `2:RGB` → `▮=rgb("{U+E019}")`
    - `3:TI-RGB Array` → `▮=rgb_array()`
    - `4:Speaker` → `▮=speaker("{U+E063}")`
    - `5:Power` → `▮=power("{U+E019}")`
    - `6:Continuous Servo` → `▮=continuous_servo("OUT 3")`
    - `7:Analog Out` → `▮=analog_out("{U+E063}")`
    - `8:Vibration Motor` → `▮=vibration_motor("OUT 3")`
    - `9:Relay` → `▮=relay("OUT 3")`
    - `A:Servo` → `▮=servo("OUT 3")`
    - `B:Squarewave` → `▮=squarewave("{U+E063}")`
    - `C:Digital Out` → `▮=digital("{U+E063}")`
    - `D:BB Port` → `▮=bb_port({U+E03F})`
  - `5:Commands`
    - `1:sleep(seconds)` → `sleep(▮)`
    - `2:text_at(row, "text", "align")` → `text_at(▮,"{U+E02A}","{U+E02B}")`
    - `3:cls()` → `cls()▮`
    - `4:while get_key()!="esc":` → `while get_key() != "esc":⏎  ▮`
    - `5:get_key()` → `get_key()▮`
  - `6:Ports`
    - `1:OUT 1` → `OUT 1▮`
    - `2:OUT 2` → `OUT 2▮`
    - `3:OUT 3` → `OUT 3▮`
    - `4:IN 1` → `IN 1▮`
    - `5:IN 2` → `IN 2▮`
    - `6:IN 3` → `IN 3▮`
    - `7:BB 1` → `BB 1▮`
    - `8:BB 2` → `BB 2▮`
    - `9:BB 3` → `BB 3▮`
    - `A:BB 4` → `BB 4▮`
    - `B:BB 5` → `BB 5▮`
    - `C:BB 6` → `BB 6▮`
    - `D:BB 7` → `BB 7▮`
    - `E:BB 8` → `BB 8▮`
    - `F:BB 9` → `BB 9▮`
    - `G:BB 10` → `BB 10▮`
    - `H:I2C` → `I2C▮`
- `9:TI Rover`
  - `1:import ti_rover as rv` → `import ti_rover as rv⏎▮`
  - `2:Drive`
    - `1:forward(distance)` → `rv.forward(▮)`
    - `2:backward(distance)` → `rv.backward(▮)`
    - `3:left(angle_degrees)` → `rv.left(▮)`
    - `4:right(angle_degrees)` → `rv.right(▮)`
    - `5:Drive with Options`
      - `1:forward_time(time)` → `rv.forward_time(▮)`
      - `2:backward_time(time)` → `rv.backward_time(▮)`
      - `3:forward(distance, "unit")` → `rv.forward(▮,"{U+E015}")`
      - `4:backward(distance, "unit")` → `rv.backward(▮,"{U+E015}")`
      - `5:left(angle, "unit")` → `rv.left(▮,"{U+E014}")`
      - `6:right(angle, "unit")` → `rv.right(▮,"{U+E014}")`
      - `7:forward_time(time, speed, "rate")` → `rv.forward_time(▮,{U+E081},"{U+E016}")`
      - `8:backward_time(time, speed, "rate")` → `rv.backward_time(▮,{U+E081},"{U+E016}")`
      - `9:forward(distance, "unit", speed, "rate")` → `rv.forward(▮,"{U+E015}",{U+E081},"{U+E016}")`
      - `A:backward(distance, "unit", speed, "rate")` → `rv.backward(▮,"{U+E015}",{U+E081},"{U+E016}")`
    - `6:stop()` → `rv.stop()▮`
    - `7:stop_clear()` → `rv.stop_clear()▮`
    - `8:resume()` → `rv.resume()▮`
    - `9:stay(time)` → `rv.stay(▮)`
    - `A:to_xy(x, y)` → `rv.to_xy(▮,{U+E049})`
    - `B:to_polar(r, theta_degrees)` → `rv.to_polar(▮,{U+E06B})`
    - `C:to_angle(angle, "unit")` → `rv.to_angle(▮,"{U+E014}")`
  - `3:Inputs`
    - `1:ranger_measurement()` (right column `m`) → `rv.ranger_measurement()▮`
    - `2:color_measurement()` (right column `1-9`) → `rv.color_measurement()▮`
    - `3:red_measurement()` (right column `0-255`) → `rv.red_measurement()▮`
    - `4:green_measurement()` (right column `0-255`) → `rv.green_measurement()▮`
    - `5:blue_measurement()` (right column `0-255`) → `rv.blue_measurement()▮`
    - `6:gray_measurement()` (right column `0-255`) → `rv.gray_measurement()▮`
    - `7:encoders_gyro_measurement()` (right column `list`) → `rv.encoders_gyro_measurement()▮`
    - `8:gyro_measurement()` (right column `degrees`) → `rv.gyro_measurement()▮`
    - `9:ranger_time()` (right column `seconds`) → `rv.ranger_time()▮`
  - `4:Outputs`
    - `1:color_rgb(r, g, b)` → `rv.color_rgb(▮,{U+E021},{U+E022})`
    - `2:color_blink(frequency, time)` → `rv.color_blink(▮,{U+E023})`
    - `3:color_off()` → `rv.color_off()▮`
    - `4:motor_left(speed, time)` → `rv.motor_left(▮,{U+E023})`
    - `5:motor_right(speed, time)` → `rv.motor_right(▮,{U+E023})`
    - `6:motors("ldir", left_val, "rdir", right_val, time)` → `rv.motors("▮",…)`, with a list at the field: `cw`, `ccw`
  - `5:Path`
    - `1:waypoint_xythdrn()` → `rv.waypoint_xythdrn()▮`
    - `2:waypoint_prev()` → `rv.waypoint_prev()▮`
    - `3:waypoint_eta()` → `rv.waypoint_eta()▮`
    - `4:path_done()` → `rv.path_done()▮`
    - `5:pathlist_x()` → `rv.pathlist_x()▮`
    - `6:pathlist_y()` → `rv.pathlist_y()▮`
    - `7:pathlist_time()` → `rv.pathlist_time()▮`
    - `8:pathlist_heading()` → `rv.pathlist_heading()▮`
    - `9:pathlist_distance()` → `rv.pathlist_distance()▮`
    - `A:pathlist_revs()` → `rv.pathlist_revs()▮`
    - `B:pathlist_cmdnum()` → `rv.pathlist_cmdnum()▮`
    - `C:waypoint_x()` → `rv.waypoint_x()▮`
    - `D:waypoint_y()` → `rv.waypoint_y()▮`
    - `E:waypoint_time()` → `rv.waypoint_time()▮`
    - `F:waypoint_heading()` → `rv.waypoint_heading()▮`
    - `G:waypoint_distance()` → `rv.waypoint_distance()▮`
    - `H:waypoint_revs()` → `rv.waypoint_revs()▮`
  - `6:Settings`
    - `1:units/s` → `units/s▮`
    - `2:m/s` → `m/s▮`
    - `3:revs/s` → `revs/s▮`
    - `4:units` → `units▮`
    - `5:m` → `m▮`
    - `6:revs` → `revs▮`
    - `7:degrees` → `degrees▮`
    - `8:radians` → `radians▮`
    - `9:gradians` → `grads▮`
    - `A:clockwise` → `cw▮`
    - `B:counter-clockwise` → `ccw▮`
  - `7:Commands`
    - `1:sleep(seconds)` → `sleep(▮)`
    - `2:text_at(row, "text", "align")` → `plt.text_at(▮,"{U+E02A}","{U+E02B}")`
    - `3:cls()` → `plt.cls()▮`
    - `4:while get_key() != "esc":` → `while get_key() != "esc":⏎  ▮`
    - `5:wait_until_done()` → `rv.wait_until_done()▮`
    - `6:while not path_done()` → `while not rv.path_done():⏎  ▮`
    - `7:position(x, y)` → `rv.position(▮,{U+E049})`
    - `8:position(x, y, heading, "unit")` → `rv.position(▮,{U+E049},{U+E06C},"{U+E014}")`
    - `9:grid_origin()` → `rv.grid_origin()▮`
    - `A:grid_m_unit(scale_value)` → `rv.grid_m_unit(▮)`
    - `B:path_clear()` → `rv.path_clear()▮`
    - `C:zero_gyro()` → `rv.zero_gyro()▮`
- `A:More Modules`
  - `1:Complex Math`
    - `1:from cmath import *` → `from cmath import *⏎▮`
    - `2:complex(real, imag)` → `complex(▮,{U+E039})`
    - `3:rect(modulus, argument)` → `rect(▮,{U+E010})`
    - `4:.real` → `.real▮`
    - `5:.imag` → `.imag▮`
    - `6:polar()` → `polar(▮)`
    - `7:phase()` → `phase(▮)`
    - `8:exp()` → `exp(▮)`
    - `9:cos()` → `cos ()▮`
    - `A:sin()` → `sin(▮)`
    - `B:log()` → `log(▮)`
    - `C:log10()` → `log10(▮)`
    - `D:sqrt()` → `sqrt(▮)`
  - `2:Time`
    - `1:from time import *` → `from time import *⏎▮`
    - `2:sleep(seconds)` → `sleep(▮)`
    - `3:clock()` → `clock()▮`
    - `4:localtime()` → `localtime()▮`
    - `5:ticks_cpu()` → `ticks_cpu()▮`
    - `6:ticks_diff()` → `ticks_diff(▮,{U+E037})`
  - `3:TI System`
    - `1:from ti_system import *` → `from ti_system import *⏎▮`
    - `2:recall_value("name")` → `▮=recall_value("{U+E03B}")`
    - `3:store_value("name", value)` → `store_value("▮",{U+E03E})`
    - `4:recall_list("name")` → `▮=recall_list("{U+E066}")`
    - `5:store_list("name", list)` → `store_list("▮",{U+E03C})`
    - `6:eval_function("name", value)` → `▮=eval_function("{U+E03D}",{U+E03E})`
    - `7:get_platform()` → `get_platform()▮`
    - `8:get_key()` → `get_key()▮`
    - `9:get_mouse()` → `get_mouse()▮`
    - `A:while get_key() != "esc":` → `while get_key() != "esc":⏎  ▮`
    - `B:clear_history()` → `clear_history()▮`
    - `C:get_time_ms()` → `get_time_ms()▮`
  - `4:TI Draw`
    - `1:from ti_draw import *` → `from ti_draw import *⏎▮`
    - `2:Shape`
      - `1:draw_line()` → `draw_line(▮,{U+E04E},{U+E04F},{U+E050})`
      - `2:draw_rect()` → `draw_rect(▮,{U+E049},{U+E057},{U+E058})`
      - `3:fill_rect()` → `fill_rect(▮,{U+E049},{U+E057},{U+E058})`
      - `4:draw_circle()` → `draw_circle(▮,{U+E049},{U+E059})`
      - `5:fill_circle()` → `fill_circle(▮,{U+E049},{U+E059})`
      - `6:draw_text()` → `draw_text(▮,{U+E049},{U+E05A})`
      - `7:draw_arc()` → `draw_arc(▮,{U+E049},{U+E057},{U+E058},{U+E05B},{U+E05C})`
      - `8:fill_arc()` → `fill_arc(▮,{U+E049},{U+E057},{U+E058},{U+E05B},{U+E05C})`
      - `9:draw_poly()` → `draw_poly(▮,{U+E041})`
      - `A:fill_poly()` → `fill_poly(▮,{U+E041})`
      - `B:plot_xy()` → `plot_xy(▮,{U+E049},{U+E05D})`
    - `3:Control`
      - `1:clear()` → `clear()▮`
      - `2:clear_rect()` → `clear_rect(▮,{U+E049},{U+E057},{U+E058})`
      - `3:set_color()` → `set_color(▮,{U+E021},{U+E022})`
      - `4:set_pen()` → `set_pen(▮…)`, opening a list at the field (not read)
      - `5:set_window()` → `set_window(▮,{U+E047},{U+E044},{U+E045})`
      - `6:get_screen_dim()` → `get_screen_dim()▮`
      - `7:use_buffer()` → `use_buffer()▮`
      - `8:paint_buffer()` → `paint_buffer()▮`
  - `5:TI Image`
    - `1:from ti_image import *` → `from ti_image import *⏎▮`
    - `2:new_image(width, height, (r, g, b))` → `▮=new_image({U+E078},{U+E079},({U+E020},{U+E021},{U+E022}))`
    - `3:load_image("name")` → `▮=load_image({U+E077})`
    - `4:copy_image(image)` → `▮=copy_image({U+E07A})`
- `B:TI Draw`
  - `1:from ti_draw import *` → `from ti_draw import *⏎▮`
  - `2:Shape`
    - `1:draw_line()` → `draw_line(▮,{U+E04E},{U+E04F},{U+E050})`
    - `2:draw_rect()` → `draw_rect(▮,{U+E049},{U+E057},{U+E058})`
    - `3:fill_rect()` → `fill_rect(▮,{U+E049},{U+E057},{U+E058})`
    - `4:draw_circle()` → `draw_circle(▮,{U+E049},{U+E059})`
    - `5:fill_circle()` → `fill_circle(▮,{U+E049},{U+E059})`
    - `6:draw_text()` → `draw_text(▮,{U+E049},{U+E05A})`
    - `7:draw_arc()` → `draw_arc(▮,{U+E049},{U+E057},{U+E058},{U+E05B},{U+E05C})`
    - `8:fill_arc()` → `fill_arc(▮,{U+E049},{U+E057},{U+E058},{U+E05B},{U+E05C})`
    - `9:draw_poly()` → `draw_poly(▮,{U+E041})`
    - `A:fill_poly()` → `fill_poly(▮,{U+E041})`
    - `B:plot_xy()` → `plot_xy(▮,{U+E049},{U+E05D})`
  - `3:Control`
    - `1:clear()` → `clear()▮`
    - `2:clear_rect()` → `clear_rect(▮,{U+E049},{U+E057},{U+E058})`
    - `3:set_color()` → `set_color(▮,{U+E021},{U+E022})`
    - `4:set_pen()` → `set_pen(▮…)`, opening a list at the field (not read)
    - `5:set_window()` → `set_window(▮,{U+E047},{U+E044},{U+E045})`
    - `6:get_screen_dim()` → `get_screen_dim()▮`
    - `7:use_buffer()` → `use_buffer()▮`
    - `8:paint_buffer()` → `paint_buffer()▮`

### 12.12 Page layout

`Edit ▸ Page Layout` **[TI]**: `Select Layout ▸`, `Select Application` Ctrl+K, `Swap Application`,
`Delete Application`, `Delete Page`, `Group` Ctrl+4, `Ungroup` Ctrl+6. On a page with one application
`Swap Application` is disabled, and `Group` and `Ungroup` are disabled in a one-page document.

`Select Layout ▸` is a narrow column of eight pictures without text; the current layout's picture is disabled and
the first enabled one is selected when the submenu opens **[TI]**. TI's names for them (Swing component names
of the toolbar's Page Layout button, never shown) and the accessible descriptions `Layout type 1` … `Layout type
8` `[str: docfw.jar strings.properties]`:

| # | Picture                                 | Component name         |
|---|-----------------------------------------|------------------------|
| 1 | one pane                                | `butnLayout1`          |
| 2 | two panes side by side                  | `butnLayout2Vert`      |
| 3 | two panes one above the other           | `butnLayout2Horz`      |
| 4 | wide pane on top, two below             | `butnLayout3WideTop`   |
| 5 | two on top, wide pane below             | `butnLayout3WideBot`   |
| 6 | tall pane on the right, two on the left | `butnLayout3TallRight` |
| 7 | tall pane on the left, two on the right | `butnLayout3TallLeft`  |
| 8 | four panes                              | `butnLayout4`          |

There is no `Custom Split` entry in the desktop software (no string for it in any of its resources); the
dividers between panes are dragged with the mouse.

**Saved form [TI]** (one page per layout, the original Calculator in the first pane, Notes added in the others;
driver `tns-format.md` §6.3):

| Picture | `clay` | `h1`  | `h2`  | `w1`  | `w2`  | `wdgt` children                 |
|---------|--------|-------|-------|-------|-------|---------------------------------|
| 1       | `0`    | 10000 | 10000 | 10000 | 10000 | one                             |
| 2       | `1`    | 10000 | 10000 | 5000  | 5000  | left, right                     |
| 3       | `2`    | 5000  | 5000  | 10000 | 10000 | top, bottom                     |
| 4       | `3`    | 5000  | 5000  | 10000 | 5000  | three, the top pane first       |
| 5       | `4`    | 5000  | 5000  | 5000  | 10000 | three, the top left pane first  |
| 6       | `5`    | 5000  | 10000 | 5000  | 5000  | three, the top left pane first  |
| 7       | `6`    | 10000 | 5000  | 5000  | 5000  | three, the tall left pane first |
| 8       | `7`    | 5000  | 5000  | 5000  | 5000  | four, the top left pane first   |

So `clay` is the picture's number minus one. The page's application stayed in the top or left pane and its
`wdgt` came first. TI places the `wdgt` children of a three- or four-pane page clockwise from the top left pane:
`clay` 3 top, bottom right, bottom left; 4 top left, top right, bottom; 5 top left, right, bottom left; 6 left,
top right, bottom right; 7 top left, top right, bottom right, bottom left (documents written by the app with a
Notes, a Calculator and a second Notes, opened in TI 6.3 on 2026-12-05). TI keeps the free panes of a card with
fewer `wdgt` children than its `clay` has panes, and drops the extra children of a card with more (tns-format 6.3).
The app therefore stores the layout with the first application of a page waiting on Select Layout. Reading **[inferred]** from the values: in `clay` 2, 3 and 4 `h1`/`h2` are the two rows'
heights and `w1`/`w2` the width of the first pane in each row; in `clay` 1, 5 and 6 `w1`/`w2` are the two
columns' widths and `h1`/`h2` the height of the first pane in each column. A moved divider gives other values
(below).

- **New layout:** choosing a picture keeps the page's application in the first pane; the new panes are empty and
  get an application with the number keys of the `Press menu` list after a click into them **[TI]**. Nspire Desktop
  puts it into that pane and stores the applications clockwise. A card has no mark for an empty pane between two
  applications, so after the document is opened again they stand in the first panes.
- **Swap Application:** a blue circular-arrows mark appears in the focused pane; clicking the other pane swaps
  the two applications (their `wdgt` elements change places, `clay` and the sizes stay) **[TI]**.
- **Group** (Ctrl+4) on a one-application page followed by another one makes one page with `clay` `1`, the
  current page's application first and the next page's second; the next page is gone **[TI]**.
- **Ungroup** (Ctrl+6) on that page gives back two one-application pages (`clay` `0`) in the same order **[TI]**.
- **Delete Application** with the left pane of a two-pane page focused leaves the right pane's application alone
  on the page, `clay` `0`, full size **[TI]**.
- **Dividers:** the divider between two panes is dragged with the mouse; it has a grab zone of a few pixels
  (a drag 3 px beside it did nothing). Dragging the divider of a two-pane page from the middle to about a third
  saved `clay="1" h1="9500" h2="9500" w1="3531" w2="3531"` **[TI]**: `w1` follows the divider, `w2` repeats it,
  and the heights change from 10000 to 9500. Drags on a three- or four-pane page were not achieved.

#### Dividers on every layout, Select Application, Capture Page (frame, TI 6.3 on 2026-12-05)

Drags on one page of each layout, at Fit in a 1500 × 950 window (page 1000 × 665 px). The saved values are in
`tns-format.md` §6.3 **[TI]**:

- A divider is grabbed only inside the gap between panes: presses at x 900-902 and y 570 dragged, a press at
  y 575 (the lower pane's edge) dragged nothing.
- The divider across the whole page moves every pane beside it. A divider inside one row or column moves only
  that row's or column's two panes.
- Layout 8 (four panes) is a cross: its vertical divider runs through both rows, its horizontal one through both
  columns. Dragging either moves all four panes.
- `Select Application` (Ctrl+K) draws the pane's frame dark. Ctrl+C then copies the application, and Ctrl+V on
  an empty new page pastes it.
- `Capture Page` (Ctrl+J) copies the handheld screen as shown, at the zoom on screen, tab bar included: 1007 ×
  757 px at Fit (313 %). The clipboard offers PNG, BMP, JPEG and a Windows metafile.
- `Window > Show Documents in Tiles` replaces the work area and its document tabs with one tile per open
  document, left to right from the top left. A tile (about 340 × 300 px) has a title bar (document icon, name,
  restore and × buttons) over the document's handheld screen, tab bar included, at about 100 %. The current
  document's tile has a blue frame; a click on another tile makes that document current and keeps the tiles.
  The menu item then reads `Show Documents in Tabs`. The status bar's Zoom is greyed. Driver
  `_study/frame/scripts/drv-tiles.sh`, screenshots `_study/frame/run/t-*.png`.
- `File > Print...` with no printer installed shows only `No printer found. Before you can print, a printer
  must be specified.` (Wine has none), so TI's print dialog was not seen.

#### Tiles, status bar Zoom and Boldness, more dividers (frame, TI 6.3 on 2026-12-05, second round)

Driver `_study/frame/scripts/drv-split3.sh`, screenshots `_study/frame/run/s3-*.png`:

- A tile's × closes its document. A changed document asks `Save Document` first; Escape keeps it open. A tile's
  restore button goes back to the tabs with that document current. TI dims these two buttons on tiles that are
  not current.
- Zoom `−` and `+` step 10 %: Fit at 313 % gives 310, then 300; `+` from 300 gives 310, 320, 330. The Zoom combo
  is an editable field. The fit toggle is pressed while Zoom is Fit; pressing it at 330 % went back to Fit, and
  pressing it again kept 313 % as a fixed zoom.
- Boldness is greyed in the Handheld preview. In the Computer preview it starts at 150 % and `−` and `+` step
  10 %. The document stores it in `boldnessFactor` (130 after 150 → 160 → 150 → 140 → 130 and Ctrl+S). Its effect
  on the page was not seen: the page had no text.
- Dividers of layouts 4, 5 and 7 (`clay` 3, 4, 6): the values are in `tns-format.md` §6.3. A vertical drag that
  started on the main divider of layout 5 at x 650 moved the top row's divider to x 650 instead.
- `File > View Copyright Information` shows the document's rights record. TI's `Getting Started.tns` has a
  `publicdomain` entry, `Getting Started Python.tns` two `copyright` entries. Nspire Desktop shows each entry. A new
  document has none, and TI and Nspire Desktop disable the item. The app's own licence and notices are in
  `Help > About Nspire Desktop`.

#### Boldness, Page Sorter menus, print size (frame, static reading of TI 6.3's `docfw.jar`, 2026-12-12)

Read from the classes with `javap` (`_study/frame/re/`), no TI session **[TI]**:

- Boldness offers 100, 125, 150, 175 and 200 % (`BoldnessStatusBarItem`); the range is 100-200 %
  (`DocumentMode`, `getMinBoldness`, `getMaxBoldness`). The Zoom list is 100-500 % in steps of 50.
- Boldness acts in the Computer preview only. The page's applications get a page of width ÷ b by height ÷ b and
  are drawn scaled by b (`CardViewer.resizeCard`, the rendering scale). So at 150 % text and lines are 1.5 times
  as large as at 100 % and the page holds less **[inferred]**: the on-screen result was not compared. The app's
  normal boldness is 150 % (`ADocumentApplication`). Nspire Desktop draws the Computer preview at boldness ÷ 150,
  so 150 % is its own size, and new documents store 150 (vault decision of 2026-12-12). A document stored at 100
  shows its text at two thirds of that size, as TI's 100 % does.
- Page Sorter, right-click on a page: `Cut`, `Copy`, `Paste`, a separator, `Page`, `Problem` (the Insert items), a
  separator, `Delete` (`CardTreeMenu`). On a problem: the same, then `Rename` before `Delete`
  (`ProblemTreeMenu`). Keys: Ctrl+X, Ctrl+C, Ctrl+V, Ctrl+I, F2, Delete. In Nspire Desktop the problem menu's Cut,
  Copy, Paste and Delete act on the whole problem with its variables, one undo step each; a document keeps its last
  problem. One clipboard holds a page or a problem; a problem pastes after the current one **[inferred]**: TI's
  paste position was not observed.
- The status bar's `Settings` opens Document Settings on a double-click only (`SettingsStatusBarItem`); its
  tooltip is the mode summary. The Zoom and Boldness fields read a typed value as: trim, drop a trailing `%`,
  parse a number, round; a bad text keeps the value; the result is clamped to the range
  (`AdjustableStatusBarItem`).
- Print draws each page into its cell on the sheet, scaled to fit (`CardSheet.paint`): in the Handheld preview from
  the 320 × 217 page (240 less the 23 px tab bar), in the Computer preview from the size the work area shows. So
  the size on paper follows the sheet layout, not the zoom on screen. Nspire Desktop also scales each page to the
  printable area; only the picture's resolution follows the zoom shown.

#### Document tab menu, Document Settings buttons, toolbox width (frame, static reading of TI 6.3, 2026-12-21)

- **Document tab menu [TI]:** a right click on a document tab opens `Close`. With more than one document it also
  has `Close Others` and `Close All`, then `Next` and `Previous` where there is a tab on that side. TI's tab
  groups are left out.
- **Document Settings [TI]:** `Restore` asks `Restore settings to factory defaults?` (OK, Cancel) and only fills
  the fields. `Make Default` asks `Apply your settings and save them as defaults for new documents?` (OK, Cancel),
  stores the settings in the document and as the default of new documents, then closes the dialog.
- **Group [TI]:** joins pages up to four applications in all. Two applications get `clay` `1`, three get `6` (a
  tall pane on the left) and four get `7`, each split in the middle.
- **New DataQuest page [TI]:** opens in the Meter view. The first one of a problem brings an empty run, `run1` with
  the columns `x` and `y`. **[inferred]:** a later page graphs the newest run and lists the columns of every run.
- **Page Sorter:** a page's picture is the page as it was last shown. A page not shown yet is drawn from what it
  stores, and only while it is in sight. Graphs, Geometry and Data & Statistics pages are drawn by their own views.
- **Ours:** `Alt` with a menu's letter opens it. When a menu closes, the keyboard goes back to where it was. With
  no document open the keyboard is in the file list. The Documents Toolbox gets wider for a tab that needs it
  while that tab shows; its five buttons keep their places.

### 12.13 Notes

**Menu [TI]** (labels `[str: phoenix/ntpd]`; the strings put a tab before a shortcut, `Math Box\t (Ctrl+M)`,
shown as `Math Box (Ctrl+M)`). In Notes the submenu items have icons too.

- `1:Actions`: `1:Evaluate (Enter)`, `2:Approximate (Ctrl+Enter)`, `3:Evaluate & Replace`, `4:Deactivate`,
  `5:Deactivate All`, `6:Activate`, `7:Activate All`. With the caret in text, 1-4 and 6 are disabled. TI's table
  also has `Evaluate Selection (Enter)`, `Approximate Selection (Ctrl+Enter)`, `Deactivate Selection` and
  `Activate Selection` for a selection `[str: phoenix/ntpd]`.
- `2:Templates`: `1:Q&A`, `2:Proof`, `3:Default` (disabled on a default page), `4:Hide Answer (Q&A)` (disabled
  outside a Q&A page; `Show Answer (Q&A)` is the other state `[str: phoenix/ntpd]`).
- `3:Insert`: `1:Math Box (Ctrl+M)`, `2:Chem Box (Ctrl+E)`, `3:Shape ▸`, `4:Comment ▸`, `5:Slider`. With a
  selection the first reads `Convert to Math Box (Ctrl+M)` `[str: phoenix/ntpd]`.
- `4:Format`: `1:Format text...`, `2:Line color` (disabled for text and for a shape), `3:Fill color`, `4:Text color`.
- `5:Math Box Options`: `1:Math Box Attributes...`, `2:Show Warning Info...`, `3:Show Error...`, all disabled
  outside a math box.
- `6:Calculations`: `1:Define Variables ▸`, `2:Number ▸`, `3:Algebra ▸`, `4:Calculus ▸`, `5:Probability ▸`,
  `6:Statistics ▸`, `7:Matrix & Vector ▸`, `8:Finance ▸`.

**Context menu [TI]** (right-click on text): `1 Cut`, `2 Copy`, `3 Paste`, `4 Delete`, `5 Format text...`,
`6 Color ▸`, `7 Insert Math Box`, `8 Insert Chem Box`, `9 Actions ▸`, `A Select Variable ▸`, and more below
(the list scrolls).

**Format bar with Notes [TI]:** wrench `▾` (menu) | fill colour `▾` | line colour `▾` (disabled for text) | text
colour `▾` | font list (`TI-Nspire Sans`, `TI-Nspire`; text uses `TI-Nspire Sans`, math boxes `TI-Nspire`) |
size list (`7`, `9`, `10`, `11`, `12`, `16`, `24`; default `11`) | `A+` (next size up: 11 → 12) | `A−` (next
size down: 11 → 10) | bold | italic | underline | superscript | subscript | strikethrough. Setting subscript
clears superscript. The fill palette is a `None` button over a 5 × 3 grid of swatches; the text palette is the
same grid without `None`, the current colour framed. Grid order, with TI's names `[str: phoenix/syst]`:

| Row | Swatches                                        |
|-----|-------------------------------------------------|
| 1   | Navy, Blue, Brown, Red, Magenta                 |
| 2   | Green, Dodger Blue, Orange, Yellow, White       |
| 3   | Light Gray, Medium Gray, Gray, Dark Gray, Black |

The palette shows no names; `Edit ▸ Color ▸` (`Colour ▸` on this install) has `Fill Color ▸`, `Line Color ▸`
and `Text Color ▸`; `Text Colour ▸` lists the fifteen colours in the palette's order as named items with a
swatch, the current one checked (`✓ Black`); the other two were not opened. The values each colour is saved
as are tabled in `tns-format.md` §7.1.

**Math box [TI].** Ctrl+M (or `Insert ▸ Math Box`) inserts a box drawn with a dashed frame. Enter evaluates:
input blue, the symbol `▸`, result green; the caret then moves into a new empty box in a new paragraph. Ctrl+Enter
approximates. A deactivated box is drawn on a grey background and keeps its result until its input changes.
`Math Box Options ▸ Math Box Attributes...` opens the in-page dialog `Math Box Attributes (Current)`:

- `Input & Output:` choice: `Show Input & Output` (default), `Hide Input`, `Hide Output`, `No Calculation`.
- `Insert Symbol:` choice: `None`, `▸` (default), `=`, `≠`, `≈`, `≅`, `⇒` (the strings table also has `≡`). With `None`
  the input and the result stand side by side.
- `Display Digits:` choice: `Auto` (default), `Float`, `Float 1` … `Float 12`, `Fix 0` … `Fix 12`.
- `Angle:` choice: `Auto` (default), `Radian`, `Degree`, `Gradian`.
- Checkboxes `Wrap expressions` and `Show warning indicator`, both checked; buttons `OK`, `Cancel`.
- A choice opens as a list under the field, its `▸` turning into `▾`; Display Digits shows six rows and a
  scrollbar.
- With `Wrap expressions` a long result goes on in the next line. It breaks before a `+`, and the next lines start
  under the first sign of the result. Without it the result keeps one line, cut at the edge of the page. A long input
  then shows its start, and its end while the caret is there.
- When the input and the result do not fit in one line, the result stands under the input.
- A long whole number (`100!`) has no place to break: TI cuts it at the edge of the page.

**Chem box [TI].** Ctrl+E (or `Insert ▸ Chem Box`): typed `H2O+O2` becomes `H₂O + O₂` (subscript digits,
spaces around `+`); nothing is evaluated.

**Templates [TI].** `Q&A` turns the page into a `Question` heading over a text area and an `Answer` heading
with a circled chevron at the right over a second text area; Tab does not move between them (a click does).
`Templates ▸ Hide Answer (Q&A)` greys the `Answer` heading, flips the chevron and removes the answer area. `Proof`
makes a two-column table headed `Statements` and `Reasons`; Tab moves from a statement to its reason. On a Q&A
page `Templates ▸ 1:Q&A` is disabled and `3:Default` enabled. `Insert ▸ Image...` is disabled on a Q&A page, and
Ctrl+I does not insert a page from inside a template field (`Insert ▸ Page` does).

**Comments [TI].** `Insert ▸ Comment ▸` `1:Teacher`, `2:Reviewer` (with icons). `Teacher` puts a bold
`[Teacher: ` and ` ]` around the caret in the text line; what is typed goes between them in the normal format.

**Shapes [TI].** `Insert ▸ Shape ▸` `1:Angle`, `2:Triangle`, `3:Circle`, `4:Line`, `5:Segment`, `6:Ray`,
`7:Vector`. `Angle` inserted an angle sign at the caret as a character of the text (clicks on the page drew
nothing); all seven are described in 12.13.1. The Format commands change the selected part of the text in a shape. The
mark grows with the text, and takes its look where the whole text has one.

**Image [TI].** `Insert ▸ Image...` opens a file dialog titled `Insert image`; the image is placed at the caret
at its own size. Clicking the image selects it (saved as `isSelected="1"` with a `<cursorWidget/>`); a drag from
its lower right corner did not resize it (a slower drag did: 12.13.1).

Saved forms of all of these: `tns-format.md` §7.1.

#### 12.13.1 Notes, sixth run [TI]

Screenshots and saved copies: `_study/notes/run/o6-*.png`, `_study/notes/docs/zzobs-notes6-N.tns`.

- **Fonts and sizes.** `A+` at 24 and `A−` at 7 change nothing. With a selection of two sizes the size box is
  empty and `A+` changes nothing. A new paragraph keeps the font of the paragraph before it.
- **Shapes.** Each shape is drawn at the caret, and what is typed next goes into it; Right leaves it. `Angle`,
  `Triangle` and `Circle` put `∠`, `Δ` and `⊙` before the text. `Line`, `Segment`, `Ray` and `Vector` draw `↔`,
  a bar, `→` and `→` over the text.
- **Reviewer comment** is drawn as the Teacher comment, with `[Reviewer: `.
- **Proof.** The page is a table with the headings `Statements` and `Reasons`, one text area each. Tab moves the
  caret to the end of the other column, and Enter adds a line in the current column. A statement and a reason
  are not linked into a row.
- **Templates.** On a Q&A page, `Templates ▸ Default` asks nothing: the page becomes plain text with the
  question's lines, then the answer's.
- **Image.** A click selects the image; no handles are drawn. A drag from its lower right corner resizes it in
  both directions; a drag from its right edge changes only its width. Its context menu: `1 Cut`, `2 Copy`,
  `3 Delete`, `4 Deselect`, `5 Name Image`.
- **Edit ▸ Colour ▸.** `Fill Colour ▸` lists the fifteen colours, then `None` (checked when there is no fill,
  drawn as a red diagonal). `Line Colour ▸` is disabled on text.
- **Format ▸.** `3:Fill color` and `4:Text color` open an in-page panel titled `Fill Color` or `Text Color`: the
  5 × 3 swatch grid, and for fill a `None` button below it. `1:Format text...` opens an in-page panel `Format
  Text` with a close button: the font list, the size list, then `Bold`, `Italic`, `Underline`, `Superscript`,
  `Subscript` and `Strikethrough` buttons in two rows of three.
- **Context menu on selected text:** `1 Cut`, `2 Copy`, `3 Paste`, `4 Delete`, separator, `5 Format text...`,
  `6 Color`, separator, `7 Convert to Math Box`.

#### 12.13.2 Notes and Python commands, read from TI's program [TI]

Student Software 6.3.0.119, read from the program and not seen on its screen, unless a line says otherwise.

- **Python editor, `Actions ▸ Open...`** is a list over the middle of the application with the programs of the
  document. It does nothing in a document without programs. A program that has an editor in the problem shows
  there. Another one opens in a new editor.
- **`Actions ▸ Close`** deletes the application when the program is saved. With unsaved changes the dialog `Close`
  asks `Do you wish to save your changes?` with `Yes` (default), `No` and `Cancel`. The app stores a program while it
  is typed, so it asks nothing. The program stays in the document, and `Open...` lists it.
- **`Actions ▸ Settings...`** has one list, `Font Size`, with 7, 9, 10, 11 (default) and 12. The Handheld view and the
  Computer view keep a size each. The Shell uses the same size.
- **`Install as Python module`** is in the menus of the editor and of the Shell. In the Computer view TI only says that
  the feature needs the handheld or the Handheld view.
- **`ti_system`** has five names that no menu lists: `clock()` (seconds), `wait(seconds)`, `escape()` (the key read is
  `esc`), `sys_color(red, green, blue)` (the drawing colour) and `isFloat`. `ti_hub` has `io`, `serial` and four
  `onboard_…` devices that no menu lists.
- **Pictures** wider than 845 pixels or higher than 573 are scaled down on `Insert ▸ Image...`: first to the width,
  then to the height. Smaller ones keep their size.
- **`Show Warning Info...` and `Show Error...`** show the warnings and the error of the current math box again. They are
  off for a box without any. The codes of the warnings are stored with the result (`out/warn`, tns-format §7.1).
- **Math boxes that Notes does not run.** Before it evaluates a box, TI looks for `Lock` and `UnLock`, `Prgm` and
  `EndPrgm`, `ClearAZ`, and a `Define` without `name=` or `name(…)=` after it. For each it shows a notice in a dialog
  `Error` and leaves the box as it is.

#### 12.13.3 Notes boxes and Python drawings on TI's screen [TI]

Student Software 6.3.0.119, Handheld page size, 2026-12-21.

- **An evaluated math box** shows its input in blue and its result in green. A name that holds a value is bold and
  upright. This app does the same, in shades that also read well on a dark page.
- **Keys of a box.** Right in the text before a box goes into it, and Right behind its last character leaves it. Tab and
  Escape leave it to the right too. Left at the start of a box that starts a line goes to the end of the line above. Up
  goes into the box of the line above. Enter in a box with nothing after it runs it and opens an empty box in a new
  paragraph; in a box in the middle of the page the caret stays. Backspace in an empty box removes the box. A click
  elsewhere leaves an empty box on the page.
- **A changed input** loses its result at the first typed character. Enter or `Actions ▸ Evaluate` gives the new one.
  Both are so in a deactivated box too, which stays deactivated. In TI the old input typed again does not bring the
  result back; here it does.
- **A variable set elsewhere.** A box `a:=5` keeps only `a`, with the new value, when another box, the Calculator or
  `DelVar` changes `a`. `:a:=5` becomes `:a` and `7→c` becomes `c`; the document stores the new text. A box that sets
  the variable to the value it has already changes no other box. `Define f(x)=…` stays. Boxes that read the variable
  show their new results at once. A box that counts on itself (`n:=n+a`) runs once when `a` changes.
- **A function without end in a box** (`While true`), in Nspire Desktop, not observed in TI: F12 stops it, and so does
  Esc after Enter in the box, which then shows the error `Break`. A box that runs because its page is drawn, a document
  opens or a variable changes stops after 10 seconds.
- **Opening a document** runs the evaluated boxes again, without a change to save. The box wins over the stored variable:
  with `a:=5` in a box and 10 stored for `a`, a box `a+1` shows 6. A box `a+1` stored with an old result shows the
  result of now.
- **Commands in a box.** `DelVar c`, `OneVar {1,2,3}` and a program call run and show `Done`. The notices of 12.13.2 have
  the title `Error`.
- **An empty box** shows a dashed rectangle, as an empty field does.
- **A result with a warning** has a yellow triangle behind it, inside the box: `ln(x)-ln(x) ▸ 0`. A click on it opens the
  dialog `Warning` with the text and `OK`, as `Show Warning Info...` does. `1/0` is `undef` without a warning. In the Calculator the triangle stands left of the entry.
- **Copy** gives other programs plain text: ` ▸ 0` follows an evaluated box, `1/4` is `((1)/(4))`, `x²` is `x^(2)`.
  A result copied in the Calculator and pasted in Notes text is a math box, and in a box it is part of its input. Plain
  text of another program stays text; in a box its lines are joined. A picture of another program comes in at its size.
- **`Line Color`** is disabled while the caret is in text or in a math box.
- **Python drawings.** The 13 symbols of `plot_xy` are bitmaps around the point: filled and open circles of radius 2
  (1, 2), a filled and an open 3 × 3 square (3, 4), `×` and `+` (5, 6), one pixel (7), and filled and open circles of
  radius 3 (8, 9), 5 (10, 11) and 7 (12, 13). `draw_poly` does not close the outline. Pens are 1, 3 and 5 pixels wide.
  A dot is as long as the pen is wide, a dash three times that, and a gap twice. Lines end flat.
- **Errors of `ti_system`.** `recall_value` and `recall_list` raise `TypeError: Variable does not exist`, and
  `recall_list` of a number raises `TypeError: Variable must be a list`. `store_list` does not store a tuple.
- **`set_window` with a minimum that is not below its maximum** shows a dialog with the title `Error` in TI and ends the
  program there, past every `except`. Nspire Desktop raises a `ValueError`.
- **Python `Actions ▸ Close`** deletes the page of the editor and keeps the program in the document. After changes that
  `Check Syntax & Save` did not store, the dialog `Close` asks first (`Yes`, `No`, `Cancel`), and `Create Copy...` and
  `Rename...` are disabled.
- **Python `Actions ▸ Settings...`** is a dialog `Settings...` with the list `Font Size`, `OK` and `Cancel`. `Open...`
  marks the current program in its list.

### 12.14 Items of the app's "Not verified against TI" list settled here

| Item (`crates/nspire-desktop/README.md`)                    | What TI 6.3 does **[TI]**                                                                                                                                                       |
|-------------------------------------------------------------|---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| Layout names; `clay` 1 left/right, 2 top/bottom             | The menu shows pictures only (12.12). `clay` 1 is left/right and 2 top/bottom; all eight codes in 12.12                                                                         |
| Group joins the current page with the next one              | Yes; the next page's application becomes the second pane                                                                                                                        |
| Remaining application of a deleted pair moves to slot one   | Yes; the page becomes one pane                                                                                                                                                  |
| Python: Rerun Last Program and Clear History in Tools       | Yes, in the Shell's `Tools`, with `Go to Python Editor`, `Run...`, `Reinitialize Shell`, `dir()`, `From PROGRAM import *...`, `Install as Python module`                        |
| Python: Variables lists every global name                   | The Shell's `Variables` has two submenus, `Vars: Last Run Program` and `Vars: All`; the editor has no Variables item                                                            |
| Python: Check Syntax & Save                                 | On a program that compiles: the header reads `<name>.py saved successfully`, no dialog                                                                                          |
| New dialog: `Type:`, `Blank Program`, first lines, caret    | `Type:` and `Blank Program` confirmed; nine types; each type's text in 12.11 (a header comment and rules around the imports, not only one import); caret on the empty last line |
| Variables menu does not open without variables              | It opens: the toolbar `var` button and `Recall Definition` show a list with a grey `<none>`                                                                                     |
| Unit Conversions: units, categories                         | TI's list is in `docs/catalog.tsv` (tab `Units`: 27 categories, 156 entries with descriptions)                                                                                  |
| Math Templates palette                                      | The grid shows 25 of the 28 catalog records in their order, with TI's names; insert forms, start fields and wizard dialogs in 12.9                                              |
| Structural editor: Tab order, `∑` starts in the body        | Templates inserted from the menu start in the variable field (derivative, limit, sum, product) or the lower limit (integral), not in the first linear argument (12.8)           |
| Notes: deactivated box `active="false"`, keeps its result   | Yes; drawn on a grey background                                                                                                                                                 |
| Notes: subscript and superscript exclude each other         | Yes                                                                                                                                                                             |
| Notes: labels in Format and Actions menus                   | TI's Format menu is `Format text...`, `Line color`, `Fill color`, `Text color`; bold … strikethrough are format bar buttons only. Actions as in 12.13                           |
| Notes: what an evaluated box stores                         | `out/full` and a read-only result node (`tns-format.md` §7.1)                                                                                                                   |
| Insert Image: title, filter, stored size                    | Title `Insert image`; stored at its own size (64 × 48 stayed 64 × 48); filter not read                                                                                          |
| Q&A pages: `Answer` heading, `qah`                          | Headings `Question` and `Answer`; `Hide Answer (Q&A)` sets `qah="1"` and hides the answer                                                                                       |
| Install as Python Module                                    | TI's label is `Install as Python module` (lower-case m), in the editor's `Actions` and the Shell's `Tools`                                                                      |
| Notes formats `fst` 2 italic, `feun` `fest` `fesub` `fesup` | Confirmed (`tns-format.md` §7.1)                                                                                                                                                |

Not looked at: the New Folder numbering, Remove Border on saved captures, computer-to-computer drag, the
read-only marker, Paste of pages and GUIDs, Convert to, renaming a problem, the Python drawing screen and keys,
the Calculator's history keys and `Ans`.

### 12.15 Graphs

Observed 2026-12-05 on a Handheld page with default settings. Labels as shown; `▸` opens a submenu. Strings:
`[str: phoenix/geog]`. Saved forms: `tns-format.md` (Graphs).

**Menu [TI].**

- `1:Actions`: `1:Pointer`, `2:Select ▸` (`1:Region`, `2:Image`, `3:Grid`), `3:Hide/Show`, `4:Attributes`,
  `5:Set Conditions`, `6:Delete all`, `7:Text`, `8:Coordinates and Equations`, `9:Calculate`, `A:Redefine`,
  `B:Insert Slider`, `C:MathDraw`.
- `2:View`: `1:Graphing` (disabled while current), `2:Plane Geometry`, `3:3D Graphing`, `4:Hide Analytic Window`
  (disabled), `5:Hide Axes`, `6:Grid ▸`, `7:Show Entry Line (Ctrl+G)`, `8:Hide Axes End Values`,
  `9:Hide Object Selection Guides`.
- `3:Graph Entry/Edit`: `1:Function`, `2:Relation`, `3:Equation Templates ▸`, `4:Parametric`, `5:Polar`,
  `6:Scatter Plot`, `7:Sequence ▸` (`1:Sequence`, `2:Custom`), `8:Diff Eq`.
- `Equation Templates ▸`: `1:Line ▸` (`y=m·x+b`, `x=c`, `a·x+b·y=c`), `2:Parabola ▸` (`y=a·(x-h)²+k`,
  `y=a·x²+b·x+c`, `x=a·(y-k)²+h`, `x=a·y²+b·y+c`), `3:Circle ▸` (`(x-h)²+(y-k)²=r²`, `a·x²+a·y²+b·x+c·y+d=0`),
  `4:Ellipse ▸` (not read), `5:Hyperbola ▸` (`(x-h)²/a²-(y-k)²/b²=1`, `(y-k)²/a²-(x-h)²/b²=1`), `6:Conic ▸`
  (`a·x²+b·x·y+c·y²+d·x+e·y+f=0`). Each item has a small picture of its curve.
- `4:Window / Zoom`: `1:Window Settings...`, `2:Zoom – Box`, `3:Zoom – In`, `4:Zoom – Out`, `5:Zoom – Standard`,
  `6:Zoom – Quadrant 1`, `7:Zoom – User`, `8:Zoom – Trig`, `9:Zoom – Data`, `A:Zoom – Fit`, `B:Zoom – Square`,
  `C:Zoom – Decimal`.
- `5:Trace`: `1:Graph Trace`, `2:Trace All`, `3:Trace Step...`, `4:Path Plot ▸` (`1:Function`, `2:Parametric`,
  `3:Polar`, `4:Path Setup...`), `5:Geometry Trace`, `6:Erase Geometry Trace` (disabled).
- `6:Analyze Graph`: `1:Zero`, `2:Minimum`, `3:Maximum`, `4:Intersection`, `5:Inflection`, `6:dy/dx`,
  `7:Integral`, `8:Bounded Area`, `9:Analyze Conics ▸` (`1:Center`, `2:Vertices`, `3:Foci`, `4:Axes of Symmetry`,
  `5:Directrix`, `6:Asymptotes`, `7:Radius`, `8:Eccentricity`, `9:Latus Rectum`).
- `7:Table`: `1:Split-screen Table (Ctrl+T)`, `2:Remove Table (Ctrl+T)` (disabled without a table).
- `8:Geometry`: `1:Points & Lines ▸` (`1:Point`, `2:Point On`, `3:Point by Coordinates`, `4:Intersection
  Point(s)`, `5:Line`, `6:Segment`, `7:Ray`, `8:Tangent`, `9:Vector`, `A:Circle arc`), `2:Shapes ▸` (`1:Circle`,
  `2:Triangle`, `3:Rectangle`, `4:Polygon`, `5:Regular Polygon`, `6:Ellipse`, `7:Parabola`, `8:Hyperbola`,
  `9:Conic by Five Points`), `3:Measurement ▸` (`1:Length`, `2:Area`, `3:Slope`, `4:Angle`, `5:Directed Angle`),
  `4:Construction ▸` (`1:Perpendicular`, `2:Parallel`, `3:Perpendicular Bisector`, `4:Angle Bisector`,
  `5:Midpoint`, `6:Locus`, `7:Compass`, `8:Measurement transfer`), `5:Transformation ▸` (`1:Symmetry`,
  `2:Reflection`, `3:Translation`, `4:Rotation`, `5:Dilation`).
- `9:Settings...`: `1:Settings...`.

**Entry line [TI].** A new page shows the entry line at the top: a checkbox (show or hide the graph), the
prompt `f1(x)=` and a list button at the right. Enter draws the graph, hides the entry line and selects the graph
(drawn thick). Ctrl+G shows the entry line again with the next free name (`f13(x)=` after f12) and an empty
box. Up steps back through the graphs (`f12(x)=x²/4-5`, its box ticked and filled with its colour, the name
bold); Down steps forward to the new one.
A name is free when neither the page nor the problem uses it. So the second Graphs page of a problem
starts with `f2(x)=`; Up shows the `f1` of the first page, and Enter draws it on the second page too. A new expression
for `f1` changes every page that draws it, also when the Calculator stores it.
Graphs take seven colours in turn: blue, red, black, magenta, green, orange, brown. Each graph
gets a label `f1(x)=x²` in its colour, as 2D math, next to the curve. The axes show the four end values (`10`,
`−10`, `6.67`, `−6.67`), the tick step next to the origin (`1`) and the names of the axes at their ends (`x`, `y`, or
the names that the document stores). Ctrl+A in the entry line also selects the
prompt.

**Dialogs [TI].**

- `Window Settings`: `XMin:`, `XMax:`, `XScale:` (choice `Auto ▸`), `YMin:`, `YMax:`, `YScale:` (`Auto ▸`),
  `OK`, `Cancel`. An inverted range gives `Error: Invalid value(s).  Minimums must be smaller than maximums`
  `[str: phoenix/geog]`.
- `Graphs & Geometry Settings` (`9:Settings...`): `Display Digits:` (`Float 4`), `Graphing Angle:` (`Auto`),
  `Geometry Angle:` (`Degree`), `Grid:` (`No Grid`), checkboxes `Automatically hide plot labels` (clear) and
  `Show axes end values` (checked), more below a scroll, `OK`, `Cancel`.
- `Trace Step`: `Trace Step:` (`Automatic ▸`), `OK`, `Cancel`.
- Entering an expression with an undefined variable (`e^(x)` pasted as text) opens `Create Sliders`.

**Zoom [TI].** In and Out need a click on the page: the click is the new centre, the window halves or doubles.
Box needs two clicks. The others act at once. The window each item gives is in `tns-format.md` (Graphs). A drag
on the background pans: the graph follows the pointer.

**Trace [TI].** `Graph Trace` puts a trace point (a circle crossed by an X) on f1 at x = 0 and shows
`f1: ( 0 , 0 )` at the bottom right in the graph's colour, Float 4. Right and Left move by 0.3 on the standard
window; Up goes to the next graph at the same x. A step that crosses a zero or an extremum of the traced graph
stops there, and a yellow tooltip says `zero`, `minimum` or `maximum`; the next step goes on along the 0.3 grid.
Intersections do not stop it. Arriving on a graph (start, Up, Down) within half a step of such a point snaps to
it. A point outside the window pans the window so the point is a tenth of the window inside the edge it passed
(x = 10.2 on −10…10 gives −7.8…12.2). Typing a number opens `x=` beside the point; Enter moves there. Escape
ends the trace. Ctrl+G does not mark the document changed and is no undo step; the save writes `vis`.

**Analyze Graph [TI].** A box at the bottom left asks `graph?` (the graph under the pointer is drawn thick and
named, `graph f1`), then `lower bound?` and `upper bound?` (a dotted vertical line follows the pointer);
Intersection and Bounded Area ask `2nd graph?`, dy/dx asks `position?`. The result is a black point with its
coordinates `(3.142, 0)` below right of it; dy/dx, Integral and Bounded Area show a number, the last two over a
grey area. Saved forms: `tns-format.md` (Graphs).

**Entry line and Trace by graph type [TI].** Observed on 2026-12-12 (`_study/graphs/s6/`).

- Up and Down step through the name slots of the entry line's type, defined or not: from `f2(x)=` Up shows f1,
  then `f99(x)=`. They never cross to another type.
- A parametric entry is `x1(t)=` over `y1(t)=` over `0≤t≤6.28 tstep=0.13`; a polar one `r1(θ)=` over
  `0≤θ≤6.28 θstep=0.13`. The range shows two decimals. Down in the x row moves to the y row.
- Trace's Up and Down go through all graph types in construction order. A parametric graph shows
  `x1,y1: ( 0.9914 , 0.1305 ), t= 0.1309`, a polar one `r1: ( 1.013 , 0.3465 rad )`. Arriving on such a graph
  takes its point nearest the trace point. Right moves t by a 64th of the range to one digit (0.1).
- Graph Trace starts where the last trace ended.
- With one function graph on the page, Zero and dy/dx take it without asking `graph?`. Parametric and polar
  graphs are not analyzed. dy/dx ends after one result.

**Table, View items and Delete all [TI].** Observed on 2026-12-12 (`_study/graphs/s5/`, `s7/`).

- Ctrl+T splits the page: the graph at the left, a function table at the right. Its head row reads `x,t,θ` and
  `f1(x):=` with a `▾`, the body `sin(x)` below in the graph's colour. Rows show `1.` `0.841471` (Float 6). A
  second Ctrl+T joins the page again.
- View ▸ `6:Grid ▸` lists `1:No Grid`, `2:Dot Grid`, `3:Lined Grid`; the current one is grey. The grid is light
  grey at the tick steps.
- View ▸ Hide Axes hides the axes, their end values and tick steps. Hide Axes End Values hides the four end values
  only.
- Actions ▸ Delete all asks `Delete all` / `Are you sure you want to delete everything?` with `Yes` (default) and
  `No`. Yes removes every graph and object and the graphs' variables; the grid and the window stay.
- Trace ▸ Trace All draws a dotted vertical line at the traced x and a trace point on every function graph. The
  bottom right lists one line per graph in its colour: `f1: ( 0.3 , 0.2955 )` over `f2: ( 0.3 , 0.5 )`. Right
  and Left move x by the trace step.

#### 12.15.1 Sequences, equation templates and differential equations

Observed on 2026-12-21 (`_study/graphs/s9/`). Strings: `[str: phoenix/geog]`.

**Sequence entry [TI].**

- Three rows after the box: `u1(n)=`, `Initial Terms:=` and `1≤n≤99 nstep=1`. A brace joins the first two.
- Two or more initial terms are typed `1,1`. `{1,1}` gives `Error` / `Invalid initial terms`, and the line stays.
- The graph is a dot per term in the graph's colour. The dot of each initial term is green.
- Trace goes from term to term and shows `u1: ( 3 , 4.75 ), n= 3`.
- `Custom` has the rows `p1` `x←`, `y←` and `1≤n≤99 nstep=1`. Each field takes only a sequence name, `u1` or
  `u1(n)`; all else gives `Invalid input.` and an example. The page shows a dot per n at (`u1(n)`, `u2(n)`) and the
  label `p1:(u1(n),u2(n))`. The sequences need not be on the page yet. The colour counts the Custom plots alone.

**Equation Templates [TI].** The entry line shows the box, `e1`, a small picture and the equation with a dotted box
for each number. Tab goes through the boxes in the order of the equation (ellipse: h, a, k, b). `a` = 0 in a fraction
gives `Error` / `Denominator cannot be zero`. The label is the equation without `−0` and `+0`: `x^2/2^2-y^2/1^2=1`.

**Diff Eq entry [TI].**

- `d1:`, a ticked box, `y1'=` with a boxed field and `...` (Edit Parameters). The second row is
  `(x₀,y1₀): ( <x> , <y> )` with a button that adds a row.
- Tab goes to the expression, `...`, x, y and the add button.
- Enter without an initial condition draws the slope field and hides the line. The field has 14 grey segments
  across; each is about 60 % of a cell long.
- With (0,1) for `y1'=0.2*y1` the page also shows the solution, a large dot on the condition and the label `y1_1`.
- A page has one system: the next `Diff Eq` shows `d2:` `y2'=` with the same x₀. Enter without its y₀ gives `Error` /
  `Wrong number of initial conditions`.
- `...` opens `Differential Equation`. Its fields are `Solution Method` (Euler, Runge-Kutta), `Iterations Between
  Plot Step`, `Field` (None, Slope, Direction), `Axes` (Default (x and y), Custom), `x←`, `y←`, `Plot Start`,
  `Plot End`, `Plot Step` and `Field Resolution`. Return is OK. This app computes with TI's methods but keeps no
  solution variables (`de1.x_01`).
- Runge-Kutta has `Error Tolerance` in the place of the iterations. `x←` and `y←` are grey without custom axes, and
  `Axes` too for one equation. Custom starts with y1 and y2; the label of a solution is then `(y1_1,y2_1)`.
- Trace shows `y1_1: ( 0 , 1 ), x= 0`.
- TI's add button opens `Edit Initial Conditions`, four rows of x₀ and y1₀. This app adds a row to the entry instead.

**Analyze Conics [TI].** The pointer on a conic shows it thick with `equation plot e1` beside it. A click puts the
item's parts on the page; a click on nothing does nothing. Centre, vertices and foci are black points with their
coordinates, and show under the pointer before the click. Asymptotes are blue lines with their equations
(`y=−1/2*x`). For `Radius` the click sets where the radius ends. The value follows the pointer in grey until a second
click or Enter places it.

Of two parts the right one comes first, of two latus recta the left one.
A latus rectum has its length beside it (`8/3 u`). A parabola has no centre, and one vertex, focus, axis, directrix and
latus rectum. The texts are exact in the Auto setting (`√(13)+1`, `x=1-9*√(13)/13`, `y=−2/3*x+8/3`). TI draws the
coordinates of a point as math; this app writes them in one line.

**One graph with the pointer.** A click picks a graph, or a result of Analyze Graph; the graph shows thick. Delete or
Backspace takes it off the page with its results, and the function goes from the problem unless another page draws it.
Edit ▸ Color ▸ Line Color colours it with its label. A right-click, the Menu key and Shift+F10 open its menu (12.21).

**Labels.** A drag with the pointer moves a graph's label. It keeps its offset from the graph's point.

**Domains.** `f1(x)=x^2|x>0` and `f1(x)=x|0<x<3` draw only where the condition holds, and Trace shows `undef` outside.
A relation may be limited in the same way: `x>1 and y<2` fills the common region and draws the line x = 1 only **[TI]**.
Relations with `or` and chains (`-2<x<3`) are refused **[TI]**.

**Slow graphs.** Graphs that take more than a few milliseconds are worked out beside the window. While the page moves,
their last picture moves with it. A costly relation shows a coarse picture first, and stays coarse when the page's
relations need more than some seconds.

**Pictures [files].** A picture lies behind the graphs. Its place and size are parts of the page's width and height.
In this app a new picture keeps its proportions and fits the page. `Select ▸ Image` picks it: a drag moves it, a drag
of its lower right corner resizes it, and Backspace removes it.

**Zoom – Decimal [TI].** It gives −32…32 while the entry line shows and −31.95…31.95 without it.

**Backspace [TI].** In an empty function entry it starts a relation entry with `y<`.

### 12.16 Lists & Spreadsheet

Observed in TI 6.3.0.119 on a Handheld page at 313 % zoom (`_study/spreadsheet/run/`) **[TI]**.

**Grid.**

- Four columns, A to D, and five rows show at the default width (68 handheld pixels).
- The top row holds the column letter in a grey box at the left of the cell, then the list name (`A xs`).
- The second row is the formula row. Its row header shows `=`.
- Row numbers stand in a grey column at the left. Numbers are right-aligned in their cells.
- The current cell has a thick blue frame. A selected column has its letter box filled blue and a blue frame.
- Under the grid is an entry line: a dark box with the current cell (`A4`; `A` on the name and formula rows), the
  cell's contents, then `◀` and `▶`.

**Keys.**

- Enter stores the cell and moves down one row.
- Up from row 1 goes to the formula cell, then to the name cell, then selects the whole column. Down from the
  selected column goes back to the name cell.
- Enter on the name cell stores the name and moves to the formula cell.
- Enter on a formula cell starts the edit with `=` already typed.
- A formula with a syntax error opens the in-page dialog `Syntax Error` with the text `Syntax` and `OK`.
- Pasted `a[]` becomes the column-reference template `a[⬚]`.
- An empty row inside a named column shows `_`.
- Naming a second column after a list a column of the page already holds opens `Link Error` with the text
  `Cannot link to same list/variable twice` and `OK`. The column stays unnamed.

**Application menu.** Walked with the cursor on the formula cell of column B; the second level on cell A2.
Which items are grey depends on the cell: on A2, `Fill` is active and `Clear Data` grey.

- `1:Actions` (lightning icon): `1:Move Column`, `2:Resize ▸`, `3:Select ▸`, `4:Go To (Ctrl+G)`,
  `5:Recalculate (Ctrl+R)`, `6:Sort`
- `2:Insert` (dashed box): `1:Insert Cell`, `2:Insert Row`, `3:Insert Column`; the first two are grey on a
  formula cell
- `3:Data` (`1,3,5`): `1:Generate Sequence`, `2:Data Capture ▸`, `3:Fill` (grey), `4:Clear Data`, `5:Random ▸`,
  `6:List Math ▸`, `7:List Operations ▸`, `8:Summary Plot`, `9:Quick Graph` (grey)
- `4:Statistics` (x̄): `1:Stat Calculations ▸`, `2:Distributions ▸`, `3:Confidence Intervals ▸`, `4:Stat Tests ▸`
- `5:Table` (grid): `1:Switch to Table (Ctrl+T)`
- `Actions ▸ Resize`: `1:Resize Column Width`, `2:Maximize Column Width`, `3:Minimize Column Width`,
  `4:Resize Row Height` (grey)
- `Actions ▸ Select`: `1:Select Row`, `2:Select Column`, `3:Select Formula Range` (grey)
- `Data ▸ Data Capture`: `1:Automatic`, `2:Manual`
- `Data ▸ Random`: `1:Number`, `2:Integer`, `3:Binomial`, `4:Normal`, `5:Sample` (no Seed)
- `Data ▸ List Math`: `1:Minimum`, `2:Maximum`, `3:Mean`, `4:Median`, `5:Sum of Elements`,
  `6:Product of Elements`, `7:Sample Standard Deviation`, `8:Sample Variance`, `9:Population Standard Deviation`,
  `A:Population Variance`
- `Data ▸ List Operations`: `1:Cumulative Sum List`, `2:Difference List`, `3:Augment`,
  `4:Convert Matrix to List` (grey), `5:Left`, `6:Mid`, `7:Right`
- `Statistics ▸ Stat Calculations`: the Calculator's list from `One-Variable Statistics...` to `Multiple Linear
  Regression...`, without `Correlation Matrix`
- `Statistics ▸ Distributions`, `Confidence Intervals`, `Stat Tests`: the Calculator's lists

**Sequence** (`Data ▸ Generate Sequence`): fields `Formula: u(n)=`, `Initial Terms:`, `n0:` (1), `nMax:` (255),
`nStep:` (1), `Ceiling Value:`, then `OK` and `Cancel`. An empty formula, n0 or nMax gives `Sequence Error` with
the text `Type values for Formula, n0 and nMax.` (strings 130-131).

**Statistics from the Lists menu.** `One-Variable Statistics` on B1 first asks `Num of Lists:` (a spin box), then
shows `X1 List:` (`b[]`, the cursor's column), `Frequency List:` (1), `Category List:`, `Include Categories:` and
`1st Result Column:` (`c[]`). The last field is not in the Calculator's dialog.

**Sort** (`Actions ▸ Sort`, column A selected): `Range: a[]`, `Sort By:` (`a ▸`), `Sort:` (`Ascending ▸`), `OK`,
`Cancel`.

**Function table** (`Ctrl+T`): the page shows a function picker (`f1`) over an `x` column from −2. to 2. Its context
menu: `1 Copy`, `2 Delete Column`, `3 Choose...`, `4 Edit Expression`, `5 Resize ▸`.

**Context menus** (the Menu key; separators as `|`):

- Formula cell of column B: `1 Cut` (grey), `2 Copy` (grey), `3 Paste` | `4 Variables ▸`, `5 Symbols...`,
  `6 Math Templates...`, `7 Generate Sequence`, `8 Data Capture ▸`, `9 Clear Data` | `A Resize ▸`,
  `B Summary Plot`, more below (the menu scrolls).
- Name cell of column A: `1 Cut`, `2 Paste` | `3 Variables ▸` | `4 Resize ▸`, `5 Summary Plot`, `6 Quick Graph`,
  `7 Color ▸`.
- Column B selected: `1 Cut` (grey), `2 Copy` (grey), `3 Paste` | `4 Insert Column`, `5 Delete Column`,
  `6 Move Column`, `7 Resize`, `8 Data`, `9 Color`, more below.

#### 12.16.1 Statistics, read from TI's code

Read from `phoenix.dll` (the stat dialog module and the tblt handler); notes and decompiled code are in
`_study/lists/rea/` **[TI]**. Items marked **[inferred]** are not read in the code.

- Lists opens the Calculator's dialog table with two switches. `1st Result Column:` shows for a statement
  (`OneVar `, an interval, a test), not for a function (a distribution). It shows only in the fields stage, after
  any `Data Input Method` or `Num of` stage.
- `Draw:` and one check box show for 16 dialogs, from Lists only: `Plot pdf` (Normal, t, χ² and F Pdf),
  `Shade area` (Normal, t, χ² and F Cdf), `Shade P Value` (z Test, t Test, 2-Sample z and t Test, 1-Prop and 2-Prop
  z Test, χ² GOF, 2-Sample F Test). The Calculator shows neither field.
- The list fields start on the selected columns, in order, as letters: `a[]` for column A named `xs`.
  `1st Result Column:` starts on the column right of the last selected column, and on `a[]` right of Z. TI run 5
  showed both (`_study/spreadsheet/run/r5-*.png`).
- The column formula is `=`, then the dialog's command with `(` for its first space and `)` before its first `:`
  (or at its end), then `: CopyVar Stat., StatN.`. The command has ` : CopyVar` before a `Save RegEqn to` name,
  so a regression reads `=QuadReg(xs,ys,1 ): CopyVar Stat.RegEqn,'f2: CopyVar Stat., Stat2.` (Getting Started
  has this form).
- `N` comes from a counter that starts at 1 and skips a `StatN.` already in use; a failed command gives its
  number back.
- The labels column is `mat▶list(subMat(Stat.results,1,1,,1))` evaluated once, stored as string cells. The values
  are those of `stat.values`: a list result such as a regression's `Resid` is written out as a string, not as
  `"{...}"` (TI run 5).
- `Normal Pdf` opens the form with `Draw: Plot pdf` on an empty cell, an empty formula cell and a cell holding a
  number. `Inverse Normal` on an empty cell opens its form without `Draw:` (TI run 5).

#### 12.16.2 Other Lists menu items, TI run 5

- `Actions ▸ Resize ▸ Maximize Column Width` sets the width to 228 handheld pixels, `Minimize Column Width` to 44.
  Both were seen on columns of one-digit numbers; TI run 6 gave the same on wider contents.
- `Actions ▸ Resize ▸ Resize Column Width` selects the column. Right widens and Left narrows it by one character
  (8 handheld pixels); Enter keeps the width, Escape restores it (TI run 6). This app stays between 44 and 228 and
  stores the width as one undo step **[inferred]**. TI greys the three width items on rows and on more than one
  column (TI code); so does this app (12.16.3).
- `Actions ▸ Move Column` on column B, then Right twice and Enter, puts B after D. The columns between move one to
  the left; the moved column keeps its name and width. In this app a bar marks where the column goes, Escape
  leaves it, and cell references follow the columns **[inferred]**.
- `Actions ▸ Select ▸ Select Formula Range` is grey on a value of a column formula.
- `Data ▸ Data Capture ▸ Automatic` on an empty formula cell types `=capture(var,1)` with `var` selected, `Manual`
  `=capture(var,0)`. TI stores `=capture('v,1)` in a column of type `capture column`; each captured cell is `=1` /
  `1` (TI run 6).
- Automatic records the value at once into row 1, then a row each time another application stores a new value. A
  store of the same value records nothing (TI run 6). For an undefined variable TI records a `0` (TI run 12), this app
  nothing.
- While a slider moves its variable, Automatic records each value on the way, by keys and by a drag. A captured cell is
  stored as `=2.` with the value `2.`. Undo moves the slider back and leaves the captured rows; the value that comes back
  is recorded too (TI run 12). In this app the rows of one move are one undo step, which the next Undo takes back.
- Manual records nothing on Enter. Ctrl+. records the value into the next row of each Manual column of the problem,
  the same value too; it does not record into Automatic columns (TI run 6).
- TI opened a page this app saved, with `=QuadReg(xs,ys,1 ): CopyVar Stat.RegEqn,'f1: CopyVar Stat., Stat1.` in D,
  and computed the same two columns. The last digit of `b` differs (`1.6571428571428`, the engine gives
  `…429`).

#### 12.16.3 Which menu items are grey, read from TI's code

TI's enable switch (`phoenix.dll` `FUN_180a4d520`) and state query **[TI]**. Kinds: one cell (a range of one), a cell
range, whole columns, whole rows, the name cell, the formula cell. This app greys the items by the same rules.

| Items                                                               | Active on                                                         |
|---------------------------------------------------------------------|-------------------------------------------------------------------|
| Go To                                                               | anything                                                          |
| Move Column                                                         | not on rows, not on more than one row                             |
| Clear Data                                                          | columns or the formula cell                                       |
| Recalculate                                                         | anything, also while a cell is edited                             |
| Resize Column Width, Insert Column, Generate Sequence, Data Capture | one cell, one column, the name or formula cell                    |
| Maximize / Minimize Column Width                                    | as Resize Column Width, and the column not at 228 / 44            |
| Select Row                                                          | one cell                                                          |
| Insert Cell                                                         | one cell in a column without a column formula [inferred]          |
| Select Column                                                       | one cell, the name or formula cell                                |
| Insert Row                                                          | one cell, one row                                                 |
| Sort                                                                | columns, the name or formula cell, two or more rows or range rows |
| Fill                                                                | a cell or a cell range, also while a cell is edited               |
| Random, List Math, List Operations                                  | one cell, one column, the name or formula cell; also editing      |
| Convert Matrix to List                                              | never                                                             |
| Quick Graph                                                         | columns, one cell, the name or formula cell, left column named    |
| Stat Calculations, Confidence Intervals, Stat Tests                 | not on rows, not on more than one row                             |
| Distributions                                                       | one cell or the formula cell, also while a cell is edited         |

- While a cell is edited, only Recalculate, Fill, the typed functions and the distributions stay active. Random
  Sample, Cumulative Sum List, Difference List and Augment stay active only in a formula cell's edit.
- TI's code also greys Data Capture, Generate Sequence, Quick Graph, Summary Plot and some List Operations by a flag of
  the sheet. It is the sheet inside a list question, which the question page embeds (`qn:wdgt type="tabulator"`): with
  the flag, a command `Add Column` works below four columns, which the Lists menu does not have [inferred]. A Lists &
  Spreadsheet page never has the flag.

#### 12.16.4 Distributions from Lists, TI run 7

- On a data cell, Normal, t, χ² and F Pdf and Cdf open TI's Lists form: the Calculator's fields, then `Draw:` with
  `Plot pdf` or `Shade area` (unchecked). OK stores the cell at once: `=normcdf(-∞,1,0,1)`, the function name in
  lower case and an ASCII minus.
- The other twelve (the inverses, Binomial, Geometric, Poisson) open the Calculator's form. OK types the command into
  the cell editor; Enter stores it, also in lower case: `=binompdf(10,0.5,3)`.
- Plot pdf or Shade area also writes a link block into the cell and adds a Data & Statistics pane with the curve
  (facts run 7).
- What OK writes into a formula cell is not observed; this app stores the same text as the column formula.
- **Shade P Value** of the eight Stat Tests stores the arguments as `zzz_pN` variables and links the results column to
  them. A Data & Statistics pane shows the test's distribution with the P area shaded and two lines of text, such as
  `t = 1.7321` and `PVal = 0.2254`. The number of decimals of other values is **[inferred]**.
- Windows of the tests **[TI]**, for all degrees of freedom: z −3 to 3 and 0 to 0.5; t −5 to 5 and 0 to 0.45; χ² 0 to 15
  and 0 to 0.5; F 0 to 10 and 0 to 1.
- Windows of the distributions **[TI]**: normal μ ± 3.5σ; t −5 to 5; χ² and F from 0 to the mode and 6σ. χ² with 1 or 2
  degrees ends at 12. F ends at 10 when the first degrees are 2 or fewer or the second are 4 or fewer. The top is 1.2
  times the density at the mode; for χ² with 1 degree 1.2, for F with 2 degrees 1.

#### 12.16.5 Cells, rows and the clipboard, TI runs 9, 10 and 12

- **Resize Row Height.** A row is 27 handheld pixels high. One press of Down or Up changes the height by 27, Enter
  stores it, and Up on a default row does nothing. A taller row shows its text in the middle.
- **Copy.** The text is tab-separated. Rows end with a line feed, the last one does not. A string keeps its quotes, a
  formula cell gives its value, and a whole column gives its name, its formula, then its values.
- **Paste of copied cells.** Relative references move and `$` keeps them. One cell fills the selected range. A copy
  tiles a range that is a multiple of its size; another size gives `Cannot Paste`. The pasted range is selected.
- **Paste of another program's text.** `1`, `2.5` and `-3` are numbers. `1/2` and `50%` are expressions. `hello`,
  `3 km`, `1,5`, `1e5` and `=a1*2` are strings.
- **Questions.** A paste past column Z asks `Too Many Columns`, one past row 2500 `Too Many Rows`, and one over a
  column formula `Data Loss`, each with `OK` and `Cancel`.
- **Cut** leaves references to the cut cells as they are. A reference to an empty cell or to a string shows `_`.
- **Select Formula Range** works only while a cell is edited. Shift and the arrows extend a dotted range from the
  edited cell, and its reference replaces the selected text of the editor. A text without `=` gives "Cannot do a range
  selection in a formula not beginning with an equals".

- **An open cell.** Save, Close, Undo and Redo first store the text of a cell that is still edited.
- **Order of computing.** Cells and column formulas compute in one order, each after the ones it reads. An error in a
  cell reads as `undef` in the formulas that use it, and `undef` shows as `#UNDEF`. A column formula that fails after a
  change of another cell shows its error in row 1 **[inferred]**.
- **Save RegEqn to.** The column's function (`f2`) goes into the problem with `stat.` and `Stat2.`, and changes with the
  cells **[TI]**. A new `f2` from the Calculator stays until a cell of the lists changes **[inferred]**.
- **`=f1(a[])`** calls the function `f1`, in a column and in a cell; without the parenthesis `f1` is a cell **[TI]**.
  Formulas that use `f1` or `stat1.` compute again after the regression. TI leaves the old values there until the
  formula is entered again.
- **A formula that reads itself** does not go in: `Syntax Error` with "Circular definition", then the editor with the
  text again. A circle that closes in another way (a paste, a click elsewhere, Save) shows `Error: Circular definition`
  in its cells **[inferred]**.
- **Text typed over a value of a column formula** asks `Data Loss`, as a paste does. Close and the end of the session wait
  for the answer.
- **Right click** on a cell, row, column, name or formula opens a menu of its own, in TI's order. TI's `Symbols...`,
  `Math Templates...` and `Color ▸` are not in it. TI greys `Variables` while no cell is edited; here it types the name
  into the selected cell.
- **Variables menu** (the toolbar's button) **[TI]**: `1 Store Var`, `2 Unlink` (grey while nothing is linked),
  `3 Link To: ▸`. Link To lists the problem's numbers on a cell and its lists on the head of a column. A linked column
  has the list's name (`globalName`). `Link To` is grey here on a column with cells or a formula, because its values
  would go over those of the list.
- **A linked cell** **[TI]** has the number's name after its value: `formula` 2., `data` 2., `globalName` a. It shows the
  value in bold, and the entry line shows `a:=2.`. A number typed into the cell goes to the variable, and the other way.
  Delete empties the cell and leaves the variable. A page links a number once: the second cell gets `Link Error`. A
  filled cell asks `Data Loss` before it takes the variable's value. Store Var asks for the name in a window here; TI
  writes `var:=12` in the cell.

#### 12.16.6 Function table, TI runs 9, 11 and 14

- Ctrl+T on a Lists page, also beside a Graphs page, shows its function table. A problem without functions first gets
  the box `Table` with "There are no functions available to display. Please define a function in Graphs & Geometry or
  Calculator first."
- The x column is grey. Each function column has a `▼` in its head, and so does the empty column at the end. The head
  and the body have the colour of the graph; a function without a graph on the page is black. A line at the bottom
  shows the current cell in full (`f1(x):=x²+1` for a head or a body).
- The rows go on above and below Table Start.
- **Menu**: `1:Actions` ▸ `1:Resize ▸` (`1:Resize Column Width`, `2:Maximize Column Width`, `3:Minimize Column Width`,
  `4:Auto-size`, always grey) and `2:Table`: `1:Switch to Lists & Spreadsheet (Ctrl+T)`, or `1:Remove Table (Ctrl+T)`
  beside a graph, `2:Delete Column`, `3:Choose...`, `4:Edit Expression`, `5:Edit Table Settings...`.
- **Widths.** One press adds 8, Enter stores. Maximize gives 228 on a full page and 143 beside a graph, Minimize 44.
- **Delete Column** takes the column off the table; the function and its graph stay. On the x column it says
  `Selection Error`, "Invalid selection for command".
- **Choose...** and the `▼` list every function of the problem. The one picked replaces the function of the column, or
  fills the empty column.
- **Edit Expression** edits the body in place. Enter defines the function everywhere: graph, other tables, problem.
- **A sequence** has a column like a function: the head `u1(n)` over the body, `n` over the first column, and the terms.
  The cursor starts on n = 1. The file stores `u1(n):=0.5*u1(n-1)+3`. Choose... lists `u1` too. A row before the first
  term shows `undef`, and terms go on past nmax **[inferred]**. Edit Expression keeps the first terms and the range
  **[inferred]**.
- **Edit Table Settings**: `Table Start:`, `Table Step:`, `Independent:` and `Dependent:` (`Auto`, `Ask`). With
  `Independent: Ask` the x cells are empty and take typed text (`1/2`, `a`); the values are approximate. With
  `Dependent: Ask` Enter shows the value of a cell and a second Enter hides it.

#### 12.16.7 Summary Plot, TI runs 10, 12 and 13

- `Data ▸ Summary Plot` asks for `X List:`, `Summary List:` and `Display On:` (`Split Page` or `New Page`). All three are
  choices. Both lists start on the cursor's column.
- A summary list of strings gives `Evaluation Error` and "Invalid summary list. The list must be numeric."
- An x list of numbers gives a histogram whose bars are the sums of the summary list. The vertical axis has the name of
  that list, and its window ends at 1.15 times the highest bar.
- An x list of strings gives a bar chart of the sums. A sum below zero hangs from the zero line. The window holds the
  sums and zero, and a tenth of that range more at each end.
- `Graph Trace` and a click on a bar show the category, then the sum and its share of the total: `5 (58.8%)`.
- A pie chart or a histogram with a sum below zero draws nothing but "Invalid Summary Plot data". The file keeps the
  plot.
- `Histogram Scale` is grey: TI's right-click menu on such a plot has no scale.
- The file holds `AddFreqAttr` and `FreqAttr` with the name of the summary list.

### 12.17 Calculator dialogs

**Statistics dialogs.** `Probability ▸ Distributions`, `Statistics ▸ Stat Calculations`, `Confidence Intervals`
and `Stat Tests` open 56 dialogs (76 menu items: the two Distributions menus share theirs). TI keeps all of them in
one table in `phoenix.dll` (`SDD_StatDialog`, 69 records with aliases): title, command, fields with labels,
defaults, choices and the rule that shows each field. Labels are `[str: phoenix/dlog]`. Nspire Desktop's copy of
the table is `model/wizards.rs`. Seen in TI **[TI]**:

- A modal dialog over the page: the title in bold inside it, right-aligned grey labels, `OK` (the default, framed)
  and `Cancel` at the bottom right.
- Every field is a text field with a `▸` button at its right edge. Choices (`Alternate Hyp:` `Ha: μ ≠ μ0`,
  `Pooled:`) look the same; Space opens their list.
- A dialog that needs a method or a count first asks for it in a small dialog of its own: `Data Input Method:`
  (choice `Data`, `Stats`; typing `s` picks `Stats`) or `Num of Lists:` (spin field, `1`, `▲` `▼`). ANOVA asks
  for both.
- Defaults: `μ:` `0`, `σ:` `1`, `Lower Bound:` `−∞` (U+2212), `Frequency List:` `1`. `Save RegEqn to:` offers the
  first of `f1`, `f2`, … not defined yet. A cleared `Save RegEqn to:` or `Period:` shows a grey `(optional)`; the
  category fields stay blank.
- Tab moves to the next field (the `▸` buttons take no focus); Up and Down move between controls too. Enter in a
  field just typed in only selects its text; a second Enter, or Enter in an untouched field, presses `OK`. In Nspire
  Desktop Enter always presses `OK`, and Alt+Down in a field opens its `▸` list.
- An empty required field opens `Input Error`: `Required field is empty!`, `Field # 1:`, then the label indented
  (`X Value:`), and `OK`. `Include Categories:` filled with `Category List:` empty gives `Field # 5:` /
  `Category List:`.
- `OK` enters the command in the history and evaluates it. Stored entries: `normPdf(1.5,0,1)`,
  `OneVar a,1,c,{1}: stat.results`, `OneVar 2,a,b: stat.results` (the count leads when there are more lists),
  `LinRegMx 3*a,b,1: CopyVar stat.RegEqn,f1: stat.results`, `zTest 3,1,a,1,0: stat.results` (the hypothesis as
  its number), `ANOVA {5,3,1.2},{6,4,1.5},1: stat.results` (`1` for Stats input),
  `LinRegtIntervals a,d,1,0,0.95: CopyVar stat.RegEqn,f9: stat.results` (the interval kind from the first
  dialog follows the frequency), `LogisticD a,d,64,1: …`, `SinReg a,d,8: …`. Checked: all 20 distributions, all
  20 Stat Tests forms, 21 Stat Calculations and Confidence Intervals forms. Session s4 (2026-12-12) added
  `TwoVar a,d,1: stat.results`, `CubicReg a,d,1: CopyVar stat.RegEqn,f1: stat.results` (`ExpReg`, `LinRegBx`
  alike), `LinRegtIntervals a,d,1,1,3,0.95: …` for `Response` with `X Value:` 3, and `Alternate Hyp:`
  `Ha: μ < μ0` as `−1` (U+2212), `Ha: μ > μ0` as `1`. Empty optional fields at the end are left out.
- A command TI cannot evaluate (`Dimension mismatch`) leaves its text in the entry line under the error.

**Find Roots of a Polynomial** **[TI]** (`Algebra ▸ Polynomial Tools`): a first dialog asks `Degree:` (spin field,
`2`) and `Roots:` (`Real`, `Complex`). Then `Roots of a Polynomial` shows `a₂x² + a₁x + a₀ = 0` (from degree 3 on
`a₁₂x¹² + . . . + a₁x + a₀ = 0`) and one field per coefficient, `a₂=` down to `a₀=`. `OK` pastes
`polyRoots(x²+3·x+2,x)` (`cPolyRoots` for complex roots) into the entry line, unevaluated. An empty field gives
`Input Error` with the fields numbered from `a₀`: `Field #10:` / `a₉:`. A field that is not a number gives
`Error` / `Input argument must be numeric` / `Only inputs containing numeric values are allowed.`

**Derivative at a Point** **[TI]** (`Calculus`): `Variable:` and `Value:` (plain fields, no `▸`) and
`Derivative:` (`1st Derivative`, `2nd Derivative`, …). `OK` puts d/dx(▮)|x=2 in the entry line, the caret in the
empty expression; TI copies it as `(,x)|x=2`. A digit as variable gives `Input Error` /
`2 Argument must be a variable name.` and the list of naming rules.

**Differential Equation Solver** **[TI]** (`Calculus`): `Equation:` (`Example: y' = 2y` below), `Independent
Var:`, `Dependent Var:`, two `Condition:` fields showing a grey `(Optional)`, then `Example: y(0) = 1`; all empty
at first. `OK` pastes `deSolve(y'=2*y and y(0)=1,x,y)` (without a condition `deSolve(y'=2*y,x,y)`), unevaluated.

**Solve System of Equations** and **Solve System of Linear Equations** **[TI]**: `Number of equations:` and
`Variables:` (`Enter variable names separated by commas`). `OK` puts `solve(system(▮,▮),{x,y})` (`linSolve(…)`)
in the entry line; TI copies it as `solve(system(,),{x,y})`. **Matrix...** (`Matrix & Vector ▸ Create`) puts an
empty matrix of the size asked: 2 rows, 3 columns copy as `[[,,][,,]]`.

**Clear a-z** **[TI]**: `Actions ▸ Clear a-z...` asks `Clear a-z` / `Clear 1-character variables a-z?` with `OK`
(default) and `Cancel`. `OK` enters `ClearAZ` (`Done`).

**Evaluate & Replace** **[TI]** (Notes `Actions`): the selection in a math box, or the whole box without one, is
replaced by its result, which is left selected. The box keeps no result (`<out><err>0</err></out>`): `2+3` becomes
`5`, `1+2·3` with `2·3` selected becomes `1+6`.

**Add New Line** **[TI]** (`Functions & Programs`, session s4 of 2026-12-12): in an entry of several lines it adds
a line `:  ` after the caret's line and puts the caret on it: `Func`, `a`, Add New Line, `b` copies as
`Func⏎:  a⏎:  b⏎:EndFunc`. On a one-line entry it does nothing.

**A list of equal lists** **[TI]** (oracle session X): TI stores `{{1,2},{3,4}}` as the matrix `[[1,2][3,4]]`, so
`colDim`, `dim` and indexing treat it as one (`mm[2]` is `[[3,4]]`). `{{1,2},{3}}` is refused at entry. Nspire
Desktop also makes a computed list of equal lists a matrix (`{base,ex}` in `numtheory\factorsmatrix`, so
`numtheory\divisors(12)` is `{1,2,3,4,6,12}`; `seq({k,k^2},k,1,3)`); TI was not asked about those yet.

### 12.18 Data & Statistics

Observed 2026-12-05 on a Handheld page with default settings, with three lists stored from a Calculator page
(`num2` numeric, `zcat` of strings). Labels as shown; `▸` opens a submenu; the items enabled depend on the plot.
Strings: `[str: phoenix/dtst]`. Saved forms: `tns-format.md` §7.8.

**Menu [TI].**

- `1:Plot Type`: `1:Dot Plot`, `2:Box Plot`, `3:Histogram`, `4:Normal Probability Plot`, —, `5:Scatter Plot`,
  `6:XY Line Plot`, —, `7:Dot Chart`, `8:Bar Chart`, `9:Pie Chart`. Each item has a small picture of its plot.
- `2:Plot Properties`: `1:Connect Data Points`, `2:Histogram Properties ▸` (`1:Histogram Scale ▸`, `2:Bin
  Settings ▸`), `3:Extend Box Plot Whiskers`, `4:Show All Labels`, —, `5:Add X Variable`, `6:Add X Summary List`,
  `7:Remove X Variable`, `8:Add Y Variable`, `9:Add Y Summary List`, `A:Remove Y Variable`, —, `B:Force
  Categorical X` (`Force Numeric X` for a string list), `C:Force Numeric Y`, `D:Split Categories by Variable`,
  `E:Remove Split Variable`, —, `F:Clear All`.
- `3:Actions`: `1:Remove`, `2:Hide Text`, `3:Insert Text`, `4:Insert Slider`, `5:Select All Points`, `6:Select
  Image`, `7:Sort ▸`.
- `4:Analyze`: `1:Remove`, —, `2:Add Movable Line`, `3:Lock Intercept at Zero`, `4:Plot Function`, `5:Shade Under
  Function`, `6:Regression ▸`, `7:Residuals ▸`, —, `8:Plot Value`, `9:Show Normal PDF`, `A:Graph Trace`.
- `5:Window/Zoom`: `1:Window Settings...`, `2:Zoom – Data`, `3:Zoom – In`, `4:Zoom – Out`.
- `6:Settings...`: `1:Settings...`.

**The page [TI].** A new page without lists in the problem shows `No lists in this problem` and `Click to add
variable` under the horizontal axis and, turned bottom to top, beside the vertical one. Once the problem has
lists, the page shows the case plot: one dot per case at a random place, labelled with its value of the caption
list (`Caption: zcat` at the top left). A click on `Click to add variable` lists the problem's lists by name, each
with a list icon, the first selected; without lists it holds only `<none>`. A numeric list on the horizontal axis gives a dot plot: blue dots with a
black edge, equal values stacked, light grey grid lines at the ticks, the name boxed under the axis. A string
list on the vertical axis of a numeric plot splits the plot by category, one row each.

**String lists [TI].** Observed 2026-12-12 with `e1` = d, b, a, d, c, b, d, e, f, g. Categories sort (a to g), in
the rows of a split plot (a at the top) and along the horizontal axis, each in an equal slot. Their colours, in
that order: blue, orange, green, red, yellow, magenta, dark blue (`DG_DATASRC`). A string list on the horizontal
axis gives a dot chart: a stack of dots per category, its name under the axis. `Bar Chart` draws the counts, the
`Frequency` axis to 1.1 times the highest; `Pie Chart` draws shares clockwise from 3 o'clock with the names
outside, its radius 0.35 of the plot's shorter side [TI code]. An X-Y Line Plot joins the cases in list order,
also when x is not sorted. Every page's caption is the problem's string list, plotted or not.

**Analyze [TI].** Observed 2026-12-12 on a scatter plot of `a1` = 1, 2, 2, 3, 3, 3, 4, 5, 10 and `b1` = 2, 4, 4,
6, 8, 9, 12, 13, 15. `Add Movable Line` draws a thick line through the middle of the window, 1.25 times as steep
as its diagonal (one page seen), and stores it as the function `m1`. Its label `m1(x):=1.80556·x−1.43056` ends at
the page's right edge. `Regression ▸ Show Linear (mx+b)` runs `LinRegMx a1,b1`, draws the fit thick with the label
`y = 1.47024·x+2.72024` at the right edge; the page also keeps `r² = 0.743142`. In that shot the movable line is
thin and its label is gone (saved at 203 to 383, past the page). Labels give six significant digits. TI also
stores the `stat.` results of the fit. The Regression menu has 12 fits, from `Show Linear (mx+b)` to
`Show Logistic (d≠0)` [TI code].

**A page that opens [TI].** Observed 2026-12-22. Nothing is selected and every line is thin. The fit, plotted value,
plotted function or normal curve that stands last in the file shows its label, in the colour of its line. A movable line
and a shaded region show none. An axis of numbers that has 0 inside its range has a darker line there (`#7D7D7D`, the
grid is `#E0E0E0`), on every plot type.

**Fits [TI].** Observed 2026-12-12 (run 5), same lists. Fits add up: each `Show …` runs its command (`LinRegBx`,
`MedMed`, `QuadReg`, `CubicReg`, `QuartReg`, `PowerReg`, `ExpReg`, `LnReg`, `SinReg`, `Logistic`, `LogisticD`) and
draws the new fit thick with its label; older fits turn thin and their labels leave the page. The Regression
submenu then reads `Hide <name>` for each fit shown; `Hide` removes only that fit. Labels: `y = ` and the fit's
form with six significant digits, a whole number as `3.`, a negative term after `+` (`y = 3.·x+−1.66667`; the app
stores this text and shows `y = 3.·x−1.66667`). The
second line is `r² = …` for the linear, power, exponential and logarithmic fits, `R² = …` for the three
polynomials, and none for Median-Median, Sinusoidal and both logistics. `Add Movable Line` with a line present adds
another (`m3`, `m4`: the first free name). `Lock Intercept at Zero` sets the newest line's intercept to 0
(`m4(x):=1.80556·x`). XY Line Plot and back keep every fit and line. `Analyze ▸ 1:Remove` is greyed while nothing
is selected.

**Movable line drag [TI].** Observed 2026-12-12 (run 6) on `x3` = 1 to 5, `y3` = 9, 7, 6, 4, 2 with `m2` =
−1.5x + 8.25. A drag by the middle of the line moves it: the slope stays. A drag near an end turns it about its
far visible end (here the window's left edge, x = 0.6). Each drag is one change of the line and its function
`m2`. With the line selected the Analyze menu reads `1:Remove Movable Line`; it removes the line and deletes `m2`.
Where the middle part ends is not read from TI: the app takes the middle third.

**Residual squares [TI].** Observed 2026-12-12 (run 6), same page, `m2` selected. `Analyze ▸ Residuals ▸ Show
Residual Squares` draws a black square outline per point. Its vertical side runs from the point to the line; it
lies on the side where it stays clear of the line (right of a point above a falling line, left of one below).
The squares are under the dots. The label gets a second line `Sum of squares = 4.63774` (string 172), and the
item then reads `Hide Residual Squares` (string 43). A drag or Lock updates the sum. Run 7 (same day, `a1`,
`b1` with Linear (mx+b) selected): the squares follow the same side rule about the fit, a square that leaves the
plot is cut at its edge, and the label shows `y = …` and `Sum of squares = 41.8393` without its r² line (the
document keeps `TextLine3`). `Plot Properties ▸ Connect Data Points` (string 12) sets only `LineBetweenPoints`
1, as XY Line Plot does; the item then reads `Hide Connecting Lines` (string 13).

#### Window, Zoom and plot properties (2026-12-21, run 9)

- **Window Settings...** asks for `XMin:`, `XMax:`, `YMin:`, `YMax:`. A histogram has no `YMin:`: its axis of counts
  starts at 0.
- **Zoom - In** and **Zoom - Out** wait for a click; a magnifier stands in the page's top left corner. The click halves
  or doubles the window, and the value under the pointer stays where it is. The next click zooms again, until Escape or
  another menu command. **[TI]** A drag draws a box: Zoom - In goes to it, Zoom - Out fits the old window into it. A
  click in the band of an axis zooms that axis only. An axis of counts keeps its foot at 0.
- **Zoom - Data** fits both axes to the data again. Only this item does: a page keeps its window when its lists change,
  also a window that nobody set by hand.
- **[TI]** A histogram's window starts half a bin before the multiple of the bin width at or below the first edge. It
  ends 1.5 bins after the multiple at or below the end of the last bin with data.
- **Histogram Scale** counts cases (`Frequency`), percent of all cases (`Percent`, labels with `%`) or the part of the
  cases per unit of width (`Density`). The axis runs to 1.15 times the highest bar again.
- **Variable Bin Width** asks for a list, `List of Bin Boundaries:`. The window stays, and the normal curve goes. A list
  that does not ascend shows `Bin listing is not ascending.` in the plot's place. **[TI]** One that does not hold all
  data shows `Data/Bin location mismatch.`: the last boundary must be above the highest value.
- **Show Normal PDF** draws the normal density of the data's mean and sample deviation, scaled to the bars, thick and
  with its label while it is selected. The menu then has Hide Normal PDF in two places. **[TI]** The label's factor is
  cases × width for Frequency and `100*` with the width for Percent.
- **Extend Box Plot Whiskers** draws the whiskers to the lowest and highest value. The item then reads Show Box Plot
  Outliers.
- **[TI]** The band beside a vertical axis is 32 pixels and the widest label.
- **Show Residual Plot** adds a plot of the residuals under the scatter plot, for the selected line or fit. The plot
  moves to a line added later, and back when that line goes.
- **Show All Labels** writes `3 (30.0%)` along each bar, from the bottom up: over the bar, or inside its top when the
  page has no room above. A pie chart gets `30.0%` in each slice.
- **Force Categorical X** and **Force Categorical Y** read the numbers of a list as names, sorted as text (1, 10, 2).
  The item then reads Force Numeric. Categories on x with numbers on y give a dot plot turned by 90 degrees: the dots
  of a category stand on the left edge of its place and stack to the right.
- **Lists without a value** leave the axes of the page's window, with the text `No numeric data` in the middle.
- **Sort** has List Order (as the list first names them), Value Order (most cases first; equal counts by name) and
  Alpha Order. A category keeps its colour.
- **Graph Trace** starts at the lowest value and moves with Left and Right, on every plot with a variable. The label is
  `(1, 2)` on a scatter plot, `2` on a dot plot, and `[2.000, 3.000) 2 points` on a histogram. On a box plot it is `1`,
  `Q₁: 2`, `Median: 3`, `Q₃: 4.5`, `10`. A bar or slice shows a card, `d` over `3 cases (30.0%)`. On a normal
  probability plot a cross moves along the line with its coordinates.
- A click on a point, bar or slice selects its cases, and more clicks add to them. The selection is one for all pages of
  the problem: each plot shows its part of it light with a thick outline. A click beside every part ends it. **Select
  All Points** selects all cases. A document does not store the selection.
- **Split Categories by Variable** opens the list of variables. Each category then has a bar or a stack of dots per
  value of that list, and a legend stands in the plot's top left corner. A bar's label is `(1/2) 50.0%`. The horizontal
  axis reads `e1 / a1`. A case without a value in the second list is not drawn. While a split shows, the menu has Remove
  Split Variable, and Add X Variable and Add Y Variable are grey.
- **Insert Text** opens an empty box of 63 by 54 pixels near the middle of the plot. A click elsewhere ends the typing.
  A click on a text selects it: the menu then has Remove and **Hide Text**, which reads Show Text while a text is
  hidden. In the app a drag moves a text, and a double click or Enter opens it again.
- **Shade Under Function** draws a dotted line that follows the pointer. The first click sets one edge; the line then
  shows its place (`6.220`) and the area so far. The second click ends it: the region under the curve is grey and holds
  its area (`9.384`). It works on a plotted function, a fit and a normal curve. **[TI]** A tap on a region selects it,
  its edges can be dragged, and the menu has Remove Shaded Region. In the app only the selected region shows its area.
- While the pointer is near an end of the plot, a box `−∞` or `∞` stands there. A click in it takes the region to the
  end of the numbers. An area without end has no label in the app; TI writes a number such as `-3.318E+28`.
- A numeric list on the vertical axis alone gives an upright dot plot, its stacks growing to the right, or an upright
  box plot. Its histogram lies: the bars grow to the right, and the horizontal axis counts. Histogram Scale, Bin
  Settings and Window / Zoom act on the same axes there, and Window Settings has no `XMin:`. Its movable lines and
  plotted values lie across the plot; Plot Function is grey. In its normal probability plot the axes change places:
  `Expected z` is horizontal, and the line reads `y = 2.64575·x+3.66667`, the standard deviation and the mean.
- Names on the vertical axis alone give a dot chart, bar chart or pie chart. The first name is on top, dots stack to the
  right and bars grow to the right, with `Frequency` under them.
- Names under an axis stand upright when they do not fit side by side. **[TI]** TI draws the labels of bars and slices
  also where they cover one another; the app leaves out those with less than 4 px of room.
- **Add Movable Line** on a dot plot, box plot, histogram or normal probability plot adds a vertical line in the middle
  of the window, with its value beside it (`5.5`). Its variable `m1` is that number, and a drag moves it sideways.
- **Plot Type** offers what the page's lists can make: a numeric list alone gives a dot plot, box plot, histogram or
  normal probability plot, two numeric lists a scatter plot or X-Y line plot, a list of names a chart. The other types
  are grey.
- **[TI]** A **right click** opens a menu; what does not apply is left out of it.
  - On a plot of one numeric list: the other plots of that list, then Extend Box Plot Whiskers (box plot) or Scale and
    Bin Settings (histogram), then Zoom.
  - On a plot of two numeric lists: Zoom, Connect Data Points.
  - On a chart: the other charts, Show All Labels, Sort.
  - On the case plot: Add X Variable, Add Y Variable, the same two with a summary list, Set Caption.
  - On a line or curve: its Remove, Shade Under Function, Residual Squares, Residual Plot, Graph Trace. On a region: Remove
    Shaded Region, Zoom.
  - On an axis with a list: Force, Add and Remove Variable, Split, the summary list, Zoom. On one without: Add Variable.
  - Every menu ends with Color.
- **Add Y Summary List** opens the lists beside the vertical axis: the bars become the sums of the list, with its name on
  the axis. TI has it only with one list, on the horizontal axis. The app greys it on a split page and on a plot of
  cases, greys lists that are not numeric, and takes the list off with Remove Y Variable.
- **Add X Summary List** does the same for a numeric list on the vertical axis alone: the bars of a lying histogram become
  sums. Remove X Variable takes them off.
- **[TI]** A bar chart of sums has the sums and zero in its window, and a tenth of that range at each end. A sum below zero
  hangs from the zero line. Graph Trace writes the sum and its share of the signed total (`5 (58.8%)`). A histogram and
  a pie chart with a sum below zero show only `Invalid Summary Plot data`. A histogram of sums stays a histogram. On its
  bars the app writes `[2.000, 3.000) b1 = 8`; TI's label is not seen.
- **[TI]** On a page without lists the right click has `Add X Variable with Summary List` and `Add Y Variable with
  Summary List`, on an axis the one of that axis. Each opens the dialog `Summary Plot` with two drop-downs: `X List` (or
  `Y List`) starts with the first list of strings, `Summary List` with the first list. The app starts `Summary List` with
  the first list of numbers. A list of strings there is an error.
- The app opens the menus with the Menu key and Shift+F10 too.
- **Color** has Fill Color and Line Color with the fifteen colours of the palette, also in Edit ▸ Color. A line, fit,
  plotted value or function and normal curve have a line colour, a shaded region has both. With nothing selected, Fill
  Color fills the category that was clicked, or all points and bars of a numeric list. **[TI]** A scatter plot has the
  colour of the list on y, and a list has its colour on every page of the problem.
- **Set Caption** opens the lists beside the caption. The app keeps the chosen caption when a list is plotted.
- **Insert ▸ Image...** puts a picture behind the plot, as large as the page takes. **Actions ▸ Select Image** selects it:
  a drag moves it, a drag of its lower right corner resizes it, Delete removes it. The item reads Deselect Image
  meanwhile; Escape does the same. **[TI]** The picture shows inside the axes only, and a page holds one: another
  picture takes its place. The file has `dg:Image` last in `dg:DG_WIDGET`, and in it `dg:wdgt type="Image"` with the
  fields of a Graphs page's picture. TI's software drops a picture that stands anywhere else.
- **Settings...** opens `Data & Statistics Settings`: `Display Digits:` (`Auto`, `Float`, `Float 1`, and more) and
  `Diagnostics`. The document keeps both (`ds_dispdig`, `ds_diagnostics`). The labels of fits, movable lines and
  plotted values follow Display Digits at once; those of Graph Trace, bins and box plots do not. The `r²` or `R²` line
  under a fit's equation shows only with Diagnostics on. A new document has it off.

### 12.19 Program Editor (TI-Basic)

**New program [TI].** `9 Add Program Editor ▸ 1 New...` on the app list opens the in-page dialog `New`: `Name:`
(focused), `Type:` (`Program`, `Function`), `Library Access:` (`None`, `LibPriv`, `LibPub (Show in Catalog)`),
`OK` and `Cancel`. Down moves to the next field; Right drops a choice list open. Refusals are those of 12.19.1; the dialog
stays open.

**Editor page [TI].** A header with the name (`*` before it while changes are not stored; a fresh program has
none) and the line counter at the right: the caret's body line over the number of body lines (`1/1` when fresh,
`0/1` while the caret is in the `Define` line). Below: `Define name(params)=` with the name in bold, `Prgm` or
`Func`, the body, `EndPrgm` or `EndFunc`. Enter indents the new line one level inside `If…Then`, `For`, `While`,
`Loop` and `Try` blocks; an end word, `Else` and `ElseIf` go back to the level of their opening line. Control and
I/O words are blue, operators red, strings green, comments grey, variables italic (12.19.1). The app uses
lighter shades of these colours in a dark theme.

**Check Syntax & Store [TI].** Ctrl+B stores; the header then reads `"name" stored successfully`. `Check Syntax`
alone reads `No syntax errors found`. An error opens a dialog with TI's message and puts the cursor on the line.

**Menu [TI].** `1 Actions`, `2 Check Syntax & Store`, `3 Define Variables`, `4 Control`, `5 Transfers`, `6 I/O`,
`7 Mode`, `8 Hub`, `9 Draw` (phoenix menu tree, labels from `phoenix/pged`). Inserts seen: `If...Then...Else...EndIf`
gives `If ▮ Then`, an empty line, `Else`, an empty line, `EndIf`; `For...EndFor` gives `For ▮,,`, an empty line,
`EndFor`; `Try...Else...EndTry` gives `Try`, `▮`, `Else`, an empty line, `EndTry`. Hub and Draw: 12.19.1.

**Actions [TI strings; layout inferred].** `Find...` (Ctrl+F) asks `Find:` and selects the next match after the
caret, then from the top; the app ignores case. An empty field gives `Input Error. "Find" field is empty.`, no
match `The text was not found`. `Find and Replace...` (Ctrl+H) adds `Replace:` and the buttons `Replace` (the
selected match, else the next) and `Replace All`. `Go to Line...` (Ctrl+G) asks `Line Number:` and puts the caret at
the start of that body line. `Change Library Access...` offers `None`, `LibPriv`, `LibPub (Show in Catalog)`; the
program then has changes to store. `Rename...` shows `Name:`, asks `Rename As:` and `Library Access:`, then stores
the program under the new name and deletes the old variable. Its refusals: `"Rename As" field is empty`, TI's
`Invalid name.` text, `Renamed as name already in use.`. Open, Import, View, Create Copy, Go Back and Close: 12.19.1.

**Running [TI].** `name(args)` on a Calculator entry line runs the program. Each `Disp` line is a history row of its
own, right-aligned and not italic, above the entry's result `Done`. The echo of a `Request` (`Width 7`) or `Text`
(`hi`) stands left-aligned on its own line under the entry, saved with `sp:left` 1 (session S3); an entry that mixes
echoes with `Disp` lines keeps them right-aligned in the app (TI's rule not observed). The lines are saved with the
entry, so the history shows them again when the document opens; the app writes them in TI's form, fractions and lists
as TI's `0fraction` and `0list` templates (session S3). An error in a program or function opens a dialog `Error` over
the page with the message and `View`, `Edit`, `Cancel`; the entry has its row already, and a drawing screen is closed.
An error of the entry itself (`Goto a`, `zzcoa()+1`) has TI's explanation and `OK`. In the app `View` and `Edit` show
the line where the innermost definition stopped; `Edit` is not there for a library object. The app shows the dialog
after a Break too: the guide says that the caret then goes to the command where the break occurred.

**Session S4 (TI 6.3, 2026-12-12, a handheld-size document) [TI].** Run (Ctrl+R) in the editor of `zzsq(x)`, on a
page without a Calculator, inserts a new Calculator page right after it, although a Calculator page follows later,
and pastes `zzsq()` with the caret between the brackets. Not observed: a Calculator on the editor's own page, Run of
an unstored program. `getKey()` on an entry line gives `""`. With no TI-Innovator Hub, `Send`, `Get`, `GetStr` and
`RefreshProbeVars` raise no error and store nothing. `DrawLine` on a handheld-size page switches to TI's graphics
screen (header `Finished`). `Define` takes 256 nested `If…Then` blocks; the app has no limit. `Recursion too deep` comes
at the 256th active call of one function, by TI's code, which counts them for each function; the app counts the same
way. A stack budget of its own gives the same error for calls inside very tall expressions.
A run keeps all 2500 lines of `For i,1,2500:Disp i`; the app keeps the newest 1000.

**Long entries (app).** An entry that runs longer than 0.4 s shows `Calculating…` and a `Break` button above the
entry line. Its time limit is a day. What is typed meanwhile starts a new line, and Enter does nothing until the result
is there.
The entry goes on when its page is left, and its Calculator gets the result. The other pages of the problem wait for
it; F12 is Break there too. Undo takes the entry back: it stops, and its text is in the entry line again. After a
newer change, Undo takes back that change and the entry goes on. The entry stops when the Calculator is deleted or
the document closes. Math boxes and spreadsheets still stop after 30 s with `Error: Break`.

**Keys while a program runs (app).** F12 is Break, and Esc too until the program calls `getKey()`; after that Esc
is its `"esc"`. `getKey()` gets TI's desktop names from the reference guide: `"esc"`, `"tab"`, `"down"`,
`"enter"`, and a character as itself; other keys give nothing.

**Libraries [TI strings].** A library object is a `LibPub` or `LibPriv` definition in problem 1 of a document in
the library folder (TI's default `Documents/TI-Nspire/MyLib`), stored with Check Syntax & Store, or with
`Define LibPub` or `Define LibPriv` on a Calculator page. A plain `Define` of the same name takes the access away. After
`Tools ▸ Refresh Libraries` any document calls it as `library\name()`; only the Calculator runs programs. The app
reads the folder on first use and again on Refresh Libraries. Objects of one library call each other unqualified:
`numtheory\divisors(12)` is `{1,2,3,4,6,12}` (it calls `check_type_arg` and `factorsmatrix`).

#### 12.19.1 Actions, Hub and Draw, read from TI's code (2026-12-21)

**Other programs [TI].** Seen in a session on 2026-12-21; the rules for names are from TI's code.

- `Open...` drops a list over the middle of the page: the problem's functions and programs by name, each with a mark for its kind and a
  lock on a locked one. A program that has an editor already is shown there. Else a Program Editor opens with the stored definition.
- `View...` asks `Location:` and `Name:`. `Current Problem` comes first, when the problem has functions or programs; each library with
  some follows. The definition is then shown read only under its name, with the line counter, `Edit` and `Cancel`. `Edit` is off for a
  library object.
- `Import...` asks `Library Name:`, `Name:` and `Import As:`. The copy keeps the library access of the original and is not locked.
- `Create Copy...` shows `Name:` greyed and asks `Save As:`. The copy keeps the library access.
- Without a library: `No library documents found.`
- The proposed name is the name itself while it is free. Else the number at its end counts up in as many digits (`f1`, `f2`, …, `f9`,
  `f0`), or a `1` goes after it. It has at most 15 characters.
- Refusals: an empty field gives `Input Error`; `Name already in use. Choose a different name.` and the `Invalid name.` text have the
  title `Error`. The dialog stays open. In the app `Rename...` does the same.

**Place of the editor [TI].** `New...`, `Open...`, `Import...` and `Create Copy...` put the editor on the same page, from every menu. One
application gets it at its right, two get it at the bottom right, three at the bottom left. A page of four gets a new page after it. One
Undo takes the whole step back.

**One-line functions [TI].** A function from `f(x):=x²+1` opens as `Define f(x)=` over `x²+1`, without `Func` and `EndFunc`, and there is
nothing to store. The app gives it a block when it gets a second line (TI not seen).

**Go Back and Close [TI].** `Go Back` shows the application from which the editor was opened, while that is still in the document; else it
is grey. `Close` deletes the application from the page, and the page when it was alone there. The application from which the editor was
opened is active then. With changes that are not stored it asks first, under `Save`: `Do you wish to check the syntax and store?`, `Yes`,
`No`, `Cancel`. `Yes` on a program with an error leaves the editor open.

**Locked programs [TI].** The header is `(Locked) name`. The editor takes no typing, and Ctrl+B does nothing. For a program that was
locked after a change, Check Syntax & Store gives `Variable is locked.`, and Close asks `Do you wish to discard changes and close?` under
`Recent Changes Not Stored`.

**Colours [TI].** Blue: `Define` in a body, `Local`, the words of the Control menu, `Disp`, `DispAt`, `Request`, `RequestStr`, `Text`,
`getKey`, `Send`, `Get`, `GetStr`, `RefreshProbeVars`. Black: every other built-in name, `Return`, `Stop`, `ClrErr`, `PassErr`, `Wait` and
the Draw words among them, and the `Define` line. Red: `=`, `:=`, `→`, `≤`, `≠`, `+`, `·`. Green: strings. Italic: names of the user.

**Strings in the file [TI].** The editor's tree holds a string as a `0mline` template: quote, a row with the text, quote. In that text a
quote is one character; the linear text doubles it. A quote in a plain text leaf is a character too: TI shows such a string without its
colour, and its next Check Syntax & Store makes `""*a*""` of `"a"`.

**Hub [TI].** 278 items: the text of each goes in at the caret, and the caret stays inside the quotes of a `Send` or before the
closing bracket. The app has no Hub: `Send`, `Get`, `GetStr` and `RefreshProbeVars` do what TI does with none attached.

**Draw [TI].** 17 items. A drawing command opens a screen of 318 × 212 pixels over the page, with the title `Running…`, then `Finished`; a
key closes it. What the buffer still holds shows at the end of the program. `Disp` lines appear in the history after that. Without a
handheld page the error is 1430, `Draw commands are only available on the handheld and in handheld view on desktop`: the Document Preview
must be Handheld.

- `DrawText` puts nothing between its values. Its y is the bottom of the text, 3 pixels below the baseline.
- `PlotXY` shapes, with their width in pixels: 1 and 2 circle (5), 3 and 4 square (3), 5 `×` (5), 6 `+` (5), 7 one pixel, 8 and 9 square
  with round corners (7), 10 and 11 circle (11), 12 and 13 circle (15). Of each pair the first is filled. The pen does not change them.
- Under `SetWindow` y goes up, the corner of a box is its lower left one, and a circle is an ellipse when the axes have different scales.
- `Request`, `RequestStr` and `Text` give errors 1440, 1450 and 1460 while the screen is open.
- A dotted pen draws one pen width and leaves two free, a dashed pen draws three and leaves two free. The pens are 1, 3 and 5 pixels wide.

**Names [TI].** No variable, function, program, parameter, local or label may have the name of a built-in function (error 680), a command
or a word such as `and` (910), or a constant (620); more than 16 letters are error 990. `crates/nspire-math/src/reserved.rs` has the
names. A document that holds such a name still opens: a value or list keeps working, a function or program gives way to the built-in one.

**Locals and blocks [TI].** Measured on 2026-12-22:

- The variable of the derivative, `∫`, `limit`, `nInt`, `nDeriv`, `zeros`, `nSolve`, `seq`, Σ, Π, `factor`, `expand` and their kind is
  a name of its own, also when a local of that name has a value. The answer then takes the value: `d(x^3,x)` is 12 for x = 2. `solve`,
  `fMin`, `fMax`, `impDif` and `deSolve` refuse such a variable (140).
- `when` and `piecewise` evaluate the branch they pick and no other.
- A `Func` may not hold `Try`, `Stop`, `ClrErr`, `PassErr`, `Request`, `Text` or `Wait` (450).
- `Cycle` and `Exit` may not leave the `Try` part of a block (490, at the check), nor may `Goto` (490, when it runs). `Stop` there runs
  the `Else` part with `errCode` 0.

**Text in the file [TI].** TI reads the typed spellings of a program (`<=`, `sqrt(`, `pi`, `@i`) in a document, but not `1E5` and
`d(x^2,x)`: the app stores the signs U+F000 and U+F008 for them.

**Conditions [TI].** `x^2|x=5` is 25 whatever x holds. TI works out the right sides with the stored values (`x+1|x=x+3` is 6 for x = 2);
then they count in place of these, in lists, matrices, strings and called functions too. They go in before the expression is worked out:
`gcd(x,12)|x=8` is 4 and `factor(t^2-x)|x=4` is `(t-2)*(t+2)`. The variable of `d`, `solve`, `seq` and so on stays a name:
`d(x^2,x)|x=5` is 10. An inequality on a name with a value is checked: `x^2|x>0` is `undef` for x = −3. In a function it is a
branch: after `f(x):=x^2|x>0`, `f(x)` shows `piecewise(x^2,x>0)`. `x^2|x=5 and x>0` is 25; error 200 when the value does not meet the
other condition. An earlier value counts in a later one: `x+2*y|x=y and y=z` is `3*z`, in both orders. Of two values for one name
the first counts, `x^2|x=a and x=b` is `a^2`; `x=5 and x=6` is error 200, and so is `x=x+1`. TI leaves out a condition with `or`,
and one on what `solve` is to find. `x=y|x=5` is `5=y`.

**Stored expressions [TI].** After `a:=b+1` and `b:=4`, `a` is 5, also in lists, matrices and functions. A store works out its value
first: `c:=a` keeps 5 when b changes. A value that names its own target is error 190 (`a:=a+1` with a undefined). A stored answer
`s:=solve(x^2=4,x)` is false while x is 3, and the answer again after `DelVar x`. An integral that stays keeps its variable.
After `g(x):=y=x^2`, `g(3)` is the equation `y=9`, and y gets no value.

### 12.21 Geometry

Observed 2026-12-05 in 6.3.0.119 on a new Geometry page (Handheld page size, default settings). Labels as shown;
`▸` opens a submenu, `|` marks a separator. Strings: `[str: phoenix/geog]`. Saved forms: the module comment of
`crates/nspire-doc/src/apps/geometry.rs`.

**Menu [TI].**

- `1:Actions`: `1:Pointer`, `2:Select ▸` (`1:Region`, `2:Image` and `3:Grid` disabled), `3:Hide/Show` |
  `4:Attributes`, `5:Set Conditions`, `6:Delete all` | `7:Text`, `8:Calculate`, `9:Redefine`, `A:Insert Slider` |
  `B:MathDraw`.
- `2:View`: `1:Graphing`, `2:Plane Geometry` (disabled while current), `3:3D Graphing` | `4:Show Analytic Window`,
  `5:Hide Scale` | `6:Hide Object Selection Guides`.
- `3:Trace`: `1:Path Plot ▸` (`1:Function`, `2:Parametric`, `3:Polar`, and `4:Path Setup...` disabled), `2:Geometry
  Trace`, `3:Erase Geometry Trace` (disabled). Without the analytic window the app says that the page shows no graph.
- `4:Points & Lines`: `1:Point (p)`, `2:Point On`, `3:Intersection Point(s)` | `4:Line`, `5:Segment`, `6:Ray`,
  `7:Tangent`, `8:Vector`, `9:Circle arc`.
- `5:Shapes`: `1:Circle`, `2:Triangle`, `3:Rectangle`, `4:Polygon`, `5:Regular Polygon`, `6:Ellipse`,
  `7:Parabola`, `8:Hyperbola`, `9:Conic by Five Points`.
- `6:Measurement`: `1:Length`, `2:Area`, `3:Slope`, `4:Angle`, `5:Directed Angle`.
- `7:Construction`: `1:Perpendicular`, `2:Parallel`, `3:Perpendicular Bisector`, `4:Angle Bisector`, `5:Midpoint`
  | `6:Locus`, `7:Compass`, `8:Measurement transfer`.
- `8:Transformation`: `1:Symmetry`, `2:Reflection`, `3:Translation`, `4:Rotation`, `5:Dilation`.
- `9:Settings...`: `1:Settings...` opens `Graphs & Geometry Settings` (12.15).

**Page [TI].** A new page is empty and white: no axes, the scale `1 cm` with a short bar at the top right. Points
are black dots. A drag on the empty page pans it. A right-click on the empty page opens `1 Recent ▸`,
`2 Hide/Show ▸`, `3 Select ▸`, `4 Window / Zoom ▸`, `5 Text`, `6 Delete all`, `7 Erase Geometry Trace` (disabled),
`8 Pin`.

**Tools [TI].** `Point` puts a point at each click. `Circle` takes the centre, then a click for the radius: TI
stores the centre point and the radius, not a second point. A tool keeps going after each object until Escape.
Tool hints `[str: phoenix/geog]`: `Point: Click the location (or press '(' then coordinates) at which to create
the point`; `Segment: Click two endpoint locations (or press '(' then coordinates) for the segment; SHIFT
constrains the segment to 15° increments`; `Circle: Click the center location (or press '(' followed by
coordinates) then click to define the radius (or enter the radius); SHIFT constrains the radius to integer
increments`. A name typed right after a point is placed labels it.

#### Tools and measurements (2026-12-12)

**Menu source [TI].** TI's tool palette file (`tpconfig_default.xml`, app `GEOG`) holds one tree for Graphs and
Geometry. Each view hides what it does not use. The Plane Geometry view hides Rotate, Macro, Coordinates and
Equations, Auto Rotation, Point By, Point In and Circle by 3 Points, so the menu above is complete.

**Tools [TI].** From TI's tool hints `[str: phoenix/geog]` and observation runs 2 and 3:

- Perpendicular and Parallel take a straight object, then the point the new line goes through. Perpendicular also
  takes the point first; a click on a function's graph puts that point on the graph. Perpendicular
  Bisector and Midpoint take a segment. Angle Bisector takes three points, the vertex second.
- Length, Area and Slope take an object; the next click places the result. Length takes a segment, a circle (its
  circumference), a triangle or polygon (its perimeter), or two points. Area takes a circle, triangle or polygon.
  Angle takes three points, the vertex second, and puts its text by the angle's mark (an arc of 0.9 units inside
  the angle). Directed Angle takes the same clicks and turns counter-clockwise from the first arm to the second,
  0° to 360°; its mark is green and ends in an arrow.
- A result shows `Display Digits` (Float 4: four significant digits) and the unit: `8.776 cm`, `21.51 cm²`,
  `67.38°`, `−0.1484`. Angles follow `Geometry Angle` (Degree). A result follows its objects when they move. The
  text of two points' distance hangs where the click falls along them (`t`, clamped to the two points) and stays
  where it was put when they move (`atta` 0, runs 4 and 7).
- Point On takes the object, then the place on it: one click makes nothing. Tangent takes a circle, then the
  place: it puts a point on the circle there and a short tangent with arrows.
- Intersection Point(s) of a line and a circle, or of two circles, makes both crossings at once; two lines or
  segments make their one crossing. Polygon takes corners until the first is clicked again; three corners save as
  a triangle. Regular Polygon takes the centre and a corner. Moving the pointer clockwise round the centre sets
  the number of sides: about 360° over the angle swept, 3 to 16 (`{12}` at 31°, `{4}` at 90°, `{16}` at 20°).
  Counter-clockwise makes a star `{n/k}`: k/n is the fraction nearest angle / 360° with n at most 16, k at least 2
  and no common factor (`{15/2}` at 30°, `{15/4}` at 90°, `{8/3}` at 135°, `{12/5}` at 150°; runs 5 and 7). Within
  about 15° of the corner it shows nothing. Return ends it; this app also ends it on a click.
- Actions ▸ Delete all asks `Are you sure you want to delete everything?` (`Yes`, `No`), then removes every object
  but the hidden analytic window; the view stays (run 8). View ▸ Hide Scale hides the scale bar (`ToolScale/vis`
  0, run 7). TI's label is then "Show Scale"; this app's label stays "Hide Scale".
- A drag on empty space with the pointer pans the page; TI saves the view as `vpx`, `vpy` (run 8).
- The arrow keys move the pointer by one handheld pixel, from the middle of the page, and Enter clicks there; also
  in Graphs, where the bounds of Analyze Graph follow it. **Ours:** 5 pixels, with Shift 1, and the pointer shows
  from the first arrow key on.
- Actions ▸ Text: a click, then the text, then Return. The text's top left corner is the click; it hangs on no
  object (`atta` 0).
- Actions ▸ Hide/Show: a click hides an object or shows it again (`asho` 0 or 1). While the tool is on, hidden
  objects show faint; what is built on a hidden object stays shown. This app also hides and shows texts, names
  and measurement texts (this app; a click on a point takes the point before its name).
- Actions ▸ Attributes takes a point, line, segment, ray, vector, circle, arc, triangle or polygon. A line has weight
  (`apth` 0 to 2: 1, 3 and 5 pixels) and style (`apst` 0 to 2: continuous, dotted, dashed). A point has one of 13 styles
  (`adst` 0 to 12). TI steps through the rows with the arrow keys; this app shows them in a dialog, as on a Graphs page.
- Attributes of a measurement or a Calculate result: here the digits, those of the settings or Float 1 to 12 of its own.
  The number then has `cpr` 1 and its digits in `apre`. TI's row was not seen; its texts name it `Custom Precision`.
- Attributes on a Graphs page **[TI]**: a function has weight, style, label style (`alas`: `f1`, `f1(x)`, `f1(x)=…`,
  `y=f1(x)`, `y=…`), names or values in the label (`alps`), and continuous or discrete (`adsc`) with step size and number
  of points. A parametric or polar graph can also be discrete with its points connected (`adsp`). A sequence and a
  scatter plot have a point style and points that are connected or not. A discrete graph is squares of three pixels at
  xmin + k · step. In this app the step and the number of points follow each other.
- Actions ▸ Calculate takes a free text that reads as an expression (`a*2`), then a value for each variable, then
  the place of the result. TI saves an `expression`, a `text_ref`, the result (`number` `calc`) and its text (run
  6, one variable). The result follows its values. It asks for the names in the order of the alphabet, and reads the
  variables and functions of the problem itself **[TI]**. This app takes arithmetic, functions of numbers, `!`, `nCr`,
  `nPr`, the sum, product and mean of a list, and the problem's own functions made of these. It refuses a result that
  is no number, where TI writes `undef`. TI also keeps the exact result (`tge`, `−29/9`); here `tge` is empty and
  `isgm` 1. A free text that is one number can be picked too **[TI]**: a hidden `num_` stands for it, tied by a
  `text_ref`.
- Construction ▸ Measurement transfer takes a value's text or a typed value, then a ray, a vector, an axis, a circle
  or a polygon (runs 6, 23 and 24). The new point lies that many units along a ray or vector from its start (`point`
  `meastr_r`, `meastr_v`) or at that coordinate of the axis (`meastr_a`). A circle and a polygon take one more click:
  the point where the length starts, then counter-clockwise (`meastr_c`) or in the order of the corners
  (`meastr_pol`). The point follows the value. A segment and a graph take no value.
- A line or ray shows from `sm1` to `sm2` page units after its first point: −6 and 6, for a line through one point 0 and
  the distance of the click. With `smrt` 1 it goes on to 2 units past the points on it. We write 6.000001 and −0.000001
  instead of 6 and 0: versions 1.0.x wrote those on lines that they drew across the page, and such lines in a document
  without `properties` still cross it. A drag of an end writes its new place and `smrt` 1, as TI does, so the
  points on the line stay on the part that shows.
- A point on a line or ray (`pton_l`) keeps its place as `t`: on one through two points the fraction of the way from
  the first to the second, on every other line a length (run 24).
- Settings ▸ Settings... opens `Graphs & Geometry Settings` (12.15). `Display Digits` lists `Auto`, `Float`,
  `Float 1` to `Float 12`, `Fix 0` to `Fix 12`; `Geometry Angle` lists `Auto`, `Radian`, `Degree`, `Gradian` (run 8).
  OK changes every measurement's digits at once: Float 6 shows `9.66038 cm`, Float 2 `9.7 cm`; an angle in gradians
  shows `50 grad` (TI stores it in gradians, `apre` the digits; `gg_ddig` 7 and `gg_geomang` 3 in the document).
  Fix 2 shows `2.00 cm`; TI writes a file's numbers with the document's digits as soon as it opens it (run 22). This
  app converts angles already on the page to the new unit (TI changed the unit on an empty page only). A rotation's
  typed angle stays in degrees.
- Locus takes the point whose path it is, then the point on an object that drives it (run 3). TI saves 40 places
  (`nmpt`). The path has the corners of a triangle and the ends of an arc or vector (run 22). An object in place of the
  first point leaves its copy at each of the 40 places (`locus` `locus_o`).
- Rectangle takes two corners, then a click for the height. Circle arc takes three points. Compass takes the
  radius (a segment), then the centre. Line and Ray whose second click is on a point go through that point.
- Transformations: Symmetry, Rotation and Dilation take the object, then the centre; Reflection takes the line,
  then the object; Translation takes the object, then the vector. This app also makes images of lines, rays,
  vectors and arcs; TI's saved forms of those were not seen. Rotation's angle (degrees, counter-clockwise)
  and Dilation's factor are typed after the clicks and end with Return; the value shows half a unit above the
  last click. A named point's image is named with a prime: `A '`.
- With two points TI takes the second click as the object and the first as the centre, against its hint
  `Symmetry: Click the object, and then the point of symmetry`. A point first and a segment second makes nothing.
- Saved forms: the module comment of `crates/nspire-doc/src/apps/geometry.rs`.

#### Conics, Trace, Redefine (2026-12-12, runs 9 and 10)

**Tools [TI].** From TI's tool hints `[str: phoenix/geog]` and observation runs 9 and 10:

- Ellipse takes both foci, then a point on it; Hyperbola the same. Parabola takes the focus, then a line as the
  directrix or a click for the vertex. Conic by Five Points takes five points. A click on nothing makes a point.
  Each conic is one smooth curve; TI draws a parabola out to the window's edge.
- Trace ▸ Geometry Trace takes a point; while the tool is on, each step of a drag of that point leaves a copy of
  it. The copies are not saved. Erase Geometry Trace takes them away.
- Actions ▸ Redefine takes a point, then where it goes: a click on a segment puts it on the segment. TI then saves
  the point after the segment and gives the objects new ids.
- View ▸ Show Analytic Window keeps the Plane Geometry view and shows the analytic window in its small rectangle
  on the page: a frame, the axes, the end values. A picture behind the page is faint inside it. It also shows the entry line `f1(x)=`, and the menu turns into
  the Graphs menu with `8:Geometry` (View: `4:Hide Analytic Window`, `5:Hide Axes`, `6:Grid`, `7:Hide Entry Line`,
  `8:Hide Axes End Values`). TI saves `ToolGrapher/vis` 1, `gg:mode` 0 and the lowest y's text one handheld pixel
  lower. A saved page reopens the same way. Hide Analytic Window writes it all back (runs 9 and 11).
- This app does the same: the window is a Graphs page with its own tools.
- This app draws ellipses and parabolas as exact curves at every zoom, the parabola out to the window's edges.
  Clicks find a parabola only within 100 units of its vertex. Geometry Trace copies lines and shapes too; TI's look of
  those copies was not seen.

#### Conics in the other tools (2026-12-22)

**[TI]** Intersection Point(s), Point On and Tangent take every conic. Length and Area take an ellipse and a conic
through five points that is one; a parabola and a hyperbola have neither.

- A straight object and a conic make a `sequence` `pts_lgco` with two points. A circle and a conic make `pts_cgco`, two
  conics `pts_gcogco`, both with four. A point without a crossing has the place 0, 0.
- A point on a conic is `pton_gco`. Its `t` is `−tan φ`. On an ellipse and a hyperbola φ is half the angle in the conic's
  own axes from the second focus: the point is `u·cos 2φ + v·sin 2φ`, or `u/cos 2φ + v·tan 2φ`. On a parabola the point
  is `2p·tan φ` beside the axis, with p from vertex to focus. On a conic through five points `u` goes from the centre to
  the first of them, and `v` in the direction of the curve there.
- Lengths are `length_e` and `length_c5p`, areas `area_e` and `area_c5p`.

#### Geometry on a Graphs page, the views, the guides (2026-12-21, runs 13 and 14)

**Graphs ▸ Geometry [TI].** The five submenus are Geometry's own (12.21), with `Point by Coordinates` and
`Coordinates and Equations` beside them. The objects live in graph coordinates:

- `Point` on empty space makes a free point with its coordinates in a text, `(3.02,2.01)`. On a graph the point stays
  on the graph, with coordinates. On an axis it stays on the axis, without coordinates.
- `Point by Coordinates` shows the pointer's own coordinates at the pointer, x selected. Typing replaces it, Return goes
  to y, and Return again makes the point. The point is light grey, and a drag does not move it. A coordinate that was
  not typed stays free. The expressions may name variables: the point then follows them, and TI stores it on two
  hidden numbers (`ptby2num`).
- `Intersection Point(s)` of two graphs, of a line and a graph, or of a circle and a graph makes every crossing in the
  window at once. Only the crossings of two graphs get coordinates.
- `Tangent` on a graph makes the point, a short tangent with arrows and its equation (`y=0.77x+4.75`). A click near a
  zero puts the point on the zero.
- `Perpendicular` and `Parallel` take an axis as they take a line.
- Lengths are in graph units and read `u`, areas `u²`. Angles follow Graphing Angle, not Geometry Angle: `1.344 rad` in
  a new document. A typed Rotation value is in the same unit.
- Zoom and a drag of the page move the objects with the graphs.

**Views [TI].** View ▸ Plane Geometry on a Graphs page hides the axes, the entry line and every graph, and shows the
scale and Geometry's menu. The graph stays in the document. View ▸ Graphing brings the first view back. Plane Geometry
shows only the objects that were made in it. Graphing shows them too, faint, with their texts in full. With the analytic
window the scale stays, and the header shows no angle unit. Hide Axes takes the window's frame too (run 19). Nothing
asks first, and Undo goes back (run 18).

**Object selection guides [TI].** The object under the pointer draws thick, with its name beside the pointer: `point`,
`point Q`, `graph f2`, `axis x`, `text`. A point tool over a path shows `point on`. Where several objects lie at the
pointer, a `tab` badge follows the name, and Tab goes on to the next one. View ▸ Hide Object Selection Guides takes the
words away, and the item then reads `Show Object Selection Guides`. The object still draws thick.

**MathDraw and Select ▸ Region [TI] (2026-12-22, run 18).** Every point that MathDraw makes gets a name. A round stroke
that is a little flat gives an ellipse. A box gives two free corners and a rectangle, a three-sided stroke a triangle.
TI also stores each side of the two as a segment. Region draws a dotted box from the first click to the second; the
tool stays on until Esc. `Image` and `Grid` beside it are grey on a page without one.

**Point On [TI].** It takes a triangle, a polygon, a circle arc and an ellipse too. A point on a polygon can go round all
its sides.

**Set Conditions [TI].** A click on an object or on a graph opens `Conditional Attributes` with `Show When:`,
`Line Color:`, `Fill Color:` and `Colors...`. The two colours are numbers from 1 to 15. While Show When is false the object
is hidden with its label. The tool stays on and shows hidden objects grey, and a click on one opens the dialog again.
TI stores the condition (`lhf`) and also the answer in the object's own tick (`asho`), so a file says 0 there when the
condition was false at the save. Hide/Show then asks to change the condition (`Object Has Conditions`).

**Path Plot [TI].** The graphs vanish, and the plot stands at the left end of the window. A small bar in the page's
corner has Reset and Play. The coordinates of each graph's newest point stand at the bottom right (`f1: (-10, 22)`), a
dotted line marks x. The arrow keys step, a number goes to its value. Path Setup has Graph Type, Path Step, Show Future
Path (off) and Show Point Coordinates (on). At most 4 graphs plot at once.

**A right click [TI]** on the empty Geometry page opens a menu: `Recent`, `Hide/Show`, `Select`, `Window / Zoom`, `Text`,
`Delete all`, `Erase Geometry Trace`, `Pin`. On an object: `Recent`, `Label`, `Attributes`, `Hide`, `Delete`, `Redefine`,
`Coordinates and Equations`, `Measurement`, `Geometry Trace`, `Pin`, `Color`, `Conditions...`.

- `Recent` lists the last nine tools, the newest first, over all documents. A tool the page lacks is grey.
- `Hide/Show` holds `Hide Selection`, `Hide Grid`, `Show Dot Grid` and `Show Lined Grid`, all grey on a plain Geometry
  page.
- `Redefine` is on for a point only. `Coordinates and Equations` is grey on a Geometry page; on a Graphs page a segment
  has it grey, a point and a circle have it on.
- `Measurement` holds `Length` and `Area`. Both are grey on a point, `Area` on a segment. A choice measures at once and
  puts the text beside the pointer.
- `Color` holds `Line Color`, `Fill Color` and `Text Color`; what the object lacks is grey.
- `Pin` holds the object where it is (`pin` 1); on the empty page it holds the page: `bkgp` 1 for the Graphing view, 2
  for Plane Geometry. The item then reads `Unpin`.
- On a measurement: `Attributes`, `Hide`, `Delete`, `Store` (grey), `Variables ▸`, `Pin`, `Attach`, `Detach` (grey),
  `Conditions...`. On a free text: `Hide`, `Delete`, `Calculate`, `Convert to geometric`, `Pin`, `Attach`, `Detach`
  (grey), `Conditions...`.
- On a graph: `Label` (grey), `Attributes`, `Hide`, `Delete`, `Edit Relation`, `Trace ▸`, `Analyze Graph ▸`, `Table ▸`,
  `Pin`, `Color ▸`, `Conditions...`. On an axis: `Attributes`, `Hide/Show ▸`, `Window / Zoom ▸`, `Pin`, `Color ▸`,
  `Conditions...`.

This app differs:

- A side of a polygon becomes a segment when a tool takes it, not when MathDraw draws the polygon.
- In the right-click menu `Hide/Show` is the tool, not a submenu, and `Recent` leaves out what the page lacks. Grey here
  and not in TI: a circle's equation, `Attach` while no other text is on the page, and `Window / Zoom` on a page
  without graphs, where it has nothing to show.
- `Attach` shows a box round each other text, with a handle at its right and one below. A click on a handle hangs the
  picked text there, with all that hangs on it. A side in use has no handle, and a text at the right of another has none
  below (**[TI]**). A drag of the head moves the group, a drag of a hung text nothing. A click selects the group, and
  `Delete` takes it. In a group `Calculate`, `Convert` and `Pin` are grey. `Detach` ends the group where it is.
- Stored (**[TI]**): the text that holds has `tgtr` or `tgtb`, the hung one `tgfr` or `tgfb`, each the rank of the other
  among all `text` and `label` objects of the page, from 1. Each edit that adds or removes a text writes them again. A
  hung text has its corner at `x + w`, `y` of the other, or at `x`, `y − h`.
- A free text of a Graphs page goes with its axes: `an_text_`, the axes in `par`, and `px py` in graph units. `Convert to
  geometric` makes it a `text_` without them, which stays on the page while the window moves. The item then reads
  `Convert to analytic` and undoes that (**[TI]**). On a Geometry page `Convert to analytic` stores the same with the axes
  of the analytic window. The text then shows only with that window, as in TI's software (**[TI]**).
- The label of a line, ray, segment or vector is `lbl_l`, of a circle `lbl_c`, of an arc `lbl_ca`, of a polygon
  `lbl_pol`, of a conic `lbl_gco`: its corner is the place at `t` plus `dx dy` (**[TI]**). `t` is what a point on the
  object has there.
- `Variables ▸ Store Var...` asks for the name in a window; TI writes `var:=` on the page. The number then has the name
  (`lbl`, `stat` 8208), its text is `name=8.57`, and the variable has the value with 14 digits. It follows the figure
  until `Unlink`, which writes `stat` 16 and leaves the name in the text (**[TI]**). The name is bold while the link
  holds, and italic after it.
- `Variables ▸ Link To` (**[TI]**) gives a number the value of a variable, and each follows the other. The length of a
  segment or between two points moves its second point along the line; `tge` then holds the value as the variable has
  it, and a drag empties it. TI refuses every other measurement, a length of zero or less, and an entry such as `b:=-2`
  that asks for one: "Cannot accept change, variable in use: Requested value is out of allowed range." The variable
  keeps its value. A page links a variable once.
- A result of Calculate has its numbers after the expression in `par`, and `iobj` says which of them each variable has,
  from 1: `vars` `a b c` with `1 2 3`. With `1 1 1` TI gives all three the first number (**[TI]**).
- A free text that is a number takes both too, from the toolbar's Variables button only (**[TI]**). It gets a `num_` (`tge`
  2., `lbl` a, `stat` 8208), a `text_ref` from the text to it, and reads `a=2.`.
- A line of words in the page's corner names the tool in use and its clicks. TI shows an icon there, and the words when
  the pointer rests on it.
- Path Plot steps every 0.1 s; TI's pace was not measured.
- Region's tool ends with the second click, so that the objects can be dragged at once.
- Beside a coordinate that names a variable, one that was not typed keeps its value.
- An angle's text stays right of the vertex. TI puts it left where it would leave the page.

### 12.25 Question (student side)

Observed 2026-12-12 in 6.3.0.119 on crafted documents (Handheld page size); menu and strings read from
`phoenix.dll` **[TI]**. Saved forms: the module comment of `crates/nspire-doc/src/apps/question.rs`.

**Page.** The question text sits in a grey band at the top. Below it is the answer area: round buttons for
one choice, check boxes for several, a white box with a blue border for typed answers. Tab moves from the
question to the answer area, Down moves between choices, Enter selects one. The text and the choices keep the colours,
fills, sizes and styles of the teacher. An empty box of an open response says `Student: Type response here.` in grey.

**Pictures in the text [files].** The question's r2dtotree holds a picture as a Notes page does: `leaf` `1widgetNode`
with `baseWidth` and `baseHeight`, in a `1para` of its own. The app shows each under its line, not wider than the page.
**[TI]** `Insert ▸ Image...` is grey on a Question page: the answer of a student is stored as plain text.

**Menu [TI].**

| Menu          | Items                      |
|---------------|----------------------------|
| Clear Answers | Current Question, Document |
| Check Answer  | Check Answer               |
| Insert        | Expression Box, Chem Box   |
| Format        | Format text...             |

The context menu holds Check Answer and Clear Answer in Question. The Check Answer submenu shows in exam
documents too. Its item works only in a self-check document once an answer is selected (TI's help text).

**Question types [TI].** Each type has its own answer area:

| Type               | Answer area                                                                          |
|--------------------|--------------------------------------------------------------------------------------|
| Expression, number | `Enter expression:`; with work, `Starting expression:`, `Steps:` and `Final answer:` |
| Equation           | one box for each answer behind `y=` or `f(x)=` (at most 5), with work the same three |
| Coordinate points  | `(` box `,` box `)` for each point                                                   |
| Lists              | one box for each list, behind its name                                               |
| Chemistry          | one line; digits after a symbol become subscripts                                    |
| Open response      | text; Insert puts an expression box or a chem box at the caret                       |
| Image, Label       | a white box on the picture for each label, its letter to the left                    |
| Image, Point On    | a round button (one answer) or a check box (several) on the picture for each point   |

The picture and its places keep their proportions to the page width; the page scrolls. The letters are A to Z, then
1, 2, …

The saved answer names its parts: `expression(x^2)`, `equation(y=2*x)`, `point(1,2)`, `list({1,2},"list1")`,
`chemistry("H₂O")`. In an open response, a box is `\0el {x^2}` or `\chem {H₂O}` inside `text("…")`. An image question
keeps its answer only in the state of its program: the comment of `crates/nspire-doc/src/apps/question/image.rs`.

**Clear Answers.** TI keeps the names of the boxes and of a text, with nothing in them: `text("")`, `expression()`.
A choice becomes `choice(_)`, several choices `choices({})`, and the variable an empty list. This app does the same.

**Check Answer [TI].** A right answer gives `Your current answer is correct.` with OK. A wrong one gives
`Your current answer is incorrect.` with Show Correct Answer and Try Again. Show Correct Answer marks the
right choices with a check mark; other types show the correct answer at the bottom of the page. An image question
writes the letters there (`Correct Answers: A, B`), or a line for each label. The marks stay
until the document is opened again. A number is right within the tolerance of the question. An expression or an
equation is compared as text, without spaces, case and extra parentheses. If the question accepts equivalent
answers, the math engine compares the two instead. A label is compared without spaces at its ends, and without case
if the teacher chose that. Every label must have a text. The points must be exactly the right ones.

**This app.** Every type is answered in boxes and stored as TI stores it. A Drop Points question (`type="2"`) also
has a graph from −10 to 10: a click puts the first point without coordinates on the nearest whole numbers, or moves
the nearest point there. The window and the snap are not TI's: no document with such a question was at hand. With
`show="1"` each point has its coordinates beside it. Format text... is grey. In TI's software it is on for an open
response, but every control of its Format Text panel is grey, with a selection too **[TI]**; on an image question the
item itself is grey. The saved response holds no formatting.
Authoring (Teacher Software) is left out.

### 12.26 Vernier DataQuest

Observed 2026-12-12 in 6.3.0.119 on Getting Started 5.7 and 5.9; menu read from `phoenix.dll` **[TI]**.
Stored form: the module comment of `crates/nspire-doc/src/apps/dataquest.rs`.

**Page.** A left column holds the Start Collection button, three small buttons (collection setup, mark, keep),
the details of the view and, at the bottom, the view buttons Meter, Graph and Table. Meter details list `Mode`,
`Rate` and `Duration`; Graph and Table details list the runs. The Meter view shows each sensor's unit and name.
The Graph view plots the traced column against time on the stored axes. The Table view shows every run's
columns under a run header. A column has its full name as its heading where that fits, else its short name. A meter
has the hollow marker of its column at the left. With Events With Entry, the Meter details list `Event Name`, the name
of the column that the run is recorded over.

**Graph view [TI].** Each axis has a number at both ends, and at the ticks that leave them room; zero is `0` without
decimals. A line stands at y = 0. The title of the x axis is the heading of its column where the document stores the
word `test`, which TI writes into a page that it has not drawn. The details show the x examined, `---` without one, and
the last reading. Each analysis has brackets at the ends of its range: Statistics at the height of the mean, the others
on the curve, and all at the foot of the graph where the range holds no reading. A prediction has an open circle at
both ends and a filled one at each point between. The app marks the points between only where they are clear of each
other.

**Menu [TI].** Experiment, Data, Graph, Analyze, View, Options, Send To; 71 items (the tree is the `MENU` table of
`crates/nspire-desktop/src/ui/dataquest/menu.rs`).

**Statistics [TI].** Analyze ▸ Statistics opens a `Stats:` box: `Stats: on run2.Temperature`,
`Range: [0, 600]`, then `Mean`, `Min`, `Max` and `Dev` with nine digits. Dev is the sample standard deviation.

**Integral [TI].** Analyze ▸ Integral opens an `Integral:` box: `Integral: on run2.Temperature`,
`Range: [0, 600]`, `Samples: 600`, `Area: 52171.265644940` (the trapezoid area over the samples). After OK the
area under the run stays shaded and an `Integral:` part shows in the details.

**Curve Fit [TI].** Analyze ▸ Curve Fit ▸ Linear, Quadratic, Cubic, Quartic, Power (ax^b), Exponential (ab^x),
Logarithmic, Sinusoidal, Logistic (d ≠ 0), Natural Exponential, Proportional. The box is titled `Fit: Linear`,
then `Fit2: …` and `Fit3: …` for the next fits. Its lines: `Curve Fit on run2.Temperature` (`Curve Fit2 …`), the
kind, `Range`, `Samples`, the form, the coefficients with nine digits and a U+2212 minus, then `r` and `r²`.

| Kind                | Form                       | Last lines | How TI's figures come out                                    |
|---------------------|----------------------------|------------|--------------------------------------------------------------|
| Linear              | `mx + b`                   | `r`, `r²`  | least squares                                                |
| Quadratic           | `ax² + bx + c`             | `r²`       | least squares; `r²` is 1 − SSE/SST                           |
| Cubic               | `ax³ + bx² + cx + d`       | `r²`       | the same                                                     |
| Quartic             | `ax⁴ + bx³ + cx² + dx + e` | `r²`       | the same                                                     |
| Power (ax^b)        | `ax^b`                     | `r`, `r²`  | a line through (ln x, ln y)                                  |
| Exponential (ab^x)  | `ab^x`                     | `r`, `r²`  | a line through (x, ln y)                                     |
| Logarithmic         | `a + b*ln(x)`              | `r`, `r²`  | a line through (ln x, y)                                     |
| Natural Exponential | `a * e ^ (−c * x)`         | `r`, `r²`  | as Exponential, c = −ln b                                    |
| Proportional        | `a * x`                    | `RMSE`     | not least squares through 0: TI's a differs in the 9th digit |

All figures in rows 1 to 8 match TI's on Getting Started's run2 to the last digit. `RMSE: 1478.41190` is √SSE,
with five decimals. After OK the fit stays drawn in black and listed in the details. Analyze ▸ Remove lists each
analysis (`Fit1: Linear`, `Fit2: …`) and `Remove All`.

**Strike and Restore [TI].** Dragging over the graph selects a region of x: a grey band between two lines. Data ▸
Strike Data ▸ In Selected Region strikes the rows inside it, Outside Selected Region the other rows of the plotted run.
Struck rows stay in the table, struck through. They leave the graph (the line runs straight from the last row kept to
the next), every analysis and the run's lists, where they are `_` (an empty cell is `#UNDEF`). Restore Data ▸ All Data
brings back every row of every run. A selected region is also the range of Integral, Statistics and Curve Fit.

**Analyses on the page [TI].** Each analysis is a `vst:graphHelper` of its graph: kind, traced column, range, fold
state, and for a fit its coefficients, `r`, `r²` and `RMSE`. A fit follows the data: each edit of the readings in its
range computes it again, and so does a collection over its run. With all of them struck it stays in the list without coefficients and without its line, and
Restore Data brings it back. The details show three digits, the box nine. `r`, `r²`
and `RMSE` have significant digits without trailing zeros. RMSE is √SSE. Only Sinusoidal, Logistic and Proportional
show it.

**Graph settings [TI].** Examine Settings has `Position and Delta` and a box for each trace. Point Options has `Mark:`
None, Regional or All, and `Connect Data Points`. Autoscale Settings has a choice for during and after a collection.
Derivative Settings is the number of points of a slope (5). Window Settings refuses equal limits. All of them are
fields of `vst:graphView`, except the derivative points (`vst:slopeoffset` of the controller). Autoscale Now puts
readings from 72 to 163.4 on an axis from 70 to 170 with a tick each 20, and 86 to 305 on 50 to 350 with a tick each
50.

**Columns and data sets [TI].** Data ▸ New Manual Column... and New Calculated Column... add a column to every data
set. Column Options has Name (30 characters, no commas), Short Name, Units, Color, Point Marker and Displayed
Precision; a manual column also has Generate Values (Start, End, Increment), a calculated one Expression. A new manual
column is `Manual`, `M`, two decimals; a calculated one is `Calculated`, `C`, three significant figures. `vst:color`
counts Dodger Blue, Black, Blue, Brown, Dark Gray, Gray, Light Gray, Green, Magenta, Medium Gray, Navy, Orange, Red,
Purple, Yellow, White from 0. `vst:PPType` counts Pentagon, Square, Pennant, Rectangle, Rotated Diamond, Inverted
Triangle, Tilted Square, Circle, Rotated Rectangle, Triangle, Pointer, Diamond, Double Hash from 0; −1 is a Circle. The
graph shows hollow markers, the details beside it filled ones. Cells of a
manual column take typed numbers and words. A cell of words leaves graphs and analysis. The list of its column holds
the word as a variable (`{1.*undef,1.5,fast}`), without DataQuest's flag. New Data Set starts an empty `runN` with the same columns, each in the next colour
and marker; the sensors and meters go over to it. Store Data Set does so only when the newest run holds data. A data
set holds at most 2500 rows. The list of a column is `run1.temperature`; a name that starts with a digit gets `var_`
(`run1.var_2dist`).

**New Experiment [TI].** A box `Unsaved Data` asks `Are you sure you want to clear all of the data and settings?`,
with Yes and No. Yes leaves the problem one empty `run1` with the columns `x` and `y`, and every DataQuest page of it
starts again: axes from 0 to 100, no title, no analysis, no meters. The page shown goes to Meter.

**Copy and paste [TI].** A copied page brings the runs of its problem, their lists and the `meter.…` variables. A run
that the problem has already does not come twice, so a copy in the same problem adds none. A run whose name is taken
gets the first free name: `run1` becomes `run3` beside `run1` and `run2`. All runs of a problem have the same columns,
so each run gets the missing ones, empty. A problem without data also gets the sensors and the collection settings.
This app does the same when a page moves to another problem. It compares the readings: a run that changed after the
copy comes as a run of its own. It also brings empty runs into a problem without data, where TI's first paste leaves
them out.

**Replay [TI].** Experiment ▸ Replay plays a recorded run as if it were being collected. Start Playback becomes Stop
Playback, and Pause/Resume works, while it plays. Advance One works while it is paused. Playback Rate... has `Playback
Rate:`, a number greater than 0, and `Repeat`. Advanced Settings... opens `Advanced Replay Settings`: `Data Set:`
(`Most current` or a run) and `Base Column:` (a column, at first Time, or `Row Numbers`). Both boxes also have Start.
Advanced Settings, Collection Setup and Store Data Set are grey during a playback, and the collection button becomes
Pause or Resume, with Stop and Advance One. The settings are the `vst:replay_…` fields of `vst:dataWorld`.

**Send To [TI].** Lists & Spreadsheet, Data & Statistics or Graphs: a new page after this one with the run's lists.

**Print All Settings [TI].** Print Current View, Print All Views, or More... with a box for each view. Stored as
`vst:printAllflags`: 1 for the view shown, else the sum of 2 (Meter), 4 (Graph) and 8 (Table).

**Greyed without a sensor [TI].** Start Collection, Keep Current Reading, Extend Collection, Photogate Timing, Drop
Counting, Triggering ▸ Set Up, Enabled and Disabled, and Calibrate.

**Live collection (experimental).** It is tested with a simulated sensor only, not yet with a real one. On Linux the
app reads a Go!Temp, a Go!Link with an analog sensor, or a Go!Motion on a USB port of the computer. The sensor shows on
the Meter view by itself, and [Live sensors](install.md#live-sensors) tells how to give a user access to it.

- Start Collection becomes Stop Collection. The run starts with a reading at 0 and ends after the duration of
  Collection Setup. Until somebody sets one, the sensor brings its own rate and duration: 0.5 s and 180 s for Go!Temp,
  0.05 s and 5 s for Go!Motion **[TI]**.
- **[TI]** `Use Recommended Sensor Settings` in Collection Setup (`vst:usetyp`) lets a sensor bring its own rate and
  duration when it is connected. Typed values hold with the box on or off. To put it on again brings the sensor's own
  values back at once.
- Collection Setup shows the `Number of points:`, the duration divided by the interval plus 1 **[TI]**. With `Strip
  Chart` (`vst:strp`) a collection goes on until Stop Collection. It keeps the newest points of that number, the graph
  moves on with them, and Extend Collection is grey. The Meter view then says `Time Based (Strip Chart)` **[TI]**.
- With readings in the newest run, `Unsaved Data` asks to Store or Discard them **[TI]**. Discard fills that run again.
- Keep Current Reading puts one reading in a run of its own. Extend Collection goes on with the newest run for the
  duration once more; during a collection it adds that time.
- Set Up Sensors (experimental), or a click on a meter, sets the unit, Zero and Reverse of each sensor. Zero is not
  offered for temperature, pH and concentrations.
- Collection Mode ▸ Events With Entry and Selected Events ask for `Name:`, `Units:` and `Average over 10 s` **[TI]**.
  The name and the unit are those of the first column. After Start Collection, the button Keep Current Reading adds a
  row and the graph shows the present reading in its middle. Events With Entry asks `Enter Value:` and shows the
  `Previous Value:`. Selected Events numbers the rows. With the average, a box counts down ten seconds and the row
  holds the mean **[TI]**.
- Another mode needs an empty problem: with readings in it, `Unsaved Data` asks to Discard them or to Cancel **[TI]**.
  Undo brings them back.
- Advanced Setup ▸ Triggering ▸ Set Up... opens `Configure Trigger`: a sensor, increasing or decreasing through a
  threshold, and the percentage of points to keep before the event **[TI]**. A time based collection then shows
  `Waiting for Trigger Event...`. The event is at time 0, and the points before it have times below 0 **[TI]**. The
  trigger stays until Disabled or New Experiment.
- Calibrate ▸ sensor ▸ Manual Entry, Two Point or Single Point sets the coefficients of `K0+K1*V` or `K0*K1^V`. Heart
  rate, EKG, motion and the stainless steel thermometer have no calibration **[TI]**. It holds until the sensor is
  unplugged, or stays in the document with `Save Calibration with Document`.
- Advanced Setup ▸ Configure Sensor lists the sensors connected and opens Set Up Sensors for one of them. Below them
  come the offline ones as `Offline:SENSOR` and `Add Offline Sensor` **[TI]**.
- Add Offline Sensor opens `Select Sensor` and gives the page a meter without a reading **[TI]**. A click on the meter
  sets the unit and Reverse. When a sensor of the same kind is connected, it takes these settings and the place of the
  offline one. A unit that the sensor does not have is left out. `Offline:SENSOR` asks to Remove it.
- **[TI]** The button Add in `Select Sensor` takes the sensor and asks for the next one. An offline sensor gets an empty
  column and a meter at once, and Remove takes both out. The document stores it as a `vst:snsr` with `dchn` −1, `dtyp` 0
  and `dstm` 0, without a `vst:devc`.
- **[TI]** With Use Recommended Sensor Settings on, Add and Remove also set the rate and the duration that suit the
  sensors: the longest interval and the longest duration of all. Go!Motion has 0.05 s and 5 s, a spirometer 0.04 s and
  20 s, both together 0.05 s and 20 s. Without a sensor they are 0.2 s and 40 s again.
- **[TI]** A Go!Motion, connected or offline, also brings the calculated columns `Velocity` and `Acceleration`, with the
  expressions `derivative (Position, Time, 1, 0)` and `derivative (Position, Time, 2, 0)`. They have no meter. Their
  ranges in the file are ±5 and ±100. A graph starts at the range of its column while the column has no values. For an
  offline sensor that is the range of the sensor: Flow Rate ±4, Temperature 0 to 50.
- A graph of `Velocity` or `Acceleration` stays one when a collection starts, and fits its values at the end.
- **[TI]** A derivative over `2h+1` points (Derivative Settings) is the weighted mean of the slopes between the rows
  `r−k` and `r+k`, for `k` from 1 to `h`, with the weights `h+1−k`. The first and the last row stand for those beyond
  them. The second derivative is the derivative of the first.
- Photogate Timing and Drop Counting stay grey: they need a digital sensor on a Lab Cradle, which this app does not
  read.
- A reading that was lost is an empty cell. When a sensor is unplugged, the run keeps what was read.
- Two sensors fill two columns and a graph each. A page that is left ends its collection.
- The readings are stored as TI stores them: columns `Time` and `Temperature` before `x` and `y`, their lists, the
  sensor with its calibration, and `meter.temperature`.

**This app.** The left and right arrow keys move the examined reading; with Shift they extend the region. TI's software
also lists a sensor as offline when the document holds its readings; this app lists only one without readings. TI's
software loses the name and the unit of the events when no sensor is connected; this app keeps them. In a replay by a base column, its values count as seconds; by row
numbers, one row comes each second. The playback boxes have no Start button. Zoom In and Zoom Out halve and double the
ranges exactly, where TI rounds them. Send To gives a sheet the columns of every run, Data & Statistics
a scatter plot of Graph 1's first trace, and Graphs a scatter plot of each trace of Graph 1. Print puts each view that
Print All Settings names on its own sheet. Undo covers every change, one step each; a playback changes nothing in the
document.

### 12.27 Script Editor

Read from `docfw.jar` (`LuaIdeMenuBar`, `strings.properties`) **[TI]**; not opened in TI yet.

**Opening.** Insert ▸ Script Editor ▸ Insert Script asks `Enter title for this script.` and refuses a title
over 32 characters (`The script name must not exceed 32 characters.`). Edit Script opens the script of the
active Lua page.

**Menu bar [TI].** File: Close Ctrl+W, Set Script Ctrl+S, Print Ctrl+P, Focus Script, Set Minimum API, Set
Permissions, Exit. Edit: Undo Ctrl+Z, Redo Ctrl+Y, Cut, Copy, Paste, Find Ctrl+F, Replace Ctrl+R, Goto Line
Ctrl+G, Set Script Title. Debug: Suspend Script, Resume Script, Enable Breakpoints, Disable Breakpoints, Step
Into, Step Over. View: Restore Editor to Defaults, Zoom ▸, Title in Document View, Toolbar Text Labels, Tools ▸
(Show Tools Panel, Callstack, Globals, Console, Locals, Resources). Help: TI-Nspire™ Script Editor API.

**Close [TI].** With changed text, Close asks `You have unsaved content in {title}. Do you want to save before
this script is closed?` (title `Save Script`).

This app asks the same question when the document closes or the app quits with an editor open; Cancel keeps
both open.

**This app.** All items work; 12.31 says how, and what differs.

**Lua pages.** A Lua page runs its script (editor-design 7.9.1): `on.paint` draws on a white page, the timer,
keys and clicks reach the `on.*` handlers. An error stops the script and puts TI's error page in place of the
page. TI's Stopwatch runs.

**Error page [TI].** Observed in 6.3 with a script that indexes a nil local: bold black text on white, `Error`,
`Page 1.1 has encountered an error.`, `Please contact the author with the following information.`, then
`Line 5:` and Lua's message `attempt to index local 't' (a nil value)`. No buttons showed. The fault was on line
4 of the stored script; 12.31 says why.
The strings also hold `Insufficient Memory`, `This application was stopped because of insufficient available
memory.`, `Recover` and `Restart Script`; this app shows the memory text for a script out of memory.

### 12.28 Insert ▸ Widget

Observed 2026-12-12 in 6.3.0.119 with `stopwatch.tns` in MyWidgets.

**Dialog [TI].** Insert ▸ Widget (after Vernier DataQuest™ in the Insert menu) opens `Widgets`: a list of the
documents in MyWidgets by file name without `.tns` (`stopwatch`), the first one chosen, and the buttons Add and
Cancel. Add puts page 1 of the widget document after the current page and shows it. TI gives the new page's
application a fresh GUID and sets `sc:schk` to the document's type.

**This app.** The same dialog and Add. MyWidgets sits beside the library folder set in Preferences, as in TI's
own document folder (`MyLib` and `MyWidgets` side by side). TI installs `stopwatch` there; here the folder starts
empty, and the empty list names it. An application GUID the document already has gets a fresh one; a new GUID for
every insert is not done.

### 12.29 Sliders

Read 2026-12-21 from TI's code (6.3.0.119, `phoenix.dll`) and watched the same day in TI's software. Sliders are on
Graphs, Geometry, Notes and Data & Statistics pages.

**New slider [TI].** Insert Slider opens Slider Settings with the first unused name of `v1`, `v2`, ... The names of the
whole problem count. The slider starts at 1, from −5 to 5, with an automatic step, horizontal, `Float 3`, with its
variable and its scale shown. OK puts it at the right of the page, always at the same place, ready to be moved: a
frame is around it until a click elsewhere.

**Look [TI].** The slider has no paper and no border: the page shows through. The marker on the track points at the
scale. It takes the accent colour with the keyboard focus. A minimized slider shows two arrows before `v1 = 1.`, side
by side, or one above the other when it is vertical. An arrow is grey at its end of the range. A minimized slider has
a thin frame while it has the focus. A vertical slider has its scale at the left of the track, and the marker points
to it. The ends of the scale have the digits of the document (`6.28319`); `Display Digits:` is for the value.

**Values [TI].** The automatic step is a tenth of the range. The grid of values stands on the current value, not on
the minimum. The thumb takes the nearest value of the grid, and a tie goes up. A value that the slider set is a
decimal (`3.`); a number typed in the settings stays as typed. An expression becomes its value: the maximum `2π` is
stored as `6.28318530718`.

**Keys [TI].** Left and Down go one step down, Right and Up one step up. Home and End go to the ends. Page Up and
Page Down go to the next of three points: the minimum plus a quarter of the range, the minimum plus half of it, and
three quarters of the range without the minimum. So on −5 to 5, Page Down goes from 5 to 0. Delete and Backspace
delete the slider; its variable stays. While the slider is moved, the arrows shift it by 2 pixels. Each key is one
undo step, and so is a whole drag.

**Typing on the slider [TI].** A click on the name, the value or an end of the scale opens a field there. Enter stores
the text. A value that is no number gives `Error: Input argument must be numeric`.

**Animation [TI].** An animated slider goes one step every 500 ms and starts again at the minimum after the maximum.
A document saved with an animated slider opens with it moving.

**Context menu [TI].** `Move`, `Settings...`, `Minimize` (`Maximize`), `Animate` (`Stop Animate`), `Delete`.

**Slider Settings [TI].** The dialog has, in this order:

| Field                                      | Choices                                                           |
|--------------------------------------------|-------------------------------------------------------------------|
| `Variable:`                                | a name, or one of the problem's numeric variables, with its value |
| `Value:`, `Minimum:`, `Maximum:`           | a number or an expression with a value, such as `2π`              |
| `Step Size:`                               | `Automatic`, `Enter Value...`                                     |
| `Style:`                                   | `Horizontal`, `Vertical`                                          |
| `Display Digits:`                          | `Auto`, `Float`, `Float 1` to `Float 12`, `Fix 0` to `Fix 12`     |
| `Minimized`, `Show Variable`, `Show Scale` | check boxes                                                       |

OK checks the name, then the step (`Enter a valid step size value.`), then the range (`Error: Invalid value(s).
Minimums must be smaller than maximums`). A value outside the range is stored, with the warning `Current Value is
outside slider range. Slider will not display properly.`

**Create Sliders [TI].** A graph entered with one to four names without a value opens `Create Sliders`: `Create a
slider for:` and a check box for each name, all checked. OK makes a slider with the value 1 for each checked name, one
above the other at the left. More than four names open nothing. One undo takes the graph and its sliders away.

**Saved form [TI].** A page keeps a slider as `wdgt type="Slider" ver="2.0"`. A Notes page keeps the same XML, as
text, in the attribute `sliderString` of a leaf. When a document opens, the value of the variable wins over the saved
one.

**This app.** All of the above, with these differences. The sliders of Create Sliders are an undo step of their own.
A name typed on the slider is checked as in the settings; TI's answer to a wrong one was not observed. While a slider
moves, the page computes the newest value only, at most once a frame. The value goes into the document when the slider
rests; spreadsheet formulas follow then. The values of an animation are no undo steps and are not saved; `Stop Animate`
stores the one shown. A page shows its first 50 sliders and keeps the others. An expression typed for a limit or the
step is stored with 16 digits, not 12, so three steps of `1/3` end at 1. A limit typed on the slider that leaves the
value outside gives no warning; TI's answer was not observed.

### 12.30 3D Graphing

`View ▸ 3D Graphing` of a Graphs or Geometry page. Observed 2026-12-21 on a Handheld page with default settings.
Labels as shown. Numbers come from saved documents and screenshots unless a line says **[TI]**.

**Menu [TI].**

- `1:Actions`: `1:Pointer`, `2:Rotate(r)`, `3:Hide/Show` | `4:Attributes`, `5:Set Conditions`, `6:Delete all` |
  `7:Insert Slider` | `8:Auto Rotation(a)`.
- `2:View`: `1:Graphing`, `2:Plane Geometry`, `3:3D Graphing` (disabled while current) | `4:Hide Box`, `5:Hide Axes`,
  `6:Hide Legend`, `7:Show Entry Line(Ctrl+G)`, `8:Hide Box End Values` | `9:Orthographic Projection`,
  `A:Perspective View`. The projection in use is disabled. A `Hide` item reads `Show` while its part is hidden.
- `3:3D Graph Entry/Edit`: `1:Function`, `2:Parametric`.
- `4:Range/Zoom`: `1:Range Settings...`, `2:Aspect Ratio...` | `3:Shrink Box(÷ or <)`, `4:Magnify Box(× or >)` |
  `5:x-y-z Orientation(o)`, `6:x-y Orientation(z)`, `7:y-z Orientation(x)`, `8:x-z Orientation(y)`.
- `5:Trace`: `1:z Trace`, `2:Trace Setup...`.
- `6:Settings...`: `1:Settings...`.
- Context menu of a graph: `1:Recent ▸`, `2:Hide Label`, `3:Attributes`, `4:Hide`, `5:Delete`, `6:Edit Relation`,
  `7:Trace ▸`, `8:Color ▸` (`Line Color`, `Fill Color`, `Custom Plot Color`), `9:Conditions...`.
- Context menu of the page: `Recent ▸`, `Hide/Show`, `Rotate`, `Auto Rotation`, `Range/Zoom ▸`, `Delete all`,
  `Background Color...`.

**Entry line.** A checkbox and `z1(x,y)=`, up to `z99`. Up at `z1` goes to `z99`. Enter draws the graph and hides the
line. Ctrl+G shows it again with the first free name. The view opens with the line shown while the page has no 3D
graph. The parametric form has three rows, `xp1(t,u)=`, `yp1(t,u)=` and `zp1(t,u)=`, and a button for the parameters.
`3D Plot Parameters`: `tmin` `0.0`, `tmax` `2*π`, `umin` `0.0`, `umax` `π`. A wrong order gives
`umin must be less than umax`.

**Defaults.** Ranges −5 to 5, scales `Auto`, eye θ 35°, eye Φ 160°. The number in the name picks the colour, as for
functions: `z1` blue, `z2` red, `z3` black, `z4` magenta, `z5` green, `z6` orange, `z7` brown, `z8` blue. The lines of a
new surface are black. It has
`Surface + Wire`, resolution 21 by 21, transparency 30, shading 50. Its label is hidden. `z Trace`: 20 steps,
resolution 21, transparency 20, Dodger Blue.

**Turning the box.** With `Rotate`, Right takes 0.05 rad from θ and Up adds 0.05 rad to Φ. A drag across the whole page
is half a turn, and so is a drag up the whole page. The orientations are θ 0, Φ π/2 for x-y; θ π/2, Φ π for y-z; θ 0,
Φ π for x-z; the default for x-y-z. Escape ends `Rotate`, `Auto Rotation` and `z Trace`.

**Shrink and Magnify Box** step through a table of distances. The default is 1.9, number 4 in the table.

**z Trace** cuts the graphs with a level plane and shows `z=0` at the bottom right. Shift+Up raises it by a step: the
height of the box over the number of steps, 0.5 by default. The height is saved.

**Projection.** θ (h) and Φ (v) give the directions to the right (cos h, sin h, 0), up (−sin h sin v, cos h sin v,
−cos v) and towards the eye (−sin h cos v, cos h cos v, sin v). The centre of the box is at half the width and 0.4 of
the height. A side of the box is its range times its part of the aspect ratio. TI scales the box so that its diagonal is
always √3: a cube has sides of 1. A length of 1 is S / (0.1 + distance) pixels, where S is the smaller side of the page.
The orthographic view divides by the distance of the eye, the perspective view by the distance of the point. The
guidebook's figures agree within 2 pixels, and 20 boxes of other ranges, aspect ratios and distances within one pixel of
the handheld.

**Shading [TI].** The light stands over the right shoulder of the eye. Each channel gets 255 · shading · (n · l)³ more,
with n the normal on the side that faces the eye. Faces are cut at the box.

**Dialogs.** `3D Range Settings` has a minimum, a maximum and a scale for each axis, then eye θ°, eye Φ° and eye
distance. An `Auto` scale has about ten marks: 0.5 on a range of 5, 0.1 on 1, 2 on 20. `Aspect Ratio` has one number
for each axis. `3D Trace Setup` has the colour, the steps, the resolution from 2 to 200 and the transparency from 0 to
100. Refused ranges give `Error: Invalid value(s).  Minimums must be smaller than maximums`. `Background Color...` opens
the grid of 15 colours with `None` below it.

**Colours.** The first graph is blue, the second red. The lines stay black.

**Auto Rotation** takes about 30° a second from θ.

**This app.** Drawn with cairo, at the scale of the Handheld page. Each turn, zoom and dialog is one undo step. The
colour items open one dialog with the colours by name. `Settings...` opens `Graphs & Geometry Settings` (12.15). Its
digits apply to `z=`, its Graphing Angle to the graphs. Auto Rotation is stored where it ends, so Undo takes back the
step before it. The graphs of a page share 40 000 points, one graph at the finest resolution of TI, and fewer while the
box turns. A new line takes the first name that the whole problem does not use. Up and Down also show the functions of
other pages and pass a name that holds something else. In the parametric form Enter goes to the next empty row; TI
answers `No function name specified`. Off: `Recent ▸`.

### 12.31 Lua pages and the Script Editor's tools

The API follows TI's scripting documentation, level 2.7 **[TI]**. Error texts are TI's.

**What a script reaches.**

| Library                              | In this app                                                                                                                                      |
|--------------------------------------|--------------------------------------------------------------------------------------------------------------------------------------------------|
| `platform`, `gc`, `image`, `cursor`  | all of it; pens, line heights and the width of a text are TI's                                                                                   |
| `on.*`                               | every event except `on.destroy`, whose result nobody could see, and `on.getSymbolList`, which serves library documents                           |
| `timer`, `clipboard`, `document`     | all of it; timers rest while the page does not show, and only the active page reaches the clipboard                                              |
| `var`, `math.eval`, `math.evalStr`   | the variables of the page's problem, and the CAS with the document's settings                                                                    |
| `toolpalette`                        | the menu shows in Document Tools                                                                                                                 |
| `D2Editor`                           | text fields over the page, with math boxes in 2D; the script reads and writes TI's `\0el {…}`                                                    |
| `class`, `locale`, `require 'color'` | all of it; the locale is `en`                                                                                                                    |
| `require 'ble'`, `'bleCentral'`      | they load, but a script reaches no device: its state listener gets `UNSUPPORTED`, a scan finds nothing. `ble.pack` and `ble.unpack` are left out |
| `require 'asi'` (serial ports)       | the same; the baud rates and the time limit are named, their values are a guess                                                                  |
| `require 'physics'`                  | all of it, at every API level: a port of Chipmunk 5.3.4, the library that TI uses. A scene moves as in the original                              |

**Physics.** The functions, their argument checks and their error texts are TI's **[TI]**. `require 'physics'` answers
`true` and sets the global `physics`, as TI's does. The order of the arithmetic is Chipmunk's: on one machine the
positions agree with the original C library in all digits. In 19 scenes TI's software gives the same numbers; where a
body turns, the last digits can differ, because the two take sine and cosine from other libraries **[TI]**. Where TI or
Chipmunk 5.3.4 has a fault, the app does the right thing: a body that rests on the ground falls asleep, `setAnchr2` of
a groove joint takes its argument, a groove that changes has a new normal, a gear's new ratio counts for both bodies, and a segment query
that starts on the edge of a grid cell finds what is in its way. Two bodies of infinite mass that touch stay where they
are instead of getting no position at all. `removeShape` takes a static shape out, too. `step` inside a callback of the
same space is an error. A polygon has 1024 corners at most, and all scenes of a page 32 MB.

**Drawing `[live]`.** A pen is 1, 3 or 5 pixels of the page wide (thin, medium, thick). Of a dotted line one pen width
shows and two do not, of a dashed one three show and two do not. The Handheld page has fonts of 7, 9, 10, 11, 12, 16
and 24 points only: a smaller size than 9 takes 7, 13 to 17 take 16, and 18 and more take 24. A sans-serif line of 12
points is 21 pixels high with its baseline 17 below the top. Text without an alignment hangs from its top. The app has
TI's line heights and scales the desktop's fonts to the width of TI's, so single letters can be a little wider or
narrower. The Computer page was not measured: there every size counts, between the measured ones.

**Return values and errors `[live]`.** `var.store` answers `unimplemented type` for `nil`; here for a function too. `var.monitor`
gives 0, or −6 for a name that is none; `var.unmonitor` gives −5 for a variable that was not monitored. `var.storeAt`
on a new name makes a list. Enter calls `on.enterKey`, also on the main keyboard. While the script starts, TI refuses
`math.eval` and `math.evalStr` with `cannot execute during initialization`; this app answers. An infinite number goes
into a variable as `∞` or `-∞` and comes back as one.

**Math boxes in a `D2Editor`.** An arrow goes into a box and out of it, Tab goes from field to field and then to the
script, Enter goes on in a new line behind the box, and Backspace takes an empty box away. After an edit the script
reads a box with every template spelled out, `((1)/(2))` and `x^(2)`, as in TI **[live]**. A box shows as one line of
text after `setDisable2DinRT(true)`, when it is longer than 256 characters, and from the 65th box of a page on. Chem
boxes always do. Undo takes back what the user typed in a field, up to the last text that the script put there.

**Listeners of a `D2Editor`.** The text listener hears of what the user does, never of a text that the script sets
**[live]**. The size listener gets the width of the widest line and the height of all lines as they wrap, at most ten
times a second. `setWordWrapWidth` above 0 wraps at that many pixels.

**Hidden text in a `D2Editor`.** A red triangle, 8 pixels wide and 4 high, stands in the middle of the top or bottom
side when lines are hidden there **[live]**. The left and right sides of a line that does not wrap get the same mark,
an analogy: TI's software was not seen with such a line.

**Variables.** What a script stores is one undo step until the user changes something. A locked variable stays, and
`var.store` returns `cannot store`. `on.varChange` hears of changes that others make to monitored variables. When it
returns a nonzero code, the old values come back, as in TI.

**State.** Save Document asks `on.save` for the script's state and stores it in the page; `on.restore` gets it when the
document opens. A page that was left and shown again goes on where it was. The eight newest scripts stay in memory.

**Set Minimum API [TI].** The dialog `Set Minimum API Level` takes `[1-255].[0-255]`; an empty value removes the entry.
Another form gets `The API Level must be provided in MAJOR.MINOR format.`

**Line numbers [TI].** TI puts a line of its own before a script whose version entry is not 2.7, so an error there
shows one line more than the editor counts. The error page does the same.

**Tools of the Script Editor.**

- The strip left of the text shows line numbers. A click sets or removes a breakpoint. Breakpoints work while Debug ▸
  Enable Breakpoints is on.
- At a breakpoint the script stands still and the window stays free. The line is marked, Callstack lists the callers
  and Globals the global variables. Step Into, Step Over and Resume Script go on from there.
- Console shows what the script prints, and its error. Suspend Script stops events, timer and painting.
- TI's Globals panel shows the variables that the user names; this one lists all globals. Locals shows the local
  variables of the function that stands, then the outer ones that it uses. The safe interface to Lua cannot read local
  variables. So a script that starts with breakpoints enabled runs with a call before each statement, which hands them
  over. The line numbers stay the same. A script that started before that shows none until the next Set Script.
- A breakpoint inside a long statement stops before the statement. One on an empty line or a comment never stops.
- Resources lists the page's images, which the script gets as `_R.IMG.NAME`, and shows the selected one small. Search
  shows only the names with its text. Insert Image takes a PNG, JPEG or BMP file of up to 3 145 728 pixels and asks for
  a name: at most 32 letters, digits and underscores **[TI]**. A right click has Rename, Copy Name, Preview and Remove
  **[TI]**. Each change is one undo step, and the script starts anew with the new images.
- Insert Image also takes a CSV file with a list of images **[TI]**: each row is a name, a comma and an image file. One
  wrong row keeps all images out. A name or a picture that the script has already is left out, and a message says so.
  Here a file name without a folder starts from the folder of the list, and empty lines do not count.
- The status bar shows `Running`, `Paused`, `Debugging`, `Stepping` or `Error`, the caret, and `INS` or `OVR`.
- View keeps the text size, Toolbar Text Labels and the panels between runs. Restore Editor to Defaults resets them.
- Set Script starts the script anew, also when the text did not change. Save Document sets the text of an open editor
  first, so that the file holds what the user sees. TI stores only what was set before.
- Set Permissions **[TI]** protects a script with a password: run only, or view only. The document keeps the SHA-1 of the
  password, not the password. The next time, Edit Script asks for it; View opens a view-only script read-only. The
  script itself stays readable in the file, as in TI's software: the password is no encryption.

## 13. Recommendation

### 13.1 Reproduce 1:1

- **Frame**: menu bar, one main toolbar, left sidebar ≈ 300 px with a header and icon tabs, work area right,
  status bar bottom. Keep the order of menus (`File Edit View Insert Tools Window Help`) but only the items we
  implement (13.3).
- **Content Explorer exactly as in section 2**: two stacked panes titled `Computer` and `Connected Handhelds`
  (drop "TI-Nspire™ CX", see 13.4), 50/50 split, collapse chevrons, `Look in:` combo showing the ancestor chain,
  gear options button whose menu equals the right-click menu, columns `Name ▲` / `Size` with click-to-sort and the
  `▲/▼` indicator, size as `ceil(bytes/1024)` + thousands separator + ` KB`, empty state
  `No handheld selected... please connect a handheld`, double-click to enter, Shift/Ctrl selection.
- **Options menu items and accelerators**: `Open`, `Up a Level`, `New Folder`, `Rename` F2, `Copy` Ctrl+C,
  `Paste` Ctrl+V, `Delete` Delete, `Select All` Ctrl+A, `Refresh` F5, `Capture Selected Handheld`, `Install OS`,
  `Filter By ▸`. Plus `Check for OS Update` on a handheld row.
- **Workflows**: drag between panes to send/receive; replace prompt; `Copying {0} of {1}` progress with Cancel;
  delete confirmation with "PERMANENTLY" for handheld files; `Copy of <name>` on same-folder paste; inline rename.
- **Screen capture**: `Tools > Screen Capture ▸`, camera split button, separate Screen Capture window with the
  same toolbar order, menus, thumbnail/single views, `n of m` counter, `MM-DD-YYYY ImageNNN` captions, red
  selection frame, Add/Remove Border, every capture copied to the clipboard, toast with `View it.`, unsaved-captures
  prompt with `Save All` / `No` / `Cancel`, multi-save into a dated folder.
- **OS update**: the 5.3 sequence and wording (file chooser filtered to the handheld's extension, the
  "You are about to upgrade..." confirmation, two-phase progress with "Do not disconnect", success text, the error
  table). The driver's `install_os` and `DeviceInfo.os_extension` cover it.
- **Wording**: reuse TI's UI vocabulary and sentences (handheld, Connected Handhelds, Look in, Up a Level, Install OS,
  Capture Selected Handheld, Screen Capture window). Plain functional strings are not protected expression;
  keep them, but rewrite anything long or distinctive in our own words.
- **Shortcuts** from section 8 for every action we have, with one decision: TI's Ctrl+J captures the _document page_.
  Until we have a document editor, bind Ctrl+J to `Capture Selected Handheld` (users press Ctrl+J to capture); if a
  page editor ever lands, give the page Ctrl+J and move handheld capture to Ctrl+G (TI's own Computer Link key).

### 13.2 Adapt to GTK 4 / Linux

- **Look and widgets**: use the GTK theme (Adwaita or the user's), symbolic freedesktop icons where they exist
  (`document-new`, `document-open`, `document-save`, `edit-*`, `folder-new`, `go-up`, `view-refresh`,
  `camera-photo`, `zoom-in/out`, `go-previous/next`, `user-trash`), and our own drawings for the rest
  (handheld, OS-file badges, border toggle). Do not imitate the Synthetica skin or its colours.
- **Look in on Linux**: chain from the current folder up to `/`, plus a top block of places from GLib: Home,
  XDG special dirs (`g_get_user_special_dir`, which handles lowercase homes like `~/documents`), mounted volumes
  (`GVolumeMonitor`). No `Desktop` / `My Computer` virtual root. Start in XDG Documents.
- **Recycle bin**: computer-side Delete uses `g_file_trash` (the guidebook's "goes to the Recycle bin") with the
  softer confirmation `Are you sure you want to delete "{0}"?`; handheld Delete keeps "PERMANENTLY".
- **File dialogs**: `GtkFileDialog` (portal-backed) for Open, Save, Browse, Select OS File; set filters
  (`*.tns`; per-model OS extension; image types) and initial folders. Do not reimplement Swing's chooser.
- **Drag and drop with the file manager**: accept drops of files/folders from the file manager onto either pane
  (Computer pane = copy into that folder, handheld pane = send). Dragging handheld files out to the file manager
  needs the file on disk before the drop completes; do it in a later step by staging into the cache dir and
  offering `text/uri-list`. Until then show TI's message (2.5). Within the app, pane-to-pane drag as TI.
- **Notifications**: the capture toast is in-app (an overlay at the bottom-right of _our window_, auto-hide ~5 s,
  `View it.` button) rather than a screen-corner popup. Use desktop notifications (`GNotification`) only for long
  operations that finish while the window is unfocused (OS install done, large transfer done).
- **Capture formats**: default **PNG** (handheld screens are flat-colour pixel art; JPEG smears them), offer JPEG,
  GIF and TIFF too. Default capture folder: XDG Pictures. Keep
  the TI naming pattern but in ISO order (`2026-11-17 Image001`) only if the user agrees; the safe 1:1 choice is
  TI's `MM-DD-YYYY ImageNNN`.
- **Window behaviour**: Screen Capture window as a normal transient `GtkWindow`; remember sizes with GSettings or a
  small config file; the sidebar width via a `GtkPaned`.
- **Status bar**: replace the document items (page size, 1.1, RAD, zoom, boldness) with the Computer Link heritage
  items that matter here: `Handheld: <name>` / `Nothing Connected`, `Battery: Good/Low`, `Storage: {0} of {1} KB`.
- **Work area in phase 1**: there is no document editor, so show the selected handheld's information (section 4
  fields, storage bar, `Check for OS Update…` and `Capture Selected Handheld` buttons), and later the live
  handheld view from 12.4. TI shows device info nowhere; this fills the gap with the fields TI's own library defines
  (`Device Type`, `Device ID`, `OS Version`, `Boot1 Version`, `Boot2 Version`, `Storage Capacity`, `Space Used`,
  `Free Space`, `Battery Status`).
- **Handheld names**: show the handheld's own name from `DeviceInfo.name` plus a short ID suffix when several are
  connected (TI's format: `TI-Nspire™ CAS (...0189)`).
- **Help**: `Nspire Desktop Help` (F1) in place of TI's `Online Help` shows the guide built into the program
  (`docs/guide.md`, offline); `Keyboard Shortcuts` (Ctrl+?) lists the bindings read from the app's accelerators,
  with F6, the app's own key to Document Tools and back;
  `Visit education.ti.com` opens TI's English page, as TI's
  item does (vault decision of 2026-12-12); About is a window of the app with name, version, author, the links to
  the project page and Ko-fi, the MIT licence and a "not affiliated with Texas Instruments" line.

### 13.3 Leave out

TI account (`License Info`, `Sign Out`, sign-in prompt), `Product Improvements...` (telemetry),
`Check for Upgrades and Notifications` (distro packaging updates us), `Check TI-Innovator Hub...`,
`Visit Activities Exchange`, `Explore Online Troubleshooting`, `Download latest Guidebook`, Test Mode and
Press-to-Test, `Handheld Type`, `Change Language` (follow the system locale), lesson bundles (`.tilb`),
`Refresh Libraries`, Vernier/Lab Cradle wording ("Handheld/Lab Cradle" becomes "handheld"), Transfer Tool and
other Teacher/Navigator features, and the whole document editor menu set (`Insert`, `Edit > Page Layout/Color`,
`View > Document Preview/Zoom`, formatting toolbar, Page Sorter, Utilities, Document Tools, Keypad) until a phase
needs them. The online "Check for OS Update" needs TI's update web service and licence flow: start with the
file-based `Install OS` (5.3) and add the online check only if TI's service can be used legally and reliably.

### 13.4 Trademarks and assets we must not copy

- **No TI artwork**: logo, the red About banner, toolbox/app/OS-file icons, the camera and border icons, the
  keypad faceplate image (it carries "Texas Instruments" and the model name), the splash screen, the Synthetica
  skin images. Draw our own or use theme icons.
- **No TI fonts**: the install ships `TI-Nspire.ttf`, `TI-NspireBd.ttf`, `TI-NspireIt.ttf`, `TI-NspireBdIt.ttf`,
  `TINSSa*.TTF`, `TINspireKeys*.ttf`. Never bundle, embed or derive from them; use system fonts.
- **No copied text blocks**: the guidebook prose, About/legal text and EULA. Short UI labels are fine (13.1).
- **Product names**: never present the app as TI's: no "TI-Nspire™ ... Software" in the title, no "TI-SmartView™"
  for a future handheld view, no "TI-Nspire™ CX" in pane titles (`Connected Handhelds`, not
  `TI-Nspire™ CX Connected Handhelds`). "Content Explorer" and "Documents Toolbox" are descriptive, not marked,
  and may stay. Refer to the hardware nominatively, "for TI-Nspire™ handhelds", with a line that TI-Nspire is a
  trademark of Texas Instruments and this project is not affiliated with or endorsed by TI.
- **The name "Nspire Desktop" itself contains "Nspire"**, the distinctive part of TI's "TI-Nspire" mark. Projects
  like `libnspire` and `nspire_emu` live with that, but for a GUI product it is the biggest trademark exposure in
  this list. Decide consciously before release (alternative: a neutral name with "for TI-Nspire™" as a tagline).
  This is not legal advice.
- Screenshots of the user's own handheld screen are the user's captures; shipping TI UI screenshots in our repo,
  docs or store listing is not fine.

## 14. Screenshot index

Folder: `_study/ui-study/` at the repository root, which git ignores (TI's copyrighted UI, keep it out of the
repo). Also there: `ss.txt` and `hh.txt`, the
full text of both guidebooks. Extracted string bundles are in `../strings/`.

| File                                                                                        | Shows                                                                                          |
|---------------------------------------------------------------------------------------------|------------------------------------------------------------------------------------------------|
| `01-startup.png`                                                                            | first launch at 1006 × 704: frame, toolbars, Page Sorter tab, add-application menu, status bar |
| `02-menu-file.png` ... `07-file-settings-handheldtype.png`                                  | File menu, `Convert to`, `Settings`, `Test Mode`, `Recent Documents`, `Handheld Type`          |
| `10-menu-Edit.png` ... `15-menu-Help.png`                                                   | the other six menus                                                                            |
| `16-tools-screencapture.png`                                                                | `Tools > Screen Capture` submenu                                                               |
| `17-view-docpreview.png`, `18-view-zoom.png`, `19-view-filterby.png`                        | View submenus                                                                                  |
| `20-edit-pagelayout.png`, `21-edit-color.png`, `25-edit-pagelayout-select.png`              | Edit submenus                                                                                  |
| `22`-`24-insert-*.png`                                                                      | Insert submenus                                                                                |
| `26-toolbar-new-dropdown.png`, `27-toolbar-capture-dropdown.png`                            | toolbar split-button menus                                                                     |
| `30-content-explorer.png`                                                                   | Content Explorer, both panes, empty handheld pane                                              |
| `31-ce-lookin-dropdown.png`, `36-ce-lookin-path.png`                                        | Look in combo at root and three levels deep                                                    |
| `32-ce-options-menu.png`, `35-ce-file-contextmenu.png`                                      | gear menu (nothing selected) and right-click menu (file selected)                              |
| `33-ce-in-folder.png`, `34-ce-examples.png`                                                 | folder listing, `.tns` rows with sizes                                                         |
| `37`-`39-ce-sort-*.png`                                                                     | sorting by Size ▲, Size ▼, Name ▲                                                              |
| `41-ce-downloads-os-files.png`                                                              | OS image icons and sizes                                                                       |
| `43`-`46-toolbox-*.png`                                                                     | Document Tools, Keypad, Utilities, Page Sorter tabs                                            |
| `50-after-capture-page.png`, `50b-capture-toast-zoom.png`, `77-second-capture-toast.png`    | capture toast                                                                                  |
| `55-screen-capture-window.png`, `59-capture-window-state.png`                               | Screen Capture window, one capture                                                             |
| `56`-`58-capture-menu-*.png`                                                                | its File, Edit, View menus                                                                     |
| `60-capture-save-dialog.png`, `61-capture-save-filetypes.png`, `62-capture-save-savein.png` | Save as dialog, type list, default folder                                                      |
| `63-capture-single-view.png`                                                                | Single Screen View                                                                             |
| `79-view-it-two-captures.png`, `80-capture-thumbnails-3.png`                                | window reopened from `View it.`, three thumbnails                                              |
| `81-capture-thumb-contextmenu.png`, `82-capture-border-removed.png`                         | capture context menu, border removed                                                           |
| `64-document-settings.png` ... `67-pagesize-settings.png`                                   | Settings dialogs                                                                               |
| `68-about.png`                                                                              | About                                                                                          |
| `69-save-to-handheld.png`, `70-save-to-handheld-*.png`                                      | Save to Handheld dialog, normal and widened                                                    |
| `71-main-1600x1000-content-explorer.png`                                                    | layout at 1600 × 1000 (sidebar keeps its width)                                                |
| `72-toolbox-dragged.png`                                                                    | sidebar widened by dragging                                                                    |
| `73-computer-collapsed.png`, `74-computer-expanded.png`                                     | pane collapse                                                                                  |
| `75-open-dialog.png`, `76-open-filetypes.png`                                               | Open dialog and its only filter                                                                |
