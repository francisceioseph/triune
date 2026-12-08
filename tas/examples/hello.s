; Prints "Hello, world!" and exits with status 0 (spec/10-assembly-language.md §10.9).
; Assembles to exactly the image of spec §9.5.
;
;   cargo run -p tas -- tas/examples/hello.s -o hello.tim
;   cargo run -p tvm -- hello.tim

_start:
        LI      a5, 2           ; service: write
        LI      a0, 1           ; descriptor: standard output
        LA      a1, message
        LI      a2, 14          ; count: 14 octets
        ECALL
        LI      a5, 1           ; service: exit
        LI      a0, 0           ; status 0
        ECALL
message:
        .ascii  "Hello, world!\n"
