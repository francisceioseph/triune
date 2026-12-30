/* net.c: the network up to UDP (ADR-0117): the card (spec §9.8), the addresses of
   its neighbors, IP, ICMP and UDP. TCP is in tcp.c, and the calls of programs in
   socket.c.

   A packet that comes is taken to its end at once, in the interrupt, and one that
   goes is made in one place, `out`. So nothing here may sleep between ip_payload
   and ip_send; what a program sends is copied into the kernel first.

   Numbers in packets have their most significant octet first. Those of 32 bits
   fit a word with room to spare, so sums and comparisons need no care. */
#include "net.h"

#define STATION ((volatile word *)(word)-19683)
#define LINK ((volatile word *)(word)-19680)
#define SEND_ADDRESS ((volatile word *)(word)-19677)
#define SEND ((volatile word *)(word)-19674)
#define RECEIVE_ADDRESS ((volatile word *)(word)-19671)
#define RECEIVED ((volatile word *)(word)-19668)

#define VENDOR 152658             /* 0x025452, the first half of our addresses */
#define ALL 16777215              /* 0xFFFFFF, twice: every card */
#define T_IP 2048                 /* 0x0800 */
#define T_ARP 2054                /* 0x0806 */
#define TTL 64
#define SECOND 1000000            /* ticks */

struct inet inets[NINET];
static word used;                 /* how many of them */
word net_host;
static word others;               /* 2^(32 − n) for a network /n: how many it has */
static word gateway;
static word station;
static word linked;
static word sent, received, lost;

/* A card in the same network, by its address of IP. */
#define NNEAR 27
#define FRESH (60 * SECOND)       /* after that it is asked again, but used */
struct near {
    word host;                    /* 0 if free */
    word known, high, low;        /* its address in two halves */
    word at, asked;               /* when it was heard, and asked last */
    word tries;                   /* questions without an answer */
};
static struct near nears[NNEAR];

static tryte out[FRAME];
static tryte in[FRAME];
/* A frame that waits for the address of its receiver, the last one. */
static tryte held[FRAME];
static word held_size, held_for;

/* What the machine sends itself: a page each. */
#define NLOOP 27
static word loops[NLOOP];
static word loop_first, loop_count, looping;

word get16(const tryte *p) {
    return (word)p[0] * 256 + p[1];
}

word get32(const tryte *p) {
    return get16(p) * 65536 + get16(p + 2);
}

void put16(tryte *p, word v) {
    p[0] = (tryte)(v / 256);
    p[1] = (tryte)(v % 256);
}

void put32(tryte *p, word v) {
    put16(p, v / 65536);
    put16(p + 2, v % 65536);
}

static void put24(tryte *p, word v) {
    p[0] = (tryte)(v / 65536);
    put16(p + 1, v % 65536);
}

static word get24(const tryte *p) {
    return (word)p[0] * 65536 + get16(p + 1);
}

/* Adds the n octets at p, two at a time, to a sum that checksum() ends. */
word sum_of(const tryte *p, word n, word sum) {
    word high = 0;
    const tryte *end = p + n / 2 * 2;
    for (; p < end; p = p + 2) {
        high = high + p[0];
        sum = sum + p[1];
    }
    if (n % 2 != 0)
        high = high + p[0];
    return sum + high * 256;
}

word checksum(word sum) {
    while (sum > 65535)
        sum = sum / 65536 + sum % 65536;
    return 65535 - sum;
}

/* What the sums of UDP and TCP have besides their own octets. */
word pseudo_sum(word from, word to, word protocol, word n) {
    return from / 65536 + from % 65536 + to / 65536 + to % 65536 + protocol + n;
}

/* ----- rings ----- */

word ring_new(struct ring *r, word pages, word start) {
    if (kcommit(pages) < 0)
        return -ENOBUFS;
    for (word i = 0; i < pages; i++)
        r->page[i] = kalloc_raw();
    r->size = pages * PAGE;
    r->start = start;
    r->end = start;
    return 0;
}

static void ring_free(struct ring *r) {
    for (word i = 0; i < r->size / PAGE; i++)
        kfree(r->page[i]);
    kuncommit(r->size / PAGE);
    r->size = 0;
}

/* Where octet number k is, and in *n how many follow it there, at most *n. */
static tryte *ring_at(struct ring *r, word k, word *n) {
    word at = k % r->size;
    word left = PAGE - at % PAGE;
    if (*n > left)
        *n = left;
    return (tryte *)(r->page[at / PAGE] + at % PAGE);
}

/* Adds n octets, for which there is room. */
void ring_put(struct ring *r, const tryte *src, word n) {
    while (n > 0) {
        word m = n;
        tryte *to = ring_at(r, r->end, &m);
        memmove_t(to, src, m);
        r->end = r->end + m;
        src = src + m;
        n = n - m;
    }
}

