# RustCC 早期驱动使用与基准记录

本文中的命令均在 `tests/reference/` 下执行。主线编译器见[项目首页](../../README.md)。

Rust 编写的 C89 编译驱动和性能调优器。支持 macOS、Linux 本机编译，以及面向 x86-64 Linux 和 [RustLinux 0.12](https://github.com/mohui666/RustLinux) 的静态 ELF 交叉编译。

## 上手

需要 rustup 和 Clang。在 macOS 安装 Xcode 命令行工具后，可直接运行以下命令。

```sh
cargo build --release --locked
target/release/rcc examples/hello.c -o target/hello
target/hello
cargo test --locked
```

默认使用严格 C89 模式。支持 `-E`、`-S`、`-c`、`-fsyntax-only`、`-O0` 到 `-O3`、`-Os`、`-I`、`-D`、`-U` 和多文件链接。完整选项见 `rcc --help`。

| 目标 | 编译和链接 | 标准库 |
| --- | --- | --- |
| `native`（默认） | Clang 和系统链接器 | 系统 libc 与 libm |
| `linux` | Clang 做 C89 约束检查和预处理，Rust 编写的 CCC 生成目标文件，LLD 链接 | 静态 musl |
| `rustlinux` | 同上，增加客体链接脚本和入口 | 为 RustLinux 原生 ABI 移植的 musl |

交叉编译支持 `--backend llvm` 切换到 Clang 代码生成。RustCC 负责参数、翻译单元、C89 标识符兼容、目标配置、链接和性能选优。语法和代码生成复用现有编译器。RustLinux 上运行的是生成的程序，编译器在宿主机运行。

## 自动调优

```sh
target/release/rcc --tune examples/kernels.c -o target/fast -- mat 42
target/fast mat 9173
./scripts/bench
```

`--tune` 以当前用户身份多次执行你信任的程序。请用短时、输出确定、无外部副作用的输入。程序应返回 0，标准输入关闭。普通编译不会运行输入程序。

以本机 CPU 的 Clang `-O3` 为基线，搜索循环展开、向量交错、代码尺寸、ThinLTO 与 PGO 等配置。检测到独立 GCC 时，也纳入 GCC 本机优化、循环展开和 LTO。最多同时构建四个候选，全部编译结束后串行测量。逐次检查退出状态、标准输出和错误输出，轮换顺序计时七轮，选择中位数最小的版本，再和基线交替复测五轮。复测耗时至少下降 2% 才采用新版本。没有启用 fast-math。训练样本的输出相同无法保证其他输入也一致。

### 一次实测

Apple M5、macOS arm64、Homebrew Clang 23.1.6。本机没有独立 GCC。用种子 42 调优，同一源码改用 9173 测试，丢弃首轮，交错运行 15 轮取进程耗时中位数。两边都关闭浮点乘加收缩。每个负载独立选优，结果仅适用于这一轮测试。

| 工作负载 | Clang -O3 本机优化 | RustCC --tune | 选中配置 | 调优时间 |
| --- | ---: | ---: | --- | ---: |
| 256 阶无符号整数矩阵乘法 | 24.814 ms | 19.856 ms | PGO 和循环展开 | 7.79 s |
| 整数哈希 | 18.591 ms | 18.573 ms | 保留基线 | 5.54 s |
| 素数筛 | 20.229 ms | 19.064 ms | 循环展开 | 5.77 s |

Clang 单次构建中位数为 114.62 ms。反复运行同一工作负载才有机会抵消调优耗时。基准源码见 [kernels.c](examples/kernels.c)，测量程序见 [bench.rs](scripts/bench.rs)。

## 交叉编译

需要 Bash、curl、shasum、GNU Make、Clang、LLVM 和 LLD。QEMU 测试还需要 Git、expect、qemu-system-x86_64。macOS 可通过 `brew install llvm lld qemu` 安装工具。

```sh
./scripts/sysroot
target/release/rcc --target linux examples/hello.c -o target/hello-linux
target/release/rcc --target rustlinux examples/hello.c -o target/hello-rl
./scripts/guest target/hello-rl
```

在客体 Shell 输入 `/home/test0`，然后输入 `shutdown`。传入多个 ELF 时依次生成 `/home/test0`、`/home/test1` 等。脚本从固定提交构建独立镜像，退出后丢弃磁盘更改。运行 `./scripts/check-cross` 自动检查两套后端，Linux x86-64 宿主还会直接执行静态 Linux 程序。

`scripts/sysroot` 校验源包摘要，分别生成 `target/sysroot/linux` 和 `target/sysroot/rustlinux`。可用 `--sysroot DIR` 或 `RCC_SYSROOT` 指定单个目标的目录。工具覆盖变量为 `RCC_CLANG`、`RCC_LD`、`RCC_PROFDATA` 和基准用的 `RCC_GCC`。

## 验证范围

`tests/c89.c` 包含全部 15 个 C89 头文件，覆盖旧式函数定义、位域、结构体传值、指针、可变参数、浮点、文件、动态内存、信号、非局部跳转和命令执行。`tests/symbols.c` 逐个取址并检查 140 个标准库函数的链接结果，函数行为单独以运行测试为准。`tests/driver.rs` 另测三字符序列、行拼接、单独编译、链接和错误诊断。测试属于抽样验证，尚未通过完整的 ANSI C89 一致性套件。

RustLinux 目标面向 0.12 的 64 位原生环境。每进程地址空间 2 MiB，单线程。运行时将 musl 的部分系统调用映射到 `int 0x80`，未映射的调用返回 ENOSYS。资源限制、信号、时钟、文件系统和区域设置行为可能与桌面系统不同。

## 许可

RustCC 项目代码按 [MIT](../../LICENSE) 发布。依赖的 [CCC](https://github.com/anthropics/claudes-c-compiler/tree/6f1b99acb2f4ec2414592136c2009fe7713deec3) 使用 CC0。构建交叉运行库时下载 [musl 1.2.5](https://github.com/ifduyue/musl/tree/v1.2.5)，其版权和许可声明保存在每个生成的 sysroot 下的 `COPYRIGHT`，分发静态程序时请一并保留。
