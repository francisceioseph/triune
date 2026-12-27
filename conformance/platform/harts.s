; Several harts (spec §9.6, §9.8 and §9.10): their numbers, how the kernel starts
; and calls them, their timers, a fence, and one count that all of them keep.
; harts: 3
; expect: exit 0
; output: 0 starts\n1: 77\n2: 154\n0 ends\n

        .equ    HARTS, -8742            ; 0hM00 + 6
        .equ    SSIE, 3                 ; sie and sip trit 1
        .equ    STIE, 27                ; trit 3
        .equ    EINVAL, -22
        .equ    TIMES, 500              ; how often each hart counts

        .macro  SBI n
        LI      a5, \n
        ECALL
        .endm

        .macro  EXPECT reg, value, number
        LI      t0, \value
        BEQ     \reg, t0, right\@
        LI      a0, \number
        J       fail
right\@:
        .endm

        .macro  SAY text
        LA      a1, text\@
        CALL    say
        J       after\@
text\@: .asciz  \text
        .align
after\@:
        .endm

_start: LA      sp, stack
        EXPECT  a0, 0, 1
        LI      t1, HARTS
        LW      a2, 0(t1)
        EXPECT  a2, 3, 2
        SBI     8                       ; harts
        MV      a2, a0
        EXPECT  a2, 3, 3
        ; Harts that are not there, this one, and one that has not started.
        LI      a0, 3
        LA      a1, other
        SBI     9
        MV      a2, a0
        EXPECT  a2, EINVAL, 4
        LI      a0, 0
        SBI     9
        MV      a2, a0
        EXPECT  a2, EINVAL, 5
        LI      a0, 1
        SBI     10
        MV      a2, a0
        EXPECT  a2, EINVAL, 6
        SAY     "0 starts\n"
        ; Hart 1 with 77, and hart 2 with 154, which says its line after hart 1.
        LI      a0, 1
        LA      a1, other
        LI      a2, 77
        SBI     9
        MV      a2, a0
        EXPECT  a2, 0, 7
        LI      a0, 1
        LA      a1, other
        SBI     9
        MV      a2, a0
        EXPECT  a2, EINVAL, 8           ; it runs already
        LI      a0, 2
        LA      a1, other
        LI      a2, 154
        SBI     9
        ; A fence waits for both.
        SBI     11
        MV      a2, a0
        EXPECT  a2, 0, 9
        CALL    count
        ; All have counted when `done` is 3; the last calls hart 0.
        LI      t0, SSIE
        CSRW    sie, t0
        CALL    finish
sleep:  LA      t1, done
        LW      t1, 0(t1)
        LI      t2, 3
        BEQ     t1, t2, all
        WFI
        LI      t0, SSIE
        CSRC    sip, t0
        J       sleep
all:    LA      t1, total
        LW      a2, 0(t1)
        EXPECT  a2, 3 * TIMES, 10
        SAY     "0 ends\n"
        LI      a0, 0
fail:   SBI     1

; Where harts 1 and 2 start: a0 is the number, a1 the value.
other:  LI      t0, 300
        MUL     t0, a0, t0
        LA      sp, stack
        ADD     sp, sp, t0
        MV      s0, a0
        MV      s1, a1
        ; Each waits for its own timer: hart 2 longer than hart 1.
        SBI     7
        LI      t0, 3000
        MUL     t0, s0, t0
        ADD     s2, a0, t0
        MV      a0, s2
        SBI     6
        LI      t0, STIE
        CSRW    sie, t0
early:  WFI
        CSRR    t0, sip
        LI      t1, STIE
        BLT     t0, t1, early
        SBI     7
        MV      a2, a0
        LI      a0, 11
        BLT     a2, s2, fail
        LI      a0, 0
        CSRW    sie, a0
        ADDI    a0, s0, '0'
        SBI     4
        SAY     ": "
        LI      t0, 77
        LA      a1, first
        BEQ     s1, t0, known
        LA      a1, second
known:  CALL    say
        CALL    count
        CALL    finish
rest:   WFI
        J       rest

; Adds 1 to `total` TIMES times, while the others do too (spec §8.11).
count:  LI      t2, TIMES
        LA      t0, total
retry:  LR.W    t1, (t0)
        ADDI    t1, t1, 1
        SC.W    t3, t1, (t0)
        BNE     t3, zero, retry
        ADDI    t2, t2, -1
        BGT     t2, zero, retry
        RET

; Says that this hart has counted, and calls hart 0.
finish: LA      t0, done
over:   LR.W    t1, (t0)
        ADDI    t1, t1, 1
        SC.W    t3, t1, (t0)
        BNE     t3, zero, over
        LI      a0, 0
        SBI     10
        RET

say:    LT      a0, 0(a1)
        BEQ     a0, zero, said
        SBI     4
        ADDI    a1, a1, 1
        J       say
said:   RET

first:  .asciz  "77\n"
second: .asciz  "154\n"
        .align
total:  .word   0
done:   .word   0
        .space  300
stack:  .space  600