/* Copies n octets from number at on. */
void ring_peek(struct ring *r, word at, tryte *dst, word n) {
    while (n > 0) {
        word m = n;
        tryte *from = ring_at(r, at, &m);
        memmove_t(dst, from, m);
        at = at + m;
        dst = dst + m;
        n = n - m;
    }
}

/* Adds what a program has at src, as much as there is room for, up to n octets.
   Returns how much, or −errno: a tryte that is no octet is EINVAL. */
word ring_copyin(struct ring *r, word src, word n) {
    word room = r->size - (r->end - r->start);
    word done = 0;
    if (n > room)
        n = room;
    while (done < n) {
        word m = n - done;
        tryte *to = ring_at(r, r->end, &m);
        if (copyin(myproc()->space, to, src + done, m) < 0)
            return done > 0 ? done : -EFAULT;
        for (word i = 0; i < m; i++) {
            if (to[i] < 0 || to[i] > 255)
                return done > 0 ? done : -EINVAL;
        }
        r->end = r->end + m;
        done = done + m;
    }
    return done;
}

/* Gives a program n octets from number at on. */
word ring_copyout(struct ring *r, word at, word dst, word n) {
    for (word done = 0; done < n;) {
        word m = n - done;
        tryte *from = ring_at(r, at + done, &m);
        if (copyout(myproc()->space, dst + done, from, m) < 0)
            return -EFAULT;
        done = done + m;
    }
    return 0;
}

/* ----- ends ----- */

struct inet *inet_new(word protocol) {
    for (word i = 0; i < NINET; i++) {
        struct inet *c = &inets[i];
        if (c->protocol == 0) {
            memset_t((tryte *)c, 0, sizeof(struct inet));
            c->protocol = protocol;
            used++;
            return c;
        }
    }
    /* One that only remembers may go, that for the longest first. */
    struct inet *old = NULL;
    for (word i = 0; i < NINET; i++) {
        struct inet *c = &inets[i];
        if (c->state == TIME_WAIT && c->socket == NULL
            && (old == NULL || c->deadline < old->deadline))
            old = c;
    }
    if (old == NULL)
        return NULL;
    inet_free(old);
    return inet_new(protocol);
}

void inet_free(struct inet *c) {
    ring_free(&c->in);
    ring_free(&c->out);
    c->protocol = 0;
    used--;
}

/* Something changed: those who read, write, connect, accept or poll look again. */
void inet_wake(struct inet *c) {
    wakeup(c);
    pollwake();
}

word is_mine(word host) {
    return (word)(host / 16777216 == 127 || (host == net_host && host != 0));
}

word source_for(word host) {
    return is_mine(host) ? host : net_host;
}

word next_hop(word host) {
    if (is_mine(host))
        return host;
    if (!linked || net_host == 0)
        return 0;
    return host / others == net_host / others ? host : gateway;
}

/* ----- neighbors: ARP ----- */

static void transmit(tryte *frame, word n) {
    *SEND_ADDRESS = (word)frame;
    *SEND = n;
    sent++;
}

/* The header of a frame to the card whose address is high and low. */
static void address_frame(tryte *f, word high, word low, word type) {
    put24(f, high);
    put24(f + 3, low);
    put24(f + 6, VENDOR);
    put24(f + 9, station);
    put16(f + 12, type);
}

/* Asks (1) who has host, or answers (2) that this machine has its own address. */
static void arp_send(word operation, word high, word low, word host) {
    static tryte f[42];
    address_frame(f, high, low, T_ARP);
    put16(f + 14, 1);             /* Ethernet */
    put16(f + 16, T_IP);
    f[18] = 6;                    /* the octets of each address */
    f[19] = 4;
    put16(f + 20, operation);
    put24(f + 22, VENDOR);
    put24(f + 25, station);
    put32(f + 28, net_host);
    put24(f + 32, operation == 1 ? 0 : high);
    put24(f + 35, operation == 1 ? 0 : low);
    put32(f + 38, host);
    transmit(f, 42);
}

static struct near *near_of(word host) {
    for (word i = 0; i < NNEAR; i++) {
        if (nears[i].host == host)
            return &nears[i];
    }
    return NULL;
}

/* A place for host: one that is free, or that was not heard for longest. */
static struct near *near_new(word host) {
    struct near *n = &nears[0];
    for (word i = 0; i < NNEAR && n->host != 0; i++) {
        if (nears[i].host == 0 || nears[i].at < n->at)
            n = &nears[i];
    }
    n->host = host;
    n->known = 0;
    n->tries = 0;
    n->at = sbi_time();
    return n;
}

