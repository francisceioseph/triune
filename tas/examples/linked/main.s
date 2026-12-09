; Prints two lines with the routine `print` of print.s, then exits with the
; number of calls print counted: 2.
; Assemble each file with `tas -c`, then link with `tld main.tob print.tob`.

        .include "sys.inc"

        .global _start
_start:
        LA      a0, greeting
        LI      a1, 22
        CALL    print
        LA      a0, farewell
        LI      a1, 4
        CALL    print
        LA      t0, calls
        LO32U   a0, 0(t0)
        syscall SYS_EXIT

        .rodata
greeting:
        .ascii  "Hello from two files!\n"
farewell:
        .ascii  "Bye\n"
