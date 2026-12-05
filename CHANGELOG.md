# Changelog

## [Unreleased]

### Added

- Documents Toolbox ▸ Keypad (also Window ▸ Keypad): a CX II keypad with Dark, Light and Outline faceplates. Its
  keys type into the page without taking the keyboard, with TI's shift and ctrl functions. `menu`, `doc`, `var`,
  `trig`, `catalog`, the templates key and the symbol keys open TI's popups, which the keypad then drives.
- The Calculator's entry line and Notes math boxes are 2D: `/` makes a fraction, `^` an exponent and `(` a pair of
  brackets as on the handheld; arrows, Tab, Up and Down move between template fields, Backspace removes a
  template, and Shift+arrows, Ctrl+X, Ctrl+C and Ctrl+V select, cut, copy and paste. Pasted text shows in 2D.
- Utilities ▸ Math Templates: TI's templates in TI's order with TI's names, from fraction to limit; double-click
  inserts one with empty fields and the cursor where TI puts it. The n-piece piecewise function, the system of
  n equations and the m-by-n matrix ask for their size first.
- Calculator: each Calculator page has its own `Ans`. Up and Down select earlier entries and results, Enter
  copies the selected one to the entry line and Delete removes its pair. The entry line is saved with the
  document.
- Tools ▸ Variables... (Ctrl+L) and the toolbar's var button insert a variable or function name in the Calculator.
- Document Tools shows the Calculator's whole menu with TI's numbering: Actions, Number, Algebra, Calculus,
  Probability, Statistics, Matrix & Vector, Finance and Functions & Programs. Its items insert their function or
  command at the cursor, with `Ans` before an operator on an empty line; items with a dialog of their own are
  shown but not available yet.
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
- Utilities: Catalog (every command and function in TI's order, its syntax as a tooltip), Math Operators by
  category and Unit Conversions with TI's units and their descriptions; double-click inserts an entry. `▶`
  converts between units.
- Read-only documents show a `Read Only` marker and cannot be edited.
- Pages can be cut, copied, pasted and deleted in the Page Sorter, also between open documents.
- Problems can be renamed in the Page Sorter (F2 or Edit ▸ Rename).
- Edit ▸ Page Layout: Select Layout with TI's eight layouts of one to four applications, Swap Application, Delete
  Application, Group (Ctrl+4) and Ungroup (Ctrl+6). The active application is marked; Ctrl+Tab moves to the next.
- File ▸ New Document - Computer Page Size, File ▸ Convert to, and View ▸ Document Preview (Handheld or Computer).
- Python programs that use `ti_draw`, `ti_plotlib` or `ti_image` show their drawing in the Shell page; `get_key`
  and `get_mouse` read the keyboard and pointer there. F12 stops a running program.
- Python editor: Check Syntax & Save (Ctrl+B) and Go to Shell. Python Shell: Rerun Last Program, Clear History,
  and Up and Down to recall earlier commands. A Variables menu inserts the Shell's variable names.
- The New Python program dialog has TI's nine program types, which start the program with TI's header comment
  and imports.
- Actions ▸ Install as Python Module checks the program and saves it into `/PyLib` on the connected handheld.
- Notes: strikethrough, superscript and subscript text, from the Format menu and the format bar.
- Notes math boxes: Actions ▸ Deactivate and Activate (a deactivated box keeps its result and is not evaluated
  again) and Evaluate Selection, which replaces the selected part of a box with its result.
- Notes: Insert ▸ Image... puts a PNG, JPEG or BMP image into the text; images in Notes pages are shown.
- Q&A pages in Notes show their question and answer, and both can be edited.
- Calculator: `ANOVA`, `ANOVA2way`, `FTest_2Samp`, `FiveNumSummary`, `LinRegtTest`, `LinRegtIntervals`,
  `Logistic`, `LogisticD`, `SinReg`, `MultReg`, `MultRegTests` and `MultRegIntervals`, with their `stat.results`,
  and `corrMat`.
- Calculator: arithmetic with units and constants (`5_m+30_cm` is `5.3*_m`, `3_N*2_m` is `6.*_J`). `x≠2` stays
  unevaluated, a `system(…)` shows its equations, and `cSolve` lists complex solutions first, as TI does.
- Python: Document Tools shows the editor's and the Shell's whole menus with TI's numbering. Built-ins, Math,
  Random, TI PlotLib, TI Hub, TI Rover, More Modules and TI Draw insert their code at the cursor with the first
  empty field selected; the empty fields are kept in the saved program.
- Python Shell: Variables ▸ Vars: Last Run Program and Vars: All insert a variable name.

### Fixed

- Utilities: the Math Templates grid wraps to the pane's width, and long Catalog and unit descriptions end in …
  instead of running past the pane's edge. A description that only repeats its name is not shown.
- Empty template fields are easier to see on a dark theme.
- The keypad keeps its faceplate, and deactivated math boxes keep their grey background, under a custom GTK
  stylesheet.
- Closed dialogs and document tabs no longer stay in memory. Opening and closing documents used about 85 KB each
  time; it now uses about 4 KB.
- Deleting an image from a Notes page also removes its picture from the document; Undo brings it back.
- Group with an empty next page keeps a Top and Bottom layout.
