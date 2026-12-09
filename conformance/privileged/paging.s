; Conformance: address translation, permissions, page faults and
; SFENCE.VMA (spec §8.2 to §8.10).
; expect: exit 0
;
; RAM is physical pages 9 … 17 (page n starts at n × 2187). The code is in
; pages 9 and 10; M builds the tables in pages 11 (root), 12 (level 1) and
; 13 (level 0). Every virtual page used here has VPN[2] = VPN[1] = 0, so
; it is one entry of the level-0 table:
;
;   virtual   physical  flags               (an entry is 9 × address + flags)
;   9, 10     9, 10     V R X A             the code, for S
;   109, 110  9, 10     V R X U A           the same code, for U
;   14        14        V R W A D
;   15        15        V R A               read-only
;   16        16        V R W U A D         user data
;   20        14        V R W A D           an alias of page 14
;   21        17        V R W               A = 0
;   22        17        V R W A             D = 0
;   23        17        V X A               execute-only
;   24        none                          invalid
;   25        17        V W A D             W without R: invalid
;   −1        14        V R W A D           a negative page
;
; The level-1 table also holds a pointer to a table in page 100, which has
; no memory behind it, and two superpages: index −1 maps PPN 0, index −2
; maps PPN 1, which is misaligned.
;
; The M handler records mcause, mepc and mtval in s1, s2 and s3 and returns
; past the instruction. After an instruction-page-fault it returns to ra.
; After an ECALL from U it returns to S at s4. An ECALL from S goes on to
; the environment: that is how the program exits from S.
;
; Every constant was computed with a separate program from the definitions
; of chapter 8.

_start:
        LA      t0, mhandler
        CSRW    mtvec, t0
        ; The tables.
        LI      a0, 24057               ; root: page 11
        LI      a1, 0
        LI      a2, 236197              ; V, pointer to page 12
        CALL    put
        LI      a0, 26244               ; level 1: page 12
        LI      a1, 0
        LI      a2, 255880              ; V, pointer to page 13
        CALL    put
        LI      a1, 1
        LI      a2, 1968301             ; V, pointer to page 100: no memory
        CALL    put
        LI      a1, -1
        LI      a2, 2929                ; superpage PPN 0, V R W A D
        CALL    put
        LI      a1, -2
        LI      a2, 22612               ; superpage PPN 1, misaligned
        CALL    put
        LI      a0, 28431               ; level 0: page 13
        LI      a1, 9
        LI      a2, 177907
        CALL    put
        LI      a1, 10
        LI      a2, 197590
        CALL    put
        LI      a1, 109
        LI      a2, 177988
        CALL    put
        LI      a1, 110
        LI      a2, 197671
        CALL    put
        LI      a1, 14
        LI      a2, 278491
        CALL    put
        LI      a1, 15
        LI      a2, 295978
        CALL    put
        LI      a1, 16
        LI      a2, 317938
        CALL    put
        LI      a1, 20
        LI      a2, 278491
        CALL    put
        LI      a1, 21
        LI      a2, 334624
        CALL    put
        LI      a1, 22
        LI      a2, 335353
        CALL    put
        LI      a1, 23
        LI      a2, 335368
        CALL    put
        LI      a1, 25
        LI      a2, 337537
        CALL    put
        LI      a1, -1
        LI      a2, 278491
        CALL    put
        ; Data: 777 in page 14, 999 in page 16, 555 in page 17.
        LI      t0, 777
        LI      t1, 30618
        SW      t0, 0(t1)
        LI      t0, 999
        LI      t1, 34992
        SW      t0, 0(t1)
        LI      t0, 555
        LI      t1, 37179
        SW      t0, 0(t1)
        ; satp: MODE = 1, root in page 11 (3²⁶ + 11).
        LI      t0, 2541865828340
        CSRW    satp, t0
        CSRR    a0, satp
        LI      a1, 2541865828340
        CALL    check                   ; 1: satp reads back
        ; M does not translate: virtual page 20 is physical page 20, which
        ; has no memory behind it.
        LI      t1, 43740
        LW      t0, 0(t1)
        MV      a0, s1
        LI      a1, 6
        CALL    check                   ; 2: load-access-fault in M

        ; Enter S: MPP = S.
        LI      t0, 2187
        CSRC    mstatus, t0
        LA      t0, supervisor
        CSRW    mepc, t0
        MRET

