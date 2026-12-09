/* <triune.h>: TRIUNE's own definitions for Tri-C programs (ADR-0022).

   The limits of the ternary types of spec §11.1, the functions of the
   tricc runtime (tricc/runtime/rt.s), which call the environment services
   of spec §9.4, and the prototypes of the tritwise built-ins of spec §11.7.
   The built-ins accept any ternary type: the prototypes show them for
   __tword. */
#ifndef __TRIUNE_H
#define __TRIUNE_H

#define TRIT_MIN ((__trit)-1)
#define TRIT_MAX ((__trit)1)
#define TRYTE_MIN ((__tryte)-9841)
#define TRYTE_MAX ((__tryte)9841)
#define TWORD_MIN ((__tword)-3812798742493L)
#define TWORD_MAX ((__tword)3812798742493L)

/* Environment services (spec §9.4). */
_Noreturn void __exit(int status);
int __write(int fd, const void *buf, int n);
int __read(int fd, void *buf, int n);

/* Tritwise built-ins (spec §11.7). */
__tword __builtin_tmin(__tword a, __tword b);
__tword __builtin_tmax(__tword a, __tword b);
__tword __builtin_tmul(__tword a, __tword b);
__tword __builtin_tsum(__tword a, __tword b);
__tword __builtin_tcons(__tword a, __tword b);

#endif
