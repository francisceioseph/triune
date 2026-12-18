/* <sys/screen.h>: the screen and the pointer (os/interface.md §2,
   ADR-0055). /dev/screen takes lists of commands in words, and
   /dev/pointer gives events of five words. Both read and write trytes,
   not octets. */
#ifndef _SYS_SCREEN_H
#define _SYS_SCREEN_H
/* ioctl on /dev/screen. */
#define SCREEN_SIZE 0x7401        /* struct screen_size */
#define SCREEN_CURSOR 0x7402      /* struct screen_cursor, or NULL to hide it */
/* The commands of a list, each followed by its arguments, one word each. */
#define SCREEN_END 0
#define SCREEN_FILL 3             /* x y w h color weight */
#define SCREEN_COPY 4             /* sx sy w h x y weight */
#define SCREEN_GLYPH 5            /* w h x y fg bg, then the mask's trytes */
#define SCREEN_IMAGE 6            /* w h x y weight, then w × h pixels */
#define SCREEN_CLIP 7             /* x y w h: cuts the commands after it */
#define SCREEN_OPAQUE 27          /* the weight that replaces a pixel */
/* A pixel of channels r, g and b, each in −13 … 13. */
#define SCREEN_PIXEL(r, g, b) ((__tword)(r) * 729 + (__tword)(g) * 27 + (__tword)(b))
/* The kinds of pointer events. */
#define POINTER_MOVE 1
#define POINTER_PRESS 2
#define POINTER_RELEASE 3
#define POINTER_WHEEL 4
struct screen_size {
    __tword width, height;
};
struct screen_cursor {
    __tword hot_x, hot_y;
    __tryte mask[29];             /* 16 × 16 trits: 1 white, −1 black, 0 clear */
};
struct pointer_event {
    __tword kind, x, y, button, buttons;
};
#endif
