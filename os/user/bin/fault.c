/* fault: writes through a null pointer, to show that the kernel stops a
   process that touches memory it does not have. */
#include <stdio.h>

int main(void) {
    printf("writing to address 0...\n");
    volatile int *p = 0;
    *p = 1;
    printf("not reached\n");
    return 0;
}
