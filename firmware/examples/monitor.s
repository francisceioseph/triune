; The M3 demo: a monitor that runs three user programs, each in its own
; address space, and switches between them on timer interrupts.
;
; It is a kernel for the full platform (spec §9.6). It runs in mode S on
; the firmware, which it calls for the console and the timer (§9.10). Each
; process runs in mode U with its own page tables (§8.5):
;
;   virtual page   physical page     flags
;   1              its program       V R X U A           code, at 2187
;   2              its own stack     V R W U A D         stack, below 6561
;   18 … 35        the same          V R W X A D         the monitor, S only
;
; Processes A and B run the same program, `worker`, from the same physical
; page; each sees it at address 2187 and has its own stack. Process C,
; `intruder`, tries to read the monitor's memory and is stopped.
;
; System calls: ECALL with a5 = 1, exit(a0 = status); a5 = 2,
; write(a0 = address, a1 = count) to the console. The monitor copies the
; buffer with SUM set (§8.7), after checking that it lies in the user's
; pages; otherwise write returns −14 (EFAULT).
;
;   tas firmware/firmware.s -o firmware.tim
;   tas --text 0h2000 firmware/examples/monitor.s -o monitor.tim
;   tvm --firmware firmware.tim monitor.tim

        .equ    PAGE, 2187
        .equ    PTE_PAGE, 19683         ; 9 × 2187: the entry of page n is n × 19683 + flags
        .equ    POINTER, 1              ; V
        .equ    KFLAGS, 2956            ; V R W X A D: 1 + 3 + 9 + 27 + 729 + 2187
        .equ    UCODE, 841              ; V R X U A: 1 + 3 + 27 + 81 + 729
        .equ    USTACK, 3010            ; V R W U A D: 1 + 3 + 9 + 81 + 729 + 2187
        .equ    SATP_ON, 2541865828329  ; 3²⁶: satp.MODE = 1
        .equ    FIRST_KPAGE, 18         ; the monitor's pages: image, tables, stacks
        .equ    LAST_KPAGE, 35
        .equ    KSTACK_TOP, 78732       ; the end of page 35
        .equ    USER_CODE, 2187         ; virtual page 1
        .equ    USER_SP, 6561           ; the end of virtual page 2
        .equ    USER_LO, 2187           ; buffers must lie in virtual pages 1 and 2
        .equ    USER_HI, 6561
        .equ    STIE, 27                ; sie trit 3
        .equ    SUM, 6561               ; sstatus trit 8
        .equ    SPP, -729               ; sstatus trit 6: T, mode U
        .equ    QUANTUM, 1000           ; ticks between timer interrupts
        .equ    NPROC, 3
        .equ    EXIT, 1                 ; firmware services
        .equ    PUTCHAR, 4
        .equ    SET_TIMER, 6
        .equ    TIME, 7

; A process control block holds the user's registers, pc and satp:
;   0: pc;  3N: pN (N = 1 … 13);  39 + 3N: nN;  81: satp;  84: state
;   (1 = runnable, 0 = finished);  87: the process's letter.
        .equ    PCB_SIZE, 90
        .equ    PCB_A0, 15              ; a0 = p5
        .equ    PCB_A1, 18              ; a1 = p6
        .equ    PCB_A5, 30              ; a5 = p10
        .equ    PCB_SATP, 81
        .equ    PCB_STATE, 84
        .equ    PCB_NAME, 87

; Entry (spec §9.10): a2 = the first address above RAM.
_start:
        MV      sp, a2                  ; a stack for the message below
        LI      t0, KSTACK_TOP
        BGE     a2, t0, enough
        LA      a0, msg_small
        CALL    puts
        LI      a0, 1
        LI      a5, EXIT
        ECALL
enough: LI      sp, KSTACK_TOP
        LA      t0, trap
        CSRW    stvec, t0
        LA      a0, msg_start
        CALL    puts
        ; Process A: worker, tables in pages 23 … 25, stack in page 32.
        LA      a0, pcbs
        LI      a1, 23
        LI      a2, 21
        LI      a3, 32
        LI      a4, 65                  ; "A"
        CALL    setup
        ; Process B: the same program, tables 26 … 28, stack 33.
        LA      a0, pcbs
        ADDI    a0, a0, PCB_SIZE
        LI      a1, 26
        LI      a2, 21
        LI      a3, 33
        LI      a4, 66                  ; "B"
        CALL    setup
        ; Process C: intruder, tables 29 … 31, stack 34.
        LA      a0, pcbs
        ADDI    a0, a0, 2 * PCB_SIZE
        LI      a1, 29
        LI      a2, 22
        LI      a3, 34
        LI      a4, 67                  ; "C"
        CALL    setup
        ; Timer interrupts preempt the processes.
        LI      t0, STIE
        CSRS    sie, t0
        CALL    arm_timer
        LA      a0, pcbs                ; current = 0: start A
        J       resume

