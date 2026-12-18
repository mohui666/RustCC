# RustCC 仓库规则

适用于整个仓库。新增文件前先按用途选择已有目录，禁止在根目录随手创建文件、目录或兼容性软链接。

## 受版本控制的根目录白名单

[目录检查脚本](scripts/check-layout)直接读取下表的第一列。一行一个顶层条目，目录名以 `/` 结尾。只有项目结构确实变化时才修改本表，禁止为临时文件放宽规则。

| 顶层条目 | 用途 |
| --- | --- |
| `.cargo/` | Cargo 构建配置 |
| `.github/` | 持续集成与 GitHub 配置 |
| `.gitignore` | 本地文件排除规则 |
| `AGENTS.md` | 本仓库的操作规则 |
| `Cargo.toml` | 主线编译器的包清单与构建配置 |
| `Cargo.lock` | 锁定的依赖 |
| `rust-toolchain.toml` | Rust 工具链和编译目标 |
| `LICENSE` | 项目许可证 |
| `README.md` | 项目首页 |
| `docs/` | 使用指南、架构说明、插图与标准矩阵 |
| `scripts/` | 构建脚本、客体镜像工具与验证脚本 |
| `src/` | 编译器、运行库与客体链接脚本 |
| `examples/` | 用户可直接运行的 C 示例 |
| `tests/` | 集成测试、样例输入与历史对照工程 |

## 文件归属

本地额外允许 Git 元数据、`.DS_Store`、`.ohmyrust/` 和 `target/`。这些条目禁止加入 Git 索引。

- 语言版本规则放在 `src/standard.rs`，编译核心放在 `src/c89/`。扩展标准时复用现有实现，避免按标准复制整套编译器。
- 头文件放在 `src/libc/include/`，运行库放在 `src/libc/runtime.c`，客体链接脚本放在 `src/guest.ld`。构建脚本由清单指定为 `scripts/build.rs`。
- 标准测试写入 `tests/standards.tsv`，按[贡献指南](docs/contributing.md)生成 `docs/standards.md`。历史工程独立保存在 `tests/reference/`，保持其清单和依赖与主线隔离。
- 从项目根目录运行编译器时用 `-o target/文件名` 指定产物位置。不要把目标文件、汇编清单或可执行文件放在源码旁。
- 缓存、下载内容、日志、临时报告与测试输出只放在本地 `target/` 或系统临时目录。禁止提交生成物，禁止用宽泛的忽略规则隐藏散文件。
- 所有 README 均禁止写死版本号。版本差异写入 `docs/` 或所属工程的指南，锁定配置留在工具链、清单或构建脚本里。

## 提交前

1. 移动文件时同步更新构建路径、脚本、测试和文档链接。保留已有用户入口。
2. 运行 `./scripts/check-layout` 和 `./scripts/check-readme`，检查 `git status --short` 与 `git diff --cached --check`。
3. 改动构建或源码时运行 `cargo test --locked --offline`。涉及客体、启动脚本或链接路径时运行 `./scripts/guest-test`。
