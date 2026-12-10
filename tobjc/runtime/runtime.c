/* runtime.c: lookup, allocation and reference counts of libtobjc
   (ADR-0031). */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <tobjc.h>

static int attached;

/* Objects allocated and not yet freed. */
static long live;

/* Attaches the program's extensions to their classes, once. */
static void attach_extensions(void) {
    attached = 1;
    for (long i = 0; TO_extensions[i] != NULL; i++) {
        struct TOExtension *e = TO_extensions[i];
        e->next = e->cls->extensions;
        e->cls->extensions = e;
    }
}

static IMP search(const struct TOMethod *m, long n, SEL sel) {
    for (long i = 0; i < n; i++)
        if (m[i].sel == sel)
            return m[i].imp;
    return NULL;
}

/* The implementation of sel in cls or its superclasses, without the cache;
   NULL if there is none. */
static IMP search_class(Class cls, SEL sel) {
    for (Class c = cls; c != NULL; c = c->superclass) {
        for (struct TOExtension *e = c->extensions; e != NULL; e = e->next) {
            IMP imp = search(e->methods, e->method_count, sel);
            if (imp != NULL)
                return imp;
        }
        IMP imp = search(c->methods, c->method_count, sel);
        if (imp != NULL)
            return imp;
    }
    return NULL;
}

/* The cache slot of sel: open addressing from the selector's address. */
static long slot(long size, SEL sel) {
    long h = (long)sel % size;
    return h < 0 ? h + size : h;
}

static void cache_put(Class cls, SEL sel, IMP imp);

static void cache_grow(Class cls) {
    long old_size = cls->cache_size;
    struct TOCacheEntry *old = cls->cache;
    long size = old_size == 0 ? 8 : old_size * 2;
    struct TOCacheEntry *table = malloc((size_t)size * sizeof(struct TOCacheEntry));
    if (table == NULL)
        return;
    memset(table, 0, (size_t)size * sizeof(struct TOCacheEntry));
    cls->cache = table;
    cls->cache_size = size;
    for (long i = 0; i < old_size; i++)
        if (old[i].sel != NULL)
            cache_put(cls, old[i].sel, old[i].imp);
    free(old);
}

static void cache_put(Class cls, SEL sel, IMP imp) {
    long used = 0;
    for (long i = 0; i < cls->cache_size; i++)
        if (cls->cache[i].sel != NULL)
            used++;
    if (2 * (used + 1) > cls->cache_size)
        cache_grow(cls);
    if (cls->cache_size == 0)
        return;
    long i = slot(cls->cache_size, sel);
    while (cls->cache[i].sel != NULL && cls->cache[i].sel != sel)
        i = (i + 1) % cls->cache_size;
    cls->cache[i].sel = sel;
    cls->cache[i].imp = imp;
}

static IMP cache_get(Class cls, SEL sel) {
    if (cls->cache_size == 0)
        return NULL;
    long i = slot(cls->cache_size, sel);
    while (cls->cache[i].sel != NULL) {
        if (cls->cache[i].sel == sel)
            return cls->cache[i].imp;
        i = (i + 1) % cls->cache_size;
    }
    return NULL;
}

static void say(const char *s) {
    write(2, s, strlen(s));
}

IMP to_find(Class cls, SEL sel) {
    IMP imp = cache_get(cls, sel);
    if (imp != NULL)
        return imp;
    if (!attached)
        attach_extensions();
    imp = search_class(cls, sel);
    if (imp != NULL)
        cache_put(cls, sel, imp);
    return imp;
}

/* Reports a selector that no class implements, and aborts. */
static IMP missing(Class cls, SEL sel) {
    fflush(stdout);
    say(cls->name);
    say(" does not respond to ");
    say(sel);
    say("\n");
    abort();
}

IMP to_lookup(id receiver, SEL sel) {
    IMP imp = to_find(receiver->isa, sel);
    return imp != NULL ? imp : missing(receiver->isa, sel);
}

IMP to_lookup_super(struct TOSuper *super, SEL sel) {
    IMP imp = to_find(super->cls, sel);
    return imp != NULL ? imp : missing(super->cls, sel);
}

struct TOSuper *to_super(struct TOSuper *s, id receiver, Class cls) {
    s->receiver = receiver;
    s->cls = cls;
    return s;
}

/* Lays out cls, after its superclass, unless it is laid out already: its
   instance variables start at the superclass's size, rounded up to 24, the
   largest alignment (spec §11.6). */
static void layout(Class cls) {
    if (cls->instance_size != 0)
        return;
    layout(cls->superclass);
    long base = (cls->superclass->instance_size + 23) / 24 * 24;
    cls->ivar_base = base;
    cls->instance_size = base + cls->ivar_size;
}

id to_alloc(Class cls) {
    layout(cls);
    id obj = malloc((size_t)cls->instance_size);
    if (obj == NULL)
        return NULL;
    memset(obj, 0, (size_t)cls->instance_size);
    obj->isa = cls;
    obj->refcount = 0t1;
    live++;
    return obj;
}

void to_free(id obj) {
    live--;
    free(obj);
}

long to_live_objects(void) {
    return live;
}

id to_store(id *slot, id owned) {
    id old = *slot;
    *slot = owned;
    to_release(old);
    return owned;
}

void to_clear(id *slot) {
    id old = *slot;
    *slot = NULL;
    to_release(old);
}

id to_retain(id obj) {
    if (obj != NULL && obj->refcount != -0t1)
        obj->refcount = obj->refcount + 0t1;
    return obj;
}

void to_release(id obj) {
    if (obj == NULL || obj->refcount == -0t1)
        return;
    obj->refcount = obj->refcount - 0t1;
    if (obj->refcount == 0t0)
        ((void (*)(id, SEL))to_msgSend)(obj, TO_sel_dealloc);
}

Class to_class_of(id obj) {
    return obj == NULL ? NULL : obj->isa;
}

_Bool to_responds(id obj, SEL sel) {
    return obj != NULL && to_find(obj->isa, sel) != NULL;
}

id to_created(id obj, Class cls) {
    if (obj == NULL) {
        fflush(stdout);
        fprintf(stderr, "cannot create a %s: out of memory\n", cls->name);
        abort();
    }
    return obj;
}
