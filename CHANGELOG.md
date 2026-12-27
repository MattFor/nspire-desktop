# Changelog

## [Unreleased]

### Added

- Graphs: the whole Geometry menu, sequences, differential equations with their slope field, and templates for lines
  and conics. Also Analyze Conics, and 3D graphs of functions and parametric surfaces.
- Graphs and Geometry: domains such as `x^2|x>0`, relations such as `x>1 and y<2`, MathDraw, Path Plot, Set Conditions,
  texts, and pictures behind the page. The keyboard alone works every tool.
- Sliders, with animation, on Graphs, Geometry, Notes and Data & Statistics pages.
- Data & Statistics: Window/Zoom, Residual Plot, histogram scales and bins, Normal PDF, Shade Under Function, Sort,
  summary lists, colours and captions. Graph Trace works on every plot.
- Lists & Spreadsheet: copy and paste of cells, Summary Plot, Draw in the Stat Tests, and Link To. The function table
  has a cursor and more of its menu, such as Choose and Edit Expression, and takes typed values of x.
- Program Editor: TI's whole menu. Programs draw on a screen over the page.
- Calculator: `For`, `While`, `If` and `Try` on the entry line, and conversions to compound units, such as
  `36*_km/_hr▶_m/_s`.
- Notes: copy and paste of math boxes and images. A math box takes the statistics dialogs and the Finance Solver.
- Python: Open, Close and Settings. Programs can import `re`, `heapq`, `binascii`, `errno` and `hashlib`.
- Lua: TI's whole scripting API, with the `physics` library. The Script Editor has a debugger, takes images, and
  protects a script with a password.
- Insert ▸ Vernier DataQuest: type data, compute columns, strike readings, and play a run back. Pages collect live data
  from Go!Temp, Go!Link and Go!Motion. This is experimental: it was tested with simulated sensors only, and the sensors
  need the udev rule of nspire-driver 1.1.0.
- Question pages take every answer type of TI's. Check Answer marks expressions, equations, numbers, points and picture
  labels too.
- The keypad's `scratch` key opens the Scratchpad: a Calculator and a Graphs page outside the documents.
- F6 goes to Document Tools and back, and Alt with a letter opens a menu. Screen captures can be saved as GIF and TIFF.
- Document Settings ▸ Make Default keeps the settings for new documents.
- Preferences ▸ Advanced has a TI compatibility mode, off by default. It repeats known errors of TI's software.
- Every package and the Flatpak hold the licences of the Rust crates in the programs.
- The Flatpak from <https://nspire.mattfor.com> gets new versions through the software centre or `flatpak update`. A
  Flatpak of 1.0 does not: remove it once and install it from there. The settings stay.

### Changed

- Read-only documents, such as TI's classroom activities, take changes. Save then asks for a new name.
- A Calculator entry can run longer than 30 seconds, with a Break button. It can use at most 2 GB of memory.
- The Calculator shows its whole history, and a wide entry scrolls. Page Up, Page Down, Ctrl+Home and Ctrl+End move
  through it, and Ctrl+C copies the chosen entry or result.
- The lines of a program's `Disp` and `DispAt` show while it runs, not only at its end. It keeps its newest 2500 lines,
  as TI's software does; 1.0.1 kept 1000.
- A warning sign tells when a result has values where the entry has none, as for `ln(x)-ln(x)`.
- `ClearAZ` also deletes functions and programs with one-letter names.
- Math boxes show the input in blue and the result in green. When a document opens, the boxes that define variables run
  again if the stored values differ from their results.
- Graphs show the names of their axes, and labels round decimals to the page's Display Digits.
- A line or ray on a Geometry page is as long as the document says, as in TI's software. Drag an end to change that.
- A page copied to another problem brings the variables it uses. It is refused when that would change a value there.
- Photos are stored with at most 845 × 573 pixels, as in TI's software.
- The window fits in half of a 1366 px screen, and its icons show on every desktop.

### Fixed

#### Files

