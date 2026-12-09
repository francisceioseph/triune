# 3. Memory Model

**Status:** Draft

## 3.1 Address space

- Memory is a sequence of **trytes**. Each tryte has an address.
- An address is a **word**: a 27-trit balanced-ternary integer. The address space therefore spans −3 812 798 742 493 … +3 812 798 742 493, about 7.6 × 10¹² trytes.
- Address arithmetic wraps (`wrap27`, see [§1.3](01-data-types.md#13-overflow-and-wrapping)).
- The platform defines which addresses are backed by memory or devices ([chapter 9](09-platform.md)). An access to any other address MUST raise an *access-fault* exception ([§5.10](05-base-instructions.md#510-exceptions)).

> **Note.** Addresses are signed by nature. This suggests a convenient convention: **negative addresses for the supervisor, positive addresses for user programs**, with address 0 at the boundary and never mapped (so null-pointer dereferences trap). Translation ([chapter 8](08-virtual-memory.md)) does not enforce it; a kernel adopts it by how it fills its page tables. Binary systems achieve the same split with a "higher half" kernel, at the cost of the address-space hole being in the middle of an unsigned range.

## 3.2 Multi-tryte values

A word occupies 3 consecutive trytes; a doubleword occupies 6.

Values are stored **least-significant tryte first** ("little-endian"). For a word *w* stored at address *a*:

| Address | Contents |
|---------|----------|
| *a* | trits t0–t8 of *w* |
| *a* + 1 | trits t9–t17 of *w* |
| *a* + 2 | trits t18–t26 of *w* |

## 3.3 Alignment

An address *a* is **aligned** for an access of *k* trytes when *a* mod *k* = 0, using the mathematical (Euclidean) modulus, which is never negative.

| Access | Required alignment |
|--------|--------------------|
| tryte | none |
| word | multiple of 3 |
| doubleword | multiple of 3 |
| instruction fetch | multiple of 3 |

A load or store with a misaligned address MUST raise *load-address-misaligned* or *store-address-misaligned* ([§5.10](05-base-instructions.md#510-exceptions)). Implementations MUST NOT perform misaligned accesses silently. Alignment is checked before the access itself, so a misaligned access to an unbacked address reports misalignment.

> **Rationale.** Requiring doubleword alignment only to 3 (rather than 6) keeps alignment a power of 3, matching page and cache-line sizes. Trapping instead of emulating misaligned accesses keeps TVM simple and makes misalignment bugs visible.

## 3.4 Ordering

Within a single hart, memory accesses appear to occur in program order.

Between harts, TISA 0.1 specifies **sequential consistency**: all harts observe a single total order of all memory accesses that respects each hart's program order.

> **Note.** Sequential consistency is the simplest model to teach and to emulate. A weaker model with explicit fences may be adopted before 1.0 if a hardware implementation needs it; any such change requires an ADR.

## 3.5 Open questions

These questions are deferred to milestone M3. The page size (3⁷ = 2 187 trytes) and the atomic instructions (`LR.W` and `SC.W`) are settled in [chapter 8](08-virtual-memory.md).

- Memory-mapped I/O regions and their ordering guarantees (chapter 9).
