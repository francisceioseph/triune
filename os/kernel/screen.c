/* screen.c: the screen and the pointer (spec §9.8, ADR-0055).

   The framebuffer takes the last pages of RAM, reserved before kinit.
   /dev/screen takes lists of commands in words, as the blitter does, but
   only those that draw on the screen: a program names no address. The
   kernel copies glyphs and images into a page of its own and runs one
   short list of the device's for each command, waiting by reading STATUS
   as the disk driver does.

   /dev/pointer gives the mouse's events, five words each. The kernel takes
   them from the device at its interrupt, and moves the cursor to the
   pointer itself, so that the cursor follows the mouse while programs are
   busy. */
#include "kernel.h"

#define WIDTH ((volatile word *)(word)-15309)
#define HEIGHT ((volatile word *)(word)-15306)
#define BASE ((volatile word *)(word)-15303)
#define LIST ((volatile word *)(word)-15300)
#define COMMAND ((volatile word *)(word)-15297)
#define STATUS ((volatile word *)(word)-15294)
#define CURSOR_X ((volatile word *)(word)-15291)
#define CURSOR_Y ((volatile word *)(word)-15288)
#define CURSOR ((volatile word *)(word)-15285)

#define KIND ((volatile word *)(word)-17496)
#define PX ((volatile word *)(word)-17493)
#define PY ((volatile word *)(word)-17490)
#define BUTTON ((volatile word *)(word)-17487)
#define BUTTONS ((volatile word *)(word)-17484)
#define NEXT ((volatile word *)(word)-17481)

/* The operations of the device's lists. */
#define OP_END 0
#define OP_SOURCE 2
#define OP_FILL 3
#define OP_COPY 4
#define OP_GLYPH 5
/* An operation of /dev/screen's lists only: pixels that follow it. */
#define OP_IMAGE 6

#define CURSOR_TRYTES 29

static word *list;        /* a page for the device's lists */
static word data;         /* a page for glyphs and images */
static word cursor;       /* a page for the cursor's mask */
static word hot_x, hot_y; /* the cursor's hot spot */

/* Reserves the framebuffer's pages below ram_end, and returns the new end
   of the RAM that kinit may give out. */
word screen_reserve(word ram_end) {
    word pixels = *WIDTH * *HEIGHT;
    if (pixels <= 0)
        return ram_end;
    word base = ram_end - (pixels + PAGE - 1) / PAGE * PAGE;
    *BASE = base;
    return base;
}

void screeninit(void) {
    list = (word *)kalloc();
    data = kalloc();
    cursor = kalloc();
    if (list == NULL || data == 0 || cursor == 0)
        panic("screeninit");
}

/* Runs the list in the list page: 0, or −EINVAL if the device refused
   it. */
static word run(void) {
    *LIST = (word)list;
    *COMMAND = 1;
    word status;
    do {
        status = *STATUS;
    } while (status == 0);
    *STATUS = 0;
    return status == 1 ? 0 : -EINVAL;
}

/* Copies n words from user address src to dst. */
static word fetch_words(word *dst, word src, word n) {
    return copyin(myproc()->root, (tryte *)dst, src, 3 * n);
}

/* The trytes of whole words that hold n trytes. */
static word in_words(word n) {
    if (n <= 0)
        return 0;
    return (n + 2) / 3 * 3;
}

/* GLYPH w h x y fg bg, then the mask: copies it to the data page. */
static word glyph(word src, word *a, word *used) {
    word w = a[0];
    word h = a[1];
    word len = 0;
    if (w > 0 && h > 0)
        len = (w * h + 8) / 9;
    if (len > PAGE)
        return -EINVAL;
    *used = in_words(len);
    if (len == 0)
        return 0;
    if (copyin(myproc()->root, (tryte *)data, src, len) < 0)
        return -EFAULT;
    list[0] = OP_GLYPH;
    list[1] = data;
    for (word i = 0; i < 6; i++)
        list[2 + i] = a[i];
    list[8] = OP_END;
    return run();
}

/* IMAGE w h x y weight, then w × h pixels: copies them to the data page a
   band of rows at a time. */
static word image(word src, word *a, word *used) {
    word w = a[0];
    word h = a[1];
    if (w > PAGE || h > 19683)
        return -EINVAL;
    *used = 0;
    if (w <= 0 || h <= 0)
        return 0;
    *used = in_words(w * h);
    word band = PAGE / w;
    for (word row = 0; row < h; row = row + band) {
        word rows = h - row;
        if (rows > band)
            rows = band;
        if (copyin(myproc()->root, (tryte *)data, src + row * w, w * rows) < 0)
            return -EFAULT;
        list[0] = OP_SOURCE;
        list[1] = data;
        list[2] = w;
        list[3] = w;
        list[4] = rows;
        list[5] = OP_COPY;
        list[6] = 0;
        list[7] = 0;
        list[8] = w;
        list[9] = rows;
        list[10] = a[2];
        list[11] = a[3] + row;
        list[12] = a[4];
        list[13] = OP_END;
        word r = run();
        if (r < 0)
            return r;
    }
    return 0;
}

