# 8. Virtual Memory and Atomic Access

**Status:** Draft. Decided in [ADR-0024](../docs/adr/0024-virtual-memory-and-atomics.md).

This chapter defines how addresses are translated through page tables, the page faults that translation raises, and the two instructions for atomic access, `LR.W` and `SC.W`. It builds on the modes, CSRs and traps of [chapter 7](07-privileged.md).

## 8.1 Overview

An address that an instruction computes is a **virtual address**. The address that reaches memory is a **physical address**.

- In mode M, and in S and U while `satp.MODE` is 0, a virtual address is used as the physical address.
- In S and U while `satp.MODE` is 1, every fetch, load and store **translates** its virtual address through the page tables (§8.5).

Translation is the same for every access, including the instructions of [chapter 6](06-binary-extension.md) and `LR.W`/`SC.W` (§8.9).

> **Note.** [§3.1](03-memory-model.md#31-address-space) suggests negative addresses for the kernel and positive ones for user programs. Translation does not require it: any page may map anywhere, and the split is a convention the kernel adopts.

## 8.2 Pages

A **page** is 3⁷ = 2 187 trytes. For an address *a*:

```
page(a)   = ⌊a / 3⁷⌋                 the page number
offset(a) = a − page(a) × 3⁷         0 ≤ offset(a) ≤ 2 186
```

Page *n* holds the addresses *n* × 3⁷ … *n* × 3⁷ + 2 186. Because 3⁷ is a multiple of 3, a page starts at a multiple of 3 and ends just before one, so an aligned word access or instruction fetch ([§3.3](03-memory-model.md#33-alignment)) never spans two pages.

**Example.** Address −1 is in page −1, at offset 2 186. Address `0h1000` (= 19683) starts page 9.

> **Rationale.** The low 7 trits of an address, read as a balanced number, would give offsets −1 093 … 1 093. A word at 1 092 would then end at 1 094, in the next page, and need two translations. Euclidean offsets avoid that. See [ADR-0024](../docs/adr/0024-virtual-memory-and-atomics.md).

## 8.3 Virtual addresses

When translation applies, a virtual address *a* is **valid** if its page number fits 18 trits:

```
|page(a)| ≤ (3¹⁸ − 1) / 2 = 193 710 244
```

That is, −423 644 303 628 ≤ *a* ≤ 423 644 305 814. Translating any other address raises a page fault (§8.8).

The page number of a valid address is split into three **indices**, each read as a balanced number in −364 … 364:

| Index | Trits of `page(a)` | Selects an entry in |
|-------|--------------------|---------------------|
| VPN[2] | t12–t17 | the root table |
| VPN[1] | t6–t11 | a level-1 table |
| VPN[0] | t0–t5 | a level-0 table |

**Example.** Address 1 000 000 is in page 457 = `0t1T0T0T1`, at offset 541. Its indices are VPN[2] = 0, VPN[1] = 1 and VPN[0] = −272 (since 457 = 1 × 729 − 272).

## 8.4 The satp register

`satp` (supervisor address translation and protection) is a read-write CSR of mode S, number `0h021` (= 55).

| Trits | Field | Values | Meaning |
|-------|-------|--------|---------|
| t0–t17 | `PPN` | any | the physical page number of the root table |
| t26 | `MODE` | 0, 1 | 0 = no translation, 1 = translation through three levels |

Trits t18–t25 read 0. As for every CSR ([§7.2](07-privileged.md#fields)), writing T to `MODE` stores 0.

## 8.5 Page tables

A **page table** is one page holding 729 **entries** (PTEs) of one word each. The entry for index *i* of the table in physical page *p* is the word at

```
pte(p, i) = p × 3⁷ + 3 × (i + 364)
```

so index −364 is the first word of the page and index 364 the last.

An entry holds:

| Trits | Field | Meaning |
|-------|-------|---------|
| t0 | `V` | valid |
| t1 | `R` | readable |
| t2 | `W` | writable |
| t3 | `X` | executable |
| t4 | `U` | accessible in U |
| t5 | `G` | global; reserved for address-space identifiers and ignored |
| t6 | `A` | accessed |
| t7 | `D` | dirty |
| t8 | | reserved, MUST be 0 |
| t9–t26 | `PPN` | a physical page number |

Each flag is 0 or 1. Since the `PPN` starts at t9, an entry equals 9 × (the physical address of the page) + the flags.

An entry is **invalid** if any of these holds:

- `V` ≠ 1;
- a flag is T, or t8 ≠ 0;
- `W` = 1 and `R` = 0.

A valid entry with `R` = `W` = `X` = 0 is a **pointer** to the table in page `PPN`. A pointer MUST have `U` = `A` = `D` = 0; otherwise it is invalid. Any other valid entry is a **leaf**: it maps a page, or at level 1 or 2 a **superpage** of 3¹³ or 3¹⁹ trytes.

## 8.6 Translation

To translate virtual address *va* for an access of kind *k* (fetch, load or store):

```
if va is not valid (§8.3):  page fault
vpn ← page(va);  off ← offset(va)
p ← satp.PPN
for level ← 2, 1, 0:
    e ← M3(pte(p, VPN[level]))             a physical access
    if e is invalid:  page fault
    if e is a leaf:   go to leaf
    p ← e.PPN                              a pointer
page fault                                 a pointer at level 0

leaf:
    check the permissions of §8.7:         page fault if they fail
    if level > 0 and the low 6 × level trits of e.PPN are not all 0:  page fault
    if e.A = 0, or k is a store and e.D = 0:  page fault
    ppn ← e.PPN + (the value of trits t0 … t(6 × level − 1) of vpn)
    the physical address is ppn × 3⁷ + off
```

- Reading an entry from an address with no memory behind it raises the **access fault** of the access: *instruction-access-fault*, *load-access-fault* or *store-access-fault*.
- Translation never writes memory.
- For a superpage, the low trits of `PPN` are 0, so the addition replaces them with the low trits of `vpn`.

**Example.** Take the address of §8.3, 1 000 000, and tables in physical pages 10, 11 and 12, which start at 21 870, 24 057 and 26 244. `satp` = `0h90000000A` (= 2541865828339): `MODE` = 1 and `PPN` = 10.

| Level | Index | Entry at | Entry | Meaning |
|------:|------:|---------:|-------|---------|
| 2 | 0 | 22 962 | `0hB001` (= 216514) | `V`, pointer to page 11 |
| 1 | 1 | 25 152 | `0hC001` (= 236197) | `V`, pointer to page 12 |
| 0 | −272 | 26 520 | `0hD43D` (= 258889) | page 13, flags `0t11010111` (= 3010): `V R W U A D` |

The leaf maps page 457 to physical page 13, which starts at 28 431, so the physical address is 28 431 + 541 = 28 972.

## 8.7 Permissions

A leaf allows an access of kind *k* in mode *m* when both of these hold:

| Kind | Requires |
|------|----------|
| fetch | `X` = 1 |
| load | `R` = 1, or `X` = 1 and `MXR` = 1 |
| store | `W` = 1 |

| Mode | Requires |
|------|----------|
| U | `U` = 1 |
| S | `U` = 0; or, for a load or store, `SUM` = 1 |

`SUM` and `MXR` are fields of `mstatus`, shown in `sstatus` ([§7.3](07-privileged.md#mstatus-and-sstatus)):

| Trit | Field | Values | Meaning |
|-----:|-------|--------|---------|
| t8 | `SUM` | 0, 1 | S may load from and store to pages with `U` = 1 |
| t9 | `MXR` | 0, 1 | loads may read pages with `X` = 1 and `R` = 0 |

> **Note.** S can never execute from a page with `U` = 1. With `SUM` = 0, the kernel cannot touch user memory by accident: it must set `SUM` around the code that copies to and from user buffers.

## 8.8 Accessed and dirty

The hardware never writes an entry. Instead, a leaf with `A` = 0 raises a page fault for any access, and a leaf with `D` = 0 raises one for a store. The supervisor sets the flag, executes `SFENCE.VMA` (§8.10) and returns to the instruction, which then completes.

> **Rationale.** A walk that writes memory is harder to specify and to emulate, and a supervisor that tracks accessed and dirty pages needs the fault anyway to count them. RISC-V allows either behavior.

## 8.9 Page faults and the order of checks

| Code | Exception | Raised by | `xtval` |
|-----:|-----------|-----------|---------|
| 14 | *instruction-page-fault* | a fetch whose translation fails | the virtual address |
| 15 | *load-page-fault* | a load or `LR.W` whose translation fails | the virtual address |
| 16 | *store-page-fault* | a store or `SC.W` whose translation fails | the virtual address |

`medeleg` trits 14, 15 and 16 are fields with values 0 and 1, so the page faults can be delegated to S ([§7.5](07-privileged.md#75-where-a-trap-goes)).

While translation applies, every address written to `xtval` is virtual. This includes the access faults: `xtval` holds the virtual address of the first tryte that could not be accessed, or of the tryte whose entry could not be read.

A memory access performs its checks in this order, and stops at the first that fails:

1. alignment ([§3.3](03-memory-model.md#33-alignment));
2. translation of every tryte, in address order;
3. access to every tryte ([§3.1](03-memory-model.md#31-address-space));
4. octet values, for the octet loads of [§6.10](06-binary-extension.md#610-exceptions).

As before, a faulting access writes nothing ([§5.10](05-base-instructions.md#510-exceptions)).

> **Note.** Only the octet accesses of chapter 6, which need no alignment, can span two pages. Their trytes may then go to two unrelated physical pages.

## 8.10 SFENCE.VMA

| Instruction | Opcode | Format |
|-------------|--------|:------:|
| `SFENCE.VMA` | `0h99` (= 252) | R |

```
SFENCE.VMA rs1
```

An implementation MAY keep copies of translations (a TLB). A change to `satp` or to an entry is guaranteed to affect translation only after an `SFENCE.VMA` that covers it: with `rs1` = `r0`, every address; otherwise, the page that holds x[rs1].

- `rd` and `rs2` MUST be 0, as MUST `fn` ([§5.1](05-base-instructions.md#strict-decoding)). `rs2` is kept for an address-space identifier.
- It concerns only the hart that executes it. For the others the firmware has the service `fence` ([§9.10](09-platform.md#services)).
- `SFENCE.VMA` raises *illegal-instruction* in U.

> **Note.** TVM keeps a TLB of 512 leaf entries, keyed by the root table and the virtual page, and `SFENCE.VMA` empties it whatever `rs1` names. A program that changes an entry without `SFENCE.VMA` can see the old translation on TVM.

## 8.11 Atomic access

| Instruction | Opcode | Format |
|-------------|--------|:------:|
| `LR.W` | `0h83` (= 219) | R |
| `SC.W` | `0hR3` (= −213) | R |

```
LR.W  rd, (rs1)         a ← x[rs1]
                        x[rd] ← M3(a)                  as LW, with no offset
                        reservation ← the physical address of a

SC.W  rd, rs2, (rs1)    a ← x[rs1]
                        check a as SW does: alignment, translation, access
                        if reservation = the physical address of a:
                            M3(a) ← x[rs2];  x[rd] ← 0
                        else:
                            x[rd] ← 1
                        reservation ← none
```

- `LR.W` uses fields A (`rd`) and B (`rs1`); C and `fn` MUST be 0. `SC.W` uses A (`rd`), B (`rs1`) and C (`rs2`); `fn` MUST be 0.
- `LR.W` raises the exceptions of `LW`, and `SC.W` those of `SW`, whether or not a reservation is held. A trapping `SC.W` keeps the reservation, but the trap itself ends it.
- A hart holds at most one **reservation**: the physical address of one word. It ends when:
  - the hart executes `SC.W`;
  - the hart takes a trap, or the environment services an `ECALL` ([§9.4](09-platform.md#94-environment-calls));
  - any store, from any hart or device, writes a tryte of the reserved word.
- An implementation MAY end a reservation at other moments, if a loop such as the example below still succeeds after finitely many turns. TVM with several harts ends it when the hart's turn begins ([§9.8](09-platform.md#timer)).
- Both instructions belong to the base instruction set and may run in every mode.

> **Rationale.** Class 8 mirrors class 3: the load is in class 8 and the store in class −8, and both have operation digit 3, the size of a word in trytes. `SC.W` needs three registers, which leaves no room for an offset, so neither instruction has one.

**Example (informative).** An atomic increment of the word at `a0`:

```
retry:  LR.W   t0, (a0)
        ADDI   t0, t0, 1
        SC.W   t1, t0, (a0)
        BNE    t1, zero, retry
```

## 8.12 Open questions

- Address-space identifiers in `satp`, and the meaning of `G`.
- A way for M to access memory with the translation of S or U (RISC-V's `MPRV`), for firmware that reads kernel buffers.
- A bit to trap `satp` accesses and `SFENCE.VMA` in S, for hypervisors.
- Atomic read-modify-write instructions, if a multi-hart platform needs them.
