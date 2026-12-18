# RustCC 编译与验证指南

[返回首页](../README.md) · [标准矩阵](standards.md) · [扩展标准支持](contributing.md)

RustCC 默认按 C89 处理输入，可按翻译单元选择语言版本。当前开发版可以编译 Lua 5.1.5 的 30 个原始 C 文件，并运行生成的解释器。它直接生成 Linux 和 [RustLinux 0.12](https://github.com/mohui666/RustLinux) 的 x86-64 静态 ELF，也可以在 RustLinux 内编译和运行 C 程序。

根目录的 Cargo 包没有第三方依赖。编译 C 时，预处理、词法分析、语法解析、类型检查、中间表示、优化、机器码编码、地址回填、程序入口、目标文件链接和 ELF 写出都在进程内完成。[标准库](../src/libc/runtime.c) 由 RustCC 自己编译，无需安装 C 编译器、汇编器、系统链接器或 C 库。

## 先试一段 C

安装 rustup 并准备 [指定工具链](../rust-toolchain.toml) 后，在 macOS 或 Linux 运行以下命令。第一次执行 `rustup show` 可能需要联网安装工具链。

```sh
rustup show
cargo build --locked --offline --release
target/release/rcc --run examples/hello.c
target/release/rcc --run examples/sort.c
target/release/rcc --emit-ir examples/sieve.c
```

`--run` 在宿主机解释执行 IR，适用于 Apple Silicon。第一条示例输出 `Hello from RustCC! fib(20) = 6765`。生成机器码时可以清空工具搜索路径。

```sh
PATH=/nonexistent target/release/rcc --target linux examples/sieve.c -o target/sieve
PATH=/nonexistent target/release/rcc --target rustlinux examples/sieve.c -o target/sieve-rl
```

默认目标是 x86-64 Linux，在该平台直接执行 `./target/sieve`。macOS 不能直接运行这两种 ELF。`-O1` 默认启用常量折叠和局部加载优化，`-O0` 保留原始 IR。宿主机的 `-O2` 在源文件联合编译时还会内联部分简单标量函数。`-fsyntax-only` 允许缺少入口和外部函数定义。

## 选择语言标准

```sh
rcc=target/release/rcc
"$rcc" --list-features
"$rcc" -std=c99 -pedantic-errors --run tests/editions.c
"$rcc" -std=c23 -pedantic-errors --run tests/editions.c
```

宿主和客体共用标准选项。默认允许部分扩展并发出警告，`-pedantic-errors` 要求严格检查，`-std=gnu89` 至 `-std=gnu23` 可关闭已支持扩展的警告。编译器库的 `analyze` 默认使用严格 C89，其他版本可调用 `analyze_with(source, Dialect::strict(Standard::C11))`。

| 模式 | `__STDC_VERSION__` | 已实现的部分变化 |
| --- | --- | --- |
| `c89` / `c90` | 未定义 | 旧式定义、隐式声明、三字符组 |
| `c99` | `199901L` | 循环内声明、变长数组、复合字面量、指定初始化、可变参数宏、`snprintf` |
| `c11` | `201112L` | 泛型选择、静态断言、对齐、`timespec_get`、移除 `gets` |
| `c17` / `c18` | `201710L` | 复用前一版语法规则，单独区分版本宏 |
| `c23` / `c2x` | `202311L` | `nullptr`、`typeof`、二进制常量、数字分隔符、空初始化、`strndup`、移除旧式参数列表 |

[矩阵](standards.md) 按严格模式记录测试预期。`OK` 对应成功编译和运行，`Reject` 对应预期的拒绝。矩阵只覆盖列出的案例。当前对齐请求上限为 8 字节，`timespec_get` 分辨率为秒，类型限定符处理不完整，原子、线程和复数支持尚缺。

## 分开编译和链接

```sh
rcc=target/release/rcc
"$rcc" -std=c89 -O2 --run tests/reference/tests/c89.c
"$rcc" -E -I. -DLEVEL=2 examples/hello.c -o target/hello.i
"$rcc" -c examples/hello.c -o target/hello.o
"$rcc" target/hello.o -o target/hello
```

`-c` 生成 ELF64 可重定位目标文件，包含机器码、数据、符号表、PC 相对重定位和 RustCC ABI 标记。可将多个 `.o` 与 `.c` 一起传给 `rcc`，各步骤应选择相同的 `--target`。`-S` 输出带标签、字节和重定位表达式的汇编清单。`--run` 接受多个源文件，程序参数放在 `--` 后面。解释器使用内存文件系统，读取宿主标准输入和环境变量。C 程序显式调用 `system` 时会执行宿主 shell，仅运行可信输入。

## 在 RustLinux 里编译

```sh
./scripts/guest
```

脚本将同一套编译核心构建为`/bin/rcc`，把示例源码放到独立的临时根盘。出现 `rl:/ $` 后逐行输入

```sh
cd /home
rcc c89.c -o check
./check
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

## 覆盖范围

- [预处理](../src/c89/pp.rs) 支持三字符组、续行、条件编译、带参宏、字符串化、拼接、嵌套包含、`#line` 和预定义宏。宿主支持 `-D`、`-U`、`-I` 和 `SOURCE_DATE_EPOCH`。
- [前端](../src/c89/parser) 处理函数原型和旧式定义、递归声明符、函数指针、数组、结构体、联合体、位域、枚举、初始化、可变参数、控制流和多翻译单元。整数采用 LP64 数据模型，`float` 存为 binary32，`double` 和 `long double` 使用 binary64。
- [中间表示](../src/c89/ir.rs) 由[解释器](../src/c89/vm.rs)执行，或由[原生后端](../src/c89/native.rs)编码为 x86-64 指令。[目标文件读写和链接](../src/c89/native/object.rs) 使用 RustCC 的栈调用约定，只支持本编译器的目标文件。
- [内置头文件](../src/libc/include) 与[运行库](../src/libc/runtime.c)一起提供标准类型、宏和函数。C89 提供 15 个头文件，后续模式逐步开放另外 6 个头文件的部分接口。编译器按需选择库代码。系统调用、可变参数遍历与非局部跳转使用编译器原语。

## 复现验证

```sh
cargo test --locked --offline
./scripts/c-testsuite
./scripts/lua-test
./scripts/guest-test --lua
```

首次运行外部测试需要联网。脚本固定了 [c-testsuite 提交](https://github.com/c-testsuite/c-testsuite/tree/5c7275656d751de0e68b2d340a95b5681858ed07) 和 Lua 源码压缩包的 SHA-256。Linux x86-64 还会执行生成的 ELF。QEMU 测试需要 expect，单独运行 `./scripts/guest-test` 可跳过 Lua。

| 验证项目 | 检查内容 |
| --- | --- |
| [C89 综合程序](../tests/reference/tests/c89.c) | 15 个头文件，结构体传值、排序、可变参数、堆、文件、浮点、信号、跳转和 shell |
| [符号表测试](../tests/reference/tests/symbols.c) | 140 个函数的地址可链接，未逐个验证所有输入 |
| [边界值测试](../tests/values.c) | 无符号转换、闰日、负时间、宏位置、退出回调 |
| [Lua 5.1.5](../scripts/lua-test) | 原始 30 个翻译单元，Linux 联合编译、RustLinux 分别编译再链接，执行[同一脚本](../tests/workload.lua) |
| [c-testsuite](../scripts/c-testsuite) | 全部 174 个带 `c89` 标签的程序，核对退出状态和标准输出 |


| c-testsuite 验证方式 | 本地解释器结果 |
| --- | --- |
| `./scripts/c-testsuite`，默认 `-std=c89` | 174/174 通过，154 项无警告，20 项有警告 |
| `./scripts/c-testsuite -std=c89 -pedantic-errors` | 154/174 通过，拒绝其余 20 项，脚本返回非零状态 |

上游标签包含库函数返回类型声明冲突、混合声明与语句、可变参数宏、`long long`、变长数组、GNU 属性、语句表达式和 `_Generic`。默认脚本还检查严格模式的拒绝记录是否和警告对应。GNU 属性目前会提示并忽略，不能依赖其改变结构体布局或调用约定。

## 仍有限制

各语言模式尚未取得正式一致性认证。类型限定符和错误诊断、头文件命名空间隔离、宽字符、极端浮点值与精确舍入、流缓冲和异步信号仍需完善。当前使用 C locale 和 UTC。运行库堆上限为 512 KiB。[RustLinux 内的编译器](../src/guest.rs) 使用 1.5 MiB 分配区，接受单个不超过 8 KiB 的源文件，提供内置标准头文件。宿主解释器限制执行步数、内存和输出量。

早期基于 Clang、CCC 和 musl 的 [v1.0.0](https://github.com/mohui666/RustCC/tree/v1.0.0) 保留在 [tests/reference/](../tests/reference/guide.md) 供比较，具有独立的清单和依赖。旧版性能数据仅适用于旧版。

[MIT](../LICENSE)
