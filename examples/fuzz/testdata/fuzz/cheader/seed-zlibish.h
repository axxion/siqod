/* zlibish.h: an interface in the style of zlib (written for the tests; not zlib's): a stream struct with function pointers,
   a function-like macro that hides the prototype's parameters (OF), decoration macros and handles. */
#ifndef ZLIBISH_H
#define ZLIBISH_H
#include "zish_conf.h"

#define ZISH_VERSION "1.0.0"
#define ZISH_VERNUM 0x1000
#define Z_OK 0
#define Z_STREAM_END 1
#define Z_ERRNO (-1)
#define Z_BUF_ERROR (-5)
#define Z_DEFAULT_COMPRESSION (-1)
#define Z_DEFLATED 8
#define Z_NULL 0

typedef voidpf (*alloc_func) OF((voidpf opaque, uInt items, uInt size));
typedef void (*free_func) OF((voidpf opaque, voidpf address));

typedef struct z_stream_s {
    const Bytef *next_in;
    uInt avail_in;
    uLong total_in;
    Bytef *next_out;
    uInt avail_out;
    uLong total_out;
    const char *msg;
    struct internal_state *state;
    alloc_func zalloc;
    free_func zfree;
    voidpf opaque;
    int data_type;
    uLong adler;
} z_stream;

typedef z_stream *z_streamp;
typedef struct gzFile_s *gzFile;

ZEXTERN const char *ZEXPORT zishVersion OF((void));
ZEXTERN int ZEXPORT deflate OF((z_streamp strm, int flush));
ZEXTERN int ZEXPORT deflateEnd OF((z_streamp strm));
ZEXTERN int ZEXPORT deflateInit_ OF((z_streamp strm, int level, const char *version, int stream_size));
ZEXTERN int ZEXPORT compress OF((Bytef *dest, uLongf *destLen, const Bytef *source, uLong sourceLen));
ZEXTERN uLong ZEXPORT crc32 OF((uLong crc, const Bytef *buf, uInt len));
ZEXTERN gzFile ZEXPORT gzopen OF((const char *path, const char *mode));
ZEXTERN int ZEXPORT gzread OF((gzFile file, voidp buf, unsigned len));
ZEXTERN int ZEXPORT gzvprintf(gzFile file, const char *format, va_list va);

#define deflateInit(strm, level) deflateInit_((strm), (level), ZISH_VERSION, (int)sizeof(z_stream))

#endif
