# tref: the TRIUNE reference model

**Status:** Draft. Models the base instruction set ([spec chapter 5](../spec/05-base-instructions.md)), extension "F" ([chapter 13](../spec/13-ternary-reals.md)) and the atomic accesses `LR.W` and `SC.W` ([§8.11](../spec/08-virtual-memory.md#811-atomic-access)); extension "B", the privileged architecture of chapter 7 and address translation are not modelled.

A second implementation of TISA, written to be checked against TVM rather than to be fast. TVM keeps values as host integers and wraps them with remainders ([ADR-0004](../docs/adr/0004-emulator-value-representation.md)). This model keeps every value as a vector of trits and computes the way the [foundations](../docs/foundations/01-balanced-ternary.md) chapter does it by hand:

| Operation | How the model computes it |
|-----------|---------------------------|
| addition, subtraction | ripple-carry through the trit adder table (foundations §1.7) |
| negation | invert every trit (§1.5) |
| multiplication | one partial product per trit: the multiplicand, its negation or 0 (§1.8) |
| comparison | the first differing trit from the top decides (§1.6) |
| wrap27, `MULH` | keep the low 27 trits, or drop them |
| shifts | move the trits; dropping low trits rounds to nearest (§1.9) |
| division | long division on the magnitudes, then the rounding mode of §5.3 |
| tritwise logic | the truth tables of [ternary logic](../docs/foundations/02-ternary-logic.md) §2.2 and §2.3 |
| alignment | an address is a multiple of 3 when its trit t0 is `0` |
| real numbers | the exact result, trit by trit, and then trits dropped ([chapter 13](../spec/13-ternary-reals.md)) |
| conversion | repeated division by 3 with a carry (foundations §1.4) |

Host integers appear only at the edges: to read a `Word` in and out, and to turn a shift count or an address offset into an index. The model shares the decoder with TVM; `tisa`'s tests check the decoder against the encoding tables of chapter 4.

## Tests

| Test | What it checks |
|------|----------------|
| `cargo test -p tref --lib` | the model against the tables and examples of the specification |
| `cargo test -p tref --test differential` | TVM and the model on random instructions from random states: registers, `pc`, memory and exceptions must agree |
| `cargo test -p tref --test conformance` | the [conformance suite](../conformance/README.md), on both machines in lockstep |
| `cargo test -p tref --test real` | real numbers in `tisa`, in the model, and as exact fractions of `scripts/ternary_float.py` |

The differential test runs 20 000 instructions by default; set `TREF_TRIALS` for more:

```bash
TREF_TRIALS=1000000 cargo test --release -p tref --test differential
```

Its generator is seeded, so a failure names a trial that reproduces.
