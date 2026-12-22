; Conformance: the disk (spec §9.8). It runs as a kernel, linked at 0h2000,
; on firmware/firmware.s, with RAM of 2 × 3⁹ trytes and a disk of three
; blocks whose trytes are all 0. The console's input is empty.
; disk: 3
; expect: exit 0
; output: ok\n
;
; Page A is physical page 24 (52 488) and page B is page 25 (54 675). The
; S handler counts S external interrupts in s2, records scause in s1 and
; writes STATUS, which clears source 2.

        .equ    EXIT, 1
        .equ    PUTCHAR, 4
        .equ    DISK, -10935
        .equ    INTC, -8748
        .equ    PAGE_A, 52488
        .equ    PAGE_B, 54675
        .equ    SEIP, 243               ; trit 5, 0t100000

_start:
        MV      sp, a2
        LA      t0, shandler
        CSRW    stvec, t0
        LI      a3, DISK
        LI      a4, PAGE_A
        LI      s3, PAGE_B
        LW      a0, 12(a3)
        LI      a1, 3
        CALL    check                   ; 1: COUNT = 3
        LW      a0, 9(a3)
        LI      a1, 0
        CALL    check                   ; 2: STATUS = 0 at reset
        LW      a0, 6(a3)
        LI      a1, 0
        CALL    check                   ; 3: COMMAND reads 0
        ; Fill page A: the word at offset k holds k − 1000.
        LI      t0, 0
        LI      t1, 2187
fill:   ADD     t2, a4, t0
        ADDI    t3, t0, -1000
        SW      t3, 0(t2)
        ADDI    t0, t0, 3
        BLT     t0, t1, fill
        ; Write page A to block 2 and wait for STATUS.
        LI      t0, 2
        SW      t0, 0(a3)
        SW      a4, 3(a3)
        LI      t0, -1
        SW      t0, 6(a3)
        CALL    wait
        LI      a1, 1
        CALL    check                   ; 4: the write is done
        LW      a0, 0(a3)
        LI      a1, 2
        CALL    check                   ; 5: BLOCK reads back
        LW      a0, 3(a3)
        MV      a1, a4
        CALL    check                   ; 6: ADDRESS reads back
        ; A command while STATUS is not 0 is ignored.
        SW      s3, 3(a3)
        LI      t0, 1
        SW      t0, 6(a3)
        LW      a0, 0(s3)
        LI      a1, 0
        CALL    check                   ; 7: page B is untouched
        ; Writing STATUS clears it; then read block 2 into page B.
        SW      zero, 9(a3)
        LW      a0, 9(a3)
        LI      a1, 0
        CALL    check                   ; 8
        LI      t0, 1
        SW      t0, 6(a3)
        CALL    wait
        LI      a1, 1
        CALL    check                   ; 9: the read is done
        SW      zero, 9(a3)
        MV      a0, a4
        MV      a1, s3
        CALL    compare
        LI      a1, 0
        CALL    check                   ; 10: page B equals page A
        LW      a0, 2184(s3)
        LI      a1, 1184
        CALL    check                   ; 11: the last word, 2184 − 1000
        ; Block 0 was never written: reading it into page A zeroes it.
        SW      zero, 0(a3)
        SW      a4, 3(a3)
        LI      t0, 1
        SW      t0, 6(a3)
        CALL    wait
        LI      a1, 1
        CALL    check                   ; 12
        SW      zero, 9(a3)
        LW      a0, 0(a4)
        LI      a1, 0
        CALL    check                   ; 13: block 0 is 0 …
        LW      a0, 2184(a4)
        LI      a1, 0
        CALL    check                   ; 14: … from first word to last
        ; A command of any other value is ignored.
        LI      t0, 2
        SW      t0, 6(a3)
        LW      a0, 9(a3)
        LI      a1, 0
        CALL    check                   ; 15
        ; Commands that fail: no block 3, no block −1, an address that is
        ; not a page, a page that is not RAM, a device page.
        LI      a0, 3
        MV      a1, a4
        CALL    fails                   ; 16: block 3
        LI      a0, -1
        MV      a1, a4
        CALL    fails                   ; 17: block −1
        LI      a0, 0
        ADDI    a1, a4, 3
        CALL    fails                   ; 18: 52 491 is not a page
        LI      a0, 0
        LI      a1, 59049
        CALL    fails                   ; 19: page 27 is above RAM
        LI      a0, 0
        LI      a1, -2187
        CALL    fails                   ; 20: the console's page
        ; Page B still holds block 2: no failed read touched it.
        LW      a0, 0(s3)
        LI      a1, -1000
        CALL    check                   ; 21
        ; A transfer into RAM ends the reservation.
        LR.W    t0, (s3)
        LI      t0, 2
        SW      t0, 0(a3)
        SW      s3, 3(a3)
        LI      t0, 1
        SW      t0, 6(a3)
        CALL    wait
        SW      zero, 9(a3)
        SC.W    a0, t0, (s3)
        LI      a1, 1
        CALL    check                   ; 22: SC.W fails
        ; A command right after another is ignored, whether the first goes on or
        ; has finished, and the first keeps the block it was given: block 0,
        ; which is 0, and not block 2.
        SW      zero, 0(a3)
        LI      t0, 1
        SW      t0, 6(a3)
        LI      t1, 2
        SW      t1, 0(a3)
        SW      t0, 6(a3)
        CALL    wait
        LI      a1, 1
        CALL    check                   ; 23: the first command is done
        SW      zero, 9(a3)
        MV      a0, a4
        MV      a1, s3
        CALL    compare
        LI      a1, 0
        CALL    check                   ; 24: page B is 0, as page A
        LW      a0, 9(a3)
        LI      a1, 0
        CALL    check                   ; 25: and the second never ends
        ; The interrupt: enable source 2, S external and SIE.
        LI      t0, INTC
        LI      t1, 9
        SW      t1, 3(t0)
        LI      t0, SEIP
        CSRS    sie, t0
        LI      t0, 1
        CSRS    sstatus, t0
        MV      a0, s2
        LI      a1, 0
        CALL    check                   ; 26: nothing pending yet
        LI      t0, -1
        SW      t0, 6(a3)
