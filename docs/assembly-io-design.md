# Assembly and I/O design notes

**Design only. The proposed changes are not implemented in the current assembler or browser.** The [current reference](../README.md#assembly-grammar) describes syntax that works today. This document records the design discussed through December 21, 2026; it is not an implementation announcement.

## Source and preprocessing

The language distinguishes instructions (CPU operations), directives (assembler or environment commands, not CPU instructions), and comments. Labels identify addresses and can appear alone or before a statement. Directives can emit words: the existing `WORD` already does so. The proposed general syntax is `@category:name arg1, arg2`, with comma-separated arguments. Instructions start with letters, directives normally start with `@`, and `#` is a convenience exception. Whitespace may precede a statement.

A pipeline of preprocessing passes can expand syntactic sugar and directives and resolve label aliases before the assembler consumes the result. The gutter must account for a single source line occupying multiple addresses.

## Proposed assembler syntax

* `#123` remains a numeric-only alias for `@asm:address 123`. The long form is also numeric-only. The existing monotonic address and zero-filled gap rules still apply.
* Replace `WORD` with `@asm:data`. It takes one or more comma-separated values and emits one word per value in order. Values can be unsigned decimal, hexadecimal, or binary integers, ASCII character literals such as `'a'`, label addresses, or strings. For example, `@asm:data 10, 20, 30` at address 1 fills addresses 1, 2, and 3.
* A string is sugar for its ASCII characters: `@asm:data "a, b; c"` emits the ASCII value of every character, including the comma, spaces, and semicolon. Quotes protect commas and semicolons from argument and comment parsing. There are no escapes; an empty string and non-ASCII characters are errors. To include a double quote in data, use a character argument such as `@asm:data "a double quote: ", '"'`. No terminator is implied. Strings cannot be used where an instruction takes only one immediate, such as `MOVI`.
* Labels match `[a-zA-Z_][a-zA-Z0-9_]*`, are case insensitive, and name absolute word addresses. Instruction labels and device names share a namespace. Labels can be used where addresses are accepted and as data values and `MOVI` immediates, with the explicit exception that `#` and `@asm:address` require numeric literals. Unknown and duplicate labels are errors.

## Proposed memory-mapped I/O

Declare devices at the start of the program, using a label-style name and an address without `#`:

```asm
@io:lamp indicator, 12378
@io:switch button, 12379
MOVI A, indicator
MOVI B, 1
STORE A, B
```

Each device occupies one word address in the existing 0 to 32767 space. A device name is a label for its address and appears beside its control in the browser. Device addresses can refer to labels when they resolve without cycles. Reject duplicate mapped addresses and explicit code or data placed at a mapped address. Gaps created by address directives are not explicit code or data.

* A lamp is write-only: zero turns it off and any nonzero word turns it on. Reading it faults.
* A switch is read-only: it reads as 0 or 1. Writing it faults.
* Both start at 0 when the program is loaded or reset. The browser creates controls for declared devices. The Rust/WASM memory access path must route accesses to devices; drawing controls alone is insufficient.

For compatibility, programs using `WORD` will need to be updated once the replacement is implemented. Current syntax and behavior remain unchanged until then.
