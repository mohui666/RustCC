# RustCC

用 Rust 自研的 C 编译器，目标是 C89。当前开发版支持整数和指针等子集。它直接生成 Linux 和 [RustLinux 0.12](https://github.com/mohui666/RustLinux) 的 x86-64 静态 ELF，也可以在 RustLinux 内编译和运行 C 程序。

根目录的 Cargo 包没有第三方依赖。编译 C 时，词法分析、语法解析、类型检查、中间表示、优化、机器码编码、地址回填、程序入口和 ELF 写出都在进程内完成。遇到未支持的语法会报错，不会回退到外部编译器。

## 先试一段 C

安装 rustup 并准备 [指定工具链](rust-toolchain.toml) 后，在 macOS 或 Linux 运行以下命令。第一次执行 `rustup show` 可能需要联网安装工具链。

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

默认目标是 x86-64 Linux，在该平台直接执行 `./target/sieve`。macOS 不能直接运行这两种 ELF。`-O1` 默认启用常量折叠和局部加载优化，`-O0` 保留原始 IR。`-fsyntax-only` 同时检查入口、调用签名和函数定义。

## 在 RustLinux 里编译

```sh
./scripts/guest
```

脚本将同一套编译核心构建为约 64 KiB 的 `/bin/rcc`，把示例源码放到独立的临时根盘。出现 `rl:/ $` 后逐行输入

```sh
cd /home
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

## 当前边界

- 单个 C 源文件，支持非负整数宏、`#undef`、块注释、`#include <stdio.h>` 和简单转义。
- 支持有符号 32 位 `int`、局部一维整数数组、`int *`、取址、解引用、下标、指针偏移、块作用域、原型、前向调用和递归。函数返回 `int`，入口不接收参数。
- 支持算术、位运算、比较、赋值、自增自减、短路逻辑、条件表达式、`if`、三种循环、`break`、`continue` 和 `return`。
- 内置 `putchar`、字符串字面量形式的 `puts` 和 `printf` 语句，格式支持 `%d`、`%i`、`%c` 和 `%%`。程序直接调用目标系统的写入和退出接口。
- 宿主输入上限 64 KiB，客体输入上限 8 KiB，单函数栈帧最多 32 KiB。客体使用固定的 1.25 MiB 分配区，复杂输入可能提前耗尽。解释器有步数、递归深度和输出限制。
- 暂缺完整预处理器、全局对象、字符和浮点类型、结构体、函数指针、完整标准库、多文件链接及外部 ABI。当前采用内部调用约定，不能和系统目标文件混合链接。尚未完成 C89 一致性验证。

## 代码与测试

[词法和宏](src/lex.rs) → [解析和作用域](src/parse.rs) → [IR 与优化](src/ir.rs) → [x86-64 编码](src/x86.rs) → [ELF](src/elf.rs)。[解释器](src/vm.rs)和[客体程序入口](src/guest.rs)共用这套前端。

```sh
cargo tree --locked --offline
cargo test --locked --offline
./scripts/guest-test
```

最后一项使用 expect 驱动 QEMU。Linux x86-64 上的 Cargo 测试会执行优化前后的 ELF，检查输出和退出码。其他宿主使用解释器和 ELF 结构检查。

早期基于 Clang、CCC 和 musl 的 [v1.0.0](https://github.com/mohui666/RustCC/tree/v1.0.0) 保留在 [reference/](reference/README.md) 供比较。它有独立的清单和依赖，旧版的语言覆盖和性能结果仅适用于旧版。

[MIT](LICENSE)
