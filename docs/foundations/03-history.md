# 3. A Short History of Ternary Computers

> **Informative.** Historical context for TRIUNE. Dates and details should be backed by the references below; corrections with sources are welcome.

## 3.1 Thomas Fowler's calculating machine (1840)

Thomas Fowler, a self-taught English printer and bookseller, built a wooden calculating machine that worked in balanced ternary. He had worked out ternary tables to simplify tax and interest calculations, and the machine mechanized them. It was demonstrated to members of the Royal Society. The original is lost; a replica was built in the 2000s from surviving descriptions.

## 3.2 Setun (1958)

The best-known ternary computer was built at **Moscow State University** by a team led by **Nikolay Brusentsov**, with Sergei Sobolev as a principal sponsor. *Setun* (named after a river near Moscow) ran its first programs in 1958 and went into small-series production; around fifty units were built.

Setun used magnetic cores and diodes arranged so that each trit was stored in a pair of cores, and it computed in balanced ternary throughout. Its users valued it for reliability and for a simple, regular instruction set that was easy to program.

A successor, **Setun-70** (1970), refined the architecture and influenced ideas about structured programming at the university. Production of ternary machines did not continue, partly for economic and political reasons and partly because the rest of the industry had standardized on binary components.

## 3.3 TERNAC (1973)

At the State University of New York at Buffalo, **TERNAC** implemented a ternary computer by **emulating it in software** on a binary machine (a Burroughs B1700). The project studied whether ternary arithmetic could be efficient even without ternary hardware.

TVM follows the same path fifty years later: TRIUNE starts as an emulator on binary hardware.

## 3.4 Knuth's remark

In *The Art of Computer Programming*, Donald Knuth gives balanced ternary a prominent place in his discussion of positional number systems, calling it "perhaps the prettiest number system of all."

## 3.5 Today

Research into ternary hardware continues: multi-valued logic gates built from carbon-nanotube or other multi-threshold transistors, ternary content-addressable memories, and ternary-weight neural networks, whose weights are exactly {−1, 0, +1}. No mainstream general-purpose ternary processor exists.

## Where TRIUNE fits

TRIUNE is not trying to beat binary hardware. Its goals are:

1. **To teach.** Build a complete stack (architecture, emulator, compiler, OS) where every layer can be read and understood.
2. **To explore.** Ask what modern ideas (virtual memory, privilege levels, Unix) look like when the base is three instead of two.
3. **To be rigorous.** Write the architecture down as a real specification, not as comments in an emulator.

## References

- D. E. Knuth, *The Art of Computer Programming*, Vol. 2: *Seminumerical Algorithms*, 3rd ed., §4.1 "Positional Number Systems." Addison-Wesley, 1997.
- N. P. Brusentsov and J. Ramil Alvarez, "Ternary Computers: The Setun and the Setun 70," in *Perspectives on Soviet and Russian Computing* (SoRuCom 2011), IFIP AICT vol. 357, Springer, 2011.
- S. C. Kleene, "On notation for ordinal numbers," *Journal of Symbolic Logic* 3(4), 1938 (origin of the strong three-valued logic), and *Introduction to Metamathematics*, 1952.

---

Previous: [2. Ternary Logic](02-ternary-logic.md)
