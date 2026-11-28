# UI reference: TI-Nspire™ CX CAS Student Software

This describes the parts of TI's desktop software that Nspire Desktop will mimic, precisely enough to build
from. It covers the window frame, the Content Explorer (computer and connected-handheld file panes), screen
capture, handheld information, OS update and the preferences and shortcuts around them. The document editor
is only outlined (section 12) so a later phase can decide what to copy. Section 13 gives the recommendation:
what to copy 1:1, what to adapt to GTK 4 and Linux, what to leave out, and what we must not copy.

All layouts are described in words and ASCII. No TI artwork, icons or screenshots are in this repository.

## 0. Sources and conventions

| Tag               | Source                                                                                                                                                                                                                                                                        |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `[live]`          | TI-Nspire™ CX CAS Student Software **6.3.0.119**, run under Wine on 2026-11-17 on a private 1920×1080 display, menus and dialogs opened by hand. Wine cannot see a USB handheld, so every handheld-dependent item was seen only in its disabled or empty state.               |
| `[SS p.N]`        | _TI-Nspire™ CX Student Software Guidebook_ (EN, © 2025), printed page N (`~/documents/TI-Nspire_CX_SS_Guidebook_EN.pdf`).                                                                                                                                                     |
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
| ---------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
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
| --------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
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
| -------------------- | ---------- | --------------------------------------------------------------------------------------------------------- |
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
| ----------------------- | -------- | ------------------------------------------------------------------------------------------ |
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

| Item                                       | Shortcut | Notes                                                                                                                                                        |
| ------------------------------------------ | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `Online Help`                              | F1       | guidebook also lists F2 "Online Help" `[SS p.7]`, but F2 is Rename in the menus                                                                              |
| `Download latest Guidebook`                |          | opens a web page                                                                                                                                             |
| —                                          |          |                                                                                                                                                              |
| `Visit education.ti.com`                   |          |                                                                                                                                                              |
| `Visit Activities Exchange`                |          |                                                                                                                                                              |
| `Explore Online Troubleshooting`           |          |                                                                                                                                                              |
| —                                          |          |                                                                                                                                                              |
| `Product Improvements...`                  |          | telemetry opt-in                                                                                                                                             |
| —                                          |          |                                                                                                                                                              |
| `Check for Upgrades and Notifications`     |          | software self-update                                                                                                                                         |
| `Check for OS Updates`                     |          | disabled until a handheld is selected `[live]`; guidebooks call it "Check for Handheld OS Update" / "Check for Handheld/Lab Cradle OS Update" `[HH p.84-85]` |
| `Check TI-Innovator Hub...`                |          |                                                                                                                                                              |
| —                                          |          |                                                                                                                                                              |
| `About TI-Nspire™ CX CAS Student Software` |          |                                                                                                                                                              |
| —                                          |          |                                                                                                                                                              |
| `License Info`                             |          |                                                                                                                                                              |
| —                                          |          |                                                                                                                                                              |
| `Sign Out`                                 |          | TI account                                                                                                                                                   |

### 1.4 Main toolbar

Left to right, `|` = separator `[live]` (tooltips hovered one by one):

| #     | Button                                    | Tooltip                                  | Icon (describe, draw our own)   | Dropdown                                                                                  |
| ----- | ----------------------------------------- | ---------------------------------------- | ------------------------------- | ----------------------------------------------------------------------------------------- |
| 1     | New                                       | `New document`                           | blank page with a green plus    | ▾: the two "New TI-Nspire™ Document - ... Page Size" items                                |
| 2     | Open                                      | `Opens a document`                       | folder with green arrow         |                                                                                           |
| 3     | Save                                      | `Saves a document`                       | blue floppy disk                |                                                                                           |
|       | `                                         | `                                        |                                 |                                                                                           |     |
| 4-5   | Undo, Redo                                | `Undo`, `Redo`                           | curved arrows                   |                                                                                           |
| 6-8   | Cut, Copy, Paste                          | `Cut`, `Copy`, `Paste`                   | scissors, two sheets, clipboard |                                                                                           |
|       | `                                         | `                                        |                                 |                                                                                           |     |
| 9     | `Insert` (icon + text label)              | `Insert`                                 | page with green plus            | ▾: same list as the Insert menu                                                           |
| 10    | var                                       | `Opens Variables menu`                   | round grey "var" button         |                                                                                           |
| 11    | Page Layout                               | `Page Layout`                            | 2×2 grid                        | ▾: layouts                                                                                |
|       | `                                         | `                                        |                                 |                                                                                           |     |
| 12    | Screen capture                            | `Take Screen Capture`                    | camera                          | ▾: `Capture Page` Ctrl+J, `Capture Selected Handheld` (`27-toolbar-capture-dropdown.png`) |
|       | `                                         | `                                        |                                 |                                                                                           |     |
| 13-14 | Previous / next page                      | `Go to previous page`, `Go to next page` | green left / right arrows       |                                                                                           |
| right | `Document Preview` (handheld icon + text) | `Select document preview.`               | small handheld                  | ▾: `Handheld`, `Computer`                                                                 |

