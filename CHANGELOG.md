# Changelog

## [Unreleased]

### Added

- Graphs: the Geometry menu draws points, lines, shapes, constructions, transformations and measurements on a Graphs
  page, in graph units. A point can sit on a graph, crossings show their coordinates, and Tangent works on a graph.
  Intersection Point(s), Point On, Tangent and Length also take conics.
- Graphs: sequences, differential equations with their slope field, the equation templates of lines and conics, Analyze
  Conics, Zoom - User, texts, and pictures behind the page.
- Graphs: View ▸ 3D Graphing draws functions `z1(x,y)` and parametric surfaces, with ranges, colours, conditions and
  z Trace.
- Graphs: View ▸ Graphing and Plane Geometry switch the page between the two views.
- Graphs: Window Settings takes a scale of your own, and you can pin a page and its graphs.
- Graphs and Geometry: Path Plot draws a function, parametric or polar graph step by step, and Select ▸ Grid gives the
  grid a colour.
- Graphs and Geometry: MathDraw turns shapes that you draw by hand into objects, Select ▸ Region takes what lies in a
  box, and Set Conditions shows or colours objects by a condition.
- Graphs and Geometry: the arrow keys and Enter work the tools without a mouse. A click picks one graph to hide, delete
  or colour. Domains such as `x^2|x>0` and relations such as `x>1 and y<2` work.
- Graphs and Geometry: Attributes has all of TI's rows, with point and label styles, and digits of its own for a
  measurement. Label also names lines, segments, rays, vectors, circles, arcs, polygons and conics.
- Graphs and Geometry: a measurement or result can go into a variable that follows the figure. Link To gives a length or
  a number the value of a variable.
- Graphs and Geometry: Attach hangs a text or measurement beside or below another one, and the two move together.
  Convert to sets whether a text stays in its place or moves with the graph window.
- Geometry: type the coordinates of a point, use the side of a shape as a segment, and see the name of the object under
  the pointer. A right click on an object opens its menu.
- Geometry: Show Analytic Window graphs functions in the window, with the Graphs page's own tools. Actions ▸ Redefine
  moves a point onto another object.
- Geometry and Data & Statistics: Insert ▸ Image puts a picture behind the page. Select Image moves, resizes and
  deletes it.
- Sliders on Graphs, Geometry, Notes and Data & Statistics pages, with TI's settings and animation. A graph with
  undefined names offers to create them.
- Data & Statistics: Window/Zoom, Show Residual Plot, histogram scales, bins of variable width, Show Normal PDF, Extend
  Box Plot Whiskers, Sort, Split Categories by Variable and Force Categorical.
- Data & Statistics: Shade Under Function, texts, vertical movable lines, Select All Points, Color, Set Caption,
  right-click menus, and Graph Trace on every plot. A darker line marks 0 on an axis of numbers. A label has the colour
  of its line.
- Data & Statistics: Add X and Add Y Summary List draw the sums of a list, also on a page without lists. Names on the
  vertical axis give dot, bar and pie charts, and numbers there a normal probability plot.
- Lists & Spreadsheet: Summary Plot, Data Capture from a moving slider, and Draw in the Stat Tests, which shades the P
  value.
- Lists & Spreadsheet: Variables ▸ Link To shows a list in a column or a number in a cell, and Unlink lets it go.
- Lists & Spreadsheet: right-click menus, cut, copy and paste of cells (also from and to other programs), Resize Row
  Height and Select Formula Range.
- The function table has a cursor and its own menu: Choose, Edit Expression, Delete Column, column widths and `Ask`. It
  also works beside a graph.
- Program Editor: TI's whole menu, with Open, Import, View, Create Copy, the Draw commands and the TI-Innovator Hub
  commands. Programs draw on a screen over the page. Hub commands run as with no hub connected.
- Notes: copy and paste math boxes, images and formats between pages, and paste pictures from other programs. Math
  boxes have Show Error and Show Warning Info.
- The Calculator's statistics dialogs and the Finance Solver also work in a Notes math box. Math Templates has Wizards On.
- Python: Open, Close and Settings, Install as Python Module in the Shell, and the module used last as the menu's last
  item. Programs can import `re`, `heapq`, `binascii`, `errno` and `hashlib`. `ti_system` has `clock`, `wait`, `escape`
  and `sys_color`.
- Calculator: `For`, `While`, `If` and `Try` run on the entry line, and `zeros` and `solve` take one equation in a list.
- Lua pages run TI's whole scripting API, with TI's `physics` library. Math boxes in a script's text fields show in 2D.
  The Script Editor has a debugger, takes images, and protects a script with a password.
- Insert ▸ Vernier DataQuest adds a page. You can type data, compute columns, strike readings, play a run back and send
  the lists to a new page.
- DataQuest pages collect live data from Vernier's Go!Temp, Go!Link and Go!Motion on Linux (experimental, tested with
  simulated sensors only). The sensors need the udev rule of the newest nspire-driver. A collection can use events, wait
  for a trigger or run as a Strip Chart. You can calibrate a sensor, or set it up before you connect it: the page then
  has the rate, the duration, the axes and the columns that suit it.
