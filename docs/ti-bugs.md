# Known Bugs of TI's Software

This page lists faults of TI-Nspire CX CAS Student Software 6.3 that were found while Nspire Desktop was built and compared with it. Nspire Desktop gives the right answer, unless its column says otherwise.

**TI compatibility mode** repeats some of these faults, so that answers match a handheld. It is off by default. Turn it on under File ▸ Settings ▸ Preferences ▸ Advanced. While it is on, the status bar says `TI compatibility mode`, and a click there opens Preferences. The mode is a setting of the app, not of a document. A change of the mode calculates the page shown again, as a change of the document settings does, and all spreadsheets of the open documents. The history of a Calculator stays.

"Seen" says how a fault was found: **run** means that TI's software showed it, **file** means that a document saved by it holds it. The right values were worked out independently.

## Probability

TI's software ends a slowly converging calculation after 100 steps. With very large numbers the result is then wrong, and nothing says so. The mode stops at the same step.

| Entry                                | TI 6.3      | Right       | Mode off | Mode on              | Seen |
|--------------------------------------|-------------|-------------|----------|----------------------|------|
| `χ²Cdf(0,1000000,1000000)`           | 0.330055    | 0.500188    | right    | as TI                | run  |
| `FCdf(0,1,1000000,1000000)`          | 0.517370    | 0.5         | right    | as TI                | run  |
| `binomCdf(999999,0.5,0,499999)`      | 0.482630    | 0.5         | right    | as TI                | run  |
| `binomCdf(999999,0.5,499990,500010)` | −0.005869   | 0.016754    | right    | as TI                | run  |
| `poissCdf(100000,0,99999)`           | 0.513162    | 0.499579    | right    | as TI                | run  |
| `invχ²(0.5,1000000)`                 | 1000110.13  | 999999.333  | right    | as TI                | run  |
| `invF(0.5,1000000,1000000)`          | 0.999913    | 1           | right    | wrong, but not as TI | run  |
| `tCdf(0,0.001,1999999)`              | 0.000399341 | 0.000398942 | right    | wrong, but not as TI | run  |
| `invBinom(0.5,32767,0.5)`            | 16384       | 16383       | right    | as TI                | run  |
| `invBinom(0.5,100001,0.5)`           | 50001       | 50000       | right    | as TI                | run  |

Tests and intervals that use these functions follow the mode too.

## Algebra and calculus

The mode does not repeat these: the rule behind TI's answers is not known, or is not built in. Both states give the same answer. TI's software keeps 14 digits, and some rows are the effect of that rounding: `1/3*3.=1`, `floor(64^(1/3))`.

