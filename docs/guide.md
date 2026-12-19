# RustCC 编译与验证指南

[返回首页](../README.md) · [标准矩阵](standards.md) · [扩展标准支持](contributing.md)

RustCC 主线只实现最新正式发布的 ISO C 标准，当前目标为 C23（ISO/IEC 9899:2024）。当前开发版可以编译 Lua 5.1.5 和 5.5.1 的原始 C 文件并运行解释器，也可以编译 SQLite 3.55.0 并运行内存数据库。它可以在 macOS、Windows 和 Linux 上交叉编译，直接生成 x86-64 和 AArch64 的 macOS Mach-O、Windows PE 及 Linux 静态 ELF，还支持 RISC-V 64 位 Linux ELF。也可以在 [RustLinux 0.12](https://github.com/mohui666/RustLinux) 内编译和运行 x86-64 程序。

根目录的 Cargo 包没有第三方依赖。编译 C 时，预处理、词法分析、语法解析、类型检查、中间表示、优化、机器码编码、地址回填、程序入口、目标文件链接和可执行文件写出都在进程内完成。[标准库](../src/libc/runtime.c) 由 RustCC 自己编译，无需安装 C 编译器、汇编器、系统链接器或 C 库。

## 先试一段 C

安装 rustup 并准备 [指定工具链](../rust-toolchain.toml) 后，在 macOS 或 Linux 运行以下命令。第一次执行 `rustup show` 可能需要联网安装工具链。

```sh
rustup show
cargo build --locked --offline --release
target/release/rcc --run examples/hello.c
target/release/rcc --run examples/sort.c
target/release/rcc --emit-ir examples/sieve.c
```

在 Windows 的 PowerShell 中生成并运行本机程序，也可以分离编译和交叉编译。

```powershell
rustup show
cargo build --locked --offline --release
.\target\release\rcc.exe -O2 examples\hello.c -o target\hello.exe
.\target\hello.exe
.\target\release\rcc.exe -O2 -c examples\hello.c -o target\hello.obj
.\target\release\rcc.exe target\hello.obj -o target\linked.exe
.\target\linked.exe
.\target\release\rcc.exe --target x86_64-linux examples\hello.c -o target\hello-linux
```

[Windows 链接器](../src/compiler/native/pe.rs)生成 [PE32+ 和 COFF](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format)，默认可执行文件名为 `a.exe`。跨平台时可指定 `--target x86_64-windows` 或 `--target aarch64-windows`。[系统适配代码](../src/libc/windows.c)由 RustCC 编译，按需使用 KERNEL32 的文件、内存、时间、线程和进程接口。命令行参数、环境变量和文件路径在 UTF-8 与 UTF-16 之间转换。当前 Windows 目标沿用 RustCC 的 LP64 数据模型，`long` 为 64 位，`wchar_t` 为 32 位，与 MSVC 的数据布局不同。

`--run` 在宿主机解释执行 IR，支持 Apple Silicon 和 Windows。第一条示例输出 `Hello from RustCC! fib(20) = 6765`。生成机器码时可以清空工具搜索路径。

```sh
PATH=/nonexistent target/release/rcc --target linux examples/sieve.c -o target/sieve
PATH=/nonexistent target/release/rcc --target rustlinux examples/sieve.c -o target/sieve-rl
```

用 `rcc --list-targets` 列出可用组合，`--target 名称` 和 `--target=名称` 均可。`rcc --print-target` 显示当前目标。可用 `--target native` 显式要求本机目标。在 Apple Silicon 上默认生成 `aarch64-macos`，在 Intel Mac 上默认生成 `x86_64-macos`，在 Windows 上按编译器宿主架构默认生成 `x86_64-windows` 或 `aarch64-windows`，在 Linux 上默认生成同架构的 Linux 程序。目标别名 `linux` 在 AArch64 宿主选择 `aarch64-linux`，在 x86-64 宿主选择 `x86_64-linux`，在 RISC-V 64 位宿主选择 `riscv64-linux`。在其他主机交叉编译时可写全目标名。`rustlinux` 对应 `x86_64-rustlinux`。Linux 直接执行同架构的 `./target/sieve`。编译器会拒绝混用不同处理器或系统的目标文件。

在 Mac 上运行以下命令可验证本机编译。交叉编译可指定 `--target aarch64-macos` 或 `--target x86_64-macos`。

```sh
target/release/rcc -c examples/hello.c -o target/hello.o
target/release/rcc target/hello.o -o target/hello
codesign --verify --strict target/hello
./target/hello
```

[Mach-O 链接器](../src/compiler/native/mach.rs)生成位置无关的可执行文件，目标为 macOS 12 及以上。系统的 dyld 负责[绑定系统接口](https://github.com/apple-oss-distributions/dyld/blob/main/include/mach-o/fixup-chains.h)，包括文件访问、计时和线程创建。程序使用 RustCC 自己的 C 标准库。链接时由 RustCC 写入 [SHA-256 代码页摘要与本机签名](https://developer.apple.com/documentation/technotes/tn3126-inside-code-signing-hashes)。`codesign` 仅用于验证。该签名不含开发者身份证书。两种处理器共享文件写出、符号和签名逻辑，分别使用 [x86-64 的相对重定位](https://github.com/apple-oss-distributions/xnu/blob/main/EXTERNAL_HEADERS/mach-o/x86_64/reloc.h)和 ARM64 的分支、页地址及页内偏移重定位。

[目标配置](../src/target.rs)决定预处理宏和机器码。Windows 定义 `_WIN32` 和 `_WIN64`，按处理器定义 `_M_X64` 或 `_M_ARM64`，Linux 定义 `__linux__`，RustLinux 定义 `__rustlinux__`。处理器宏分别是 `__x86_64__`、`__aarch64__` 和 `__riscv`。[AArch64 后端](../src/compiler/native/aarch64.rs)使用 16 字节对齐的栈，普通表达式的栈顶最多 12 项保留在寄存器中，在控制流汇合处写回。循环优化在 x86-64 与 AArch64 上共用[识别规则](../src/compiler/native/patterns.rs)。[NEON 指令](../src/compiler/native/aarch64/loops.rs)批量处理整数数组乘加与字节计数。[字节操作](../src/compiler/native/aarch64/memory.rs)对齐写入地址，预存重叠边界。长度不足 32 字节的复制先读取首尾两块，1 到 3 字节时单独处理。至多 128 字节的定长结构体复制会先读完源数据。`strlen` 在首个向量中排除起点前的字节，再按对齐的 64 字节块查找零字符，读取不会跨入终止符所在页的下一页。原子更新使用独占访问。Linux 的 ARM64 ELF 段在文件偏移与虚拟地址上按 64 KiB 保持同余，重定位包含 `CALL26` 和 `ADRP/ADD` 地址对，见 [Arm ELF 规范](https://github.com/ARM-software/abi-aa/blob/main/aaelf64/aaelf64.rst)。

[RISC-V 后端](../src/compiler/native/riscv64.rs)使用 RV64IMAFD 指令，与 AArch64 共享[表达式寄存器分配和控制流处理](../src/compiler/native/stack.rs)。RISC-V 保留十个表达式寄存器，使用 Linux 系统调用与硬件浮点环境，采用原子指令和带掩码的保留加载与条件存储更新窄整数。函数调用与地址计算使用 [RISC-V ELF 重定位](https://riscv-non-isa.github.io/riscv-elf-psabi-doc/)，低位重定位引用对应高位指令的局部标签。CI 在 QEMU 用户态模拟环境中执行 RISC-V 版编译器、标准用例和生成的程序。

三个后端都能直接从参数寄存器运行字节操作。x86-64 和 AArch64 的短 `memcmp` 先比较首尾两段，相交的字节只按地址顺序取第一次差异。RISC-V 的[内存操作](../src/compiler/native/riscv64/memory.rs)对齐后按机器字比较、查找和移动。两端无法同时对齐时，按字节分组处理。重叠移动根据源、目标地址决定方向。

默认使用 `-O2`，优先优化生成程序的运行速度。`-O0` 保留原始 IR，`-O1` 启用常量折叠和局部加载优化。`-O2` 还会内联部分标量函数，简化分支，合并不同时存活的局部存储。`-c` 和 `-S` 也会在单个翻译单元内执行这些优化。完整源程序联合编译时，编译器还能传播所有直接调用共同传入的常量，并为满足纯函数约束的分支递归复用结果。对迭代次数已知、只更新一个无符号局部量的移位和异或循环，编译器可[组合各轮的位变换](../src/compiler/ir/linear.rs)，生成与输入位宽相同次数的短循环。当所有调用点的函数指针实参相同，编译器可以将回调改为直接调用，进一步内联小函数，合并基于同一对整数的比较。函数被取址或参数可能被改写时，停用对应的实参传播。`-fsyntax-only` 允许缺少入口和外部函数定义。

[后端](../src/compiler/native/stack.rs)可用表达式寄存器传递固定参数。AArch64 和 RISC-V 最多传六个，x86-64 最多传五个。完整程序联合编译时，如果同样参数数量的潜在回调目标都支持寄存器传参，通过固定原型的函数指针调用也可使用该约定。程序和线程入口、变参函数及结构体返回仍采用栈约定。分离编译时，仅允许文件内部未取址的直接调用使用寄存器传参。栈传参时，固定参数可直接使用调用方预留的空间。

在没有局部地址逃逸、变参、动态栈分配及非局部跳转等限制时，[控制流优化](../src/compiler/native/control.rs)会将直接尾递归改写为循环。重新赋值前先求出所有实参，允许交换参数的位置。通过寄存器传参的尾调用还可以直接复用返回地址，支持文件内部函数之间的互递归。x86-64 对能继续尾调用的函数采用这项优化。

x86-64 和 AArch64 根据[局部变量活跃性](../src/compiler/native/slots.rs)分配寄存器。对调用后仍要读取的值，后端会估算访问收益和跨调用的保存成本，同时选择临时和被调用方保存的寄存器。基本块内连续调用可共用未被改写的栈副本，推迟恢复尚未读取的值。对已知长度的短块复制、移动与清零，编译器根据运行库函数体选择定长指令。移动时先读完源范围，再写入目标。x86-64 可在寄存器中计算变长移位、除法和余数。AArch64 对单比特判断优先使用位测试分支，分支超出可达距离时重新生成该函数的长分支。

[数组循环向量化](../src/compiler/native/lanes.rs)支持运行时给定的起点和长度。对步长为一、每轮写一个元素的循环，编译器分析下标、内存依赖和局部变量的地址是否外泄。x86-64 根据处理器及操作系统支持选择 AVX2 或 SSE2，AArch64 使用 NEON。目标地址与源地址之间的距离可能导致跨元素依赖时按原顺序执行。完整向量之后的元素由原循环处理。整数求和、点积和按位归约可使用多个累加器，浮点归约保持原来的计算顺序。

在机器码阶段，连续字节填充可使用 `rep stosb`，计数循环可使用 SSE2 分组累加并单独处理尾部。Linux 将只读可执行段和可写数据段映射到不同的虚拟页，文件中省去整页填充。对于格式能静态确定、只含简单整数和窄字符转换的 `printf` 调用，联合编译时只链接相应的精简实现。函数指针、动态格式和分离链接保留通用实现。RustLinux 客体编译器使用可拆分、合并相邻空闲块并原地调整大小的内存池。

## 主线标准

查看[实现定义行为和区域设置](implementation.md)可按标准附录 J.3 与 J.4 逐项核对字符集、对象布局、数值表示、文件和时间等选择。

```sh
rcc=target/release/rcc
"$rcc" --list-features
"$rcc" -std=c23 --run tests/current.c
```

宿主、客体和库 API 使用同一套规则。省略 `-std` 与 `-std=c23` 等价，`__STDC_VERSION__` 为 `202311L`。`-pedantic-errors` 可保留在构建命令里。旧标准、草案别名与 GNU 模式均被拒绝。`--list-features` 列出条款、测试预期与用例名，实际结果见[标准矩阵](standards.md)。

[C89 历史 Release](https://github.com/mohui666/RustCC/releases/tag/c89) 和 Git 标签 `c89` 均指向 [3395955](https://github.com/mohui666/RustCC/commit/3395955890033e58e131869a1ee5e19d7a81be0b)。可用 `git show c89:README.md` 阅读当时的文档。后续正式版本直接更新主线规则，保留符合新标准的原有功能。标准变更可查阅 [WG14 公开工作文档](https://www.open-std.org/jtc1/sc22/wg14/www/docs/)，编写用例时注明所核对的版本。

[翻译容量测试](../tests/independent/translation.rs)在同一程序内验证 C23 第 5.2.5.2 节的各项要求。普通代码块、成组括号、声明符、宏替换、包含文件和预处理条件表达式用显式栈处理，容量随输入增长。每个头文件独立保存条件和行号，`#line` 不改变相对路径的搜索目录。在相同宏定义状态下再次进入同一文件会报告包含循环。剩余递归语法在宿主栈空间不足时申请独立栈段，RustLinux 客体使用进程提供的栈并预留错误处理空间。

对象、成员、数组和多级指针逐层记录 `const`、`volatile` 和 `restrict`。`typeof_unqual` 去除外层限定，指针转换检查指向对象的限定符。通过 `volatile` 左值访问的读写在 IR 中有专门标记，局部变量提升和循环合并必须保留这些访问。

对象和结构体成员的 `alignas` 支持从 1 到 4096 的二次幂，指定 0 忽略该要求。局部对象在为其保留的栈区内对齐。静态对象的对齐要求写入目标文件，链接器分别对齐各单元的已初始化区和零初始化区。[静态布局](../src/compiler/ir/data.rs)把密集的数值常量直接写入可修改的数据段，未指定的元素保持为零。稀疏大数组只保留非零初值所需的操作。可寻址静态区和单个栈帧受有符号 32 位位移范围限制，大数组在可执行文件内只占用必要的初始化数据和代码空间。

[`auto` 对象和未知长度数组](../src/compiler/parser/init.rs)只解析一次初始化式，确定类型或最大元素下标后再分配空间。推导出的对象使用普通声明的链接、对齐和线程存储规则。复合字面量支持推导数组长度、扩展对齐、静态和线程存储期。`register` 对象及其子对象不能取地址。

[常量表达式](../src/compiler/parser/constant.rs)用于检查静态和线程存储期对象的初值。对象和函数的地址、未取值的短路分支、`constexpr` 聚合对象都按表达式的实际求值路径处理。块作用域的常量可以初始化静态结构体和联合体，联合体的常量访问只允许已初始化的成员。嵌套初始化列表从最近一层花括号解析指示符，后续项从指定子对象的下一项继续。

变长数组的长度在声明时计算，类型别名复用已计算的长度。支持多维变长数组、函数形参里的动态行宽和空初始化。离开作用域会回收动态栈空间，非法跨过变长声明的跳转会收到诊断。位域可使用 `bool` 和位精确整数类型，`offsetof` 可定位嵌套成员和数组元素。

位精确整数 `_BitInt(N)` 的有符号宽度从 2 位开始，无符号宽度从 1 位开始。`<limits.h>` 中 `BITINT_MAXWIDTH` 为 `INT_MAX`。类型按需建立。超过 64 位时，每个值占用能容纳它的最少数量的 64 位字，按 8 字节对齐。[常量求值器](../src/compiler/parser/integer.rs)支持 `wb` 和 `uwb` 后缀。未被程序引用的常量不写入文件。[运行库](../src/libc/wide.c)按 32 位拆分乘除法，支持转换、位域、`<stdbit.h>`、原子更新和跨翻译单元传值。宽度上限指可表示的类型。实际可用的对象和中间值还受内存、栈及地址位移范围约束。

[文件作用域对象](../src/compiler/parser/objects.rs)的多次声明共用存储位置。若后续定义补全类型或提高对齐，已生成的引用随对象一起调整。翻译单元结束时仍没有确定长度的外部暂定数组按一个元素完成定义。块内的 `extern` 继承可见的内部链接。

[枚举类型](../src/compiler/parser/enumeration.rs)保持各自的标识，参与运算时使用兼容的整数类型。未指定底层类型时，非负范围选用可容纳全部值的 `unsigned int` 或 `unsigned long`，含负值时使用 `int` 或 `long`。同一作用域内重新定义标签会检查成员名、类型、位宽、对齐和顺序。跨翻译单元比较递归类型时会沿指针核对成员，允许联合体的成员顺序不同。`switch` 按转换后的值选择分派方式。稠密的整数取值使用跳转表，只有在证明表覆盖了表达式全部可能取值时才省略越界检查。直接生成固定地址的 x86-64 Linux、RustLinux 可执行文件时，分支压缩完成后填入对齐的绝对地址。其他目标和分离编译保留相对偏移。稀疏取值采用二分或顺序比较。

单精度值在解释器和机器码中直接以 32 位浮点位型传递，定参调用、原子交换和符号操作保留 NaN 载荷。可变参数调用按语言规则将 `float` 提升为 `double`。浮点常量按目标精度直接舍入。栈调用约定更新后，旧目标文件需从源码重新编译。

[标准属性](../src/compiler/parser/attributes.rs)按声明位置检查参数和适用对象。丢弃 `[[nodiscard]]` 结果、使用 `[[deprecated]]` 实体或存在可返回路径的 `[[noreturn]]` 定义会产生警告。显式转换到 `void` 表示有意忽略返回值。`[[fallthrough]]` 后必须在当前循环的同一次迭代中到达同一 `switch` 的 `case` 或 `default`。函数类型上的 `[[unsequenced]]` 和 `[[reproducible]]` 会随可见声明合成，保留到直接调用和函数指针调用的中间代码。优化器能复用相邻两次相同调用的结果。当前限固定参数、整数参数与整数返回值，实参只含相同常量或局部读取。保留首次调用以及带副作用的实参求值。

[内存分配器](../src/libc/runtime.c)按大小管理空闲块，合并相邻空闲区域，尽量原地调整 `realloc` 大小。`malloc` 提供 16 字节对齐，`aligned_alloc` 接受最大 1 GiB 的二次幂对齐值，实际分配还受平台内存限制。Linux 使用匿名映射扩充内存池，解释器把独立映射与主栈分开管理，释放映射会归还内存。[解释器文件系统](../src/compiler/vm/file.rs)按被写入的页分配空间，删除或改名不影响已有打开的文件。RustLinux 中的编译器和 C 程序都通过 `brk` 使用镜像末端到用户栈保护页之间的剩余空间，由内核按需分配物理页。零字节申请按最小块处理。

默认 `C` 环境使用单字节 ASCII。调用 `setlocale(LC_CTYPE, "C.UTF-8")` 选择 UTF-8，`MB_CUR_MAX` 随之变为 4。可重启转换支持分段输入和 UTF-8、UTF-16 的多单元输出，未指定的转换状态按函数和线程隔离。宽字符流在确定方向时保存编码。宽字符分类和大小写转换采用 [Unicode 字符数据库](https://www.unicode.org/reports/tr44/)的派生属性与简单映射。

标准库提供浮点邻值、舍入方向转换、余数及商、NaN 载荷、全序比较和融合乘加。软件融合乘加将两个二进制有效数的乘积与加数对齐到同一个整数范围，再根据目标精度和舍入模式生成结果。独立测试用宿主的融合运算逐位核对有限值样本。

[`_Complex`](../src/compiler/parser/complex.rs) 支持三种浮点分量类型、常量求值、算术转换、函数参数和返回值。[`<complex.h>`](../src/libc/include/complex.h) 和 `<tgmath.h>` 共用复数数学函数。复数除法先按大小调整指数，避免直接对大分母的两个分量求平方。三角函数对大参数采用 [Payne–Hanek 化简](https://perso.ens-lyon.fr/jean-michel.muller/RangeReductionIEEETC.pdf)，构建时用 Machin 公式计算 1,280 位的 `2/π`。独立测试对二进制双精度的每种有限指数编码各取一个样本，核对正弦、余弦和正切的结果。

### 文件流与退出处理

文件流支持全缓冲、行缓冲和无缓冲。`setvbuf` 可使用调用者提供的数组，或按指定大小申请缓冲区。标准输入和标准输出检测到终端时使用行缓冲，重定向时使用全缓冲，标准错误初始无缓冲。读入和写出、窄字符和宽字符操作共用同一个文件位置和可重入的流锁。`fflush(NULL)` 刷新所有待写数据。`freopen(NULL, mode, f)` 在文件路径可用时重新打开文件。

[`scanf` 系列](../src/libc/scan.c)按需读取，数字的字段宽度由格式和实际输入决定。整数直接累积，浮点数在一次扫描中识别前缀、小数点和指数，短输入保存在栈上，长输入按需扩容。若读到未完成的指数或进制前缀，转换失败，后续不匹配的字符留在流中。窄字符与宽字符入口分别按字节和宽字符计算 `%n` 的值。每个流内置两个回推位置，预读后仍可调用 `ungetc` 或 `ungetwc`。额外回推按需扩容，先读出最后压入的字符。宽字符按流的实际编码字节数计算文件位置。

正常返回或调用 `exit` 时按注册的逆序执行回调，再刷新输出并清理临时文件。`quick_exit` 只执行快速退出回调，`_Exit` 直接退出。两条路径均不主动刷新输出。两类回调表均可按需增长。

若整程序只通过 `printf` 输出，且没有其他可观察或修改流状态的操作，编译器可只保留标准输出缓冲区。对所有调用共用的简单字面格式，编译器在[编译期解析格式](../src/compiler/library/printf.rs)，生成静态的转换和输出步骤。通用路径处理动态格式、函数指针与分离编译。

## 分开编译和链接

```sh
rcc=target/release/rcc
"$rcc" -O2 --run tests/runtime.c
"$rcc" -E -I. -DLEVEL=2 examples/hello.c -o target/hello.i
"$rcc" -c examples/hello.c -o target/hello.o
"$rcc" target/hello.o -o target/hello
```

`-c` 按目标生成 COFF、Mach-O 或 ELF64 可重定位目标文件，包含机器码、数据、符号表、PC 相对重定位和 RustCC ABI 标记。可将多个 `.o`、`.obj` 与 `.c` 一起传给 `rcc`，各步骤应选择相同的 `--target`。`-S` 输出带标签、字节和重定位表达式的汇编清单。`--run` 接受多个源文件，程序参数放在 `--` 后面。解释器使用内存文件系统，读取宿主标准输入和环境变量。C 程序显式调用 `system` 时会执行宿主 shell，仅运行可信输入。

## 在 RustLinux 里编译

```sh
./scripts/guest
```

脚本将同一套编译核心构建为`/bin/rcc`，把示例源码放到独立的临时根盘。出现 `rl:/ $` 后逐行输入

```sh
cd /home
rcc current.c -o sample
./sample
cat sieve.c
rcc sieve.c -o sieve
./sieve
rcc sort.c -o sort
./sort
rcc error.c -o bad
shutdown
```

素数筛应输出 `Primes below 1000: count=168 sum=76127`，排序应输出 `0 1 2 3 4 5 6 7`。错误样例会标出第 2 行第 12 列的未声明变量。客体编译器使用新文件名写入，拒绝覆盖已有文件。退出时丢弃这次的根盘更改。

脚本优先使用同级 RustLinux 仓库的固定提交，否则从 GitHub 获取对应源码。构建 RustLinux 内核及其引导代码需要 Git、Bash、Clang、LLD 和 llvm-objcopy，启动需要 QEMU。构建 RustCC 本身使用 rustc 和 Rust 工具链的链接器。这些工具不参与 `rcc` 将 C 翻译成 ELF 的过程。

## 实现与验证

[预处理器](../src/compiler/pp.rs)处理宏展开、条件指令和资源嵌入。条件表达式按 `intmax_t` 和 `uintmax_t` 的宽度运算。源文件使用 UTF-8，标识符采用 [Unicode XID 属性](https://www.unicode.org/reports/tr31/)并检查 [NFC](https://www.unicode.org/reports/tr15/)。普通字符常量中的单字节按有符号 `char` 转换为 `int`，多字节取最后四个字节并从高位到低位排列。`u8`、`u` 和 `U` 字符常量必须分别能用一个目标编码单元表示。[解析器](../src/compiler/parser.rs)生成类型化的栈式 IR，解释器和各原生后端共用这一表示。[优化器](../src/compiler/ir.rs)处理常量折叠、短路表达式的跳转合并、立即数运算、局部加载、不可达基本块消除和部分定长循环。对适用的整数数组运算，后端会把局部变量放入寄存器并生成向量指令。x86-64 后端依据处理器指令集和操作系统启用的寄存器状态选择 SSE2、SSE4.1、AVX2 或 AVX-512，RustLinux 使用 SSE2。[字节操作](../src/compiler/native/bytes.rs)在支持 AVX-512F 和 AVX-512BW 时以 256 字节为一组复制和填充，以 128 字节为一组比较和查找。重叠复制先保留两端的原始数据，再沿安全方向写入。搜索定位第一处匹配或差异，末块重叠时只读取给定范围内的字节。单次引用的内存操作封装可在 `-O2` 下内联。AArch64 和 RISC-V 将内存操作的实参直接从表达式寄存器传递。AArch64 将循环内反复访问且地址不外泄的局部变量、全局对象地址分配给 X24 到 X28，函数调用和非局部跳转都保留这些寄存器。[原生回归用例](../tests/byte_vectors.c)检查不同长度、对齐、重叠和页边界。[后端](../src/compiler/native.rs)直接写机器码与目标格式，直接选用栈帧内存操作数与带偏移的寻址方式，合并比较和分支，压缩近距离跳转。整程序编译会沿启动代码、主函数、终结函数和取址引用保留可达函数。未初始化的静态数据使用零填充空间。

[`<stdatomic.h>`](../src/libc/include/stdatomic.h) 和 `_Atomic` 共用同一套[原子操作](../src/compiler/parser/atomic.rs)。目标机上自然对齐的标量操作无锁。复合赋值采用原子加法或比较交换重试，操作数只求值一次。结构体使用整个可执行文件共享的锁。当前各内存序统一加强为顺序一致，弱比较交换采用强比较交换实现。

[`<threads.h>`](../src/libc/include/threads.h) 提供线程、互斥锁、条件变量、一次初始化和线程专属存储。Linux 通过 [`clone`](https://man7.org/linux/man-pages/man2/clone.2.html) 创建共享地址空间的内核线程，通过 futex 等待其退出。macOS 通过 pthread、Windows 通过 CreateThread 创建原生线程。RustLinux 与解释器使用独立的线程栈协作调度，在等待、主动让出和用户循环回跳时切换。[`thread_local`](../src/compiler/native/threads.rs) 为每个新线程分配一个对齐的存储块，从不可变的初始值复制各对象，`errno`、线程专属数据和浮点环境彼此隔离。线程记录、专属键表和条件变量的等待队列随实际使用量增长。退出时最多执行四轮析构。Linux 按需映射 512 KiB 工作线程栈，RustLinux 和解释器分配 24 KiB。创建线程仍取决于系统资源，跨单元的线程变量需要重新编译为同一 ABI 的目标文件。

预处理器保留 `#pragma STDC FENV_ACCESS`、`#pragma STDC FENV_ROUND` 以及对应的 `_Pragma`。默认按动态环境舍入，默认访问状态为关闭。读取异常标志或切换动态方向的代码应先打开 `FENV_ACCESS`。静态方向作用于当前翻译单元或复合语句中的浮点字面量、算术、转换和标准指定的直接库调用。离开嵌套块会恢复外层方向。通过函数指针调用、给函数名加括号或取消宏定义后调用，使用动态方向。解释器用整数运算模拟 binary32、binary64 的基本运算和异常标志，机器码直接操作目标浮点环境。

[标准库导出表](../src/libc/exports.tsv)按头文件划分作用域。[构建脚本](../scripts/build.rs)生成函数依赖表、位操作函数和泛型数学分派。编译时只选取源文件提到的函数及其传递依赖。RustLinux 客体编译器的代码、只读数据和堆共用 2 MiB 的进程空间。[打包脚本](../scripts/pack.rs)按字节对压缩内嵌运行库，在构建时逐段核对原文，编译时只展开正在解析的声明或函数体。客体还会用[分页字典](../src/compiler/parser/storage.rs)暂存已解析的库函数指令。前 224 种指令各占一个索引字节，后续页增加一个页号字节，字典装满后保留原指令。释放类型和内建符号表后，按原序还原各函数。常量折叠和内联复用指令缓冲区，减少大块连续内存的需求。桌面宿主直接借用未压缩的源码切片。

[初等函数](../src/libc/elementary.c)用两个双精度数保留主值与修正值。指数和对数先缩小自变量范围，最后按调用者的舍入方向合并并缩放，次正规数使用单独的舍入路径。[常量表生成器](../scripts/math_tables.rs)用整数定点运算生成计算所需的表，不调用宿主数学库。

```sh
cargo test --offline --locked
./scripts/certify
./scripts/libc-test
./scripts/libc-test --math
./scripts/mpfr-test 1024
./scripts/sqlite-test
./scripts/guest-test --sqlite
./scripts/benchmark --sqlite --lua
```

完整验证包括 Linux 原生测试和 QEMU 中的 x86-64 RustLinux。首次需联网获取锁定的 [c-testsuite](https://github.com/c-testsuite/c-testsuite/tree/5c7275656d751de0e68b2d340a95b5681858ed07)、[Lua 源码包](https://www.lua.org/ftp/)、[SQLite 合并源码](https://www.sqlite.org/download.html)、[Unicode 字符数据库](https://www.unicode.org/Public/18.0.0/ucd/)和 RustLinux，并准备上述内核工具、unzip（Windows 用系统 tar.exe）和 expect。在 macOS 上使用 `./scripts/certify --local` 生成仅含宿主与 RustLinux 的部分报告。有可通过 SSH 登录的 Linux 时，按远端处理器运行 `rustup target add x86_64-unknown-linux-musl`、`rustup target add aarch64-unknown-linux-musl` 或 `rustup target add riscv64gc-unknown-linux-musl`，再执行 `./scripts/certify --linux 主机别名`。远端需要 Bash、tar、GNU coreutils 和 sha256sum 或 shasum。测试文件置于独立临时目录，结束时清理。

宿主测试按可用处理器数量并行检查标准矩阵，每个工作线程使用独立的临时目录。设置 `RUSTCC_TEST_JOBS=1` 可串行复现，生成的报告始终按用例清单排列。

每次验证都会在 `target/certification/` 创建独立目录。查看 `status.tsv` 的最终 `result` 字段。只有全部步骤成功且源码哈希保持一致才会得到 `PASS`。该结果仅涵盖项目内的用例，不代表 ISO 全标准认证。

| 检查 | 判定方法 |
| --- | --- |
| [语言和标准库](standards.md) | 正例核对各优化级别的退出码与输出，反例核对指定诊断。RustLinux 在系统内逐条编译。 |
| [独立编译](../tests/independent.rs) | 在禁止查找外部工具的环境中执行编译、链接、目标格式、输出保护及运行结果检查。Linux、macOS 和 Windows 下用[标量测试](../tests/utf8.c)遍历所有 Unicode 标量值并与 Rust 编码结果校验。 |
| [Unicode](../scripts/unicode-test) | 核对官方数据哈希，复现 XID 和规范化属性表，检查标准测试集每组的五个序列。 |
| [标准库外部测试](../scripts/libc-test) | 按提交固定 [libc-test](https://repo.or.cz/libc-test.git) 的 21 个功能程序，使用 RustCC 编译原始测试文件和测试辅助代码。单独提供日志、`size_t`、编码查询和圆周率常量，避免依赖 POSIX 的测试设施。 |
| [上游语料](../scripts/c-testsuite) | 对所有单文件输入执行程序并逐字节比较输出，或核对指定的约束诊断。 |
| [Lua](../scripts/lua-test) | 运行原始源码构建的解释器，在 Linux、macOS 和 Windows 上联合编译（Windows 选择 Lua 的 `LUA_ANSI` 配置），在 RustLinux 上运行逐文件编译并链接的 Lua 5.1.5。 |
| [SQLite](../scripts/sqlite-test) | 原版合并源码用 `-O0` 联合编译、`-O2` 分离编译及链接。使用单线程 `SQLITE_OS_OTHER` 与[测试 VFS](../tests/sqlite.c)验证 4096 行内存数据库的查询、回滚、JSON 与完整性。RustLinux 在独立根盘副本上运行。此配置不覆盖磁盘数据库和动态扩展。 |

数学检查由 `./scripts/certify` 调用。也可以运行 `./scripts/libc-test --math`，逐个编译和执行 168 个程序。保留上游各项判定阈值，记录退出状态、异常标志差异和以末位单位衡量的数值差异。输出位于 `target/libc-math.*/results.tsv` 和同目录的单项日志。测试有失败时脚本返回非零。依赖 XSI `signgam` 的驱动和非 ISO 函数未纳入。

[`mpfr-test`](../scripts/mpfr-test) 使用 [GNU MPFR](https://www.mpfr.org/) 4.2 及以上版本生成独立参考结果。宿主需有 C 编译器、MPFR 和 GMP 开发文件。RustCC 分别以 `-O0`、`-O2` 编译[对照程序](../tests/numerical/elementary.c)，在四种舍入模式下检查 44 组函数的 `float` 和 `double` 返回值。比较时保留零的符号，NaN 只核对类别。参数指定每种函数和精度的输入数。设置 `RUSTCC_MPFR_SAMPLES` 可将此项加入认证，Linux x86-64 持续集成使用 1024。不同输入的逐位对照用于发现回归，覆盖范围受抽样限制。

性能对照默认测试九个小型负载。[数组变换和点积](../tests/performance/arrays.c)从命令行读取长度、种子和迭代次数，上一轮输出作为下一轮输入。`--sqlite` 增加 SQLite 内存数据库，编译时间包括数据库和测试主程序。`--lua` 增加原版 Lua 解释器，三个编译器使用同一批源码，GCC 和 Clang 额外链接系统数学库。解释器从命令行读取种子和事件数，运行[分组排序脚本](../tests/performance/records.lua)，核对分组数、首位键和校验和。两个选项可以合用。

性能测试要求 x86-64、AArch64 或 RISC-V 64 位 Linux、GCC、Clang 和 rustc。ARM64 测量器需 `rustup target add aarch64-unknown-none`，RISC-V 测量器需 `rustup target add riscv64gc-unknown-none-elf`。脚本轮换三个编译器的执行次序，均使用 `-O2`，为 GCC 和 Clang 加上 `-s`。每次都核对程序输出。计时范围是进程启动到退出，使用 `wait4` 取得峰值 RSS，分别报告五次测量的中位数与 ELF 文件字节数。GCC 和 Clang 默认动态链接，RustCC 静态链接。`target/benchmarks/` 的每次记录包含主机、编译器、输入哈希、每轮原始结果和中位数。[静态测量程序](../scripts/measure.rs)通过系统调用启动被测程序，以减小启动器对内存读数的影响。`wait4` 的峰值包含启动成本，微小程序可能低于内核统计分辨率，读数为 0 不代表没有使用内存。每轮另执行一次相同程序并核对输出，在退出事件暂停进程，用 [smaps_rollup](https://www.kernel.org/doc/html/latest/filesystems/proc.html) 读取退出前的驻留集 `exit_RSS_KiB`。这次采样独立于计时，表示一个时点，环境禁止采样时记为 `NA`。数值只适用于对应工作负载和运行环境，虚拟机内的结果需注明虚拟化方式。

## 排序

[运行库](../src/libc/runtime.c)的 `qsort` 通过原数组中的元素地址进行比较。它先识别已有的单调顺序，再根据相等键的分布选择分组或归并，最后按置换移动记录。分组处理有工作量上限，申请临时空间失败时使用原地堆排序。最坏时间复杂度为 O(n log n)，相等元素的顺序不保证保持不变。

## 仍有限制

- 实现尚未覆盖全部 C23 约束、属性语义和库行为。`long double` 使用二进制双精度。部分环境、超越函数和格式转换仍需边界验证。
- 区域设置提供 `C` 和 `C.UTF-8`，货币、排序与日期格式沿用 C 环境。复数支持不包含可选的独立虚数类型，尚未声明符合 IEC 60559 的全部特殊值与异常要求。
- RustCC 目标文件采用自有调用约定，与系统编译器的目标文件不能混用。RustLinux 编译器受客体地址空间、内存分配及文件系统限制。
