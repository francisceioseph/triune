; The TRIUNE firmware for the full platform (spec §9.10).
;
; It runs in mode M. At reset each hart delegates traps to S and enables the M
; timer and software interrupts. Hart 0 starts the kernel in S; the others wait
; until the kernel starts them. After that it runs only when the kernel makes an
; ECALL, the M timer fires or another hart calls.
;
; Assemble it with `tas firmware.s -o firmware.tim` and run a kernel with
; `tvm --firmware firmware.tim kernel.tim`.

        .equ    CONSOLE, -2187          ; 0hX00: TX at +0, RX at +3
        .equ    TIMER, -4374            ; 0hU00: TIME at +0, TIMECMP at +3
        .equ    POWER, -6561            ; 0hQ00: EXIT at +0
        .equ    HARTS, -8742            ; 0hM00 + 6: how many harts there are
        .equ    CALL, -8739             ; 0hM00 + 9: CALL of hart 0, then the others
        .equ    KERNEL, 39366           ; 0h2000: the kernel region
        .equ    MEDELEG, 64333884       ; trits 1 … 9 and 12 … 16
        .equ    MIDELEG, 273            ; trits 1, 3 and 5: the S interrupts
        .equ    MTIE, 81                ; mie trit 4: M timer
        .equ    MSIE, 9                 ; mie trit 2: M software
        .equ    SSIP, 3                 ; mip trit 1: S software
        .equ    STIP, 27                ; mip trit 3: S timer
        .equ    MPP, 2187               ; mstatus trit 7
        .equ    ENOSYS, -38
        .equ    EINVAL, -22

; What the firmware keeps for each hart: SIZE trytes from `save` + SIZE × hart.
        .equ    KEPT0, 0                ; registers of the kernel, while it runs
        .equ    KEPT1, 3
        .equ    KEPT2, 6
        .equ    KEPT3, 9
        .equ    HART, 12                ; the hart's number
        .equ    ENTRY, 15               ; where start_hart starts it; 0 before
        .equ    VALUE, 18               ; and with what in a1
        .equ    SIGNAL, 21              ; 1: pass an S software interrupt on
        .equ    FENCE, 24               ; how many fences were asked of it,
        .equ    FENCED, 27              ; and how many of them it has made
        .equ    SIZE, 30

; Reset (spec §9.9): a0 = hart number, a1 = kernel entry, a2 = end of RAM.
_start:
        LA      t0, trap
        CSRW    mtvec, t0
        LI      t0, SIZE
        MUL     t0, a0, t0
        LA      s0, save
        ADD     s0, s0, t0              ; s0: what is kept for this hart
        CSRW    mscratch, s0
        SW      a0, HART(s0)
        LI      t0, MEDELEG
        CSRW    medeleg, t0
        LI      t0, MIDELEG
        CSRW    mideleg, t0
        LI      t0, MTIE + MSIE
        CSRW    mie, t0
        BNE     a0, zero, wait
        BEQ     a1, zero, no_kernel
        SW      a1, ENTRY(s0)
        LI      a1, KERNEL
        J       start

; A hart other than 0 waits, with interrupts off, until start_hart calls it. The
; call ends before the look, or it could hide a later one; and it begins again
; before the start, in case more than the start was asked.
wait:   WFI
        LI      t0, 3
        MUL     t0, a0, t0
        LI      t1, CALL
        ADD     t2, t0, t1              ; its CALL
        SW      zero, 0(t2)
        LW      t0, ENTRY(s0)
        BEQ     t0, zero, wait
        LI      t0, 1
        SW      t0, 0(t2)
        LW      a1, VALUE(s0)

; Starts the kernel in S (spec §9.10): MPP = S, mepc = its entry.
start:  LI      t0, MPP
        CSRC    mstatus, t0
        LW      t0, ENTRY(s0)
        CSRW    mepc, t0
        LI      t0, 0
        LI      t1, 0
        LI      t2, 0
        LI      s0, 0
        MRET

no_kernel:
        LA      a1, msg_no_kernel
        J       fatal

; Goes to label if reg is n: a branch does not reach all of them.
        .macro  CASE reg, n, label
        LI      t1, \n
        BNE     \reg, t1, not\@
        J       \label
not\@:
        .endm

; The trap handler. It keeps t0 … t3 and the caller's sp for the hart, so
; that the kernel sees no register change but a0.
trap:   CSRRW   sp, mscratch, sp        ; sp ← save, mscratch ← kernel's sp
        SW      t0, KEPT0(sp)
        SW      t1, KEPT1(sp)
        SW      t2, KEPT2(sp)
        SW      t3, KEPT3(sp)
        CSRR    t0, mcause
        CASE    t0, -4, timer
        CASE    t0, -2, called
        CASE    t0, 10, service
        J       unexpected

; An ECALL from S: return past it, with the result in a0.
service:
        CSRR    t1, mepc
        ADDI    t1, t1, 3
        CSRW    mepc, t1
        CASE    a5, 1, sbi_exit
        CASE    a5, 4, sbi_putchar
        CASE    a5, 5, sbi_getchar
        CASE    a5, 6, sbi_set_timer
        CASE    a5, 7, sbi_time
        CASE    a5, 8, sbi_harts
        CASE    a5, 9, sbi_start_hart
        CASE    a5, 10, sbi_call_hart
        CASE    a5, 11, sbi_fence
        LI      a0, ENOSYS
        J       done

sbi_exit:
        LI      t1, POWER
        SW      a0, 0(t1)               ; the machine stops here
stopped:
        J       stopped

