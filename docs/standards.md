## RustCC ISO C23 checks

| Feature | Clause | Expected | Result |
|---|---|---|---|
| baseline | 6.5 | run | PASS |
| trigraph | 5.1.1.2 | reject `expected type specifier` | PASS |
| implicit int | 6.7.3 | reject `expected type specifier` | PASS |
| implicit call | 6.5.2 | reject `undeclared variable 'f'` | PASS |
| identifier list | 6.9.2 | reject `expected type specifier` | PASS |
| nonprototype | 6.7.7.4 | reject `too many arguments` | PASS |
| legacy gets | 7.23 | reject `undeclared variable 'gets'` | PASS |
| function name | 6.4.2.2 | run | PASS |
| line comments | 6.4.9 | run | PASS |
| variadic macro | 6.10.5 | run | PASS |
| long long | 6.7.3 | run | PASS |
| LL suffix | 6.4.4.2 | run | PASS |
| boolean conversion | 6.3.1.2 | run | PASS |
| mixed declarations | 6.8.3 | run | PASS |
| loop declaration | 6.8.6 | run | PASS |
| VLA | 6.7.7.3 | run | PASS |
| designated initialization | 6.7.11 | run | PASS |
| compound literal | 6.5.3.6 | run | PASS |
| inline and restrict | 6.7 | run | PASS |
| stdbool | 7.19 | run | PASS |
| stdint | 7.22 | run | PASS |
| snprintf | 7.23 | run | PASS |
| round | 7.12 | run | PASS |
| generic selection | 6.5.2.1 | run | PASS |
| static assertion | 6.7.12 | run | PASS |
| alignment request | 6.7.6 | run | PASS |
| alignment | 6.5.4.4 | run | PASS |
| timespec | 7.29 | run | PASS |
| quick_exit | 7.24 | run | PASS |
| revision | 6.10.10.2 | run | PASS |
| typeof | 6.7.3.6 | run | PASS |
| binary constants | 6.4.4.2 | run | PASS |
| digit separator | 6.4.4.2 | run | PASS |
| null pointer literal | 6.3.2.4 | run | PASS |
| null comparison | 6.5.10 | run | PASS |
| null arithmetic | 6.5.7 | reject `invalid nullptr operands` | PASS |
| invalid integer suffix | 6.4.4.2 | reject `invalid integer constant` | PASS |
| invalid octal | 6.4.4.2 | reject `invalid integer constant` | PASS |
| bool keywords | 6.4.1 | run | PASS |
| empty initializer | 6.7.11 | run | PASS |
| assertion without message | 6.7.12 | run | PASS |
| elifdef | 6.10.2 | run | PASS |
| strndup | 7.26.2.7 | run | PASS |
| unknown designator field | 6.7.11 | reject `unknown member designator` | PASS |
| invalid alignment | 6.7.6 | reject `invalid alignment` | PASS |
| bad assertion | 6.7.12 | reject `static assertion failed` | PASS |
| out-of-range designator | 6.7.11 | reject `initializer index out of range` | PASS |
| GNU statement expression | extension | reject `expected identifier` | PASS |
| optional macro tokens | 6.10.5 | run | PASS |
| nested optional tokens | 6.10.5 | reject `nested __VA_OPT__` | PASS |
| resource embedding | 6.10.4 | run | PASS |
| empty resource | 6.10.4 | run | PASS |
| attributes | 6.7.13 | run | PASS |
| invalid attribute | 6.7.13 | reject `expected attribute string` | PASS |
| inferred objects | 6.7.10 | run | PASS |
| inference missing initializer | 6.7.10 | reject `expected '='` | PASS |
| constant object | 6.7.2 | run | PASS |
| modify constant | 6.7.2 | reject `expected modifiable lvalue` | PASS |
| nonconstant initializer | 6.7.2 | reject `not a constant expression` | PASS |
| fixed enum | 6.7.3.3 | run | PASS |
| fixed enum overflow | 6.7.3.3 | reject `enumerator outside underlying type` | PASS |
| label before declaration | 6.8.2 | run | PASS |
| unnamed variadic arguments | 7.16 | run | PASS |
| bit precision | 6.7.3 | run | PASS |
| bit suffix | 6.4.4.2 | run | PASS |
| bad bit width | 6.7.3 | reject `invalid _BitInt width` | PASS |
| bit utilities | 7.18 | run | PASS |
| checked arithmetic | 7.20 | run | PASS |
| binary formatting | 7.23 | run | PASS |
| explicit erase | 7.26 | run | PASS |
| anonymous members | 6.7.3.2 | run | PASS |
| flexible member | 6.7.3.2 | run | PASS |
| unnamed parameter | 6.9.2 | run | PASS |
| array parameter qualifiers | 6.7.7.4 | run | PASS |
| variadic record | 7.16 | run | PASS |
| digraphs | 6.4.6 | run | PASS |
| Unicode identifiers | 6.4.2 | run | PASS |
| encoded literals | 6.4.5 | run | PASS |
| wide strings | 7.31 | run | PASS |
| wide classification | 7.32 | run | PASS |
| multibyte state | 7.30 | run | PASS |
| affine iteration | 6.8.6 | run | PASS |
| indexed iteration | 6.8.6 | run | PASS |
| hexadecimal floating constants | 6.4.4.3 | run | PASS |
| distinct numeric types | 6.5.2.1 | run | PASS |
| duplicate generic association | 6.5.2.1 | reject `invalid or duplicate generic association` | PASS |
| VLA empty initialization | 6.7.11 | run | PASS |
| floating environment | 7.6 | run | PASS |
| math classification | 7.12 | run | PASS |
| math functions | 7.12 | run | PASS |
| integer formats | 7.8 | run | PASS |
| type generic math | 7.27 | run | PASS |
| preserved qualifier | 6.7.3.6 | reject `expected modifiable lvalue` | PASS |
| removed qualifier | 6.7.3.6 | run | PASS |
| readonly pointer | 6.5.17 | reject `expected modifiable lvalue` | PASS |
| constant pointer | 6.5.17 | reject `expected modifiable lvalue` | PASS |
| readonly member | 6.5.17 | reject `expected modifiable lvalue` | PASS |
| missing library declaration | 6.5.2 | reject `undeclared variable 'puts'` | PASS |
| header namespace | 7.1.2 | run | PASS |
| header position | 7.1.2 | reject `undeclared variable 'abs'` | PASS |
| qualified selection | 6.5.2.1 | run | PASS |
| discarded qualification | 6.5.17.2 | reject `incompatible pointer types` | PASS |
| pointer assignment | 6.5.17.2 | reject `pointer requires pointer destination` | PASS |
| const array parameter | 6.7.7.4 | reject `expected modifiable lvalue` | PASS |
| const parameter pointer | 6.7.7.4 | reject `expected modifiable lvalue` | PASS |
| null function choice | 6.5.16 | run | PASS |
| nonpointer null choice | 6.5.16 | reject `invalid conditional operands` | PASS |
| pointer difference | 6.5.7 | reject `invalid pointer subtraction` | PASS |
| pointer offset | 6.5.7 | reject `invalid pointer arithmetic` | PASS |
| array update and tail | 6.8.6.4 | run | PASS |
| unsigned array difference | 6.5.17.3 | run | PASS |
| zero trip array | 6.8.6.4 | run | PASS |
| conditional assignment | 6.8.5.2 | run | PASS |
| bitwise loop | 6.5 | run | PASS |
| recursive integer expression | 6.5.3.3 | run | PASS |
| recursive effects | 6.5.3.3 | run | PASS |
| constant aggregate | 6.6 | run | PASS |
| constant array | 6.7.2 | run | PASS |
| constant compound | 6.5.3.6 | run | PASS |
| static compound | 6.5.3.6 | run | PASS |
| constant null pointer | 6.7.2 | run | PASS |
| constant negative unsigned | 6.7.2 | reject `constexpr initializer is not exactly representable` | PASS |
| constant narrowing | 6.7.2 | reject `constexpr initializer is not exactly representable` | PASS |
| constant member narrowing | 6.7.2 | reject `constexpr initializer is not exactly representable` | PASS |
| constant volatile | 6.7.2 | reject `invalid constexpr declaration` | PASS |
| constant cast | 6.7.2 | run | PASS |
| wide shift | 6.5.8 | run | PASS |
| time reentrant | 7.29 | run | PASS |
| width length modifiers | 7.23 | run | PASS |
| wide conversions | 7.31 | run | PASS |
| wide time | 7.31 | run | PASS |
| wide stream | 7.31 | run | PASS |
| wide printing | 7.31 | run | PASS |
| wide scanning | 7.31 | run | PASS |
| narrow and wide | 7.23 | run | PASS |
| byte loop boundaries | 6.8.6 | run | PASS |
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
| bit fields | 6.7.3.2 | run | PASS |
| bit field width | 6.7.3.2 | run | PASS |
| oversize field | 6.7.3.2 | reject `invalid bit-field` | PASS |
| bool oversize field | 6.7.3.2 | reject `invalid bit-field` | PASS |
| sizeof bit field | 6.5.4.4 | reject `sizeof on bit-field` | PASS |
| typeof bit field | 6.7.3.6 | reject `typeof on bit-field` | PASS |
| multidimensional dynamic array | 6.7.7.3 | run | PASS |
| dynamic parameter | 6.7.7.4 | run | PASS |
| parameter prototype | 6.7.7.4 | run | PASS |
| variable array alias | 6.7.7.3 | run | PASS |
| dynamic sizeof | 6.5.4.4 | run | PASS |
| star in definition | 6.7.7.3 | reject `star bound requires a prototype` | PASS |
| void parameter | 6.7.7.4 | reject `invalid void parameter` | PASS |
| nonintegral bound | 6.7.7.3 | reject `array bound must be integral` | PASS |
| dynamic lifetime | 6.2.4 | run | PASS |
| dynamic backward jump | 6.8.7.2 | run | PASS |
| dynamic forward jump | 6.8.7.2 | reject `jump into scope of variably modified declaration` | PASS |
| dynamic switch jump | 6.8.5.3 | reject `jump into scope of variably modified declaration` | PASS |
| variable member | 6.7.3.2 | reject `variably modified member` | PASS |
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
| integer comparison boundaries | 6.5.9 | run | PASS |
| fixed and indirect calls | 6.5.3.3 | run | PASS |
| variadic result object | 7.16 | run | PASS |
| live static callback | 6.8.7.2 | run | PASS |
| binary decimal round trip | 7.23.6 | run | PASS |
| unsigned conditions | 6.10.2 | run | PASS |
| conditional conversion | 6.10.2 | run | PASS |
| condition short circuit | 6.10.2 | run | PASS |
| condition zero division | 6.10.2 | reject `division by zero in #if` | PASS |
| condition shift range | 6.10.2 | reject `invalid shift count` | PASS |
| condition constant range | 6.10.2 | reject `signed overflow in #if` | PASS |
| malformed defined | 6.10.2 | reject `expected identifier after defined` | PASS |
| fraction separator | 6.4.4.3 | run | PASS |
| encoded conditions | 6.10.2 | run | PASS |
| wide numeric escapes | 6.4.4.5 | run | PASS |
| utf8 multibyte constant | 6.4.4.5 | reject `expected one code unit` | PASS |
| utf16 surrogate pair constant | 6.4.4.5 | reject `expected one code unit` | PASS |
| wide escape overflow | 6.4.4.5 | reject `invalid numeric escape` | PASS |
| identifier spelling | 6.4.2.1 | run | PASS |
| XID continuation | 6.4.2.1 | run | PASS |
| identifier outside BMP | 6.4.3 | run | PASS |
| identifier normalization | 6.4.2.1 | reject `identifier is not in NFC` | PASS |
| excluded Hangul sequence | 6.4.2.1 | reject `identifier is not in NFC` | PASS |
| combining start | 6.4.2.1 | reject `invalid identifier character` | PASS |
| invalid identifier escape | 6.4.3 | reject `invalid identifier character` | PASS |
| invalid scalar | 6.4.3 | reject `invalid Unicode scalar` | PASS |
| ordinary multibyte constant | 6.4.4.5 | run | PASS |
| return without value | 6.8.7.5 | reject `missing return value` | PASS |
| return from void | 6.8.7.5 | reject `value returned from void function` | PASS |
| constant function name | 6.4.2.2 | reject `expected modifiable lvalue` | PASS |
| attribute versions | 6.10.2 | run | PASS |
| attribute probe syntax | 6.10.2 | reject `invalid attribute probe` | PASS |
| literal encoding macros | 6.10.10.2 | run | PASS |
| reserved macros | 6.10.10 | reject `reserved macro name` | PASS |
| identical macro redefinition | 6.10.5 | run | PASS |
| inconsistent macro definition | 6.10.5 | reject `incompatible redefinition` | PASS |
| unbound parameter | 6.10.5.2 | reject `# requires macro parameter` | PASS |
| misplaced argument pack | 6.10.5 | reject `__VA_ARGS__ outside` | PASS |
| malformed optional pasting | 6.10.5.3 | reject `## at edge` | PASS |
| optional pasting | 6.10.5.3 | run | PASS |
| optional stringification | 6.10.5.2 | run | PASS |
| pragma expansion | 6.10.11 | run | PASS |
| pragma argument | 6.10.11 | reject `expected pragma string` | PASS |
| conditional directive name | 6.10.2 | reject `expected one macro name` | PASS |
| line operands | 6.10.6 | reject `bad #line` | PASS |
| overlap and direction | 7.26.2 | run | PASS |
| byte search bounds | 7.26.5 | run | PASS |
| tiny decimal bounds | 7.24.1 | run | PASS |
| one real conversion | 7.23.6 | run | PASS |
| indirect real conversion | 7.23.6 | run | PASS |
| runtime format caller | 7.24.1 | run | PASS |
| unaligned block tails | 7.26.2 | run | PASS |
| atomic signatures | 7.17 | run | PASS |
| atomic qualifiers | 6.7.3.5 | run | PASS |
| atomic inferred type | 6.7.10 | run | PASS |
| atomic array rejected | 6.7.3.5 | reject `invalid atomic object type` | PASS |
| atomic const operand | 6.7.3.5 | reject `atomic specifier requires an unqualified type` | PASS |
| atomic nesting | 6.7.3.5 | reject `atomic specifier requires an unqualified type` | PASS |
| atomic updates | 6.5.17.3 | run | PASS |
| atomic side effects | 6.5.17.3 | run | PASS |
| atomic pointer stride | 7.17.7 | run | PASS |
| atomic widths | 7.17.7 | run | PASS |
| atomic comparison | 7.17.7 | run | PASS |
| atomic bit operations | 7.17.7 | run | PASS |
| atomic real operands | 7.17.7 | run | PASS |
| atomic record operations | 7.17.7 | run | PASS |
| atomic flag | 7.17.8 | run | PASS |
| ordinary object atomic access | 7.17.7 | reject `expected pointer to atomic object` | PASS |
| atomic const store | 7.17.7 | reject `cannot modify const atomic object` | PASS |
| atomic comparison types | 7.17.7 | reject `incompatible expected pointer` | PASS |
| thread storage duration | 6.2.4 | run | PASS |
| thread storage block scope | 6.7.2 | reject `block thread_local requires static or extern` | PASS |
| thread storage type | 6.7.2 | reject `invalid thread_local type` | PASS |
| thread storage mismatch | 6.7.2 | reject `conflicting thread_local declarations` | PASS |
| thread header | 7.28.1 | run | PASS |
| thread join and identity | 7.28.5 | run | PASS |
| thread local template reuse | 6.2.4, 7.28.5 | run | PASS |
| thread floating environment | 7.6, 7.28.5 | run | PASS |
| concurrent once and atomic update | 7.17, 7.28.2 | run | PASS |
| thread condition signal and broadcast | 7.28.3 | run | PASS |
| condition wait reacquires mutex | 7.28.3.5 | run | PASS |
| thread recursive lock and deadline | 7.28.4 | run | PASS |
| thread detach | 7.28.5.3 | run | PASS |
| thread storage destructor iterations | 7.28.5.5 | run | PASS |
| last thread exits normally | 7.28.5.5 | run | PASS |
| thread sleep and resolution | 7.28.5.7, 7.29.2 | run | PASS |
| thread key reuse | 7.28.6 | run | PASS |
| thread progress during atomic polling | 5.1.2.5, 7.28.5 | run | PASS |
| complex header and imaginary unit | 7.3.1 | run | PASS |
| complex component layout | 6.2.5 | run | PASS |
| complex constants | 6.6, 6.7.2 | run | PASS |
| complex conversion and condition | 6.3.1 | run | PASS |
| complex construction evaluates once | 7.3.9.3 | run | PASS |
| complex compound arithmetic | 6.5.17 | run | PASS |
| complex function and variable arguments | 6.5.3.3, 7.16 | run | PASS |
| complex atomic compare and update | 7.17.7 | run | PASS |
| complex scaled arithmetic | 6.5.6 | run | PASS |
| complex root power and absolute value | 7.3.8 | run | PASS |
| complex signed zero and branch cut | 7.3.8, 7.3.9 | run | PASS |
| complex projection and infinity | 7.3.9 | run | PASS |
| complex trigonometric inverses | 7.3.5 | run | PASS |
| complex hyperbolic inverses | 7.3.6 | run | PASS |
| complex exponential logarithm | 7.3.7 | run | PASS |
| complex generic dispatch | 7.27 | run | PASS |
| real trigonometric full range reduction | 7.12.4 | run | PASS |
| binary exponent scaling | 7.12.6 | run | PASS |
| literal header names bypass expansion | 6.10.3 | run | PASS |
| complex invalid base type | 6.7.3 | reject `_Complex requires float, double or long double` | PASS |
| complex has no ordering | 6.5.9 | reject `invalid complex operands` | PASS |
| complex invalid increment | 6.5.3.5 | reject `increment requires a real or pointer operand` | PASS |
| complex macro real operands | 7.3.9.3 | reject `expected a real component` | PASS |
| aligned vector copy boundaries | 7.26.2 | run | PASS |
| first matching byte across vectors | 7.26.4, 7.26.5 | run | PASS |
| conditional reduction with sign bit | 6.8.5.2 | run | PASS |
| conditional destination operand | 6.8.5.2 | run | PASS |
| stdlib once flag | 7.24 | run | PASS |
| float dynamic rounding | 5.2.5.3.3, 7.6.5 | run | PASS |
| float special constants | 5.2.5.3.3 | run | PASS |
| signaling NaN representation | 7.12.3 | run | PASS |
| float single rounding | 6.4.4.3, 6.3.1.4 | run | PASS |
| float argument promotion | 6.5.3.3, 7.16 | run | PASS |
| float complex lane conversions | 6.3.1.6 | run | PASS |
| float classification without conversion | 7.12.3 | run | PASS |
| short circuit chains | 6.5.14, 6.5.15 | run | PASS |
| short circuit condition joins | 6.5.14, 6.5.15 | run | PASS |
| call arguments and aliasing | 6.5.3.3 | run | PASS |
| constant parameter control flow | 6.5.3.3 | run | PASS |
| postfix local addresses | 6.5.3.5 | run | PASS |
| wide integer operand narrowing | 6.3.1.3, 6.5.7 | run | PASS |
| NaN payload conversion | 7.12.11, 7.24.1 | run | PASS |
| UTF-8 locale and bounds | 7.11.1, 7.24.7 | run | PASS |
| multibyte split and resume | 7.31.6.3 | run | PASS |
| multibyte sequence constraints | 7.31.6.3 | run | PASS |
| UTF-8 code unit sequence | 7.30.1.1, 7.30.1.2 | run | PASS |
| UTF-16 surrogate pair | 7.30.1.3, 7.30.1.4 | run | PASS |
| Unicode encoding errors | 7.30.1 | run | PASS |
| multibyte string boundaries | 7.31.6.4 | run | PASS |
| wide stream encoding and position | 7.31.3 | run | PASS |
| wide printf precision | 7.23.6.1, 7.31.2.1 | run | PASS |
| wide scanf conversion counts | 7.23.6.2, 7.31.2.2 | run | PASS |
| wide calendar format | 7.31.5 | run | PASS |
| wide classification by locale | 7.32.2.1 | run | PASS |
| wide descriptors and case mapping | 7.32.2.2, 7.32.3 | run | PASS |
| wide file scan and pushback | 7.31.2.2, 7.31.3 | run | PASS |
| incomplete UTF-8 at end of file | 7.31.3.1 | run | PASS |
| wide numeric whitespace | 7.31.2.2, 7.31.4.1 | run | PASS |
| balanced attribute prefix | 6.7.13.2 | run | PASS |
| unbalanced attribute | 6.7.13.2 | reject `unbalanced attribute token` | PASS |
| unknown unprefixed attribute | 6.7.13.2 | reject `unknown standard attribute` | PASS |
| nodiscard consumed | 6.7.13.3 | run | PASS |
| nodiscard variable | 6.7.13.3 | reject `invalid placement of nodiscard` | PASS |
| nodiscard pointer | 6.7.13.3 | reject `invalid placement of nodiscard` | PASS |
| nodiscard forward declaration | 6.7.13.3 | reject `invalid placement of nodiscard` | PASS |
| maybe unused placements | 6.7.13.4 | run | PASS |
| maybe unused expression | 6.7.13.4 | reject `invalid placement of maybe_unused` | PASS |
| deprecated context and shadow | 6.7.13.5 | run | PASS |
| deprecated statement | 6.7.13.5 | reject `invalid placement of deprecated` | PASS |
| switch fallthrough | 6.7.13.6 | run | PASS |
| fallthrough outside switch | 6.7.13.6 | reject `fallthrough outside switch` | PASS |
| fallthrough at switch end | 6.7.13.6 | reject `fallthrough must lead` | PASS |
| fallthrough wrong switch | 6.7.13.6 | reject `fallthrough must lead` | PASS |
| fallthrough crosses loop | 6.7.13.6 | reject `fallthrough must lead` | PASS |
| fallthrough intervening item | 6.7.13.6 | reject `fallthrough must lead` | PASS |
| noreturn control flow | 6.7.13.7 | run | PASS |
| noreturn late | 6.7.13.7 | reject `noreturn must appear on the first declaration` | PASS |
| function type attributes | 6.7.13.8 | run | PASS |
| function attribute misplaced | 6.7.13.8 | reject `invalid placement of function type` | PASS |
| function attribute arguments | 6.7.13.8 | reject `attribute takes no arguments` | PASS |
| discarded nodiscard redeclaration | 6.7.13.3 | warn `nodiscard call: check result` | PASS |
| discarded nodiscard type | 6.7.13.3 | warn `nodiscard call` | PASS |
| discarded comma lhs | 6.7.13.3 | warn `nodiscard call` | PASS |
| discarded iteration | 6.7.13.3 | warn `nodiscard call` | PASS |
| deprecated function | 6.7.13.5 | warn `'old' is deprecated: use next` | PASS |
| deprecated field | 6.7.13.5 | warn `'n' is deprecated` | PASS |
| deprecated enumerator | 6.7.13.5 | warn `'A' is deprecated: try B` | PASS |
| deprecated typedef | 6.7.13.5 | warn `'old' is deprecated` | PASS |
| deprecated parameter | 6.7.13.5 | warn `'x' is deprecated` | PASS |
| deprecated tag | 6.7.13.5 | warn `'A' is deprecated` | PASS |
| noreturn control reaches end | 6.7.13.7 | warn `noreturn function 'quit' can return` | PASS |
| warning directive | 6.10.7 | warn `project message` | PASS |
| main function specifier | 6.7.5 | reject `function specifier on main` | PASS |
| inline on object | 6.7.5 | reject `invalid placement of inline` | PASS |
| noreturn specifier on typedef | 6.7.5 | reject `invalid placement of _Noreturn` | PASS |
| enum inferred 64-bit unsigned | 6.7.3.3 | run | PASS |
| enum inferred 64-bit signed | 6.7.3.3 | run | PASS |
| enum signed int members | 6.7.3.3 | run | PASS |
| fixed forward declaration | 6.7.3.3 | run | PASS |
| fixed enum boolean | 6.7.3.3 | run | PASS |
| fixed enum signed representation | 6.7.3.3 | run | PASS |
| enum value width during declaration | 6.7.3.3 | run | PASS |
| enum representation limit | 6.7.3.3 | reject `no integer type represents all enumerators` | PASS |
| enum unsigned increment limit | 6.7.3.3 | reject `enumerator increment overflows` | PASS |
| enum fixed unsigned increment limit | 6.7.3.3 | reject `enumerator outside underlying type` | PASS |
| enum signed unsigned mismatch | 6.7.3.3 | reject `enumerator outside underlying type` | PASS |
| enum negative unsigned | 6.7.3.3 | reject `enumerator outside underlying type` | PASS |
| enum boolean overflow | 6.7.3.3 | reject `enumerator outside underlying type` | PASS |
| enum fixed missing type | 6.7.3.3 | reject `inconsistent enum underlying type` | PASS |
| enum changed base | 6.7.3.3 | reject `inconsistent enum underlying type` | PASS |
| enum invalid base | 6.7.3.3 | reject `invalid enum underlying type` | PASS |
| enum as base | 6.7.3.3 | reject `invalid enum underlying type` | PASS |
| enum declaration with object | 6.7.3.3 | reject `enum base requires a definition or standalone declaration` | PASS |
| enum incomplete tag | 6.7.3.4 | reject `incomplete enumeration` | PASS |
| enum redefinition | 6.7.3.4 | run | PASS |
| enum conflicting redefinition | 6.7.3.4 | reject `conflicting enumerator value` | PASS |
| enum mismatched redefinition | 6.7.3.4 | reject `conflicting enumeration definition` | PASS |
| enum distinct by tag | 6.2.7 | run | PASS |
| enum base generic conflict | 6.5.2.1 | reject `duplicate generic association` | PASS |
| same tag and typedef | 6.7.3.4 | run | PASS |
| anonymous member redeclaration | 6.7.3.4 | run | PASS |
| tag different member names | 6.7.3.4 | reject `conflicting record definition` | PASS |
| tag different bit width | 6.7.3.4 | reject `conflicting record definition` | PASS |
| tag different array bound | 6.7.3.4 | reject `conflicting record definition` | PASS |
| tag different alignment | 6.7.3.4 | reject `conflicting record definition` | PASS |
| tag namespace | 6.7.3.4 | reject `conflicting tag kind` | PASS |
| union declaration order | 6.7.3.4 | reject `conflicting record definition` | PASS |
| anonymous typedef identity | 6.7.3.4 | reject `conflicting typedef` | PASS |
| tag shadowing | 6.7.3.4 | run | PASS |
| compatible recursive tags | 6.2.7 | run | PASS |
| incompatible recursive tags | 6.2.7 | reject `incompatible pointer types` | PASS |
| enum does not mark primitive | 6.7.13.3 | run | PASS |
| discarded enum result | 6.7.13.3 | warn `nodiscard call: enum` | PASS |
| deprecated enum tag | 6.7.13.5 | warn `'E' is deprecated` | PASS |
| switch converts case constants | 6.8.5.3 | run | PASS |
| switch duplicate after conversion | 6.8.5.3 | reject `duplicate case` | PASS |
| switch narrow precision | 6.8.5.3 | run | PASS |
| switch sparse cases | 6.8.5.3 | run | PASS |
| empty record | 6.7.3.2 | reject `empty record definition` | PASS |
| unnamed plain member | 6.7.3.2 | reject `missing member declarator` | PASS |
| unnamed tagged member | 6.7.3.2 | reject `missing member declarator` | PASS |
| unnamed typedef member | 6.7.3.2 | reject `missing member declarator` | PASS |
| duplicate anonymous field | 6.7.3.2 | reject `duplicate field` | PASS |
| nested flexible array | 6.7.3.2 | reject `member contains a flexible array` | PASS |
| array of flexible records | 6.7.3.2 | reject `invalid array element type` | PASS |
| flexible record in union | 6.7.3.2 | run | PASS |
| enum standalone forward without base | 6.7.3.4 | reject `incomplete enumeration` | PASS |
| enum deferred member function | 6.7.3.3 | run | PASS |
| function pointer no parameters | 6.7.7.4 | reject `too many arguments` | PASS |
| extended aligned allocation | 7.24.3.1 | run | PASS |
| invalid dynamic alignment | 7.24.3.1 | run | PASS |
| calloc and overflow | 7.24.3.2 | run | PASS |
| coalescing live regions | 7.24.3.3 | run | PASS |
| reallocate preservation | 7.24.3.7 | run | PASS |
| allocation across threads | 7.24.3 | run | PASS |
| repeated unsigned bit transforms | 6.5, 6.8.6 | run | PASS |
| wide shifts and unsigned counts | 6.5.8, 6.8.6 | run | PASS |
| strided fill and unsigned overshoot | 6.8.6.4 | run | PASS |
| array arithmetic with mixed tails | 6.5, 6.8.6 | run | PASS |
| deep argument evaluation and joins | 6.5.3.3 | run | PASS |
| large region reclamation | 7.24.3 | run | PASS |
| extended object alignment | 6.7.6 | run | PASS |
| extended record alignment | 6.7.3.2, 6.7.6 | run | PASS |
| extended VLA alignment | 6.7.6 | run | PASS |
| invalid alignment power | 6.7.6 | reject `unsupported alignment` | PASS |
| large complete array type | 6.7.7.3 | run | PASS |
| dynamic thread table and TLS alignment | 6.2.4, 7.28.5 | run | PASS |
| dynamic thread-specific key table | 7.28.6 | run | PASS |
| conflicting alignment declarations | 6.7.6 | reject `conflicting alignment declarations` | PASS |
| stronger alignment on definition | 6.7.6 | run | PASS |
| full buffering and flush all | 7.23.5.2, 7.23.5.6 | run | PASS |
| line buffering flushes through newline | 7.23.3, 7.23.5.6 | run | PASS |
| read ahead relative seek and pushback | 7.23.7.10, 7.23.9 | run | PASS |
| setbuf and mode failures | 7.23.5.5, 7.23.5.6 | run | PASS |
| unbuffered stream and append position | 7.23.5.3, 7.23.9.4 | run | PASS |
| reopen same file and clear orientation | 7.23.5.4, 7.31.3.5 | run | PASS |
| buffered UTF-8 split across refills | 7.23.9, 7.31.3 | run | PASS |
| exit callback growth and registration during exit | 7.24.4.2, 7.24.4.4 | run | PASS |
| quick exit callback growth and separation | 7.24.4.3, 7.24.4.7 | run | PASS |
| concurrent formatted writes hold the stream lock | 7.23.2, 7.23.6.1 | run | PASS |
| input request flushes pending prompts | 7.23.3 | run | PASS |
| bit precision limits | 6.7.3, 7.10 | run | PASS |
| excess bit precision | 6.7.3 | reject `invalid _BitInt width` | PASS |
| wide literal types | 6.4.4.2 | run | PASS |
| bit precise conversion rank | 6.3.1.8 | run | PASS |
| wide unsigned carry | 6.5.7 | run | PASS |
| wide signed arithmetic | 6.5.6, 6.5.8 | run | PASS |
| wide division quotient correction | 6.5.6 | run | PASS |
| wide constant rounding constraint | 6.7.2 | reject `not exactly representable` | PASS |
| wide constexpr members | 6.6, 6.7.2 | run | PASS |
| wide conditional arithmetic | 6.5.16 | run | PASS |
| wide null pointer constant | 6.3.2.3, 6.5.10 | run | PASS |
| nonzero wide pointer initializer | 6.5.17.2 | reject `pointer requires an address or null` | PASS |
| wide indexes and shifts | 6.5.3.2, 6.5.8 | run | PASS |
| wide case labels | 6.8.5.3 | run | PASS |
| wide converted duplicate case | 6.8.5.3 | reject `duplicate case` | PASS |
| wide packed fields | 6.7.3.2 | run | PASS |
| wide atomics | 7.17 | run | PASS |
| wide stdbit counts | 7.18 | run | PASS |
| wide stdbit powers | 7.18 | run | PASS |
| wide real conversions | 6.3.1.4 | run | PASS |
| wide directed rounding | 6.3.1.4, 7.6 | run | PASS |
| wide constant division | 6.6, 6.5.6 | run | PASS |
| wide signed constant overflow | 6.6 | reject `not a constant expression` | PASS |
| wide negative unsigned constexpr | 6.7.2 | reject `not exactly representable` | PASS |
| wide explicit real range | 6.3.1.4 | reject `not a constant expression` | PASS |
| wide null initializer | 6.7.2 | run | PASS |
| block translation depth | 5.2.5.2 | run | PASS |
| grouped declarator depth | 5.2.5.2, 6.7.7 | run | PASS |
| pointer declarators | 5.2.5.2, 6.7.7.2 | run | PASS |
| deep conditional directive | 5.2.5.2, 6.10.2 | run | PASS |
| rescan across invocation boundary | 6.10.5.4 | run | PASS |
| recursive macro occurrence | 6.10.5.4 | run | PASS |
| mutually recursive macro occurrence | 6.10.5.4 | run | PASS |
| unused macro argument | 6.10.5.1 | run | PASS |
| macro argument punctuation | 6.10.5.2 | run | PASS |
| macro alias chaining | 6.10.5.4 | run | PASS |
| nonlocal jump preserves caller state | 7.13 | run | PASS |
| scalar register alias and calls | 6.5.3.3 | run | PASS |
| frame across dynamic allocation | 6.7.7.3 | run | PASS |
| memory operations as arguments | 7.26 | run | PASS |
| scan integer prefix and digits | 7.23.6.2 | run | PASS |
| scan long fields and widths | 7.23.6.2 | run | PASS |
| scan exact long halfway decimal | 7.23.6.2, 7.24.1.5 | run | PASS |
| scan matching and input failures | 7.23.6.2 | run | PASS |
| scan consumes only the matching prefix | 7.23.6.2, 7.23.10 | run | PASS |
| scan special real and radix limits | 7.23.6.2 | run | PASS |
| long wide input and scanset | 7.31.2.2 | run | PASS |
| wide printing long specifications | 7.31.2.1 | run | PASS |
| storage class combinations | 6.7.2, 6.7.10 | run | PASS |
| auto has one initializer evaluation | 6.7.10 | run | PASS |
| auto inferred atomic scalar and array conversion | 6.7.10 | run | PASS |
| register qualifier stops at indirection | 6.7.2, 6.5.4.2 | run | PASS |
| compile time index of inferred array | 6.7.11 | run | PASS |
| inferred array respects aggregate braces | 6.7.11 | run | PASS |
| constant strings with braces | 6.7.2, 6.7.11 | run | PASS |
| array compound literal bounds and storage | 6.5.3.6 | run | PASS |
| nested completed array addresses | 6.5.3.6, 6.7.11 | run | PASS |
| thread local literal and inferred object | 6.5.3.6, 6.7.10 | run | PASS |
| conflicting linkage specifiers | 6.7.2 | reject `conflicting storage-class` | PASS |
| repeated storage class | 6.7.2 | reject `conflicting storage-class` | PASS |
| automatic storage outside block | 6.7.2 | reject `file scope` | PASS |
| register object outside block | 6.7.2 | reject `file scope` | PASS |
| duplicate auto specifier | 6.7.2 | reject `duplicate auto` | PASS |
| register parameter address | 6.7.2 | reject `register object` | PASS |
| register field address | 6.7.2 | reject `register object` | PASS |
| register array decay | 6.7.2 | reject `register object` | PASS |
| register function | 6.7.2 | reject `invalid storage class` | PASS |
| static block function declaration | 6.7.2 | reject `invalid storage class` | PASS |
| auto with explicit storage and type | 6.7.2 | reject `requires type inference` | PASS |
| extern initializer at block scope | 6.7.2 | reject `cannot have an initializer` | PASS |
| typedef cannot combine with sign | 6.7.3.1 | reject `conflicting type specifiers` | PASS |
| typeof cannot combine with long | 6.7.3.1 | reject `conflicting type specifiers` | PASS |
| duplicate bool type | 6.7.3.1 | reject `conflicting type specifiers` | PASS |
| inferred variable hides outer name | 6.7.10 | reject `inferred name` | PASS |
| inferred variable must stand alone | 6.7.10 | reject `exactly one declarator` | PASS |
| alignment on register even zero | 6.7.6 | reject `invalid alignment` | PASS |
| alignment on bit field even zero | 6.7.6 | reject `bit-field` | PASS |
| constexpr string exact representation | 6.7.2 | reject `exactly representable` | PASS |
| empty array literal needs a bound | 6.5.3.6 | reject `invalid inferred array size` | PASS |
| last nested replacement keeps macro disabled | 6.10.5.4 | run | PASS |
| nested final call and continued tokens | 6.10.5.4 | run | PASS |
| recursion edge closes after argument expansion | 6.10.5.4 | run | PASS |
| internal tentative and extern declaration | 6.9.3 | run | PASS |
| inherited static alignment and references | 6.7.6, 6.9.3 | run | PASS |
| external tentative arrays | 6.9.3 | run | PASS |
| completed tentative record | 6.9.3 | run | PASS |
| tentative static array needs a bound | 6.9.3 | reject `incomplete object definition` | PASS |
| two initialized internal definitions | 6.9.3 | reject `duplicate object definition` | PASS |
| tentative declaration with changed type | 6.2.7, 6.9.3 | reject `conflicting global declaration` | PASS |
| global qualifier consistency | 6.2.7, 6.9.3 | reject `conflicting global declaration` | PASS |
| internal conflicting alignment | 6.7.6 | reject `conflicting alignment declarations` | PASS |
| pointer qualification through typeof | 6.7.3.6, 6.7.4 | run | PASS |
| nested pointer qualifiers | 6.7.4, 6.7.7.2 | run | PASS |
| compatible qualifier union in conditional | 6.5.16 | run | PASS |
| qualified member on two declarators | 6.7.4 | run | PASS |
| volatile local and restrict parameter | 6.7.4 | run | PASS |
| constexpr pointer to volatile | 6.7.2, 6.7.4 | run | PASS |
| atomic pointer to qualified type | 6.7.3.5 | run | PASS |
| reject dropped volatile qualifier | 6.5.17.2 | reject `incompatible pointer` | PASS |
| reject const aggregate member write | 6.3.2.1 | reject `modifiable lvalue` | PASS |
| reject restrict scalar | 6.7.4 | reject `restrict requires` | PASS |
| reject restrict function pointer | 6.7.4 | reject `restrict requires` | PASS |
| reject volatile typedef atomic specifier | 6.7.3.5 | reject `atomic specifier requires` | PASS |
| reject volatile member of nested constexpr | 6.7.2 | reject `invalid constexpr` | PASS |
| reject atomic member of constexpr | 6.7.2 | reject `invalid constexpr` | PASS |
| reject restrict qualified constexpr | 6.7.2 | reject `invalid constexpr` | PASS |
| reject differently qualified global pointers | 6.2.7, 6.7.4 | reject `conflicting global declaration` | PASS |
| dense switch and defaults | 6.8.5.3 | run | PASS |
| dense high-bit selector | 6.8.5.3 | run | PASS |
| nested dense switches | 6.8.5.3 | run | PASS |
| dense switch and VLA scope | 6.8.5.3 | reject `jump into scope of variably modified declaration` | PASS |
| constant dense dispatch | 6.8.5.3 | run | PASS |
| static address constants | 6.6, 6.7.11 | run | PASS |
| static compound addresses | 6.6, 6.7.11 | run | PASS |
| static self reference | 6.6, 6.7.11 | run | PASS |
| static struct from named constant | 6.6, 6.7.11 | run | PASS |
| static function name | 6.4.2.2, 6.7.11 | run | PASS |
| static unchosen expression | 6.6, 6.7.11 | run | PASS |
| reject file initializer call | 6.7.11 | reject `not a constant expression` | PASS |
| reject block static call | 6.7.11 | reject `not a constant expression` | PASS |
| reject file object read | 6.7.11 | reject `not a constant expression` | PASS |
| reject thread object read | 6.7.11 | reject `not a constant expression` | PASS |
| reject static pointer to automatic | 6.6, 6.7.11 | reject `not a constant expression` | PASS |
| reject aggregate object read | 6.7.11 | reject `not a constant expression` | PASS |
| reject static array side effect | 6.6, 6.7.11 | reject `not a constant expression` | PASS |
| reject static comma operator | 6.6, 6.7.11 | reject `not a constant expression` | PASS |
| reject constant invalid shift | 6.6, 6.5.8 | reject `not a constant expression` | PASS |
| reject static signed overflow | 6.6 | reject `not a constant expression` | PASS |
| unsigned arithmetic wraps in static initializers | 6.6 | run | PASS |
| block constant in static aggregate | 6.6, 6.7.11 | run | PASS |
| block constant in thread aggregate | 6.6, 6.7.11 | run | PASS |
| nested constant with bit fields | 6.6, 6.7.11 | run | PASS |
| wide and complex constant members | 6.6, 6.7.11 | run | PASS |
| copied initialized union member | 6.6 | run | PASS |
| anonymous union nested selection | 6.6 | run | PASS |
| inactive union member is not constant | 6.6 | reject `constant expression` | PASS |
| inactive anonymous union member | 6.6 | reject `constant expression` | PASS |
| designated inner array continuation | 6.7.11 | run | PASS |
| designated member continuation | 6.7.11 | run | PASS |
| aggregate expression amid flat list | 6.7.11 | run | PASS |
| designator exits elided list | 6.7.11 | run | PASS |
| string in elided list | 6.7.11 | run | PASS |
| overridden aggregate omits members | 6.7.11 | run | PASS |
| overridden constant character array | 6.7.11 | run | PASS |
| evaluate typeof VLA expression | 6.7.3.6 | run | PASS |
| evaluate variably modified typeof pointer | 6.7.3.6 | run | PASS |
| reject generic pointer to VLA | 6.5.2.1 | reject `invalid or duplicate generic association` | PASS |
| C23 integer exponents | 7.12.7 | run | PASS |
| C calendar conversions | 7.29.3.5, 7.31.5.1 | run | PASS |
| C calendar modifier fallback | 7.29.3.5, 7.31.5.1 | run | PASS |
| ISO week year boundaries | 7.29.3.5 | run | PASS |
| time conversion capacity | 7.29.3.5, 7.31.5.1 | run | PASS |
| UTC zone and seconds | 7.29.3.5 | run | PASS |
| external inline mutable static | 6.7.5 | reject `modifiable static or thread object` | PASS |
| external inline mutable thread | 6.7.5 | reject `modifiable static or thread object` | PASS |
| external inline internal object | 6.7.5 | reject `internal linkage reference` | PASS |
| external inline internal function | 6.7.5 | reject `internal linkage reference` | PASS |
| inline declaration missing definition | 6.7.5 | reject `needs a definition` | PASS |
| inline external local const and shadowing | 6.7.5 | run | PASS |
| extern after inline definition | 6.7.5 | run | PASS |
| extern before inline definition | 6.7.5 | run | PASS |
| inline body static relocation | 6.7.5, 6.9 | run | PASS |
| static inline local state | 6.7.5 | run | PASS |
| power domain errors | 7.12.7 | run | PASS |
| integer power extremes | 7.12.7 | run | PASS |
| power error ranges | 7.12.7 | run | PASS |
| power signed zero | 7.12.7 | run | PASS |
| power infinity and NaN | 7.12.7 | run | PASS |
| compensated growth powers | 7.12.7 | run | PASS |
| finite hyperbolic range | 7.12.5 | run | PASS |
| nonfinite exponential | 7.12.6 | run | PASS |
| dynamic arithmetic direction | 7.6.1, 7.6.5 | run | PASS |
| arithmetic flags | 7.6.4 | run | PASS |
| directed underflow and overflow | 7.6.4 | run | PASS |
| constant direction block | 7.6.2 | run | PASS |
| constant direction call boundaries | 7.6.2 | run | PASS |
| dynamic override via Pragma | 7.6.2 | run | PASS |
| rounded hex literals | 6.4.4.3, 7.6.2 | run | PASS |
| rounded decimal literals | 6.4.4.3, 7.6.2 | run | PASS |
| constant direction static initialization | 7.6.2 | run | PASS |
| directed conversions and cancellation | 7.6.2 | run | PASS |
| constant direction square root | 7.6.2 | run | PASS |
| invalid rounding switch | 7.6.2 | reject `invalid FENV_ROUND direction` | PASS |
| invalid access switch | 7.6.1 | reject `invalid STDC pragma switch` | PASS |
| constant direction generic math | 7.6.2, 7.27 | run | PASS |
| suppressed function replacement | 7.6.2, 7.1.4 | run | PASS |
| constant direction wide conversion | 6.3.1.4, 7.6.2 | run | PASS |
| directed complex addition | 6.5.7, 7.6.2 | run | PASS |
| floating environment across jumps | 7.6.2 | run | PASS |
| decimal type keyword | 6.4.1 | reject `expected identifier` | PASS |
| decimal type keyword tag | 6.4.1 | reject `expected identifier` | PASS |
| decimal type keyword label | 6.4.1 | reject `expected identifier` | PASS |
| keyword preprocessing token | 6.4.1, 6.10.5 | run | PASS |
| UTF-8 character and comments | 5.1.1.2, 6.4.4.5 | run | PASS |
| digraph lexer precedence | 6.4.6, 6.10.5 | run | PASS |
| macro long and inline names | 6.10.5 | run | PASS |
| scalar layout and native endian | 6.2.6, 6.5.4.4, 7.18.2 | run | PASS |
| zero size allocation identities | 7.24.3 | run | PASS |
| exception flags remain independent | 7.6.4.2, 7.6.4.3 | run | PASS |
| remainder domain and quotient bits | 7.12.10 | run | PASS |
| pointer format and scan round trip | 7.23.6.1, 7.23.6.2 | run | PASS |
| stream preserves spaces and final partial line | 7.23.2, 7.23.3 | run | PASS |
| clock units and process time | 7.29.1, 7.29.2.1, 7.28.5.7 | run | PASS |
| locale aliases and C error messages | 7.11.1.1, 7.26.6.3 | run | PASS |
| line directive decimal separators | 6.10.6 | run | PASS |
| line directive requires ordinary string | 6.10.6 | reject `#line requires` | PASS |
| line directive rejects UTF-8 prefix | 6.10.6 | reject `#line requires` | PASS |
| line directive preserves filename escapes | 6.10.6 | run | PASS |
| object macro requires separating whitespace | 6.10.5 | reject `expected whitespace` | PASS |
| comment separates macro name | 6.10.5 | run | PASS |
| embed single underscore alias | 6.10.1, 6.10.4 | reject `unsupported embed parameter` | PASS |
| embed rejects unknown standard parameter | 6.10.1, 6.10.2 | reject `unsupported embed parameter` | PASS |
| embed validates prefixed parameter grouping | 6.10.1, 6.10.2 | reject `unbalanced embed` | PASS |
| embed unsupported prefixed probe | 6.10.2 | run | PASS |
| embed rejects empty header name | 6.10.2 | reject `invalid header name` | PASS |
| defined forbidden in embed limit | 6.10.4.2 | reject `defined in embed limit` | PASS |
| embed limit with decimal separators | 6.10.4.2 | run | PASS |
| embed indexed initializer with suffix | 6.10.4 | run | PASS |
| embed detects mismatched bracket types | 6.10.1 | reject `unbalanced embed` | PASS |
| optional pack identifier outside replacement | 6.10.5 | reject `__VA_OPT__ outside` | PASS |
| argument pack identifier in invocation | 6.10.5 | reject `__VA_ARGS__ outside` | PASS |
| argument pack identifier in conditional | 6.10.5 | reject `__VA_ARGS__ outside` | PASS |
| embed status names are reserved | 6.10.10.1 | reject `reserved macro name` | PASS |
| absent conditional feature is reserved | 6.10.10.1 | reject `reserved macro name` | PASS |
| original digraphs in stringization | 6.4.6, 6.10.5.2 | run | PASS |
| digraph spelling distinguishes definitions | 6.10.5 | reject `incompatible redefinition` | PASS |
| paste digraph tokens before stringization | 6.10.5.2, 6.10.5.3 | run | PASS |
| literal and identifier UCN spelling | 6.10.5.2 | run | PASS |
| UCN macro replacement spelling | 6.10.5 | reject `incompatible redefinition` | PASS |
| probe nested in embed limit | 6.10.4.2 | run | PASS |
| reserved aliases for embed parameters | 6.10.1, 6.10.4 | run | PASS |
| newline separates stringized tokens | 6.10.5.2 | run | PASS |
| hex float exponent separator before suffix | 6.4.4.2 | reject `invalid digit separator` | PASS |
| duplicate embed limit using alias | 6.10.4.2 | reject `duplicate embed parameter` | PASS |
| comma result is not addressable | 6.5.4.2, 6.5.18 | reject `cannot take address` | PASS |
| pointer cannot convert to double | 6.5.5 | reject `cast between pointer and floating type` | PASS |
| float cannot convert to pointer | 6.5.5 | reject `cast between pointer and floating type` | PASS |
| cast rejects record operand and result | 6.5.5 | reject `cast requires scalar operands` | PASS |
| cast rejects record to pointer | 6.5.5 | reject `cast requires scalar operands` | PASS |
| compatible pointers to void can be compared | 6.2.5, 6.5.9 | run | PASS |
| cast rejects array result type | 6.5.5 | reject `cast requires scalar operands` | PASS |
| discard a structure with void cast | 6.5.5 | run | PASS |
| comma result cannot be assigned | 6.5.17, 6.5.18 | reject `expected modifiable lvalue` | PASS |
| array conversion in comma result | 6.5.18 | run | PASS |
| atomic bool cast normalizes value | 6.5.5 | run | PASS |
| side effect before integer zero is not a null constant | 6.3.2.3, 6.6 | reject `pointer requires an address or null` | PASS |
| zero after comma in right comparison operand | 6.5.10 | reject `incompatible pointer comparison` | PASS |
| zero after comma in left comparison operand | 6.5.10 | reject `incompatible pointer comparison` | PASS |
| comma zero in conditional with pointer | 6.5.16 | reject `invalid conditional operands` | PASS |
| comma zero in pointer argument | 6.5.3.3 | reject `pointer requires an address or null` | PASS |
| comma zero returned as pointer | 6.8.7.5 | reject `pointer requires an address or null` | PASS |
| constexpr void pointer is not a null pointer constant | 6.3.2.3, 6.6 | reject `incompatible pointer types` | PASS |
| pointer cast through void is not a null pointer constant | 6.3.2.3, 6.5.5 | reject `incompatible pointer types` | PASS |
| integer cast from pointer not an integer constant expression | 6.6 | reject `pointer requires an address or null` | PASS |
| constant conditional zero as null pointer | 6.3.2.3, 6.5.16 | run | PASS |
| immediately cast floating constant as null | 6.3.2.3, 6.6 | run | PASS |
| cast constexpr floating constant to zero | 6.3.2.3, 6.6 | run | PASS |
| pointer comparison with conditional zero | 6.5.10, 6.6 | run | PASS |
| unevaluated comma in conditional null | 6.6 | run | PASS |
| conditional zero returned as pointer | 6.8.7.5 | run | PASS |
| conditional zero in pointer argument | 6.5.3.3 | run | PASS |
| conditional zero cast to nullptr type | 6.5.5 | run | PASS |
| comparison with logical constant zero | 6.5.10 | run | PASS |
| member of returned struct cannot be assigned | 6.5.3.4, 6.5.17.1 | reject `expected modifiable lvalue` | PASS |
| member of returned struct cannot be addressed | 6.5.3.4, 6.5.4.2 | reject `cannot take address` | PASS |
| member of conditional struct value cannot be assigned | 6.5.3.4 | reject `expected modifiable lvalue` | PASS |
| nested member of struct value cannot be incremented | 6.5.3.4 | reject `expected modifiable lvalue` | PASS |
| atomic member of struct value cannot be incremented | 6.5.3.4 | reject `expected modifiable atomic lvalue` | PASS |
| read array of returned struct | 6.5.3.4 | run | PASS |
| member of struct compound literal is addressable | 6.5.3.4, 6.5.3.6 | run | PASS |
| conditional applies integer promotions to identical char arms | 6.5.16 | run | PASS |
| conditional applies promotions to bool arms | 6.5.16 | run | PASS |
| bit precise arms retain precision | 6.5.16 | run | PASS |
| narrow unsigned bit-field promotes to int | 6.3.1.1 | run | PASS |
| narrow bit-field arithmetic and comparison with negatives | 6.3.1.1, 6.5.7 | run | PASS |
| narrow bit-field promoted before shift | 6.3.1.1, 6.5.8 | run | PASS |
| full unsigned field retains unsigned range | 6.3.1.1 | run | PASS |
| bit precise field uses declared precision | 6.3.1.1 | run | PASS |
| conditional promotes narrow unsigned fields | 6.3.1.1, 6.5.16 | run | PASS |
| generic selection does not promote bit-field | 6.5.2.1 | run | PASS |
| composite array bound from third operand | 6.2.7, 6.5.16 | run | PASS |
| composite array bound from second operand | 6.2.7, 6.5.16 | run | PASS |
| block prototype not visible in another function | 6.2.1 | reject `undeclared variable 'f'` | PASS |
| function and local object conflict | 6.7.1 | reject `conflicting declaration` | PASS |
| intermediate incomplete parameter cannot hide conflicting bounds | 6.2.7 | reject `conflicting declaration` | PASS |
| composite function parameters retain definition names | 6.2.7 | run | PASS |
| composite function return type | 6.2.7 | run | PASS |
| recursive composite pointer and array bounds | 6.2.7 | run | PASS |
| conditional pointer to function returning array pointer | 6.2.7, 6.5.16 | run | PASS |
| recursive tagged record composite member types | 6.2.7 | run | PASS |
| conditional accepts distinct compatible tagged structures | 6.5.16 | run | PASS |
| wide conditional null on either side of equality | 6.3.2.3, 6.5.10 | run | PASS |
| atomic pointer store from conditional zero | 7.17.7 | run | PASS |
| prior array bound before partial initializer | 6.2.7, 6.7.11 | run | PASS |
| prior array bound before empty initializer | 6.2.7, 6.7.11 | run | PASS |
| prior character array bound omits terminator | 6.2.7, 6.7.11 | run | PASS |
| prior bound available within initializer | 6.2.7, 6.7.11 | run | PASS |
| prior array bound rejects excess elements | 6.2.7, 6.7.11 | reject `excess initializer` | PASS |
| star in definition after bound composition | 6.7.7.3 | reject `star bound requires a prototype` | PASS |
| composite prototype with variable parameter stride | 6.2.7, 6.7.7.3 | run | PASS |
| composite prototype executes each bound once | 6.2.7, 6.9.2 | run | PASS |
| fallthrough bypasses the other branch | 6.7.13.6 | run | PASS |
| fallthrough after else | 6.7.13.6 | run | PASS |
| fallthrough bypasses else but hits declaration | 6.7.13.6 | reject `fallthrough must lead` | PASS |
| fallthrough requires an attribute declaration | 6.7.13.6 | reject `invalid placement of fallthrough` | PASS |
| fallthrough within an iteration | 6.7.13.6 | run | PASS |
| fallthrough before ordinary label | 6.7.13.6 | reject `fallthrough must lead` | PASS |
| function property on pointer name | 6.7.13.8.1 | reject `invalid placement of function type` | PASS |
| function property on integer type | 6.7.13.8.1 | reject `invalid placement of function type` | PASS |
| function property on adjusted parameter | 6.7.13.8.1 | run | PASS |
| function property on abstract declarator | 6.7.13.8.1 | run | PASS |
| underscored properties and redeclaration | 6.7.13.8.1 | run | PASS |
| unsequenced call through a redeclaration | 6.7.13.8.3 | run | PASS |
| reproducible function pointer calls | 6.7.13.8.2 | run | PASS |
| composite function pointer attribute | 6.2.7, 6.7.13.8.2 | run | PASS |
| unsequenced calls preserve argument effects | 6.7.13.8.3 | run | PASS |
| reproducible calls with different arguments | 6.7.13.8.2 | run | PASS |
| decorated function typedef leaves other users alone | 6.7.13.8.2 | run | PASS |
| definition requires function declarator | 6.9.2 | reject `single function declarator` | PASS |
| incomplete function result in definition | 6.9.2 | reject `complete return type` | PASS |
| empty integer declaration | 6.7.1 | reject `declaration requires a declarator` | PASS |
| anonymous record without declarator | 6.7.1 | reject `declaration requires a declarator` | PASS |
| typedef name alone declares nothing | 6.7.1 | reject `declaration requires a declarator` | PASS |
| bare enum reference does not declare a tag | 6.7.1 | reject `declaration requires a declarator` | PASS |
| typeof operand does not declare a tag | 6.7.1 | reject `declaration requires a declarator` | PASS |
| empty attribute sequence on record reference | 6.7.3.2 | reject `attribute sequence requires` | PASS |
| prefixed attribute sequence on record reference | 6.7.3.2 | reject `attribute sequence requires` | PASS |
| typeof operand cannot declare anonymous member | 6.7.3.2 | reject `missing member declarator` | PASS |
| mixed object declaration and function definition | 6.9.2 | reject `single function declarator` | PASS |
| void parameter through typedef | 6.7.7.4 | run | PASS |
| named void parameter through typedef | 6.9.2 | reject `invalid void parameter` | PASS |
| function returning pointer to function typedef | 6.9.2 | run | PASS |
| return type completed after prototype | 6.9.2 | run | PASS |
| wide static assertion message in member list | 6.7.12 | run | PASS |
| UTF8 static assertion message | 6.7.12 | run | PASS |
| decoded concatenated static assertion message | 6.7.12 | reject `fail 连接` | PASS |
| concatenated UTF16 nodiscard reason | 6.7.13.3 | warn `nodiscard call: take 值` | PASS |
| concatenated UTF32 deprecation reason | 6.7.13.5 | warn `is deprecated: use 替代` | PASS |
| alternate octal field width and precision | 7.23.6.1, 7.23.6.5 | run | PASS |
| wide formatted prefix on truncation | 7.31.2.3 | run | PASS |
| wide bounded output for oversized numbers | 7.31.2.3 | run | PASS |
| input lookahead leaves a pushback slot | 7.23.6.2, 7.23.7.10 | run | PASS |
| pushback stack growth EOF and seeking | 7.23.7.10, 7.23.9.4 | run | PASS |
| wide scan and stacked multibyte pushback | 7.31.2.2, 7.31.3.10, 7.23.9.4 | run | PASS |
| exact split preserves exceptions | 7.12.6.18, 7.6 | run | PASS |
| rounding infinity and quiet NaN | 7.12.9 | run | PASS |
| nearbyint preserves prior exceptions in every mode | 7.12.9.3, 7.6 | run | PASS |
| neighbor underflow and overflow flags | 7.12.11.3, 7.12.11.4 | run | PASS |
| nextup and nextdown leave range flags alone | 7.12.11.5, 7.12.11.6 | run | PASS |
| exponent pole and invalid exceptions | 7.12.6 | run | PASS |
| remainder exact zero sign under downward rounding | 7.12.10 | run | PASS |
| quotient reduction and subnormal ties | 7.12.10 | run | PASS |
| domain exception for infinite remainder | 7.12.10.2 | run | PASS |
| minimum and maximum opposite zeros | 7.12.12 | run | PASS |
| quiet unordered comparison macros | 7.12.17 | run | PASS |
| exponential range reduction last bit | 7.12.6.1 | run | PASS |
| exponential base ten small differences | 7.12.6.3 | run | PASS |
| exponent directed underflow | 7.12.6.4 | run | PASS |
| exponential saturation from above | 7.12.6.5 | run | PASS |
| logarithm domain and pole | 7.12.6.11 | run | PASS |
| logarithm of exact powers | 7.12.6.15 | run | PASS |
| logarithm correction near unity | 7.12.6.16 | run | PASS |
| tiny float logarithm flags | 7.12.6.14 | run | PASS |
| compound with full width multiplier | 7.12.7.2 | run | PASS |
| odd negative principal root rounding | 7.12.7.8 | run | PASS |
| exact integral principal roots | 7.12.7.8 | run | PASS |
| cube root directed rounding | 7.12.7.1 | run | PASS |
| reciprocal square root single rounding | 7.12.7.9 | run | PASS |
| hypotenuse avoids intermediate overflow | 7.12.7.4 | run | PASS |
| hypotenuse separated operands | 7.12.7.4 | run | PASS |
| sine large binary argument reduction | 7.12.4.6 | run | PASS |
| cosine final rounding | 7.12.4.5 | run | PASS |
| tangent quadrants and poles | 7.12.4.7 | run | PASS |
| sine of pi near a large integer | 7.12.4.13 | run | PASS |
| cosine of pi near a half integer | 7.12.4.12 | run | PASS |
| exact tangent of pi quadrants | 7.12.4.14 | run | PASS |
| tangent of pi alternating singularities | 7.12.4.14 | run | PASS |
| inverse cosine near endpoints | 7.12.4.1 | run | PASS |
| inverse sine directed tiny arguments | 7.12.4.2 | run | PASS |
| inverse tangent branch cut and tiny ratio | 7.12.4.4 | run | PASS |
| float inverse tangent underflow correction | 7.12.4.4 | run | PASS |
| inverse angle exact fractions of pi | 7.12.4.11 | run | PASS |
| inverse angles just below a quarter turn | 7.12.4.10 | run | PASS |
| register arguments with a spilled prefix | 6.5.3.3 | run | PASS |
| leaf narrow assignment and narrowing use | 6.3.1.3 | run | PASS |
| function pointers preserve promoted locals | 6.5.3.3 | run | PASS |
| large frame and dynamic arrays | 6.7.7.3 | run | PASS |
| volatile and nonvolatile compound assignments | 6.5.17.3 | run | PASS |
| large frame live across nonlocal return | 7.13.2.1 | run | PASS |
| narrow read after same size cast | 6.3.1.3 | run | PASS |
| inverse hyperbolic endpoints | 7.12.5.1+7.12.5.2+7.12.5.3 | run | PASS |
| hyperbolic directed rounding | 7.12.5.4+7.12.5.5+7.12.5.6 | run | PASS |
| error function series and tails | 7.12.8.1 | run | PASS |
| complementary error function subnormal | 7.12.8.2 | run | PASS |
| log gamma near both positive zeros | 7.12.8.3 | run | PASS |
| gamma recurrence reflection and scaling | 7.12.8.4 | run | PASS |
| gamma pole and domain exceptions | 7.12.8.3+7.12.8.4 | run | PASS |
| same size signed conversions survive inlining | 6.3.1.3 | run | PASS |
| negative right operand across atomic load | 7.17.7.2+6.5.10 | run | PASS |
| mixed direct calls with spilled arguments | 6.5.3.3 | run | PASS |
| nested argument order and indirect callbacks | 6.5.3.3 | run | PASS |
| signed power of two division remainders | 6.5.6 | run | PASS |
| preserve assigned negative value on widening | 6.5.17+6.3.1.3 | run | PASS |
| postfix result survives local update and store | 6.5.3.5 | run | PASS |
| index scaling and signed byte fields | 6.5.3.2+6.5.3.4 | run | PASS |
| temporary address across conditional call | 6.5.16+6.5.3.3 | run | PASS |
| rotated for loop reevaluates side effects | 6.8.6.4+6.8.7.3 | run | PASS |
| zero trip and nested loop back edges | 6.8.6.2+6.8.6.4 | run | PASS |
| goto enters loop past its first condition | 6.8.7.2+6.8.6.4 | run | PASS |
| conditional branch with unordered operands | 6.8.6.3+6.5.9 | run | PASS |
| switch values live across fallthrough and continue | 6.8.5.3+6.8.7.3 | run | PASS |
| conditional minimum reuses unsigned and signed operands | 6.5.16 | run | PASS |
| nonselected expression has no volatile access or call | 6.5.16+6.7.4 | run | PASS |
| local aliases survive store elimination | 6.5.17+6.5.4.3 | run | PASS |
| assignment side effects survive dead destinations | 6.5.17 | run | PASS |
| variable reuse excludes live input copies | 6.8.3+6.5.17 | run | PASS |
| scratch space beyond one liveness word | 6.8.3 | run | PASS |
| byte alias preserves other bytes of integer | 6.5.1+6.3.2.3 | run | PASS |
| mixed width stores to promoted local | 6.5.1+6.3.2.3 | run | PASS |
| register destination preserves old operands | 6.5.17+6.5.3.3 | run | PASS |
| unaligned byte loads preserve order and bounds | 6.5.3.2+6.5.8 | run | PASS |
| byte writes preserve sentinel values | 6.5.17+6.5.8 | run | PASS |
| byte writes observe modified source | 6.5.1+6.5.17 | run | PASS |
| truncating cast within byte reconstruction | 6.3.1.3+6.5.8 | run | PASS |
| adjacent bytes with distinct address computations | 6.5.3.3+6.5.8 | run | PASS |
| unsigned long round trip from unaligned bytes | 6.5.8+6.5.17 | run | PASS |
| fill preserves loop end on a short suffix | 6.8.6.4+6.5.17 | run | PASS |
| byte comparison with changing range and stride | 6.5.10+6.8.6.4 | run | PASS |
| loop bound aliases running count | 6.8.6.4 | run | PASS |
| promoted byte comparison keeps constants | 6.5.10+6.3.1.1 | run | PASS |
| reduction includes dynamic partial blocks | 6.5.10+6.8.6.4 | run | PASS |
| signed power of two division truncates toward zero | 6.5.6 | run | PASS |
| large unsigned power of two divisors | 6.5.6 | run | PASS |
| signed byte indexed loads with negative displacement | 6.5.3.2+6.5.7 | run | PASS |
| scaled address keeps unsigned intermediate wrapping | 6.2.5+6.5.7 | run | PASS |
| non power of two stride in structure arrays | 6.5.3.2+6.5.3.4 | run | PASS |
| discarded store preserves field alignment and neighbors | 6.5.3.4+6.5.17 | run | PASS |
| assigned expression forwarded after narrowing | 6.3.1.3+6.5.17 | run | PASS |
| indirect field write keeps evaluated address | 6.5.3.4+6.5.17 | run | PASS |
| inlining retains the byte view of an argument | 6.3.2.3+6.5.3.3 | run | PASS |
| inlining retains signed access to parameter bytes | 6.3.2.3+6.5.1 | run | PASS |
| repeated uses and unused function arguments | 6.5.3.3 | run | PASS |
| arguments keep original values across pointer stores | 6.5.3.3+6.5.17 | run | PASS |
| inline exits in nested conditional expressions | 6.5.16+6.8.7.5 | run | PASS |
| argument capture preserves pointer evaluation | 6.5.3.3+6.5.17 | run | PASS |
| used chained assignments yield converted values | 6.5.17+6.3.1.3 | run | PASS |
| used scalar assignment keeps old outer operand | 6.5.17+6.8.7.5 | run | PASS |
| unsigned switch holes use the original default | 6.8.5.3 | run | PASS |
| signed field comparisons preserve promotions | 6.3.1.1+6.5.9 | run | PASS |
| loaded fields are read at their declared width | 6.5.7+6.5.9 | run | PASS |
| unsigned division above immediate width | 6.5.6 | run | PASS |
| mutable copy expires after a source write | 6.5.17+6.8.5.2 | run | PASS |
| forwarded narrow values keep their original sign | 6.3.1.1+6.5.17 | run | PASS |
| call operands survive nested direct and indirect calls | 6.5.3.3+6.5.7 | run | PASS |
| live ranges across calls on switch and loop edges | 6.5.3.3+6.8.5.3+6.8.6.4 | run | PASS |
| signed comparison after a narrow operation | 6.3.1.3+6.5.9 | run | PASS |
| assignment expression with a masked long | 6.5.11+6.5.17 | run | PASS |
| constant quotient and remainder with both signs | 6.5.6+6.3.1.3 | run | PASS |
| multiply and shift operands with distinct widths | 6.5.6+6.5.7+6.5.8 | run | PASS |
| fixed trip counts and externally visible induction values | 6.8.6.4+6.8.7.2 | run | PASS |
| aligned locals and captured parameters | 6.5.3.3+6.7.6 | run | PASS |
| masked shifts and inverted comparisons | 6.5.8, 6.5.10 | run | PASS |
| postincrement typed pointer loads | 6.5.3.5 | run | PASS |
| aggregate assignment bounds and result address | 6.5.17.2 | run | PASS |
| callee saved locals across nested nonlocal return | 7.13.2.1 | run | PASS |
| mask tests respect width and polarity | 6.5.8, 6.5.11 | run | PASS |
| conditional store keeps calls and volatile reads ordered | 6.5.16 | run | PASS |
| conditional result with an addressable destination | 6.5.16, 6.5.17.2 | run | PASS |
| six independent inputs in a leaf function | 6.5.3.3 | run | PASS |
| tail arguments keep their original values | 6.5.3.3, 6.8.7.5 | run | PASS |
| recursive accesses to an enclosing frame | 6.2.4, 6.5.3.3 | run | PASS |
| scaling masked extractions across integer widths | 6.5.6, 6.5.8, 6.5.11 | run | PASS |
| high bits and branch tests after integer promotion | 6.5.8, 6.5.11 | run | PASS |
| an indexed argument can replace another parameter | 6.5.3.3, 6.5.17.2 | run | PASS |
| overlapping constant block transfers with live arguments | 7.26.2.1, 7.26.2.3, 7.26.6.1 | run | PASS |
| multiple paths assign a narrowed expression | 6.5.16, 6.5.17.2 | run | PASS |
| use arithmetic flags after wrapping unsigned operations | 6.5.7, 6.8.5.2 | run | PASS |
| comparison callback observes original array elements | 7.24.5, 7.24.5.2 | run | PASS |
| ordered and reverse arrays and uneven merge runs | 7.24.5.2 | run | PASS |
| a callback argument can be forwarded or modified | 6.5.3.3, 6.7.7.2 | run | PASS |
| three-way comparisons and unsigned subtraction | 6.5.9, 6.5.10 | run | PASS |
| passing a variable number of arguments through a pointer | 6.5.3.3, 7.16 | run | PASS |
| function pointer with a hidden result pointer | 6.5.3.3, 6.8.7.5 | run | PASS |
| narrow integer callback parameters keep their signs | 6.3.1.3, 6.5.3.3 | run | PASS |
| six-argument callbacks with nested argument evaluation | 6.5.3.3 | run | PASS |
| overlapping subarrays retain loop-carried updates | 6.5.3.2, 6.8.6.4 | run | PASS |
| signed array index at entry and after a short tail | 6.5.3.2, 6.8.6.4 | run | PASS |
| unsigned products and bitwise reductions with partial groups | 6.5.6, 6.5.12, 6.8.6.4 | run | PASS |
| narrow array elements convert after integer promotions | 6.3.1.1, 6.3.1.3, 6.8.6.4 | run | PASS |
| escaped bound can change through the destination | 6.5.17, 6.8.6.4 | run | PASS |
| floating product rounded before the next operator | 6.5.6, 6.5.7 | run | PASS |
| floating reduction preserves the sequence of additions | 6.5.7, 6.8.6.4 | run | PASS |
| nested calls keep the evaluated result of an earlier expansion | 6.5.3.3 | run | PASS |
| independent argument captures at multiple positions | 6.5.3.3 | run | PASS |
| captured values survive a write through a different parameter | 6.5.3.3, 6.5.17 | run | PASS |
| discarded compound field updates preserve widths | 6.5.17.3, 6.3.1.3 | run | PASS |
| evaluating a field update computes its address once | 6.5.17.3, 6.5.3.3 | run | PASS |
| branch comparison keeps order and signedness | 6.5.9, 6.3.1.3 | run | PASS |
| nested conditionals evaluate only the selected calls | 6.5.16, 6.5.17.2 | run | PASS |
| multiple dense signed switches with holes and fallthrough | 6.8.5.3, 6.7.13.6 | run | PASS |

955 / 955 matched expectations.