- Save no longer replaces a write-protected file, and asks before it replaces the changes of another program. Rename
  never replaces another file. A copy or save that fails leaves the old file as it was.
- Documents with many large photos or very full spreadsheets open again after a save, also those saved by 1.0.1. The
  limit is 1 GiB in all, and 128 MiB for the pages without their pictures.
- Save and Undo keep an entry or a cell that is still being computed. Pages keep text typed without Enter.
- Spreadsheet values stay with their cells, and a result with its Calculator, when cells or pages move or variables
  change while they are computed.
- Logging out and shutting down ask about unsaved documents. The Flatpak cannot ask at the end of an XFCE session.
- TI's software opens documents with an empty page or a drawn F Pdf or F Cdf. Open and save an older one once.
- Locks, `Define LibPub` and variables from Notes stay as they were after a save. For a program from an older version,
  use Check Syntax & Store once.
- Notes pages from older versions of TI's software show and keep their colours, bold text and sizes.
- Save As comes back with the typed name after an error.

#### Results

- `solve` finds the solutions of more equations with decimals, trigonometric functions, `abs`, `max` and `floor`:
  `solve(abs(sin(x))=1,x)` was `false`.
- `solve` and `zeros` keep solutions that are very near 0: `solve(−log(x,10)=13.2,x)` was `false`.
- `solve`, `nSolve` and `zeros` take distributions from −∞ or to ∞: `solve(normCdf(−∞,x,0,1)=0.95,x)` was an error.
- Double integrals in Approximate mode are quick, and one number: `∫(∫(abs(x-y),x,0,1),y,0,1)` was a list of two.
- Small constants with a variable are not 0: `8.99ᴇ9*(1.6ᴇ−19)^2/r^2` is `2.30144ᴇ−28/r^2`.
- Equations of powers with related bases are `true` or `false`: `solve(3^(2*x)=9^(x+1),x)` was `x=undef`.
- `limit(tan(3*x)/(5*x),x,∞)` is `undef`, not an error.
- `solve({x+y=3 and x*y=2},{x,y})` is solved, as with a comma. It was `x=x and y=y`.
- A stored function with small constants is solved as one that is typed in: with `g(r):=2.3ᴇ−28/r^2`,
  `solve(g(r)=1ᴇ−8,r)` was `false`.
- Fast and slow waves keep all their solutions between bounds: `solve(sin(10^10*x)=1/2,x)|x>0` lost four, and
  `solve(sin(x/1000)=x/2000,x)` had only 0.
- Systems show a solution at 0 as `0.`, not as a value such as `1.06581ᴇ−14`, and each solution once.
- Systems of equations with `sin`, `cos` and `tan` give more solutions between bounds, and conditions with `or` count.
  More lists of decimal solutions that can be incomplete come with a warning.
- Equations and systems keep solutions that they lost: `solve({y=√(x),y=x^2-x},{x,y})` gave only `x=0 and y=0`, and
  `solve(sin(2*x)=1-cos(x),x)|0≤x≤π` only `x=0`. Solutions at the end of a closed bound count too.
- A bound joined with `and`, as in `solve(x^3=abs(x+2) and x>0,x)`, counts like a bound after `|`; this one was `false`.
- A condition that ends with an error no longer counts for the entries after it: `solve(x^2=4,x)` could then give only
  `x=2`.
- With Giac 1.9 (Ubuntu 24.04), an infinite sum no longer spoils the answers after it.
- Inequalities with letters list their cases: `solve(a*x≤b,x)` was `x=b/a`.
- More inequalities with a sum, a product or a limit have an answer: `solve(Σ(k^2,k,1,n)>100,n)|n>0` was an error.
- Inequalities with two powers are right: `solve(500*1.03^n>400*1.05^n,n)` was `true`. Their ends are exact:
  `solve(2^(x^2-1)>8,x)` is `x<−2 or x>2`.
- An integral over a pole, such as `∫(1/x,x,−1,1)`, is undefined; it was 0. So is a derivative where a function jumps.
  An integral over a gap has its value: `∫(sin(x-2)^2/(x-2)^2,x,1,3)` and `nInt(−sin(x)/x,x,−1.3,1.3)` were errors.
