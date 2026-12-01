/* Phase 8: file I/O through stdio and POSIX calls, in argv[1] (a writable
 * directory: /disks/... on VICEBOOT, a temporary directory on Linux). */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static char path[512];
static const char *in(const char *dir, const char *name) {
    snprintf(path, sizeof path, "%s/%s", dir, name);
    return path;
}

static int cmp(const void *a, const void *b) { return strcmp(*(char *const *)a, *(char *const *)b); }

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    char dir[256];
    snprintf(dir, sizeof dir, "%s/ctest", argv[1]);
    if (mkdir(dir, 0755) != 0) { printf("mkdir failed: %s\n", strerror(errno)); return 1; }
    printf("mkdir again: %s\n", mkdir(dir, 0755) == 0 ? "ok?!" : strerror(errno));

    /* stdio: 100000 bytes of a pattern, written in odd-sized chunks. */
    FILE *f = fopen(in(dir, "data.bin"), "wb");
    if (!f) { printf("fopen: %s\n", strerror(errno)); return 1; }
    unsigned char buf[777];
    unsigned long sum = 0;
    for (int n = 0; n < 100000;) {
        int k = 100000 - n < (int)sizeof buf ? 100000 - n : (int)sizeof buf;
        for (int j = 0; j < k; j++) { buf[j] = (unsigned char)((n + j) * 7 + ((n + j) >> 8)); sum += buf[j]; }
        fwrite(buf, 1, k, f);
        n += k;
    }
    printf("written, ftell=%ld\n", ftell(f));
    fclose(f);

    struct stat st;
    stat(in(dir, "data.bin"), &st);
    printf("stat: size=%lld regular=%d dir=%d\n", (long long)st.st_size, S_ISREG(st.st_mode), S_ISDIR(st.st_mode));

    /* Read back with POSIX calls, seek around. */
    int fd = open(in(dir, "data.bin"), O_RDONLY);
    unsigned long sum2 = 0;
    ssize_t r;
    while ((r = read(fd, buf, sizeof buf)) > 0)
        for (ssize_t j = 0; j < r; j++) sum2 += buf[j];
    printf("read back: %s (sum %lu)\n", sum == sum2 ? "same" : "DIFFERENT", sum2);
    printf("lseek end=%ld\n", (long)lseek(fd, 0, SEEK_END));
    lseek(fd, 50000, SEEK_SET);
    read(fd, buf, 4);
    printf("bytes at 50000: %02x %02x %02x %02x\n", buf[0], buf[1], buf[2], buf[3]);
    close(fd);

    /* Append, overwrite in place, truncate. */
    f = fopen(in(dir, "text.txt"), "w");
    fputs("line one\n", f);
    fclose(f);
    f = fopen(in(dir, "text.txt"), "a");
    fprintf(f, "line %s\n", "two");
    fclose(f);
    f = fopen(in(dir, "text.txt"), "r+");
    fseek(f, 5, SEEK_SET);
    fputs("ONE", f);
    fclose(f);
    f = fopen(in(dir, "text.txt"), "r");
    char line[64];
    while (fgets(line, sizeof line, f)) printf("text: %s", line);
    fclose(f);
    truncate(in(dir, "data.bin"), 1000);
    stat(in(dir, "data.bin"), &st);
    printf("after truncate: %lld\n", (long long)st.st_size);

    /* Rename, a subdirectory, a listing (sorted: the order on disk differs). */
    char from[512];
    snprintf(from, sizeof from, "%s/text.txt", dir);
    printf("rename: %d\n", rename(from, in(dir, "Renamed With Spaces.txt")));
    mkdir(in(dir, "sub"), 0755);
    DIR *d = opendir(dir);
    char *names[32];
    int n = 0;
    struct dirent *e;
    while ((e = readdir(d)) && n < 32)
        if (strcmp(e->d_name, ".") && strcmp(e->d_name, "..")) names[n++] = strdup(e->d_name);
    closedir(d);
    qsort(names, n, sizeof *names, cmp);
    for (int i = 0; i < n; i++) printf("entry: %s\n", names[i]);

    /* Errors come back as errno. */
    printf("open missing: %s\n", open(in(dir, "missing"), O_RDONLY) < 0 ? strerror(errno) : "opened?!");
    printf("rmdir non-empty: %s\n", rmdir(dir) < 0 ? strerror(errno) : "removed?!");

    /* Clean up. */
    unlink(in(dir, "data.bin"));
    unlink(in(dir, "Renamed With Spaces.txt"));
    rmdir(in(dir, "sub"));
    printf("rmdir: %d\n", rmdir(dir));
    return 0;
}
