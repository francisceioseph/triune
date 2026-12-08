; Conformance: a store to the word just below RAM (spec §5.7, §9.2): the
; trytes 0h1000 − 3 … 0h1000 − 1 have no memory behind them.
; expect: trap store-access-fault

_start:
        ADDI    t0, zero, _start
        SW      t0, -3(t0)
