/* <stddef.h>: common definitions (C11 §7.19), for Tri-C on TRIUNE.
   The types follow the data model of spec §11.1: LP64, with 32-bit sizes
   (ADR-0050). */
#ifndef __STDDEF_H
#define __STDDEF_H

typedef unsigned int size_t;
typedef int ptrdiff_t;
typedef int wchar_t;
typedef long max_align_t;

#define NULL ((void *)0)
#define offsetof(type, member) ((size_t)&((type *)0)->member)

#endif
