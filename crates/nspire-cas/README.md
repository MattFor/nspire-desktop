# nspire-cas

The computer-algebra layer of Nspire Desktop: what the Calculator, Graphs, Lists & Spreadsheet, the
Program Editor and Notes math boxes evaluate. It gives TI-Nspire CX CAS answers in TI's display forms, using Giac as
the algebra kernel in a separate process.

- **`Cas` trait.** Evaluate an entry in a problem's context under the document settings; define and delete
  variables, functions and programs; evaluate with TI-Basic locals; Break; reset.
- **`GiacCas`.** The implementation: one per problem. Its symbol table is the source of truth, and the Giac
  session mirrors it.
- **Fast path.** Pure numeric work goes to `nspire-math`'s evaluator and never reaches Giac.
- **Own commands** (`commands`), where Giac lacks a command or TI computes differently:
  - finance: TVM, `amortTbl`, `bal`, `ΣInt`, `ΣPrn`, `npv`, `irr`, `mirr`, `eff`, `nom`, `dbd`;
  - statistics with the `stat.*` variables: `OneVar`, `TwoVar`, `FiveNumSummary`, twelve regressions (`SinReg`,
    `Logistic` and `LogisticD` fitted by Levenberg-Marquardt), `MultReg`, `LinRegtTest`, `LinRegtIntervals`,
    `MultRegTests`, `MultRegIntervals`, z/t tests and intervals, the proportion tests, `FTest_2Samp`, `ANOVA`,
    `ANOVA2way`, `χ²GOF`, `χ²2way`; and `corrMat`;
  - arithmetic with units and constants (`5_m+30_cm`), shown in the SI unit of the result's dimension;
  - distributions and their inverses;
  - bitwise operations and bases on 64-bit integers, `shift`, `rotate`;
  - `▶` conversions, `tmpCnv`;
  - void handling, `count`, `countIf`, `sumIf`, `frequency`, sorting, `seqn`, `seqGen`, `euler`, `exp▶list`, `LU`,
    `getVarInfo`, `Lock`, `Send` (no hub: the text goes to `iostr.SendAns`), and more.
- **Errors.** TI's error catalogue (codes and messages, reference guide p. 263-271). An entry the layer cannot
  translate fails with `CasError::Unsupported`. Giac's own text is never shown.

## Engine boundary and licensing

This crate is MIT, as is the app. Giac is GPL-3 and is **never linked**: the crate starts the stock `giac` CLI
(found as `$NSPIRE_GIAC`, then `giac` on `PATH`, then `/usr/bin/giac`) as a child process and talks to it over
pipes. That is aggregation. A bundle that ships the Giac binary (the Flatpak) must carry Giac's GPL source
offer. Without Giac, the fast path and our own commands still work, and symbolic entries fail with
`CasError::Engine`.

**Protocol.**

- On start the child reads `src/giac/prelude.giac`, which is written in Giac's own language. It contains the
  serializer (`sx__`), the request wrapper `ev__` (with `try`/`catch`), the post-simplifier `ts__` and helpers.
  Then it switches to the TI-89 dialect, `maple_mode(3)`.
- Each request is one line: `ev__(id,"code")`. The reply is one quoted line, `@id O <tree>` or `@id E <codes>`.
  When no reply comes within 10 ms, a second line `"!id"` follows. Its echo ends the wait at once when Giac returned
  an error that `ev__`'s `catch` never saw (`diff(x^2,"a")`, a parse error inside `normal`).
- Strings and names travel as byte codes, so the protocol is ASCII only. Prompts and diagnostics are skipped.
- Break, a timeout or a crash kills the child. The next evaluation starts a new one (about 0.2 s). It gets
  the stored definitions when an entry needs them.

**Translation.**

- `giac/translate.rs` turns a `MathNode` into Giac text:
  - user names become `tZ…`, so nothing collides with Giac builtins or units;
  - TI commands map through one table, with reordered arguments and TI's own definitions where Giac's differ
    (`mod`, `remain`, `charPoly`, `log(x,b)`);
  - the gradian, degree and radian marks become angle conversions.
- `giac/back.rs` turns the result tree into TI's forms. A few of them: `x-1`, `x/2`, `(√(3))/2*𝒊`, `ℯ^x`,
  `sin⁻¹`, `x<3` (Giac writes `3>x`), conjugate factors `(x-2)*(x+2)`, no series remainder, and TI's order of
  factors and terms as the oracle showed it (`cos(θ)*r`, `cos(x)+√(3)`).
  `nspire-math`'s formatter then applies the display digits, bases and complex format.