- Question pages take expressions, numbers, equations, points, lists and chemistry, and Check Answer marks them. Image
  questions take typed labels or chosen points, and Drop Points questions take a point on a graph.
- An error in a program opens TI's Error dialog, where View and Edit go to the line.
- The keypad's `scratch` key opens the Scratchpad, a Calculator and a Graphs page outside your documents. `on` shows a
  home list, and `ctrl ▲` shows the pages of the document.
- `▶` converts to compound units, such as `36*_km/_hr▶_m/_s`. Units work in variables, functions and lists, and you can
  define your own.
- `CopyVar`, `Lock`, `UnLock` and `DelVar` take a whole group of variables, such as `stat.`
- Group joins up to four applications on a page. Document Settings ▸ Make Default gives new documents your settings.
- A right click on a document tab closes or switches tabs. F6 goes to Document Tools and back.
- Screen captures can be saved as GIF and TIFF.
- A Python snippet field with fixed values opens their list. A copied Python page can be pasted into its own document.
- Preferences ▸ Advanced has a TI compatibility mode, off by default. It repeats known errors of TI's software.

### Changed

- The app draws its own toolbar, toolbox, file and format icons, so none is missing on any desktop.
- The window fits in half of a 1366 px screen. The app starts faster.
- Photos on Notes and Graphs pages are stored with at most 845 × 573 pixels, as in TI's software, so documents stay
  small.
- A calculation can use at most 2 GB of memory.
- Document Settings ▸ Restore asks before it changes the settings.
- A page or an application that you copy or move to another problem brings the variables it uses. When that would change
  a value there, nothing is added and a message says why.
- The Calculator shows its whole history. A wide entry scrolls, and you can select a part of it. Ctrl+A and a triple
  click select the whole expression.
- A Calculator entry can run longer than 30 seconds. It has a Break button and keeps what you type meanwhile.
- The Calculator's dialogs work with the keyboard alone.
- The Utilities sections open one at a time.
- The Notes format bar stands above the page and shows all its buttons. The arrow keys enter and leave a math box. Math
  boxes run again when a document opens, so they never show an old result.
- The Python editor keeps the indent. Python drawings have the pen widths and dashes of the handheld.
- The points and numbers of Analyze Graph and the labels of graphs move with their graph.
- A line or ray on a Geometry page is as long as the document says, as in TI's software. Drag an end to change that.
  Lines from earlier versions still cross the page.
- Geometry's Calculate reads the functions and variables of the problem, and takes nCr, nPr, factorials, rounding and
  sums.
- Programs call themselves up to 255 deep and nest blocks to any depth. Errors have TI's codes and texts.
- Alt with a letter opens a menu. When a menu closes, the keyboard goes back to the page.
- The Page Sorter draws graph and data pages and follows the current page.
- Help ▸ About names the author and links to the project page and to Ko-fi.
- Results come closer to TI's: `solve`, `deSolve`, `rk23`, `euler`, the order of terms, conditions, lists, strings and
  error messages.
- Decimals reach from 10^−999 to 10^1000.
- `impDif` takes a higher order, `dbd` takes lists of dates, and `avgRC` and `centralDiff` take a point (`x=3`).
- Regressions, tests and intervals refuse data that have no answer. Distributions give Domain error past TI's largest
  parameters.
- `ℯ^(t*ln(t))` is shown as `t^t`, also in derivatives and in `deSolve`.
- Notes: a part of the text in a shape can have its own size, colour and style.
- The Finance Solver says why it finds no solution. Its fields take expressions such as `30*12` and variables, and a `▸`
  button beside a field lists the numbers of the problem.
- Cancel while a file goes to the handheld finishes that file, and the dialog says so.
- `ClearAZ` also deletes one-letter functions and programs, and keeps letters such as é.

### Fixed

#### Files and saving

- Save no longer replaces a write-protected file, and asks before it replaces the changes of another program. Rename
  never replaces another file.
- A copy or save that fails leaves the old file as it was. A copy to the handheld stops when the handheld cannot say
  whether the file exists, and a cancelled send that stays unconfirmed says to check the file.
- A file opens in one tab only, and a file copied onto itself keeps its contents.
- Large documents open again after saving, also those from 1.0.1. A document too large to open again is not saved.
- Save keeps a Calculator entry or a spreadsheet cell that is still being computed. Undo during
  a calculation takes back that entry, and Undo in an open cell takes back what you typed there.
- Logging out and shutting down ask about unsaved documents. The Flatpak cannot ask when you log out of XFCE.
- `Lock`, `UnLock`, variables that a Notes math box defines, and `Define LibPub` and `LibPriv` are saved.

#### Documents that TI's software reads

- A document with an empty page no longer ends TI's software.
- A spreadsheet with a drawn F Pdf or F Cdf no longer closes TI's software. Open and save an older one once.
- Graph relations such as `y=2`, points on lines, cleared Question answers and strings in programs read back right. For
  a program from an older version, use Check Syntax & Store once.
