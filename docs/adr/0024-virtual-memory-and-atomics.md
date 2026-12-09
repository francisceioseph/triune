# ADR-0024: Translate addresses through three levels of page tables of 2187-tryte pages, and add LR/SC

- **Status:** Accepted
- **Date:** 2026-12-09
- **Affects:** spec chapters 3, 5, 7, 8 and 10, TVM, TAS, the reference model, conformance tests

## Context

Milestone M3 ends with a monitor that runs a user program in its own address space ([roadmap](../architecture/roadmap.md#m3-privileged-architecture)). That needs address translation, which chapter 8 defines on top of the modes, CSRs and traps of chapter 7 ([ADR-0023](0023-privileged-architecture.md)). Chapter 3 left two questions for it: the page size and the atomic instructions ([§3.5](../../spec/03-memory-model.md#35-open-questions)).

The project owner settled these points in a round of questions:

- pages of 3⁷ = 2 187 trytes;
- three levels of page tables, each translating 6 trits of the page number, for virtual addresses of 25 trits;
- physical addresses of 25 trits too, so that a page-table entry holds an 18-trit page number and 9 trits of flags;
- the flags of RISC-V: valid, read, write, execute, user, global, accessed, dirty, and one reserved trit;
- software keeps the accessed and dirty flags: the hardware raises a page fault instead of setting them;
- splitting the address space by sign (negative for the kernel) is a convention of the kernel, not a rule of the hardware;
- load-reserved and store-conditional as the atomic instructions.

This ADR records those choices and proposes the details below them: where a page starts and ends, the layout of `satp` and of an entry, the walk, the page-fault codes, `SFENCE.VMA`, and the encoding and rules of `LR.W` and `SC.W`.

## Decision

### Pages

- A **page** is 3⁷ = 2 187 trytes. Page *n* holds the addresses *n* × 3⁷ … *n* × 3⁷ + 2 186. The **page number** of address *a* is ⌊*a* / 3⁷⌋, and its **offset** is *a* mod 3⁷, in 0 … 2 186 (Euclidean, as in [§3.3](../../spec/03-memory-model.md#33-alignment)).
- So a page starts at a multiple of 3⁷, and an aligned word or instruction never spans two pages.

### Virtual addresses

- Translation applies in modes S and U when `satp` selects it. Mode M always uses physical addresses.
- A virtual address is **valid** when its page number fits 18 trits: |⌊*a* / 3⁷⌋| ≤ 193 710 244. That is the range −423 644 303 628 … 423 644 305 814: the 25-trit range shifted up by 1 093. Any other address raises a page fault.
- The page number is split into three 6-trit **indices**, each in −364 … 364: VPN[2] = trits t12–t17 (the root table), VPN[1] = t6–t11, VPN[0] = t0–t5.

### `satp`

- A new S read-write CSR, `satp`, number `0h021` (= 55).
- t0–t17: the page number of the root table (any value). t26: **MODE**, 0 = no translation, 1 = three-level translation; T stores 0. The trits t18–t25 read 0.

### Page tables and entries

- A **table** is one page of 729 entries of one word each. The entry for index *i* of the table in page *p* is at *p* × 3⁷ + 3 × (*i* + 364), so index −364 is the first word of the page and index 364 the last.
- An **entry** (PTE) is a word. t9–t26: the physical page number (PPN), 18 trits. t0–t8: the flags `V` (t0), `R` (t1), `W` (t2), `X` (t3), `U` (t4), `G` (t5), `A` (t6), `D` (t7) and a reserved trit (t8). Each flag is 0 or 1. So an entry equals 9 × (the page's physical address) + the flags.
- An entry is **invalid** if `V` ≠ 1, any flag is T, the reserved trit is not 0, or `W` = 1 with `R` = 0. An entry with `R` = `W` = `X` = 0 is a **pointer** to the next table, and its `U`, `A` and `D` must be 0. Any other valid entry is a **leaf**. A leaf at level 1 or 2 maps a superpage of 3¹³ or 3¹⁹ trytes; its PPN must then end in 6 or 12 zero trits.
- `G` is kept for address-space identifiers and has no effect yet.

### Permissions, `SUM` and `MXR`

- A fetch needs `X`, a load needs `R` (or `X` when `MXR` = 1), a store needs `W`.
- In U, the leaf needs `U` = 1. In S, a leaf with `U` = 1 can never be fetched from, and can be loaded from or stored to only when `SUM` = 1.
- `mstatus` gets two new fields, both 0 or 1 and both shown in `sstatus`: t8 = `SUM` (supervisor may access user pages), t9 = `MXR` (loads from execute-only pages).
- A leaf with `A` = 0, or a store to a leaf with `D` = 0, raises a page fault. The supervisor sets the flag and returns.

### Page faults

- Three exceptions take codes 14, 15 and 16: *instruction-page-fault*, *load-page-fault* and *store-page-fault*. `xtval` holds the virtual address. `medeleg` trits 14 to 16 become delegable fields.
- Reading an entry from an address with nothing behind it raises the *access fault* of the access (instruction, load or store), with the virtual address in `xtval`. Whenever translation applies, every address in `xtval` is virtual.
- Checks happen in this order: alignment, translation, access, octet values. An octet access of chapter 6 that spans two pages translates each tryte in address order, and faults at the first tryte that fails.

### `SFENCE.VMA`

- `SFENCE.VMA rs1`, opcode `0h99` (= 252), R format with `rd` = `rs2` = 0 and `fn` = 0. It raises *illegal-instruction* in U.
- An implementation MAY cache translations. After software changes `satp` or an entry, the change is guaranteed to apply only after an `SFENCE.VMA`. With `rs1` = `r0` it covers every address; otherwise the page that holds x[rs1]. TVM caches nothing, so it is a no-op there.
- `rs2` is kept for an address-space identifier, as in RISC-V.

### `LR.W` and `SC.W`

- Class 8 holds the atomic accesses, mirrored as loads and stores are: `LR.W` = `0h83` (= 219), `SC.W` = `0hR3` (= −213). Both use the R format, with the address in `rs1` and no offset.
- `LR.W rd, (rs1)` loads a word like `LW` and makes a **reservation** on its physical address.
- `SC.W rd, rs2, (rs1)` first checks the address as `SW` does (alignment, a store translation, access). Then, if the hart holds a reservation on that physical address, it stores x[rs2] and writes 0 to `rd`; otherwise it stores nothing and writes 1 to `rd`. Either way the reservation ends.
- A reservation also ends when the hart takes a trap, when the environment services an `ECALL`, and when any store writes a tryte of the reserved word.
- `LR.W` and `SC.W` belong to the base instruction set and are available in every mode.

### Reference model

`tref` models `LR.W` and `SC.W`, so the base conformance suite checks them in lockstep with TVM. Like the rest of chapter 7, translation and `SFENCE.VMA` run on TVM only.

## Alternatives considered

### Offsets as balanced trits

The low 7 trits of an address, read as a balanced number, would give offsets −1 093 … 1 093 and pages centered on multiples of 3⁷. But a word at *a* occupies *a*, *a* + 1 and *a* + 2 ([§3.2](../../spec/03-memory-model.md#32-multi-tryte-values)), and for *a* = 1 092 the last tryte, 1 094, falls in the next page. Every aligned word access would need two translations. Euclidean offsets keep pages a multiple of 3 long and starting at a multiple of 3, so words never cross. The price is that valid virtual addresses are the 25-trit range shifted by 1 093.

### Requiring trits t25 and t26 to be 0

The natural "25-trit" rule. With Euclidean offsets the page number of −1 is −1, and of the most negative 25-trit address it does not fit 18 trits. Defining validity by the page number keeps the walk free of special cases.

### Hardware that sets `A` and `D`

Saves a page fault the first time a page is touched or written. But the walk would write memory, which makes it harder to emulate and to specify. RISC-V allows both; the owner chose faults.

### Atomic read-modify-write instructions

An `AMOADD` or `AMOSWAP` family, or compare-and-swap, needs one instruction per operation. `LR`/`SC` builds all of them with a loop, which is enough for a single hart and teaches the classic pattern.

### An offset in `LR.W`

`LR.W` could take the I format of `LW`. `SC.W` needs three registers and no room is left for an offset, so both use the R format and the same addressing.

### Address-space identifiers

An ASID in `satp` lets a TLB keep the entries of several processes. TVM has no TLB, and the M3 demo has one user program. The trits t18–t25 of `satp` and `rs2` of `SFENCE.VMA` stay free for it.

## Consequences

- Chapter 8 is new. Chapter 3 closes two open questions. Chapter 5 lists class 8. Chapter 7 gains `satp`, `SUM`, `MXR` and the page-fault codes. Chapter 10 gains the new instructions.
- The kernel of M4 can give each process its own address space, and the sign split of [§3.1](../../spec/03-memory-model.md#31-address-space) becomes a convention it chooses.
- `SC.W` reports failure as 1 and success as 0, so a retry loop is one `B3` or `BNE` against `r0`.
- Every TVM memory access now goes through translation, which costs speed in S and U. M, and so the minimal environment and `tricc` programs, runs as before.
- Translation and `SFENCE.VMA` are checked only by their own tests and the conformance suite on TVM.
