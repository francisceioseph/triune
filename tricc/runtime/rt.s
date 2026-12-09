; rt.s: the runtime of tricc (ADR-0022).
;
; The functions C programs call for the environment services of spec §9.4,
; and the routines the compiler calls for what has no instruction: copies
; of memory, and 64-bit division and shifts (spec §6.11). 64-bit values
; are pairs (lo, hi) of 32-bit halves in consecutive argument registers
; (spec §11.5); results come back in a0 (lo) and a1 (hi). The compiler
; wraps a returned high half to the signedness of its type.

        .global __exit, __write, __read
        .global __tricc_copy, __tricc_zero
        .global __udivdi3, __umoddi3, __divdi3, __moddi3
        .global __ashldi3, __lshrdi3, __ashrdi3

; ---- environment services (spec §9.4) ----

; void __exit(int status): does not return.
__exit:
        LI      a5, 1
        ECALL

; int __write(int fd, const void *buf, int n)
__write:
        LI      a5, 2
        ECALL
        RET

; int __read(int fd, void *buf, int n)
__read:
        LI      a5, 3
        ECALL
        RET

; ---- memory ----

; __tricc_copy(dst, src, n): copies n trytes with LT and ST, which copy
; any tryte, binary or ternary (spec §11.1).
__tricc_copy:
copy_loop:
        B3      a2, zero, copy_done, copy_done, +1
        LT      t0, 0(a1)
        ST      t0, 0(a0)
        ADDI    a0, a0, 1
        ADDI    a1, a1, 1
        ADDI    a2, a2, -1
        J       copy_loop
copy_done:
        RET

; __tricc_zero(dst, n): sets n trytes to 0.
__tricc_zero:
zero_loop:
        B3      a1, zero, zero_done, zero_done, +1
        ST      zero, 0(a0)
        ADDI    a0, a0, 1
        ADDI    a1, a1, -1
        J       zero_loop
zero_done:
        RET

; ---- 64-bit division ----

; neg64 lo, hi: (hi, lo) ← −(hi, lo), with lo in 0 … 2³² − 1. Uses t4.
.macro neg64 lo, hi
        SUB     \lo, zero, \lo
        BSHI    t4, \lo, -32    ; borrow: 0 or −1
        WRAPU   \lo, \lo, 32
        SUB     \hi, zero, \hi
        ADD     \hi, \hi, t4
.endm

; Unsigned division of n = (a1, a0) by d = (a3, a2), both with halves in
; 0 … 2³² − 1, one bit at a time from bit 63 down. Returns the quotient in
; (t1, t0) and the remainder in (t3, t2). Called with JAL t5; uses t0–t4,
; a4 and a5. A divisor of 0 raises integer-divide-by-zero, as DIV does.
udivmod:
        BOR     t4, a2, a3
        B3      t4, zero, +1, +2, +1
        J       udm_start
        DIV     t4, t4, zero    ; d = 0
udm_start:
        LI      t0, 0
        LI      t1, 0
        LI      t2, 0
        LI      t3, 0
        LI      a4, 63
udm_loop:
        BSHI    t3, t3, 1       ; r ← 2r + bit i of n
        BSHI    t4, t2, -31
        ADD     t3, t3, t4
        BSHI    t2, t2, 1
        WRAPU   t2, t2, 32
        CMPI    t4, a4, 32
        B3      t4, zero, udm_low, +1, +1
        ADDI    t4, a4, -32
        SUB     t4, zero, t4
        BSH     t4, a1, t4      ; hi >> (i − 32)
        J       udm_bit
udm_low:
        SUB     t4, zero, a4
        BSH     t4, a0, t4      ; lo >> i
udm_bit:
        BANDI   t4, t4, 1
        ADD     t2, t2, t4
        B3      t3, a3, udm_next, +1, udm_sub
        B3      t2, a2, udm_next, udm_sub, udm_sub
udm_sub:
        SUB     t2, t2, a2      ; r ← r − d
        BSHI    t4, t2, -32
        WRAPU   t2, t2, 32
        SUB     t3, t3, a3
        ADD     t3, t3, t4
        LI      a5, 1           ; q ← q + 2^i
        CMPI    t4, a4, 32
        B3      t4, zero, udm_qlow, +1, +1
        ADDI    t4, a4, -32
        BSH     a5, a5, t4
        BOR     t1, t1, a5
        J       udm_next
