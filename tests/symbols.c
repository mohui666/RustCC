/* Link check, not a test of each function's behavior.
   Taking addresses also tests the function forms of standard macros. */
#include <ctype.h>
#include <locale.h>
#include <math.h>
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef void (*function)(void);
#define F(name) (function)(name)
static function volatile api[] = {
    F(isalnum), F(isalpha), F(iscntrl), F(isdigit), F(isgraph), F(islower),
    F(isprint), F(ispunct), F(isspace), F(isupper), F(isxdigit), F(tolower),
    F(toupper), F(setlocale), F(localeconv),
    F(acos), F(asin), F(atan), F(atan2), F(cos), F(sin), F(tan), F(cosh),
    F(sinh), F(tanh), F(exp), F(frexp), F(ldexp), F(log), F(log10), F(modf),
    F(pow), F(sqrt), F(ceil), F(fabs), F(floor), F(fmod),
    F(longjmp), F(signal), F(raise),
    F(remove), F(rename), F(tmpfile), F(tmpnam), F(fclose), F(fflush),
    F(fopen), F(freopen), F(setbuf), F(setvbuf), F(fprintf), F(fscanf),
    F(printf), F(scanf), F(sprintf), F(sscanf), F(vfprintf), F(vprintf),
    F(vsprintf), F(fgetc), F(fgets), F(fputc), F(fputs), F(getc), F(getchar),
    F(memset_explicit), F(putc), F(putchar), F(puts), F(ungetc), F(fread), F(fwrite),
    F(fgetpos), F(fseek), F(fsetpos), F(ftell), F(rewind), F(clearerr),
    F(feof), F(ferror), F(perror),
    F(atof), F(atoi), F(atol), F(strtod), F(strtol), F(strtoul),
    F(rand), F(srand), F(calloc), F(free), F(malloc), F(realloc), F(abort),
    F(atexit), F(exit), F(getenv), F(system), F(bsearch), F(qsort), F(abs),
    F(div), F(labs), F(ldiv), F(mblen), F(mbtowc), F(wctomb), F(mbstowcs),
    F(wcstombs), F(memcpy), F(memmove), F(strcpy), F(strncpy), F(strcat),
    F(strncat), F(memcmp), F(strcmp), F(strcoll), F(strncmp), F(strxfrm),
    F(memchr), F(strchr), F(strcspn), F(strpbrk), F(strrchr), F(strspn),
    F(strstr), F(strtok), F(memset), F(strerror), F(strlen),
    F(clock), F(difftime), F(mktime), F(time), F(asctime), F(ctime), F(gmtime),
    F(localtime), F(strftime)
};
int main(void)
{
    size_t i;
    for (i=0; i<sizeof api / sizeof api[0]; ++i) {
        if (!api[i]) return 1;
    }
    printf("%lu functions linked\n", (unsigned long)i);
    return 0;
}
