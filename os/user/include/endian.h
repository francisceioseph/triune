/* <endian.h>: numbers whose octets are in a given order. Memory here has the least
   significant octet first. */
#ifndef _ENDIAN_H
#define _ENDIAN_H
#include <stdint.h>
#define LITTLE_ENDIAN 1234
#define BIG_ENDIAN 4321
#define BYTE_ORDER LITTLE_ENDIAN
uint16_t __turn16(uint16_t v);
uint32_t __turn32(uint32_t v);
uint64_t __turn64(uint64_t v);
#define be16toh(v) __turn16(v)
#define be32toh(v) __turn32(v)
#define be64toh(v) __turn64(v)
#define htobe16(v) __turn16(v)
#define htobe32(v) __turn32(v)
#define htobe64(v) __turn64(v)
#define le16toh(v) ((uint16_t)(v))
#define le32toh(v) ((uint32_t)(v))
#define le64toh(v) ((uint64_t)(v))
#define htole16(v) ((uint16_t)(v))
#define htole32(v) ((uint32_t)(v))
#define htole64(v) ((uint64_t)(v))
#endif
