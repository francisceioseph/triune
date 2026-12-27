/* <tobjc.h>: the TObjC runtime, libtobjc (ADR-0031).

   The types and functions that the C emitted by tobjc uses, and that C
   programs can use to send messages themselves. */
#ifndef TOBJC_H
#define TOBJC_H

#include <stddef.h>

typedef struct TOObject *id;
typedef struct TOClass *Class;
typedef const char *SEL;
typedef void (*IMP)(void);

/* The header of every object. refcount is −1 for an object that is never
   freed: classes and string literals. For any other it is 3 for each
   reference, less 1 while the object may have weak references, and 0 while
   it is being freed (ADR-0053). */
struct TOObject {
    struct TOClass *isa;
    __tword refcount;
};

struct TOMethod {
    SEL sel;
    IMP imp;
};

/* A selector's address and its implementation's, as words: to_msgSend
   reads them in one instruction each (ADR-0053). */
struct TOCacheEntry {
    __tword sel;
    __tword imp;
};

/* Methods that an extension adds to a class (TObjC phase F3). */
struct TOExtension {
    struct TOClass *cls;
    __tword method_count;
    const struct TOMethod *methods;
    struct TOExtension *next;
};

/* A class, and a metaclass, which holds the class methods. A class is an
   object: it begins with an object's header. */
struct TOClass {
    struct TOClass *isa;
    __tword refcount;
    struct TOClass *superclass;
    const char *name;
    __tword instance_size;
    __tword method_count;
    const struct TOMethod *methods;
    struct TOExtension *extensions;
    /* The cache of lookups: the address of a table of struct TOCacheEntry
       with room after its cache_size slots, so that a search need not wrap
       around (ADR-0053). msgsend.s knows the offsets of these two. */
    __tword cache;
    __tword cache_size;
    /* Where the class's own instance variables start in an instance, and
       their size, in trytes (ADR-0032). The compiler gives ivar_size and
       leaves instance_size 0; the runtime then lays the class out after
       its superclass, before the first instance. A class written by hand,
       with instance_size set, keeps that size. */
    __tword ivar_base;
    __tword ivar_size;
    /* How many entries the cache holds. */
    __tword cache_used;
};

/* Where to_msgSendSuper starts its lookup. */
struct TOSuper {
    id receiver;
    Class cls;
};

/* What the runtime keeps for each thread (ADR-0115): the start of the record that
   tp points to, which the C library makes (os/user/lib/thread.h). */
struct TOThread {
    int err;                      /* errno */
    __tword many;                 /* not 0 once there may be another thread */
    id error;                     /* being thrown */
    id actor;                     /* whose method runs, or nil */
    struct TOWork *task;          /* that runs, or NULL outside every task */
};
#define TO_THREAD ((struct TOThread *)__builtin_thread_pointer())

/* An immortal or allocated string of octets. */
struct TOString {
    struct TOObject base;
    __tword length;
    const char *chars;
};

/* Sending messages: trampolines in TAS (msgsend.s). Cast to the type of
   the implementation before calling. */
id to_msgSend(id receiver, SEL sel, ...);
id to_msgSendSuper(struct TOSuper *super, SEL sel, ...);
/* to_msgSend for a result of the type __tfloat or __tdouble: nil gives 0 there. */
id to_msgSendReal(id receiver, SEL sel, ...);

/* The lookup the trampolines call when the cache of cls has no sel: it
   aborts if no class has it. */
IMP to_lookup(Class cls, SEL sel);
IMP to_find(Class cls, SEL sel);

/* Fills *s for to_msgSendSuper and returns s. */
struct TOSuper *to_super(struct TOSuper *s, id receiver, Class cls);

/* to_retain and to_release, and to_store, to_clear and to_swap below, are
   in msgsend.s. to_release calls to_dead when the last reference goes. */
id to_alloc(Class cls);
id to_retain(id obj);
void to_release(id obj);
void to_dead(id obj);
void to_dead_weak(id obj);
/* Frees an object that to_alloc made: TOObject's dealloc calls it. */
void to_free(id obj);

/* ARC (ADR-0034). to_store puts owned, a reference the caller owns, into
   *slot, releases the value *slot held, and returns owned. to_clear
   releases *slot and sets it to nil. to_swap releases old and returns
   owned, for a variable that is in a register. to_live_objects counts the objects
   allocated and not yet freed. */
id to_store(id *slot, id owned);
void to_clear(id *slot);
id to_swap(id owned, id old);
long to_live_objects(void);

/* Weak references (ADR-0034). to_weak_store makes *slot a weak reference
   to obj, or to nothing if obj is nil, and returns obj; the runtime sets
   *slot to nil when obj is freed. to_weak_load returns the object *slot
   refers to, retained, or nil. */
id to_weak_store(id *slot, id obj);
id to_weak_load(id *slot);
Class to_class_of(id obj);
_Bool to_responds(id obj, SEL sel);