- Python: `store_value` and `store_list` keep very small and very large numbers. `recall_value` also reads exact values.
- `stat.Σx` and `stat.σx` keep their own values after a save.

#### Results

- A number is added to each element of a list that a function gives: `seq(y^i,i,1,3)+5` is `{y+5,y^2+5,y^3+5}`. Before,
  only the last element got it. This also concerned `zeros`, `polyRoots`, `newList` and integrals of lists.
- `solve` answers equations with decimals, systems in Approximate mode and every root of a cubic or quartic. A system
  with solutions that the engine cannot find stays as typed.
- Trigonometric equations, inequalities and systems have every solution, also with `abs`: `solve(abs(sin(x))=1,x)` was
  `false`. Strict inequalities leave out their ends, and `zeros` leaves out points where the function has no value.
- An equation that holds on a whole stretch says so: `solve(abs(x-1)+abs(x)=1,x)` is `0≤x≤1`. `solve` takes `max`,
  `min`, `floor` and `ceiling`. A system with a letter also has the solutions for special values of the letter.
- An integral over a pole, such as `∫(1/x,x,−1,1)`, is undefined. A derivative where a function jumps is `undef`.
- A function follows later changes of the variables that it names. `x^2|x=5` counts when `x` has a stored value.
- Conditions on one variable are put in order: `x>1 or x<0` is `x<0 or x>1`. A sum of logarithms is one logarithm:
  `ln(5)+2*ln(10)` is `ln(500)`.
- Regressions over years and other large x values give the right coefficients. Very small P values keep their digits,
  and so do the finance functions at a small rate.
- Decimals that differ in the last digit only count as equal when the exact numbers are: `1/3.*3=1` is `true`.
  `gcd(2.5,5)` is 2.5.
- `x^2>0|x>−1` is `x^2≠0`, not `true`. `x^2|x=−2 or x=2` is 4, `∫(x=2,x,0,1)` is `1/2=2` and `(−8)^(1/3)` is
  `1+√(3)*i` in the complex formats.
- `20!*1.-2432902008176640000` is 0, and the sine of a very large angle is undef. `nInt`, `nfMin` and `nfMax` are right
  at narrow peaks and breaks.
- `dbd` reads US dates in the year 2000, and `countIf` counts 3 and 3. as the same number.
- Two lists of different lengths are no longer cut to the shorter one when one holds `undef`.
- A fit with a negative intercept reads `y = 2.2·x−0.5`. A Data & Statistics page that opens shows the label of the
  fit, value or function added last.

#### Pages

- A function cannot take the name of a built-in one, so `sin(x)` keeps working. A function can be defined again after
  `DelVar`.
- A graph that calls another function, such as `f2(x)=f1(x-3)`, shows the right curve. A second Graphs page no longer
  replaces the first page's function.
- Calculator and Graphs pages keep what you typed without Enter, also when pages move and through Undo. The numbers of
  dy/dx and integrals follow their graph.
- Save RegEqn to stores the function in the document. Spreadsheet cells follow variables that a program, a script or a
  math box stores.
- Dragging a selection in Notes no longer deletes its math boxes and images.
- Print and PDF hold the graphs and drawings of pages that you had not looked at.
- Question pages show the pictures in the question's text.
- Dead keys, Compose and input methods work in math fields, cells, point names and Lua pages.
- Lua pages: `require 'color'` sets `color` for the whole script, and a page for API level 1.0 starts with `on.create`.

#### Speed and stability

- The app no longer stops when you type on a page and click a tool at once.
- Large expressions, a text that evaluates itself and `5▶sin(_m)` give an error. Before, they could close the app, and so
  could `solve(when(sin(x)>0,1,0)=1,x)`, which has its answer now.
- A slow script, slow graphs or a long function table no longer block the window.
- A calculation or a Python program that runs when the app is ended from outside ends too. Before, it kept a processor
  busy.
- Long Notes pages, long documents and long programs stay quick.
- Closing a key's popup on the keypad no longer ends the app on GTK 4.14.
- Delete Application keeps the keyboard on the page.
- The Content Explorer keeps a name that you type while the list refreshes.
- With GTK older than 4.18, the edge of the sidebar stays at the pointer while you drag it.
- Ctrl+Page Up and Ctrl+Page Down stay in the document at its first and last page.

## [1.0.1] - 23:24 CET 19-12-2026

### Fixed

- Each release has the `.apk` for both x86_64 and aarch64, named by architecture. 1.0.0 had the x86_64 one only.
- The Void template builds: it lists `patch`, which the MicroPython build needs.

## [1.0.0] - 22:49 CET 19-12-2026

### Added

- Documents Toolbox ▸ Keypad (also Window ▸ Keypad): a CX II keypad with Dark, Light and Outline faceplates. Its
  keys type into the page without taking the keyboard, with TI's shift and ctrl functions. `menu`, `doc`, `var`,
  `trig`, `catalog`, the templates key and the symbol keys open TI's popups, which the keypad then drives.
- The Calculator's entry line and Notes math boxes are 2D: `/` makes a fraction, `^` an exponent and `(` a pair of
  brackets as on the handheld; arrows, Tab, Up and Down move between template fields, Backspace removes a
  template, and Shift+arrows, Ctrl+X, Ctrl+C and Ctrl+V select, cut, copy and paste. Pasted text shows in 2D.
