# Changelog

## [Unreleased]

### Added

- Graphs: the whole Geometry menu in graph units, sequences, differential equations with their slope field, templates
  for lines and conics, Analyze Conics, and 3D Graphing of functions and parametric surfaces.
- Graphs and Geometry: Path Plot, MathDraw, Select ▸ Region, Set Conditions, Attach, Convert to, Link To, texts, and
  pictures behind the page. Attributes and Label cover every kind of object. The keyboard alone works every tool.
- Graphs and Geometry: domains such as `x^2|x>0` and relations such as `x>1 and y<2`. A measurement can go into a
  variable that follows the figure.
- Geometry: Show Analytic Window with graphs of functions, Redefine, typed coordinates, and a menu on a right click.
- Sliders on Graphs, Geometry, Notes and Data & Statistics pages, with animation. A graph with undefined names offers to
  create them.
- Data & Statistics: Window/Zoom, Residual Plot, histogram scales and bins, Normal PDF, Shade Under Function, movable
  lines, Sort, Split Categories by Variable, summary lists, colours, captions, and Graph Trace on every plot.
- Lists & Spreadsheet: Summary Plot, Data Capture from a slider, Draw in the Stat Tests, Link To, and copy and paste of
  cells, also with other programs. The function table has a cursor and its own menu, and works beside a graph.
- Program Editor: TI's whole menu. Programs draw on a screen over the page. TI-Innovator Hub commands run as with no hub
  connected. An error opens TI's dialog, where View and Edit go to the line.
- Calculator: `For`, `While`, `If` and `Try` on the entry line. `CopyVar`, `Lock`, `UnLock` and `DelVar` take a group of
  variables such as `stat.`
- Notes: copy and paste of math boxes, images and formats, also with other programs. A math box takes the statistics
  dialogs and the Finance Solver. A part of the text in a shape can have its own size, colour and style.
- Python: Open, Close, Settings, Install as Python Module, and lists of the values that a snippet takes. Programs can
  import `re`, `heapq`, `binascii`, `errno` and `hashlib`.
- Lua pages run TI's whole scripting API, with TI's `physics` library. The Script Editor has a debugger, takes images,
  and protects a script with a password.
- Insert ▸ Vernier DataQuest: type data, compute columns, strike readings, and play a run back. Pages collect live data
  from Go!Temp, Go!Link and Go!Motion on Linux. This is experimental and was tested with simulated sensors only. The
  sensors need the udev rule of the newest nspire-driver.
- Question pages take expressions, numbers, equations, points, lists, chemistry, labels on an image and points on a
  graph, and Check Answer marks them.
- The keypad's `scratch` key opens the Scratchpad, a Calculator and a Graphs page outside the documents. `on` shows a
  home list, and `ctrl ▲` shows the pages of the document.
- `▶` converts to compound units, such as `36*_km/_hr▶_m/_s`, and to units that the document defines.
- `sin`, `ln`, `√` and other functions take a square matrix, and so do powers such as `M^(1/2)` and `2^M`.
- Group joins up to four applications on a page. Document Settings ▸ Make Default keeps the settings for new documents.
- A right click on a document tab closes or switches tabs. F6 goes to Document Tools and back. Screen captures can be
  saved as GIF and TIFF.
- Preferences ▸ Advanced has a TI compatibility mode, off by default. It repeats known errors of TI's software.

### Changed

- The app draws its own icons, starts faster, and its window fits in half of a 1366 px screen.
- Read-only documents, such as TI's classroom activities, take changes. Save then asks for a new name, and the original
  stays as it was.
- Photos on Notes and Graphs pages are stored with at most 845 × 573 pixels, as in TI's software.
- A Calculator entry can run longer than 30 seconds, with a Break button. Text typed meanwhile stays. An entry can use
  at most 2 GB of memory.
- The Calculator shows its whole history. A wide entry scrolls, and a part of it can be selected.
- The Notes format bar stands above the page, and the arrow keys enter and leave a math box. Math boxes run again when a
  document opens.
