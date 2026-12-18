; Conformance: code that changes (spec §3.4, §8.10, §9.8). A fetch sees
; what memory holds, whoever wrote it: a store just before it, the disk or
; the blitter. It runs as a kernel, linked at 0h2000, on
; firmware/firmware.s, with RAM of 2 × 3⁹ trytes and a disk of three blocks.
; disk: 3
; expect: exit 0
; output: ok\n
;
; Page A is physical page 24 (52 488) and page B is page 25 (54 675). Each
; holds a routine of two instructions: it returns a number in a0. Pages 20
; to 22 hold page tables.

        .equ    EXIT, 1
        .equ    PUTCHAR, 4
        .equ    DISK, -10935
        .equ    SCREEN, -15309
        .equ    PAGE_A, 52488
        .equ    PAGE_B, 54675
        .equ    ROOT, 43740             ; page 20
        .equ    LEVEL1, 45927           ; page 21
        .equ    LEVEL0, 48114           ; page 22
        .equ    WINDOW, 218700          ; virtual page 100

_start:
        MV      sp, a2
        LI      s3, PAGE_A
        LI      s4, PAGE_B
        LA      s5, one                 ; the instructions to write
        ; A store changes the next instruction.
        LW      t0, 3(s5)
        LA      t1, next
        SW      t0, 0(t1)
next:   LI      a0, 1                   ; becomes LI a0, 2
        LI      a1, 2
        CALL    check                   ; 1
        ; A store changes an instruction further on in the same run of
        ; instructions, one tryte at a time.
        LA      t1, later
        LT      t0, 6(s5)
        ST      t0, 0(t1)
        LT      t0, 7(s5)
        ST      t0, 1(t1)
        LT      t0, 8(s5)
        ST      t0, 2(t1)
        NOP
        NOP
later:  LI      a0, 1                   ; becomes LI a0, 3
        LI      a1, 3
        CALL    check                   ; 2
        ; A loop whose body changes itself: each turn adds the number that
        ; the turn before stored: 1 + 2 + 3 + 1.
        LI      s6, 0
        LI      s7, 4
        MV      s8, s5
        LA      t1, body
body:   LI      a0, 1
        ADD     s6, s6, a0
        ADDI    s8, s8, 3
        LW      t0, 0(s8)
        SW      t0, 0(t1)
        ADDI    s7, s7, -1
        BNE     s7, zero, body
        MV      a0, s6
        LI      a1, 7
        CALL    check                   ; 3
        ; A routine written to a page, called, changed and called again.
        LW      t0, 0(s5)
        SW      t0, 0(s3)
        LA      t1, ret
        LW      s9, 0(t1)
        SW      s9, 3(s3)
        JALR    ra, s3, 0
        LI      a1, 1
        CALL    check                   ; 4
        LW      t0, 3(s5)
        SW      t0, 0(s3)
        JALR    ra, s3, 0
        LI      a1, 2
        CALL    check                   ; 5
        ; The disk: save page A, which returns 2, to block 1; change it to
        ; return 3; and read the block back over it.
        LI      a3, DISK
        LI      t0, 1
        SW      t0, 0(a3)
        SW      s3, 3(a3)
        LI      t0, -1
        SW      t0, 6(a3)
        CALL    wait
        LW      t0, 6(s5)
        SW      t0, 0(s3)
        JALR    ra, s3, 0
        LI      a1, 3
        CALL    check                   ; 6
        LI      a3, DISK
        LI      t0, 1
        SW      t0, 6(a3)
        CALL    wait
        JALR    ra, s3, 0
        LI      a1, 2
        CALL    check                   ; 7
        ; The blitter: copy the first word of the table over the routine.
        LA      t1, list
        SW      s3, 3(t1)
        SW      s5, 18(t1)
        LI      a3, SCREEN
        SW      t1, 9(a3)
        LI      t0, 1
        SW      t0, 12(a3)
drawn:  LW      a0, 15(a3)
        BEQ     a0, zero, drawn
        LI      a1, 1
        CALL    check                   ; 8: the list ended well
        JALR    ra, s3, 0
        LI      a1, 1
        CALL    check                   ; 9
        ; The same virtual address, mapped to page A, which returns 1, and
        ; then to page B, which returns 3.
        LW      t0, 6(s5)
        SW      t0, 0(s4)
        SW      s9, 3(s4)
        CALL    tables
        LI      a0, 475348              ; PPN 24 with V, R, W, X, A and D
        CALL    map
        LI      s6, WINDOW
        JALR    ra, s6, 0
        LI      a1, 1
        CALL    check                   ; 10
        LI      a0, 495031              ; PPN 25
        CALL    map
        JALR    ra, s6, 0
        LI      a1, 3
        CALL    check                   ; 11
        ; A store to page B at its physical address shows in the window.
        LW      t0, 3(s5)
        SW      t0, 0(s4)
        JALR    ra, s6, 0
        LI      a1, 2
        CALL    check                   ; 12
        ; And one through the window shows at the physical address.
        LW      t0, 0(s5)
        SW      t0, 0(s6)
        JALR    ra, s4, 0
        LI      a1, 1
        CALL    check                   ; 13
        LI      a0, 111
        CALL    putchar
        LI      a0, 107
        CALL    putchar
        LI      a0, 10
        CALL    putchar
        LI      a0, 0
        LI      a5, EXIT
        ECALL

; Builds tables that map pages 18 to 26 to themselves, and turns
; translation on.
tables: LI      t0, 413344              ; a pointer to page 21: 21 × 3⁹ + V
        LI      t1, ROOT
        SW      t0, 1092(t1)
        LI      t0, 433027              ; a pointer to page 22
        LI      t1, LEVEL1
        SW      t0, 1092(t1)
        LI      t1, LEVEL0
        ADDI    t1, t1, 1146            ; the entry of page 18
        LI      t0, 357250              ; PPN 18 with V, R, W, X, A and D
        LI      t2, 9
each:   SW      t0, 0(t1)
        ADDI    t1, t1, 3
        LI      t3, 19683
        ADD     t0, t0, t3
        ADDI    t2, t2, -1
        BNE     t2, zero, each
        LI      t0, 2541865828349       ; MODE = 1, root in page 20
        CSRW    satp, t0
        SFENCE.VMA zero
        RET

; Maps WINDOW with the entry a0.
map:    LI      t1, LEVEL0
        SW      a0, 1392(t1)            ; the entry of page 100
        SFENCE.VMA zero
        RET

; Waits for the disk and clears STATUS.
wait:   LW      a0, 9(a3)
        BEQ     a0, zero, wait
        SW      zero, 9(a3)
        RET

putchar:
        LI      a5, PUTCHAR
        ECALL
        RET

; check(a0 = got, a1 = expected) counts in gp, and stops with the number of
; the check that fails.
check:  ADDI    gp, gp, 1
        BNE     a0, a1, fail
        RET
fail:   MV      a0, gp
        LI      a5, EXIT
        ECALL

; Instructions as data.
one:    LI      a0, 1
        LI      a0, 2
        LI      a0, 3
        LI      a0, 1
        LI      a0, 1
ret:    RET

        .data
        .align  3
; TARGET and SOURCE, each one word as a row of 3 pixels; COPY; END.
list:   .word   1, 0, 3, 3, 1
        .word   2, 0, 3, 3, 1
        .word   4, 0, 0, 3, 1, 0, 0, 27
        .word   0
