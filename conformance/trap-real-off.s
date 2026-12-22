; Conformance: extension "F" is off after a reset (spec §13.7).
; expect: trap illegal-instruction

_start:
        FADD.D  f1, f0, f0
        LI      a0, 1
        LI      a5, 1
        ECALL