- Utilities ▸ Math Templates: all 25 of TI's templates in TI's order and drawn the way TI draws them, from
  fraction to `dd°mm'ss.ss''` and subscript. Double-click inserts one with empty fields and the cursor where TI
  puts it, and the selected template's name shows under the grid. The n-piece piecewise function, the system of
  n equations and the m-by-n matrix ask for their size first.
- Calculator: each Calculator page has its own `Ans`. Up and Down select earlier entries and results, Enter
  copies the selected one to the entry line and Delete removes its pair. The entry line is saved with the
  document.
- Tools ▸ Variables... (Ctrl+L) and the toolbar's var button insert a variable or function name in the Calculator.
- Document Tools shows the Calculator's whole menu with TI's numbering: Actions, Number, Algebra, Calculus,
  Probability, Statistics, Matrix & Vector, Finance and Functions & Programs. Its items insert their function or
  command at the cursor, with `Ans` before an operator on an empty line. Add New Line is shown but not available
  yet.
- Calculator: Statistics ▸ Stat Calculations, Distributions, Confidence Intervals and Stat Tests open TI's
  dialogs. OK enters TI's command and evaluates it; list and matrix fields offer the problem's variables. Counts
  are spin fields, Save RegEqn to offers the next free function, and wrong input gets TI's Input Error message.
- Calculator: Actions ▸ Clear a-z deletes the problem's one-letter variables. Matrix & Vector ▸ Create ▸ Matrix
  and Polynomial Tools ▸ Find Roots of Polynomial open TI's dialogs, and so do Solve System of Equations, Solve
  System of Linear Equations, Derivative at a Point and the Differential Equation Solver. The Catalog's `solve`
  and `linSolve` open the system dialogs.
- Notes: Math Box Options ▸ Math Box Attributes... sets a math box's input and output display, the symbol before
  the result, its own display digits and angle. Deactivated boxes are drawn on a grey background.
- Notes: an evaluated math box saves its result with the document, so a reopened document shows it, also in a
  deactivated box.
- Notes: Actions has TI's Approximate (Ctrl+Enter), Deactivate All and Activate All; Evaluate and Approximate
  act on the math box with the caret.
- Notes: Document Tools has TI's Calculations menu (Define Variables, Number, Algebra, Calculus, Probability,
  Statistics, Matrix & Vector, Finance); its items insert into the math box with the caret.
- Notes: Insert ▸ Chem Box (Ctrl+E) adds a chemistry box; typed digits become subscripts and `+` is spaced, so
  `H2O+O2` reads `H₂O + O₂`.
- Calculator: Finance ▸ Finance Solver... calculates N, I(%), PV, Pmt or FV with Enter and stores the eight
  values in the problem's `tvm.*` variables, which the Calculator can then use.
