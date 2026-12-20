# Toy CPU

A minimal Rust library for a CPU with three registers, an instruction pointer, and unified word-addressed memory. `Word` is currently `u32`.

Memory contains 32 chunks of 1024 words. Unallocated chunks read as zero and take only an optional pointer each. Cloning a CPU shares allocated chunks using `Arc`; a write copies only the affected shared chunk. Writing zero to an unallocated chunk does not allocate it. Reads and writes outside the memory range return `MemoryAccessError`.

Instructions implement `Instruction` and return a new CPU without modifying the input. The only instruction so far is `Nop`, which advances `pc` by one word with wrapping arithmetic. There is no fetch, decoding, execution loop, halt state, or separate program counter handling yet.

Run `cargo test` to check the implementation.

## Browser interface

The separate `web` crate depends on the CPU library, not the other way around. It provides a WebAssembly adapter, a minimal word encoding for `NOP`, and an execution session. The HTML and JavaScript provide an editor and controls. This browser-specific format is not an instruction set or decoder in the core library.

Build and serve the UI with Rust, Node.js and npm installed:

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --manifest-path web/Cargo.toml --target wasm32-unknown-unknown
cp web/target/wasm32-unknown-unknown/release/toy_cpu_web.wasm web/
npx --yes http-server web -p 8080
```

Open http://localhost:8080/ in a browser. Write one `NOP` per line; comments start with `;`. Load resets the CPU and copies the program into unified memory, Step executes one instruction, and Run executes until the end of the loaded program. Editing requires loading again. `NOP` is the only instruction currently available; the UI does not invent register or memory operations.

Run `cargo test --manifest-path web/Cargo.toml` to test the adapter. The generated WebAssembly file is not checked in, so build it before serving the UI.
