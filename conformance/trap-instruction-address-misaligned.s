; Conformance: JALR to a target that is not a multiple of 3 (spec §5.8).
; expect: trap instruction-address-misaligned

_start:
        ADDI    t0, zero, _start
        JALR    ra, t0, 1