## Fidelity

Two golden sets, both kept outside this repository (TI's guide is copyrighted, and the second set comes from TI's
software):

- **Reference guide.** Every transcribed example row of TI's _CAS Reference Guide_ (1138 rows in scope; the study's
  exclusions: programs, random numbers, draw commands, rows without a result or with unclear transcripts). Each
  example image is one fresh problem, its rows in order under the mode its caption names; an image that starts
  from `Ans` continues the previous image of its entry.
- **TI oracle.** Rows entered in TI-Nspire CX CAS Student Software 6.3 itself (editor design §9.2): distributions,
  every statistics command with `stat.results`, `getVarInfo()`, ordering probes, mode-free algebra. Each oracle
  session is one problem, as TI ran it.

| Run (reference guide)                              | identical | right value, other form | wrong  | error | unmapped |
|----------------------------------------------------|-----------|-------------------------|--------|-------|----------|
| Study prototype (translator → Giac TI mode, run C) | 36.4 %    | 15.7 %                  | 25.9 % | 8.0 % | 14.0 %   |
| This crate, first working pipeline                 | 46.0 %    | 1.2 %¹                  | 35.5 % | 8.7 % | 8.5 %    |
| This crate, second version                         | 74.3 %    | 9.8 %                   | 10.4 % | 2.7 % | 2.8 %    |
| This crate, 2026-12-05 (Giac 2.0.0-21)             | 87.0 %    | 8.3 %                   | 3.3 %  | 0.7 % | 0.7 %    |
| This crate, 2026-12-19 (Giac 2.0 and 2.1)          | 89.8 %    | 6.2 %                   | 2.5 %  | 0.7 % | 0.8 %    |
| This crate, 2026-12-21 (Giac 1.9, 2.0 and 2.1)     | 96.0 %    | 2.2 %                   | 1.4 %  | 0.4 % | 0.0 %    |
| This crate, 2026-12-26                             | 96.1 %    | 2.1 %                   | 1.3 %  | 0.4 % | 0.0 %    |

¹ The first run's right-value check was broken; later runs compare values numerically.

On 2026-12-26 the reference guide is **96.1 % identical (1094 of 1138), 98.2 % identical or right value**.
On 2026-12-21, Giac 1.9.0.93 (Ubuntu 24.04), 2.0 and 2.1 gave the same rows.
The TI oracle set (573 rows since 2026-12-12) is **98.6 % identical (565)**, and the other 8 rows have the right value.
Its 113 rows of 2026-12-05 cover commands with
no guide example (`eigVl`, `eigVc`, `interpolate`, `rk23`, `getPlatform`, `warnCodes`, `▶sin`, `▶cos`) and
`domain`, `series` and the inverse hyperbolic functions. Its 98 rows of 2026-11-28 cover the statistics commands
without a guide example, `corrMat`, unit arithmetic (`5_m+30_cm`), and relations TI leaves unevaluated (`x≠2`,
`system(…)`). Of the iterative fits, `SinReg`'s row is an exact fit; `Logistic` and `LogisticD` agree with TI in
all six digits shown, on data they do not fit exactly.

