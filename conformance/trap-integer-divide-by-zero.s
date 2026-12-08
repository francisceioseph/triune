; Conformance: DIV, REM and their modes trap on a zero divisor (spec §5.3).
; expect: trap integer-divide-by-zero

_start:
        LI      t0, 7
        REM.F   a0, t0, zero
