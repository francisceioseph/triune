/* screen.c: the screen and the pointer (spec §9.8, ADR-0055).

   The framebuffer takes the last pages of RAM, reserved before kinit.
   /dev/screen takes lists of commands in words, as the blitter does, but
   only those that draw on the screen: a program names no address. The
   kernel checks each command and puts it in a list of the device's, which
   it runs when the list's page is full and at the end, waiting by reading
   STATUS as the disk driver does. The device reads glyphs and images from
   the program's own pages, or from a page of the kernel's when they cross
   from one page to the next.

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
#define OP_TARGET 1
#define OP_SOURCE 2
#define OP_FILL 3
#define OP_COPY 4
#define OP_GLYPH 5
/* Operations of /dev/screen's lists only: pixels that follow it, and the
   rectangle that cuts the commands after it. */
#define OP_IMAGE 6
#define OP_CLIP 7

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

/* The list being gathered: its words, and the trytes of the data page that
   its commands read. */
static word used, data_used;
/* Where the program's list is read: the page that holds src, and where it
   is in memory. */
static word src_page, src_frame;
/* The corner of the clip, from which the device counts. */
static word clip_x, clip_y;
/* Whether the source surface is the screen, as a list of the device's
   starts. */
static word source_is_screen;

/* The longest command of the device's: SOURCE and COPY, and the END. */
#define ROOM 14

/* Runs the list in the list page, and starts another with the same
   clip. */
static void run(void) {
    list[used] = OP_END;
    *LIST = (word)list;
    *COMMAND = 1;
    while (*STATUS == 0) {
    }
    /* Every command was checked, so the device took them all. */
    if (*STATUS != 1)
        panic("screen");
    *STATUS = 0;
    used = 5;                 /* TARGET stays */
    data_used = 0;
    source_is_screen = 1;
}

/* Sets the target to the rectangle w × h at x, y of the screen. */
static void clip(word x, word y, word w, word h) {
    word width = *WIDTH;
    word height = *HEIGHT;
    word right = x + w;
    word bottom = y + h;
    if (x < 0)
        x = 0;
    if (y < 0)
        y = 0;
    if (right > width)
        right = width;
    if (bottom > height)
        bottom = height;
    if (right <= x || bottom <= y) {
        x = 0;
        y = 0;
        right = 0;
        bottom = 0;
    }
    if (used > 5)
        run();
    clip_x = x;
    clip_y = y;
    list[0] = OP_TARGET;
    list[1] = *BASE + y * width + x;
    list[2] = width;
    list[3] = right - x;
    list[4] = bottom - y;
    used = 5;
}

/* Copies n words from user address src to dst. */
static word fetch_words(word *dst, word src, word n) {
    return copyin(myproc()->space, (tryte *)dst, src, 3 * n);
}

/* The n trytes at user address src, where the kernel can read them: in the
   program's page, or copied to spare if they cross into another. NULL if
   they are not mapped. */
static tryte *reach(word src, word n, tryte *spare) {
    word at = src - src_page;
    if (at < 0 || at >= PAGE) {
        src_page = src / PAGE * PAGE;
        src_frame = space_page(myproc()->space, src, ACCESS_READ);
        if (src_frame == 0) {
            src_page = -PAGE;
            return NULL;
        }
        at = src - src_page;
    }
    if (at + n <= PAGE)
        return (tryte *)(src_frame + at);
    if (copyin(myproc()->space, spare, src, n) < 0)
        return NULL;
    return spare;
}

/* The trytes of whole words that hold n trytes. */
static word in_words(word n) {
    return (n + 2) / 3 * 3;
}

/* As reach, for n trytes that the device reads when the list runs: those
   that cross a page go to the data page. */
static tryte *reach_data(word src, word n) {
    if (data_used + n > PAGE)
        run();
    tryte *spare = (tryte *)(data + data_used);
    tryte *t = reach(src, n, spare);
    if (t == spare)
        data_used = data_used + in_words(n);
    return t;
}

/* Whether a color and a weight may be given to the device. */
#define IS_COLOR(c) ((c) >= -9841 && (c) <= 9841)
#define IS_WEIGHT(k) ((k) >= 0 && (k) <= 27)

/* GLYPH w h x y fg bg, then the mask at src. Gives the trytes of the mask,
   padded to words, or −errno. */
static word glyph(word src, word end, const word *a) {
    word w = a[0];
    word h = a[1];
    if (!IS_COLOR(a[4]) || !IS_COLOR(a[5]))
        return -EINVAL;
    if (w <= 0 || h <= 0)
        return 0;
    if (w > 19683 || h > 19683 || w * h > 19683)
        return -EINVAL;
    word len = in_words((w * h + 8) / 9);
    if (src + len > end)
        return -EINVAL;
    tryte *mask = reach_data(src, len);
    if (mask == NULL)
        return -EFAULT;
    word *l = list + used;
    l[0] = OP_GLYPH;
    l[1] = (word)mask;
    l[2] = w;
    l[3] = h;
    l[4] = a[2] - clip_x;
    l[5] = a[3] - clip_y;
    l[6] = a[4];
    l[7] = a[5];
    used = used + 8;
    return len;
}

/* IMAGE w h x y weight, then w × h pixels at src, a band of rows at a
   time. Gives the trytes of the pixels, padded to words, or −errno. */
