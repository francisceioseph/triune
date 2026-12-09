; A small kernel for the full platform: it prints a greeting through the
; firmware, takes three S timer interrupts, prints a line for each, and
; exits (spec §9.10).
;
;   tas firmware/firmware.s -o firmware.tim
;   tas --text 0h2000 firmware/examples/ticks.s -o ticks.tim
;   tvm --firmware firmware.tim ticks.tim

        .equ    PUTCHAR, 4
        .equ    SET_TIMER, 6
        .equ    TIME, 7
        .equ    EXIT, 1
        .equ    PERIOD, 1000            ; ticks between interrupts
        .equ    STIE, 27                ; sie trit 3: S timer
        .equ    SIE, 1                  ; sstatus trit 0

; Entry (spec §9.10): a2 = the first address above RAM, where the stack
; starts.
_start:
        MV      sp, a2
        LA      t0, handler
        CSRW    stvec, t0
        LA      a0, hello
        CALL    puts
        ; Ask for the first interrupt, then enable it.
        CALL    next_tick
        LI      t0, STIE
        CSRS    sie, t0
        LI      t0, SIE
        CSRS    sstatus, t0
        ; Wait: the handler counts the interrupts in s1.
wait:   WFI
        LI      t0, 3
        BLT     s1, t0, wait
        LA      a0, bye
        CALL    puts
        LI      a0, 0
        LI      a5, EXIT
        ECALL

; The S trap handler. Only the timer is expected; anything else exits
; with status 1. It saves every register it changes, except s1, where it
; counts the interrupts. After the third it stops the timer.
handler:
        ADDI    sp, sp, -18
        SW      ra, 0(sp)
        SW      a0, 3(sp)
        SW      a5, 6(sp)
        SW      t0, 9(sp)
        SW      t1, 12(sp)
        SW      t2, 15(sp)
        CSRR    t0, scause
        LI      t1, -3
        BNE     t0, t1, broken
        ADDI    s1, s1, 1
        LA      a0, tick
        CALL    puts
        LI      t0, 3
        BLT     s1, t0, again
        ; set_timer with the largest word clears the interrupt for good.
        LI      a0, 3812798742493
        LI      a5, SET_TIMER
        ECALL
        J       restore
again:  CALL    next_tick
restore:
        LW      ra, 0(sp)
        LW      a0, 3(sp)
        LW      a5, 6(sp)
        LW      t0, 9(sp)
        LW      t1, 12(sp)
        LW      t2, 15(sp)
        ADDI    sp, sp, 18
        SRET
broken: LI      a0, 1
        LI      a5, EXIT
        ECALL

; next_tick: asks for an S timer interrupt PERIOD ticks from now.
next_tick:
        LI      a5, TIME
        ECALL
        ADDI    a0, a0, PERIOD
        LI      a5, SET_TIMER
        ECALL
        RET

; puts: writes the octets at a0, up to a 0 octet.
puts:   MV      t2, a0
puts_loop:
        LT      a0, 0(t2)
        BEQ     a0, zero, puts_done
        LI      a5, PUTCHAR
        ECALL
        ADDI    t2, t2, 1
        J       puts_loop
puts_done:
        RET

hello:  .asciz  "Hello from mode S.\n"
tick:   .asciz  "tick\n"
bye:    .asciz  "Three ticks: bye.\n"