The ▾ part of a split button opens its menu. What a click on the icon part does was not tested (the guidebook
always goes through the menu: "Click [camera], and then click Capture Page").

### 1.5 Documents Toolbox (sidebar)

- Header strip: `Documents Toolbox`, centred, white on dark grey.
- Below it a dark tab strip with five icon-only tabs, centred, in this order `[live]`:

| Tab | Window menu name   | Icon (describe)                | Pane content                                                                             |
| --- | ------------------ | ------------------------------ | ---------------------------------------------------------------------------------------- |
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
| --------------------------- | ------ | ---------------------- | --------------------------------------------------- |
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

On the handheld pane, items that the handheld cannot do are disabled ("If you select a file type that is not
supported on the handheld, some selections in Options menu are not active") `[SS p.29]`. Right-clicking a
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
- An OS file must be sent alone: `An operating system file must be sent independently.`

### 2.6 Lesson bundles

`.tilb` containers of several files, created and managed from the same menus (`New Lesson Bundle`,
`Package Lesson`, `Add Files to Lesson Bundle`). Only the `.tns` members are sent to a handheld, as a folder of the
same name `[SS p.54-64]`. Recommended to leave out (13.3).

### 2.7 Error messages (subset worth reusing)

Exact strings, `[str: pxconnect]`; `\n` is a line break:

| Situation              | Message                                                                                                                                                                                                                                                      |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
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
- Workflow: double-click the handheld name, navigate to a folder, Save `[HH p.75]`.
- Lost handheld: `{0} is unavailable.\nMake sure the handheld has not lost connection.`

## 3. Screen capture

### 3.1 Triggers

| Action                      | Where                                                                     | Shortcut | Captures                                                                 |
| --------------------------- | ------------------------------------------------------------------------- | -------- | ------------------------------------------------------------------------ |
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

| Button        | Tooltip                                                              | Icon (describe)                                    |
| ------------- | -------------------------------------------------------------------- | -------------------------------------------------- |
| Save          | `Save Selected Screen(s)`                                            | floppy                                             |
| Copy          | `Copy Screen`                                                        | two sheets                                         |
| Delete        | `Delete Screen`                                                      | red X                                              |
| `             | `                                                                    |                                                    |     |
| Zoom in / out | `Zoom In`, `Zoom Out`                                                | magnifier + / − (Zoom Out disables at the minimum) |
| Single        | `Single Screen View`                                                 | one framed screen                                  |
| Thumbnails    | `Thumbnail View`                                                     | 3×3 grid (disabled while in that view)             |
| Border        | `Remove Border from Screen(s)`, toggles to `Add Border to Screen(s)` | screen with red X / green plus                     |
| `             | `                                                                    |                                                    |     |
| ◀             | `Previous Screen`                                                    | green left arrow                                   |
| counter       | `1 of 1`, `3 of 3` (selected index of total)                         | text                                               |
| ▶             | `Next Screen`                                                        | green right arrow                                  |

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
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------- |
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
| ----------------- | --------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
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
| ---------------------------------------------------------------- | --------------------------------------------------------- |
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

## 12. Document editor and emulator (later phases, outline only)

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

A realistic later phase for us: a "Handheld view" pane that mirrors the real handheld's screen by repeated
screenshots, with an on-screen keypad that sends key presses (the protocol has a key-press service, 0x4042, see
the driver's `docs/protocol.md` §11). That gives the SmartView workflow without a document engine.

### 12.5 Utilities, formatting toolbar, Document Preview

Utilities is an accordion: `Math Templates` (grid, `Double-click on icon to insert item`, checkbox `Wizards On`),
`Symbols`, `Catalog`, `Math Operators`, `Unit Conversions`, `Libraries` (`45`). The formatting toolbar (app menu,
fill/line/text colour, font, size, A+/A−, B I U, superscript, subscript, strike) sits above the work area and
collapses with `▲`. Document Preview switches Handheld/Computer rendering without changing the page size.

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
- **Capture formats**: default **PNG** (handheld screens are flat-colour pixel art; JPEG smears them), offer JPEG too.
  Drop GIF and TIFF: gdk-pixbuf cannot write GIF and nobody needs TIFF. Default capture folder: XDG Pictures. Keep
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
- **Help**: `Online Help` (F1) opens our docs URL; About via `GtkAboutDialog` (or `AdwAboutWindow` if libadwaita is
  used) with name, version, MIT licence, credits and a "not affiliated with Texas Instruments" line.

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
| ------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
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