- Utilities: Catalog (every command and function in TI's order, with TI's wand on entries that have a wizard and
  the selected entry's syntax under the list), Math Operators by category and Unit Conversions with TI's units
  and their descriptions; double-click inserts an entry. `▶` converts between units.
- Read-only documents show a `Read Only` marker and cannot be edited.
- Pages can be cut, copied, pasted and deleted in the Page Sorter, also between open documents. The Page Sorter
  shows each page as a picture, the current one as it changes.
- Problems can be renamed in the Page Sorter (F2 or Edit ▸ Rename).
- Edit ▸ Page Layout: Select Layout with TI's eight layouts of one to four applications, Swap Application, Delete
  Application, Group (Ctrl+4) and Ungroup (Ctrl+6). The active application is marked; Ctrl+Tab moves to the next.
  The dividers between applications can be dragged, and the document keeps their place as TI's software does.
- Edit ▸ Page Layout ▸ Select Application (Ctrl+K) selects the active application. Copy it, then paste it on an
  empty page or into a free pane of any open document.
- Window ▸ Show Documents in Tiles shows each open document live in a tile. The toolbar's New and Document
  Preview buttons have drop-downs, and a button at the end of the document tabs lists the open documents.
- File ▸ View Copyright Information shows the document's rights record and the app's licence notices.
- The status bar has Zoom − and +, a fit toggle and Boldness, which the document keeps. The main window fits in
  half of a 1920 px screen.
- View ▸ Zoom shows the Handheld preview at 100 % to 500 % or fitted to the window; the status bar has the same
  choices.
- File ▸ Settings ▸ Preview Settings... picks the preview documents open in, and Page size Settings... the page
  size of new documents. Ctrl+N and the toolbar's New follow it.
- Tools ▸ Screen Capture ▸ Capture Page (Ctrl+J) captures the current page into the Screen Capture window.
  Capture Selected Handheld has no key, as in TI's software.
- File ▸ Print... (Ctrl+P) prints the document, one page per sheet, as the work area shows it, on white paper in
  any theme.
- File ▸ Settings ▸ Keypad Options... picks the keypad's faceplate.
- Notes: Templates ▸ Q&A, Proof and Default. Proof puts Statements beside Reasons, and Tab moves between them.
  TI's warning comes first when the change would erase text.
- File ▸ New Document - Computer Page Size, File ▸ Convert to, and View ▸ Document Preview (Handheld or Computer).
- Graphs pages: Insert ▸ Graphs, or key 2 on a new page, adds one. A function typed in the entry line `f1(x)=`
  draws in TI's colours with its label, on axes with TI's tick marks. Ctrl+G shows the entry line again, Up and
  Down step through the functions, and the box beside a name shows or hides its graph. Functions use the
  problem's variables and redraw when one changes.
- Graphs: Window / Zoom has Window Settings and TI's Zoom items, and dragging the background pans the graph.
  Trace ▸ Graph Trace moves a trace point along a function and shows its coordinates. It stops at zeros and
  extrema and names them, pans the window at its edges, and goes to a typed x. On a dark page TI's blue and brown
  draw lighter.
- Geometry pages: Insert ▸ Geometry, or key 3 on a new page, adds one. The Point, Segment, Line, Ray, Vector,
  Circle and Triangle tools build objects as TI's do. Points can be named and dragged, and the figure follows.
- Data & Statistics pages: Insert ▸ Data & Statistics, or key 5 on a new page, adds one. It shows the case plot;
  a click on an axis caption plots a list. A numeric list gives a dot plot, split by category in TI's colours when
  a text list is on the other axis.
- Lists & Spreadsheet pages: Insert ▸ Lists & Spreadsheet adds one. Cells take numbers, text and formulas with
  TI's keys; a named column is the list of that name. Formulas follow the cells and lists they read, also when
  rows move or another application stores the list. The menu has Go To, Recalculate, Select, Insert, Generate
  Sequence, Fill and the list functions.
- Program Editor pages: Insert ▸ Program Editor ▸ New..., or key 9 on a new page, writes a TI-Basic program or
  function with TI's header, line counter, auto-indent and colours. Check Syntax & Store (Ctrl+B) stores it or puts
  the cursor on the error.
- Calculator: programs and functions run from the entry line, with TI's Request, RequestStr and Text dialogs; Esc
  breaks. Disp lines show above Done and are saved with the document. Library objects in `TI-Nspire/MyLib` are
  called as `library\name` after Tools ▸ Refresh Libraries.
- Python programs that use `ti_draw`, `ti_plotlib` or `ti_image` show their drawing in the Shell page; `get_key`
  and `get_mouse` read the keyboard and pointer there. F12 stops a running program.
- Python editor: Check Syntax & Save (Ctrl+B) and Go to Shell. Python Shell: Rerun Last Program, Clear History,
  and Up and Down to recall earlier commands. A Variables menu inserts the Shell's variable names. In the Shell,
  a line that ends in a colon opens a block and an empty line runs it, as on the handheld.
- The New Python program dialog has TI's nine program types, which start the program with TI's header comment
  and imports.
- Actions ▸ Install as Python Module checks the program and saves it into `/PyLib` on the connected handheld.
- Notes: strikethrough, superscript and subscript text, from the Format menu and the format bar.
- Notes: text and fill colours from TI's palette of 15, on the format bar, in Format and in Edit ▸ Color. TI's
  two fonts and seven sizes, with A+ and A−. Colours, fonts and sizes in TI's documents now show.
- Notes math boxes: Actions ▸ Deactivate and Activate (a deactivated box keeps its result and is not evaluated
  again) and Evaluate Selection, which replaces the selected part of a box with its result.
- Notes: Insert ▸ Image... puts a PNG, JPEG or BMP image into the text; images in Notes pages are shown.
- Q&A pages in Notes show their question and answer, and both can be edited.
- Notes: Insert ▸ Comment adds a Teacher or Reviewer comment, and Insert ▸ Shape TI's seven shapes (Angle,
  Triangle, Circle, Line, Segment, Ray, Vector). Actions ▸ Evaluate & Replace replaces the selection, or the whole
  math box, with its result.
- Utilities ▸ Symbols: TI's 535 characters in TI's order; double-click inserts one. Math Operators and Unit
  Conversions open a category with one click, as TI does.
- File ▸ Settings ▸ Preferences: Math Templates fields drawn as TI-Nspire boxes or as faint outlines.
- Calculator: `ANOVA`, `ANOVA2way`, `FTest_2Samp`, `FiveNumSummary`, `LinRegtTest`, `LinRegtIntervals`,
  `Logistic`, `LogisticD`, `SinReg`, `MultReg`, `MultRegTests` and `MultRegIntervals`, with their `stat.results`,
  and `corrMat`.
- Calculator: arithmetic with units and constants (`5_m+30_cm` is `5.3*_m`, `3_N*2_m` is `6.*_J`). `x≠2` stays
  unevaluated, a `system(…)` shows its equations, and `cSolve` lists complex solutions first, as TI does.
- Calculator: `domain(f,x)` answers in TI's interval form, and `solve`, `zeros` and `cZeros` take a starting guess
  (`x=2`). `det` of a decimal matrix uses TI's tolerance, `completeSquare` works in a power such as `x^3`,
  `arcLen` takes a list and `DelVar g.` deletes a group. `sinh⁻¹(3)` and `cosh⁻¹(3)` stay exact.
