/* search.c: <search.h>. The tree is an AA tree, a red-black tree with fewer cases. */
#include <errno.h>
#include <search.h>
#include <stdlib.h>
#include <string.h>

typedef __tword word;

static ENTRY *table;
static word size, used;

/* The place of key, or the free one where it would be. */
static ENTRY *place(const char *key) {
    word h = 0;
    for (const char *p = key; *p != 0; p++)
        h = (h * 31 + *p) % 1000003;
    word i = h % size;
    while (table[i].key != NULL && strcmp(table[i].key, key) != 0)
        i = (i + 1) % size;
    return &table[i];
}

int hcreate(size_t n) {
    if (table != NULL)
        return 0;
    size = (word)n * 3 / 2 + 3;
    used = 0;
    table = calloc((size_t)size, sizeof(ENTRY));
    return table != NULL;
}

void hdestroy(void) {
    free(table);
    table = NULL;
}

ENTRY *hsearch(ENTRY e, ACTION what) {
    if (table == NULL) {
        errno = EINVAL;
        return NULL;
    }
    ENTRY *at = place(e.key);
    if (at->key != NULL)
        return at;
    if (what == FIND) {
        errno = ESRCH;
        return NULL;
    }
    if ((used + 1) * 4 > size * 3) {
        ENTRY *old = table;
        word n = size;
        ENTRY *more = calloc((size_t)(2 * n + 1), sizeof(ENTRY));
        if (more == NULL) {
            errno = ENOMEM;
            return NULL;
        }
        table = more;
        size = 2 * n + 1;
        for (word i = 0; i < n; i++) {
            if (old[i].key != NULL)
                *place(old[i].key) = old[i];
        }
        free(old);
        at = place(e.key);
    }
    used = used + 1;
    *at = e;
    return at;
}

struct node {
    const void *key;
    struct node *left, *right;
    word level;                   /* 1 for a leaf */
};

static word level(struct node *n) {
    return n == NULL ? 0 : n->level;
}

/* A left child of the same level becomes the parent; */
static struct node *skew(struct node *n) {
    if (n == NULL || n->left == NULL || n->left->level != n->level)
        return n;
    struct node *l = n->left;
    n->left = l->right;
    l->right = n;
    return l;
}

/* and of three of the same level to the right the middle one goes up. */
static struct node *split(struct node *n) {
    if (n == NULL || n->right == NULL || n->right->right == NULL
        || n->right->right->level != n->level)
        return n;
    struct node *r = n->right;
    n->right = r->left;
    r->left = n;
    r->level = r->level + 1;
    return r;
}

static struct node *insert(struct node *n, struct node *new, struct node **found,
                           int (*order)(const void *, const void *)) {
    if (n == NULL) {
        *found = new;
        return new;
    }
    int c = order(new->key, n->key);
    if (c == 0) {
        *found = n;
        return n;
    }
    if (c < 0)
        n->left = insert(n->left, new, found, order);
    else
        n->right = insert(n->right, new, found, order);
    return split(skew(n));
}

void *tsearch(const void *key, void **root, int (*order)(const void *, const void *)) {
    if (root == NULL)
        return NULL;
    void *there = tfind(key, root, order);
    if (there != NULL)
        return there;
    struct node *new = malloc(sizeof *new);
    if (new == NULL)
        return NULL;
    new->key = key;
    new->left = new->right = NULL;
    new->level = 1;
    struct node *found;
    *root = insert(*root, new, &found, order);
    return found;
}

void *tfind(const void *key, void *const *root, int (*order)(const void *, const void *)) {
    struct node *n = root == NULL ? NULL : *root;
    while (n != NULL) {
        int c = order(key, n->key);
        if (c == 0)
            return n;
        n = c < 0 ? n->left : n->right;
    }
    return NULL;
}

static struct node *lower(struct node *n) {
    word least = level(n->left) < level(n->right) ? level(n->left) : level(n->right);
    if (least + 1 < n->level) {
        n->level = least + 1;
        if (level(n->right) > n->level)
            n->right->level = n->level;
    }
    n = skew(n);
    n->right = skew(n->right);
    if (n->right != NULL)
        n->right->right = skew(n->right->right);
    n = split(n);
    n->right = split(n->right);
    return n;
}

/* Takes the first node out of the tree n, and puts it in *first. */
static struct node *without_first(struct node *n, struct node **first) {
    if (n->left == NULL) {
        *first = n;
        return n->right;
    }
    n->left = without_first(n->left, first);
    return lower(n);
}

static struct node *take_out(struct node *n, const void *key, struct node **gone,
                             int (*order)(const void *, const void *)) {
    if (n == NULL)
        return NULL;
    int c = order(key, n->key);
    if (c < 0) {
        n->left = take_out(n->left, key, gone, order);
    } else if (c > 0) {
        n->right = take_out(n->right, key, gone, order);
    } else {
        *gone = n;
        if (n->right == NULL)
            return n->left;
        struct node *next;
        struct node *right = without_first(n->right, &next);
        next->left = n->left;
        next->right = right;
        next->level = n->level;
        n = next;
    }
    return lower(n);
}

/* Returns the parent that the node had, or something else that is not NULL if it was
   the root. */
void *tdelete(const void *key, void **root, int (*order)(const void *, const void *)) {
    if (root == NULL)
        return NULL;
    struct node *n = *root, *parent = NULL;
    int c;
    while (n != NULL && (c = order(key, n->key)) != 0) {
        parent = n;
        n = c < 0 ? n->left : n->right;
    }
    if (n == NULL)
        return NULL;
    struct node *gone = NULL;
    *root = take_out(*root, key, &gone, order);
    free(gone);
    return parent != NULL ? (void *)parent : (void *)root;
}

static void walk(const struct node *n, void (*visit)(const void *, VISIT, int), int depth) {
    if (n->left == NULL && n->right == NULL) {
        visit(n, leaf, depth);
        return;
    }
    visit(n, preorder, depth);
    if (n->left != NULL)
        walk(n->left, visit, depth + 1);
    visit(n, postorder, depth);
    if (n->right != NULL)
        walk(n->right, visit, depth + 1);
    visit(n, endorder, depth);
}

void twalk(const void *root, void (*visit)(const void *, VISIT, int)) {
    if (root != NULL)
        walk(root, visit, 0);
}

void *lfind(const void *key, const void *base, size_t *n, size_t each,
            int (*order)(const void *, const void *)) {
    const char *p = base;
    for (size_t i = 0; i < *n; i++, p += each) {
        if (order(key, p) == 0)
            return (void *)p;
    }
    return NULL;
}

void *lsearch(const void *key, void *base, size_t *n, size_t each,
              int (*order)(const void *, const void *)) {
    void *p = lfind(key, base, n, each, order);
    if (p == NULL) {
        p = memcpy((char *)base + *n * each, key, each);
        *n = *n + 1;
    }
    return p;
}

struct queued {
    struct queued *next, *before;
};

void insque(void *element, void *before) {
    struct queued *e = element, *b = before;
    e->before = b;
    e->next = b == NULL ? NULL : b->next;
    if (b != NULL) {
        if (b->next != NULL)
            b->next->before = e;
        b->next = e;
    }
}

void remque(void *element) {
    struct queued *e = element;
    if (e->next != NULL)
        e->next->before = e->before;
    if (e->before != NULL)
        e->before->next = e->next;
}