**What the oracle settled** (and the layer now does): `stat.results` titles, labels and order (`sx := sₙ₋₁x` with
TI's private-use ₙ, `SSX := Σ(x-x̄)²`, the "Alternate Hyp" row, σ shown but not stored, `x̄Diff`, `p̂`), the `stat.*`
names (`stat.Q₁X`, `stat.x̄`, `stat.p̂1`; Σx and σx are different variables), a new statistics command deleting the
previous `stat.*`, `stat.RegEqn` as a function of x, `ResidTrans`, `stat.values` with 14-digit lists,
`getVarInfo()` sorted by name with an empty library column and TI's internal `stat.stat` function after a
statistics command, CpY defaulting to 1, TI's `F` (U+F021) in `FPdf`,
"Variable is locked.", `Lock` of an undefined name, `Send` without a hub (`Done`, text in `iostr.SendAns`), arbitrary
constants numbered through the problem (`c1, c2`, then `c3`), `3≤x≤4` chains, `cSolve` listing non-real solutions
first with the real part leading (`−1/2+√(3)/2*𝒊`), TI's `F` (U+F021) in the F statistic's label and in the stored
name of `FTest_2Samp`, unit results in SI units (`6.*_J`, `2.99792E8*(_m/_s)`), `x≠2` and `system(…)` left
unevaluated, the order of factors and terms (`cos(θ)*r`, `ℯ^x*sin(x)`, `cos(x)+√(3)`, `x+y^2`), "Non-real result"
for `ln` of a list (the guide's "Non-real calculation" is outdated), `▶DMS` without zero seconds, `sinh⁻¹(3)`
and `csch⁻¹(1)` kept as `sinh⁻¹(…)`, `sinh⁻¹(x)` kept, `domain` with the excluded points first
(`x≠4 and 0≤x<∞`), series in ascending powers, `series` of an undefined function left as entered with its
point, `series` at ∞ up to 1/x^order, `zeros` of a system in the reverse of `solve`'s order, an exact `0` from
`det` after its tolerance, `eigVc` signs from LAPACK's Schur rotation, `getPlatform()` = `"dt"`, no `comden` in
TI 6.3 (the guide's example is outdated), the conditions of a parameter in `solve` and `zeros` (`x=1-a and a≥0`,
`x=ln(a) and a>0`, `x=0 or a=0`), a free unknown of a system as a constant (`x=3-c1 and y=c1`), `when()` with an
undecided condition (its fourth argument, or both branches), and `rk23` and `euler` backwards, past a pole (`undef`),
with step 0 and above 10,000 points ("Resource exhaustion").

**What Giac cannot reach, and why:**

- `deSolve`: the layer writes the implicit solutions of separable and exact equations as TI does
  (`2*y^(3/4)/3=t`), but TI collects some of them in another form.
- Nonlinear systems without a starting guess (`zeros({ℯ^z*y-1,-y-sin(z)},{y,z})`): TI's own numeric search finds
  several roots, Giac none. With a guess (`{y,z=2*π}`) the layer asks Giac's `fsolve`, which finds TI's root.
- `eigVc` of a matrix larger than 2×2: TI's signs and order come from LAPACK's Schur form, which the layer
  reproduces only for 2×2.
- TI's display of list results that mix exactness inside one element (`log({-3,1.2,5},10)`).
- Not this crate: TI writes the seconds of `▶DMS` as two apostrophes (`45.''`), `nspire-math`'s printer as `"`.
- The guide itself: rows with a TI-Innovator Hub (`Get`, `Send`, `eval`), a library document or a program run cannot
  match, and in some rows TI 6.3 answers as the app does (`ln` of a list with a negative number).

**Reproduce:**

```sh
export CARGO_TARGET_DIR=…  # any
NSPIRE_CAS_GOLDEN=/path/to/editor-study NSPIRE_CAS_REPORT=/tmp/cas-report.tsv \
    cargo test -p nspire-cas --test golden -- --nocapture
NSPIRE_CAS_ORACLE=/path/to/oracle-golden NSPIRE_CAS_ORACLE_REPORT=/tmp/oracle-report.tsv …
NSPIRE_CAS_ONLY='solve(),X036' …  # one entry or example id
```

- Both folders hold `transcripts/*.jsonl` and `examples-index.json`. Without the variables the tests only say they
  were skipped.
- The report lists the per-entry table and every row with TI's display and ours.
- The tests fail when the identical share drops below `MIN_IDENTICAL_PERCENT` (95.8 %) or
  `MIN_ORACLE_IDENTICAL_PERCENT` (98.4 %). Raise them as the layer improves, and look at the report first after a
  Giac update.

## Tests

`cargo test -p nspire-cas`. Tests that need Giac print `skipped: giac is not installed` and pass without it.

- **Unit tests:**
  - the supervisor: framing, 200 round trips, timeout, Break, crash, missing executable;
  - the tree parser and its malformed inputs;
  - name mangling, float text, TI forms;
  - the error catalogue;
  - the numeric cores of the own commands (distributions, finance, bits, fractions, `format`, quartiles,
    regressions), against the reference guide's examples and values computed independently with Giac.
- **`tests/cas.rs`:** sessions through the public API. They cover algebra, definitions, `Ans`, every mode,
  errors, own commands, statistics variables, locals, programs, Break/timeout recovery with replayed definitions,
  and forms the TI oracle confirmed (bounds, orders, constants, `Lock`, `Send`).
- **`tests/statistics.rs`:** every distribution, `OneVar`/`TwoVar`, the regressions, each z/t test and interval,
  the proportion tests, χ² and categories, compared with TI 6.3's own displays; ANOVA, the F test, the regression
  tests and intervals, the iterative fits and `corrMat` against values worked out by hand or exact data.
- **`tests/properties.rs`:** random entries never panic, with or without the engine, and engine names never
  leak into results.
- **`tests/golden.rs`:** the fidelity suite above.