- Calculator: `series` lists its terms in TI's order and form, `eigVl` lists its values in ascending order and
  `eigVc` of a 2 × 2 matrix answers as TI does. Real-mode `solve` takes odd roots as real. `interpolate`,
  `getPlatform`, `warnCodes` and `seqGen` of a system are new.
- Calculator: more answers in TI's form: `factor` without a variable, substitutions after `|`, `nCr`, `nPr`,
  `det`, `series` at infinity, `zeros` of a system, `tExpand`, `d()` and `tangentLine` with a stored variable, and
  `csc` and `sec`.
- Python: Document Tools shows the editor's and the Shell's whole menus with TI's numbering. Built-ins, Math,
  Random, TI PlotLib, TI Hub, TI Rover, More Modules and TI Draw insert their code at the cursor with the first
  empty field selected; the empty fields are kept in the saved program.
- Python Shell: Variables ▸ Vars: Last Run Program and Vars: All insert a variable name.
- `./install` installs the app for one user with its launcher, icon, `.tns` file type and AppStream metadata, so
  file managers open `.tns` files with it and software centres can list it. A Flatpak bundle brings Giac,
  MicroPython and the Lua runner, and [docs/install.md](docs/install.md) has packages and recipes for Debian,
  Ubuntu, Fedora, openSUSE, Arch, Void, Alpine and Nix.
- Graphs: parametric and polar graphs, from Graph Entry/Edit or the entry line, where Up and Down step through
  the name slots. Graph Trace follows every graph type.
- Graphs: Analyze Graph finds a Zero, Minimum, Maximum, Intersection or Inflection between two clicked bounds.
  dy/dx, Integral and Bounded Area measure the clicked graph and shade the region.
- Graphs: Actions ▸ Hide/Show, Actions ▸ Attributes (line weight and style) and Trace ▸ Trace Step.
- Graphs: Table ▸ Split-screen Table (Ctrl+T) shows a table of values beside the graph, one column per function.
  The table scrolls above its start and without end below, keeps its heads, and has TI's own menu with Remove
  Table and Edit Table Settings... for its start and step. Trace ▸ Trace All traces every function at one x and
  lists the values in each function's colour. View ▸ Hide Axes, Hide Axes End Values and Grid (dots or lines; the
  lined grid has no tick marks, as in TI's software), and Actions ▸ Delete all.
- Graphs: Graph Entry/Edit ▸ Scatter Plot plots two lists of the problem as dots (`s1`) with TI's label, and
  Window / Zoom ▸ Zoom – Data frames them.
- Graphs: Graph Entry/Edit ▸ Relation draws relations and inequalities in x and y, such as `x^2+y^2=9` and
  `y>x^2`: lines, shaded regions and dotted strict boundaries. Actions ▸ Hide/Show hides or shows one with a click.
  Relations in TI's documents open and draw.
- Geometry: Point On, Intersection Point(s), Midpoint, Perpendicular, Parallel, the two bisectors, Tangent, Circle
  arc, Rectangle, Polygon, Regular Polygon (star polygons too), Compass, Locus and the five transformations.
- Geometry: Length, Area, Slope, Angle and Directed Angle with TI's numbers, Calculate, Measurement transfer, Text,
  Hide/Show, Delete all, Attributes and Settings. A drag on empty space pans the page, and View ▸ Hide Scale hides
  the scale.
- Geometry: Shapes ▸ Ellipse and Hyperbola take two foci and a point, Shapes ▸ Parabola a focus and a vertex or a
  directrix, and Shapes ▸ Conic by Five Points draws the ellipse, hyperbola or parabola through five points. All
  are drawn as smooth curves at every zoom, and Area measures an ellipse. Trace ▸ Geometry Trace leaves copies of
  a dragged point, line or shape until Erase Geometry Trace.
- Geometry: View ▸ Show Analytic Window shows a small window with its axes, end values and grid. The page then has
  the Graphs menu with its Geometry submenu, and the entry line graphs functions in the window. Ctrl+G and View ▸
  Hide Entry Line show and hide the entry line.
- Data & Statistics: box plots, histograms, normal probability plots, scatter and X-Y line plots, and dot, bar and
  pie charts of a string list. Plot Properties adds and removes variables.
- Data & Statistics: all twelve regressions, run with TI's own commands so that `stat.` variables exist, and
  movable lines that can be dragged, removed and locked.
- Data & Statistics: Analyze ▸ Residuals ▸ Show Residual Squares draws a square for each point of a movable line
  or a fit, with the sum of squares in its label, also while the line is dragged. Plot Properties ▸ Connect Data
  Points joins the points of a scatter plot.
- Data & Statistics: Analyze ▸ Plot Value and Plot Function, Bin Settings ▸ Equal Bin Width for histograms, Graph
  Trace on scatter and X-Y line plots, and Actions ▸ Remove. A drag moves a point of a scatter or X-Y line plot,
  and its lists follow, also in a Lists & Spreadsheet page. Show All Labels shows the count of each bar or slice.
