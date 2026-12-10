/* missing.c: a message that no class implements aborts the program, after
   standard output is flushed. */
#include <stdio.h>
#include <tobjc.h>

extern const char TO_sel_fly[];

int main(void) {
    printf("before\n");
    ((void (*)(id, SEL))to_msgSend)((id)&TO_cls_Foundation_TOObject, TO_sel_fly);
    printf("after\n");
    return 0;
}
