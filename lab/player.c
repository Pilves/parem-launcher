/* Writes touch frames to the device at their times. File: repeated (int32 microseconds, int32 bytes, data). */
#include <fcntl.h>
#include <stdio.h>
#include <time.h>
#include <unistd.h>
static long long now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000000LL + t.tv_nsec / 1000; }
int main(int n, char **a) {
    FILE *f = fopen(a[1], "rb"); int out = open(a[2], O_WRONLY), head[2], late = 0; char data[4096];
    if (!f || out < 0) { printf("failed\n"); return 1; }
    long long start = now(), wait;
    while (fread(head, 4, 2, f) == 2 && fread(data, 1, head[1], f) == (size_t)head[1]) {
        if ((wait = head[0] - (now() - start)) > 0) usleep(wait);
        if (now() - start - head[0] > late) late = now() - start - head[0];
        if (write(out, data, head[1]) < 0) printf("write failed\n");
    }
    printf("took %lld late %d\n", (now() - start) / 1000, late / 1000);
}