- A page copied to another problem brings the variables it uses. When that would change a value there, nothing is added
  and a message says why.
- A line or ray on a Geometry page is as long as the document says, as in TI's software. Drag an end to change that.
  Lines from earlier versions still cross the page.
- Python drawings have the pen widths and dashes of the handheld, and the editor keeps the indent.
- Programs call themselves up to 255 deep and nest blocks to any depth. Errors have TI's codes and texts.
- Alt with a letter opens a menu. When a menu closes, the keyboard goes back to the page.
- The labels of graphs round decimal numbers to the page's Display Digits: `0.5313·x²` for `0.53125*x^2`.
- DataQuest tables show only the columns that the document shows, with their widths. Hide Details is saved in the page.
  Graphs mark predictions and analysed ranges.
- Math boxes show the input in blue, the result in green, and names that have a value in bold. Graphs show the names of
  their axes. Questions keep the colours, sizes and styles of their text.
- The Calculator shows the sign of a warning left of the entry.
- Results come closer to TI's: `solve`, `deSolve`, `rk23`, the order of terms, conditions, powers such as `t^t`, and
  error messages. Decimals reach from 10^−999 to 10^1000.
- `impDif` takes a higher order, `dbd` takes lists of dates, and `avgRC` and `centralDiff` take a point (`x=3`).
- The Finance Solver says why it finds no solution, and its fields take expressions such as `30*12` and variables.
- Document Settings ▸ Restore asks before it changes the settings.
- `ClearAZ` also deletes one-letter functions and programs, and keeps letters such as é.
- Help ▸ About names the author and links to the project page and to Ko-fi.
- The algebra engine starts faster and answers short questions faster. Stored numbers, lists, formulas and functions go
  to it only when an entry needs them, so programs, sliders and pastes that store many values run faster.
- Data & Statistics draws a page with a regression a second time only when the regression changed.
- A Graphs page with many intersection points follows a pan, a zoom or an edit faster.
- Several processors draw the relations of a Graphs page. A function table with many typed values ends its old work when
  something changes.

### Fixed

#### Files and saving

- Save no longer replaces a write-protected file, and asks before it replaces the changes of another program. Rename
  never replaces another file, and a copy or save that fails leaves the old file as it was.
- Large documents open again after saving, also those from 1.0.1. A document too large to open again is not saved.
- Save and Undo keep an entry or a cell that is still being computed. Pages keep text typed without Enter.
- A spreadsheet cell that is typed while the cells or variables it reads change gets their new values. Before, it could
  stay empty or keep an old value.
- Insert, Delete and Move Column keep each value with its cell while cells are being computed. Before, a value could
  overwrite another cell.
- Store Var on a spreadsheet cell stores text as text, and nothing for a cell that shows an error.
- Logging out and shutting down ask about unsaved documents. The Flatpak cannot ask at the end of an XFCE session.
- A copy to the handheld stops when the handheld cannot say whether the file exists.
- A document with an empty page, or with a drawn F Pdf or F Cdf, no longer closes TI's software. Open and save an older
  one once.
- Locks, `Define LibPub`, variables from Notes, and relations such as `y=2` read back right after a save. For a program
  from an older version, use Check Syntax & Store once.
- A number typed into a DataQuest column that holds words keeps the words. Before, the column lost them and did not show
  them.
- Python's `store_value` and `store_list` keep very small and very large numbers.

#### Results

- A number is added to each element of a list that a function gives: `seq(y^i,i,1,3)+5` is `{y+5,y^2+5,y^3+5}`. Before,
  only the last element got it.
- Trigonometric equations, inequalities and systems have every solution, also with `abs`: `solve(abs(sin(x))=1,x)` was
  `false`. A system whose solutions the engine cannot find stays as typed. With Giac 1.9 (Debian, Ubuntu 24.04),
  `solve(x^2*y=x and x*y^2=y,{x,y})` left out `y=1/x`.
