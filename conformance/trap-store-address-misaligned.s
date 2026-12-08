; Conformance: SW to an address that is not a multiple of 3 (spec §5.7).
; expect: trap store-address-misaligned

_start:
        LA      t0, data
        SW      t0, -1(t0)
data:   .word   0
