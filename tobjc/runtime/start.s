; start.s: the entry of a Triune Objective-C program, in place of the C
; library's crt0.s. It gives the runtime the extensions of the program and of
; the libraries it uses, which no library can name (ADR-0083), then starts the
; program as crt0.s does.

        .global _start
_start:
        LA      tp, __first             ; the record of this thread (ADR-0114)
        MV      s0, a0
        MV      s1, a1
        MV      s2, a2
        LA      a0, TO_extensions
        CALL    to_attach
        MV      a0, s0
        MV      a1, s1
        MV      a2, s2
        LA      a3, main
        CALL    __start
hang:   J       hang