static word image(word src, word end, const word *a) {
    word w = a[0];
    word h = a[1];
    word x = a[2] - clip_x;
    word y = a[3] - clip_y;
    word weight = a[4];
    if (w > PAGE || h > 19683 || !IS_WEIGHT(weight))
        return -EINVAL;
    if (w <= 0 || h <= 0)
        return 0;
    word len = in_words(w * h);
    if (src + len > end)
        return -EINVAL;
    word band = PAGE / w;
    for (word row = 0; row < h; row = row + band) {
        word rows = h - row;
        if (rows > band)
            rows = band;
        if (used + ROOM > PAGE / 3)
            run();
        tryte *pixels = reach_data(src + row * w, w * rows);
        if (pixels == NULL)
            return -EFAULT;
        word *l = list + used;
        l[0] = OP_SOURCE;
        l[1] = (word)pixels;
        l[2] = w;
        l[3] = w;
        l[4] = rows;
        l[5] = OP_COPY;
        l[6] = 0;
        l[7] = 0;
        l[8] = w;
        l[9] = rows;
        l[10] = x;
        l[11] = y + row;
        l[12] = weight;
        used = used + 13;
        source_is_screen = 0;
    }
    return len;
}

/* Puts the commands of the program's list, from src to end, in lists of the
   device's. Returns 0, or −errno at the first that is wrong. */
static word gather(word src, word end) {
    word spare[7];
    while (src < end) {
        word *a = (word *)reach(src, 3, (tryte *)spare);
        if (a == NULL)
            return -EFAULT;
        word op = *a;
        src = src + 3;
        word count = 0;
        if (op == OP_FILL || op == OP_GLYPH)
            count = 6;
        else if (op == OP_COPY)
            count = 7;
        else if (op == OP_IMAGE)
            count = 5;
        else if (op == OP_CLIP)
            count = 4;
        else
            return op == OP_END ? 0 : -EINVAL;
        if (src + 3 * count > end)
            return -EINVAL;
        a = (word *)reach(src, 3 * count, (tryte *)spare);
        if (a == NULL)
            return -EFAULT;
        src = src + 3 * count;
        if (used + ROOM > PAGE / 3)
            run();
        word *l = list + used;
        if (op == OP_FILL) {
            if (!IS_COLOR(a[4]) || !IS_WEIGHT(a[5]))
                return -EINVAL;
            l[0] = OP_FILL;
            l[1] = a[0] - clip_x;
            l[2] = a[1] - clip_y;
            l[3] = a[2];
            l[4] = a[3];
            l[5] = a[4];
            l[6] = a[5];
            used = used + 7;
        } else if (op == OP_COPY) {
            if (!IS_WEIGHT(a[6]))
                return -EINVAL;
            if (!source_is_screen) {
                run();
                l = list + used;
            }
            l[0] = OP_COPY;
            l[1] = a[0];
            l[2] = a[1];
            l[3] = a[2];
            l[4] = a[3];
            l[5] = a[4] - clip_x;
            l[6] = a[5] - clip_y;
            l[7] = a[6];
            used = used + 8;
        } else if (op == OP_CLIP) {
            clip(a[0], a[1], a[2], a[3]);
        } else {
            word n = op == OP_GLYPH ? glyph(src, end, a) : image(src, end, a);
            if (n < 0)
                return n;
            src = src + n;
        }
    }
    return 0;
}

/* write on /dev/screen: runs the list of n trytes at src, up to its END or
   its end. Returns n, or −errno at the first command that fails; the
   commands before it have drawn. */
word screenwrite(word src, word n) {
    if (n < 0 || n % 3 != 0 || src % 3 != 0)
        return -EINVAL;
    src_page = -PAGE;         /* no page of a program */
    used = 0;
    data_used = 0;
    source_is_screen = 1;
    clip(0, 0, *WIDTH, *HEIGHT);
    word r = gather(src, src + n);
    if (used > 5)
        run();
    return r < 0 ? r : n;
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
        if (copyout(myproc()->space, arg, (tryte *)size, 6) < 0)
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
        if (copyin(myproc()->space, (tryte *)cursor, arg + 6, CURSOR_TRYTES) < 0)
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

/* Those who wait for the pointer look again. */
void pointer_wake_readers(void) {
    wakeup(&er);
    pollwake();
}

/* read on /dev/pointer: whole events, at least one, waiting for one. */
word pointerread(word dst, word n, word nonblock) {
    struct proc *p = myproc();
    if (n < 15)
        return -EINVAL;
    while (er == ew) {
        if (nonblock)
            return -EAGAIN;
        if (interrupted())
            return -ERESTART;
        word era = console_era;
        sleep(&er);
        if (era != console_era)
            return -EIO;
    }
    word done = 0;
    while (er != ew && done + 15 <= n) {
        /* Out of the ring first: the copy may wait for the disk, and more
           events come meanwhile. */
        word e[5];
        for (word i = 0; i < 5; i++)
            e[i] = events[er % NEVENT * 5 + i];
        er++;
        if (copyout(p->space, dst + done, (tryte *)e, 15) < 0)
            return done > 0 ? done : -EFAULT;
        done = done + 15;
    }
    return done;
}