static void near_ask(struct near *n) {
    n->tries++;
    n->asked = sbi_time();
    arp_send(1, ALL, ALL, n->host);
}

/* Sends the frame of n octets in out to host, a neighbor, now or when its address
   is known. */
static void near_send(word host, word size) {
    struct near *n = near_of(host);
    if (n == NULL)
        n = near_new(host);
    if (n->tries == 0 && (!n->known || sbi_time() - n->at > FRESH))
        near_ask(n);
    if (n->known) {
        address_frame(out, n->high, n->low, T_IP);
        transmit(out, size);
        return;
    }
    if (held_size > 0)
        lost++;
    memmove_t(held, out, size);
    held_size = size;
    held_for = host;
}

/* Nobody has the address host. */
static void unreachable(word host) {
    if (held_for == host)
        held_size = 0;
    for (word i = 0; i < NINET; i++) {
        struct inet *c = &inets[i];
        if (c->protocol == 0 || c->peerport == 0 || next_hop(c->peer) != host)
            continue;
        if (c->protocol != P_TCP) {
            c->error = -EHOSTUNREACH;
            inet_wake(c);
        } else if (c->state == SYN_SENT) {
            tcp_fail(c, -EHOSTUNREACH);
        }
    }
}

static void arp_input(const tryte *p, word n) {
    if (n < 28 || get16(p) != 1 || get16(p + 2) != T_IP || p[4] != 6 || p[5] != 4 || net_host == 0)
        return;
    word host = get32(p + 14);
    word asks = (word)(get32(p + 24) == net_host);
    struct near *m = host == 0 ? NULL : near_of(host);
    /* Who asks for this machine will hear from it: it is noted too. */
    if (m == NULL && asks && host != 0 && host != net_host)
        m = near_new(host);
    if (m != NULL) {
        m->high = get24(p + 8);
        m->low = get24(p + 11);
        m->known = 1;
        m->tries = 0;
        m->at = sbi_time();
        if (held_size > 0 && held_for == host) {
            address_frame(held, m->high, m->low, T_IP);
            transmit(held, held_size);
            held_size = 0;
        }
    }
    if (asks && get16(p + 6) == 1)
        arp_send(2, get24(p + 8), get24(p + 11), host);
}

/* ----- IP ----- */

tryte *ip_payload(void) {
    return out + ETHER + IPHEAD;
}

/* Sends the n octets at ip_payload() from one address to another. */
word ip_send(word from, word to, word protocol, word n) {
    static word number;
    word hop = next_hop(to);
    if (hop == 0)
        return -ENETUNREACH;
    tryte *h = out + ETHER;
    number = (number + 1) % 65536;
    put16(h, 17664);              /* 0x4500: version 4, and a header of 5 × 4 octets */
    put16(h + 2, IPHEAD + n);
    put16(h + 4, number);
    put16(h + 6, 16384);          /* 0x4000: nobody may cut it in pieces */
    h[8] = TTL;
    h[9] = (tryte)protocol;
    put16(h + 10, 0);
    put32(h + 12, from);
    put32(h + 16, to);
    put16(h + 10, checksum(sum_of(h, IPHEAD, 0)));
    if (!is_mine(to)) {
        near_send(hop, ETHER + IPHEAD + n);
        return 0;
    }
    if (loop_count == NLOOP || kcommit(1) < 0) {
        lost++;
        return 0;                 /* as on a cable: whoever needs it sends it again */
    }
    word page = kalloc_raw();
    memmove_t((tryte *)page, h, IPHEAD + n);
    loops[(loop_first + loop_count) % NLOOP] = page;
    loop_count++;
    return 0;
}

/* ----- ICMP and UDP ----- */

/* The end that a datagram is for: one whose other side is the sender goes before
   one that takes any. */
static struct inet *datagram_end(word protocol, word host, word port, word peer, word peerport) {
    struct inet *any = NULL;
    for (word i = 0; i < NINET; i++) {
        struct inet *c = &inets[i];
        if (c->protocol != protocol || c->port != port || (c->host != 0 && c->host != host))
            continue;
        if (c->peerport == 0)
            any = c;
        else if (c->peer == peer && (protocol == P_ICMP || c->peerport == peerport))
            return c;
    }
    return any;
}

/* What stands before each datagram in a ring. */
struct mark {
    word host, port, size;
};

static void deliver(struct inet *c, word host, word port, const tryte *p, word n) {
    struct mark m = { host, port, n };
    word size = (word)sizeof(struct mark);
    if (c->deaf || c->in.size == 0 || c->in.end - c->in.start + size + n > c->in.size) {
        lost++;
        return;
    }
    ring_put(&c->in, (tryte *)&m, size);
    ring_put(&c->in, p, n);
    inet_wake(c);
}

