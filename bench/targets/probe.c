/* probe: run a program once, wall time and peak resident set from the kernel (wait4), standard output to /dev/null.
   probe [-i FILE] PROG ARGS...   prints "wall_ms peak_kib exit_code"; the exit code of probe is 0.
   Built by run.sh with `gcc -O2`. */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/wait.h>
#include <sys/resource.h>
int main(int argc, char **argv) {
    int a = 1; const char *in = NULL;
    if (argc > 2 && strcmp(argv[1], "-i") == 0) { in = argv[2]; a = 3; }
    if (a >= argc) return 2;
    struct timespec t0, t1;
    clock_gettime(CLOCK_MONOTONIC, &t0);
    pid_t p = fork();
    if (p == 0) {
        int fd = open("/dev/null", O_WRONLY); dup2(fd, 1); dup2(fd, 2);
        if (in) { int f = open(in, O_RDONLY); dup2(f, 0); }
        execvp(argv[a], argv + a); _exit(127);
    }
    int st; struct rusage ru; wait4(p, &st, 0, &ru);
    clock_gettime(CLOCK_MONOTONIC, &t1);
    double ms = (t1.tv_sec - t0.tv_sec) * 1e3 + (t1.tv_nsec - t0.tv_nsec) / 1e6;
    long kib = ru.ru_maxrss;
#ifdef __APPLE__
    kib /= 1024; /* macOS reports bytes, Linux kibibytes */
#endif
    printf("%.3f %ld %d\n", ms, kib, WIFEXITED(st) ? WEXITSTATUS(st) : 128 + WTERMSIG(st));
    return 0;
}
