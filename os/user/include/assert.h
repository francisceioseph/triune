/* <assert.h>: may be included again, with or without NDEBUG. */
#undef assert
#ifdef NDEBUG
#define assert(what) ((void)0)
#else
#define assert(what) ((what) ? (void)0 : __assert_failed(#what, __FILE__, __LINE__, __func__))
#endif
#ifndef _ASSERT_H
#define _ASSERT_H
_Noreturn void __assert_failed(const char *what, const char *file, int line, const char *function);
#define static_assert _Static_assert
#endif
