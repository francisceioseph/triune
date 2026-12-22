/* <sys/sysinfo.h>: the memory of the system, in units of mem_unit trytes, as
   Linux's sysinfo gives it (ADR-0080). */
#ifndef _SYS_SYSINFO_H
#define _SYS_SYSINFO_H
struct sysinfo {
    long uptime;                  /* seconds since the machine started */
    unsigned long loads[3];       /* 0 */
    unsigned long totalram;       /* what programs may use */
    unsigned long freeram;
    unsigned long sharedram;      /* 0 */
    unsigned long bufferram;      /* programs that no process runs, kept until
                                     memory is wanted */
    unsigned long totalswap;      /* 0 */
    unsigned long freeswap;       /* 0 */
    unsigned short procs;         /* processes */
    unsigned short pad;
    unsigned long totalhigh;      /* 0 */
    unsigned long freehigh;       /* 0 */
    unsigned int mem_unit;
};
int sysinfo(struct sysinfo *s);
#endif
