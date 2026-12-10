/* spin: loops forever, to show that the timer preempts a process that
   never gives up the processor. */
int main(void) {
    volatile long n = 0;
    for (;;)
        n++;
}
