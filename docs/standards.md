## RustCC ISO C23 checks

| Feature | Clause | Expected | Result |
|---|---|---|---|
| baseline | 6.5 | run | PASS |
| trigraph | 5.1.1.2 | reject `expected type specifier` | PASS |
| implicit int | 6.7.2 | reject `expected type specifier` | PASS |
| implicit call | 6.5.1 | reject `undeclared variable 'f'` | PASS |
| identifier list | 6.9.1 | reject `expected type specifier` | PASS |
| nonprototype | 6.7.6.3 | reject `too many arguments` | PASS |
| legacy gets | 7.23 | reject `undeclared variable 'gets'` | PASS |
| function name | 6.4.2.2 | run | PASS |
| line comments | 6.4.9 | run | PASS |
| variadic macro | 6.10.4 | run | PASS |
| long long | 6.7.2 | run | PASS |
| LL suffix | 6.4.4.1 | run | PASS |
| boolean conversion | 6.3.1.2 | run | PASS |
| mixed declarations | 6.8.2 | run | PASS |
| loop declaration | 6.8.5 | run | PASS |
| VLA | 6.7.6.2 | run | PASS |
| designated initialization | 6.7.10 | run | PASS |
| compound literal | 6.5.2.5 | run | PASS |
| inline and restrict | 6.7 | run | PASS |
| stdbool | 7.19 | run | PASS |
| stdint | 7.22 | run | PASS |
| snprintf | 7.23 | run | PASS |
| round | 7.12 | run | PASS |
| generic selection | 6.5.1.1 | run | PASS |
| static assertion | 6.7.11 | run | PASS |
| alignment request | 6.7.5 | run | PASS |
| alignment | 6.5.3.4 | run | PASS |
| timespec | 7.29 | run | PASS |
| quick_exit | 7.24 | run | PASS |
| revision | 6.10.8.1 | run | PASS |
| typeof | 6.7.2.5 | run | PASS |
| binary constants | 6.4.4.1 | run | PASS |
| digit separator | 6.4.4.1 | run | PASS |
| null pointer literal | 6.3.2.4 | run | PASS |
| null comparison | 6.5.9 | run | PASS |
| null arithmetic | 6.5.6 | reject `invalid nullptr operands` | PASS |
| invalid integer suffix | 6.4.4.1 | reject `invalid integer constant` | PASS |
| invalid octal | 6.4.4.1 | reject `invalid integer constant` | PASS |
| bool keywords | 6.4.1 | run | PASS |
| empty initializer | 6.7.10 | run | PASS |
| assertion without message | 6.7.11 | run | PASS |
| elifdef | 6.10.1 | run | PASS |
| strndup | 7.26.2.7 | run | PASS |
| unknown designator field | 6.7.10 | reject `unknown member designator` | PASS |
| invalid alignment | 6.7.5 | reject `invalid alignment` | PASS |
| bad assertion | 6.7.11 | reject `static assertion failed` | PASS |
| out-of-range designator | 6.7.10 | reject `initializer index out of range` | PASS |
| GNU statement expression | extension | reject `expected identifier` | PASS |
| optional macro tokens | 6.10.4 | run | PASS |
| nested optional tokens | 6.10.4 | reject `nested __VA_OPT__` | PASS |
| resource embedding | 6.10.3 | run | PASS |
| empty resource | 6.10.3 | run | PASS |
| attributes | 6.7.12 | run | PASS |
| invalid attribute | 6.7.12 | reject `expected attribute string` | PASS |
| inferred objects | 6.7.9 | run | PASS |
| inference missing initializer | 6.7.9 | reject `expected '='` | PASS |
| constant object | 6.7.1 | run | PASS |
| modify constant | 6.7.1 | reject `expected modifiable lvalue` | PASS |
| nonconstant initializer | 6.7.1 | reject `not a constant expression` | PASS |
| fixed enum | 6.7.2.2 | run | PASS |
| fixed enum overflow | 6.7.2.2 | reject `enumerator outside underlying type` | PASS |
| label before declaration | 6.8.1 | run | PASS |
| unnamed variadic arguments | 7.16 | run | PASS |
| bit precision | 6.7.2 | run | PASS |
| bit suffix | 6.4.4.1 | run | PASS |
| bad bit width | 6.7.2 | reject `invalid _BitInt width` | PASS |
| bit utilities | 7.18 | run | PASS |
| checked arithmetic | 7.20 | run | PASS |
| binary formatting | 7.23 | run | PASS |
| explicit erase | 7.26 | run | PASS |
| anonymous members | 6.7.2.1 | run | PASS |
| flexible member | 6.7.2.1 | run | PASS |
| unnamed parameter | 6.9.1 | run | PASS |
| array parameter qualifiers | 6.7.6.3 | run | PASS |
| variadic record | 7.16 | run | PASS |
| digraphs | 6.4.6 | run | PASS |
| Unicode identifiers | 6.4.2 | run | PASS |
| encoded literals | 6.4.5 | run | PASS |
| wide strings | 7.31 | run | PASS |
| wide classification | 7.32 | run | PASS |
| multibyte state | 7.30 | run | PASS |
| affine iteration | 6.8.5 | run | PASS |
| indexed iteration | 6.8.5 | run | PASS |
| hexadecimal floating constants | 6.4.4.2 | run | PASS |
| distinct numeric types | 6.5.1.1 | run | PASS |
| duplicate generic association | 6.5.1.1 | reject `invalid or duplicate generic association` | PASS |
| VLA empty initialization | 6.7.10 | run | PASS |
| floating environment | 7.6 | run | PASS |
| math classification | 7.12 | run | PASS |
| math functions | 7.12 | run | PASS |
| integer formats | 7.8 | run | PASS |
| type generic math | 7.27 | run | PASS |
| preserved qualifier | 6.7.2.5 | reject `expected modifiable lvalue` | PASS |
| removed qualifier | 6.7.2.5 | run | PASS |
| readonly pointer | 6.5.16 | reject `expected modifiable lvalue` | PASS |
| constant pointer | 6.5.16 | reject `expected modifiable lvalue` | PASS |
| readonly member | 6.5.16 | reject `expected modifiable lvalue` | PASS |
| missing library declaration | 6.5.1 | reject `undeclared variable 'puts'` | PASS |
| header namespace | 7.1.2 | run | PASS |
| header position | 7.1.2 | reject `undeclared variable 'abs'` | PASS |
| qualified selection | 6.5.1.1 | run | PASS |
| discarded qualification | 6.5.16.1 | reject `incompatible pointer types` | PASS |
| pointer assignment | 6.5.16.1 | reject `pointer requires pointer destination` | PASS |
| const array parameter | 6.7.6.3 | reject `expected modifiable lvalue` | PASS |
| const parameter pointer | 6.7.6.3 | reject `expected modifiable lvalue` | PASS |
| null function choice | 6.5.15 | run | PASS |
| nonpointer null choice | 6.5.15 | reject `invalid conditional operands` | PASS |
| pointer difference | 6.5.6 | reject `invalid pointer subtraction` | PASS |
| pointer offset | 6.5.6 | reject `invalid pointer arithmetic` | PASS |
| array update and tail | 6.8.5.3 | run | PASS |
| unsigned array difference | 6.5.16.2 | run | PASS |
| zero trip array | 6.8.5.3 | run | PASS |
| conditional assignment | 6.8.4.1 | run | PASS |
| bitwise loop | 6.5 | run | PASS |
| recursive integer expression | 6.5.2.2 | run | PASS |
| recursive effects | 6.5.2.2 | run | PASS |
| constant aggregate | 6.6 | run | PASS |
| constant array | 6.7.1 | run | PASS |
| constant compound | 6.5.2.5 | run | PASS |
| static compound | 6.5.2.5 | run | PASS |
| constant null pointer | 6.7.1 | run | PASS |
| constant negative unsigned | 6.7.1 | reject `constexpr initializer is not exactly representable` | PASS |
| constant narrowing | 6.7.1 | reject `constexpr initializer is not exactly representable` | PASS |
| constant member narrowing | 6.7.1 | reject `constexpr initializer is not exactly representable` | PASS |
| constant volatile | 6.7.1 | reject `invalid constexpr declaration` | PASS |
| constant cast | 6.7.1 | run | PASS |
| wide shift | 6.5.7 | run | PASS |
| time reentrant | 7.29 | run | PASS |
| width length modifiers | 7.23 | run | PASS |
| wide conversions | 7.31 | run | PASS |
| wide time | 7.31 | run | PASS |
| wide stream | 7.31 | run | PASS |
| wide printing | 7.31 | run | PASS |
| wide scanning | 7.31 | run | PASS |
| narrow and wide | 7.23 | run | PASS |
| byte loop boundaries | 6.8.5 | run | PASS |
| pointer alignment | 7.24.9 | run | PASS |
| UTC calendar | 7.29.2.4 | run | PASS |
| number strings | 7.24.1 | run | PASS |
| international locale | 7.11 | run | PASS |
| FP classification | 7.12.3 | run | PASS |
| FP directions | 7.12.9 | run | PASS |
| FP neighbors | 7.12 | run | PASS |
| FP split | 7.12 | run | PASS |
| FP quotient | 7.12 | run | PASS |
| FP ordering | 7.12 | run | PASS |
| FP payloads | 7.12 | run | PASS |
| FP special functions | 7.12.8 | run | PASS |
| FP fused rounding | 7.12.13 | run | PASS |
| FP narrow rounding | 7.12.14 | run | PASS |
| FP generic precision | 7.27 | run | PASS |
| qualified string search | 7.26 | run | PASS |
| qualified memory search | 7.26 | run | PASS |
| qualified binary search | 7.24 | run | PASS |
| qualified return write | 7.26 | reject `expected modifiable lvalue` | PASS |
| subobject offset | 7.21 | run | PASS |
| bit fields | 6.7.2.1 | run | PASS |
| bit field width | 6.7.2.1 | run | PASS |
| oversize field | 6.7.2.1 | reject `invalid bit-field` | PASS |
| bool oversize field | 6.7.2.1 | reject `invalid bit-field` | PASS |
| sizeof bit field | 6.5.3.4 | reject `sizeof on bit-field` | PASS |
| typeof bit field | 6.7.2.5 | reject `typeof on bit-field` | PASS |
| multidimensional dynamic array | 6.7.6.2 | run | PASS |
| dynamic parameter | 6.7.6.3 | run | PASS |
| parameter prototype | 6.7.6.3 | run | PASS |
| variable array alias | 6.7.6.2 | run | PASS |
| dynamic sizeof | 6.5.3.4 | run | PASS |
| star in definition | 6.7.6.2 | reject `star bound requires a prototype` | PASS |
| void parameter | 6.7.6.3 | reject `invalid void parameter` | PASS |
| nonintegral bound | 6.7.6.2 | reject `array bound must be integral` | PASS |
| dynamic lifetime | 6.2.4 | run | PASS |
| dynamic backward jump | 6.8.6.1 | run | PASS |
| dynamic forward jump | 6.8.6.1 | reject `jump into scope of variably modified declaration` | PASS |
| dynamic switch jump | 6.8.4.2 | reject `jump into scope of variably modified declaration` | PASS |
| variable member | 6.7.2.1 | reject `variably modified member` | PASS |
| header versions | 7.1.2 | run | PASS |
| negative underflow | 7.12.13 | run | PASS |
| real decimal input | 7.24.1 | run | PASS |
| real hex input | 7.24.1 | run | PASS |
| real special input | 7.24.1 | run | PASS |
| real decimal output | 7.23.6 | run | PASS |
| real hex output | 7.23.6 | run | PASS |
| real precision | 7.23.6 | run | PASS |
| real directed rounding | 7.6 | run | PASS |
| real formatted input | 7.23.6 | run | PASS |
| real formatted boundaries | 7.23.6 | run | PASS |
| integer comparison boundaries | 6.5.8 | run | PASS |
| fixed and indirect calls | 6.5.2.2 | run | PASS |
| variadic result object | 7.16 | run | PASS |
| live static callback | 6.8.6.1 | run | PASS |
| binary decimal round trip | 7.23.6 | run | PASS |

191 / 191 matched expectations.
