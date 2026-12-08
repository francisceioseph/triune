; Conformance: a load from above RAM (spec §5.7, §9.2). At reset sp holds the
; first address above RAM (spec §9.3), which is a multiple of 3, so the
; access is aligned and faults only because nothing backs it.
; expect: trap load-access-fault

_start:
        LW      a0, 0(sp)
