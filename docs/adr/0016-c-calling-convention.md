# ADR-0016: Adopt the draft register roles as the C calling convention

- **Status:** Proposed
- **Date:** 2026-12-09
- **Affects:** spec chapters 2 and 11, assembler, C compiler, libc

## Context

TISA gives no register a special role except `r0` ([§2.1](../../spec/02-programmer-model.md#21-general-purpose-registers)). Roles such as stack pointer, return address and arguments are left to the ABI. Spec [§2.3](../../spec/02-programmer-model.md#23-abi-conventions-informative) lists a draft convention, and the assembler already uses its register names. C code compiled separately, and hand-written assembly linked with it, needs the convention fixed. It must also say how values that do not fit one register are passed: 64-bit integers, which are pairs of 32-bit halves ([ADR-0010](0010-64-bit-values-as-32-bit-pairs.md)), and structures.

## Decision

The register roles of the §2.3 draft become the normative convention, unchanged:

| Registers | Names | Role | Preserved across a call |
|-----------|-------|------|:-----------------------:|
| `p1` | `ra` | return address | no |
| `p2` | `sp` | stack pointer | yes |
| `p3`, `p4` | `gp`, `tp` | global and thread pointer, reserved | yes (not changed) |
| `p5`–`p10` | `a0`–`a5` | arguments and return values | no |
| `p11`–`p13`, `n11`–`n13` | `t0`–`t5` | temporaries | no |
| `n1`–`n10` | `s0`–`s9` | saved registers; `s0` is the frame pointer when one is used | yes |

Values are passed as follows:

- Arguments are assigned to `a0`–`a5` from left to right. A scalar takes one register, holding its value within the range of its type.
- A 64-bit value takes two consecutive registers, low half first, with no alignment to an even register. If only `a5` is left, the low half goes in `a5` and the high half on the stack.
- Arguments that do not fit in the registers go on the stack, one 3-tryte word per register they would have taken, at `sp`, `sp + 3`, … at the time of the call. Each word holds what the register would have held.
- A structure or union of at most 8 octets whose members are all binary types is passed as the unsigned integer formed by its octets, with padding octets taken as 0: in one register if it has at most 4 octets, otherwise as a 64-bit pair. Any other structure or union is copied by the caller and passed by its address.
- A value is returned in `a0`, or in `a0` and `a1` (low, high) if it is 64 bits wide or a structure of 5 to 8 octets. A structure returned any other way is written to memory whose address the caller passes as a hidden first argument. The callee returns that address in `a0`.
- Variadic arguments follow the same rules. A variadic function can store `a0`–`a5` in the six words just below the incoming stack arguments, so that all its arguments are contiguous words.
- The stack grows down. `sp` is a multiple of 24 at every call ([ADR-0015](0015-c-data-model.md)).

## Alternatives considered

### Eight argument registers

Taking `a6` and `a7` from the temporaries would pass more arguments in registers, which helps when 64-bit values take pairs. But it would change the register table that the assembler and existing programs already use, and leave only four temporaries.

### Arguments on the stack as octets

The stack area could store each argument in its memory format: an `int` as 4 octets at a multiple of 4. A variadic function could then find its arguments as `va_arg` reads them from memory. But it would need conversion code at every call, and the saved argument registers would not be laid out the same way. A word per register keeps the stack area an image of the registers.

### Splitting no 64-bit value

Putting the whole value on the stack when only `a5` is left is simpler for a callee with fixed arguments. But a variadic callee would then find a gap between `a5` and the stack area. Splitting keeps every argument list contiguous, as RV32 does.

## Consequences

- The assembler's register names keep their meanings. Spec §2.3 now points to chapter 11.
- Argument and return registers hold values in range, so a callee never needs to wrap its inputs.
- Small binary structures travel in registers, but building the integer from a structure's octets costs some instructions, since there is no 3-, 5-, 6- or 7-octet load.
- Since 19 683 is odd, the `sp` of the minimal environment ([§9.3](../../spec/09-platform.md#93-reset-state)) is not a multiple of 24. Start-up code must round it down before calling C.
