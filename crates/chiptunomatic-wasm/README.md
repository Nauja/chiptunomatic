# chiptunomatic-wasm

WebAssembly bindings for [`chiptunomatic`](https://crates.io/crates/chiptunomatic), which turns any file into a chiptune. They power the [web version](https://nauja.github.io/chiptunomatic).

The song is composed piece by piece: `IncrementalSynthesizer` receives the bytes of a file and returns the audio they produce, so that it can be played before the whole file is read.

This crate is made to be built with [`wasm-pack`](https://github.com/rustwasm/wasm-pack) from the [repository](https://github.com/Nauja/chiptunomatic), not used as a Rust dependency:

```sh
wasm-pack build crates/chiptunomatic-wasm --target web
```

From Rust, use the `chiptunomatic` library directly.
