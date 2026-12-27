# Calculator of the website

`engine.js` is the interface for the pages. `worker.js` runs two compiled modules: the crates of Nspire Desktop (`calc`)
and Giac (`giac`). The compiled files are not in the repository.

## Build for a release

In the folder of the release commit:

```sh
site/app/calc/build
```

It compiles the crates, writes `calc/SHA256SUMS`, and checks the sums of all four compiled files. Then commit
`calc/SHA256SUMS`, and `calc/Cargo.lock` when the version of the crates changed. Publish the files of that same build:
another build can have other sums.

Needs:

- `rustup target add wasm32-unknown-unknown`
- `cargo install wasm-bindgen-cli --version 0.2.127`
- `npx`, from Node.js

## Giac

Giac does not depend on the crates. Copy `giac/giac.js` and `giac/giac.wasm` from an earlier build, or compile them:
[giac/README.md](giac/README.md).

## Check before the upload

```sh
cd site/app && sha256sum -c calc/SHA256SUMS giac/SHA256SUMS
```
