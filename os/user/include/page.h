/* page.h: the numbers of the module Page of the kit, which TObjC, without
   structures of its own, takes from here. */
#ifndef _PAGE_H
#define _PAGE_H

/* Octets from ... to - 1 of the text of a block, in one style, and the number
   of the link of the block that they are, or -1. In a block of code, a run is
   a line. A new line in one of words ends the line. */
struct page_run {
    int from;
    int to;
    int style;
    int link;
};

/* A part of a run on a line, from its row and column in the page. Its link has
   its number among those of the page. */
struct page_piece {
    int from;
    int to;
    int style;
    int link;
    int row;
    int column;
    int width;
};
#endif