; setup: builds the tables of one process and its PCB.
; a0 = PCB, a1 = first of its three table pages (root, level 1, level 0),
; a2 = the physical page of its code, a3 = that of its stack, a4 = its
; letter, also passed to it in a0.
setup:  ADDI    sp, sp, -3
        SW      ra, 0(sp)
        MV      s2, a0
        MV      s3, a1
        MV      s4, a2
        MV      s5, a3
        MV      s6, a4
        LI      t1, PAGE
        MUL     s7, s3, t1              ; the root table
        ADD     s8, s7, t1              ; level 1
        ADD     s9, s8, t1              ; level 0
        ; root[0] → level 1, level 1[0] → level 0.
        LI      t1, PTE_PAGE
        ADDI    t2, s3, 1
        MUL     a2, t2, t1
        ADDI    a2, a2, POINTER
        MV      a0, s7
        LI      a1, 0
        CALL    put
        LI      t1, PTE_PAGE
        ADDI    t2, s3, 2
        MUL     a2, t2, t1
        ADDI    a2, a2, POINTER
        MV      a0, s8
        LI      a1, 0
        CALL    put
        ; The monitor's pages, for S only, at their own addresses.
        LI      t3, FIRST_KPAGE
k_loop: LI      t1, PTE_PAGE
        MUL     a2, t3, t1
        ADDI    a2, a2, KFLAGS
        MV      a0, s9
        MV      a1, t3
        CALL    put
        ADDI    t3, t3, 1
        LI      t1, LAST_KPAGE
        BLE     t3, t1, k_loop
        ; The user's code at virtual page 1, its stack at page 2.
        LI      t1, PTE_PAGE
        MUL     a2, s4, t1
        ADDI    a2, a2, UCODE
        MV      a0, s9
        LI      a1, 1
        CALL    put
        LI      t1, PTE_PAGE
        MUL     a2, s5, t1
        ADDI    a2, a2, USTACK
        MV      a0, s9
        LI      a1, 2
        CALL    put
        ; The PCB: pc, sp, a0, satp, state, letter.
        LI      t0, USER_CODE
        SW      t0, 0(s2)
        LI      t0, USER_SP
        SW      t0, 6(s2)
        SW      s6, PCB_A0(s2)
        LI      t0, SATP_ON
        ADD     t0, t0, s3
        SW      t0, PCB_SATP(s2)
        LI      t0, 1
        SW      t0, PCB_STATE(s2)
        SW      s6, PCB_NAME(s2)
        LW      ra, 0(sp)
        ADDI    sp, sp, 3
        RET

; put: the entry for index a1 of the table at a0 ← a2 (spec §8.5).
put:    ADDI    t0, a1, 364
        SHI     t0, t0, 1
        ADD     t0, t0, a0
        SW      a2, 0(t0)
        RET

; resume: runs the process whose PCB is at a0, in its address space.
resume: LW      t0, PCB_SATP(a0)
        CSRW    satp, t0
        SFENCE.VMA zero
        CSRW    sscratch, a0            ; the trap handler finds the PCB here
        LW      t0, 0(a0)
        CSRW    sepc, t0
        LI      t0, SPP
        CSRS    sstatus, t0             ; return to U
        MV      sp, a0
        LW      p1, 3(sp)
        LW      p3, 9(sp)
        LW      p4, 12(sp)
        LW      p5, 15(sp)
        LW      p6, 18(sp)
        LW      p7, 21(sp)
        LW      p8, 24(sp)
        LW      p9, 27(sp)
        LW      p10, 30(sp)
        LW      p11, 33(sp)
        LW      p12, 36(sp)
        LW      p13, 39(sp)
        LW      n1, 42(sp)
        LW      n2, 45(sp)
        LW      n3, 48(sp)
        LW      n4, 51(sp)
        LW      n5, 54(sp)
        LW      n6, 57(sp)
        LW      n7, 60(sp)
        LW      n8, 63(sp)
        LW      n9, 66(sp)
        LW      n10, 69(sp)
        LW      n11, 72(sp)
        LW      n12, 75(sp)
        LW      n13, 78(sp)
        LW      sp, 6(sp)
        SRET