- The derivative of an integral by its bounds is right for `g(x):=∫(sin(t^2),t,0,x)` too: `d(g(x^2),x)` was
  `16*x^15*sin(x^32)`, and `d(∫(floor(t),t,0,x),x)|x=5/2` was 0. It is undefined where the integral has no value.
- Integrals of `abs`, `sign`, `min`, `max` and roots of squares with letters no longer give a value that is wrong for
  some of them: `∫(min(x,a),x,−a,a)|a<5` was 0. They stay as typed.
- A value stored in `x` no longer goes into a definite integral over `x`: after `x:=7`, `∫(x^2,x,0,b)` was `49*b`. Nor
  does it change the solutions of a system, of `deSolve` and of some inequalities. The same is true in functions: with
  `h(t):=∫(x^2,x,0,t)`, `h(b)` was `49*b`.
- The limit of a sum without an exact form stays as typed: `limit(Σ(1/(k^2+1),k,1,n),n,∞)` was a fraction near it.
- `nInt`, `fMin` and `fMax` are right at narrow peaks, ends and breaks: `fMin(cos(x)+sin(x),x,0,2π)` was at an end.
- Matrix commands take a stored matrix with letters like a typed one. With `m:=[[k,1][1,k]]`, `rref(m)|k=1` was the
  unit matrix, and `det(m)|k=0` could end the engine. A column times a row with letters, as in `[[x][y]]*[[a,b]]`, was
  a dimension error. `seq(norm([x,3]),x,2,4)` is a list; it was a matrix with one row.
- A number is added to each element of a list that a function gives: `seq(y^i,i,1,3)+5` is `{y+5,y^2+5,y^3+5}`.
- A power of a negative base loses the sign: `(−x)^2` is `x^2`, also in `f(−x)`. It stayed as typed.
- A sum of two terms starts with the positive one: `x-x^2` was `−x^2+x`.
- Decimals reach from 10^−999 to 10^1000: `ℯ^(1000.)` was 0.
- A function with too many or too few arguments gives an error: `sin(1,2)` was `sin(1)`.
- `isPrime` and `factor` answer for primes of more than 151 digits: `isPrime(2^521-1)` gave an internal error.
- `zeros` leaves out a place where the function has no value: `zeros((x^2-4)/(x-2),x)` was `{−2,2}`.
- `zeros` and `cZeros` have the same order in an expression as alone: `zeros(x^2-4,x)[1]` was 2, and it is −2.
- After `|`, the answer of a command such as `seq` or `zeros` is a list: `x+1|x=seq(k,k,1,3)` was `{1,2,4}`.
- In `seq`, `Σ` and `Π`, an operation over the counter comes first, and the values go into its answer:
  `seq(taylor(ℯ^(x),x,2)-1,x,2,4)` was `{ℯ^2-1,ℯ^3-1,ℯ^4-1}`, and it is `{4,15/2,12}`.
- A function with `tangentLine`, `normalLine`, `completeSquare`, `impDif`, `polyQuotient` or `polyRemainder` takes a
  number: with `t(x):=tangentLine(x^2,x,1)`, `t(3)` is 5.
- `Σ(k^4,k,1,n)` has factors without roots, and `Π(2,k,1,n)` is `2^n`: they had `√(21)`, and `2^(n+1)/2`.
- `√(x)*√(1/x)` stays as typed; it was 1, which is right for `x>0` only. `approx(−∞)` is `−∞`; it was undefined.
- Decimal powers with a fraction as exponent are right to the last digit: `floor(64.^(1/3))` was 3.
- Powers and roots of complex fractions are right: `approx((−3-𝒊/4)^(3-3/5*𝒊))` was a wrong number, and
  `((1/9)+𝒊)^(1/2)` an error. `√(ℯ^(4*𝒊))` and `tan⁻¹(2*𝒊)` give the principal value.
