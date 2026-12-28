/* <limits.h>: the integer types of the C ABI (spec §11.2), and what a path
   may hold (os/interface.md). */
#ifndef _LIMITS_H
#define _LIMITS_H
#define CHAR_BIT 8
#define SCHAR_MIN (-128)
#define SCHAR_MAX 127
#define UCHAR_MAX 255
#define SHRT_MIN (-32768)
#define SHRT_MAX 32767
#define USHRT_MAX 65535
#define INT_MAX 2147483647
#define INT_MIN (-INT_MAX - 1)
#define UINT_MAX 4294967295u
#define LONG_MAX 9223372036854775807l
#define LONG_MIN (-LONG_MAX - 1)
#define ULONG_MAX 18446744073709551615ul
#define LLONG_MAX LONG_MAX
#define LLONG_MIN LONG_MIN
#define ULLONG_MAX ULONG_MAX
#define CHAR_MIN 0
#define CHAR_MAX 255
#define MB_LEN_MAX 4
#define NAME_MAX 255
#define PATH_MAX 1024
#define SYMLOOP_MAX 8
#define RE_DUP_MAX 255
#define ARG_MAX 8192
#define PIPE_BUF 512
#define MAX_CANON 512
#define MAX_INPUT 512
#define LINE_MAX 2048
#define SSIZE_MAX INT_MAX
#define NGROUPS_MAX 27
#define _POSIX_ARG_MAX 4096
#define _POSIX_OPEN_MAX 20
#define _POSIX_PIPE_BUF 512
#define _POSIX_NAME_MAX 14
#define _POSIX_PATH_MAX 256
#endif