- `solve` answers equations with decimals, every root of a cubic or quartic, and equations with `max`, `min`, `floor`
  and `ceiling`. An equation that holds on a stretch says so: `solve(abs(x-1)+abs(x)=1,x)` is `0≤x≤1`.
- `solve` searches for decimals where there is no closed form, also between bounds: `solve(√(x)=cos(x),x)` was an error.
- Inequalities with letters list their cases: `solve(a*x≤b,x)` was `x=b/a`, and `solve(x^2<a,x)` was `false`.
- A relation that holds for every value or for none says so: `(x+1)^2=x^2+2*x+1` is `true` and `x=x+1` is `false`.
- An integral over a pole, such as `∫(1/x,x,−1,1)`, is undefined, and `∫(1/x^(2/3),x,−1,1)` is 6. A derivative where a
  function jumps is `undef`.
- A function follows later changes of the variables that it names. `x^2|x=5` counts when `x` has a stored value.
- Regressions over years and other large x values give the right coefficients. Very small P values and interest rates
  keep their digits. Data that have no answer give an error.
- Decimals that differ in the last digit only count as equal when the exact numbers are: `1/3.*3=1` is `true`.
- `x^2>0|x>−1` is `x^2≠0`, not `true`. `20!*1.-2432902008176640000` is 0. `(−8)^(1/3)` is `1+√(3)*i` in the complex
  formats.
- `fMin` and `fMax` find the ends, corners and poles of a function, every equal place, and a value that is only reached
  far out. `fMin(cos(x)+sin(x),x,0,2π)` was at an end, and `fMax(1/x,x,0,3)` at 3.
- `nInt`, `nfMin` and `nfMax` are right at narrow peaks and breaks. `dbd` reads US dates in the year 2000.
- Approximate mode answers integrals with letters: `∫(a*x+b,x,0,2)` is `2.*a+2.*b`. Before, they had no useful answer.
- A function with too many or too few arguments gives an error: `sin(1,2)` was `sin(1)` and `solve(x^2)` was `x=0`.
- `chi2Cdf`, `chi2Pdf`, `invChi2`, `chi2GOF` and `chi22way` from the Catalog compute.
- Two lists of different lengths are no longer cut to the shorter one when one holds `undef`.

#### Pages

- The first-term dot of a sequence graph no longer stays at its old place after a window change.
- Labels of regressions, points and measurements show the exponent sign `ᴇ`, not a box.
- The numbers beside the axes of a very large window are short (`5.4ᴇ26`).
- Perpendicular and Parallel take an axis.
- Collection Setup of a DataQuest page gives a message for a wrong rate.
- A function or variable cannot take the name of a built-in function, also not from a script: `sin(x)` keeps working.
- A graph that calls another function, such as `f2(x)=f1(x-3)`, shows the right curve. A second Graphs page no longer
  replaces the first page's function.
- Notes pages from older versions of TI's software show their colours, bold text and sizes, and keep them after an edit.
- Dragging a selection in Notes no longer deletes its math boxes and images.
- Spreadsheet cells follow variables that a program, a script or a math box stores.
- A 2-Sample F Test that is drawn with `Ha: σ1 ≠ σ2` shades both tails, each with half of the P value.
- Velocity and acceleration on a DataQuest page leave struck rows out. Before, some rows beside them were empty.
- A scatter plot on a Graphs page has one label. Before, a second one stood in the middle of the page.
- Print and PDF hold the graphs and drawings of pages that were not shown yet.
- Dead keys, Compose and input methods work in math fields, cells, point names and Lua pages.

#### Speed and stability

- Large expressions, a text that evaluates itself, and `solve(when(sin(x)>0,1,0)=1,x)` could close the app.
- Typing on a page and clicking a tool at once, or closing a key's popup on GTK 4.14, no longer stops the app.
- A slow script, slow graphs or a long function table no longer block the window. Long documents and programs stay
  quick.
- A calculation, a Python program or a Lua script ends when the app is ended from outside. Before, it kept a processor
  busy.
- A Python list that changes while it is sorted gives an error. Before, the interpreter could crash.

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