sbi_putchar:
        BLT     a0, zero, einval
        LI      t1, 255
        BGT     a0, t1, einval
        LI      t1, CONSOLE
        SW      a0, 0(t1)
        LI      a0, 0
        J       done
einval: LI      a0, EINVAL
        J       done

sbi_getchar:
        LI      t1, CONSOLE
        LW      a0, 3(t1)               ; look at the next octet
        SW      zero, 3(t1)             ; and consume it
        J       done

sbi_set_timer:
        LW      t0, HART(sp)
        LI      t1, 3
        MUL     t0, t0, t1
        LI      t1, TIMER
        ADD     t1, t1, t0
        SW      a0, 3(t1)               ; TIMECMP of this hart
        LI      t1, STIP
        CSRC    mip, t1                 ; no S timer interrupt until then
        LI      t1, MTIE
        CSRS    mie, t1                 ; wake the firmware when it is time
        LI      a0, 0
        J       done

sbi_time:
        LI      t1, TIMER
        LW      a0, 0(t1)
        J       done

sbi_harts:
        LI      t1, HARTS
        LW      a0, 0(t1)
        J       done

; t2 ← what is kept for hart a0, or EINVAL for a hart that is not there.
        .macro  OTHER
        BLT     a0, zero, einval
        LI      t1, HARTS
        LW      t1, 0(t1)
        BGE     a0, t1, einval
        LI      t1, SIZE
        MUL     t2, a0, t1
        LA      t1, save
        ADD     t2, t2, t1
        .endm

; Calls hart a0: its M software interrupt; changes t0 and t1.
        .macro  RING
        LI      t0, 3
        MUL     t0, a0, t0
        LI      t1, CALL
        ADD     t0, t0, t1
        LI      t1, 1
        SW      t1, 0(t0)
        .endm

; The value first: the hart starts as soon as it sees an entry.
sbi_start_hart:
        OTHER
        LW      t1, ENTRY(t2)
        BNE     t1, zero, einval        ; it runs already
        BEQ     a1, zero, einval
        SW      a2, VALUE(t2)
        SW      a1, ENTRY(t2)
        RING
        LI      a0, 0
        J       done

sbi_call_hart:
        OTHER
        LW      t1, ENTRY(t2)
        BEQ     t1, zero, einval
        LI      t1, 1
        SW      t1, SIGNAL(t2)
        RING
        LI      a0, 0
        J       done

; Each other hart that runs makes a fence. This hart asks all of them, and then
; waits for each; it makes those that others ask of it meanwhile, or two harts
; that ask at once would wait forever.
sbi_fence:
        SFENCE.VMA zero
        LI      a0, 0
ask:    LI      t1, HARTS
        LW      t1, 0(t1)
        BGE     a0, t1, asked
        OTHER
        LW      t1, HART(sp)
        BEQ     a0, t1, next
        LW      t1, ENTRY(t2)
        BEQ     t1, zero, next
        ADDI    t2, t2, FENCE
again:  LR.W    t0, (t2)
        ADDI    t0, t0, 1
        SC.W    t1, t0, (t2)
        BNE     t1, zero, again
        RING
next:   ADDI    a0, a0, 1
        J       ask
asked:  LI      a0, 0
each:   LI      t1, HARTS
        LW      t1, 0(t1)
        BGE     a0, t1, made
        OTHER
        LW      t1, HART(sp)
        BEQ     a0, t1, enough
        LW      t3, FENCE(t2)           ; one that it was asked already, by now
until:  LW      t0, FENCED(t2)
        BGE     t0, t3, enough
        LW      t0, FENCE(sp)
        LW      t1, FENCED(sp)
        BEQ     t0, t1, until
        SFENCE.VMA zero
        SW      t0, FENCED(sp)
        J       until
enough: ADDI    a0, a0, 1
        J       each
made:   LI      a0, 0
        J       done

; Another hart called. The call ends first: what is asked after that calls again.
called: LW      t1, HART(sp)
        LI      t0, 3
        MUL     t0, t1, t0
        LI      t1, CALL
        ADD     t0, t0, t1
        SW      zero, 0(t0)
        LW      t0, SIGNAL(sp)
        BEQ     t0, zero, fence
        SW      zero, SIGNAL(sp)
        LI      t1, SSIP
        CSRS    mip, t1
fence:  LW      t0, FENCE(sp)
        SFENCE.VMA zero
        SW      t0, FENCED(sp)
        J       done

; The M timer fired: pass it on to S, and stay quiet until the next
; set_timer, since TIMECMP still holds a past time.
timer:  LI      t1, STIP
        CSRS    mip, t1
        LI      t1, MTIE
        CSRC    mie, t1

done:   LW      t0, KEPT0(sp)
        LW      t1, KEPT1(sp)
        LW      t2, KEPT2(sp)
        LW      t3, KEPT3(sp)
        CSRRW   sp, mscratch, sp
        MRET

unexpected:
        LA      a1, msg_trap

; fatal: writes the message at a1, ended by a 0 tryte, and stops the
; machine with status 70.
fatal:  LI      t1, CONSOLE
fatal_loop:
        LT      t0, 0(a1)
        BEQ     t0, zero, fatal_exit
        SW      t0, 0(t1)
        ADDI    a1, a1, 1
        J       fatal_loop
fatal_exit:
        LI      t0, 70
        LI      t1, POWER
        SW      t0, 0(t1)

msg_no_kernel:
        .asciz  "firmware: no kernel\n"
msg_trap:
        .asciz  "firmware: unexpected trap\n"
        .align
save:   .space  SIZE * 9                ; the platform has at most 9 harts
