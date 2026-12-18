/* zish_conf.h: the configuration of zlibish.h (written for the tests): what a platform decides. */
#ifndef ZISH_CONF_H
#define ZISH_CONF_H

#ifndef ZEXTERN
#  define ZEXTERN extern
#endif
#ifndef ZEXPORT
#  define ZEXPORT
#endif
#ifndef FAR
#  define FAR
#endif

#if defined(__STDC__) || defined(__cplusplus)
#  define OF(args) args
#else
#  define OF(args) ()
#endif

typedef unsigned char Byte;
typedef unsigned int uInt;
typedef unsigned long uLong;
typedef Byte FAR Bytef;
typedef uLong FAR uLongf;
typedef void const *voidpc;
typedef void FAR *voidpf;
typedef void *voidp;

#endif
