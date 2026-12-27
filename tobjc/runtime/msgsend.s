; msgsend.s: sending messages in TObjC (ADR-0031), and the counts of
; references. Every program spends much of its time here, so the common
; cases are written to take few instructions (ADR-0053).
;
; C cannot pass on a variable argument list, so the two entry points that
; send messages are written here. Each finds the implementation in the
; cache of the class with registers that carry no argument, and jumps to
; it: the implementation sees the caller's registers, stack arguments and
; return address, and returns straight to the caller. If the cache has no
; entry, the arguments wait in a frame while a lookup in C finds it. Those in
; f1 … f6 stay there: the lookup has nothing to do with real numbers.
;
; A pointer in memory is 8 octets (spec §11.2), so it takes four
; instructions to load. Offsets: isa 0 and refcount 9 in an object; cache
; 57 and cache_size 60 in a class; sel 0 and imp 3 in an entry of a cache.

        .section .text.to_msgSend
        .global to_msgSend, to_msgSendSuper, to_msgSendReal

; to_msgSend, for a result in f1: a message to nil gives 0 there. It is apart so
; that a program without ternary reals runs no instruction for them (spec §13.7).
to_msgSendReal:
        BNE     a0, zero, to_msgSend
        FMV     f1, f0
        RET

; id to_msgSend(id receiver, SEL sel, ...)
to_msgSend:
        BEQ     a0, zero, msg_nil
        LO32U   t0, 0(a0)       ; t0 = receiver->isa
        LO32S   t1, 4(a0)
        BSHI    t1, t1, 32
        ADD     t0, t0, t1
msg_class:
        LW      t2, 60(t0)      ; the slots of the cache
        BEQ     t2, zero, msg_slow
        LW      t1, 57(t0)
        REM.F   t3, a1, t2      ; slot sel mod size, 6 trytes each
        ADD     t3, t3, t3
        SHI     t3, t3, 1
        ADD     t1, t1, t3
msg_probe:
        LW      t2, 0(t1)
        BNE     t2, a1, msg_other
        LW      t1, 3(t1)
        JALR    r0, t1, 0
msg_other:
        BEQ     t2, zero, msg_slow
        ADDI    t1, t1, 6
        J       msg_probe

; A message to nil gives 0, also as a 64-bit pair.
msg_nil:
        LI      a1, 0
        RET

msg_slow:
        ADDI    sp, sp, -24     ; 7 words, in a frame that keeps sp a
        SW      a0, 0(sp)       ; multiple of 24 (spec §11.6)
        SW      a1, 3(sp)
        SW      a2, 6(sp)
        SW      a3, 9(sp)
        SW      a4, 12(sp)
        SW      a5, 15(sp)
        SW      ra, 18(sp)
        MV      a0, t0
        CALL    to_lookup       ; IMP to_lookup(cls, sel)
        MV      t0, a0
        LW      a0, 0(sp)
        LW      a1, 3(sp)
        LW      a2, 6(sp)
        LW      a3, 9(sp)
        LW      a4, 12(sp)
        LW      a5, 15(sp)
        LW      ra, 18(sp)
        ADDI    sp, sp, 24
        JALR    r0, t0, 0

; id to_msgSendSuper(struct TOSuper *super, SEL sel, ...): the receiver is
; super->receiver, and the lookup starts at super->cls.
to_msgSendSuper:
        LO32U   t0, 8(a0)       ; t0 = super->cls
        LO32S   t1, 12(a0)
        BSHI    t1, t1, 32
        ADD     t0, t0, t1
        LO32U   t2, 0(a0)       ; a0 = super->receiver
        LO32S   t1, 4(a0)
        BSHI    t1, t1, 32
        ADD     a0, t2, t1
        J       msg_class

        .section .text.to_retain
        .global to_retain

; The count is changed as if at once if the program may have a second thread,
; which `many` in the record of the thread, at 6(tp), says (ADR-0115).

; id to_retain(id obj): one more reference, which counts 3.
to_retain:
        BEQ     a0, zero, retained
        LW      t0, 9(a0)
        BLE     t0, zero, retained      ; never freed, or being freed
        LW      t1, 6(tp)
        BNE     t1, zero, retain_shared
        ADDI    t0, t0, 3
        SW      t0, 9(a0)
retained:
        RET
retain_shared:
        ADDI    t1, a0, 9
retain_again:
        LR.W    t0, (t1)
        ADDI    t0, t0, 3
        SC.W    t2, t0, (t1)
        BNE     t2, zero, retain_again
        RET

        .section .text.to_release
        .global to_release

; void to_release(id obj)
to_release:
        BEQ     a0, zero, released
        LW      t0, 9(a0)
        BLE     t0, zero, released
        LW      t1, 6(tp)
        BNE     t1, zero, release_shared
        ADDI    t0, t0, -3
        SW      t0, 9(a0)
        BGT     t0, zero, released
        J       to_dead
released:
        RET
; With other threads the count becomes 0 at once and never −1, which another
; would take for that of an object that lives for ever.
release_shared:
        ADDI    t1, a0, 9
release_again:
        LR.W    t0, (t1)
        ADDI    t0, t0, -3
        MV      t3, t0
        BGT     t0, zero, release_put
        LI      t3, 0
release_put:
        SC.W    t2, t3, (t1)
        BNE     t2, zero, release_again
        BGT     t0, zero, released
        BEQ     t0, zero, release_last
        J       to_dead_weak
release_last:
        J       to_dead

        .section .text.to_clear
        .global to_clear

; void to_clear(id *slot)
to_clear:
        LO32U   t0, 0(a0)
        LO32S   t1, 4(a0)
        BSHI    t1, t1, 32
        SO32    zero, 0(a0)
        SO32    zero, 4(a0)
        ADD     a0, t0, t1
        J       to_release

        .section .text.to_store
        .global to_store

; id to_store(id *slot, id owned)
to_store:
        LO32U   t0, 0(a0)
        LO32S   t1, 4(a0)
        BSHI    t1, t1, 32
        BSHI    t2, a1, -32
        SO32    a1, 0(a0)
        SO32    t2, 4(a0)
        MV      a0, a1
        ADD     a1, t0, t1
        J       to_swap

        .section .text.to_swap
        .global to_swap

; id to_swap(id owned, id old)
to_swap:
        BEQ     a1, zero, swapped
        LW      t0, 9(a1)
        BLE     t0, zero, swapped
        LW      t1, 6(tp)
        BNE     t1, zero, swap_last     ; to_release does it all
        ADDI    t0, t0, -3
        BLE     t0, zero, swap_last
        SW      t0, 9(a1)
        RET
swap_last:
        ADDI    sp, sp, -24
        SW      a0, 0(sp)
        SW      ra, 3(sp)
        MV      a0, a1
        CALL    to_release
        LW      a0, 0(sp)
        LW      ra, 3(sp)
        ADDI    sp, sp, 24
swapped:
        RET
