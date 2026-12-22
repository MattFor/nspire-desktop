# Editor design: the Documents workspace

Architecture and staged plan for giving Nspire Desktop the functionality of TI-Nspire™ CX CAS Student Software
6.3: documents with problems and pages, every application (Calculator with CAS, Graphs, Geometry, Lists &
Spreadsheet, Data & Statistics, Notes, Vernier DataQuest™, Widgets, Program Editor, Python), the page sorter,
handheld and computer views, a handheld view, problem-scoped variables, libraries, and `.tns` files that TI's
handhelds and software open. The connectivity workspace is specified in `ui-reference.md`; this document builds
on it and on the driver's `docs/tns-format.md`.

Several agents will implement this over many phases, so every section ends in decisions, interfaces or work
packages. The measurements behind it were taken on 2026-11-17/18; scripts and full result tables are listed in
section 13.

| Marker         | Meaning                                                                                                          |
|----------------|------------------------------------------------------------------------------------------------------------------|
| **[measured]** | produced by a script in this study (section 13), reproducible                                                    |
| **[TI]**       | observed in TI-Nspire CX CAS Student Software 6.3.0.119, run under Wine on a private Xvfb display                |
| **[guide]**    | TI's guidebooks: Student Software (`SS p.N`), CAS Reference Guide 2026 (`RG p.N`), Python Programming (`PY p.N`) |
| **[tns]**      | `tns-format.md` or the decoded document corpus                                                                   |
| **[inferred]** | our reading; verify before relying on it                                                                         |

## Contents

