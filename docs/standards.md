## RustCC language matrix

OK means compiled and ran. Reject means a required rejection. FAIL means a mismatch.

| Feature | Clause | c89 | c99 | c11 | c17 | c23 |
|---|---|---|---|---|---|---|
| baseline | C89 3.3 | OK | OK | OK | OK | OK |
| trigraph | C89 2.2.1.1 | OK | OK | OK | OK | Reject |
| implicit int | C89 3.7.1 | OK | Reject | Reject | Reject | Reject |
| implicit call | C89 3.3.2.2 | OK | Reject | Reject | Reject | Reject |
| identifier list | C99 6.9.1 | OK | OK | OK | OK | Reject |
| nonprototype | C99 6.7.5.3 | OK | OK | OK | OK | Reject |
| legacy gets | C99 7.19.7.7 | OK | OK | Reject | Reject | Reject |
| function name | C99 6.4.2.2 | Reject | OK | OK | OK | OK |
| line comments | C99 6.4.9 | Reject | OK | OK | OK | OK |
| variadic macro | C99 6.10.3 | Reject | OK | OK | OK | OK |
| long long | C99 6.7.2 | Reject | OK | OK | OK | OK |
| LL suffix | C99 6.4.4.1 | Reject | OK | OK | OK | OK |
| boolean conversion | C99 6.3.1.2 | Reject | OK | OK | OK | OK |
| mixed declarations | C99 6.8.2 | Reject | OK | OK | OK | OK |
| loop declaration | C99 6.8.5.3 | Reject | OK | OK | OK | OK |
| VLA | C99 6.7.5.2 | Reject | OK | OK | OK | OK |
| designated initialization | C99 6.7.8 | Reject | OK | OK | OK | OK |
| compound literal | C99 6.5.2.5 | Reject | OK | OK | OK | OK |
| inline and restrict | C99 6.7.4 | Reject | OK | OK | OK | OK |
| stdbool | C99 7.16 | Reject | OK | OK | OK | OK |
| stdint | C99 7.18 | Reject | OK | OK | OK | OK |
| snprintf | C99 7.19.6.5 | Reject | OK | OK | OK | OK |
| round | C99 7.12.9.6 | Reject | OK | OK | OK | OK |
| generic selection | C11 6.5.1.1 | Reject | Reject | OK | OK | OK |
| static assertion | C11 6.7.10 | Reject | Reject | OK | OK | OK |
| alignment request | C11 6.7.5 | Reject | Reject | OK | OK | OK |
| alignment | C11 6.5.3.4 | Reject | Reject | OK | OK | OK |
| timespec | C11 7.27.2.5 | Reject | Reject | OK | OK | OK |
| quick_exit | C11 7.22.4.7 | Reject | Reject | OK | OK | OK |
| C17 revision | C17 6.10.8.1 | Reject | Reject | Reject | OK | OK |
| typeof | C23 6.7.2.5 | Reject | Reject | Reject | Reject | OK |
| binary constants | C23 6.4.4.1 | Reject | Reject | Reject | Reject | OK |
| digit separator | C23 6.4.4.1 | Reject | Reject | Reject | Reject | OK |
| null pointer literal | C23 6.3.2.4 | Reject | Reject | Reject | Reject | OK |
| null comparison | C23 6.5.9 | Reject | Reject | Reject | Reject | OK |
| null arithmetic | C23 6.5.6 | Reject | Reject | Reject | Reject | Reject |
| invalid integer suffix | C99 6.4.4.1 | Reject | Reject | Reject | Reject | Reject |
| invalid octal | C89 3.1.3.2 | Reject | Reject | Reject | Reject | Reject |
| bool keywords | C23 6.4.1 | Reject | Reject | Reject | Reject | OK |
| empty initializer | C23 6.7.10 | Reject | Reject | Reject | Reject | OK |
| assertion without message | C23 6.7.11 | Reject | Reject | Reject | Reject | OK |
| elifdef | C23 6.10.1 | Reject | Reject | Reject | Reject | OK |
| strndup | C23 7.26.2.7 | Reject | Reject | Reject | Reject | OK |
| unknown designator field | C99 6.7.8 | Reject | Reject | Reject | Reject | Reject |
| invalid alignment | C11 6.7.5 | Reject | Reject | Reject | Reject | Reject |
| bad assertion | C11 6.7.10 | Reject | Reject | Reject | Reject | Reject |
| out-of-range designator | C99 6.7.8 | Reject | Reject | Reject | Reject | Reject |
| GNU statement expression | extension | Reject | Reject | Reject | Reject | Reject |

240 / 240 matched expectations.
