/* macOS test canary and fail-stop interposer. This is not an OS sandbox. */
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

#ifdef CANARY
int main(int argc, char **argv) {
    if (argc != 2) return 1;
    if (strcmp(argv[1], "spawn") == 0) {
        pid_t child;
        char *args[] = {"true", NULL};
        char *env[] = {NULL};
        if (posix_spawn(&child, "/usr/bin/true", NULL, NULL, args, env)) return 1;
        return waitpid(child, NULL, 0) == child ? 0 : 1;
    }
    if (strcmp(argv[1], "socket") == 0) {
        int fd = socket(AF_UNIX, SOCK_STREAM, 0);
        return fd >= 0 ? close(fd) : 1;
    }
    return 1;
}
#else
static void blocked(void) { _exit(97); }

#define DENY(symbol)                                                                  \
    __attribute__((used, section("__DATA,__interpose"))) static const struct {         \
        const void *replacement;                                                      \
        const void *original;                                                         \
    } intercept_##symbol = {(const void *)blocked, (const void *)symbol}

DENY(posix_spawn);
DENY(posix_spawnp);
DENY(execve);
DENY(fork);
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
DENY(vfork);
#pragma clang diagnostic pop
DENY(system);
DENY(popen);
DENY(socket);
DENY(connect);
#endif