udm_qlow:
        BSH     a5, a5, a4
        BOR     t0, t0, a5
udm_next:
        ADDI    a4, a4, -1
        B3      a4, zero, udm_done, udm_loop, udm_loop
udm_done:
        JALR    zero, t5, 0

; unsigned long __udivdi3(unsigned long n, unsigned long d)
__udivdi3:
        WRAPU   a1, a1, 32
        WRAPU   a3, a3, 32
        JAL     t5, udivmod
        MV      a0, t0
        MV      a1, t1
        RET

; unsigned long __umoddi3(unsigned long n, unsigned long d)
__umoddi3:
        WRAPU   a1, a1, 32
        WRAPU   a3, a3, 32
        JAL     t5, udivmod
        MV      a0, t2
        MV      a1, t3
        RET

; Makes n and d non-negative, remembering their signs at 0(sp) and 3(sp).
.macro signs
        ADDI    sp, sp, -24
        WRAPS   a1, a1, 32
        WRAPS   a3, a3, 32
        CMP     t0, a1, zero
        SUB     t0, zero, t0
        TMAXI   t0, t0, 0       ; 1 if n < 0
        CMP     t1, a3, zero
        SUB     t1, zero, t1
        TMAXI   t1, t1, 0       ; 1 if d < 0
        SW      t0, 0(sp)
        SW      t1, 3(sp)
        BEQ     t0, zero, +6
        neg64   a0, a1
        LW      t1, 3(sp)
        BEQ     t1, zero, +6
        neg64   a2, a3
        WRAPU   a1, a1, 32
        WRAPU   a3, a3, 32
.endm

; long __divdi3(long n, long d): the quotient truncated toward zero.
__divdi3:
        signs
        JAL     t5, udivmod
        LW      a4, 0(sp)
        LW      a5, 3(sp)
        ADDI    sp, sp, 24
        MV      a0, t0
        MV      a1, t1
        BEQ     a4, a5, +6      ; signs equal: the quotient is positive
        neg64   a0, a1
        RET

; long __moddi3(long n, long d): the remainder, with the sign of n.
__moddi3:
        signs
        JAL     t5, udivmod
        LW      a4, 0(sp)
        ADDI    sp, sp, 24
        MV      a0, t2
        MV      a1, t3
        BEQ     a4, zero, +6    ; n ≥ 0: the remainder is positive
        neg64   a0, a1
        RET

; ---- 64-bit shifts, by k in 0 … 63 ----

; long __ashldi3(long v, int k): v << k.
__ashldi3:
        WRAPU   a1, a1, 32
        LI      t1, 1
        CMPI    t0, a2, 32
        B3      t0, zero, +1, shl_big, shl_big
        BSH     t1, t1, a2      ; 2^k
        BMULH   t2, a0, t1, 32  ; the bits that move from lo to hi
        BMULU   a0, a0, t1, 32
        BMULU   a1, a1, t1, 32
        ADD     a1, a1, t2
        RET
shl_big:
        ADDI    t0, a2, -32
        BSH     t1, t1, t0      ; 2^(k − 32)
        BMULU   a1, a0, t1, 32
        LI      a0, 0
        RET

; unsigned long __lshrdi3(unsigned long v, int k): v >> k, zeros entering.
__lshrdi3:
        WRAPU   a1, a1, 32
        J       shr
; long __ashrdi3(long v, int k): v >> k, copies of the sign entering.
__ashrdi3:
        WRAPS   a1, a1, 32
shr:
        CMPI    t0, a2, 32
        B3      t0, zero, +1, shr_big, shr_big
        SUB     t0, zero, a2
        BSH     a0, a0, t0      ; lo >> k
        LI      t1, 32
        SUB     t1, t1, a2
        LI      t2, 1
        BSH     t2, t2, t1      ; 2^(32 − k)
        BMULU   t2, a1, t2, 32  ; the bits that move from hi to lo
        ADD     a0, a0, t2
        BSH     a1, a1, t0      ; hi >> k, rounding toward −∞
        RET
shr_big:
        ADDI    t0, a2, -32
        SUB     t0, zero, t0
        BSH     a0, a1, t0      ; hi >> (k − 32)
        WRAPU   a0, a0, 32
        BSHI    a1, a1, -32     ; 0, or −1 for a negative signed value
        RET
