// Logs, on standard error, the calls of `fsync` and `fcntl(F_FULLFSYNC)` a program makes, and with SIQ_FAIL_FULLFSYNC set makes F_FULLFSYNC fail with ENOTSUP (macos.rs, 9.231).
#include <errno.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <fcntl.h>

int my_fcntl(int fd, int cmd, ...) {
  va_list ap;
  va_start(ap, cmd);
  void *arg = va_arg(ap, void *);
  va_end(ap);
  if (cmd == F_FULLFSYNC) {
    fprintf(stderr, "interposed: fcntl F_FULLFSYNC\n");
    if (getenv("SIQ_FAIL_FULLFSYNC")) {
      errno = ENOTSUP;
      return -1;
    }
  }
  return fcntl(fd, cmd, arg);
}

int my_fsync(int fd) {
  fprintf(stderr, "interposed: fsync\n");
  return fsync(fd);
}

#define INTERPOSE(new, old) __attribute__((used)) static struct { const void *n; const void *o; } _interpose_##old __attribute__((section("__DATA,__interpose"))) = { (const void *)(unsigned long)&new, (const void *)(unsigned long)&old }
INTERPOSE(my_fcntl, fcntl);
INTERPOSE(my_fsync, fsync);
