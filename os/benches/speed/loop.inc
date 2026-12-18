; Shared by the loops of the speed benchmark: it maps every address to
; itself with one superpage, as a kernel would see memory through page
; tables, and continues at `main` in mode S.

        .equ    ROOT, 39366             ; the root table, in page 18
        .equ    ENTRY, 40458            ; its entry for index 0: ROOT + 3 × 364
        .equ    LEAF, 2956              ; PPN 0 with V, R, W, X, A and D
        .equ    SATP, 2541865828347     ; MODE = 1 and the root in page 18
        .equ    EXIT, -6561             ; the power controller

_start: LI      t0, LEAF
        LI      t1, ENTRY
        SW      t0, 0(t1)
        LI      t0, SATP
        CSRW    satp, t0
        LA      t0, main
        CSRW    mepc, t0
        MRET                            ; MPP is S at reset
