#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <unistd.h>
#include <signal.h>
#include <sched.h>
#include <time.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <linux/seccomp.h>
#include <linux/filter.h>
#include <stddef.h>
#include <sys/syscall.h>

/* 原语级 mock 探针：不依赖 Servo 构建，验证 0c 的「切换状态机 + 计时口径」。
 * 判据层级：C3a/C4a 为前置机制证据，不等于 C3/C4（真 Servo Content 进程）通过。 */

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
static double now_ms(void) {
    struct timespec ts; clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1000.0 + ts.tv_nsec / 1e6;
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

static pid_t spawn_worker(const char *tag, int *fd_out) {
    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv)) return -1;
    pid_t pid = fork();
    if (pid < 0) { close(sv[0]); close(sv[1]); return -1; }
    if (pid == 0) {
        close(sv[0]);
        if (unshare(CLONE_NEWUSER)) _exit(20);
        FILE *fp;
        if (!(fp = fopen("/proc/self/setgroups", "w"))) _exit(21);
        fputs("deny", fp); fclose(fp);
        if (!(fp = fopen("/proc/self/uid_map", "w"))) _exit(22);
        fputs("0 65534 1\n", fp); fclose(fp);
        if (!(fp = fopen("/proc/self/gid_map", "w"))) _exit(23);
        fputs("0 65534 1\n", fp); fclose(fp);
        if (install_seccomp()) _exit(24);
        /* hello handshake */
        char hello[64];
        snprintf(hello, sizeof hello, "HELLO:%s:%d\n", tag, getpid());
        if (write_all(sv[1], hello)) _exit(25);
        char line[256];
        for (;;) {
            if (!read_line(sv[1], line, sizeof line)) break;
            if (!strncmp(line, "NAV ", 4)) {
                char resp[256];
                snprintf(resp, sizeof resp, "PAGE:%s:%d\n", line + 4, (int)getpid());
                if (write_all(sv[1], resp)) _exit(26);
            } else if (!strcmp(line, "QUIT\n")) break;
        }
        close(sv[1]);
        _exit(0);
    }
    close(sv[1]);
    *fd_out = sv[0];
    return pid;
}

/* spawn + 等待 HELLO（预热完成） */
static pid_t spawn_ready(const char *tag, int *fd_out) {
    int fd = -1;
    pid_t pid = spawn_worker(tag, &fd);
    if (pid < 0) return -1;
    char line[256];
    if (!read_line(fd, line, sizeof line) || strncmp(line, "HELLO:", 6)) {
        kill(pid, SIGKILL); waitpid(pid, NULL, 0); close(fd); return -1;
    }
    *fd_out = fd;
    return pid;
}
static int nav_ok(int fd, const char *path) {
    char line[256];
    if (write_all(fd, path)) return 0;
    if (!read_line(fd, line, sizeof line)) return 0;
    return strncmp(line, "PAGE:", 5) == 0;
}
static int cmp_double(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

int main(void) {
    setvbuf(stderr, NULL, _IONBF, 0);
    int fail = 0;

    /* ---------- C3a: 连续 5 次 SIGKILL 强杀 + 轮换恢复 ---------- */
    {
        const int N = 5;
        int ok_kills = 0, ok_recover = 0, events = 0;
        for (int i = 0; i < N; i++) {
            int fd; pid_t pid = spawn_ready("c3", &fd);
            if (pid < 0) { fail = 1; break; }
            int nav_before = nav_ok(fd, "NAV /a\n");
            kill(pid, SIGKILL);
            int st = 0; waitpid(pid, &st, 0);
            int killed_by_sigkill = WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL;
            close(fd);
            if (killed_by_sigkill) { ok_kills++; events++; }
            /* 轮换：新 worker 接管并完成一次新导航 */
            int fd2; pid_t pid2 = spawn_ready("c3next", &fd2);
            if (pid2 < 0) { fail = 1; break; }
            int nav_after = nav_ok(fd2, "NAV /after-kill\n");
            if (nav_before && nav_after) ok_recover++;
            kill(pid2, SIGKILL); waitpid(pid2, NULL, 0); close(fd2);
        }
        printf("[C3A] kills=%d/%d sigkill_confirmed=%d events=%d recover=%d/%d parent_alive=1\n",
               ok_kills, N, ok_kills, events, ok_recover, N);
        if (ok_kills == N && ok_recover == N && events == N) printf("C3A PASS\n");
        else { printf("C3A FAIL\n"); fail = 1; }
    }

    /* ---------- C4a: 预热备用池 + 独立 GET 导航边界切换计时 N=20 ---------- */
    {
        const int N = 20;
        double ms[64];
        int ok_switch = 0;
        /* active 与 standby 均预热就绪 */
        int fd_active, fd_standby;
        pid_t p_active = spawn_ready("active0", &fd_active);
        pid_t p_standby = spawn_ready("standby0", &fd_standby);
        if (p_active < 0 || p_standby < 0) { printf("C4A FAIL (prewarm)\n"); return 1; }
        for (int i = 0; i < N; i++) {
            double t0 = now_ms();
            /* 1) 强杀旧 active（模拟旧 worker 失效/被轮换） 2) standby 接任 3) 在新导航边界完成首个 GET */
            kill(p_active, SIGKILL);
            waitpid(p_active, NULL, 0);
            close(fd_active);
            int nav_ok_new = nav_ok(fd_standby, "NAV /new-get\n");
            double t1 = now_ms();
            ms[i] = t1 - t0;
            if (nav_ok_new) ok_switch++;
            /* 拉起新 standby 预热（预热时间不计入切换耗时） */
            int fd_next; pid_t p_next = spawn_ready("standby-next", &fd_next);
            if (p_next < 0) { printf("C4A FAIL (prewarm next at %d)\n", i); return 1; }
            /* 进入下一轮：当前 standby 变 active */
            p_active = p_standby; fd_active = fd_standby;
            p_standby = p_next; fd_standby = fd_next;
            (void)fd_active; (void)p_standby;
        }
        /* 清理 */
        kill(p_active, SIGKILL); waitpid(p_active, NULL, 0); close(fd_active);
        kill(p_standby, SIGKILL); waitpid(p_standby, NULL, 0); close(fd_standby);
        qsort(ms, N, sizeof(double), cmp_double);
        int p95_idx = (int)(0.95 * N) - 1; if (p95_idx < 0) p95_idx = 0;
        double p50 = ms[N / 2], p95 = ms[p95_idx], mx = ms[N - 1];
        printf("[C4A] switches_ok=%d/%d p50=%.3fms p95=%.3fms max=%.3fms threshold=250ms\n",
               ok_switch, N, p50, p95, mx);
        if (ok_switch == N && p95 < 250.0) printf("C4A PASS\n");
        else { printf("C4A FAIL\n"); fail = 1; }
    }
    printf("FINAL parent_alive=1 FAILS=%d\n", fail);
    return fail ? 1 : 0;
}
