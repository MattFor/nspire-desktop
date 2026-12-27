# Giac for the browser

`giac.js` and `giac.wasm` are Giac 2.1.0, the computer algebra system by Bernard Parisse and Renée De Graeve (Institut
Fourier, Université Grenoble Alpes), compiled for the browser from its unchanged sources. Giac is under the GNU General
Public License, version 3 or later: see [LICENSE](LICENSE). It contains GMP and MPFR, both under the GNU Lesser General
Public License, version 3 or later.

The rest of this website is under the MIT licence. It asks Giac through one function, `caseval`, in a web worker.

| Source                                                                                                                         | sha256                                                             |
|--------------------------------------------------------------------------------------------------------------------------------|--------------------------------------------------------------------|
| [giac_2.1.0-7.tar.gz](https://www-fourier.univ-grenoble-alpes.fr/~parisse/debian/dists/stable/main/source/giac_2.1.0-7.tar.gz) | `a392ec533115de8773489f10297b3e6c8b30bc96ab4603846ae099660e491620` |
| [gmp-6.3.0.tar.xz](https://ftp.gnu.org/gnu/gmp/gmp-6.3.0.tar.xz)                                                               | `a3c2b80201b89e68616f4ad30bc66aee4927c3ce50e33929ca819d5c43538898` |
| [mpfr-4.2.2.tar.xz](https://ftp.gnu.org/gnu/mpfr/mpfr-4.2.2.tar.xz)                                                            | `b67ba0383ef7e8a8563734e2e889ef5ec3c3b898a01d00fa0a6869ad81c6ce01` |

[build](build) downloads these files, checks them and compiles them with emscripten 7.0.5: `./build WORKDIR`.

`giac.js`, `giac.wasm` and `../calc_bg.wasm` are too large for this repository. `../compiled.sha256` has the sums of the
files on the website. Without them the page answers with the numbers of the program and with prepared entries. A page on
`localhost` loads them only with `?engine` in its address.