/* Errors (ADR-0037). to_error holds the error being thrown in this thread, owned, or
   nil; a call that may throw is followed by a test of it. to_throw puts
   err, owned, into it. to_caught takes the error out of it, owned, and
   leaves nil. to_is_kind tells whether obj is an instance of cls or of a
   subclass. to_fatal_error writes "fatal error: " and the description of
   the error in to_error to stderr, and aborts: try! calls it. */
#define to_error (TO_THREAD->error)
void to_throw(id err);
id to_caught(void);
_Bool to_is_kind(id obj, Class cls);
void to_fatal_error(void);

/* Returns obj, an object of class cls just created; aborts if it is nil,
   since `C(args)` never gives nil (TObjC phase F3). */
id to_created(id obj, Class cls);

/* The program module, generated by the tobjc driver: the extensions of the
   program and of the libraries it uses, ended by a null pointer. start.s
   gives them to to_attach before main runs. */
extern struct TOExtension *TO_extensions[];
void to_attach(struct TOExtension **extensions);

/* The Foundation classes: in foundation.c, and in Foundation.to, which
   tobjc compiles (ADR-0035). */
extern struct TOClass TO_cls_Foundation_TOObject, TO_meta_Foundation_TOObject;
extern struct TOClass TO_cls_Foundation_TOString, TO_meta_Foundation_TOString;
extern struct TOClass TO_cls_Foundation_TONumber, TO_meta_Foundation_TONumber;
extern struct TOClass TO_cls_Foundation_TOArray, TO_meta_Foundation_TOArray;
extern struct TOClass TO_cls_Foundation_TODictionary, TO_meta_Foundation_TODictionary;
extern struct TOClass TO_cls_Foundation_TOError, TO_meta_Foundation_TOError;
extern struct TOClass TO_cls_Foundation_TOFrozenArray, TO_meta_Foundation_TOFrozenArray;
extern struct TOClass TO_cls_Foundation_TOTask, TO_meta_Foundation_TOTask;
extern struct TOClass TO_cls_Foundation_TOTaskGroup, TO_meta_Foundation_TOTaskGroup;

/* Closures (ADR-0052). A closure is an object of class TOClosure followed
   by the values it captured. fn is its C function, whose first parameter
   is the closure itself; drop releases what it captured, and dealloc calls
   it. to_closure makes a closure of size trytes, owned by the caller, with
   the captures zeroed; the compiler then fills them. */
struct TOClosure {
    struct TOObject base;
    void *fn;
    void (*drop)(id closure);
};
id to_closure(void *fn, void (*drop)(id closure), size_t size);
extern struct TOClass TO_cls_Foundation_TOClosure, TO_meta_Foundation_TOClosure;

/* Tasks (ADR-0115). to_start runs a closure in a thread of its own: run calls it and
   puts its result, of size trytes, where it is told; counted says that the result
   is an object. If no thread can be made it has run when to_start returns.
   to_await waits for it, throws the error that it threw, and returns where the
   result is. to_end cancels the task if nobody waited for it, waits, and frees what
   it holds: the compiler calls it when the scope of the task ends. to_cancelled
   tells whether the task that runs, or one that waits for it, was cancelled. */
struct TOWork;
struct TOWork *to_start(id closure, void (*run)(id closure, void *result), size_t size, _Bool counted);
void *to_await(struct TOWork *w);
void to_cancel(struct TOWork *w);
void to_end(struct TOWork *w);
_Bool to_cancelled(void);
/* The same for a closure whose result is an object, for the Foundation. */
struct TOWork *to_start_object(id closure);
id to_await_object(struct TOWork *w);

/* Actors (ADR-0115): an object whose methods run one at a time. A method calls
   to_enter first, which lets go of the actor whose method runs in this thread and
   returns it, and to_leave last, which takes that one again. */
struct TOActor {
    struct TOObject base;
    __tword lock;
};
id to_enter(id actor);
void to_leave(id actor, id before);
extern struct TOClass TO_cls_Foundation_TOActor, TO_meta_Foundation_TOActor;

/* Collection literals (ADR-0035): a new TOArray of the n objects that
   follow, and a new TODictionary of the n pairs of key and value that
   follow. The result is owned by the caller. */
id to_array_literal(int n, ...);
id to_dictionary_literal(int n, ...);

/* String interpolation (ADR-0038): new strings, owned by the caller. A
   string of a C string, NULL giving "(null)"; of a number in decimal; of
   a tribool as "true", "unknown" or "false"; and
   of the n strings that follow joined, nil giving "nil". */
id to_string_of_cstring(const char *s);
id to_string_of_long(long n);
id to_string_of_double(double x);
id to_string_of_float(float x);
id to_string_of_tdouble(__tdouble x);
id to_string_of_tfloat(__tfloat x);
id to_string_of_tribool(long t);
id to_interpolate(int n, ...);

/* The selectors libtobjc itself sends. */
extern const char TO_sel_dealloc[], TO_sel_alloc[], TO_sel_init[], TO_sel_add_[], TO_sel_description[],
    TO_sel_set_forKey_[], TO_sel_initWithCString_[];

#endif
