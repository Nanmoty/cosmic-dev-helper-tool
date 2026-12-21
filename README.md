# cosmic-dev-helper-tool

金蝶云苍穹开发辅助工具：环境验证、元数据获取、只读 SQL 查询与 Lib 源码检索。

> **平台限制：仅支持 Windows 10/11 x64。** 工具使用 Windows 路径与进程语义，
> 不提供 Linux/macOS 支持。

完整使用说明见 [docs/cosmic-dev-helper使用文档.md](docs/cosmic-dev-helper使用文档.md)。

## 构建

需要 Rust 1.100.0（edition 2024）与 C 工具链（`rusqlite` bundled 需要编译 SQLite）。
Windows 上可用 Visual Studio Build Tools（MSVC），也可使用便携 MinGW-w64：解压后仅把
其 `bin` 目录加入当前 shell 的 `PATH` 再构建，无需安装或修改系统环境变量。

```powershell
$env:PATH = "C:\path\to\mingw64\bin;$env:PATH"
cargo build --release
```

产物：`target/release/cosmic-dev-helper.exe`。也可用 `cargo run -- <args>` 调试。
发布二进制校验和可使用 Git Bash 的 `sha256sum target/release/cosmic-dev-helper.exe` 生成。

## 安装目录

发布包仅包含程序与说明文档：

```text
cosmic-dev-helper/
├── cosmic-dev-helper.exe
├── cosmic-dev-helper使用文档.md
├── LICENSE
└── THIRD-PARTY-NOTICES.md
```

`config/` 与 `db/` 不随发布包分发，由命令按需生成：

- `cosmic-dev-helper env init` 在工具目录生成 `config/` 及三份配置文件；
- `cosmic-dev-helper lib init` 按环境创建 `db/{env_id}-lib.db`。

以下命令示例用 `cosmic-dev-helper` 代表 `cosmic-dev-helper.exe`（未加入 PATH 时写 `.\cosmic-dev-helper.exe`）。

## 配置

运行时读取工具目录（`COSMIC_HOME` → 可执行文件向上查找 `config/config.json`）
下的三份配置：

| 文件 | 用途 |
|---|---|
| `config/config.json` | 全局：user/appId/appSecret、默认环境、线程数、超时、javaPath；可选 `cfrJar` 覆盖内置 CFR |
| `config/environments.json` | 环境列表：id/name/domain/sql_api_url/tenantid/accountId/lib_dir |
| `config/workspaces-registry.json` | 环境 id ↔ 本地项目工作区路径 |

仓库只提交 `config/*.example.json`；实际配置被 `.gitignore` 忽略，请复制示例后填写。
`appSecret` 允许以明文存放在本地配置中，但**不会**出现在日志与 stdout；
`env show` 默认隐藏 `appSecret`，仅显式传入 `--show-secrets` 时才回显。
新增环境推荐通过标准输入或环境变量提供密钥，避免密钥进入 shell 历史：

```powershell
Get-Content secret.txt | cosmic-dev-helper env add --app-secret-stdin ...   # 或设置 COSMIC_APP_SECRET
```

`env add` 应用密钥来源顺序：`--app-secret-stdin` → `--app-secret`（不推荐，仅兼容）→ `COSMIC_APP_SECRET`。

```powershell
copy config\config.example.json config\config.json
copy config\environments.example.json config\environments.json
copy config\workspaces-registry.example.json config\workspaces-registry.json
cosmic-dev-helper env test --id demo_uat
```

环境选择优先级：`--env` → `COSMIC_ENV` → 工作区（`--workspace`/`COSMIC_WORKSPACE`）
注册表反查 → `defaultEnv` → 唯一环境；多个候选且未显式指定时报错，不静默选择。
工作区路径解析顺序：`--workspace` → `COSMIC_WORKSPACE` → 当前环境的注册表条目；
未命中时返回 `None`，不再从当前目录向上扫描固定目录名。

## 命令

```text
cosmic-dev-helper env init|add|list|show|test
cosmic-dev-helper workspace list|show|add
cosmic-dev-helper metadata form|entity|local
cosmic-dev-helper sql query|columns|preset
cosmic-dev-helper lib init|sync|find|source
```