/* Tells the sender of the packet h, of n octets, that nobody took it: its header
   and the 8 octets after it say which one it was. */
static void refuse(const tryte *h, word head, word n) {
    word size = n < head + 8 ? n : head + 8;
    tryte *p = ip_payload();
    p[0] = 3;                     /* unreachable: */
    p[1] = 3;                     /* the port */
    put16(p + 2, 0);
    put32(p + 4, 0);
    memmove_t(p + 8, h, size);
    put16(p + 2, checksum(sum_of(p, 8 + size, 0)));
    ip_send(get32(h + 16), get32(h + 12), P_ICMP, 8 + size);
}

static void udp_input(const tryte *h, word head, word n) {
    const tryte *p = h + head;
    word from = get32(h + 12);
    word to = get32(h + 16);
    word size = n - head;
    if (size < 8 || get16(p + 4) < 8 || get16(p + 4) > size)
        return;
    size = get16(p + 4);
    if (get16(p + 6) != 0 && checksum(sum_of(p, size, pseudo_sum(from, to, P_UDP, size))) != 0) {
        lost++;
        return;
    }
    struct inet *c = datagram_end(P_UDP, to, get16(p + 2), from, get16(p));
    if (c != NULL)
        deliver(c, from, get16(p), p + 8, size - 8);
    else
        refuse(h, head, n);
}

/* A packet that this machine sent did not arrive. */
static void refused(word code, const tryte *h, word n) {
    if (n < IPHEAD + 8 || h[0] / 16 != 4)
        return;
    word head = h[0] % 16 * 4;
    if (n < head + 8)
        return;
    word port = get16(h + head);
    word peerport = get16(h + head + 2);
    for (word i = 0; i < NINET; i++) {
        struct inet *c = &inets[i];
        if (c->protocol != h[9] || c->port != port || c->peer != get32(h + 16)
            || c->peerport != peerport)
            continue;
        word error = code == 3 ? -ECONNREFUSED : -EHOSTUNREACH;
        if (c->protocol == P_UDP) {
            c->error = error;
            inet_wake(c);
        } else if (c->protocol == P_TCP && c->state == SYN_SENT) {
            tcp_fail(c, error);
        }
    }
}

static void icmp_input(const tryte *h, word head, word n) {
    const tryte *p = h + head;
    word size = n - head;
    if (size < 8 || checksum(sum_of(p, size, 0)) != 0)
        return;
    word from = get32(h + 12);
    word to = get32(h + 16);
    if (p[0] == 8 && p[1] == 0 && size <= MTU - IPHEAD) {
        tryte *a = ip_payload();  /* an echo: the same octets go back */
        memmove_t(a, p, size);
        a[0] = 0;
        put16(a + 2, 0);
        put16(a + 2, checksum(sum_of(a, size, 0)));
        ip_send(to, from, P_ICMP, size);
    } else if (p[0] == 0) {
        struct inet *c = datagram_end(P_ICMP, to, get16(p + 4), from, 0);
        if (c != NULL)
            deliver(c, from, 0, p, size);
    } else if (p[0] == 3) {
        refused(p[1], p + 8, size - 8);
    }
}

/* A packet of at most n octets at h, from this machine itself or from the cable. */
static void ip_input(const tryte *h, word n, word self) {
    if (n < IPHEAD || h[0] / 16 != 4)
        return;
    word head = h[0] % 16 * 4;
    word size = get16(h + 2);
    if (head < IPHEAD || size < head || size > n || checksum(sum_of(h, head, 0)) != 0) {
        lost++;
        return;
    }
    /* A piece of a larger packet, or one for or from others. */
    word to = get32(h + 16);
    word from = get32(h + 12);
    if (get16(h + 6) % 16384 != 0 || !is_mine(to) || (!self && (is_mine(from) || to != net_host)))
        return;
    if (h[9] == P_ICMP)
        icmp_input(h, head, size);
    else if (h[9] == P_UDP)
        udp_input(h, head, size);
    else if (h[9] == P_TCP)
        tcp_input(from, to, h + head, size - head);
}

/* ----- when it runs ----- */

/* Packets of the machine to itself wait here until whoever sent them is done with
   the ends that they change. */
void net_run(void) {
    if (looping)
        return;
    looping = 1;
    while (loop_count > 0) {
        word page = loops[loop_first];
        loop_first = (loop_first + 1) % NLOOP;
        loop_count--;
        ip_input((tryte *)page, get16((tryte *)page + 2), 1);
        kfree(page);
        kuncommit(1);
    }
    looping = 0;
}