| Entry                                                                                       | TI 6.3                              | Right                         | Nspire Desktop                               | Seen |
|---------------------------------------------------------------------------------------------|-------------------------------------|-------------------------------|----------------------------------------------|------|
| `∏(k^2-k^2,k,1,n)`                                                                          | `undef`                             | 0                             | right                                        | run  |
| `solve(x^2+100000000.*x+1=0,x)`, the root near 0                                            | `1.ᴇ−6`                             | `−1.ᴇ−8`                      | right                                        | run  |
| `solve(x^2+1.ᴇ12*x+1=0,x)`, the root near 0                                                 | `0.`                                | `−1.ᴇ−12`                     | right                                        | run  |
| `solve(x^2+1.ᴇ20*x+1=0,x)`, the root near 0                                                 | `2000000.`                          | `−1.ᴇ−20`                     | right                                        | run  |
| `solve(x^2+x=1.ᴇ−20,x)`, the root near 0                                                    | `1.ᴇ−14`                            | `1.ᴇ−20`                      | right                                        | run  |
| `sec⁻¹([[0.1,0.2][0.3,0.1]])` in Real mode, `csc⁻¹` too                                     | a real matrix                       | the error `Non-real result`   | right                                        | run  |
| `sin(1ᴇ12)`                                                                                 | −0.643741                           | −0.611239                     | right                                        | run  |
| `sin(100000.)`                                                                              | 0.035748802                         | 0.035748798                   | right                                        | run  |
| `nDerivative(mod(x,2),x=2)`, where the function jumps                                       | 1                                   | `undef`                       | right                                        | run  |
| `nDerivative(when(x=1,5,x),x=1)`, where the function jumps                                  | 0                                   | `undef`                       | right                                        | run  |
| the derivative of `mod(x,2)` at 2, where the function jumps                                 | 1                                   | `undef`                       | right                                        | run  |
| `nInt(floor(x),x,0,10.5)`                                                                   | 49.875                              | 50                            | right                                        | run  |
| `nInt(x^(−0.99),x,0,1)`                                                                     | 28.1766                             | 100                           | right                                        | run  |
| `nInt(sin(1000*x),x,0,100)`                                                                 | 0.00199930                          | 0.00199936                    | right                                        | run  |
| `nInt(1/x,x,0,1)`                                                                           | 33.066                              | ∞                             | `undef`, no answer                           | run  |
| `∫(1/x,x,0,1)`, `∫(1/x,x,1000,∞)`, `∫(tan(x),x,0,π/2)` in Approximate mode                  | 33.066, 33.759, 31.529              | ∞                             | right                                        | run  |
| `∫(1/x^1.01,x,1,∞)`, `∫(1/x^1.1,x,1,∞)` in Approximate mode                                 | 29.1654, 9.69144                    | 100, 10                       | right                                        | run  |
| `∫(sin(1/x),x,0,1)` in Approximate mode                                                     | 0.504066746                         | 0.504067062                   | right                                        | run  |
| `∫(sin(x)/x,x,0,∞)`                                                                         | −2.39459                            | `π/2`                         | right                                        | run  |
| `nSolve(ℯ^(x)=0,x)`                                                                         | −2302.585                           | `No solution found`           | right                                        | run  |
| `solve((x^2-1)/(x-1)=2,x)`, where the left side has no value at 1                           | `x=1`                               | `false`                       | right                                        | run  |
| `solve((x^2-3*x)/√(x)=0,x)`, where the left side has no value at 0                          | `x=0 or x=3`                        | `x=3`                         | right                                        | run  |
| `zeros(d(floor(x),x),x)`                                                                    | `{}`                                | every `x` that is not whole   | stays as typed                               | run  |
| `∫(d(floor(x),x),x,0,2)`                                                                    | 1                                   | no value, not defined at 1    | stays as typed                               | run  |
| `ln(8)=3*ln(2)` in Approximate mode, `tan(π/8)=√(2)-1`, `sin(π/6.)=0.5`, `1/3*3.=1`         | `false`                             | `true`                        | right                                        | run  |
| `floor(log(1000.,10))`                                                                      | 2                                   | 3                             | right                                        | run  |
| `64^(1/3)`, `1000^(1/3)` in Approximate mode, `64.^(1/3)`, `root(64.,3)`                    | 3.9999999999999, 9.9999999999998    | 4, 10                         | right                                        | run  |
| `floor(64^(1/3))`, `floor(216^(1/3))` in Approximate mode, `floor(8.^(4/3))`                | 3, 5, 15                            | 4, 6, 16                      | right                                        | run  |
| `gcd(2.5,5)`                                                                                | 1                                   | 2.5                           | right                                        | run  |
| `fMax(piecewise(x,x<2,0,x≥2),x,0,3)`                                                        | `2≤x≤3 or x=0`                      | no greatest value, 2 at `x→2` | `x=2`, near which the values come close to 2 | run  |
| `solve(√(x+3-4*√(x-1))+√(x+8-6*√(x-1))=1,x)`                                                | `true`                              | `5≤x≤10`                      | stays as typed                               | run  |
| `domain(cot(x),x)`                                                                          | leaves out `π/2`, allows `π`        | `x≠n*π`                       | right                                        | run  |
| `solve(tan(x)=x and x>30 and x<40,x)`; with <code>&#124;x>30 and x<40</code> TI finds three | `false`                             | 32.9564, 36.1006, 39.2444     | right                                        | run  |
| `solve(√(x)=10*sin(x),x)`                                                                   | the solutions below 10              | 33 solutions up to `x=100`    | right                                        | run  |
| `solve(2^(x)=√(x)+1,x)`                                                                     | `x=0. or x=1. or x=1.0000000000001` | `x=0 or x=1`                  | right                                        | run  |
| `cSolve(ℯ^(x)=√(x)-3,x)`                                                                    | `x=0.`                              | 0 is no solution              | stays as typed                               | run  |
| `zeros(g(x),x)`, `zeros(√(x)-a*cos(x),x)`, which cannot be solved                           | `{}`                                | unknown                       | stays as typed                               | run  |
| `polyRoots(0,x)`                                                                            | `{1}`                               | every number                  | an error                                     | run  |
| `polyEval([1,2],3)`                                                                         | `{1,2}`                             | 5                             | right                                        | run  |
| `cumulativeSum({})`                                                                         | 0                                   | `{}`                          | right                                        | run  |
| `fMin(x*sin(x),x,0,10)`                                                                     | `x=0 or x=10`                       | `x=10`                        | right                                        | run  |
| `fMin((x-a)^2,x,0,1)`                                                                       | `x=0 or x=1`                        | `x=a`, for `a` from 0 to 1    | stays as typed                               | run  |
| `c(x):=x+1\|x>0 or x<−5`, then `c(−1)`: a domain with `or` is lost                          | 0                                   | `undef`                       | right                                        | run  |

