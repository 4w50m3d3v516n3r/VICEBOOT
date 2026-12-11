/* ADR 0034: a TCP server socket on any machine, network card or not.
 * Linux lets a program listen on 0.0.0.0 with only loopback; VICEBOOT must
 * too (VICE's monitors listen at every start). Nobody connects here, so a
 * non-blocking accept has nothing and poll reports nothing. The output is
 * the same on Linux and on VICEBOOT with and without a network card
 * (ktest-user-nonic-uefi). */
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

int main(void) {
    int s = socket(AF_INET, SOCK_STREAM, 0);
    if (s < 0) {
        printf("socket: %s\n", strerror(errno));
        return 1;
    }
    int one = 1;
    setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    struct sockaddr_in a;
    memset(&a, 0, sizeof a);
    a.sin_family = AF_INET;
    a.sin_port = htons(47031);
    a.sin_addr.s_addr = htonl(INADDR_ANY);
    if (bind(s, (struct sockaddr *)&a, sizeof a) != 0) {
        printf("bind: %s\n", strerror(errno));
        return 1;
    }
    printf("listen: %s\n", listen(s, 2) == 0 ? "ok" : strerror(errno));
    fcntl(s, F_SETFL, fcntl(s, F_GETFL) | O_NONBLOCK);
    int c = accept(s, NULL, NULL);
    printf("accept: %s\n", c >= 0 ? "a connection?" : errno == EAGAIN ? "nothing yet (EAGAIN)" : strerror(errno));
    struct pollfd p = { .fd = s, .events = POLLIN };
    int n = poll(&p, 1, 100);
    printf("poll: %d, revents %#x\n", n, n > 0 ? p.revents : 0);
    printf("close: %s\n", close(s) == 0 ? "ok" : strerror(errno));
    return 0;
}