; trap: every trap from a process lands here. The monitor itself runs
; with SIE = 0, so it is never interrupted.
trap:   CSRRW   sp, sscratch, sp        ; sp ← the PCB, sscratch ← the user's sp
        SW      p1, 3(sp)
        SW      p3, 9(sp)
        SW      p4, 12(sp)
        SW      p5, 15(sp)
        SW      p6, 18(sp)
        SW      p7, 21(sp)
        SW      p8, 24(sp)
        SW      p9, 27(sp)
        SW      p10, 30(sp)
        SW      p11, 33(sp)
        SW      p12, 36(sp)
        SW      p13, 39(sp)
        SW      n1, 42(sp)
        SW      n2, 45(sp)
        SW      n3, 48(sp)
        SW      n4, 51(sp)
        SW      n5, 54(sp)
        SW      n6, 57(sp)
        SW      n7, 60(sp)
        SW      n8, 63(sp)
        SW      n9, 66(sp)
        SW      n10, 69(sp)
        SW      n11, 72(sp)
        SW      n12, 75(sp)
        SW      n13, 78(sp)
        CSRR    t0, sscratch
        SW      t0, 6(sp)
        CSRR    t0, sepc
        SW      t0, 0(sp)
        MV      s0, sp                  ; s0: the current PCB from here on
        LI      sp, KSTACK_TOP
        CSRR    t0, scause
        LI      t1, -3
        BEQ     t0, t1, on_timer
        LI      t1, 9
        BEQ     t0, t1, on_syscall
        ; Any other trap is the process's fault: stop it.
        MV      s1, t0
        CSRR    s2, stval
        LA      a0, msg_monitor
        CALL    puts
        LW      a0, PCB_NAME(s0)
        CALL    putc
        LA      a0, msg_killed
        CALL    puts
        MV      a0, s1
        CALL    putnum
        LA      a0, msg_stval
        CALL    puts
        MV      a0, s2
        CALL    putnum
        LI      a0, 10
        CALL    putc
        SW      zero, PCB_STATE(s0)
        J       schedule

on_timer:
        CALL    arm_timer
        J       schedule

on_syscall:
        LW      t0, 0(s0)               ; return past the ECALL
        ADDI    t0, t0, 3
        SW      t0, 0(s0)
        LW      a5, PCB_A5(s0)
        LW      a0, PCB_A0(s0)
        LW      a1, PCB_A1(s0)
        LI      t1, 1
        BEQ     a5, t1, sys_exit
        LI      t1, 2
        BEQ     a5, t1, sys_write
        LI      a0, -38                 ; ENOSYS
ret_a0: SW      a0, PCB_A0(s0)
        MV      a0, s0
        J       resume

; write(a0 = address, a1 = count): the buffer must lie in the user's pages.
sys_write:
        LI      t1, USER_LO
        BLT     a0, t1, efault
        BLT     a1, zero, efault
        ADD     t2, a0, a1
        LI      t1, USER_HI
        BGT     t2, t1, efault
        MV      s1, a0
        MV      s2, a1
        MV      s3, a1
        LI      t0, SUM
        CSRS    sstatus, t0             ; S may read the user's pages
w_loop: BEQ     s3, zero, w_done
        LT      a0, 0(s1)
        CALL    putc
        ADDI    s1, s1, 1
        ADDI    s3, s3, -1
        J       w_loop
w_done: LI      t0, SUM
        CSRC    sstatus, t0
        MV      a0, s2
        J       ret_a0
efault: LI      a0, -14
        J       ret_a0

sys_exit:
        MV      s1, a0
        LA      a0, msg_monitor
        CALL    puts
        LW      a0, PCB_NAME(s0)
        CALL    putc
        LA      a0, msg_exited
        CALL    puts
        MV      a0, s1
        CALL    putnum
        LI      a0, 10
        CALL    putc
        SW      zero, PCB_STATE(s0)
        ; fall through

; schedule: resumes the next runnable process after the current one, in
; turn; when none is left, stops the machine.
schedule:
        LA      t0, current
        LW      s1, 0(t0)
        LI      s2, NPROC
sch_loop:
        ADDI    s1, s1, 1
        LI      t1, NPROC
        BLT     s1, t1, sch_in
        LI      s1, 0
sch_in: LI      t1, PCB_SIZE
        MUL     t2, s1, t1
        LA      a0, pcbs
        ADD     a0, a0, t2
        LW      t1, PCB_STATE(a0)
        BNE     t1, zero, sch_found
        ADDI    s2, s2, -1
        BNE     s2, zero, sch_loop
        LA      a0, msg_done
        CALL    puts
        LI      a0, 0
        LI      a5, EXIT
        ECALL
