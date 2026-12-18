#include <stdio.h>
#if !__has_include("resource.h") || __has_embed("bytes.bin" limit(0)) != __STDC_EMBED_EMPTY__
#error resource probes failed
#endif
#include "resource.h"
static const unsigned char bytes[] = {
#embed "bytes.bin" limit(COUNT) prefix(7,) suffix(,9)
};
int main(void) {
    if (sizeof bytes != 5 || bytes[0] != 7 || bytes[1] != 0 ||
        bytes[2] != 255 || bytes[3] != 128 || bytes[4] != 9)
        return 1;
    puts("Resource OK");
    return 0;
}
