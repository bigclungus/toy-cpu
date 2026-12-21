# Assembly and I/O implementation notes

The design discussed in December 2026 is implemented. See the [assembly reference](../README.md#assembly-grammar) for the current syntax and device behavior.

The browser assembler first strips comments, expands data strings and lays out words, then resolves case-insensitive labels and device aliases with cycle detection, and finally encodes the resolved statements. Address-setting directives are numeric only, which keeps layout independent of label resolution. Device declarations precede all labels and assembler directives as well as instructions. Devices may refer to forward labels or other device aliases, but duplicate mapped addresses, cycles, and collisions with explicitly emitted words are errors.

The core Rust `Memory` routes reads and writes to mapped devices. CPU instructions and instruction fetch use this path, while the browser inspector uses a separate device state accessor. The browser loads the zero-filled program first and then maps declared devices, so gaps may contain devices without being treated as explicit code or data. Load / reset creates a fresh session and zero-initialized devices.
