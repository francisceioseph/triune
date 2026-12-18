; The memory loop of the speed benchmark: it works on 27 pages: it
; writes and reads them as words, then as trytes and octets.

        .include "loop.inc"

        .equ    BUFFER, 59049           ; page 27
        .equ    WORDS, 9841             ; each half of the 27 pages
        .equ    COPY, 88572             ; BUFFER + 3 × WORDS

main:   LI      s0, 120                 ; passes
pass:   LI      t0, BUFFER
        LI      t1, COPY
        LI      t2, WORDS
        LI      s1, 0
words:  SW      t2, 0(t0)
        LW      a0, 0(t0)
        ADD     s1, s1, a0
        SW      s1, 0(t1)
        ADDI    t0, t0, 3
        ADDI    t1, t1, 3
        ADDI    t2, t2, -1
        BNE     t2, zero, words
        LI      t0, BUFFER
        LI      t2, WORDS
trytes: LT      a0, 0(t0)
        ST      a0, 1(t0)
        BANDI   a1, a0, 255
        SO8     a1, 0(t0)
        LO8U    a2, 0(t0)
        ADD     s1, s1, a2
        ADDI    t0, t0, 3
        ADDI    t2, t2, -1
        BNE     t2, zero, trytes
        ADDI    s0, s0, -1
        BNE     s0, zero, pass
        LI      t0, EXIT
        SW      zero, 0(t0)
