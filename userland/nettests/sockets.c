/* Phase 8b: BSD sockets through the C library.
 * Usage: sockets HOST TCP_ECHO_PORT UDP_ECHO_PORT LISTEN_PORT
 * The host side (xtask/src/sockhost.rs) runs a TCP echo server, a UDP echo
 * server, and a client that connects to LISTEN_PORT, sends "hello server\n"
 * and expects "HELLO SERVER\n". Output is the same on Linux and VICEBOOT. */
#define _GNU_SOURCE /* POLLRDHUP */
#include <arpa/inet.h>
#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <unistd.h>

static struct sockaddr_in addr(const char *ip, int port) {
    struct sockaddr_in a;
    memset(&a, 0, sizeof a);
    a.sin_family = AF_INET;
    a.sin_port = htons(port);
    inet_pton(AF_INET, ip, &a.sin_addr);
    return a;
}

/* getaddrinfo(name) for IPv4 TCP; prints the addresses sorted (DNS may
 * answer in any order). EAI_AGAIN (a temporary failure of the DNS server, which
 * QEMU passes on from the build host's) is asked again, up to four times a
 * second apart: once the host's DNS answered "try again" where Linux, a little
 * earlier, got the address (2026-12-21). */
static void resolve(const char *name) {
    struct addrinfo hints = { 0 }, *res, *i;
    hints.ai_family = AF_INET;
    hints.ai_socktype = SOCK_STREAM;
    int e = getaddrinfo(name, "80", &hints, &res);
    for (int again = 0; e == EAI_AGAIN && again < 4; again++) {
        sleep(1);
        e = getaddrinfo(name, "80", &hints, &res);
    }
    if (e != 0) {
        printf("resolve %s: %s\n", name, gai_strerror(e));
        return;
    }
    char list[16][INET_ADDRSTRLEN];
    int n = 0;
    for (i = res; i && n < 16; i = i->ai_next) {
        inet_ntop(AF_INET, &((struct sockaddr_in *)i->ai_addr)->sin_addr, list[n++], INET_ADDRSTRLEN);
    }
    freeaddrinfo(res);
    qsort(list, n, INET_ADDRSTRLEN, (int (*)(const void *, const void *))strcmp);
    printf("resolve %s:", name);
    for (int k = 0; k < n; k++) printf(" %s", list[k]);
    printf("\n");
}

static int fail(const char *what) {
    printf("%s failed: %s\n", what, strerror(errno));
    return 1;
}

