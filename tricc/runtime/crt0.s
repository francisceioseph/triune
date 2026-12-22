; crt0.s: the entry point of a Tri-C program (ADR-0022).
;
; TVM starts a program with sp at the first address above RAM (spec §9.3),
; which is not a multiple of 24. The C ABI wants one at every call
; (spec §11.6), so _start rounds sp down, calls main(0, 0) and passes its
; result to the exit service (spec §9.4). It turns the registers of real
; numbers on, with FS = T (spec §13.7).

        .global _start
_start:
        LI      t0, 24
        REM.F   t1, sp, t0      ; sp mod 24, in 0 … 23
        SUB     sp, sp, t1      ; round down to a multiple of 24
        LI      t0, -59049
        CSRS    mstatus, t0     ; FS ← T
        LI      a0, 0           ; argc
        LI      a1, 0           ; argv
        CALL    main
        LI      a5, 1           ; exit(status = main's result)
        ECALL
