; msgsend.s: sending messages in TObjC (ADR-0031).
;
; C cannot pass on a variable argument list, so the two entry points that
; send messages are written here. Each keeps the arguments it was given in
; a0-a5, finds the implementation through a lookup in C, and jumps to it:
; the implementation sees the caller's registers, stack arguments and
; return address, and returns straight to the caller.

        .global to_msgSend, to_msgSendSuper

; id to_msgSend(id receiver, SEL sel, ...)
to_msgSend:
        BEQ     a0, zero, msg_nil
        ADDI    sp, sp, -24     ; 7 words, in a frame that keeps sp a
        SW      a0, 0(sp)       ; multiple of 24 (spec §11.6)
        SW      a1, 3(sp)
        SW      a2, 6(sp)
        SW      a3, 9(sp)
        SW      a4, 12(sp)
        SW      a5, 15(sp)
        SW      ra, 18(sp)
        CALL    to_lookup       ; IMP to_lookup(receiver, sel)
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

; A message to nil gives 0, also as a 64-bit pair.
msg_nil:
        LI      a1, 0
        RET

; id to_msgSendSuper(struct TOSuper *super, SEL sel, ...): the receiver is
; super->receiver, and the lookup starts at super->cls.
to_msgSendSuper:
        ADDI    sp, sp, -24
        SW      a0, 0(sp)
        SW      a1, 3(sp)
        SW      a2, 6(sp)
        SW      a3, 9(sp)
        SW      a4, 12(sp)
        SW      a5, 15(sp)
        SW      ra, 18(sp)
        CALL    to_lookup_super ; IMP to_lookup_super(super, sel)
        MV      t0, a0
        LW      a0, 0(sp)
        LO32U   t1, 0(a0)       ; a0 = super->receiver, a pointer of 8
        LO32S   t2, 4(a0)       ; octets (spec §11.2)
        BSHI    t2, t2, 32
        ADD     a0, t2, t1
        LW      a1, 3(sp)
        LW      a2, 6(sp)
        LW      a3, 9(sp)
        LW      a4, 12(sp)
        LW      a5, 15(sp)
        LW      ra, 18(sp)
        ADDI    sp, sp, 24
        JALR    r0, t0, 0