/* write on /dev/screen: runs the list of n trytes at src, up to its END or
   its end. Returns n, or −errno at the first command that fails; the
   commands before it have drawn. */
word screenwrite(word src, word n) {
    if (n % 3 != 0)
        return -EINVAL;
    word end = src + n;
    while (src < end) {
        word op;
        if (fetch_words(&op, src, 1) < 0)
            return -EFAULT;
        src = src + 3;
        word count = 0;
        if (op == OP_END)
            return n;
        else if (op == OP_FILL || op == OP_GLYPH)
            count = 6;
        else if (op == OP_COPY)
            count = 7;
        else if (op == OP_IMAGE)
            count = 5;
        else
            return -EINVAL;
        word a[7];
        if (fetch_words(a, src, count) < 0)
            return -EFAULT;
        src = src + 3 * count;
        word r = 0;
        word used = 0;
        if (op == OP_GLYPH) {
            r = glyph(src, a, &used);
        } else if (op == OP_IMAGE) {
            r = image(src, a, &used);
        } else {
            list[0] = op;
            for (word i = 0; i < count; i++)
                list[1 + i] = a[i];
            list[1 + count] = OP_END;
            r = run();
        }
        if (r < 0)
            return r;
        src = src + used;
    }
    return n;
}

/* ioctl on /dev/screen (os/interface.md §3):
   - SCREEN_SIZE: the width and the height, two words at arg;
   - SCREEN_CURSOR: the cursor's hot spot, two words, then its mask of 29
     trytes, at arg; a null arg hides the cursor. */
word screenioctl(word request, word arg) {
    if (request == SCREEN_SIZE) {
        word size[2];
        size[0] = *WIDTH;
        size[1] = *HEIGHT;
        if (copyout(myproc()->root, arg, (tryte *)size, 6) < 0)
            return -EFAULT;
        return 0;
    }
    if (request == SCREEN_CURSOR) {
        if (arg == 0) {
            *CURSOR = 0;
            return 0;
        }
        word hot[2];
        if (fetch_words(hot, arg, 2) < 0)
            return -EFAULT;
        if (copyin(myproc()->root, (tryte *)cursor, arg + 6, CURSOR_TRYTES) < 0)
            return -EFAULT;
        *CURSOR_X = *CURSOR_X + hot_x - hot[0];
        *CURSOR_Y = *CURSOR_Y + hot_y - hot[1];
        hot_x = hot[0];
        hot_y = hot[1];
        *CURSOR = cursor;
        return 0;
    }
    return -EINVAL;
}

/* The pointer's events, five words each, in a ring. */
#define NEVENT 64
static word events[NEVENT * 5];
static word er, ew;       /* the next event to read, and to write */

void pointerintr(void) {
    while (*KIND != 0) {
        word e[5];
        e[0] = *KIND;
        e[1] = *PX;
        e[2] = *PY;
        e[3] = *BUTTON;
        e[4] = *BUTTONS;
        *NEXT = 0;
        *CURSOR_X = e[1] - hot_x;
        *CURSOR_Y = e[2] - hot_y;
        /* When the ring is full, a move takes the place of a move at its
           end, and anything else of the oldest event. */
        if (ew - er >= NEVENT) {
            word last = (ew - 1) % NEVENT * 5;
            if (e[0] == 1 && events[last] == 1) {
                for (word i = 0; i < 5; i++)
                    events[last + i] = e[i];
                continue;
            }
            er++;
        }
        word at = ew % NEVENT * 5;
        for (word i = 0; i < 5; i++)
            events[at + i] = e[i];
        ew++;
    }
    wakeup(&er);
}

word pointer_readable(void) {
    return er != ew;
}

/* read on /dev/pointer: whole events, at least one, waiting for one. */
word pointerread(word dst, word n) {
    struct proc *p = myproc();
    if (n < 15)
        return -EINVAL;
    while (er == ew) {
        if (interrupted(p))
            return -EINTR;
        sleep(&er);
    }
    word done = 0;
    while (er != ew && done + 15 <= n) {
        word at = er % NEVENT * 5;
        if (copyout(p->root, dst + done, (tryte *)&events[at], 15) < 0)
            return done > 0 ? done : -EFAULT;
        er++;
        done = done + 15;
    }
    return done;
}