- `metadata` 提供三个命令：`form`/`entity`（远程，必须显式传入 `--env` 或
  `--workspace`）与 `local`（仅 `--file`，不依赖环境）。默认输出统一 JSON 文档；
  `--format xml` 输出原始 XML，未指定 `--output` 时直接写 stdout；
  `--summary` 输出精简摘要（仅 JSON，与 `--format xml` 冲突返回 `FORMAT_CONFLICT`）。
- `metadata form` 从表单元数据根节点的 `EntityId` 解析实体元数据标识，再获取实体，
  合并输出为一份统一文档；不使用扩展标识或布局标识代替实体标识。
- `metadata` 标识检索走 `sql preset --type getMetaInfoByNumberOrNameLike` 返回候选，
  多个候选须显式选择，不默认取第一条。
- `sql` 仅允许单条 SELECT/WITH；守卫拒绝 DML/DDL、多语句、参数占位符与 `SELECT *`。
- `sql columns` 按 `--dialect`（mysql/oracle/postgres/sqlserver/dm）查询表字段清单；
  `sql query`/`preset` 支持 `--retry`（默认 1）与 `--max-rows`（本地截断并告警）。
- SQL 错误按服务端信息分类：瞬时不可用 `SQL_API_UNAVAILABLE`（可重试）、
  路由问题 `SQL_API_ERROR`、表/列或语法问题 `SQL_EXECUTION_FAILED`、
  权限问题 `SQL_PERMISSION_DENIED`、KSQL 限制拒绝映射为 `SQL_REJECTED`（exit 7）。
- `lib` 需要环境配置 `lib_dir`；`lib source` 顺序：项目源码 → 缓存 → sources.jar → 内置 CFR（反编译需要本机 Java；可用 `cfrJar` 指向外部 CFR）。
- `env remove/default`、`workspace remove/scan`、`lib methods/fields/hierarchy/references/
  annotations/dependencies` 为设计文档保留的规划能力，当前返回
  `COMMAND_NOT_IMPLEMENTED`（exit 2）。

## 输出协议

- stdout：成功/失败均为单个 JSON 信封 `{success,data,error,execution}`。
  失败时 `data` 为 `{}`，`error` 为 `{code,message,details,hint}`；
  例外：`metadata ... --format xml` 在**未指定** `--output` 时直接输出原始 XML 字节。
- `--output <path>`：JSON 结果把同一信封写入文件；XML 结果把内容写入文件，
  stdout 返回 `{output, bytes, format}` 摘要；失败时错误信封同样写入该文件。
  加 `--output-summary` 时 JSON 结果的 stdout 仅打印文件摘要。
- stderr：NDJSON 进度/告警/调试（`--verbose`），`--quiet`/`--no-progress` 可抑制。
- 退出码：0 成功；1 内部错误；2 参数/命令未实现；3 配置缺失/环境/鉴权配置；
  4 网络/HTTP/API；5 响应/文件/数据库解析；6 资源不存在；7 SQL 守卫拒绝；
  8 部分成功；9 反编译超时；130 取消。

## 日志与安全

- 日志文件：`<tool_dir>/logs/cosmic.log`（默认只写 warn/error，`--verbose` 提升到 debug）。
- token、Cookie、appSecret、SQL 结果行与源码不会写入日志。
- SQL 文本仅在 `--verbose` 调试日志中出现，且截断到 2KB。
- 不提供跳过 TLS 校验的选项；HTTP 仅用于本地回环地址（其余会告警）。

## 测试

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace --all-targets
```

测试使用 `metadata/` 下的合成 fixtures，不依赖真实环境或客户元数据。
真实环境冒烟测试不在默认测试内，需自行准备 `demo_uat` 配置后运行
`cosmic-dev-helper env test --id demo_uat`。CI 配置见 `.github/workflows/ci.yml`。

## 许可证与第三方组件

- 本项目采用 [MIT License](LICENSE)。
- 内嵌 CFR 0.152 反编译器的许可与声明见 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)。