void net_intr(void) {
    word n;
    while ((n = *RECEIVED) > 0) {
        *RECEIVE_ADDRESS = (word)in;
        *RECEIVED = 1;
        received++;
        word high = get24(in);
        word low = get24(in + 3);
        if ((high == ALL && low == ALL) || (high == VENDOR && low == station)) {
            word type = get16(in + 12);
            if (type == T_ARP)
                arp_input(in + ETHER, n - ETHER);
            else if (type == T_IP)
                ip_input(in + ETHER, n - ETHER, 0);
        }
    }
    net_run();
}

void net_tick(void) {
    word now = sbi_time();
    if (used > 0) {
        for (word i = 0; i < NINET; i++) {
            struct inet *c = &inets[i];
            if (c->protocol != 0 && c->deadline != 0 && c->deadline <= now)
                tcp_timer(c);
        }
        net_run();
    }
    if (!linked)
        return;
    for (word i = 0; i < NNEAR; i++) {
        struct near *n = &nears[i];
        if (n->host == 0 || n->tries == 0 || now - n->asked < SECOND)
            continue;
        if (n->tries < 3) {
            near_ask(n);
        } else {
            word host = n->host;
            n->host = 0;
            unreachable(host);
        }
    }
}

/* Until someone says otherwise, station n is 10.0.0.n in a network of 254, or
   more if n is large, so machines on a cable find each other at once. */
void net_init(void) {
    linked = *LINK;
    station = *STATION;
    others = 256;
    if (linked) {
        net_host = 167772160 + station;     /* 10.0.0.0 */
        others = station < 255 ? (word)256 : (word)16777216;
        source_enable(SOURCE_NETWORK, 1);
    }
}

/* ----- /dev/network ----- */

static word put_text(char *line, word k, const char *s) {
    while (*s != 0)
        line[k++] = *s++;
    return k;
}

static word put_number(char *line, word k, word v) {
    char digits[15];
    word n = 0;
    do {
        digits[n++] = (char)('0' + v % 10);
        v = v / 10;
    } while (v > 0);
    while (n > 0)
        line[k++] = digits[--n];
    return k;
}

static word put_host(char *line, word k, word host) {
    word part = 16777216;
    while (part > 0) {
        k = put_number(line, k, host / part % 256);
        if (part > 1)
            line[k++] = '.';
        part = part / 256;
    }
    return k;
}

static const char *const states[] = {
    "closed", "listen", "syn-sent", "syn-received", "established", "fin-wait-1", "fin-wait-2",
    "closing", "time-wait", "close-wait", "last-ack"
};

/* Line i of the table: first the card, then an end in each; 0 for one that is
   free. */
static word net_line(char *line, word i) {
    word k = 0;
    if (i == 0) {
        word bits = 32;
        for (word n = others; n > 1; n = n / 2)
            bits--;
        k = put_number(line, put_text(line, 0, linked ? "station " : "none "), station);
        k = put_host(line, put_text(line, k, " address "), net_host);
        k = put_number(line, put_text(line, k, "/"), bits);
        k = put_host(line, put_text(line, k, " gateway "), gateway);
        k = put_number(line, put_text(line, k, " received "), received);
        k = put_number(line, put_text(line, k, " sent "), sent);
        k = put_number(line, put_text(line, k, " lost "), lost);
    } else {
        struct inet *c = &inets[i - 1];
        if (c->protocol == 0)
            return 0;
        k = put_text(line, 0, c->protocol == P_TCP ? "tcp " : c->protocol == P_UDP ? "udp " : "icmp ");
        k = put_number(line, put_text(line, put_host(line, k, c->host), " "), c->port);
        k = put_host(line, put_text(line, k, " "), c->peer);
        k = put_number(line, put_text(line, k, " "), c->peerport);
        k = put_text(line, put_text(line, k, " "), c->protocol == P_TCP ? states[c->state] : "open");
        k = put_number(line, put_text(line, k, " "), c->uid);
        k = put_number(line, put_text(line, k, " "), c->in.end - c->in.start);
        k = put_number(line, put_text(line, k, " "), c->out.end - c->out.start);
    }
    line[k++] = '\n';
    return k;
}

/* Reads whole lines, as proc_table does. */
word net_table(word dst, word n, word *off) {
    char line[256];
    word done = 0;
    word i = *off;
    for (; i <= NINET; i++) {
        word k = net_line(line, i);
        if (k > n - done)
            break;
        if (k > 0 && copyout(myproc()->space, dst + done, (tryte *)line, k) < 0)
            return -EFAULT;
        done = done + k;
    }
    if (done == 0 && i <= NINET)
        return -EINVAL;
    *off = i;
    return done;
}

