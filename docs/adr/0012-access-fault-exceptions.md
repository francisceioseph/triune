# ADR-0012: Raise access faults for addresses with no memory behind them

- **Status:** Proposed
- **Date:** 2026-12-08
- **Affects:** spec chapters 3, 5, 6 and 9, TVM

## Context

The address space spans about 7.6 × 10¹² trytes ([spec §3.1](../../spec/03-memory-model.md#31-address-space)), but any real machine, TVM included, backs only part of it with memory. Chapter 5 defined no behavior for an access to an address with nothing behind it.

## Decision

- The platform ([spec chapter 9](../../spec/09-platform.md)) defines which addresses are backed.
- An access to any other address raises one of three new exceptions: *instruction-access-fault* (fetch), *load-access-fault* or *store-access-fault*.
- Alignment is checked before backing, so a misaligned access always reports misalignment.
- A multi-tryte access faults as a whole if any of its trytes is unbacked; a store then writes nothing.
- For *instruction-access-fault*, `pc` is the address that could not be fetched.
- An octet load checks access before it checks octet values.

## Alternatives considered

### Read zero, ignore writes

Some simple machines do this. It hides wild pointers, and it would make the planned null-pointer guard ([spec §3.1](../../spec/03-memory-model.md#31-address-space)) impossible.

### One *access-fault* exception for every kind of access

Simpler to list, but a handler (and a student reading a trace) would have to decode the instruction to learn what failed. Separate load, store and fetch faults also match the separate misalignment exceptions.

### Check backing before alignment

Either order is defensible. Checking alignment first makes the result depend only on the address and the access size, not on the memory map, which makes tests portable between platforms.

## Consequences

- TVM can run with a finite RAM and report wild accesses precisely.
- Chapter 8 will add page faults, which follow the same load/store/fetch split.
- Partial stores never happen, which keeps the "no architectural effect" rule of [spec §5.10](../../spec/05-base-instructions.md#510-exceptions) exact.
