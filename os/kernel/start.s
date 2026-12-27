; start.s: the assembly of the Triune OS kernel (ADR-0028): its entry, the
; trap vectors, the context switch, and one small function for each
; control register and firmware service that the C code needs.
;
; Offsets in a trap frame (struct trapframe in kernel.h), in trytes:
; kernel_sp 0, epc 3, then ra, sp, gp, tp, a0 … a5, t0 … t2, s0 … s9,
; t3 … t5 from 6 to 81, and kernel_tp 84. In the kernel tp holds the hart
; (struct hart), which C asks for with myhart().

        .equ    SET_TIMER, 6
        .equ    TIME, 7
        .equ    EXIT, 1
        .equ    HARTS, 8
        .equ    START_HART, 9
        .equ    CALL_HART, 10
        .equ    FENCE, 11
        .equ    SSIP, 3                 ; sip trit 1: another hart called

        .global _start
; The firmware starts the kernel in S with a0 = the hart, a1 = 0h2000 and
; a2 = the end of RAM (spec §9.10). kmain takes them as its arguments.
_start:
        LA      sp, boot_stack_top
        CALL    kmain
halt:   J       halt

        .global hart_entry
; Another hart starts here (hartstart in hart.c): a1 is its struct hart, whose
; second word is its stack.
hart_entry:
        MV      tp, a1
        LW      sp, 3(a1)
        CALL    hart_main
        J       halt

; ----- traps -----

        .global uservec
; A trap from U. sscratch holds the process's trap frame.
uservec:
        CSRRW   a0, sscratch, a0        ; a0 ← the trap frame, sscratch ← the user's a0
        SW      ra, 6(a0)
        SW      sp, 9(a0)
        SW      gp, 12(a0)
        SW      tp, 15(a0)
        SW      a1, 21(a0)
        SW      a2, 24(a0)
        SW      a3, 27(a0)
        SW      a4, 30(a0)
        SW      a5, 33(a0)
        SW      t0, 36(a0)
        SW      t1, 39(a0)
        SW      t2, 42(a0)
        SW      s0, 45(a0)
        SW      s1, 48(a0)
        SW      s2, 51(a0)
        SW      s3, 54(a0)
        SW      s4, 57(a0)
        SW      s5, 60(a0)
        SW      s6, 63(a0)
        SW      s7, 66(a0)
        SW      s8, 69(a0)
        SW      s9, 72(a0)
        SW      t3, 75(a0)
        SW      t4, 78(a0)
        SW      t5, 81(a0)
        CSRR    t0, sscratch
        SW      t0, 18(a0)              ; the user's a0
        CSRR    t0, sepc
        SW      t0, 3(a0)
        LW      tp, 84(a0)              ; the hart
        LW      sp, 0(a0)               ; the process's kernel stack
        LA      t0, kernelvec
        CSRW    stvec, t0
        CALL    usertrap
        J       halt                    ; usertrap never returns

        .global userret
; userret(tf): returns to U with the registers of the trap frame. The
; caller has set sepc, sstatus, stvec and sscratch.
userret:
        LW      ra, 6(a0)
        LW      sp, 9(a0)
        LW      gp, 12(a0)
        LW      tp, 15(a0)
        LW      a1, 21(a0)
        LW      a2, 24(a0)
        LW      a3, 27(a0)
        LW      a4, 30(a0)
        LW      a5, 33(a0)
        LW      t0, 36(a0)
        LW      t1, 39(a0)
        LW      t2, 42(a0)
        LW      s0, 45(a0)
        LW      s1, 48(a0)
        LW      s2, 51(a0)
        LW      s3, 54(a0)
        LW      s4, 57(a0)
        LW      s5, 60(a0)
        LW      s6, 63(a0)
        LW      s7, 66(a0)
        LW      s8, 69(a0)
        LW      s9, 72(a0)
        LW      t3, 75(a0)
        LW      t4, 78(a0)
        LW      t5, 81(a0)
        LW      a0, 18(a0)
        SRET

        .global kernelvec
; A trap in S: an interrupt while the scheduler idles, or a bug. The
; caller-saved registers go on the current stack, which stays a multiple
; of 24 for the call.
kernelvec:
        ADDI    sp, sp, -48
        SW      ra, 0(sp)
        SW      a0, 3(sp)
        SW      a1, 6(sp)
        SW      a2, 9(sp)
        SW      a3, 12(sp)
        SW      a4, 15(sp)
        SW      a5, 18(sp)
        SW      t0, 21(sp)
        SW      t1, 24(sp)
        SW      t2, 27(sp)
        SW      t3, 30(sp)
        SW      t4, 33(sp)
        SW      t5, 36(sp)
        CALL    kerneltrap
        LW      ra, 0(sp)
        LW      a0, 3(sp)
        LW      a1, 6(sp)
        LW      a2, 9(sp)
        LW      a3, 12(sp)
        LW      a4, 15(sp)
        LW      a5, 18(sp)
        LW      t0, 21(sp)
        LW      t1, 24(sp)
        LW      t2, 27(sp)
        LW      t3, 30(sp)
        LW      t4, 33(sp)
        LW      t5, 36(sp)
        ADDI    sp, sp, 48
        SRET

        .global swtch
; swtch(old, new): saves the callee-saved registers in *old and loads
; them from *new; returns where new last called swtch.
swtch:
        SW      ra, 0(a0)
        SW      sp, 3(a0)
        SW      s0, 6(a0)
        SW      s1, 9(a0)
        SW      s2, 12(a0)
        SW      s3, 15(a0)
        SW      s4, 18(a0)
        SW      s5, 21(a0)
        SW      s6, 24(a0)
        SW      s7, 27(a0)
        SW      s8, 30(a0)
        SW      s9, 33(a0)
        LW      ra, 0(a1)
        LW      sp, 3(a1)
        LW      s0, 6(a1)
        LW      s1, 9(a1)
        LW      s2, 12(a1)
        LW      s3, 15(a1)
        LW      s4, 18(a1)
        LW      s5, 21(a1)
        LW      s6, 24(a1)
        LW      s7, 27(a1)
        LW      s8, 30(a1)
        LW      s9, 33(a1)
        RET

