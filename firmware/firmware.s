; The TRIUNE firmware for the full platform (spec §9.10).
;
; It runs in mode M. At reset it delegates traps to S, enables the M timer
; interrupt and starts the kernel in S. After that it runs only when the
; kernel makes an ECALL or the M timer fires.
;
; Assemble it with `tas firmware.s -o firmware.tim` and run a kernel with
; `tvm --firmware firmware.tim kernel.tim`.

        .equ    CONSOLE, -2187          ; 0hX00: TX at +0, RX at +3
        .equ    TIMER, -4374            ; 0hU00: TIME at +0, TIMECMP at +3
        .equ    POWER, -6561            ; 0hQ00: EXIT at +0
        .equ    KERNEL, 39366           ; 0h2000: the kernel region
        .equ    MEDELEG, 64333884       ; trits 1 … 9 and 12 … 16
        .equ    MIDELEG, 273            ; trits 1, 3 and 5: the S interrupts
        .equ    MTIE, 81                ; mie trit 4: M timer
        .equ    STIP, 27                ; mip trit 3: S timer
        .equ    MPP, 2187               ; mstatus trit 7
        .equ    ENOSYS, -38
        .equ    EINVAL, -22

; Reset (spec §9.9): a0 = hart number, a1 = kernel entry, a2 = end of RAM.
_start:
        LA      t0, trap
        CSRW    mtvec, t0
        LA      t0, save
        CSRW    mscratch, t0
        LI      t0, MEDELEG
        CSRW    medeleg, t0
        LI      t0, MIDELEG
        CSRW    mideleg, t0
        LI      t0, MTIE
        CSRW    mie, t0
        BEQ     a1, zero, no_kernel
        ; Start the kernel in S (spec §9.10): MPP = S, mepc = its entry.
        LI      t0, MPP
        CSRC    mstatus, t0
        CSRW    mepc, a1
        LI      a1, KERNEL
        LI      t0, 0
        MRET

no_kernel:
        LA      a1, msg_no_kernel
        J       fatal

; The trap handler. It keeps t0, t1 and the caller's sp in `save`, so
; that the kernel sees no register change but a0.
trap:   CSRRW   sp, mscratch, sp        ; sp ← save, mscratch ← kernel's sp
        SW      t0, 0(sp)
        SW      t1, 3(sp)
        CSRR    t0, mcause
        LI      t1, -4
        BEQ     t0, t1, timer
        LI      t1, 10
        BNE     t0, t1, unexpected
        ; An ECALL from S: return past it, with the result in a0.
        CSRR    t1, mepc
        ADDI    t1, t1, 3
        CSRW    mepc, t1
        LI      t1, 1
        BEQ     a5, t1, sbi_exit
        LI      t1, 4
        BEQ     a5, t1, sbi_putchar
        LI      t1, 5
        BEQ     a5, t1, sbi_getchar
        LI      t1, 6
        BEQ     a5, t1, sbi_set_timer
        LI      t1, 7
        BEQ     a5, t1, sbi_time
        LI      a0, ENOSYS
        J       done

sbi_exit:
        LI      t1, POWER
        SW      a0, 0(t1)               ; the machine stops here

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
        LI      t1, TIMER
        SW      a0, 3(t1)               ; TIMECMP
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

; The M timer fired: pass it on to S, and stay quiet until the next
; set_timer, since TIMECMP still holds a past time.
timer:  LI      t1, STIP
        CSRS    mip, t1
        LI      t1, MTIE
        CSRC    mie, t1

done:   LW      t0, 0(sp)
        LW      t1, 3(sp)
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
save:   .word   0, 0
