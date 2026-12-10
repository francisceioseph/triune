; crt0.s: the entry of a program on Triune OS (os/interface.md). The kernel
; starts it with a0 = argc, a1 = argv, a2 = 0 and sp a multiple of 24.
; main's result goes to exit, which flushes standard output.

        .global _start
_start:
        CALL    main
        CALL    exit
hang:   J       hang
