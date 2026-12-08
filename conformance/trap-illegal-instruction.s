; Conformance: a word of zeros has an unassigned opcode (spec §5.1, §5.10).
; expect: trap illegal-instruction

_start:
        .word   0