- In Degree and Gradian, `ln`, `ℯ^`, `sin` and other functions of complex numbers are a domain error, as in TI's
  software. Their values were wrong there. Roots, powers and `angle(1+𝒊)` have their value.
- One-Variable Statistics takes several lists, and fills a spreadsheet column for each. `MedMed` keeps points with the
  same x value in one group.
- A text names the variable to store on the entry line too: `#("a1"):=5` was an error.

#### Pages

- Functions and variables cannot take the name of a built-in function, so `sin(x)` keeps working.
- Labels of regressions and points show the exponent sign `ᴇ`, not a box. Axis numbers of a very large window are short.
- A graph that calls another function, such as `f2(x)=f1(x-3)`, shows the right curve. A second Graphs page no longer
  replaces the first page's function.
- A drag of a selection in Notes no longer deletes its math boxes and images.
- Undo and Redo go to the page of the change. In Notes, programs and Python the caret goes there too.
- One Undo takes back a stored variable and the spreadsheet cells that read it.
- In Data & Statistics, an error in Plot Value or Plot Function no longer replaces an entry typed since, and two quick
  entries do not get the same name. The list of variables of an axis opens at the variable in use, and typed letters
  find a name.
- A copy of a question page keeps its own answer.
- A long choice of a question goes on in the next line. The answer box of an open question keeps its height when its
  page shows again.
- A Calculator entry typed while another one runs waits for it.
- On a full Calculator page the newest answer always shows above the entry line. On a full Notes page the math box with
  the caret stays in sight.
- Spreadsheet cells follow variables that a program, a script or a math box stores.
- An arrow key that a page has no use for keeps the keyboard in the page. Before, it went to a document tab and then to
  the status bar.
- The Page Sorter scrolls to a pasted page and stays where it is after a click. It keeps the keyboard after a click,
  Undo and Redo.
- Enter in a number field of a dialog presses OK, and Escape closes each dialog.
- Check Syntax & Store refuses text after a word that takes nothing, such as `EndIf r`, as TI's software does. For `->`
  the message says how to type the sign `→`, and the line counter shows the line of the error.
- Print and PDF hold the graphs and drawings of pages that were not shown yet, and show the labels of graphs in their
  colours. Print shows its progress on a long document, and Escape ends it.
- The fractions in both limits of an integral no longer touch.
- In Notes, a picture put at the end of a full page is in sight.
- The Python Shell takes the keys after a click on its older lines, and wraps a long line. Before, the end of an error
  message was out of sight. The empty fields of a menu command show their hint words there too.
- In a spreadsheet, a number before a cell multiplies it, as in `=2a1`.
- A graph window of very small numbers stays after a change; its ends became 0. The ends of an axis near 0 show two
  digits, as in TI's software: 0.011 was `0.01`, and 0.000002 was `0`.
- Relations with curves that cross, such as `sin(x^2+y^2)=cos(x*y)`, have no gaps and wrong turns there. The border of a
  strict inequality has even dots.
- Graph Trace goes along the line of a relation; it did nothing there.
- Geometry: the arc of a directed angle is as large as in TI's software, and a chosen blue is lighter on a dark page. The
  edge of the page no longer cuts the text of a measurement.
- Tall limits of an integral, as in `∫(√(tan(x)),x,0,π/2)`, no longer touch.
- The selected file of a list without the keyboard is no longer white on light grey.
- Empty check boxes and option buttons show with every theme. Dark text of a Notes page shows in a dark theme.
- Dead keys, Compose and input methods work in math fields, cells, point names and Lua pages.

#### Speed and stability

- Programs that store many values are much faster. So are programs that read a long list, and cells that read a long
  range. Large relations use several processors.
- Slow scripts, slow graphs and long function tables no longer block the window. A busy computer no longer stops a script
  too early.
- Large expressions, typing on a page just before a click, and arrow keys right after a click in the Page Sorter no
  longer close or stop the app.
- Preview in the print dialog opens the pages as a PDF. With GTK 4.20 or newer, it ended the app.
- Calculations, Python programs and Lua scripts end with the app, also when it is ended from outside.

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
