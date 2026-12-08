; Conformance: LW from an address that is not a multiple of 3 (spec §5.7).
; expect: trap load-address-misaligned

_start:
        LA      t0, data
        LW      a0, 1(t0)
data:   .word   0
