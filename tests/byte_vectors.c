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
