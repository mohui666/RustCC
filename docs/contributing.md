# 维护现行 ISO C 实现

[编译指南](guide.md) · [实现定义行为](implementation.md) · [标准矩阵](standards.md) · [用例源文件](../tests/standards.tsv)

## 维护原则

主线只有一个目标。ISO 正式发布新标准后，按最终文本更新 [标准标识](../src/standard.rs)、预定义宏、关键字、头文件、驱动帮助与预期行为。删除被废止的规则和选项，继续验证新标准保留的行为。开发中的提案和草案不作为可切换的编译模式。

可对照 [WG14 N3096 工作草案](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3096.pdf) 和 [WG14 N3220 文本](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3220.pdf) 定位条款。最终出版文本优先。项目的验证报告只说明指定版本通过了哪些检查。

## 添加规则或修复问题

涉及实现定义、区域设置或扩展的变更要同步更新[实现选择](implementation.md)。升级标准时先核对附录 J.3、J.4 条目和附录 B 的头文件清单，再更新对应检查。表格首列用 `1`、`2、4` 或 `5 至 8` 标明对应条目。`implementation_index` 独立检查条目数、重号和缺号。认证目录中的 `implementation.tsv` 指向同目录 `implementation.md` 的行号，反映文档完整性。具体语义由运行和诊断用例验证。

1. 在 [tests/standards.tsv](../tests/standards.tsv) 写独立预期。每行按制表符分隔，依次为唯一名称、条款、`run`、`warn` 或 `reject`、源代码。警告和拒绝用例另加第五列，指定预期诊断的关键文字。警告用例还须编译成功并运行，宿主测试会核对恰好一条警告。源代码中的 `\n` 展开为换行。正例应返回零且不产生输出。每个反例尽量配一个相近的正例。
2. 在[编译核心](../src/compiler/)修改预处理、解析、IR 或后端。优化须保持副作用、限定符、作用域与数值语义。跨翻译单元的测试放在 [independent.rs](../tests/independent.rs)。
3. 库接口在[头文件](../src/libc/include/)、[导出表](../src/libc/exports.tsv)和[运行库](../src/libc/runtime.c)一起维护。用 `/*@*/` 隔开运行库函数，构建脚本为它们生成按需加载索引。头文件负责激活所属声明，未声明的库名不能越过翻译单元边界。按标准附录 B 独立维护[头文件清单](../tests/headers.tsv)。每个头文件在独立翻译单元中连续包含两次，检查宏、类型、枚举常量和可取地址的函数，并为所有已登记目标生成可执行文件。函数行第四列写独立的函数指针类型，签名相同的函数可以共用一行。测试用 `_Generic` 检查函数地址的类型，先包含被测头文件，再引入拼写函数类型所需的 `va_list` 等类型名。函数行为另写正反例。
4. 使用 [标准测试](../tests/standards.rs) 生成报告。检查变更，连同用例和实现提交。不得因为某个程序编译失败就把它改成拒绝用例。上游用例如果与现行标准冲突，需核实条款和具体诊断，仍应纳入总数。

```sh
RUSTCC_MATRIX_REPORT=docs/standards.md cargo test --locked --offline --test standards
git diff -- docs/standards.md
./scripts/certify
```

标识符扫描器使用仓库内的 [Unicode 属性数据](../src/compiler/pp/unicode/Properties.txt)，构建过程无需联网。升级 Unicode 时，用 [提取脚本](../scripts/unicode-data) 读取同版本 UCD 目录，将输出保存为该数据文件。同步更新[授权说明](../src/compiler/pp/unicode/LICENSE)和[测试脚本](../scripts/unicode-test)中的版本及哈希，复核 NFC 识别结果。

## 验证记录

[验证脚本](../scripts/certify)检查格式、静态分析、矩阵一致性、外部语料、两个版本的 Lua 解释器、SQLite 内存数据库与客体。首次运行在 Windows 用系统 tar.exe，其余宿主用 unzip 解压 SQLite，脚本校验压缩包与合并源码的 SHA-256。Linux 上逐级执行生成的 ELF，RustLinux 使用客体内的测试程序逐条验证退出状态及诊断。每个报告目录独立保存输入文件与编译器哈希、工具链和日志。没有最终结果的报告视为中断。性能用例置于 [tests/performance](../tests/performance/) 并通过 [benchmark](../scripts/benchmark) 复现。性能数据需注明平台、编译选项、链接方式与负载。

请遵循[仓库规则](../AGENTS.md)。所有临时资料放在 `target/` 或系统临时目录。
