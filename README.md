![RustCC · 用 Rust 编写的 C 编译器](docs/hero.svg)

<p align="center">
  <a href="docs/guide.md"><b>编译指南</b></a> ·
  <a href="docs/standards.md"><b>标准矩阵</b></a> ·
  <a href="https://github.com/mohui666/RustCC/actions/workflows/ci.yml">持续集成</a> ·
  <a href="https://github.com/mohui666/RustCC/releases">发布记录</a> ·
  <a href="LICENSE">MIT</a>
</p>

**RustCC 是用 Rust 编写、面向最新正式 ISO C 标准的独立编译器。** 从读入源码到写出可执行文件，`rcc` 在一个进程里完成预处理、类型检查、优化、机器码生成和链接。随附的 C 标准库也由它自己编译。

## 运行一段 C

在 macOS、Windows 或 Linux 上安装 [rustup](https://rustup.rs/)，进入仓库后运行以下命令。首次构建会按[工具链配置](rust-toolchain.toml)准备 Rust 环境。

```sh
cargo build --release --locked --offline
cargo run --release --locked --offline -- --run examples/hello.c
```

```text
Hello from RustCC! fib(20) = 6765
```

[这个例子](examples/hello.c)用递归计算斐波那契数。`--run` 直接解释执行中间表示。生成可执行文件时，macOS、Windows 和 Linux 的 x86-64 与 ARM64 主机以及 RISC-V Linux 主机默认选择本机目标。使用 `--list-targets` 查看可用的交叉编译目标。

也可以在[持续集成](https://github.com/mohui666/RustCC/actions/workflows/ci.yml)中选择已通过检查的提交，下载对应平台的构建产物。Windows 包含 `rcc.exe`，Mac 与 Linux 的 `rcc.tar.gz` 保留可执行权限。

## 从同一份源码出发

| 想看什么 | 在仓库根目录运行 |
| --- | --- |
| 预处理结果 | `target/release/rcc -E examples/hello.c` |
| 优化后的 IR | `target/release/rcc --emit-ir examples/hello.c` |
| Apple Silicon 原生程序 | `target/release/rcc --target aarch64-macos examples/hello.c -o target/hello-mac` |
| Intel Mac 原生程序 | `target/release/rcc --target x86_64-macos examples/hello.c -o target/hello-intel` |
| Windows 原生程序 | `target/release/rcc --target windows examples/hello.c -o target/hello.exe` |
| 跨架构编译 | `target/release/rcc --target aarch64-linux examples/hello.c -o target/hello-arm` |
| RISC-V Linux | `target/release/rcc --target riscv64-linux examples/hello.c -o target/hello-riscv` |
| Linux 静态 ELF | `target/release/rcc --target linux examples/hello.c -o target/hello` |
| 标准用例与预期 | `target/release/rcc --list-features` |

## 在 RustLinux 里编译

按[指南](docs/guide.md#在-rustlinux-里编译)准备好 QEMU 和构建工具，运行 `./scripts/guest` 启动 [RustLinux](https://github.com/mohui666/RustLinux)。在 Shell 中输入以下命令，编译器和生成的程序都会在虚拟机的用户态运行。

```sh
cd /home
rcc hello.c -o hello
./hello
shutdown
```

## 读源码

- **解析与检查**　[语言规则](src/standard.rs)指定主线唯一的标准。[编译入口](src/lib.rs)把源码交给预处理器和解析器。
- **执行与链接**　[编译核心](src/compiler)将同一份中间表示交给解释器或原生后端。目标文件使用 RustCC 自己的调用约定。
- **标准库**　[头文件](src/libc/include)和[运行库](src/libc/runtime.c)随编译器分发，链接时按需选取函数。

## 验证与贡献

主线随 ISO 正式标准升级。旧标准中仍然有效的程序继续按现行规则编译。当前目标、历史标签和已知限制见[编译指南](docs/guide.md)。

`cargo test --locked --offline` 检查语言规则、诊断和分离编译。[标准矩阵](docs/standards.md)记录每个用例的预期和结果。`./scripts/certify` 汇总 Linux 与 RustLinux 的验证结果。[性能脚本](scripts/benchmark)比较编译时间、执行时间、内存峰值和可执行文件大小。

[贡献指南](docs/contributing.md)　·　[报告问题](https://github.com/mohui666/RustCC/issues)　·　[许可证](LICENSE)
