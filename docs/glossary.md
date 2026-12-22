# Glossary

| Term | Definition |
|------|------------|
| **ADR** | Architecture Decision Record. A short document recording one design decision, its context, alternatives and consequences. See [`adr/`](adr/). |
| **Balanced ternary** | Positional base-3 notation whose digits are −1, 0 and +1. |
| **BiT** | *Binary-in-Ternary*, the storage model that lets binary C types live in ternary memory. See [ADR-0003](adr/0003-posix-and-binary-interop.md). |
| **Conformance suite** | Self-checking assembly programs, derived from the specification, that any TISA implementation can run. See [`conformance/`](../conformance/README.md). |
| **`F27`, `F54`** | The formats of real numbers in balanced ternary, of a word and of a doubleword: `__tfloat` and `__tdouble` in Tri-C. See [spec/13](../spec/13-ternary-reals.md). |
| **Heptavintimal** | Base 27. One heptavintimal digit = 3 trits. TRIUNE's compact notation, analogous to hexadecimal. See [spec/01](../spec/01-data-types.md#heptavintimal-notation). |
| **LST / MST** | Least / most significant trit. |
| **Normative** | Text that defines required behavior. Only `spec/` is normative. |
| **Object** | The output of assembling one file without fixing its addresses: sections, symbols and relocations, combined by the linker into a program image. See [spec/12](../spec/12-objects-and-linking.md). |
| **Octet** | 8 bits. In TRIUNE memory, a tryte holding a value in 0 … 255; binary data is stored one octet per tryte. See [spec/06](../spec/06-binary-extension.md#in-memory). |
| **Relocation** | A record in an object naming a field whose value depends on an address known only after linking. See [spec/12](../spec/12-objects-and-linking.md#123-relocations). |
| **Reference model** | A slow implementation of TISA that computes trit by trit, used as a test oracle for TVM. See [`tref/`](../tref/README.md). |
| **SSA** | *Static single assignment*: a form of a compiler's intermediate representation in which every value is defined once, and φ functions merge values where control flow joins. `tricc` optimizes in SSA form. See [ADR-0022](adr/0022-tricc-design.md). |
| **T** | Symbol for the trit value −1. |
| **TAS** | TRIUNE Assembler: translates the assembly language of [spec/10](../spec/10-assembly-language.md) into objects and program images. |
| **TISA** | TRIUNE Instruction Set Architecture: the specification in `spec/`. |
| **TLD** | TRIUNE Linker: combines objects into a program image. See [`tld/`](../tld/README.md). |
| **Tri-C** | TRIUNE's C dialect: standard C under the BiT model, plus the native ternary types `__trit`, `__tryte`, `__tword`, `__tfloat` and `__tdouble`. See [spec/11](../spec/11-c-abi.md). |
| **tricc** | The Tri-C compiler. See [ADR-0018](adr/0018-tricc-compiler.md) and [`tricc/`](../tricc/README.md). |
| **Triune OS** | The Unix-like operating system planned for TRIUNE. |
| **Trit** | A *tr*inary dig*it*; one of {T, 0, 1}. |
| **Tritwise** | Applied independently at each trit position (cf. *bitwise*). |
| **Tryte** | 9 trits, the smallest addressable unit of TRIUNE memory. |
| **TVM** | TRIUNE Virtual Machine, the software emulator. |
| **Word** | 27 trits (3 trytes), the natural register and instruction width. |