; ----- the registers of real numbers (spec §13.4, §13.7) -----

        .equ    FS_UNCHANGED, -59049

        .global reals_state, reals_store, reals_load, reals_drop
; reals_state(): the field FS of sstatus, in trit t10.
reals_state:
        CSRR    a0, sstatus
        SHL     a0, a0, 16
        SHR     a0, a0, 26
        RET

; reals_store(at): writes f1 … f13 and g1 … g13 at a0; they are unchanged now.
reals_store:
        FSD     f1, 0(a0)
        FSD     f2, 6(a0)
        FSD     f3, 12(a0)
        FSD     f4, 18(a0)
        FSD     f5, 24(a0)
        FSD     f6, 30(a0)
        FSD     f7, 36(a0)
        FSD     f8, 42(a0)
        FSD     f9, 48(a0)
        FSD     f10, 54(a0)
        FSD     f11, 60(a0)
        FSD     f12, 66(a0)
        FSD     f13, 72(a0)
        FSD     g1, 78(a0)
        FSD     g2, 84(a0)
        FSD     g3, 90(a0)
        FSD     g4, 96(a0)
        FSD     g5, 102(a0)
        FSD     g6, 108(a0)
        FSD     g7, 114(a0)
        FSD     g8, 120(a0)
        FSD     g9, 126(a0)
        FSD     g10, 132(a0)
        FSD     g11, 138(a0)
        FSD     g12, 144(a0)
        FSD     g13, 150(a0)
        LI      t0, FS_UNCHANGED
        CSRS    sstatus, t0
        RET

; reals_load(at): turns the registers on and reads them from a0.
reals_load:
        LI      t0, FS_UNCHANGED
        CSRS    sstatus, t0
        FLD     f1, 0(a0)
        FLD     f2, 6(a0)
        FLD     f3, 12(a0)
        FLD     f4, 18(a0)
        FLD     f5, 24(a0)
        FLD     f6, 30(a0)
        FLD     f7, 36(a0)
        FLD     f8, 42(a0)
        FLD     f9, 48(a0)
        FLD     f10, 54(a0)
        FLD     f11, 60(a0)
        FLD     f12, 66(a0)
        FLD     f13, 72(a0)
        FLD     g1, 78(a0)
        FLD     g2, 84(a0)
        FLD     g3, 90(a0)
        FLD     g4, 96(a0)
        FLD     g5, 102(a0)
        FLD     g6, 108(a0)
        FLD     g7, 114(a0)
        FLD     g8, 120(a0)
        FLD     g9, 126(a0)
        FLD     g10, 132(a0)
        FLD     g11, 138(a0)
        FLD     g12, 144(a0)
        FLD     g13, 150(a0)
        ; It goes on: loading them is no change.
; reals_drop(): what the registers hold does not matter.
reals_drop:
        LI      t0, FS_UNCHANGED
        CSRS    sstatus, t0
        RET

; ----- control registers -----

        .global r_scause, r_stval, r_sepc, w_sepc, w_stvec, w_sscratch
        .global w_sstatus, w_satp, sfence, w_sie, intr_on, intr_off, wfi
r_scause:
        CSRR    a0, scause
        RET
r_stval:
        CSRR    a0, stval
        RET
r_sepc:
        CSRR    a0, sepc
        RET
w_sepc:
        CSRW    sepc, a0
        RET
w_stvec:
        CSRW    stvec, a0
        RET
w_sscratch:
        CSRW    sscratch, a0
        RET
w_sstatus:
        CSRW    sstatus, a0
        RET
w_satp:
        CSRW    satp, a0
        SFENCE.VMA zero
        RET
sfence:
        SFENCE.VMA zero
        RET
w_sie:
        CSRW    sie, a0
        RET
intr_on:
        LI      t0, 1
        CSRS    sstatus, t0
        RET
intr_off:
        LI      t0, 1
        CSRC    sstatus, t0
        RET
wfi:
        WFI
        RET

; ----- the harts -----

        .global myhart, w_tp, clear_call, atomic_add
myhart: MV      a0, tp
        RET
w_tp:   MV      tp, a0
        RET
; Ends the S software interrupt.
clear_call:
        LI      t0, SSIP
        CSRC    sip, t0
        RET
; atomic_add(at, n): adds n to the word at a0; returns what it was.
atomic_add:
        MV      t0, a0
again:  LR.W    a0, (t0)
        ADD     t1, a0, a1
        SC.W    t2, t1, (t0)
        BNE     t2, zero, again
        RET

; ----- firmware services (spec §9.10) -----

        .global sbi_harts, sbi_start_hart, sbi_call_hart, sbi_fence
sbi_harts:
        LI      a5, HARTS
        ECALL
        RET
sbi_start_hart:
        LI      a5, START_HART
        ECALL
        RET
sbi_call_hart:
        LI      a5, CALL_HART
        ECALL
        RET
sbi_fence:
        LI      a5, FENCE
        ECALL
        RET

        .global sbi_set_timer, sbi_time, sbi_exit
sbi_set_timer:
        LI      a5, SET_TIMER
        ECALL
        RET
sbi_time:
        LI      a5, TIME
        ECALL
        RET
sbi_exit:
        LI      a5, EXIT
        ECALL

; ----- the boot stack -----

        .bss
        .align  24
boot_stack:
        .space  6552
boot_stack_top:
