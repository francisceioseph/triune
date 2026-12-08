; Conformance: fetching from address 0, which is never backed (spec §9.2).
; expect: trap instruction-access-fault

_start:
        JALR    zero, zero, 0
