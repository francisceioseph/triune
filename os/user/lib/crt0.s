; crt0.s: the entry of a program on Triune OS (os/interface.md). The kernel
; starts it with a0 = argc, a1 = argv, a2 = envp and sp a multiple of 24.
; __start (env.c) keeps envp in environ, runs the program's main, which it
; gets in a3 since a shared library cannot name it, and gives its result to
; exit, which flushes standard output.

        .global _start
_start:
        LA      tp, __first             ; the record of this thread (ADR-0114)
        LA      a3, main
        CALL    __start
hang:   J       hang
