/* net.h: what net.c, tcp.c and socket.c share about the network (ADR-0117). */
#ifndef NET_H
#define NET_H
#include "kernel.h"

#define NINET 54                  /* ends of communication */
#define RINGPAGES 4               /* pages of a ring, whole or part of them */
#define ETHER 14                  /* octets of the header of a frame */
#define IPHEAD 20                 /* of the header of IP, without options */
#define FRAME 1514
#define MTU 1500
#define SEQUENCES 4294967296      /* 2^32: numbers of TCP go round */
#define LOOPBACK 2130706433       /* 127.0.0.1 */

#define P_ICMP 1
#define P_TCP 6
#define P_UDP 17

/* Octets on their way to a program or from it: number k of all that ever went
   through is at k % the size. For TCP, k is the number in the sequence. */
struct ring {
    word size;                    /* 0 without memory */
    word start, end;
    word page[RINGPAGES];
};

enum state {
    CLOSED, LISTEN, SYN_SENT, SYN_RECEIVED, ESTABLISHED, FIN_WAIT_1, FIN_WAIT_2, CLOSING,
    TIME_WAIT, CLOSE_WAIT, LAST_ACK
};

/* One end of a communication: a port, and the other side if there is one. That of
   TCP goes on after its socket, until the other side has all. */
struct inet {
    word protocol;                /* 0 if it is free */
    struct socket *socket;        /* NULL: no program has it */
    word host, port;              /* host 0: any of this machine */
    word peer, peerport;          /* peerport 0: none */
    word uid;
    word error;                   /* for the next call: −errno, or 0 */
    word deaf;                    /* shutdown: it reads no more, */
    word mute;                    /* and a datagram socket sends no more */
    word bound;                   /* bind chose the address */
    word again;                   /* a signal interrupted connect, which will go on */
    struct ring in, out;
    /* TCP */
    enum state state;
    struct inet *parent;          /* that listened, until accept */
    struct inet *queue, *next;    /* those that wait for accept */
    word count, most;             /* connections of a listener, not accepted */
    word first;                   /* the number of its SYN */
    word una, nxt, max;           /* the oldest not acknowledged, the next to send, and
                                     the end of all that was ever sent */
    word window, segment;         /* what the other side has room for, and takes at once */
    word seen, seenack;           /* the segment that said so */
    word finish;                  /* a FIN goes after the octets of out */
    word rcv, told;               /* the next to come, and the end of the room told */
    word finished;                /* the FIN of the other side came */
    word prompt;                  /* TCP_NODELAY */
    word congestion, threshold;   /* how much may be on its way */
    word same;                    /* acknowledgements that said nothing new */
    word recover;                 /* what was sent before the last loss was found */
    word deadline;                /* of the timer, or 0 */
    word wait, tries;             /* how long it is set for, and how often it passed */
    word timing, timed, began;    /* one segment is timed: its end, and when it went */
    word trip, spread;            /* 8 × the mean time of a round trip and 4 × how far
                                     it is off; 0 before the first */
};

extern struct inet inets[NINET];
extern word net_host;             /* the address of this machine, or 0 */

word get16(const tryte *p);
word get32(const tryte *p);
void put16(tryte *p, word v);
void put32(tryte *p, word v);

/* net.c */
void net_init(void);
void net_intr(void);              /* a frame came */
void net_tick(void);              /* the timer: every 20 ms */
void net_run(void);               /* takes in what the machine sent itself */
word net_table(word dst, word n, word *off);
word net_change(word src, word n);
struct inet *inet_new(word protocol);
void inet_free(struct inet *c);
void inet_wake(struct inet *c);
word ring_new(struct ring *r, word pages, word start);
void ring_put(struct ring *r, const tryte *src, word n);
void ring_peek(struct ring *r, word at, tryte *dst, word n);
word ring_copyin(struct ring *r, word src, word n);
word ring_copyout(struct ring *r, word at, word dst, word n);
word is_mine(word host);          /* an address of this machine */
word source_for(word host);       /* the one it uses towards host */
word next_hop(word host);         /* who gets what goes to host; 0 for none */
tryte *ip_payload(void);          /* where the payload of the next packet goes */
word ip_send(word from, word to, word protocol, word n);
word pseudo_sum(word from, word to, word protocol, word n);
word sum_of(const tryte *p, word n, word sum);
word checksum(word sum);

/* What the calls about sockets do for AF_INET; errors are −errno. */
struct inet *inet_socket(word type, word protocol, struct socket *s, word *err);
word inet_bind(struct inet *c, word host, word port);
word inet_listen(struct inet *c, word most);
word inet_connect(struct inet *c, word host, word port, word nonblock);
word inet_disconnect(struct inet *c);
word inet_send(struct inet *c, word src, word n, word host, word port, word nonblock, word quiet);
word inet_receive(struct inet *c, word dst, word n, word nonblock, word peek, word *host,
                  word *port, word *cut);
word inet_shutdown(struct inet *c, word reads, word writes);
void inet_close(struct inet *c);
word inet_readable(struct inet *c);
word inet_writable(struct inet *c);
word inet_over(struct inet *c);

/* tcp.c */
word tcp_connect(struct inet *c);
word tcp_listen(struct inet *c, word most);
struct inet *tcp_accept(struct inet *l);
void tcp_output(struct inet *c, word answer);
void tcp_read(struct inet *c);    /* a program took octets: there is more room */
void tcp_finish(struct inet *c);  /* nothing more will be written */
void tcp_close(struct inet *c);
void tcp_fail(struct inet *c, word error);
void tcp_timer(struct inet *c);
void tcp_input(word from, word to, const tryte *p, word n);

#endif
