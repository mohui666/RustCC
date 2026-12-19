#include <string.h>

alignas(4096) static unsigned char page[4096];
static unsigned char a[5200], b[5200], ref[5200];

int main(void) {
    // All starting residues, and a terminator at the very end of a page.
    memset(page, 1, sizeof page - 1);
    for (int i = 0; i < 256; ++i) {
        page[i] = 0;
        if (strlen((char *)page + i + 1) != sizeof page - i - 2) return 1;
    }

    // Exercise the page-end path for the unaligned string head.
    for (int n = 0; n < 96; ++n) {
        unsigned char *p = page + sizeof page - 1 - n;
        p[-1] = 0;
        if (strlen((char *)p) != n || memchr(p, -256, n + 1) != p + n) return 13;
        p[-1] = 1;
    }
    // Put opposite differences in overlapping windows. A later hit
    // must never displace the first one, including for a zero needle.
    for (int n = 1; n <= 320; ++n) {
        unsigned char *p = a + n % 32, *q = b + 31 - n % 32;
        memset(p, 0x81, n);
        memset(q, 0x81, n);
        q[n - 1] = 0xff;
        for (int k = 0; k < n; ++k) {
            q[k] = 0;
            if (memcmp(p, q, n) <= 0 || memcmp(q, p, n) >= 0) return 14;
            if (memchr(q, 0, n) != q + k || memchr(q, -1, k)) return 15;
            q[k] = 0x81;
        }
        if (memcmp(p, q, n) || memchr(q, 0, n)) return 16;
    }
    // A suffix immediately beyond the requested count must not affect
    // the result. Cover aligned words and every relative byte offset.
    for (int delta = 0; delta < 16; ++delta) {
        for (int n = 0; n <= 288; ++n) {
            unsigned char *p = page + sizeof page - 1 - n;
            unsigned char *q = b + delta;
            memset(p, 0x80, n);
            memset(q, 0x80, n);
            p[n] = 0;
            q[n] = 0xff;
            if (memcmp(p, q, n) || memchr(p, 0, n) || strlen((char *)p) != n) return 19;
            if (memcmp(p, q, n + 1) >= 0 || memcmp(q, p, n + 1) <= 0) return 20;
            if (n) {
                int at = ((n + 7) * (delta + 31) / 11) % n;
                p[at] = 0xfe;
                if (memcmp(p, q, n + 1) <= 0 || memchr(p, -2, n) != p + at) return 21;
            }
        }
    }

    for (int n = 0; n < 128; ++n) {
        for (int j = 0; j < 256; ++j) ref[j] = a[j] = (unsigned char)(j + n);
        for (int gap = 0; gap < 34; ++gap) {
            memcpy(a, ref, 256);
            memmove(a + gap, a, n);
            if (memcmp(a + gap, ref, n) || a[gap + n] != ref[gap + n]) return 17;
            memmove(a, a + gap, n);
            if (memcmp(a, ref, n)) return 18;
        }
    }

    unsigned s = 53392;
    for (int r = 0; r < 2400; ++r) {
        s = 1664525u * s + 1013904223u;
        int len = r < 520 ? r : (int)(s % 5001);
        int off = (s >> 16) % 64, gap = 1 + (s >> 24) % 67;
        int k = len ? (s >> 6) % len : 0;
        unsigned char c = (s >> 8) | 1;
        unsigned char *p = a + 1 + off;
        p[-1] = 0;
        p[len] = 0;
        if (memset(p, c, len) != p || p[-1] || p[len]) return 2;
        for (int j = 0; j < len; ++j) if (p[j] != c) return 3;
        if (strlen((char *)p) != len || memchr(p, 0, len) ||
            memchr(p, 256, len + 1) != p + len) return 4;
        if (len) {
            p[k] = 0;
            if (memchr(p, 0, len) != p + k || strlen((char *)p) != k) return 5;
        }
        b[gap - 1] = b[gap + len] = 0;
        if (memcpy(b + gap, p, len) != b + gap || b[gap - 1] || b[gap + len]) return 6;
        if (memcmp(p, b + gap, len)) return 7;
        if (len) {
            b[gap + k] = 255;
            if (memcmp(p, b + gap, len) >= 0 || memcmp(b + gap, p, len) <= 0) return 8;
        }
        for (int j = 0; j < len + gap; ++j) ref[j] = p[j] = (unsigned char)(j * 67 + s);
        if (memmove(p + gap, p, len) != p + gap) return 9;
        for (int j = 0; j < len; ++j) if (p[j + gap] != ref[j]) return 10;
        if (memmove(p, p + gap, len) != p) return 11;
        for (int j = 0; j < len; ++j) if (p[j] != ref[j]) return 12;
    }
    return 0;
}
