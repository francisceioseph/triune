; A small kernel for the full platform: it sleeps with WFI and, on each
; console interrupt, copies the input that has arrived to the output in
; capitals. At the end of input it says how many interrupts it took and
; exits (spec §9.8).
;
;   tas firmware/firmware.s -o firmware.tim
;   tas --text 0h2000 firmware/examples/echo.s -o echo.tim
;   tvm --firmware firmware.tim echo.tim
;
; It reaches the console and the interrupt controller directly, at their
; physical addresses: satp is 0, so nothing is translated.

        .equ    EXIT, 1
        .equ    CONSOLE, -2187          ; TX at +0, RX at +3
        .equ    INTC, -8748             ; PENDING at +0, ENABLE at +3
        .equ    CONSOLE_SOURCE, 3       ; source 1: 0t10
        .equ    SEIE, 243               ; sie trit 5: S external, 0t100000
        .equ    SIE, 1                  ; sstatus trit 0

_start:
        MV      sp, a2
        LA      t0, handler
        CSRW    stvec, t0
        LI      s2, CONSOLE
        LI      s3, INTC
        ; Enable source 1 at the controller, S external in sie, then SIE.
        LI      t0, CONSOLE_SOURCE
        SW      t0, 3(s3)
        LI      t0, SEIE
        CSRS    sie, t0
        LI      t0, SIE
        CSRS    sstatus, t0
        ; Sleep. The handler does the work and exits at the end of input.
idle:   WFI
        J       idle

; The S handler. Only S external is enabled, and only the console can
; raise it. It copies octets while source 1 is pending: an octet that has
; arrived, or the end of input.
handler:
        ADDI    s1, s1, 1               ; count the interrupts
copy:   LW      t0, 0(s3)
        BEQ     t0, zero, done          ; nothing more has arrived
        LW      t0, 3(s2)
        LI      t1, -1
        BEQ     t0, t1, finish
        LI      t1, 97                  ; "a"
        BLT     t0, t1, put
        LI      t1, 122                 ; "z"
        BGT     t0, t1, put
        ADDI    t0, t0, -32
put:    SW      t0, 0(s2)
        SW      zero, 3(s2)             ; consume it
        J       copy
done:   SRET

finish: LA      a0, bye
        CALL    puts
        MV      a0, s1
        CALL    putnum
        LA      a0, interrupts
        CALL    puts
        LI      a0, 0
        LI      a5, EXIT
        ECALL

; Writes the string at a0, ending with 0, to TX.
puts:   LT      t0, 0(a0)
        BEQ     t0, zero, puts_end
        SW      t0, 0(s2)
        ADDI    a0, a0, 1
        J       puts
puts_end:
        RET

; Writes a0, a small positive number, in decimal.
putnum: LI      t1, 10
        DIV     t0, a0, t1
        BEQ     t0, zero, digit
        ADDI    sp, sp, -6
        SW      ra, 0(sp)
        SW      a0, 3(sp)
        MV      a0, t0
        CALL    putnum
        LW      a0, 3(sp)
        LW      ra, 0(sp)
        ADDI    sp, sp, 6
        LI      t1, 10
digit:  REM     t0, a0, t1
        ADDI    t0, t0, 48              ; "0"
        SW      t0, 0(s2)
        RET

bye:    .asciz  "bye after "
interrupts:
        .asciz  " interrupt(s)\n"