; Code run in S, with translation.
supervisor:
        LI      t1, 43740
        LW      a0, 0(t1)
        LI      a1, 777
        CALL    check                   ; 3: page 20 is an alias of page 14
        LI      t0, 444
        SW      t0, 3(t1)
        LI      t1, 30618
        LW      a0, 3(t1)
        LI      a1, 444
        CALL    check                   ; 4: a store through the alias
        LI      t1, -2187
        LW      a0, 0(t1)
        LI      a1, 777
        CALL    check                   ; 5: virtual page −1
        LI      t1, -1563705
        LW      a0, 0(t1)
        LI      a1, 777
        CALL    check                   ; 6: page −715 in the superpage of PPN 0
        LI      t1, -3158028
        LW      t0, 0(t1)
        MV      a0, s1
        LI      a1, 15
        CALL    check                   ; 7: a misaligned superpage
        MV      a0, s3
        LI      a1, -3158028
        CALL    check                   ; 8: mtval is the virtual address
        LI      t1, 32805
        LI      t0, 1
        SW      t0, 0(t1)
        MV      a0, s1
        LI      a1, 16
        CALL    check                   ; 9: a store to a read-only page
        LW      a0, 0(t1)
        LI      a1, 0
        CALL    check                   ; 10: which wrote nothing
        LI      t1, 45927
        LW      t0, 0(t1)
        MV      a0, s1
        LI      a1, 15
        CALL    check                   ; 11: A = 0
        MV      a0, s3
        LI      a1, 45927
        CALL    check                   ; 12
        LI      t1, 48114
        LW      a0, 0(t1)
        LI      a1, 555
        CALL    check                   ; 13: D = 0 allows a load
        SW      zero, 0(t1)
        MV      a0, s1
        LI      a1, 16
        CALL    check                   ; 14: but not a store
        LI      t1, 50301
        LW      t0, 0(t1)
        MV      a0, s1
        LI      a1, 15
        CALL    check                   ; 15: an execute-only page
        LI      t0, 19683
        CSRS    sstatus, t0             ; MXR (t9)
        LW      a0, 0(t1)
        LI      a1, 555
        CALL    check                   ; 16: readable with MXR
        CSRC    sstatus, t0
        LI      t1, 52488
        LW      t0, 0(t1)
        MV      a0, s1
        LI      a1, 15
        CALL    check                   ; 17: an invalid entry
        LI      t1, 54675
        SW      zero, 0(t1)
        MV      a0, s1
        LI      a1, 16
        CALL    check                   ; 18: W without R is invalid
        LI      t1, 847288609443
        LW      t0, 0(t1)
        MV      a0, s1
        LI      a1, 15
        CALL    check                   ; 19: page 3¹⁸ does not fit 18 trits
        LI      t1, 1594323
        LW      t0, 0(t1)
        MV      a0, s1
        LI      a1, 6
        CALL    check                   ; 20: a table with no memory behind it
        MV      a0, s3
        LI      a1, 1594323
        CALL    check                   ; 21: mtval is the virtual address
        LI      t1, 34992
        LW      t0, 0(t1)
        MV      a0, s1
        LI      a1, 15
        CALL    check                   ; 22: S may not read a U page
        LI      t0, 6561
        CSRS    sstatus, t0             ; SUM (t8)
        LW      a0, 0(t1)
        LI      a1, 999
        CALL    check                   ; 23: unless SUM = 1
        LA      t0, user
        LI      t1, 218700              ; 100 pages up: the U alias
        ADD     t0, t0, t1
        JALR    ra, t0, 0
        MV      a0, s1
        LI      a1, 14
        CALL    check                   ; 24: S may not execute a U page
        MV      a0, s3
        MV      a1, t0
        CALL    check                   ; 25
        LI      t1, 30618
        JALR    ra, t1, 0
        MV      a0, s1
        LI      a1, 14
        CALL    check                   ; 26: nor a page without X
        LI      s1, 0
        SFENCE.VMA zero
        SFENCE.VMA t1
        MV      a0, s1
        LI      a1, 0
        CALL    check                   ; 27: SFENCE.VMA is allowed in S

        ; Enter U at the alias of `user`, with a2 = page 16 and a3 = page 14.
        LI      t1, -729
        CSRS    sstatus, t1             ; SPP = U (t6)
        CSRW    sepc, t0
        LI      a2, 34992
        LI      a3, 30618
        LA      s4, back_from_u
        SRET
back_from_u:
        MV      a0, s5
        LI      a1, 999
        CALL    check                   ; 28: U reads a U page
        MV      a0, s6
        LI      a1, 15
        CALL    check                   ; 29: but not an S page
        MV      a0, s7
        LI      a1, 3
        CALL    check                   ; 30: SFENCE.VMA is illegal in U
        MV      a0, s8
        LI      a1, 0
        CALL    check                   ; 31: LR.W and SC.W through translation
        LW      a0, 0(a2)
        LI      a1, 1000
        CALL    check                   ; 32: SC.W stored 1000
        MV      a0, s1
        LI      a1, 9
        CALL    check                   ; 33: U returned with an ECALL
        LI      a0, 0
        LI      a5, 1
        ECALL

; Code run in U, through the alias in pages 109 and 110.
user:   LW      s5, 0(a2)
        LW      t0, 0(a3)
        MV      s6, s1
        SFENCE.VMA zero
        MV      s7, s1
        LR.W    t0, (a2)
        ADDI    t0, t0, 1
        SC.W    s8, t0, (a2)
        ECALL

; put: the entry for index a1 of the table at a0 ← a2. Clobbers t0.
put:    ADDI    t0, a1, 364
        SHI     t0, t0, 1
        ADD     t0, t0, a0
        SW      a2, 0(t0)
        RET

; The M handler. It uses gp as scratch.
mhandler:
        CSRR    s1, mcause
        CSRR    s2, mepc
        CSRR    s3, mtval
        LI      gp, 10
        BEQ     s1, gp, m_exit
        LI      gp, 9
        BEQ     s1, gp, m_from_u
        LI      gp, 14
        BEQ     s1, gp, m_fetch
        ADDI    gp, s2, 3
        CSRW    mepc, gp
        MRET
m_exit: ECALL
m_from_u:
        CSRW    mepc, s4
        LI      gp, 2187
        CSRC    mstatus, gp             ; MPP = S
        MRET
m_fetch:
        CSRW    mepc, ra
        MRET

; check: counts one check in s0 and exits with that count if a0 ≠ a1.
check:  ADDI    s0, s0, 1
        BNE     a0, a1, fail
        RET
fail:   MV      a0, s0
        LI      a5, 1
        ECALL