irq:    BEQ     s2, zero, irq
        MV      a0, s2
        LI      a1, 1
        CALL    check                   ; 27: one interrupt
        MV      a0, s1
        LI      a1, -5
        CALL    check                   ; 28: scause = −5, S external
        LW      a0, 9(a3)
        LI      a1, 0
        CALL    check                   ; 29: the handler cleared STATUS
        LI      a0, 111
        LI      a5, PUTCHAR
        ECALL
        LI      a0, 107
        ECALL
        LI      a0, 10
        ECALL
        LI      a0, 0
        LI      a5, EXIT
        ECALL

; Polls STATUS until it is not 0, and returns it in a0.
wait:   LW      a0, 9(a3)
        BEQ     a0, zero, wait
        RET

; Checks that a command on block a0 at address a1 fails, then writes STATUS.
fails:  ADDI    sp, sp, -3
        SW      ra, 0(sp)
        SW      a0, 0(a3)
        SW      a1, 3(a3)
        LI      t0, 1
        SW      t0, 6(a3)
        CALL    wait
        SW      zero, 9(a3)
        LI      a1, -1
        CALL    check
        LW      ra, 0(sp)
        ADDI    sp, sp, 3
        RET

; Returns in a0 the number of words that differ between the pages at a0
; and a1.
compare:
        LI      t0, 0
        LI      t1, 2187
        LI      t4, 0
cmp_loop:
        ADD     t2, a0, t0
        LW      t2, 0(t2)
        ADD     t3, a1, t0
        LW      t3, 0(t3)
        BEQ     t2, t3, cmp_same
        ADDI    t4, t4, 1
cmp_same:
        ADDI    t0, t0, 3
        BLT     t0, t1, cmp_loop
        MV      a0, t4
        RET

shandler:
        CSRR    s1, scause
        ADDI    s2, s2, 1
        SW      zero, 9(a3)
        SRET

check:  ADDI    s0, s0, 1
        BNE     a0, a1, fail
        RET
fail:   MV      a0, s0
        LI      a5, EXIT
        ECALL