0. [Decisions at a glance](#0-decisions-at-a-glance)
1. [Scope](#1-scope)
2. [CAS fidelity](#2-cas-fidelity)
3. [Engine boundary](#3-engine-boundary)
4. [Math model, rendering and input](#4-math-model-rendering-and-input)
5. [TI-Basic](#5-ti-basic)
6. [Python](#6-python)
7. [Applications](#7-applications)
8. [Architecture](#8-architecture)
9. [Testing](#9-testing)
10. [Staged plan](#10-staged-plan)
11. [Legal and branding](#11-legal-and-branding)
12. [Risks and open questions](#12-risks-and-open-questions)
13. [Evidence](#13-evidence)

## 0. Decisions at a glance

| Topic           | Decision                                                                                                                                                                                                                                                                          | Why (section)                                                                                                                                           |
|-----------------|-----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|---------------------------------------------------------------------------------------------------------------------------------------------------------|
| CAS engine      | Giac 2.0 (distro packages `giac`, `libgiac`; GPL-3) in a **separate process**, used in its TI-89 dialect (`maple_mode(3)`) **behind our own translation layer**. TI text never reaches Giac verbatim and Giac's printed output is never shown.                                    | In the TI dialect, Giac has 1-based indices and TI function names. Its TI parser and printer are TI-89, not Nspire, and they emit non-UTF-8 bytes (2.3) |
| CAS fidelity    | Prototype (one day of work): 36 % of the reference guide's example rows display identically, 52 % give the right value. Estimate once the layer is complete: 70-80 % identical, 90-95 % right value. The rest is TI's own simplifier normal form, which no open engine reproduces | 2.2, 2.6                                                                                                                                                |
| Engine boundary | The app talks to engine child processes through pipes. Phase 1 drives the stock `giac` CLI with a serializer prelude written in Giac's language. Phase 2 (optional) is a small GPL-3 C++ driver linked to libgiac, still a separate process. The MIT app links no GPL code        | 3                                                                                                                                                       |
| TI-Basic        | **Our own interpreter** (Rust). Expressions go to the CAS layer, with a native fast path for concrete numbers, strings and lists. Single-expression `Func`s are also defined in the Giac session so CAS commands can call them                                                    | Giac runs only toy programs (5.1); 1.2-2.4 ms per Giac statement (3.4)                                                                                  |
| Python          | **MicroPython** (MIT): our own build of the unix port, with no `os`/file/socket/ffi and f-strings off, run as a child process. `ti_system`, `ti_draw`, `ti_image` and `time` are host-backed shims. `ti_plotlib` is our own Python on top of `ti_draw`, as TI's is                | 6                                                                                                                                                       |
| Math            | Our own expression tree (`MathNode`), 2D layout and structural editor, drawn with Pango and GSK paths. It has codecs for TI linear text, the r2dtotree `0el` XML and the CAS                                                                                                      | 4                                                                                                                                                       |
| Persistence     | A **lossless** DOM per page widget, with typed views per app. Untouched widgets are written back byte for byte. Layers sit on `nspire-tns` (container, crypto, TIXC); the header key comes from a user-supplied file                                                              | 8.2                                                                                                                                                     |
| Golden tests    | TI's own software on Xvfb is the oracle. Paste inputs into a Calculator page, save, and decode `sp:entr`/`sp:disp`/`sp:full`: machine-readable truth. Proven in this study                                                                                                        | 9                                                                                                                                                       |
| Effort          | 80-100 engineer-weeks for all of it. Milestone 1 (connectivity, document open/preview, Notes, Python, Calculator with CAS) is 28-35                                                                                                                                               | 10                                                                                                                                                      |

## 1. Scope

### 1.1 What "1:1" covers

| Area                                        | Target                                                                               | Notes                                                                                                                                                              |                          |
|---------------------------------------------|--------------------------------------------------------------------------------------|--------------------------------------------------------------------------------------------------------------------------------------------------------------------|--------------------------|
| Documents                                   | 1:1                                                                                  | Up to 30 problems × 50 pages × 4 apps; 8 page layouts; Group/Ungroup; handheld page 320×217, computer page ≥ 640×434; Convert to; Print / PDF `[guide SS p.36-51]` |                          |
| Page Sorter, tabs, tiles, Documents Toolbox | 1:1                                                                                  | `ui-reference.md` §1, §12                                                                                                                                          |                          |
| Handheld / computer preview                 | 1:1                                                                                  | Zoom 100-500 %/Fit in handheld view, Boldness in computer view                                                                                                     |                          |
| Document Settings                           | 1:1                                                                                  | All nine general settings and the Graphs & Geometry settings `[guide SS p.25-28]`; per-document storage in `Document.xml/settings` `[tns]`                         |                          |
| Variables                                   | 1:1                                                                                  | Problem-scoped; store/`:=`/Define; Link To / Unlink; Lock/UnLock; `Ans`; `                                                                                         | ` `[guide SS p.103-116]` |
| Libraries                                   | 1:1                                                                                  | MyLib documents, problem 1, `Define LibPub/LibPriv`, `lib\fn`, Refresh Libraries, `libShortcut` `[guide SS p.425-429]`                                             |                          |
| Calculator                                  | 1:1 behaviour; CAS output "compatible" (section 2)                                   | History, templates, wizards, Catalog, units, Finance Solver, Math Actions                                                                                          |                          |
| Graphs (2D and 3D)                          | 1:1                                                                                  | Section 7                                                                                                                                                          |                          |
| Geometry                                    | 1:1                                                                                  | Section 7                                                                                                                                                          |                          |
| Lists & Spreadsheet                         | 1:1                                                                                  | Including statistics wizards and the function table                                                                                                                |                          |
| Data & Statistics                           | 1:1                                                                                  | Including drag-back into lists                                                                                                                                     |                          |
| Notes                                       | 1:1                                                                                  | Rich text, live math boxes, chem boxes, Q&A/Proof templates, images                                                                                                |                          |
| Vernier DataQuest                           | **offline scope only**                                                               | Manual and calculated columns, data sets, all analysis, replay, Send To. Go! sensors on USB: experimental (7.8)                                                    |                          |
| Widgets                                     | 1:1 insertion; running Lua widgets needs our Lua runtime (7.9)                       |                                                                                                                                                                    |                          |
| Program Editor + TI-Basic                   | 1:1                                                                                  | Including libraries and the CX II error messages `[guide RG p.259-260]`                                                                                            |                          |
| Python editor + shell                       | 1:1 except TI-Innovator hardware (stubbed)                                           | Section 6                                                                                                                                                          |                          |
| Script Editor (Lua)                         | later, with Widgets                                                                  | Not in the user's list, but every widget seen is Lua `[tns §7.11]`                                                                                                 |                          |
| Question pages                              | answer and display only                                                              | Authoring is Teacher Software `[guide SS p.16]`                                                                                                                    |                          |
| Handheld view                               | live mirror of a connected handheld plus our own keypad; not an OS emulator (8.5)    |                                                                                                                                                                    |                          |
| Left out                                    | Test Mode/Press-to-Test, Quick Poll/Navigator, lesson bundles, TI account, telemetry | Same list as `ui-reference.md` §13.3                                                                                                                               |                          |

### 1.2 Limits to hard-code

| Limit                                                  | Value                                            | Source                |
|--------------------------------------------------------|--------------------------------------------------|-----------------------|
| Problems / pages per problem / apps per page / layouts | 30 / 50 / 4 / 8                                  | `[guide SS p.45, 49]` |
| Elements per list                                      | 2500                                             | `[guide SS p.249]`    |
| Function family members                                | 16                                               | `[guide SS p.127]`    |
| Variable name                                          | 16 + 15 characters (`xxx.yyy`), case-insensitive | `[guide SS p.110]`    |
| Library document / object name                         | 16 / 15 characters                               | `[guide SS p.426]`    |
| 3D resolution                                          | 2-200, default 21                                | `[guide SS p.198]`    |

## 2. CAS fidelity

### 2.1 Method

1. **Source of truth.** _TI-Nspire™ CX CAS Reference Guide_, © 2026, 290 pages,
   `https://education.ti.com/download/en/ed-tech/0AF942A4AC0E47ABA20853691FA6712E/21717C07E942465BAB415753181078C7/TI-NspireCAS_Reference_Guide_EN.pdf`.
   A parser over `pdftohtml -xml` output found **472 entries** (expression templates, alphabetical listing,
   symbols, draw commands). Its examples are **images**, not text: there are **652 example screenshots**, which
   hold **1289 history rows** **[measured]**.
2. **Transcription.** The screenshots were transcribed into linear TI text by vision readers, following one written
   notation (`TRANSCRIBE.md`). **Check:** 30 random rows were replayed in TI's own software (section 9).
   - 27 of 30 were identical.
   - Two of the misses depend on an earlier row that was not replayed (`Ans[2]`, an undefined program).
   - In the third, the guide's own `amortTbl` example disagrees with TI 6.3 itself.
   - So every context-free row read correctly **[TI]**.
3. **Three runs** per row, one fresh Giac session per example image, rows in order **[measured]**:
   - **A:** Giac TI mode, with the TI text as typed. Only `@i`/`@e` are mapped.
   - **B:** prototype translator (`ti2giac.py`, ~300 lines, one day of work) into Giac Xcas mode, result mapped back.
   - **C:** the same translator into Giac **TI mode**.
4. **Classes:**
   - _identical_: the display after our TI Float 6 formatter equals TI's.
   - _same value_: Giac proves `expected − actual = 0`, or `expected == actual` holds.
   - _different_.
   - _error_.
   - _untranslatable_: the prototype has no Giac counterpart.

   The "same value" test is heuristic. It has a few false positives where TI returns an expression unevaluated and
   Giac answers.

5. **Excluded:** 151 rows. 56 depend on a TI-Basic program, 49 are transcriptions marked truncated or unclear,
   29 have no result, 16 use random numbers, and 1 is a draw command. That leaves **1138 rows**.

### 2.2 Results

| Run                               | identical  | same value, other form | different  | error     | untranslatable |
|-----------------------------------|------------|------------------------|------------|-----------|----------------|
| A: Giac TI mode, TI text as typed | 16.6 %     | 17.3 %                 | 40.3 %     | 25.7 %    | –              |
| B: translator → Xcas mode         | 28.9 %     | 19.8 %                 | 29.5 %     | 7.8 %     | 14.0 %         |
| **C: translator → TI mode**       | **36.4 %** | **15.7 %**             | **25.9 %** | **8.0 %** | **14.0 %**     |

**Per command (run C), over the 341 entries that have examples:**

| Result                                    | Entries |
|-------------------------------------------|---------|
| 1:1                                       | 53      |
| right value, different form               | 44      |
| partial                                   | 118     |
| fails                                     | 40      |
| no Giac equivalent                        | 38      |
| not testable (program, random, no result) | 48      |

- **No examples at all:** 81 entries, mostly distributions, regressions and tests (`normCdf`, `LinRegMx`, `tTest`,
  `OneVar` …). They need oracle-generated golden data (9.2).
- **Same name in Giac:** 119 of the 326 command names exist under the same name; the rest need mapping or our own
  code **[measured]**.
- **Full lists:** `results/summary.md` names every entry in every class.

Representative differences (TI from the guide or **[TI]**; Giac from run A/C):

| Input                             | TI-Nspire                                                              | Giac                                                                         | Handled by                                           |                  |
|-----------------------------------|------------------------------------------------------------------------|------------------------------------------------------------------------------|------------------------------------------------------|------------------|
| `solve(x^2=2,x)`                  | `x=−√(2) or x=√(2)`                                                    | `(x=(-sqrt(2))) or (x=(sqrt(2)))` (TI mode), `list[-sqrt(2),sqrt(2)]` (Xcas) | formatter                                            |                  |
| `[[1,2][3,4]]`                    | matrix                                                                 | TI mode: `Error: Invalid dimension`                                          | translator                                           |                  |
| `subMat(m,2,1,3,2)`, `mRowAdd(…)` | 1-based                                                                | TI mode 1-based; Xcas mode 0-based or `Invalid dimension`                    | engine dialect                                       |                  |
| `ln(−3)` in Real mode             | `Error: Non-real result` **[TI]**                                      | `i*π+ln(3)`                                                                  | our real-mode rule                                   |                  |
| `cot(1)`                          | `1/(tan(1))` **[TI]**                                                  | `cos(1)/sin(1)`                                                              | formatter rewrite                                    |                  |
| `sign(0)`                         | `±1` **[TI]**                                                          | `0`                                                                          | own rule                                             |                  |
| `x≥3 and x≥4`                     | `x≥4` **[TI]**                                                         | `(x>=3) and (x>=4)`                                                          | own inequality simplifier (hard)                     |                  |
| `factor(x^5+4x^4+5x^3−6x−3,x)`    | `(x−0.964673)*(x+0.611649)*…` (Auto mode factors numerically) **[TI]** | polynomial unchanged                                                         | own rule: numeric factoring                          |                  |
| `charPoly(m,x)`, m 3×3            | `−x^3+5*x^2+7*x−35` (det(A − xI))                                      | `x^3-5*x^2-7*x+35`                                                           | template sign                                        |                  |
| `d(x^3,x,3)                       | x=3`                                                                   | `6`                                                                          | `d(27,3,3)`: Giac substitutes before differentiating | constraint order |
| `cos({0,50,100})` in Gradian mode | `{1,(√(2))/2,0}`                                                       | no gradian mode                                                              | convert at boundary                                  |                  |
| `0h7AC36 xor 0h3D5F` in Hex mode  | `0h79169`                                                              | `0` (boolean xor)                                                            | own bitwise ops                                      |                  |
| `taylor(e^t,t,4)                  | t=√(x)`                                                                | `x^2/24+x^(3/2)/6+x/2+√(x)+1`                                                | ascending order plus `order_size(x)`                 | formatter        |
| `R▶Pθ(3,2)`                       | `tan⁻¹(2/3)`, stored as `tan` U+F005 `(2/3)` **[TI]**                  | `(1-sign(2*i+3))*π/2` (via `arg`)                                            | template                                             |                  |

### 2.3 Which Giac dialect

- **Xcas mode** prints clean UTF-8, but indices are 0-based. `subMat`, `mRowAdd`, `rowAdd`, `mid` and list
  indexing all gave results that differ from TI's **[measured]**.
- **TI mode** (`maple_mode(3)`) is 1-based and knows many TI-89 names (`propFrac`, `tCollect`, `cSolve`, `nSolve`,
  `getNum`, `left/mid/right`, `when`), so it scored best (run C). But it is the **TI-89** dialect:
  - it rejects the Nspire matrix literal `[[1,2][3,4]]`;
  - `i` is a plain variable there;
  - it prints the imaginary unit as byte `0xA1` and degrees as `micro°`, which are not UTF-8;
  - its `Define` echoes a program listing instead of `Done`;
  - user names that collide with Giac builtins break parsing (`col`, 5.1).
- **Rule:** run Giac in TI mode, send it only text our translator generated (comma-separated matrix rows,
  `sqrt(-1)` for i, renamed identifiers), and read results through a **serializer written in Giac's own language**.
  `sommet`/`feuille` recursion emits an S-expression; a working prototype is `scripts/sexp.giac`
  **[measured]**. Our formatter then builds TI's display from that tree.

### 2.4 What the translation layer must handle

Every item below came out of the failing rows. Each is a work item for `nspire-cas`.

**Input side (TI → Giac):**

- **Characters.**
  - `−` U+2212 (negation, distinct from `-`) and the EE character U+F000 `[tns §4.3]`.
  - TI's imaginary-unit and `e` characters.
  - Private Use Area symbols. U+F005 is the superscript `⁻¹` in `tan⁻¹` **[TI]**; build the full table from oracle runs.
  - `→`, `▶`conversions, `≤ ≥ ≠`, `√ ∫ Σ Π`, `°`, `∠`, `@r`/`@g`, `_unit`.
- **Names.**
  - A mapping table of about 330 commands, with argument re-ordering (the distributions differ: TI
    `tCdf(lo,hi,df)`, Giac `student_cdf(df,lo,hi)`).
  - Arity-dependent targets: `log(x)` vs `log(x,b)`.
  - TI's definitions where Giac differs. `mod(a,b)=a−b·floor(a/b)`, while TI `remain` truncates.
    `charPoly` uses det(A − xI). `constructMat` must give the right index base.
- **Identifier hygiene.** Rename user names that are Giac builtins or constants (`e`, `i`, `D`, `col` …), and map
  them back on output. Dotted names (`stat.RegEqn`) need mangling.
- **Literals.** Nspire matrices `[[a,b][c,d]]`, lists, `0b`/`0h` integers, and void elements `_`. Giac has no void;
  TI's statistics skip voids `[guide RG p.253]`.
- **Constraint `|`.**
  - TI evaluates first and then substitutes. Giac substitutes first.
  - TI accepts inequality constraints (`solve(…)|x<0`, `|x≠1`); Giac rejects them. Filter the solutions ourselves.
- **Operators Giac lacks.** `nand`, `nor`, `⇒`, `⇔`; bitwise `and/or/xor/not` on integers (64-bit two's
  complement); `shift`, `rotate`.
- **Modes.** Gradian (convert to radians at the boundary). Degree mode with explicit `@r` (convert). Auto,
  Exact or Approximate (TI rule: Auto stays exact unless a float appears).
- **Statements and definitions.** `Define`, `:=` to functions, `→`, `DelVar`, `Lock`, `CopyVar`. The problem's
  symbol table stays ours; the Giac session is a mirror (3.3).
- **Commands with no Giac counterpart: our own implementation.**
  - **finance:** `tvmN/I/PV/Pmt/FV`, `amortTbl`, `bal`, `ΣInt`, `ΣPrn`, `npv`, `irr`, `mirr`, `eff`, `nom`, `dbd`;
  - **sequences and ODEs:** `seqGen`, `seqn`, `euler`, `rk23`;
  - **conversions:** `▶DMS/DD/Rect/Polar/Cylind/Sphere/Grad/Rad/Base2/10/16/logbase`, `tmpCnv`, `ΔtmpCnv`;
  - **formatting and introspection:** `format`, `getMode/setMode`, `getVarInfo`, `getType`, `getLangInfo`,
    `getLockInfo`, `libShortcut`;
  - **numeric calculus:** `nfMax/nfMin`, `centralDiff`, `nDerivative`, `normalLine`, `dominantTerm`;
  - **lists:** `countIf/sumIf` with `?` predicates, `delVoid/isVoid`, `freqTable▶list`, `frequency`;
  - **statistics:** the roughly 40 statistics commands that write `stat.*` (`OneVar`, `TwoVar`, every regression,
    interval and test, `ANOVA*`) plus `stat.results`/`stat.values`. Most are deterministic numerics best written in Rust, with Giac
    only where symbolic.

**Output side (Giac tree → TI display), the "formatter":**

- **Numbers.**
  - Display digits Float/Float1-12/Fix0-12. Default Float6: `0.333333`, `1.`, `−3.`, `1.24957E−14`.
  - Full precision (14 significant digits) for `sp:full` **[TI]**.
  - Normal/Scientific/Engineering; Hex/Bin base for integer results; Rectangular/Polar complex; vector formats.
- **TI forms.**
  - `x=a or x=b` for solve; lists `{}` vs matrices `[[…][…]]`; `1/(tan(1))`; descending powers.
  - `@i` last (`x−y*@i`); `±1`; no `order_size`.
  - `Done` for definitions; `true`/`false`; `undef`.
- **Errors.** TI's exact messages and codes `[guide RG p.263-272]`, e.g. `Error: Non-real result` **[TI]**.
  Raise "Non-real result" in Real mode whenever the result is complex and the input was not.
- **Unevaluated forms.** TI returns some calls unevaluated (`dominantTerm(…,z,0)`, `taylor(e^(√(x)),x,2,0)`) where
  Giac answers or fails differently. Per-command rules.
- **Simplification differences TI makes on top.** Combining inequalities; numeric factoring in Auto mode; exact
  trigonometric values in degree mode.

### 2.5 Document settings to engine state

`Document.xml/settings` names are from `[tns §5]`. The enumeration values are **[inferred]** except where the
oracle showed `sp:ctxt ang="1" cplx="1" comp="1"` for the defaults Radian / Real / Auto **[TI]**.

| TI setting                              | Element           | Engine side                                                                                                                                        |
|-----------------------------------------|-------------------|----------------------------------------------------------------------------------------------------------------------------------------------------|
| Display Digits                          | `ddig`            | formatter only. Giac evaluates at ≥ 14 digits (`Digits:=14`)                                                                                       |
| Angle Radian/Degree/Gradian             | `angf`            | Giac `angle_radian` 1/0, plus our gradian conversion                                                                                               |
| Exponential Format                      | `expf`            | formatter                                                                                                                                          |
| Real / Rectangular / Polar              | `cplxf`           | Giac `complex_mode`, our non-real check, polar formatting                                                                                          |
| Calculation Mode Auto/Exact/Approximate | `exapp`           | Giac `approx_mode` plus our Auto rule; Ctrl+Enter = approximate this entry                                                                         |
| CAS Mode On/Exact Arithmetic/Off        | `casAndExactMode` | our layer (Off = numeric only)                                                                                                                     |
| Vector Format                           | `vectf`           | formatter                                                                                                                                          |
| Base                                    | `base`            | formatter (integers)                                                                                                                               |
| Unit System SI/Eng-US                   | `unit`            | Giac units work with TI's `_m` syntax: `convert(12_m,_ft)` = `39.3700787402_ft`, `usimplify(1_N*1_m)` = `1.0_J` **[measured]**; display rules ours |

### 2.6 Achievable fidelity (estimate)

- **Untranslatable, 14 %:** almost all fixable. They are deterministic commands we implement ourselves.
- **Errors, 8 %:** mostly syntax and list handling, which are fixable.
- **Different, 26 %:**
  - about half are fixable in the layer: gradian mode, bitwise operations, real-mode errors, constraint order,
    templates, argument orders;
  - the rest are genuinely different CAS strategies: numeric factoring, inequality logic, solver and series
    choices, deSolve forms.
- **Same value, 16 %:** the formatter can turn perhaps half into identical display (term order, `1/(tan(x))`
  forms, parentheses).

**Estimate:** 70-80 % identical and 90-95 % right value on the reference-guide set, after about 6-8 engineer-weeks
on the layer. Arbitrary symbolic input will score lower on display identity, because TI's simplifier normal form is
TI's own. Present the result as "TI-compatible", track per-command status from the golden suite (9.2), and never
claim exact identity for symbolic output.

**Not workable:** using Giac as is. Run A, TI text into Giac's TI mode, gets only 17 % identical, 26 % errors and
non-UTF-8 output. The translation layer and formatter are the product, and Giac is the algebra kernel underneath.

## 3. Engine boundary

### 3.1 Processes

```
GTK main thread ──async channels──► engine supervisor (one per open problem, thread)
                                        │  pipes, framed requests
                                        ├──► giac (child process, TI mode + serializer prelude)
                                        └──► (python runs) nspire-python (child, our MicroPython build)
```

**GPL boundary.**

- Giac is GPL-3. We invoke it as a separate executable over pipes and never link it. This is aggregation: Nspire
  Desktop stays MIT and depends on the distro's `giac` package (Void: `giac-2.0.0.21`).
- If we ship a bundle that includes the Giac binary (Flatpak/AppImage), that bundle must carry the GPL source offer.
- A future C++ driver linked to libgiac (3.4) would be GPL-3. It would live in its own directory with its own
  `LICENSE` and still run as a separate process.
- The boundary is **workable**: TI's CAS model is request/response anyway.

**MicroPython** is MIT and could be linked. It runs as a process anyway, for isolation against endless loops,
memory blow-ups and crashes, and for the sandbox build (section 6).

### 3.2 Protocol

**Requests:**

- `Eval { id, code, settings }`
- `Define { name, params, body }`
- `Purge { name }`
- `Reset`

**Responses:**

- `{ id, ok: Tree }`, or `{ id, error: { code, message } }`
- `Tree` is the S-expression from the serializer: operator, children, atoms, strings, numbers with exactness.

**Over the stock CLI:**

- Each statement is followed by a sentinel string literal, and the supervisor reads lines up to the echo of the
  sentinel.
- The prompt lines (`N>> `) and `// …` diagnostics are dropped.
- This framing held for 600 round trips in one session **[measured]**.

**Cancellation (TI's Break):** SIGINT **kills** the `giac` CLI **[measured]**. So Break means: kill the child,
restart it (86 ms **[measured]**), and replay the problem's definitions from our symbol table.

**Timeouts:** the same restart path, with a per-evaluation timeout the user can change.

### 3.3 State and variables

- **One Giac process per problem.** Problems are variable scopes `[tns §6.1]`, so a process per problem
  reproduces TI's isolation exactly.
  - Started lazily; stopped after idle time; restarted on crash.
- **Authoritative state is our symbol table** (the document's `sym`).
  - The engine session is a cache, rebuilt by replaying definitions.
  - Library objects (MyLib problem 1, `LibPub` flag `0x10000`, `LibPriv` `0x30000` `[tns §6.2]`) are defined in
    every session under mangled names (`lib\fn` → `lib__fn`), with LibPriv hidden from the Catalog.

### 3.4 Latency

- **Measured:** 2.4 ms per round trip through the CLI; 1.2 ms per statement in a batch; 86 ms start-up.
- **Enough for:** Calculator, Notes, and spreadsheet recalculation.
- **Not enough for:** TI-Basic loops that call the CAS on every iteration, or for plotting. Hence:
  - the TI-Basic fast path (5.3);
  - a native numeric evaluator for plotting, compiled from `MathNode` (7.3).
- **If profiling shows the CLI overhead matters:** write a ~300-line C++ driver (`engines/giac-driver`, GPL-3) that
  calls `giac::eval` directly and handles SIGINT through Giac's interrupt flag. Expected to be much faster, but
  **unmeasured** (`giac-devel` headers are not installed here).

## 4. Math model, rendering and input

### 4.1 One tree, four codecs

`MathNode`, in crate `nspire-math`:

- atoms: number with exactness, identifier, string, operator symbol, unit, PUA symbol;
- `Row` of nodes;
- every TI template: Fraction, Power, Sqrt, NthRoot, `e` exponent, Log base, Abs, Paren(kind), Matrix(r×c), List,
  Piecewise(n), System(n), Sum, Product, Derivative (1st, 2nd, nth), Integral (definite/indefinite), Limit, DMS.

The guide lists 24 templates `[guide RG p.1-7]` **[measured]**. These are the codecs:

| Codec                          | Used by                                                                         | Notes                                                                                                                                                                             |
|--------------------------------|---------------------------------------------------------------------------------|-----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| TI linear text ↔ `MathNode`    | `sym` values, `sp:entr`/`sp:disp`, `tb:formula`, `pe:laststoredexpr`, clipboard | Parser with TI's 18 precedence levels `[guide RG p.257-258]`. `a(b+c)` is a call, not a product `[guide RG p.258]`                                                                |
| r2dtotree `0el` ↔ `MathNode`   | Notes math boxes, `sp:intr`/`sp:auth`, `pe:editor`, Question                    | Structural nodes carry their own linear punctuation, so `itertext()` of a `0el` is valid linear text. `0paren data` = nesting depth, bit 31 on the closing bracket `[tns corpus]` |
| `MathNode` → Giac input        | CAS calls                                                                       | Through the translation tables (2.4)                                                                                                                                              |
| Giac S-expression → `MathNode` | results                                                                         | Then the formatter (2.4)                                                                                                                                                          |

### 4.2 Rendering

- **Our own box layout.** Baseline and axis, superscript shift, fraction bar, radical path, stretchy brackets and
  braces drawn as paths (TI draws its brackets as tall curves), matrix grid, big operators.
- **Implementation:** a GTK 4 widget subclass that overrides `snapshot()`, using `pango::Layout` for text runs and
  `gsk::PathBuilder` for strokes. No OpenType MATH table is needed: TI's layout is a small fixed set.
- **Fonts:** a free serif with italics for variables, e.g. DejaVu Serif, STIX Two or Noto Serif. Never TI's fonts.
- **Display rules seen in TI's output** **[TI]**: multiplication as `·`, negation as a raised `⁻`, variables in
  italic, `Done` in italic, results right-aligned or wrapped to the next line.
- **Alternatives rejected:**
  - WebKitGTK with MathJax/KaTeX: render-only, a heavy non-native dependency, no TI-style structural editing.
  - MicroTeX/cLaTeXMath: render-only C++ that takes LaTeX input.

Editing needs a structural editor in any case; rendering is the small part.

### 4.3 Input (structural editor)

**Caret and selection** live in tree coordinates. **Keys follow TI** `[guide SS p.84-88, 98]`:

- `^` opens an exponent and `/` makes a fraction from the preceding operand;
- Right or Tab leaves a template field; arrows move into limits (▲ from an integrand goes to the upper limit);
- `(` inserts a grey temporary close bracket;
- Alt+Enter adds a matrix row and Shift+Enter a column;
- Ctrl+Enter approximates.

**Paste of linear text** parses it into 2D, as TI does: the oracle run pasted linear text, and TI showed 2D.

**Utilities pane:** Math Templates, Symbols, Catalog (our own one-line descriptions plus syntax signatures),
Math Operators, Unit Conversions, Libraries.

## 5. TI-Basic

### 5.1 Can Giac run Nspire programs?

Representative programs ran in Giac's TI mode (`tibasic/t1.txt`, output `t1.out`) **[measured]**:

| Construct                                             | Result in Giac                                                      |
|-------------------------------------------------------|---------------------------------------------------------------------|
| `Func`/`Local`/`For`/`Return` (factorial)             | works                                                               |
| `Loop`/`Exit`                                         | works (rewritten to repeat/until)                                   |
| `Lbl`/`Goto`, `Cycle`                                 | works                                                               |
| strings, `&`, `mid`, `expr`, `string`, list `augment` | works                                                               |
| `If`/`ElseIf`/`Else`                                  | wrong: a stray `1` printed                                          |
| a function named `col` with `While`/`≠`/nested `If`   | **not defined**: `col` is a Giac builtin, syntax error              |
| Nspire matrix literal in a program                    | `Error: Invalid dimension`                                          |
| `Stop`                                                | ignored: execution continued                                        |
| `Wait`, `DispAt`                                      | parsed as variables, no effect                                      |
| `Request`, `Text`, `getKey()`                         | parsed, no UI semantics                                             |
| `Disp`                                                | wrong format: `list[1,2]`, `i=,4`, `s:9` (prints the variable name) |
| `Try`/`Else`                                          | parses; error semantics differ (no `errCode`)                       |

**Conclusion:** Giac runs simple TI-89-style programs, not Nspire programs. We write our own interpreter.

### 5.2 Interpreter

- **Parser.** Lines separated by CR + `:` inside `sym` `[tns §6.2]`; `:` also chains statements.
  - Blocks: `Prgm/EndPrgm`, `Func/EndFunc`, `If/Then/ElseIf/Else/EndIf` and single-line `If`, `For/EndFor`,
    `While/EndWhile`, `Loop/EndLoop`, `Try/Else/EndTry`.
  - Statements: `Local`, `Return`, `Exit`, `Cycle`, `Stop`, `Lbl/Goto`, `ClrErr`, `PassErr`, `Define [LibPub|LibPriv]`,
    `DelVar`, `Lock/unLock`, `CopyVar`, `ClearAZ`, `SortA/SortD`, `Fill`, `©` comments.
  - I/O: `Disp`, `DispAt`, `Text`, `Request`, `RequestStr`, `Wait`, `getKey()`.
  - Draw commands: `Clear`, `DrawArc/Circle/Line/Poly/Rect/Text`, `Fill*`, `PlotXY`, `SetColor`, `SetPen`,
    `SetWindow`, `UseBuffer`, `PaintBuffer`, `getPlatform` `[guide RG p.238-252]`.
  - Hardware: `Send/Get/GetStr`, `RefreshProbeVars` (stubs).
- **Scopes.**
  - Program and function locals.
  - Globals are the problem's symbol table.
  - `lib\name` resolves through the library index.
  - Name rules as in `[guide SS p.110-111]`.
- **Values.** Exact integers and rationals (bignum), floats with TI's 14-digit precision, strings, lists, matrices,
  symbolic expressions (as `MathNode`), and functions/programs.
- **I/O.**
  - `Disp` lines go into the Calculator history as TI shows them.
  - `Request`/`RequestStr`/`Text` are modal GTK dialogs; `Wait` is a timer.
  - `getKey()` reads the page's key queue.
  - Draw commands go to a page canvas of 318×212.
  - Esc/F12 breaks a running program.
- **Errors.** TI's catalogue with codes `[guide RG p.263-272]`, the CX II messages (`Expected EndIf but found a
different end statement`, `Missing If..Then`, … `[guide RG p.259-260]`), and `errCode` in `Try … Else`.

### 5.3 How expressions are evaluated

1. **Fast path (native).** Operands are concrete numbers, strings, lists or matrices of those, and the operation is
   in the native set: arithmetic, comparisons, integer and string functions, list operations, `rand` family.
   Most loop bodies take this path.
2. **Otherwise the CAS:** symbolic operands, or any CAS command.
3. **`Func` objects inside CAS calls** (e.g. `solve(f(x)=0,x)`):
   - a single-expression `Func` is defined in the Giac session;
   - a multi-statement `Func` is transpiled to a Giac TI-mode function. This is possible because a TI `Func`
     cannot change global variables **[inferred]**; verify on the oracle.
   - `Prgm`s always run in our interpreter.

### 5.4 Program Editor

- **Editor:** text with inline 2D templates, as `pe:editor` stores an r2dtotree `[tns §7.4]`, plus CX II
  auto-indent rules `[guide RG p.259]`.
- **Check Syntax & Store** (Ctrl+B) writes `pe:laststoredexpr` and the `sym` entry; a dirty marker stays until then.
- **Menu actions:** View (read-only), Import from another problem or library, Change Library Access.
- **Other keys:** Find/Replace (Ctrl+F/H); Ctrl+R stores the program and pastes its name into the Calculator.

## 6. Python

### 6.1 What TI ships

- **Base:** TI's Python is MicroPython adapted by TI `[guide PY p.1]`.
- **Modules:** `math`, `random`, `cmath`, `time`, plus `ti_plotlib`, `ti_hub`, `ti_rover`, `ti_system`, `ti_draw`,
  `ti_image` `[guide PY p.1]`.
- **MicroPython generation.** TI's own modules are compiled `.mpy` files with header `4d 04 03 1f`, i.e. `.mpy`
  version 4 **[measured]**. That is the MicroPython 1.11/1.12 generation **[inferred]**, which has no f-strings.
  MicroPython 1.28 (installed) uses `.mpy` v6. It cannot load TI's modules, and we may not ship them anyway.
- **`ti_plotlib` is pure Python on top of `ti_draw`.** The strings in TI's compiled `ti_plotlib.mpy` show it imports
  `ti_draw`, `ti_system`, `time` and `math` **[measured]**. So only `ti_system`, `ti_draw` and `ti_image` need
  host support; `ti_plotlib` is our own clean-room Python following the documented API `[guide PY p.21-22]`.

### 6.2 Runtime

**Prototype** (`py/`), with stock MicroPython 1.28 **[measured]**:

- `ti_system` and `ti_draw` shims, plus a host channel:
  - messages are `repr` tuples on stdout, prefixed by 0x1E;
  - replies come as one line on stdin.
- `recall_value`/`store_value` made a round trip to a host-side variable table, and draw operations reached the host.
- `input()` was answered from the host.

**Two gaps against TI.**

- **Security.** `import os; os.system` works in the stock build, so a `.tns` someone sends you could run commands.
- **Compatibility.** f-strings work in 1.28 but not on TI **[inferred]**.

**Our runtime: `nspire-python`, a MicroPython build** (vendored source, MIT):

- **Build configuration:** unix port; no `os`/`io` file access, `socket`, `select`, `ffi`, `termios` or `_thread`;
  `MICROPY_PY_FSTRINGS=0`; double-precision floats.
- **Limits:** heap cap and recursion limit, plus rlimits on the process.
- **The host channel is a separate pipe (fd 3, JSON lines)**, not stdout, so `print` can never forge a message.
  - A boot module replaces `input()` with a message carrying the prompt, so the Shell knows Python is waiting.
- **Shell:** a persistent globals dict fed by the host. TI's shell print hook `__repl_print__` appears in TI's
  `.mpy` strings **[measured]**.
  - "Run" starts a fresh interpreter and executes the program in the Shell, as TI does (Ctrl+R in the guide's
    shortcut table, key assignment **[inferred]** from its layout `[guide SS p.7-10]`).
  - The Variables menu lists the last run's globals `[guide PY p.45]`.
- **Modules:**

  | Module                    | Implementation                                                                                                                                                                                                                         |
  |---------------------------|----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
  | `ti_system`               | `recall_value`, `store_value`, `recall_list`, `store_list`, `eval_function` map to the problem's symbol table and CAS. `get_key` (with wait), `get_mouse`, `get_platform()` = `"dt"`, `clear_history`, `get_time_ms` `[guide PY p.40]` |
  | `ti_draw`                 | Draw ops on a 318×212 canvas (`get_screen_dim`), top-left origin, `set_window`, `use_buffer`/`paint_buffer` `[guide PY p.41-42]`. The host renders into a Cairo image surface at handheld resolution and scales it                     |
  | `ti_image`                | `new_image`, `load_image` (the document's BMP images, RGB565 `[tns §7.12]`), `copy_image`, pixel access, `show_image` `[guide PY p.43-44]`                                                                                             |
  | `time`                    | MicroPython's own, plus TI's `clock`, `localtime` from 2000-01-01, `ticks_*` `[guide PY p.39]`                                                                                                                                         |
  | `ti_hub`, `ti_rover`      | Same API; every call raises a clear "TI-Innovator™ Hub not connected" error                                                                                                                                                            |
  | `math`, `random`, `cmath` | MicroPython's own; numeric results may differ from TI's in the last digits (TI says the same for its Calculator `[guide PY p.1]`)                                                                                                      |

- **Editor:**
  - GtkSourceView 5 (LGPL, dynamically linked) for highlighting.
  - TI's menus (Actions, Run, Tools, Edit, Built-ins, Math, Random, TI PlotLib, …, Variables `[guide PY p.10-45]`).
  - New-program types ("Plotting (x,y) & Text", "Data Sharing", "Geometry Graphics", "Image Processing", "Hub
    Project") with their imports.
  - _Install as Python Module_ saves the program as a document in PyLib `[tns §7.3]`.
  - Storage: `py:name` plus a `.py` attachment, `.pyt` for unsaved edits, `py:dirf` `[tns §7.3]`.

## 7. Applications

### 7.1 Summary

Difficulty: S < 2 weeks, M 2-5, L 5-10, XL > 10 engineer-weeks, including tests.

| App                 | Functional scope `[guide]`                                                                                                                                     | TNS XML status `[tns]` and corpus                                                                                                                                                                                                                                                          | Rendering                                     | Difficulty                   |
|---------------------|----------------------------------------------------------------------------------------------------------------------------------------------------------------|--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|-----------------------------------------------|------------------------------|
| Calculator          | Entry line and history, templates, wizards, Catalog, units, Define, Finance Solver, Math Actions (SS p.81-102)                                                 | Fully known: `sp:erow` with `entr`/`exct`/`rslt{disp,full,warn}`/`ctxt`/`intr`; `auth` is the entry line. `full` is absent for `Done`; errors are stored as `"Error: …"` in `disp` **[TI]**                                                                                                | `MathNode` widget rows                        | M (app) + XL (CAS layer, §2) |
| Notes               | Rich text, live math boxes, chem boxes, Q&A/Proof templates, comments, shapes, images (SS p.345-366)                                                           | Known: r2dtotree in `np:fmtxt`; math box `mbox` + `0el`. **Unknown:** how an _evaluated_ box stores its result (every corpus `out` is `<err>0</err>`)                                                                                                                                      | Text layout with Pango, embedded math widgets | M-L                          |
| Graphs              | Function/parametric/polar/scatter/sequence/relation/conic/diff-eq, Analyze Graph, Trace, Window/Zoom, Table, attributes, sliders, animation, 3D (SS p.117-203) | Partly decoded: `gg:fig/objs` is a Cabri-like dependency graph (`id`, `par`, constructor, fields), `axes_system` gives the window and coordinate mapping. Many classes are unseen (circles, polygons, conics, parametric/polar/sequence, sliders, 3D plots); colour byte order unconfirmed | Native sampler + Cairo/GSK on a canvas        | XL                           |
| Geometry            | Points/lines, shapes, measurement, construction, transformation, trace, Calculate, MathDraw (SS p.204-247)                                                     | Same `gg:` model, `mode` 2; measurements = fig distance / `geos` in unit `geou` (checked)                                                                                                                                                                                                  | Shared canvas with Graphs                     | L-XL                         |
| Lists & Spreadsheet | Cells, refs, column formulas, list binding, Generate Sequence, data capture, statistics wizards, function table, quick graph (SS p.248-297)                    | Mostly known: 26 `tb:column`s, `globalName` ↔ `sym` list, cell `formula`/`data`, `functiontable`. **Unknown:** `color` blobs                                                                                                                                                               | Virtual-scrolling grid widget                 | L                            |
| Data & Statistics   | 9 plot types, plot properties, movable line, regressions, residuals, Plot Value/Function, shading, drag-back into lists (SS p.298-344)                         | Partly: `DG_GRAPH`/`DG_PLOT`/`DG_AXIS` names are self-describing. Only scatter and empty plots are in the corpus                                                                                                                                                                           | Canvas                                        | L                            |
| Vernier DataQuest   | Offline: manual and calculated columns, data sets, analysis, replay, Send To (SS p.367-421)                                                                    | `vst` app with `run1.time` lists in `sym` (`f=0x40000`); otherwise **not decoded**, no decoded sample                                                                                                                                                                                      | Meter/graph/table views                       | L (offline)                  |
| Widgets             | Insert the first page of a MyWidgets document (SS p.422-424)                                                                                                   | Ordinary document; the Stopwatch is a `TI.ScriptApp` Lua page                                                                                                                                                                                                                              | Needs the Lua runtime                         | S (insert) + XL (Lua API)    |
| Program Editor      | §5                                                                                                                                                             | Known: `pe:data`, `pe:laststoredexpr`, `pe:editor` r2dtotree with `readonly` frame                                                                                                                                                                                                         | Code editor with 2D templates                 | L (with interpreter)         |
| Python              | §6                                                                                                                                                             | Known `[tns §7.3]`                                                                                                                                                                                                                                                                         | GtkSourceView + shell + canvas                | M-L                          |
| Question            | Answering only (SS p.77-80)                                                                                                                                    | Known: `qn:ques`, answer variables named from the page GUID, hidden in `sym` (`f=256`). Hide `crct`/`rstr`/`rsft`/`np:fmqata` by default                                                                                                                                                   | Form widgets                                  | M                            |

**Rules for every app's XML.**

- No element mixes text and children, so an ordered DOM is lossless.
- Text must stay byte-exact: trailing spaces in `par` and `visibility`, U+2212 in numbers, DataGrapher floats
  like `1.000000000000000E+00000`.
- `mFlags`/`value` order differs per app.
- Many values are **cached results** (`tb:data`, `sym` lists, `stat.*`, D&S `TextLine1`, G&G `num`/`chrs`). On
  save, recompute them with the engine. Whether a handheld recomputes stale caches itself is untested; it is the
  key hardware question for edited documents.

### 7.2 Calculator

See section 2 for the engine. App specifics:

- `Ans` is per Calculator instance.
- History entries cannot be edited. ▲/▼ select an entry, input, result or sub-selection; Enter copies the
  selection; Del removes a pair.
- `:` chains statements.
- Defined names show in bold.
- The units assistant and the Finance Solver writing `tvm.*` `[guide SS p.81-102]`.

### 7.3 Graphs

- **Plotting.** A native evaluator compiled from `MathNode` (a stack machine over f64, complex where needed), with
  CAS fallback only for symbolic pieces.
- **Algorithms:**
  - adaptive sampling with discontinuity detection;
  - implicit relations by marching squares on an adaptive grid;
  - inequality shading;
  - ODE fields and solutions (Euler, RK, as `[guide SS p.139-142]`);
  - conic recognition and analysis;
  - Analyze tools (zero, min/max, intersection, inflection, dy/dx, integral, bounded area);
  - 3D surfaces as a mesh with a simple software rasterizer or GSK triangles.
- **Behaviour to copy:** direct manipulation of lines, parabolas and sinusoids rewrites the equation; families
  up to 16 members (`f1_1…`); automatic sliders for undefined parameters `[guide SS p.111-127]`.

### 7.4 Geometry

- **Kernel:** a dependency DAG with branch continuity for intersections, so the right root follows a drag.
- **Tools:** loci, measurements stored to and linked from variables, transformations with numeric parameters.
- **MathDraw** gesture recognition is optional and last.
- **Shared canvas:** analytic objects (Graphs) and plane objects (Geometry, in cm) share one canvas `[guide SS
p.156-157]`.

### 7.5 Lists & Spreadsheet

- **One dependency graph** holds cell formulas, column formulas, list variables, captured variables and the
  statistics wizard outputs (two linked columns plus `stat.*`).
- **Behaviour:** voids show as `_`; 2500 elements per list; references adjust on insert, delete and move; paste
  from spreadsheets up to 26 × 2500 `[guide SS p.248-272]`.

### 7.6 Data & Statistics

- **Plots:** case plot, dot, box, histogram, normal probability, scatter, XY line, dot chart, bar, pie.
- **Drag-back:** dragging points or bins writes back into the source lists, constrained by formulas.
- **Live overlays:** movable line `m1(x)`, regressions stored as the next free `fN`, residuals, Plot Value/Function,
  normal PDF, shading.

### 7.7 Notes

- **Text:** rich text with per-character formatting runs (the `formatManager` entries `[tns §7.1]`).
- **Math boxes:** live, re-evaluated when variables change unless deactivated. Box attributes: input/output
  visibility, digits, angle, separator, warnings.
- **Chem box:** auto-capitalises, subscripts and arrows; no evaluation.
- **Restrictions:** Notes cannot edit programs or run `Disp`/`Request` `[guide SS p.361]`.

### 7.8 Vernier DataQuest: honest scope

**Live data collection needs Vernier sensors** (USB, Lab Cradle, Go Direct over Bluetooth). There is no simulation
mode and no file import in TI's software `[guide SS p.367-421]`. This app reads the Go! sensors on USB, and simulated
ones for tests (experimental).

**We build** the offline workspace:

- opening and editing existing DataQuest pages (data sets come from the `runN.*` lists in `sym`);
- manual columns with generated values and list linking; calculated columns;
- data sets (store, overlay, rename, delete);
- Meter (shows the last value), Graph and Table views;
- Analyze: integral, tangent, interpolate, statistics, 11 curve fits, model, draw prediction;
- strike/restore; Replay; Send To Graphs / Lists & Spreadsheet / Data & Statistics.

**Live collection** is the crate `nspire-sensor`: Go!Temp, Go!Link and Go!Motion through the kernel's `hidraw` nodes,
with the protocol Vernier publishes in its GoIO SDK (BSD licence). `usbhid` holds these devices, so `nusb` would have to
take them away from it. The app opens a node only after sysfs says that it is Vernier's. Events, triggers and
calibration are done in the app, not in the device: a trigger looks at each reading as it comes.

**We do not build** photogate timing and drop counting, which need a digital sensor on a Lab Cradle, nor Go Direct.

**The `vst` XML is not decoded:** generate samples with the TI oracle (9.3) before building the save path.

### 7.9 Widgets and Lua

- **Insertion** copies page 1 of a document in MyWidgets.
- **TI's widgets are Lua.** Running them needs:
  - a Lua runtime: `mlua` with vendored Lua, MIT;
  - TI's Lua API (`platform`, `gc` drawing, events, `timer`, `image`, `var`, `D2Editor`, `cursor`, `toolpalette`,
    `math.eval`), as TI's scripting documentation names it.
- **Storage:** Luna's minimal page form for writing `[tns §7.5]`. Protected scripts (`sc:cry` ≠ 0) are refused.
- **Script Editor (built):** Insert ▸ Script Editor ▸ Insert Script and Edit Script open a window with TI's menu
  bar, toolbar, breakpoints and tool panels; Set Script stores the text and Set Script Title the `TITLE` entry.

#### 7.9.1 Lua runner

The runner follows `nspire-python`: the crate `nspire-lua` has a host binary, `nspire-lua-host`, that runs one
script in a child process. The app talks to it in tab-separated lines on stdin and stdout (`protocol.rs`). TI's API
is Lua code (`prelude.lua`) over three calls of the host: `emit` tells the app something, `ask` waits for its answer,
`op` records a drawing call. [ui-reference 12.31](ui-reference.md) lists what of the API there is.

- **Runtime:** `mlua` with features `lua51` and `vendored` (TI's scripts are Lua 5.1). `mlua` and the vendored
  Lua sources are MIT; nothing GPL is linked. `cargo deny check bans licenses sources` passes.
- **Confinement:** the `nspire-python` sandbox, copied into `sandbox.rs`: empty environment, Landlock with no
  file-system access beyond the system libraries and no TCP, and `rlimit` caps on address space (Lua heap
  64 MiB plus 256 MiB), open files, processes and file writes. The Lua state opens only `base` (without
  `dofile`, `loadfile`, `module`), `string` (without `dump`), `table` and `math`; no `io`, `os` or `debug`.
  `require` knows only the modules of TI's API, not files. `load` and `loadstring` take text only.
- **Physics:** `require 'physics'` is the crate `nspire-physics`, a port of Chipmunk 5.3.4 to safe Rust with the same
  order of arithmetic. Its tests compare 18 scenes with numbers of the original. `physics.rs` binds it. Bodies, shapes
  and grids count towards 32 MiB for a script, and long work looks at the script's 5 s. The Lua values that belong to an
  object are its user values, so Lua's collector frees a scene that nobody uses. A step with 100 balls takes 0.1 ms.
- **Threads:** each page has a worker thread that waits for the host and draws the frames. The GTK thread takes results
  below input and drawing, and for a quarter of its time at most. It never waits for a script.
- **Break and time:** a count hook every 10 000 instructions ends a request after 5 s with an error. A script
  stuck in one C call does not reach the hook, so the app kills the host when a request takes 6 s. Time that the script
  waits for the app, or stands at a breakpoint, does not count.
- **Values:** `var` and `math` pass TI linear text, never paths or code. The app takes numbers, strings, lists and
  matrices of these, 256 KiB a value and 4 MiB a problem.
- **Drawing:** `on.paint(gc)` records `gc` calls in the host; the app replays them with cairo in device pixels.
  Text is measured by the app (`ask measure`), so its size and its picture agree. Frames follow each other after 16 ms
  at least, and after four times what the last one took.
- **Limits for one request:** 5000 drawing calls and 512 KiB of them, 2000 other calls and 1 MiB, 16 MiB of new images,
  256 KiB of prints. A page has 200 text editors at most, 200 monitored variables, 16 million pixels of images, and 64
  events that wait. An error shows 1000 characters, the name of a tool box or menu item 50. Pointer
  moves, timer ticks and repaints that wait are merged. The text fields of a page show 32 768 characters together.
- **Clipboard:** only the script on the active page reaches it, with 65 536 characters at most. It may hold a secret,
  and a script can store what it reads in the document.
- **CAS:** one `math.eval` takes 10 s at most. Then the app breaks it, because the whole problem uses the engine.
- **Debugger:** `ev debug LINE…` sets breakpoints. At one the host asks `pause` with the line, the callers and the
  globals, and goes on when the answer says `run`, `into` or `over`.

## 8. Architecture

### 8.1 Crates

Turn `nspire-desktop` into a Cargo workspace. `nspire` and `nspire-tns` stay in the driver repository and are path
dependencies.

| Crate                  | Role                                                                                                                                                                                                                   | Depends on                     |
|------------------------|------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|--------------------------------|
| `nspire-doc`           | **Document model:** Document/Problem/Page/Pane, a lossless ordered XML DOM per widget, typed app views, `sym` symbol table, settings, the undo journal, load/save, r2dtotree codec, BMP (RGB565) images, library index | `nspire-tns`, `nspire-math`    |
| `nspire-math`          | `MathNode`, TI linear parser/printer, r2dtotree ↔ `MathNode`, TI display formatter, PUA table, units list, native numeric evaluator                                                                                    | —                              |
| `nspire-cas`           | `Cas` trait; Giac backend (supervisor, framing, serializer prelude, translation tables); fast path; our own commands (finance, statistics with `stat.*`, bitwise, conversions, void handling); error catalogue         | `nspire-math`                  |
| `nspire-basic`         | TI-Basic lexer, parser, interpreter, syntax check, error messages, draw-command canvas model                                                                                                                           | `nspire-cas`, `nspire-math`    |
| `nspire-python`        | MicroPython runner and host protocol; `python/` holds our `ti_*` modules; build of the MicroPython variant                                                                                                             | —                              |
| `nspire-plot`          | Function sampling, implicit relations, shading, ODE solvers, numeric analysis, 3D mesh                                                                                                                                 | `nspire-math`                  |
| `nspire-geo`           | Geometry kernel (dependency DAG, constructions, measurements, transformations, loci)                                                                                                                                   | `nspire-math`                  |
| `nspire-physics`       | Rigid bodies for Lua scripts: a port of Chipmunk 5.3.4                                                                                                                                                                 | —                              |
| `nspire-lua` (M3)      | Lua runtime and TI Lua API subset                                                                                                                                                                                      | `nspire-doc`, `nspire-physics` |
| `nspire-desktop` (bin) | GTK 4 + libadwaita UI: frame, connectivity workspace, document workspace, one view module per app, utilities pane, keypad, screen capture, handheld view                                                               | all                            |

**Needed from `nspire-tns`** (in progress; read its API, `crates/nspire-tns/src/lib.rs`):

- **Raw access.** Today it offers a preview model (`Document`, `PageContent`) and writers for Python, Notes and Lua.
  The editor also needs raw, lossless access:
  - a container read that returns entries (name, method, bytes);
  - a header key passed by the caller;
  - TIXC encode/decode;
  - a container write from entries.
- **Key handling.** The crate currently compiles TI's header key in (`crypto.rs`). The project rule is a key from a
  **user-supplied file**. This needs the crate owner's decision before release.
- **Documents we wrote** use Luna's fixed header `[tns §3.6]`. Their keys are known, so they open without the user's
  key file; TI-written documents need it.
- **Protected documents** are refused (`Error::Protected`).

### 8.2 Document model and saving

- **Load:**
  - entries → `Document.xml` settings plus one ordered DOM per `ProblemN.xml`;
  - `sym` → typed variables (linear text parsed lazily);
  - each `wdgt` → an `AppState` (typed view) that keeps its DOM node and its original XML text.
- **Save:**
  - widgets that were not edited are written from their original XML text, byte for byte;
  - edited widgets are regenerated from the typed view, merged into the DOM so unknown elements survive;
  - caches are refreshed by the engine;
  - TIXC uses the safe writer subset `[tns §4.5]`.
- **Version stamp:** keep the stamp of a TI document. For new documents use the version TI writes for the same
  content (`0601` desktop pages, `0901` Python) **[inferred]**; this is on the hardware test list.
- **Undo/redo:**
  - an `Edit` enum per app with apply/revert;
  - transactions group the edits of one user action;
  - a per-document journal; Lock clears the history, as TI does `[guide SS p.114]`.
- **Reactivity:**
  - a problem-scoped graph from variables to dependents (graph objects, cells, math boxes, plots, sliders, links);
  - recompute on the engine thread; apply on the main thread, coalesced per frame.

### 8.3 Threads

| Thread                                 | Owns                                                                                             |
|----------------------------------------|--------------------------------------------------------------------------------------------------|
| GTK main thread                        | UI state, applies results                                                                        |
| One engine supervisor per open problem | the Giac child; the request queue is an `async-channel` received with `glib::spawn_future_local` |
| Python runner (per run)                | the MicroPython child; draw ops batched to the UI at frame rate                                  |
| TI-Basic runner (per run)              | interpreter; blocks on dialogs through a channel to the UI                                       |
| Plot workers                           | sampling (rayon or a small pool)                                                                 |
| Connectivity                           | `nspired::Client` when the daemon runs, else a USB thread with the `nspire` crate                |

### 8.4 Connectivity workspace

- **Build exactly as specified in `ui-reference.md`.** It shares the frame (menu bar, toolbar, Documents Toolbox
  with five tabs, status bar) with the document workspace.
- **Shortcut change once the page editor lands:** Ctrl+J goes back to TI's _Capture Page_, and _Capture Selected
  Handheld_ moves to Ctrl+G (`ui-reference.md` §13.1).
- **Content Explorer** opens `.tns` documents in tabs and sends documents we saved to the handheld.

### 8.5 Handheld view ("emulator")

- **Not an OS emulator.** Running TI's OS needs TI's firmware images (copyright) and an emulator such as Firebird
  (GPL-3, needs ROM dumps). Out of scope.
- **What we build instead:**
  - **Handheld preview:** our own page rendering at 320×217 inside a handheld frame we draw ourselves. The
    on-screen keypad (our own artwork, no TI faceplate) is built: Documents Toolbox ▸ Keypad drives the document
    as TI's Keypad tab does (2026-12-05, ui-reference 12.4).
  - **Live handheld view:** mirrors a connected handheld through repeated screenshots plus the key-press service
    (driver `protocol.md` §11).

## 9. Testing

### 9.1 Layers

| Layer     | Tests                                                                                                                                                                                                                                                                         |
|-----------|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| Codecs    | Property tests: linear ↔ `MathNode` round trip; r2dtotree ↔ `MathNode` on every math box in the corpus; formatter tables                                                                                                                                                      |
| CAS layer | **Golden suite**: the 1289 reference-guide rows (`results/matrix.json`) plus oracle-generated sets. Per-command status (identical / same value / differs / error) tracked as metrics, and CI fails on regressions. Record the Giac version, since distro updates move outputs |
| TI-Basic  | Guide examples, `Programmingtools.tns` programs, the user's handheld documents; output compared with the oracle                                                                                                                                                               |
| Python    | Shim unit tests against the documented API. Programs from _Getting Started Python_ with expected shell output (the TI shell is not saved in the `.tns`, so capture the oracle by clipboard copy or screenshot)                                                                |
| TNS       | Load → save unchanged → identical XML per entry for the 20-document corpus and every oracle document. Load → edit → save → opens in TI's software on Xvfb (watch for its error dialog titles) and on the handheld (`tns-format.md` §8.7 list)                                 |
| GUI       | gtk4 tests on a private Xvfb display; structural screenshot comparison of our page rendering against TI's for the same document (not pixel-equal: different fonts)                                                                                                            |

### 9.2 The TI oracle (proven)

**Recipe used in this study [TI]:**

1. Run `~/.local/bin/ti-nspire` on a private `Xvfb :96` under `dbus-run-session`, with a private xfwm4 config and
   Wine audio drivers disabled (`WINEDLLOVERRIDES="winepulse.drv=d;winealsa.drv=d"`). The network stays on.
2. Press `1` on the empty page to add a Calculator.
3. For each input:
   - put the linear text on the display's clipboard (`xclip -display :96`);
   - send Ctrl+V;
   - send `xdotool key --window <win> Return`. Typed keystrokes fail, because `^` opens an exponent template.
4. Ctrl+S, file name, Enter.
5. Decode the document. Each history row has `sp:entr` (linear input), `sp:disp` (displayed result), `sp:full`
   (14 digits) and `sp:ctxt` (modes).
6. Clean up:
   - `wineserver -k`;
   - stop the display;
   - delete only the files the run created in TI's `ti-nspire-cx` documents folder. TI rewrites the bundled MyLib, PyLib and
     MyWidgets files at start-up with identical content;
   - TI also adds the document to its Recent Documents list.

**Scale:** about 3 s per input, so a nightly job can generate thousands of golden rows, per mode setting (change
Document Settings between batches). This is the source for the 81 commands without guide examples and for every
display rule.

### 9.3 Corpus generation for unknown XML

Use the same automation to build documents with one feature each (every Graphs object class, D&S plot type, DataQuest
page, coloured object, evaluated math box) and decode them. That closes the unknowns in 7.1 without
reverse-engineering TI's code.

## 10. Staged plan

Estimates are focused engineer-weeks for one experienced Rust/GTK developer, including tests. Parallel agents
shorten the calendar, not integration and review.

### Milestone 1: connectivity, documents, Notes, Python, Calculator (28-35 weeks)

| WP  | Work                                                                                                                                                                                                      | Weeks | Depends on           |
|-----|-----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|-------|----------------------|
| 1.1 | Connectivity workspace 1:1 (`ui-reference.md`)                                                                                                                                                            | 3-4   | driver               |
| 1.2 | `nspire-doc`: lossless DOM, load/save, `sym`, settings, round-trip suite; document tabs, page frame, problems/pages/layouts, Page Sorter, handheld/computer preview; read-only preview of every page kind | 4-5   | `nspire-tns` raw API |
| 1.3 | `nspire-math`: `MathNode`, linear and r2dtotree codecs, formatter core, 2D layout and structural editor widget, Utilities pane (templates, symbols, catalog)                                              | 5-6   | —                    |
| 1.4 | `nspire-cas`: Giac supervisor and protocol, serializer, translation tables, settings, our own commands (finance, bitwise, conversions, void), golden harness, oracle scripts                              | 6-8   | 1.3                  |
| 1.5 | Calculator app: entry, history, Ans, Define/store/`:=`, Var menu (Ctrl+L), Document Settings dialog, units, Finance Solver                                                                                | 3     | 1.2-1.4              |
| 1.6 | Notes: rich text, live math boxes, templates, chem box, images                                                                                                                                            | 3-4   | 1.2-1.4              |
| 1.7 | Python: MicroPython variant build, host protocol, `ti_system`/`ti_draw`/`ti_plotlib`/`ti_image`/`time`, editor with TI menus, shell, run, PyLib install                                                   | 4-5   | 1.2                  |

**Exit criteria:**

- Every corpus document re-saves with identical XML.
- Calculator scores ≥ 65 % identical and ≥ 85 % right value on the reference-guide set.
- The _Getting Started Python_ programs run with the expected output.
- A Notes and a Python document saved by us open on the handheld.

### Milestone 2: Graphs, Lists & Spreadsheet, Program Editor (20-26 weeks)

| WP  | Work                                                                                                                                                                                                     | Weeks |
|-----|----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|-------|
| 2.1 | Graphs 2D: all graph types, entry line and history, Window/Zoom, Trace, Analyze, Table, attributes, sliders, animation, direct manipulation; `gg:` save path for the decoded classes plus oracle samples | 8-10  |
| 2.2 | Lists & Spreadsheet: grid, formulas, references, column formulas, list binding, Generate Sequence, capture, statistics wizards writing `stat.*`, function table                                          | 6-8   |
| 2.3 | TI-Basic interpreter, Program Editor, libraries (MyLib index, Refresh Libraries, `lib\fn`, `libShortcut`), Draw commands                                                                                 | 6-8   |

**Exit criteria:**

- Graph and spreadsheet documents from the corpus open, edit, and re-open in TI's software.
- The reference-guide program examples give the same `Disp` output as the oracle.

### Milestone 3: Data & Statistics, Geometry, Widgets (21-28 weeks)

| WP  | Work                                                                                                  | Weeks |
|-----|-------------------------------------------------------------------------------------------------------|-------|
| 3.1 | Data & Statistics: plot types, properties, analysis overlays, drag-back                               | 6-8   |
| 3.2 | Geometry kernel and tools; 3D graphing                                                                | 11-14 |
| 3.3 | Widgets: insertion; Lua runtime with the TI Lua API subset for Stopwatch-class widgets; Script Editor | 4-6   |

### Milestone 4: Vernier DataQuest, handheld view (9-11 weeks)

| WP  | Work                                                                                         | Weeks |
|-----|----------------------------------------------------------------------------------------------|-------|
| 4.1 | DataQuest offline scope (7.8), after oracle samples decode the `vst` XML                     | 5-6   |
| 4.2 | Handheld preview frame (the keypad is built); live handheld view (screenshots + key presses) | 2-3   |
| 4.3 | Question pages (answering)                                                                   | 2     |

**Cross-cutting, spread over all milestones:** Print/PDF, Convert page size, copy/paste between apps and documents,
the shortcut list `[guide SS p.7-15]`, and accessibility labels. **Total:** 80-100 engineer-weeks.

## 11. Legal and branding

- **Clean room.**
  - Behaviour comes from TI's public documents and from black-box observation of TI's software running on our
    licensed install (inputs → outputs).
  - Never decompile or port TI's code (the Java jars, the CAS, `phoenix.dll`).
  - Short functional UI strings may be reused (`ui-reference.md` §13.1); prose may not.
- **No TI assets:**
  - fonts (`TI-Nspire*.ttf`, `TINSSa*`, `TINspireKeys*`), icons, app icons, keypad and faceplate images,
    the Synthetica skin;
  - TI's `.mpy` modules, MyLib libraries (`linalgcas`, `numtheory`), the Stopwatch widget and example documents.
    Users open their own copies; we ship none.
- **Test data.** The reference-guide transcriptions and oracle outputs derive from TI material.
  - Keep them out of the public repository: generate them locally with the study scripts.
  - Commit only inputs we wrote and the expected outputs as facts. If in doubt, regenerate on demand.
  - Check TI's software licence for restrictions on automated use before running the oracle in CI.
- **Header key.** Read from a file the user supplies; never in the repository. Password-protected documents and
  protected scripts are refused (anti-circumvention, `tns-format.md` §3.7).
- **Licences of what we use.**
  - Giac: GPL-3, process boundary (3.1).
  - MicroPython: MIT.
  - Lua: MIT.
  - GtkSourceView: LGPL-2.1, dynamic.
  - All named in About.
- **Name and trademarks.** "Nspire Desktop" contains TI's mark (`ui-reference.md` §13.4). Never "TI-SmartView™" for
  the handheld view; add a "not affiliated with Texas Instruments" line. This is not legal advice.

## 12. Risks and open questions

| # | Risk                                                                                         | Mitigation                                                                                           |
|---|----------------------------------------------------------------------------------------------|------------------------------------------------------------------------------------------------------|
| 1 | CAS display identity has a ceiling (2.6)                                                     | Formatter rules driven by the oracle; honest per-command status                                      |
| 2 | Unknown XML for many Graphs/Geometry/D&S/DataQuest classes; cached values; colour byte order | Oracle corpus generation (9.3); preserve unknown elements; recompute caches                          |
| 3 | Handheld acceptance of edited documents (stale caches, version stamps)                       | `tns-format.md` §8.7 hardware list, extended per app                                                 |
| 4 | Effort: about two engineer-years                                                             | Milestones each ship standalone value                                                                |
| 5 | Giac latency, crashes, version drift                                                         | Supervisor restart and replay; fast paths; golden suite pinned per Giac version; optional C++ driver |
| 6 | Python sandbox build to maintain; TI's MicroPython version is only inferred                  | Vendored build with CI; confirm on hardware (f-strings, `sys.implementation`)                        |
| 7 | TI Lua API size                                                                              | Subset first; widgets are milestone 3                                                                |
| 8 | Legal: header key, trademark                                                                 | Owner decisions before release (11)                                                                  |
| 9 | `nspire-tns` lacks raw/lossless access and embeds the key                                    | API request in 8.1                                                                                   |

**Open questions for the owner:**

- the header-key policy;
- whether bundles (Flatpak) ship Giac (GPL obligations);
- the app name.

## 13. Evidence

The evidence was collected in a study folder outside this repository. Keep such material in `_study/` at the
repository root, which git ignores: never commit TI's PDFs, screenshots, guide transcriptions or oracle outputs.
The paths below are relative to that folder.

| Path                                                        | Content                                                               |
|-------------------------------------------------------------|-----------------------------------------------------------------------|
| `refguide-2026.pdf`, `refguide-layout.txt`                  | TI's CAS Reference Guide and its text                                 |
| `python-guide.pdf/.txt`                                     | TI's Python Programming Guidebook                                     |
| `scripts/parse_rg.py` → `entries.json`                      | 472 entries with syntax lines and example images                      |
| `scripts/make_sheets.py` → `sheets/`, `examples-index.json` | 652 example images on 94 labelled sheets                              |
| `TRANSCRIBE.md`, `transcripts/S*.jsonl`                     | transcription rules and the 1289 transcribed rows                     |
| `scripts/ti2giac.py`                                        | prototype translation layer and formatter                             |
| `scripts/run_matrix.py`, `scripts/summarize.py`             | runs A/B/C, classification, statistics                                |
| `results/matrix.json`, `results/matrix.tsv`                 | full per-row table (input, TI result, Giac outputs, classes)          |
| `results/entries.tsv`, `results/summary.md`                 | per-command status and summary                                        |
| `results/oracle-check.json`                                 | 30 transcribed rows replayed in TI's software                         |
| `scripts/names.py` → `names-inventory.json`                 | command names that are Giac builtins                                  |
| `scripts/sexp.giac`                                         | Giac-side serializer prototype                                        |
| `scripts/g.sh`, `scripts/gx.sh`                             | one-line Giac sessions (TI mode / Xcas mode)                          |
| `tibasic/t1.txt`, `tibasic/t1.out`                          | TI-Basic programs in Giac TI mode                                     |
| `py/lib/`, `py/prog.py`, `py/host.py`, `py/host.out`        | MicroPython shim and host-protocol prototype                          |
| `ti-run/`                                                   | oracle run: `run-ti.sh`, screenshots, `zzoracle*.tns` and decoded XML |