- Lists & Spreadsheet: the Statistics menu writes its results into columns, as TI's dialogs do. Actions ▸ Sort and
  Move Column, and Data ▸ Quick Graph, which plots columns in a Data & Statistics pane beside the sheet.
- Lists & Spreadsheet: Actions ▸ Resize ▸ Resize Column Width (Left and Right by one character, Enter keeps the
  width, Escape restores it) and Data Capture. An Automatic column records its variable each time another page
  stores a new value, and Ctrl+. records into a Manual column. A distribution from the Statistics menu goes into
  the cell as TI writes it, such as `=normcdf(-∞,1,0,1)`. Menu items that do not apply to the selection are grey,
  also in the keypad's Menu.
- Lists & Spreadsheet: Draw in the Pdf and Cdf dialogs plots the distribution in a Data & Statistics pane beside
  the sheet, with the area of a Cdf shaded; a fourth plot goes on a new page. Table ▸ Switch to Table shows the
  page as a function table, whose empty column heads list the problem's functions, and switches back.
- Program Editor: Actions ▸ Find, Find and Replace, Go to Line, Change Library Access and Rename. Programs run
  `getKey()`, `Wait` and `DispAt`. F12 breaks a program; Esc does too until the program calls `getKey()`.
- Calculator: Add New Line in a Func or Prgm block, and Actions ▸ Library ▸ Refresh Libraries. Functions &
  Programs ▸ Program Editor ▸ New... opens a new program on a page of its own.
- Page Sorter: Cut, Copy, Paste and Delete on a problem move the whole problem with its variables.
- Save to Handheld lists Type and Date Modified beside Name and Size.
- Utilities: Libraries lists the current problem's and each MyLib library's public objects, and the Unit
  Conversion Assistant converts between TI's units. The Catalog's wand entries open their dialogs.
- File ▸ Settings ▸ Preferences ▸ Library folder: where MyLib libraries load from, TI's
  `Documents/TI-Nspire/MyLib` by default.
- Notes: Format text... opens TI's palette, images resize by a drag of a corner or edge, and Q&A pages hide and
  show their answer.
- Python editor: Find, Replace, Go to Line, Insert Line Above, Paste Line Below, Rename and Create Copy. Tab goes
  to the next snippet field, and empty fields show TI's grey hints. The editor and the Shell indent, dedent and
  comment lines.
- Python Shell: Run..., `dir()`, From PROGRAM import and Go to Python Editor.
- Question pages can be answered: pick one or several choices, or type a response. Check Answer marks the right
  choices in a self-check document, and Clear Answers empties one question or the whole document. TI 6.3 opens the
  answers.
- DataQuest pages open on their recorded runs, in TI's Meter, Graph and Table views. Analyze ▸ Statistics,
  Integral and eight Curve Fit kinds give TI's figures on runs with no struck data.
- Lua pages run their scripts in a confined process (Lua 5.1, no files, no network, memory and time limits). TI's
  Stopwatch widget runs, and a script error shows TI's error page.
- Insert ▸ Script Editor: write a Lua script, and Set Script stores it in the page. Insert ▸ Widget adds a widget
  from the MyWidgets folder beside the library folder.
- The status bar takes a typed Zoom or Boldness percent, and Boldness offers TI's 100 % to 200 %. Ctrl+Esc undoes
  and Shift+Esc redoes.
- The app has its own icon: a square-root sign over an empty slot.
- Help ▸ Visit education.ti.com opens TI's site.
- Help ▸ Nspire Desktop Help (F1) opens a guide built into the app, also offline, and Help ▸ Keyboard Shortcuts
  (Ctrl+?) lists the keys. `nspire-desktop --version` prints the version, and `--help` names the file argument.
- When Giac, access to USB devices or one of the app's helper programs is missing, the app says what is missing
  and how to add it. For Giac it gives the install command of the distribution, with a Copy Command button.
- Every control the keyboard reaches has a name for screen readers.

### Changed

- The status bar's Settings opens on a double-click, and the Page Sorter's right-click menus follow TI's.
- A program's output keeps its newest 1000 lines.
- A Calculator page shows the newest 1000 entries of a long history, and its preview the first 50. The other
  entries stay in the document.
- Cancel stops a transfer inside a file when the handheld is slow, except a file that replaces one on the handheld.
- Boldness changes the size of the Computer preview's page, as in TI's software, and new documents start at 150 %.

### Fixed

- Utilities: the Math Templates grid wraps to the pane's width, and long Catalog and unit descriptions end in …
  instead of running past the pane's edge. A description that only repeats its name is not shown.
- The Catalog, Math Operators, Document Tools and the keypad's popups show TI's special characters (e, i, the
  exponent mark, χ) correctly.
- A Notes result is drawn level with its input.
- A prompt opens with its default button focused.
- `OneVar` and the other statistics commands no longer fail to store `stat.x̄`, `stat.ȳ` and `stat.p̂`.
- `expr()` inside a function reads its text as TI syntax, as TI does, and never hands document text to the CAS
  engine as its own code. A string with a backslash no longer stalls the Calculator for 30 s.
