# 扩展 C 标准支持

[编译指南](guide.md) · [当前矩阵](standards.md) · [用例源文件](../tests/standards.tsv)

## 文件放在哪里

- [src](../src/) 收纳编译器、[内置标准库](../src/libc/) 和客体链接脚本。Cargo 通过清单调用 [scripts/build.rs](../scripts/build.rs)，其他构建与验证脚本也放在 `scripts/`。
- [examples](../examples/) 存放可直接运行的示例。[tests](../tests/) 存放测试用例和[历史对照工程](../tests/reference/)。
- 指南、插图与随代码发布的标准矩阵放在 `docs/`。临时输出、编译产物与日志放在 `target/`，生成文件可用 `-o target/文件名` 指定位置。
- 提交前运行 [目录检查](../scripts/check-layout)。新增顶层入口时，在同一次提交中更新 [AGENTS.md](../AGENTS.md) 中的允许列表并说明用途。

## 新增规则

1. 先在 [tests/standards.tsv](../tests/standards.tsv) 写独立预期。每行用制表符分隔，依次填写特性、标准条款、首次接受的模式、首次移除的模式、源码。第四列为空表示仍有效，第三列为 `never` 表示所有严格模式都应拒绝。源码中的 `\n` 会展开为换行。
2. 在 [standard.rs](../src/standard.rs) 登记特性的引入和移除范围。在[预处理器](../src/c89/pp.rs)或[解析器](../src/c89/parser)调用对应规则。关键字还要检查它在旧版中能否作为普通标识符。
3. 若涉及库接口，在 [library.rs](../src/c89/library.rs) 限定头文件和符号可见范围，更新[头文件](../src/libc/include)和[运行库](../src/libc/runtime.c)。保留早期模式生成的目标文件所引用的符号。
4. 执行下面的命令。检查报告中的变化，并一同提交用例和报告。

```sh
RUSTCC_MATRIX_REPORT=docs/standards.md cargo test --locked --offline --test standards
git diff -- docs/standards.md
```

例如，`gets` 用例取函数地址，旧模式应成功链接，从 C11 开始应拒绝。测试中的预期来自条款和手写用例，独立于编译器的特性表。涉及语法错误时，另加可成功运行的相近程序，防止两种写法都被拒绝。

## 增加一种语言模式

在 [standard.rs](../src/standard.rs) 按年代更新 `Standard`、`ALL`、名称、宏值和参数别名。同步更新命令行帮助、[不同版本的共用程序](../tests/editions.c)、[宿主测试](../tests/standards.rs)和[客体测试](../scripts/guest-test)。矩阵会遍历 `ALL` 添加新列。核对旧规则在新标准中是否被移除或发生语义变化。

每次推送和拉取请求都运行[持续集成](../.github/workflows/ci.yml)。严格模式应接受的程序需在优化前后返回零并且不输出内容。测试同时生成 ELF，在 Linux x86-64 上执行。失败的组合标为 `FAIL`，具体错误见测试日志。客体另行运行共用程序。

## 条款索引

用例标注采用对应版本的章节号。可查阅 WG14 的 [C99 N1256](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf)、[C11 N1570](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf)、[C17 N2176](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n2176.pdf) 和 [C23 N3096](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3096.pdf)。工作草案与最终出版文本的章节编号可能有差异。
