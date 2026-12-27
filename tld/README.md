# TLD: the TRIUNE Linker

**Status:** Draft. Links `TRIUNE-OBJECT 1` files ([spec chapter 12](../spec/12-objects-and-linking.md)), written by [TAS](../tas/README.md) with `tas -c`, into a `TRIUNE-IMAGE 1` file ([§9.5](../spec/09-platform.md#95-program-images)) that [TVM](../tvm/README.md) runs, or into a TRIUNE executable for Triune OS ([§12.6](../spec/12-objects-and-linking.md#126-executables)).

## Usage

```bash
cd tas/examples/linked
cargo run -p tas -- -c main.s -o main.tob
cargo run -p tas -- -c print.s -o print.tob
cargo run -p tld -- main.tob print.tob -o prog.tim
cargo run -p tvm -- prog.tim
```

| Command | Effect |
|---------|--------|
| `tld OBJECT.tob…` | link, writing the image to standard output |
| `tld OBJECT.tob… -o FILE` | link into `FILE` |
| `tld --text ADDRESS OBJECT.tob…` | start `.text` at `ADDRESS` instead of `0h1000` |
| `tld --exec OBJECT.tob… -o FILE` | write an executable ([§12.6](../spec/12-objects-and-linking.md#126-executables)): binary tryte pairs, with `.rodata` and `.data` on pages of their own |
| `tld --library NAME --text ADDRESS OBJECT.tob… -o FILE` | write the shared library `NAME`; with `--symbols FILE`, also what `--uses` reads: its name, stamp and symbols |
| `tld --exec --uses SYMBOLS OBJECT.tob… -o FILE` | link with a shared library; `--uses` is given once for each |
| `tld --gc-sections OBJECT.tob…` | leave out the sections the entry point cannot reach ([§12.4](../spec/12-objects-and-linking.md#124-linking)) |
| `tld --debug-map FILE OBJECT.tob…` | also write to `FILE` the address of each label and source line ([spec §12.8](../spec/12-objects-and-linking.md#128-maps)) |
| `tld --map FILE OBJECT.tob…` | also write to `FILE` how many trytes each object and each section takes, the largest first |

The objects' sections are placed by kind, in the order the objects are given and, within an object, in file order ([§12.4](../spec/12-objects-and-linking.md#124-linking)). Errors are reported as `error: file: message`, all of them at once. The exit status is 0 on success, 1 for errors in the input, 64 for a usage error and 74 for an I/O error.

## Design

The object format itself, reading, writing and applying one relocation, lives in `tisa::object`, which TAS uses too. TLD adds the steps of §12.4 ([ADR-0021](../docs/adr/0021-text-objects-and-fixed-layout.md)):

| Function | Role |
|----------|------|
| `layout` | places every section: `.text` at `0h1000`, later sections at multiples of 24, each object's section at a multiple of its alignment |
| `globals` | collects the global symbols and reports any defined twice |
| `link` | applies the relocations, chooses the one entry point and writes the segments; `.bss` is not written, since RAM starts as zeros |
| `layout_exec`, `link_exec` | the same for an executable: `.rodata` and `.data` move to the next page, and the result is a `tisa::exec::Executable`, which checks the rules of §12.6 |
| `link_library`, `link_exec_with` | a shared library, with the `Stub` that programs are linked with, and a program that uses some ([ADR-0083](../docs/adr/0083-shared-libraries.md)) |
| `collect` | keeps only the sections reachable from the entry point through relocations, with their symbols and relocations ([ADR-0040](../docs/adr/0040-sections-collection-and-method-pruning.md)); if a symbol is undefined or defined twice it changes nothing, so `link` reports the error |

TAS links a one-file program through the same `link` function, so an image assembled directly and one linked from objects are laid out by the same code. The tests check the layout rules, symbol resolution and the error messages; TAS's tests link and run its two-file example.
