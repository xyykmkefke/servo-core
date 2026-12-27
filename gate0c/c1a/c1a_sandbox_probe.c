#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <unistd.h>
#include <signal.h>
#include <sched.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/mount.h>
#include <sys/ptrace.h>
#include <sys/wait.h>
#include <linux/seccomp.h>
#include <linux/filter.h>
#include <stddef.h>
#include <sys/syscall.h>

#define REQ_GET "GET_TREE\n"
#define RESP_OK "TREE:{\"nodes\":27,\"bounds\":14}\n"

static int install_seccomp(void) {
    struct sock_filter f[] = {
        BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, __NR_mount,   3,  0),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, __NR_ptrace,  2,  0),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, __NR_unshare, 1,  0),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, __NR_bpf,     0,  1),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | (EPERM & SECCOMP_RET_DATA)),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW),
    };
    struct sock_fprog prog = { .len = (unsigned short)(sizeof(f)/sizeof(f[0])), .filter = f };
    if (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0)) return -1;
    if (prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &prog)) return -2;
    return 0;
}
static int write_all(int fd, const char *s) {
    size_t n = strlen(s);
    while (n) { ssize_t w = write(fd, s, n); if (w <= 0) return -1; s += w; n -= (size_t)w; }
    return 0;
}
static char *read_line(int fd, char *buf, size_t cap) {
    size_t i = 0;
    while (i + 1 < cap) {
        ssize_t r = read(fd, buf + i, 1);
        if (r <= 0) return NULL;
        if (buf[i] == '\n') { buf[i + 1] = '\0'; return buf; }
        i++;
    }
    return NULL;
}

int main(void) {
    setvbuf(stderr, NULL, _IONBF, 0);
    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv)) { perror("socketpair"); return 10; }
    pid_t pid = fork();
    if (pid < 0) { perror("fork"); return 11; }
    if (pid == 0) {
        close(sv[0]);
        fprintf(stderr, "[child] unshare...\n");
        if (unshare(CLONE_NEWUSER)) { perror("child unshare"); _exit(20); }
        fprintf(stderr, "[child] uid_map...\n");
        FILE *fp;
        if (!(fp = fopen("/proc/self/setgroups", "w"))) { perror("setgroups open"); _exit(21); }
        fputs("deny", fp); fclose(fp);
        if (!(fp = fopen("/proc/self/uid_map", "w"))) { perror("uid_map open"); _exit(22); }
        fputs("0 65534 1\n", fp); fclose(fp);
        if (!(fp = fopen("/proc/self/gid_map", "w"))) { perror("gid_map open"); _exit(23); }
        fputs("0 65534 1\n", fp); fclose(fp);
        fprintf(stderr, "[child] maps written\n");
        int sr = install_seccomp();
        if (sr) { fprintf(stderr, "[child] seccomp failed sr=%d errno=%d\n", sr, errno); _exit(24); }
        fprintf(stderr, "[child] seccomp installed, serving\n");
        char line[256];
        for (;;) {
            if (!read_line(sv[1], line, sizeof(line))) { fprintf(stderr, "[child] EOF/err\n"); break; }
            if (!strcmp(line, "GET_TREE\n")) {
                if (write_all(sv[1], RESP_OK)) { perror("child write"); _exit(25); }
            } else if (!strcmp(line, "VIOLATE\n")) {
                long r = syscall(__NR_mount, NULL, NULL, NULL, 0UL, NULL);
                char resp[128];
                snprintf(resp, sizeof(resp), "VIOLATION_RESULT:%ld:%d\n", r, errno);
                if (write_all(sv[1], resp)) { perror("child write viol"); _exit(26); }
            } else if (!strcmp(line, "QUIT\n")) break;
        }
        close(sv[1]);
        _exit(0);
    }
    close(sv[1]);
    char line[256];
    int ok = 0, total = 10;
    for (int i = 0; i < total; i++) {
        if (write_all(sv[0], REQ_GET)) { perror("parent write"); goto done; }
        if (!read_line(sv[0], line, sizeof(line))) { fprintf(stderr, "parent read failed at %d\n", i); goto done; }
        if (strncmp(line, "TREE:", 5)) { fprintf(stderr, "bad resp at %d: %s\n", i, line); goto done; }
        ok++;
    }
    char p[128];
    snprintf(p, sizeof(p), "/proc/%d/status", pid);
    FILE *fp = fopen(p, "r");
    int seccomp = -1;
    if (fp) {
        char l[256];
        while (fgets(l, sizeof(l), fp)) {
            if (!strncmp(l, "Seccomp:", 8)) sscanf(l + 8, "%d", &seccomp);
        }
        fclose(fp);
    }
    if (write_all(sv[0], "VIOLATE\n")) goto done;
    if (!read_line(sv[0], line, sizeof(line))) { fprintf(stderr, "no violation response\n"); goto done; }
    printf("[C1A] ipc_rounds=%d/%d seccomp_mode=%d resp=%s", ok, total, seccomp, line);
    long vr = 0; int ve = 0;
    int violation_blocked = (sscanf(line, "VIOLATION_RESULT:%ld:%d", &vr, &ve) == 2 && vr == -1 && ve == 1);
    printf("[C1A] violation_syscall mount -> ret=%ld errno=%d (expect -1/1=EPERM)\n", vr, ve);
    printf("[C1A] violation_blocked=%d\n", violation_blocked);
    if (write_all(sv[0], "QUIT\n")) goto done;
    close(sv[0]);
    int st = 0;
    waitpid(pid, &st, 0);
    int child_clean = WIFEXITED(st) && WEXITSTATUS(st) == 0;
    printf("[C1A] parent_alive=1 child_clean_exit=%d\n", child_clean);
    if (ok == total && violation_blocked && child_clean && seccomp == 2) { printf("C1A PASS\n"); return 0; }
done:
    printf("C1A FAIL\n");
    kill(pid, SIGKILL);
    waitpid(pid, NULL, 0);
    return 1;
}