/* A number of at most most at *s, which moves past it, or −1. */
static word take_number(const char **s, word most) {
    word v = 0;
    if (**s < '0' || **s > '9')
        return -1;
    while (**s >= '0' && **s <= '9') {
        v = v * 10 + (**s - '0');
        if (v > most)
            return -1;
        (*s)++;
    }
    return v;
}

static word take_host(const char **s) {
    word v = 0;
    for (word i = 0; i < 4; i++) {
        if (i > 0 && *(*s)++ != '.')
            return -1;
        word part = take_number(s, 255);
        if (part < 0)
            return -1;
        v = v * 256 + part;
    }
    return v;
}

/* Writes to /dev/network: "address A.B.C.D/N", and " gateway A.B.C.D" after it if
   there is one, in one line and one write. */
word net_change(word src, word n) {
    char line[81];
    if (n < 1 || n > 80)
        return -EINVAL;
    if (copyin(myproc()->space, (tryte *)line, src, n) < 0)
        return -EFAULT;
    line[line[n - 1] == '\n' ? n - 1 : n] = 0;
    const char *s = line;
    for (const char *w = "address "; *w != 0; w++) {
        if (*s++ != *w)
            return -EINVAL;
    }
    word host = take_host(&s);
    word bits = host < 0 || *s++ != '/' ? -1 : take_number(&s, 30);
    word way = 0;
    if (bits < 1)
        return -EINVAL;
    if (*s != 0) {
        for (const char *w = " gateway "; *w != 0; w++) {
            if (*s++ != *w)
                return -EINVAL;
        }
        way = take_host(&s);
        if (way < 0 || *s != 0)
            return -EINVAL;
    }
    word many = 1;
    for (word i = bits; i < 32; i++)
        many = many * 2;
    /* Neither the first of a network nor the last is of one machine, and the way
       out is by a neighbor. */
    word low = host % many;
    if (low == 0 || low == many - 1 || host / 16777216 == 127 || host / 268435456 >= 14
        || (way != 0 && (way / many != host / many || way == host)))
        return -EINVAL;
    if (!linked)
        return -ENODEV;
    net_host = host;
    others = many;
    gateway = way;
    for (word i = 0; i < NNEAR; i++)
        nears[i].host = 0;
    held_size = 0;
    return n;
}

/* ----- the calls ----- */

/* Whether a port of a protocol is taken for host: by an end that listens or gets
   datagrams there, or, for a new port, by any. */
static word is_taken(struct inet *me, word host, word port, word any) {
    for (word i = 0; i < NINET; i++) {
        struct inet *c = &inets[i];
        if (c == me || c->protocol != me->protocol || c->port != port)
            continue;
        if (any || ((c->protocol != P_TCP || c->peerport == 0)
                    && (c->host == 0 || host == 0 || c->host == host)))
            return 1;
    }
    return 0;
}

/* Gives c a port of those that nobody asks for by name. */
static word choose_port(struct inet *c) {
    static word last;
    for (word i = 0; i < 16384; i++) {
        last = (last + 1) % 16384;
        if (!is_taken(c, 0, 49152 + last, 1)) {
            c->port = 49152 + last;
            return 0;
        }
    }
    return -EADDRNOTAVAIL;
}

struct inet *inet_socket(word type, word protocol, struct socket *s, word *err) {
    word p = type == 1 ? P_TCP : protocol == P_ICMP ? P_ICMP : P_UDP;
    *err = -EPROTONOSUPPORT;
    if (protocol != 0 && protocol != p)
        return NULL;
    struct inet *c = inet_new(p);
    *err = -ENOBUFS;
    if (c == NULL)
        return NULL;
    if (p != P_TCP && ring_new(&c->in, RINGPAGES, 0) < 0) {
        inet_free(c);
        return NULL;
    }
    c->socket = s;
    c->uid = myproc()->euid;
    return c;
}

word inet_bind(struct inet *c, word host, word port) {
    if (c->port != 0 || c->state != CLOSED)
        return -EINVAL;
    if (host != 0 && !is_mine(host))
        return -EADDRNOTAVAIL;
    if (port != 0 && port < 1024 && myproc()->euid != 0)
        return -EACCES;
    if (port != 0 && is_taken(c, host, port, 0))
        return -EADDRINUSE;
    word err = 0;
    if (port == 0)
        err = choose_port(c);
    else
        c->port = port;
    if (err == 0) {
        c->host = host;
        c->bound = 1;
    }
    return err;
}

word inet_listen(struct inet *c, word most) {
    if (c->protocol != P_TCP)
        return -EOPNOTSUPP;
    if (c->port == 0) {
        word err = choose_port(c);
        if (err < 0)
            return err;
    }
    return tcp_listen(c, most);
}

