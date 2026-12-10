; end.s: linked last, so that kernel_end follows everything the kernel
; holds, its .bss included. kalloc hands out the pages above it.

        .global kernel_end
        .bss
        .align  3
kernel_end:
        .space  3
