/* main.c: the kernel starts here, in S, without translation, called by
   start.s with the firmware's a0 … a2 (spec §9.10). */
#include "net.h"

void kmain(word hart, word base, word ram_end) {
    word start = hartinit((word)kernel_end);
    consoleinit();
    kputs("Triune OS for TRIUNE, M4\n");
    if (ram_end > 581131827)
        panic("RAM must end in the kernel half, below 581 131 827");
    kinit(start, screen_reserve(ram_end));
    kvminit();
    procinit();
    trapinit();
    binit();
    screeninit();
    net_init();
    clockinit();                  /* before fsinit, which may date files */
    fsinit();
    kseal();
    kputs("memory: ");
    kputnum(kfree_pages());
    kputs(" free pages of 2187 trytes; disk: ");
    kputnum(disk_blocks());
    kputs(" blocks\n");
    userinit();
    kernel_lock();
    hartstart();
    scheduler();
}