## Menus and pages

| Steps                                                                                    | TI 6.3                                                                | Nspire Desktop                            | Mode on   | Seen |
|------------------------------------------------------------------------------------------|-----------------------------------------------------------------------|-------------------------------------------|-----------|------|
| Calculator ▸ Functions & Programs ▸ Mode ▸ Auto or Approx ▸ Exact                        | inserts `setMode(5,4)`, which is an error in a program                | inserts `setMode(5,3)`                    | as TI     | run  |
| Graphs: type a function, no Enter, go to another page and back                           | the typed text is gone, without a question                            | the text is there again                   | no change | run  |
| Graphs: open a document with a system of two differential equations                      | the curves end at their start points                                  | the curves go on to both sides            | no change | run  |
| Page Sorter: paste a page that is refused because a variable has another value           | other variables of the page are in the problem already and stay there | nothing changes                           | no change | run  |
| DataQuest: save a reading below 0.0000000005 and open the document again                 | the reading is 0, because the file keeps nine decimals                | the same: the file must fit TI's software | no change | file |
| Open a Notes page with colours or bold text that an older version of TI's software saved | some of this text loses its look                                      | the text looks as its author wrote it     | no change | run  |
| Copy a text of more than 65535 characters                                                | the rest is cut off, without a message                                | all of it is copied                       | no change | run  |

## Physics in Lua scripts

These are in the `physics` library. The mode changes none of them.

| Steps                                                                                  | TI 6.3                                    | Nspire Desktop             | Seen |
|----------------------------------------------------------------------------------------|-------------------------------------------|----------------------------|------|
| `setAnchr2(v)` of a groove joint, then `anchr2()`                                      | a wrong point, and the joint pulls to it  | `v`                        | run  |
| `setGrooveA` or `setGrooveB` of a groove joint, then `grooveN()`                       | the normal of the old groove              | the normal of the new one  | run  |
| `setRatio(r)` of a gear joint                                                          | the two bodies turn with different ratios | both follow `r`            | run  |
| `PolyShape(nil, vectors, v)` with two vectors only                                     | the error names argument 2                | the error names argument 3 | run  |
| `segmentQueryFirst` straight down from a point whose `y` is on the edge of a grid cell | finds nothing                             | finds the shape            | run  |
| A body at rest on the ground, with `setSleepTimeThreshold` set                         | never falls asleep by itself              | falls asleep               | run  |
| Two bodies of infinite mass that overlap                                               | their positions become `undef`            | they stay where they are   | run  |
| `removeShape` of a shape that `addStaticShape` added                                   | the shape stays                           | the shape is gone          | run  |
| A `separate` handler that removes its shape                                            | is called twice                           | is called once             | run  |

## Differences that are no bugs

Nspire Desktop works in another way here on purpose, in both states of the mode.

| Where                                                  | TI 6.3                                             | Nspire Desktop                                  |
|--------------------------------------------------------|----------------------------------------------------|-------------------------------------------------|
| Undo after a fourth Draw                               | takes back the cell only                           | takes back the cell, the variables and the pane |
| A picture over 10 MB                                   | is refused                                         | is made smaller and inserted                    |
| Save while the Script Editor is open                   | the text in the editor is not saved                | the text is saved                               |
| `SinReg` and Show Sinusoidal on some data              | another curve; its rule for the start is not known | the curve with the smaller squared error        |
| Data Capture of a variable without a value             | writes 0                                           | writes nothing                                  |
| Undo after Data Capture of a moving slider             | does not take the captures back                    | takes back all captures of one move             |
| A spreadsheet formula that uses `f1` when `f1` changes | keeps the old value                                | computes it again                               |
| Label of a fit with a negative term                    | `y = 3.·x+−1.66667`                                | `y = 3.·x−1.66667`; the file keeps TI's text    |
