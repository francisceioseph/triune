# tisa

The TRIUNE instruction set architecture as a Rust library: balanced-ternary values, `0t`/`0h` notation, registers, the opcode map, instruction encoding with strict decoding, and the semantics of every computation of the base set and extension "B".

It has no state, no I/O and no dependencies. The normative definition is the [specification](../spec/README.md); this crate implements it and its tests check the specification's tables. See [tvm/README.md](../tvm/README.md#design) for how the crates fit together.
