# Contributing to TRIUNE

Thank you for your interest. TRIUNE is a specification-first project: the documents in this repository come before any code, and getting them right matters more than getting them fast.

## Kinds of contribution

| Kind | How |
|------|-----|
| Typo, broken link, unclear sentence | Open a pull request directly. |
| Error in an example or a table | Open an issue or a pull request; show the correct computation. |
| New teaching material under `docs/` | Open an issue first to agree on scope, then a pull request. |
| **Change to the specification** (`spec/`) | Follow the proposal process below. |

## Proposing a change to the specification

Changes to normative text affect every future implementation, so they need a written rationale.

1. **Open an issue** using the *Specification proposal* template. Describe the problem before the solution.
2. **Discuss.** Alternatives and their trade-offs should be on the table before anyone writes spec text.
3. **Write an ADR.** Copy [`docs/adr/0000-template.md`](docs/adr/0000-template.md) to the next free number and record the decision, the alternatives and the consequences.
4. **Change the spec** in the same pull request, referencing the ADR.
5. **Update [`CHANGELOG.md`](CHANGELOG.md)** under *Unreleased*.
6. **Run the checker:** `python3 scripts/check.py` must pass. It verifies that every ternary literal matches its stated decimal value and that every link and anchor resolves.

An accepted ADR is never edited to reverse its decision. If a decision changes, write a new ADR that *supersedes* the old one, and mark the old one as such. The history of *why* is part of the educational value of this project.

## Writing style

- **Language:** English (US spelling).
- **Normative keywords** (MUST, SHOULD, MAY, …) are used only in `spec/`, with the meanings given in [spec/README.md](spec/README.md).
- **Trit notation:** write trits as `T`, `0`, `1` (T = −1). Write multi-trit literals most-significant trit first, with the `0t` prefix in running text: `0t1T0` (= 6). See [spec/01-data-types.md](spec/01-data-types.md#14-textual-notation).
- **Show your work.** Every arithmetic example should be checkable by hand; include the decimal value.
- **One sentence per line** is welcome but not required; it makes diffs easier to review.
- Use Markdown that renders on GitHub. Prefer tables over prose for anything with more than three parameters.

## Commit messages

Use the imperative mood and a short scope prefix:

```
spec(encoding): add three-way branch format
docs(foundations): fix carry table for sum = -2
adr: add ADR-0005 on page size
```

## Conduct

Be kind, be precise, and argue about designs, not people.