/* The error that waits for the next call, once. */
static word take_error(struct inet *c) {
    word e = c->error;
    c->error = 0;
    return e;
}

/* connect with no address: a datagram socket has no other side any more, and hears all
   again. */
word inet_disconnect(struct inet *c) {
    if (c->protocol == P_TCP)
        return -EAFNOSUPPORT;
    c->peer = 0;
    c->peerport = 0;
    c->error = 0;
    if (!c->bound)
        c->host = 0;
    return 0;
}

word inet_connect(struct inet *c, word host, word port, word nonblock) {
    if (host == 0)
        host = LOOPBACK;          /* no address: this machine, as in BSD */
    if (c->protocol == P_ICMP)
        port = 1;
    if (port == 0)
        return -EADDRNOTAVAIL;
    word again = (word)(c->protocol == P_TCP && c->state == SYN_SENT);
    if (c->again && !again && c->state != CLOSED) {
        c->again = 0;             /* it was done before the call went on */
        return 0;
    }
    c->again = 0;
    if (c->protocol == P_TCP && !again) {
        if (c->error < 0)
            return take_error(c);
        if (c->state == LISTEN)
            return -EINVAL;
        if (c->state != CLOSED || c->peerport != 0)
            return -EISCONN;
    }
    if (!again) {
        if (next_hop(host) == 0)
            return -ENETUNREACH;
        word err = c->port == 0 ? choose_port(c) : 0;
        if (err < 0)
            return err;
        if (c->host == 0 || c->protocol != P_TCP)
            c->host = source_for(host);
        c->peer = host;
        c->peerport = port;
        if (c->protocol != P_TCP)
            return 0;
        err = tcp_connect(c);
        net_run();
        if (err < 0)
            return err;
        if (nonblock && c->state == SYN_SENT)
            return -EINPROGRESS;
    } else if (nonblock) {
        return -EALREADY;
    }
    while (c->state == SYN_SENT || c->state == SYN_RECEIVED) {
        if (interrupted()) {
            c->again = 1;
            return -ERESTART;
        }
        sleep(c);
    }
    return take_error(c);
}

static word datagram_send(struct inet *c, word src, word n, word host, word port) {
    if (c->error < 0)
        return take_error(c);
    if (port == 0 && c->peerport == 0 && c->protocol == P_UDP)
        return -EDESTADDRREQ;
    if (host == 0 && port == 0) {
        if (c->peerport == 0)
            return -EDESTADDRREQ;
        host = c->peer;
        port = c->peerport;
    }
    if (host == 0)
        host = LOOPBACK;
    word head = c->protocol == P_UDP ? 8 : 0;
    if (n > MTU - IPHEAD - head)
        return -EMSGSIZE;
    if (c->protocol == P_ICMP && n < 8)
        return -EINVAL;
    if (next_hop(host) == 0)
        return -ENETUNREACH;
    word err = c->port == 0 ? choose_port(c) : 0;
    if (err < 0)
        return err;
    /* A page of its own, since the program's may have to come from the disk. */
    if (kcommit(1) < 0)
        return -ENOBUFS;
    tryte *data = (tryte *)kalloc_raw();
    err = copyin(myproc()->space, data, src, n) < 0 ? -EFAULT : 0;
    for (word i = 0; i < n && err == 0; i++) {
        if (data[i] < 0 || data[i] > 255)
            err = -EINVAL;
    }
    if (err == 0 && c->protocol == P_ICMP && (data[0] != 8 || data[1] != 0))
        err = -EINVAL;            /* only questions */
    if (err == 0) {
        word from = c->host != 0 ? c->host : source_for(host);
        tryte *p = ip_payload();
        memmove_t(p + head, data, n);
        if (c->protocol == P_UDP) {
            put16(p, c->port);
            put16(p + 2, port);
            put16(p + 4, 8 + n);
            put16(p + 6, 0);
            word sum = checksum(sum_of(p, 8 + n, pseudo_sum(from, host, P_UDP, 8 + n)));
            put16(p + 6, sum == 0 ? (word)65535 : sum);     /* 0 would mean none */
        } else {
            put16(p + 2, 0);
            put16(p + 4, c->port);
            put16(p + 2, checksum(sum_of(p, n, 0)));
        }
        err = ip_send(from, host, c->protocol, head + n);
    }
    kfree((word)data);
    kuncommit(1);
    net_run();
    return err < 0 ? err : n;
}

/* Whether the state lets the program write. */
static word may_write(struct inet *c) {
    return (word)((c->state == ESTABLISHED || c->state == CLOSE_WAIT) && !c->finish);
}

