/* <search.h>: tables, trees and lists to search in. */
#ifndef _SEARCH_H
#define _SEARCH_H
#include <stddef.h>
typedef struct { char *key; void *data; } ENTRY;
typedef enum { FIND, ENTER } ACTION;
typedef enum { preorder, postorder, endorder, leaf } VISIT;
/* There is one table at a time. It keeps the entries, not copies of their keys. */
int hcreate(size_t n);
void hdestroy(void);
ENTRY *hsearch(ENTRY e, ACTION what);
/* A tree that stays balanced. A node starts with the pointer to its key. */
void *tsearch(const void *key, void **root, int (*order)(const void *a, const void *b));
void *tfind(const void *key, void *const *root, int (*order)(const void *a, const void *b));
void *tdelete(const void *key, void **root, int (*order)(const void *a, const void *b));
void twalk(const void *root, void (*visit)(const void *node, VISIT when, int depth));
void *lfind(const void *key, const void *base, size_t *n, size_t size,
            int (*order)(const void *a, const void *b));
void *lsearch(const void *key, void *base, size_t *n, size_t size,
              int (*order)(const void *a, const void *b));
void insque(void *element, void *before);
void remque(void *element);
#endif