int main(int argc, char **argv) {
    if (argc < 5) return 2;
    const char *host = argv[1];
    int tcp = atoi(argv[2]), udp = atoi(argv[3]), lport = atoi(argv[4]);
    setvbuf(stdout, 0, _IOLBF, 0);

    /* 1. TCP client: 64 KiB through the echo server. */
    int s = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in a = addr(host, tcp);
    if (connect(s, (struct sockaddr *)&a, sizeof a) != 0) return fail("connect");
    static unsigned char out[65536], in[65536];
    for (int i = 0; i < 65536; i++) out[i] = (unsigned char)(i * 13 + (i >> 9));
    size_t sent = 0, got = 0;
    while (sent < sizeof out) {
        ssize_t n = send(s, out + sent, sizeof out - sent, 0);
        if (n <= 0) return fail("send");
        sent += n;
        /* Read what is already back, so neither side's window fills up. */
        while (got < sent) {
            struct pollfd p = { s, POLLIN, 0 };
            if (poll(&p, 1, 0) <= 0) break;
            ssize_t r = recv(s, in + got, sizeof in - got, 0);
            if (r <= 0) return fail("recv");
            got += r;
        }
    }
    while (got < sizeof in) {
        ssize_t r = recv(s, in + got, sizeof in - got, 0);
        if (r <= 0) return fail("recv");
        got += r;
    }
    printf("tcp client: %zu bytes echoed %s\n", got, memcmp(in, out, sizeof in) ? "DIFFERENT" : "intact");
    struct sockaddr_in peer;
    socklen_t plen = sizeof peer;
    getpeername(s, (struct sockaddr *)&peer, &plen);
    printf("getpeername: port %s\n", ntohs(peer.sin_port) == tcp ? "matches" : "WRONG");
    struct sockaddr_in me;
    socklen_t mlen = sizeof me;
    getsockname(s, (struct sockaddr *)&me, &mlen);
    printf("getsockname: family %d, port %s\n", me.sin_family, ntohs(me.sin_port) ? "set" : "ZERO");
    close(s);

    /* 2. Non-blocking connect, poll for writable, SO_ERROR. */
    s = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0);
    int r = connect(s, (struct sockaddr *)&a, sizeof a);
    printf("nonblocking connect: %s\n", r == 0 ? "connected at once" : errno == EINPROGRESS ? "in progress" : strerror(errno));
    struct pollfd p = { s, POLLOUT, 0 };
    printf("poll for writable: %d\n", poll(&p, 1, 5000));
    int err = -1;
    socklen_t elen = sizeof err;
    getsockopt(s, SOL_SOCKET, SO_ERROR, &err, &elen);
    printf("SO_ERROR: %d\n", err);
    fcntl(s, F_SETFL, fcntl(s, F_GETFL) & ~O_NONBLOCK);
    send(s, "ping", 4, 0);
    char b4[5] = { 0 };
    for (size_t k = 0; k < 4;) {
        ssize_t n = recv(s, b4 + k, 4 - k, 0);
        if (n <= 0) return fail("recv ping");
        k += n;
    }
    printf("echo after nonblocking connect: %s\n", b4);
    /* 2b. FIONREAD (review N2; VICE's WiC64 "TCP available" uses it): the
     * echo of 6 bytes, once all of it is there. */
    send(s, "fionrd", 6, 0);
    int avail = 0;
    for (int tries = 0; tries < 200 && avail < 6; tries++) {
        struct pollfd fp = { s, POLLIN, 0 };
        poll(&fp, 1, 10);
        if (ioctl(s, FIONREAD, &avail) != 0) return fail("ioctl FIONREAD tcp");
    }
    printf("FIONREAD tcp: %d\n", avail);
    char b6[7] = { 0 };
    for (size_t k = 0; k < 6;) {
        ssize_t n = recv(s, b6 + k, 6 - k, 0);
        if (n <= 0) return fail("recv fionrd");
        k += n;
    }
    if (ioctl(s, FIONREAD, &avail) != 0) return fail("ioctl FIONREAD tcp 2");
    printf("FIONREAD tcp after reading: %d\n", avail);

    /* 2c. MSG_PEEK and MSG_DONTWAIT on TCP (review N5): peeked bytes are
     * read again by the next recv; MSG_DONTWAIT on a blocking socket with
     * nothing waiting gives EAGAIN instead of blocking. */
    send(s, "peekme", 6, 0);
    avail = 0;
    for (int tries = 0; tries < 200 && avail < 6; tries++) {
        struct pollfd fp = { s, POLLIN, 0 };
        poll(&fp, 1, 10);
        ioctl(s, FIONREAD, &avail);
    }
    char pk[8] = { 0 }, rd[8] = { 0 };
    ssize_t np = recv(s, pk, 6, MSG_PEEK);
    ssize_t nr = recv(s, rd, 6, 0);
    printf("MSG_PEEK tcp: %zd \"%s\", then recv %zd \"%s\"\n", np, pk, nr, rd);
    ssize_t nd = recv(s, rd, 6, MSG_DONTWAIT);
    printf("MSG_DONTWAIT tcp on an empty blocking socket: %s\n", nd < 0 && (errno == EAGAIN || errno == EWOULDBLOCK) ? "EAGAIN" : "WRONG");
    close(s);

    /* 2d. A refused non-blocking connect (nothing listens on port 47099):
     * poll shows ERR and HUP; SO_ERROR reports and clears the error, so the
     * next poll has no ERR (review N7). */
    {
        int r = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0);
        struct sockaddr_in ra = addr(host, 47099);
        connect(r, (struct sockaddr *)&ra, sizeof ra);
        struct pollfd rp = { r, 0, 0 }; /* ERR and HUP are always reported */
        poll(&rp, 1, 5000);
        rp.events = POLLIN | POLLOUT;
        poll(&rp, 1, 0);
        printf("poll after a refused connect: %#x\n", rp.revents);
        int err = 0;
        socklen_t el = sizeof err;
        getsockopt(r, SOL_SOCKET, SO_ERROR, &err, &el);
        printf("SO_ERROR: %s\n", err == ECONNREFUSED ? "ECONNREFUSED" : "WRONG");
        rp.revents = 0;
        poll(&rp, 1, 0);
        printf("poll after SO_ERROR: %#x\n", rp.revents);
        close(r);
    }

    /* 3. UDP: three datagrams to the echo server. */
    int u = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in ua = addr(host, udp);
    int echoed = 0;
    for (int i = 1; i <= 3; i++) {
        char msg[32], back[64];
        snprintf(msg, sizeof msg, "datagram %d", i);
        for (int tries = 0; tries < 5; tries++) {
            sendto(u, msg, strlen(msg), 0, (struct sockaddr *)&ua, sizeof ua);
            struct pollfd up = { u, POLLIN, 0 };
            if (poll(&up, 1, 1000) == 1) {
                struct sockaddr_in from;
                socklen_t fl = sizeof from;
                ssize_t n = recvfrom(u, back, sizeof back - 1, 0, (struct sockaddr *)&from, &fl);
                if (n > 0) {
                    back[n] = 0;
                    if (!strcmp(back, msg) && ntohs(from.sin_port) == udp) echoed++;
                    break;
                }
            }
        }
    }
    printf("udp: %d of 3 echoed\n", echoed);
    close(u);

    /* 3b. The local address towards a host without sending anything: a
     * connected UDP socket's name (VICE's WiC64 finds its IP this way). */
    u = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in rme;
    socklen_t rl = sizeof rme;
    int rc = connect(u, (struct sockaddr *)&ua, sizeof ua);
    int gs = getsockname(u, (struct sockaddr *)&rme, &rl);
    printf("udp route: connect %d, getsockname %d, address %s, port %s\n", rc, gs,
           rme.sin_addr.s_addr != htonl(INADDR_ANY) ? "set" : "ZERO", ntohs(rme.sin_port) ? "set" : "ZERO");
    close(u);

    /* 3d. FIONREAD on UDP: the size of the next datagram; FIONBIO: a
     * non-blocking receive on an empty socket. */
    {
        int fu = socket(AF_INET, SOCK_DGRAM, 0);
        int next = -1;
        for (int tries = 0; tries < 5 && next <= 0; tries++) {
            sendto(fu, "eleven char", 11, 0, (struct sockaddr *)&ua, sizeof ua);
            struct pollfd up = { fu, POLLIN, 0 };
            if (poll(&up, 1, 1000) == 1 && ioctl(fu, FIONREAD, &next) != 0) return fail("ioctl FIONREAD udp");
        }
        printf("FIONREAD udp: %d\n", next);
        /* MSG_PEEK keeps the datagram; a buffer shorter than the datagram
         * gets its first bytes and the rest is discarded (review N5). */
        char up[16] = { 0 }, cut[8] = { 0 };
        ssize_t upn = recv(fu, up, sizeof up, MSG_PEEK);
        ssize_t cutn = recv(fu, cut, 5, 0);
        printf("MSG_PEEK udp: %zd \"%s\", then recv into 5 bytes: %zd \"%s\"\n", upn, up, cutn, cut);
        int on = 1;
        printf("FIONBIO: %d\n", ioctl(fu, FIONBIO, &on));
        char drain[64];
        while (recv(fu, drain, sizeof drain, 0) > 0) {
        }
        printf("recv on an empty non-blocking socket: %s\n", errno == EAGAIN || errno == EWOULDBLOCK ? "EAGAIN" : "WRONG");
        close(fu);
    }

    /* 3c. TCP_NODELAY (curl sets it on every connection). */
    s = socket(AF_INET, SOCK_STREAM, 0);
    int nodelay = 1;
    printf("TCP_NODELAY: %d\n", setsockopt(s, IPPROTO_TCP, 1 /* TCP_NODELAY */, &nodelay, sizeof nodelay));
    if (connect(s, (struct sockaddr *)&a, sizeof a) != 0) return fail("connect nodelay");
    send(s, "ab", 2, 0);
    send(s, "cd", 2, 0); /* with Nagle this one would wait for the ACK of "ab" */
    char b5[5] = { 0 };
    for (size_t k = 0; k < 4;) {
        ssize_t n = recv(s, b5 + k, 4 - k, 0);
        if (n <= 0) return fail("recv nodelay");
        k += n;
    }
    printf("echo with TCP_NODELAY: %s\n", b5);
    close(s);

    /* 4. Refused: nothing listens on port 1. */
    s = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in none = addr(host, 1);
    printf("connect to a closed port: %s\n", connect(s, (struct sockaddr *)&none, sizeof none) == 0 ? "connected?!" : strerror(errno));
    close(s);

    /* 5. Names: localhost from /etc/hosts; a real name through the DNS
     * server of the network configuration (/etc/resolv.conf; on VICEBOOT
     * QEMU's forwarder 10.0.2.3, so the host needs working DNS). */
    resolve("localhost");
    resolve("www.wic64.net");

    /* 6. Server: select() until the host connects, accept, answer in capitals. */
    int l = socket(AF_INET, SOCK_STREAM, 0);
    int one = 1;
    setsockopt(l, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    struct sockaddr_in la = addr("0.0.0.0", lport);
    if (bind(l, (struct sockaddr *)&la, sizeof la) != 0) return fail("bind");
    if (listen(l, 4) != 0) return fail("listen");
    printf("listening\n");
    fd_set rs;
    FD_ZERO(&rs);
    FD_SET(l, &rs);
    struct timeval tv = { 30, 0 };
    printf("select: %d\n", select(l + 1, &rs, 0, 0, &tv));
    struct sockaddr_in ca;
    socklen_t clen = sizeof ca;
    int c = accept(l, (struct sockaddr *)&ca, &clen);
    if (c < 0) return fail("accept");
    char line[64];
    size_t n = 0;
    while (n < sizeof line - 1) {
        ssize_t k = recv(c, line + n, 1, 0);
        if (k <= 0 || line[n] == '\n') { n += k > 0; break; }
        n++;
    }
    line[n] = 0;
    for (size_t i = 0; i < n; i++) line[i] = toupper((unsigned char)line[i]);
    send(c, line, n, 0);
    /* 5b. poll bits as Linux sets them (review N7). The host client closes
     * after reading the reply: a half-close (IN|OUT|RDHUP, no HUP). After
     * our shutdown(SHUT_WR) both directions are closed: HUP as well. */
    /* Wait for the change with only the event that changes (POLLOUT is
     * ready all along and would end the wait at once), then one snapshot
     * with the full set. */
    short want = POLLIN | POLLOUT | POLLRDHUP;
    struct pollfd hp = { c, POLLRDHUP, 0 };
    poll(&hp, 1, 5000);
    hp.events = want;
    poll(&hp, 1, 0);
    printf("poll after the peer closed: %#x\n", hp.revents);
    shutdown(c, SHUT_WR);
    hp.events = 0; /* HUP is always reported */
    poll(&hp, 1, 5000);
    hp.events = want;
    poll(&hp, 1, 0);
    printf("poll after both sides closed: %#x\n", hp.revents);
    line[n ? n - 1 : 0] = 0;
    printf("served: %s\n", line);
    close(c);
    close(l);
    return 0;
}