/* Sends n octets from src to host and port, or to the other side if port is 0.
   Returns how many went, all of them unless a signal came or nonblock. */
word inet_send(struct inet *c, word src, word n, word host, word port, word nonblock, word quiet) {
    if (c->protocol != P_TCP && c->mute) {
        if (!quiet)
            signal_pipe();
        return -EPIPE;
    }
    if (c->protocol != P_TCP)
        return datagram_send(c, src, n, host, port);
    word done = 0;
    word err = 0;
    while (c->state == SYN_SENT || c->state == SYN_RECEIVED) {
        if (nonblock)
            return -EAGAIN;
        if (interrupted())
            return -ERESTART;
        sleep(c);
    }
    while (done < n) {
        if (!may_write(c)) {
            if (done > 0)
                break;            /* the next call hears why */
            err = c->error < 0 ? take_error(c) : c->peerport == 0 ? -ENOTCONN : -EPIPE;
            break;
        }
        word m = ring_copyin(&c->out, src + done, n - done);
        if (m < 0) {
            err = m;
            break;
        }
        if (m > 0) {
            done = done + m;
            tcp_output(c, 0);
            net_run();
            continue;
        }
        err = nonblock ? -EAGAIN : interrupted() ? -ERESTART : 0;
        if (err < 0)
            break;
        sleep(c);
    }
    if (done > 0)
        return done;
    if (err == -EPIPE && !quiet)
        signal_pipe();
    return err;
}

/* Receives at most n octets: of a datagram, whose rest is lost, or of the stream.
   *cut is how long the datagram was if it was longer, or 0. */
word inet_receive(struct inet *c, word dst, word n, word nonblock, word peek, word *host,
                  word *port, word *cut) {
    word stream = (word)(c->protocol == P_TCP);
    *host = c->peer;
    *port = c->peerport;
    *cut = 0;
    if (stream && (c->state == LISTEN || (c->peerport == 0 && c->error == 0)))
        return -ENOTCONN;
    if (stream && n == 0)
        return 0;
    while (c->in.end == c->in.start) {
        if (c->error < 0)
            return take_error(c);
        if (c->deaf || (stream && (c->finished || c->state == CLOSED)))
            return 0;
        if (nonblock)
            return -EAGAIN;
        if (interrupted())
            return -ERESTART;
        sleep(c);
    }
    word all = c->in.end - c->in.start;
    if (stream) {
        if (n > all)
            n = all;
        if (ring_copyout(&c->in, c->in.start, dst, n) < 0)
            return -EFAULT;
        if (!peek) {
            c->in.start = c->in.start + n;
            tcp_read(c);
            net_run();
        }
        return n;
    }
    struct mark m;
    word size = (word)sizeof(struct mark);
    ring_peek(&c->in, c->in.start, (tryte *)&m, size);
    *host = m.host;
    *port = m.port;
    if (n < m.size)
        *cut = m.size;
    else
        n = m.size;
    word err = ring_copyout(&c->in, c->in.start + size, dst, n);
    if (err == 0 && !peek)
        c->in.start = c->in.start + size + m.size;
    return err < 0 ? err : n;
}

word inet_shutdown(struct inet *c, word reads, word writes) {
    if (c->peerport == 0 || (c->protocol == P_TCP && c->state < ESTABLISHED))
        return -ENOTCONN;
    if (reads) {
        c->deaf = 1;
        c->in.start = c->in.end;
        if (c->protocol == P_TCP)
            tcp_read(c);
    }
    if (writes && c->protocol == P_TCP)
        tcp_finish(c);
    else if (writes)
        c->mute = 1;
    inet_wake(c);
    net_run();
    return 0;
}

/* The program has let go of it. */
void inet_close(struct inet *c) {
    c->socket = NULL;
    if (c->protocol == P_TCP)
        tcp_close(c);
    else
        inet_free(c);
    net_run();
}

word inet_readable(struct inet *c) {
    if (c->state == LISTEN)
        return (word)(c->queue != NULL);
    return (word)(c->in.end != c->in.start || c->error < 0 || c->deaf
                  || (c->protocol == P_TCP && (c->finished || c->state == CLOSED)));
}

word inet_writable(struct inet *c) {
    if (c->protocol != P_TCP || c->error < 0 || c->state == CLOSED)
        return 1;
    if (c->state == LISTEN || c->state == SYN_SENT || c->state == SYN_RECEIVED)
        return 0;
    return (word)(!may_write(c) || c->out.size - (c->out.end - c->out.start) >= 512);
}

/* Whether nothing goes either way, now or later. */
word inet_over(struct inet *c) {
    return (word)(c->protocol == P_TCP && (c->state == CLOSED || (c->finished && c->finish)));
}
