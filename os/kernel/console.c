/* console.c: the driver of the console, whose line discipline is in tty.c.

   Input arrives by interrupt (source 1, spec §9.8). When the buffer of the
   terminal is full, or the host's input has ended, the driver disables the
   source, so that a pending source cannot interrupt forever. Output goes
   straight to TX. The size of the terminal comes from ROWS and COLUMNS,
   read again at each timer tick (ADR-0046). */
#include "kernel.h"

#define RX ((volatile word *)(word)-2184)
#define ROWS ((volatile word *)(word)-2181)
#define COLUMNS ((volatile word *)(word)-2178)
#define PENDING ((volatile word *)(word)-8748)

static word host_rows;    /* what ROWS and COLUMNS showed last */
static word host_columns;

/* Takes the size from ROWS and COLUMNS; 0 there means unknown, and gives
   24 by 80 (ADR-0046). */
static void size_from_host(void) {
    host_rows = *ROWS;
    host_columns = *COLUMNS;
    tty_resize(tty_console(), host_rows > 0 ? host_rows : 24, host_columns > 0 ? host_columns : 80);
}

void consoleinit(void) {
    ttyinit();
    size_from_host();
}

/* At each timer tick: takes the new size of the host's terminal, if it has
   changed. */
void consoletick(void) {
    if (*ROWS != host_rows || *COLUMNS != host_columns)
        size_from_host();
}

/* Whether source 1 is pending: trit 1 of PENDING. */
static word input_pending(void) {
    word p = *PENDING;
    if ((p >> 1) - ((p >> 2) << 1) == 1)
        return 1;
    return 0;
}

/* Takes the input that has arrived, until the buffer is full. */
void consoleintr(void) {
    struct tty *t = tty_console();
    while (input_pending()) {
        if (tty_full(t)) {
            source_enable(SOURCE_CONSOLE, 0);        /* a read enables it again */
            return;
        }
        word c = *RX;
        *RX = 0;
        if (c == -1) {
            tty_end(t);
            source_enable(SOURCE_CONSOLE, 0);
            return;
        }
        tty_input(t, c);
    }
}