- An undefined function with several arguments, such as `f(1,2)`, stays unevaluated as in TI's software. It gave
  a dimension error or stalled for 30 s.
- A function that calls itself without end gives an error instead of closing the app.
- Text typed into Notes just before Insert or a layout change is no longer lost.
- Math Box Attributes shows Wrap expressions and Show warning indicator as check boxes, as TI does.
- Notes words with three or more formats in TI's documents show each format in its place.
- A Graphs window of near-zero width no longer hangs the drawing.
- Opening a file over 256 MB fails at once, before the file is read into memory.
- The keypad keeps its faceplate, and deactivated math boxes keep their grey background, under a custom GTK
  stylesheet.
- Closed dialogs and document tabs no longer stay in memory. Opening and closing documents used about 85 KB each
  time; it now uses about 4 KB.
- Deleting an image from a Notes page also removes its picture from the document; Undo brings it back.
- Group with an empty next page keeps a Top and Bottom layout.
- Unplugging the handheld while a file in its list has the keyboard focus no longer crashes the app.
- Captures and printed pages no longer include the capture popup.
- A send the handheld refuses shows the reason, and an OS install refused for a low battery says so.
- Files dragged out of the handheld are removed after an hour, not at logout.
- A replugged handheld no longer takes the keyboard focus.
- A page or list that drops the widget with the keyboard focus no longer crashes the app.
- Big Lists pages stay responsive. Graphs and Geometry pages with many objects, a Notes page that shows one image
  many times and a long Calculator history open at once. Typing stays quick in a long Python program, and in a
  long document while the Page Sorter is hidden. The Page Sorter keeps its rows and pictures while a page is
  edited. A Notes page that names thousands of images opens in seconds: it shows its first 1000 boxes and images
  and keeps the rest unchanged.
- A Python or Lua script can no longer stall or crash the app, for example with a NUL in drawn text, a huge image
  or a slow timer. A slow Lua `on.paint` leaves the window free between paints. A Python program can no longer
  reach the app's own channel or send raw drawing messages through `ti_draw._msg`.
- A program that grows a string or list past 16 MiB ends in Low Memory, and deep recursion ends in Recursion too
  deep instead of closing the app. Long results show at once instead of after a 30 s wait.
- More CAS answers in TI's form: an integral with no elementary antiderivative stays ∫, `solve` with a parameter
  gives TI's condition, `factor` orders and splits its factors as TI does, `x*√(x)` is `x^(3/2)`, and a list of
  equal lists is a matrix. `∫(x*ℯ^x,x)` is `(x-1)*ℯ^x`, `tCollect` answers over one denominator, and `sin("a")`
  stays as it is. `deSolve` gives separable equations in TI's forms (`y^2=x^2+c1`), `expand` splits a rational
  function into TI's partial fractions, and conditions joined by `and` keep `x≠a`.
- `format` with more than 12 digits gives Argument error instead of stopping every later calculation.
- A sum of up to 1000 terms, such as `1+1+…+1`, gives its value instead of Internal error.
- Data & Statistics no longer closes when it plots a list with a value near the smallest number, such as
  `{0,3.5E-323}`.
- Insert Column and Delete Column keep every column's data on a Lists page from another tool with fewer than 26
  columns.
- A document from another tool with free spacing in its XML saves after an edit.
- Text pasted with a form feed or another character a document cannot hold no longer stops a page from saving.
  The character is dropped as it comes in: in Notes, math boxes, the Calculator entry line, Python and program
  pages, program parameters, Lists cells, Question answers, shapes, chem boxes, problem names and the Script
  Editor. A value that holds such a character, such as `char(12)`, is stored with U+FFFD in its place.
- Lines pasted into the Program Editor from a Windows file are stored as the lines shown.
- A fault in one Calculator evaluation no longer stops the next ones, and Break and the time limit also stop a
  Giac that never starts.
- A long Calculator entry no longer widens the page: its row cuts it at the edge. The history's scrollbar no
  longer covers the results.
- A Geometry page whose analytic window lies far from the origin opens instead of hanging the window.
- Lists pages with huge stored column widths open, and the right-click Insert Cell is grey on a formula column.
- Connect Data Points and X-Y Line Plot keep the plotted values, functions, residual plot and window of a page from
  TI's software.
- Save As moves the Computer pane and the page header to the new file. A `.tns` file dropped on the work area
  opens, and a drag from a file row carries the row it starts on. A Name column dragged wider no longer keeps the
  side bar from shrinking back.
- A stopped download no longer reloads the handheld's file list, and a busy handheld is reported as busy, with a
  retry, instead of as a communication failure.
- The window's default size fits small screens, and the Page Sorter button has its icon in every icon theme. A
  latched keypad key shows as pressed.
- serde_json 1.0.157, for three security advisories.

[1.0.1]: https://github.com/MattFor/nspire-desktop/releases/tag/v1.0.1
[1.0.0]: https://github.com/MattFor/nspire-desktop/releases/tag/v1.0.0