sch_found:
        LA      t0, current
        SW      s1, 0(t0)
        J       resume

; arm_timer: asks for the next timer interrupt, QUANTUM ticks from now.
arm_timer:
        LI      a5, TIME
        ECALL
        ADDI    a0, a0, QUANTUM
        LI      a5, SET_TIMER
        ECALL
        RET

; putc: writes the octet a0. puts: writes the octets at a0 up to a 0.
putc:   LI      a5, PUTCHAR
        ECALL
        RET
puts:   ADDI    sp, sp, -3
        SW      ra, 0(sp)
        MV      t2, a0
puts_loop:
        LT      a0, 0(t2)
        BEQ     a0, zero, puts_done
        CALL    putc
        ADDI    t2, t2, 1
        J       puts_loop
puts_done:
        LW      ra, 0(sp)
        ADDI    sp, sp, 3
        RET

; putnum: writes a0 in decimal.
putnum: ADDI    sp, sp, -30
        SW      ra, 0(sp)
        MV      s5, a0
        BGE     s5, zero, pn_digits
        LI      a0, 45                  ; "-"
        CALL    putc
        SUB     s5, zero, s5
pn_digits:
        LI      s6, 0                   ; digits stored, least significant first
pn_loop:
        LI      t1, 10
        REM     t0, s5, t1
        DIV     s5, s5, t1
        ADDI    t0, t0, 48
        ADD     t2, sp, s6
        ST      t0, 3(t2)
        ADDI    s6, s6, 1
        BNE     s5, zero, pn_loop
pn_out: ADDI    s6, s6, -1
        ADD     t2, sp, s6
        LT      a0, 3(t2)
        CALL    putc
        BNE     s6, zero, pn_out
        LW      ra, 0(sp)
        ADDI    sp, sp, 30
        RET

msg_start:
        .asciz  "[monitor] starting A, B and C, each in its own address space\n"
msg_monitor:
        .asciz  "[monitor] "
msg_exited:
        .asciz  " exited with status "
msg_killed:
        .asciz  " stopped: scause "
msg_stval:
        .asciz  ", stval "
msg_done:
        .asciz  "[monitor] every process has finished\n"
msg_small:
        .asciz  "[monitor] needs RAM up to page 35: run TVM with --ram 59049 or more\n"
        .align
current:
        .word   0
pcbs:   .space  3 * PCB_SIZE

; worker: prints its letter and a round number, three times, with some
; work in between. It runs at virtual address 2187 in A and in B.
        .org    3 * PAGE                ; physical page 21
worker: MV      s1, a0                  ; the letter the monitor passed
        LI      s0, 1
wk_loop:
        ; Build "<letter><round>\n" on the stack and write it.
        ADDI    sp, sp, -3
        ST      s1, 0(sp)
        ADDI    t0, s0, 48
        ST      t0, 1(sp)
        LI      t0, 10
        ST      t0, 2(sp)
        MV      a0, sp
        LI      a1, 3
        LI      a5, 2
        ECALL
        ADDI    sp, sp, 3
        LI      t0, 700
wk_wait:
        ADDI    t0, t0, -1
        BNE     t0, zero, wk_wait
        ADDI    s0, s0, 1
        LI      t0, 3
        BLE     s0, t0, wk_loop
        LI      a0, 0
        LI      a5, 1
        ECALL

; intruder: asks the monitor to print the monitor's own memory, then
; tries to read it directly.
        .org    4 * PAGE                ; physical page 22
intruder:
        LA      a0, c_hello
        CALL    uputs
        LI      a0, 39366               ; the monitor's first page
        LI      a1, 10
        LI      a5, 2
        ECALL
        LI      t0, -14
        BNE     a0, t0, c_bad
        LA      a0, c_refused
        CALL    uputs
        LI      t0, 39366
        LW      t0, 0(t0)               ; a load-page-fault: U = 0 there
c_bad:  LA      a0, c_oops
        CALL    uputs
        LI      a0, 1
        LI      a5, 1
        ECALL

; uputs: writes the octets at a0 up to a 0, with one write call.
uputs:  MV      a1, zero
up_len: ADD     t0, a0, a1
        LT      t0, 0(t0)
        BEQ     t0, zero, up_write
        ADDI    a1, a1, 1
        J       up_len
up_write:
        LI      a5, 2
        ECALL
        RET

c_hello:
        .asciz  "C: asking the monitor to write out its own memory\n"
c_refused:
        .asciz  "C: refused with EFAULT; reading it directly instead\n"
c_oops:
        .asciz  "C: this line should never appear\n"
