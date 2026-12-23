# Toy CPU

A minimal Rust CPU with registers `S`, `A`, `B`, `C`, an instruction pointer, and unified word-addressed memory. Try the [browser interface](https://apps.clung.us/toy-cpu/).

## Instructions

| Mnemonic | Syntax | Effect |
| --- | --- | --- |
| `NOP` | `NOP` | Advance PC without changing registers or memory. |
| `HALT` | `HALT` | Stop until reset; PC stays on HALT, and interrupts cannot wake the CPU. |
| `MOVI` | `MOVI reg, imm22` | Set the register to the immediate. |
| `MOV` | `MOV reg, reg` | Copy the second register to the first. |
| `ADD` | `ADD reg, reg` | Checked unsigned addition into the first register; fault on overflow. |
| `SUB` | `SUB reg, reg` | Subtract the second register from the first; fault on unsigned underflow. |
| `MUL` | `MUL reg, reg` | Checked unsigned multiplication into the first register; fault on overflow. |
| `DIV` | `DIV reg, reg` | Unsigned integer division into the first register, discarding the remainder; division by zero faults without changing state. |
| `SHL` | `SHL reg, reg` | Logical left shift of the first register by the second; discarded bits are lost, counts of 32 or more yield 0. |
| `SHR` | `SHR reg, reg` | Logical right shift of the first register by the second, filling with zeros; counts of 32 or more yield 0. |
| `ROL` | `ROL reg, reg` | Rotate the first register left by the second modulo 32. |
| `ROR` | `ROR reg, reg` | Rotate the first register right by the second modulo 32. |
| `AND` | `AND reg, reg` | Bitwise AND the registers, storing the result in the first. |
| `OR` | `OR reg, reg` | Bitwise OR the registers, storing the result in the first. |
| `XOR` | `XOR reg, reg` | Bitwise XOR the registers, storing the result in the first. |
| `LOAD` | `LOAD reg, reg` | Read memory at the address in the second register into the first. |
| `STORE` | `STORE reg, reg` | Write the second register to memory at the address in the first. |
| `CMP` | `CMP reg, reg` | Set S bit 0 if the registers are equal, otherwise clear it, preserving other bits. |
| `PUSH` | `PUSH reg` | Push the starting register value; `PUSH SP` pushes the old SP. |
| `POP` | `POP reg` | Pop into the register; for `POP SP`, the popped value replaces the incremented SP. |
| `CALL` | `CALL addr` | Push the next PC and jump to addr. |
| `RET` | `RET` | Pop PC and jump directly; an out-of-memory address faults without popping. |
| `ENABLEINT` / `DISABLEINT` | `ENABLEINT` / `DISABLEINT` | Set or clear S bit 2, enabling or disabling interrupts. |
| `IRET` | `IRET` | Restore S and PC from the interrupt stack frame and leave the handler; faults outside a handler or on invalid frame. |
| `JMP` | `JMP addr` | Jump unconditionally. |
| `JE` | `JE addr` | Jump if S bit 0 is set. |
| `JNE` | `JNE addr` | Jump if S bit 0 is clear. |
| `JO` | `JO addr` | Jump if S bit 1 (overflow/underflow) is set. |

## Directives

| Directive | Syntax | Effect |
| --- | --- | --- |
| `@asm:stack` | `@asm:stack` | Enable the downward-growing stack, reserving addresses 31744 to 32767; once only, after I/O declarations and before code, labels or other directives. |
| `@asm:address` | `@asm:address number` or `#number` | Set the address for subsequent words, initially 0. Numeric only, 0 to 32767; no space after `#`. Cannot move backwards or overlap earlier words. Gaps are zero-filled. Emits no words. |
| `@asm:data` | `@asm:data value, ...` | Emit one or more sequential words from numbers, labels, ASCII characters or strings. A string emits one word per character, without a terminator. `WORD` is not supported. |
| `@io:lamp` | `@io:lamp name, device_addr` | Declare a named write-only lamp. Writing 0 turns it off; any other value turns it on. Reading it faults without advancing PC. |
| `@io:switch` | `@io:switch name, device_addr[, handler]` | Read-only switch, 0 or 1; changes latch an interrupt if a handler is specified. Writes fault. |
| `@io:textout` | `@io:textout name, device_addr, width` | Write-only fixed display of `width` cells at consecutive addresses. Store printable ASCII (32 to 126) to replace a cell, or 0 to clear it. Other values and reads fault. |
| `@io:textin` | `@io:textin name, device_addr[, handler]` | Read-only single-character input. Send one printable ASCII character, or empty for newline. New input is dropped while occupied. LOAD consumes it, or returns 0 when empty; writes fault. Interrupt pending while unread if a handler is specified. |

## Term definitions

| Term | Meaning |
| --- | --- |
| Statement | One instruction, directive, or comment per line. Outside quotes, `;` starts a comment. Directives start with `@`, except the `#` address shorthand. Operands are comma-separated; mnemonics and register names are case insensitive. |
| `reg` | Register `S`, `A`, `B`, `C`, `PC`, or `SP`, including a register holding an address. All are readable and writable. |
| `number` | Unsigned decimal, `0x` hexadecimal, or `0b` binary. Prefixes and hex digits are case insensitive. |
| `imm22` | Number from 0 to 4,194,303, an ASCII character literal, or a label address. |
| `addr` | Jump target: number from 0 to 32767, ASCII character literal, or label address. |
| `word32` | Raw unsigned word from 0 to 4,294,967,295. |
| `value` | A `word32` number, label address, ASCII character literal, or string for `@asm:data`. |
| Label / `name` | Case-insensitive identifier matching `[a-zA-Z_][a-zA-Z0-9_]*`. Define `loop:` on its own or before a statement; it marks the current address, even before an address directive. Device names share this namespace. Jumps, `MOVI`, data and device addresses accept forward or backward labels. Duplicate or unknown labels are errors. |
| Literals | Character literals like `'a'` contain exactly one ASCII character; strings like `"a, b; c"` are allowed only in `@asm:data`. `\0` and `\n` represent ASCII 0 and 10. Other backslashes are literal; quotes cannot be escaped and protect commas and semicolons. Empty and non-ASCII literals are errors. |
| `device_addr` | Number from 0 to 32767 or label alias, not `#number` or a character literal. Device declarations precede code and assembler directives. Device ranges cannot overlap each other, explicit code, data or stack; zero-filled gaps are allowed. Reset clears device state. Fetches obey device read rules; failed instructions do not consume input. |
| Interrupts | Optional `handler` is an integer address or forward/backward label in loaded memory, not a device; requires `@asm:stack`. Lowest device address wins. Switch changes coalesce; input is pending while unread. Before fetch, enabled entry atomically pushes PC then S, clears S bit 2 and jumps to handler. No nesting even if re-enabled. Entry counts as one Step; handler saves other registers. `IRET` restores S then PC. Stack faults leave state unchanged. Finished programs and faults do not restart automatically. |
| Program slots | The working draft is saved in browser local storage; four numbered slots can be explicitly saved and opened. Storage is local to this browser and can be cleared. |
| SP / stack | SP starts at 32768 with a stack, otherwise 0. Stack operations require the directive and validate SP between 31744 and 32768: push at 31744 overflows, pop at 32768 underflows. Faults leave state unchanged. They preserve flags except POP S. Ordinary memory operations can overwrite stack words. Devices, explicit code and data cannot occupy the reserved range. |
| Memory / PC | 32,768 32-bit word addresses shared by program and data; stores can overwrite code. Ordinary instructions write their result then advance PC by one, including when writing PC. Jumps, CALL and RET set PC directly. Invalid memory access or instruction encoding stops without advancing PC. Zero is not a valid instruction. |
| Load / Step / Run | Load resets the CPU and loads the program; editing requires loading again. Step executes one instruction. Run stops on HALT, an error or when PC reaches or passes the end of the loaded program. HALT requires Load / reset before running again. |
| Arithmetic fault / S bit 1 | ADD or MUL overflow or SUB underflow stops execution, sets S bit 1, leaves the destination otherwise unchanged, and advances PC. If S is the destination, its flag bit still changes. Step or Run resumes at the next instruction. Successful ADD, SUB, MUL and DIV clear bit 1, including when S is the destination. Division by zero stops without changing state, including PC and flags. Other instructions, including shifts and rotates, preserve bit 1 unless they write S. |

## Building the browser app

Use Node.js 24, pnpm 11, Bash and stable Rust with Cargo on your PATH.
From the repository root, run

```sh
rustup target add wasm32-unknown-unknown
pnpm install --frozen-lockfile
pnpm typecheck
pnpm build
```

The build compiles the TypeScript modules, tests and HTTP server into
`build/`, builds the Rust WebAssembly module and stages the runtime files
in `dist/`. Serve `dist/` over HTTP to try the page locally, for example
with `python3 -m http.server --directory dist 8000`. Rebuild after edits.

Run both Rust test suites and the browser logic tests with

```sh
cargo test --locked
cargo test --locked --manifest-path web/Cargo.toml
pnpm test
```

`pnpm test` rebuilds first and runs the compiled tests in Node against
the same modules and WASM used by the page. On the Clungus host, publish
a successful build with `clungus-app publish toy-cpu dist`.
