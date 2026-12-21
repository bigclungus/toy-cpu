# Toy CPU

A minimal Rust library for a CPU with a status register `s`, general-purpose registers `a`, `b`, `c`, an instruction pointer, and unified word-addressed memory. All registers use `Word`, currently `u32`. Try the [browser interface](https://apps.clung.us/toy-cpu/) or see the [assembly reference](#assembly-grammar).

<details>
<summary>CPU internals and instruction encoding</summary>

Memory contains 32 chunks of 1024 words. Unallocated chunks read as zero and take only an optional pointer each. Cloning a CPU shares allocated chunks using `Arc`; a write copies only the affected shared chunk. Writing zero to an unallocated chunk does not allocate it. Reads and writes outside the memory range return `MemoryAccessError`.

Instructions implement `Instruction` and return a new CPU without modifying the input. Instructions advance `pc` by one word with wrapping arithmetic except when a jump is taken. There is no built-in fetch/execution loop or halt state. `Nop` retains its existing behavior and encoded value.

## Single-word instruction encoding

The core library provides `EncodedInstruction::encode` and `EncodedInstruction::decode`. Instructions occupy one 32-bit word, with the least significant bit numbered 0:

| Bits | Purpose |
| --- | --- |
| 0 to 7 | Opcode |
| 8 to 9 | Destination register (A = 0, B = 1, C = 2, S = 3) |
| 10 to 11 | Source register for register instructions |
| 10 to 31 | Unsigned immediate for `MoveImmediate` |
| 8 to 31 | Absolute address for jumps (0 to 32767) |
| 12 to 31 | Reserved, must be zero for register instructions |

| Opcode | Instruction | Effect |
| --- | --- | --- |
| 1 | `Nop` | No register or memory changes; all other bits must be zero. |
| 2 | `MoveImmediate { dst, value }` | Set `dst` to an unsigned 22-bit immediate. |
| 3 | `Move { dst, src }` | Copy `src` to `dst`. |
| 4 | `Add { dst, src }` | Checked unsigned addition, with overflow flag and fault. |
| 5 | `Subtract { dst, src }` | Checked unsigned subtraction, with underflow flag and fault. |
| 6 | `Load { dst, src }` | Read memory at the word address in `src` into `dst`. |
| 7 | `Store { dst, src }` | Write `src` to memory at the word address in `dst`. |
| 8 | `Compare { dst, src }` | Set S bit 0 if equal, clear it otherwise, preserving other bits. |
| 9 | `Jump` with `Always` | Jump to the absolute word address. |
| 10 | `Jump` with `Equal` | Jump if S bit 0 is set, otherwise advance. |
| 11 | `Jump` with `NotEqual` | Jump if S bit 0 is clear, otherwise advance. |
| 12 | `And { dst, src }` | Bitwise AND into `dst`. |
| 13 | `Or { dst, src }` | Bitwise OR into `dst`. |
| 14 | `Xor { dst, src }` | Bitwise XOR into `dst`. |
| 15 | `Jump` with `Overflow` | Jump if S bit 1 is set, otherwise advance. |

Encoding rejects immediates above 4,194,303 and jump targets beyond memory; decoding rejects unknown opcodes and nonzero reserved bits. Zero is not an instruction, so fetching from untouched memory produces a decode error. Directly executing `MoveImmediate` as a struct accepts a full `Word`; only its encoded form has the 22-bit limit. The encoding stays 32 bits if `Word` is widened later, with any upper bits rejected. Full-width immediates and a halt instruction are not defined yet.

Operands are read from the input CPU, even when source and destination are the same register. On unsigned ADD overflow or SUB underflow, execution returns `InstructionExecutionError::ArithmeticOverflow` containing a faulted CPU: S bit 1 (`OVERFLOW_FLAG`) is set, the destination and memory are otherwise unchanged, and PC points to the next instruction. The caller must adopt this state to inspect or resume it. The browser stops Run on this fault; Step or Run resumes, allowing a following `JO` to branch. A successful ADD or SUB clears bit 1; other instructions preserve it unless they explicitly write S. When S is the arithmetic destination, the flag update happens after the destination write. CMP only updates bit 0. Loads and stores report `InstructionExecutionError::MemoryAccess` for invalid addresses and leave the input CPU unchanged. Program and data share memory, so stores can change instructions. Callers can fetch a word from memory at `pc`, decode it, and execute it through `Instruction`; decode and memory errors are separate from instruction execution errors.

Run `cargo test` to check the implementation.

</details>

## Browser interface

The separate `web` crate depends on the CPU library, not the other way around. Its WebAssembly adapter fetches and decodes instructions from unified memory. The browser provides an assembly editor, execution controls, register and memory inspection, and an instruction reference pane. When adding a CPU instruction, update the web assembler, adapter, reference pane and tests as well.

<details>
<summary>Build and serve locally</summary>

Build and serve the UI with Rust, Node.js and npm installed:

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --manifest-path web/Cargo.toml --target wasm32-unknown-unknown
cp web/target/wasm32-unknown-unknown/release/toy_cpu_web.wasm web/
npx --yes http-server web -p 8080
```

Open http://localhost:8080/ in a browser. Run `cargo test --manifest-path web/Cargo.toml` to test the adapter. The generated WebAssembly file is not checked in, so build it before serving the UI.

</details>

### Assembly grammar

Write one statement per line: an instruction, directive, or comment. `;` starts a comment outside quoted literals. Directives start with `@`, except the `#` address shorthand. Labels mark addresses, either on their own or before a statement. Mnemonics and register names are case insensitive. Operands are comma-separated. The following names are placeholders, not literal text:

| Placeholder | Meaning |
| --- | --- |
| `reg` | Register `S`, `A`, `B`, or `C`. A register containing an address is still written as `reg`. |
| `imm22` | Unsigned immediate from 0 to 4,194,303, an ASCII character literal, or a label address. |
| `addr` | Absolute word address from 0 to 32767, a character literal, or a label when used as a jump target. |
| `word32` | Raw unsigned word from 0 to 4,294,967,295. |

Numbers are unsigned decimal, `0x` hexadecimal, or `0b` binary. Prefixes and hexadecimal digits are case insensitive. Labels match `[a-zA-Z_][a-zA-Z0-9_]*` and are case insensitive. Define one with `loop:` on its own line or before a statement; it denotes the current address at that point, even before an address directive. Jump targets, `MOVI`, `@asm:data`, and device addresses may use forward or backward labels. Duplicate and unknown labels are errors. Address-setting directives must use numeric literals.

ASCII character literals such as `'a'` work as immediates and jump targets. `@asm:data` also accepts nonempty strings such as `"a, b; c"`, expanded into one word per character with no terminator. Commas and semicolons inside either kind of quote are literal. There are no escapes; use `'"'` for a double quote. Non-ASCII and empty literals are errors; strings are not valid in instructions.

| Mnemonic | Syntax | Effect |
| --- | --- | --- |
| `NOP` | `NOP` | Advance PC without changing registers or memory. |
| `MOVI` | `MOVI reg, imm22` | Set the register to the immediate. |
| `MOV` | `MOV reg, reg` | Copy the second register to the first. |
| `ADD` | `ADD reg, reg` | Checked unsigned addition; fault on overflow. |
| `SUB` | `SUB reg, reg` | Checked unsigned subtraction; fault on underflow. |
| `AND` | `AND reg, reg` | Bitwise AND the registers, storing the result in the first. |
| `OR` | `OR reg, reg` | Bitwise OR the registers, storing the result in the first. |
| `XOR` | `XOR reg, reg` | Bitwise XOR the registers, storing the result in the first. |
| `LOAD` | `LOAD reg, reg` | Read memory at the address in the second register into the first. |
| `STORE` | `STORE reg, reg` | Write the second register to memory at the address in the first. |
| `CMP` | `CMP reg, reg` | Set S bit 0 if the registers are equal, otherwise clear it, preserving other bits. |
| `JMP` | `JMP addr` | Jump unconditionally. |
| `JE` | `JE addr` | Jump if S bit 0 is set. |
| `JNE` | `JNE addr` | Jump if S bit 0 is clear. |
| `JO` | `JO addr` | Jump if S bit 1 (overflow/underflow) is set. |
| Directive `@asm:address` | `@asm:address number` or `#number` | Set the address for subsequent words; no space is allowed after `#`. Numeric only. |
| Directive `@asm:data` | `@asm:data value, ...` | Emit one or more raw words from numbers, labels, characters or strings. |
| Directives `@io:lamp`, `@io:switch` | `@io:lamp name, addr` | Declare a device before any code, labels or assembler directives. `@io:switch` uses the same arguments. |

`S` is readable and writable like the other registers. Instructions advance PC by one unless a jump is taken. ADD overflow and SUB underflow leave the destination unchanged, set S bit 1, advance PC, and stop execution. Step or Run can resume at the next instruction, for example `JO handler`. Successful ADD/SUB clear bit 1, even when S is the destination. Other instructions leave it alone unless they explicitly write S. Invalid memory accesses stop execution without advancing PC.

A directive such as `#1000` or `@asm:address 1000` sets the address of subsequent words. The initial address is 0. Address directives may equal the next free address, but may not move backwards or overlap earlier words, including after another address directive. Forward gaps contain zeros, which are not valid instructions if executed. Address directives emit no words; `@asm:data` emits one per value or string character. `WORD` is no longer supported. The editor gutter shows assembled addresses or ranges; a multiword data line is highlighted whenever the PC is within its range. Editing clears the highlight until the program is loaded again.

Load resets the CPU and copies the program into unified memory, Step executes one instruction, and Run executes until PC reaches or passes the end of the loaded program or an error occurs. Editing requires loading again. Stores can modify later instructions because memory is shared.

The browser's demo sums 5 through 1 in a loop using `CMP` and `JNE`, then uses `JMP` to skip an unwanted instruction and stores 15 at word address 100. Inspect address 100 after running it.

### Memory-mapped I/O

```asm
@io:lamp indicator, 12378
@io:switch button, 12379
MOVI A, button
LOAD B, A
MOVI A, indicator
STORE A, B
```

The browser creates a named lamp display and switch control for each declaration. Device names are case-insensitive labels in the same namespace as code labels. Addresses can be numeric or label aliases (including forward references); cyclic aliases, duplicate device addresses, and explicitly emitted code or data at a device address are errors. Zero-filled gaps do not count as emitted words. Devices occupy one word within addresses 0 to 32767.

A switch reads as 0 or 1 and can be toggled in the UI. A lamp is off when written 0 and on when written any nonzero value. Reading a lamp or writing a switch causes a memory fault without advancing PC, as does an out-of-range access. Both devices start off on Load / reset. The inspector shows device state without performing a CPU read. Instruction fetches obey device read rules too.

<details>
<summary>More about assembler preprocessing</summary>

The assembler lays out code and expands strings, resolves aliases with cycle detection, then encodes instructions and data. A device declaration must precede labels and assembler directives as well as instructions. Device addresses cannot use `#`.

</details>
