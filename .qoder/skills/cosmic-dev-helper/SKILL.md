---
name: cosmic-dev-helper
description: 金蝶云苍穹开发辅助工具（cosmic.exe CLI）使用指南与知识库：环境配置与验证、表单/实体/本地元数据获取（统一 JSON）、只读 SQL 查询与预置查询、数据库表结构与索引 SQL 模板、Lib JAR 索引与类源码反编译。当用户在苍穹（Kingdee Cosmic）开发中需要查询环境配置、获取表单或实体元数据、执行只读 SQL、查询表结构/索引、查找或反编译 Java 类源码时使用。Use when running cosmic.exe CLI for Kingdee Cosmic metadata, read-only SQL, or lib source lookup.
---

# 金蝶云苍穹开发辅助（cosmic CLI）

## 概述

本技能封装 `cosmic.exe`（Windows x64 命令行）及配套参考文档，用于金蝶云苍穹开发：环境验证、元数据获取、只读 SQL 查询、Lib 源码检索/反编译。

- 平台限制：仅 Windows 10/11 x64。
- 工具目录：`<skill_dir>/scripts/cosmic/`（`cosmic.exe`、`config/`、`tools/cfr.jar`）。
- `<skill_dir>` 为本 SKILL.md 所在目录的绝对路径。以下用 `$COSMIC` 表示 exe 全路径。

使用前在 shell 中定义（同时设置 `COSMIC_HOME` 可确保工具目录定位稳定）：

```bash
export COSMIC_HOME="<skill_dir>/scripts/cosmic"
COSMIC="$COSMIC_HOME/cosmic.exe"
```

## 首次初始化

1. 运行初始化脚本（幂等，不覆盖已有配置）：

```powershell
powershell -ExecutionPolicy Bypass -File "<skill_dir>\scripts\init-config.ps1"
```

2. 填写 `scripts/cosmic/config/config.json`（`user`/`appId`/`appSecret`/`defaultEnv`）
   与 `environments.json`（`domain` 必须含 `/ierp`，`tenantid`、`accountId` 必填，
   `sql_api_url`（SQL 查询需要）与 `lib_dir`（Lib 功能需要）可选）。
3. 验证环境：

```bash
"$COSMIC" env test --id <env>
```

环境选择优先级：`--env` → 环境变量 `COSMIC_ENV` → `--workspace` 注册表反查 → `defaultEnv` → 唯一环境；多候选未指定时报错，不静默选择。

## 命令速查

```text
cosmic env init|add|list|show|test
cosmic workspace list|show|add
cosmic metadata form|entity|local
cosmic sql query --db-route <route> (--sql <text> | --file <path>) [--dry-run]
cosmic sql preset --type <type> --keyword <text>
cosmic lib init|sync|find|source
```

所有子命令支持全局参数：`--env`、`--workspace`、`--output`、`--config`、`--verbose`、`--quiet`、`--no-progress`。

规划命令（当前返回 `COMMAND_NOT_IMPLEMENTED`，exit 2）：`env remove/default`、
`workspace remove/scan`、`lib methods/fields/hierarchy/references/annotations/dependencies`。

### env / workspace

```bash
"$COSMIC" env list                                    # 列出环境
"$COSMIC" env test --id cmhk_uat                      # 验证鉴权/元数据/SQL
"$COSMIC" env add --id <id> --name <name> --domain <https://.../ierp> \
  --account-id <id> --tenantid <tid> --app-id <appId> --app-secret <secret> --user <user>
"$COSMIC" workspace add --id cmhk_uat --path D:/Kingdee/Project/Merchants/cmsc
```

### metadata（远程表单/实体、本地文件）

```bash
"$COSMIC" metadata form --form pc_devportal_main --env cmhk_uat     # 表单+实体合并文档
"$COSMIC" metadata entity --entity kdtest_bill --env cmhk_uat       # 实体文档
"$COSMIC" metadata local --file local/FormMetadata.xml              # 本地文件，无需环境
```

- `form`/`entity` 必须显式传 `--env` 或 `--workspace`；`local` 只依赖 `--file`。
- 默认输出统一 JSON 文档（`docId/meta/identity/classification/businessObjects/pages/relations/extensions`）；
  `--format xml` 输出原始 XML（未指定 `--output` 时直接写 stdout）。
- `metadata form` 只从表单根节点 `EntityId` 解析实体标识，再取实体合并；不得用扩展/布局标识代替实体标识。
- 数据库路由在实体文档 `data.businessObjects[].storage.dbRoute`。

### sql（只读查询与预置查询）

```bash
"$COSMIC" sql query --db-route sys --sql "SELECT fid,fnumber FROM t_sec_user WHERE fid = 1;"
"$COSMIC" sql query --db-route sys --file query.sql
"$COSMIC" sql query --db-route sys --sql "SELECT 1" --dry-run   # 只做守卫校验
"$COSMIC" sql preset --type getMetaInfoByNumberOrNameLike --keyword barcode --env cmhk_uat
```

- `--db-route` 必填，工具不自动推断；从实体文档 `storage.dbRoute` 获取。
- 仅允许单条 `SELECT`/`WITH`；DML/DDL、多语句、`?` 占位符会被守卫拒绝（exit 7）。
- 元数据标识模糊检索走 `sql preset`，候选多个时必须显式选择，不默认取第一条。

### lib（JAR 索引与源码）

```bash
"$COSMIC" lib init                    # 首次建索引；已存在时报 LIB_DB_EXISTS
"$COSMIC" lib sync --preview          # 预览增量差异（不写库）
"$COSMIC" lib find --class IDataModel [--package <pkg>] [--jar-name <jar>]
"$COSMIC" lib source --class kd.bos.entity.datamodel.IDataModel [--jar-id <id> | --jar-name <jar>]
```

`lib source` 顺序：项目源码 → 本地缓存 → sources.jar → CFR 反编译（`--force` 跳过缓存）；
`--jar-id` 与 `--jar-name` 只能传其一。响应含 `sourceInfo`（sourceType/jarId/jarName/jarSha256/classEntry/sourcePath/cached/totalLines/returnedLines/truncated）。

## 输出协议与退出码

- stdout：单个 JSON 信封 `{success,data,error,execution}`；失败时 `data` 为 `{}`，
  `error` 为 `{code,message,details,hint}`。例外：`metadata --format xml` 未指定
  `--output` 时直接输出原始 XML 字节。
- stderr：NDJSON 进度/告警/调试；`--quiet`/`--no-progress` 可抑制。
- 退出码：`0` 成功；`1` 内部错误；`2` 参数/命令未实现；`3` 配置缺失/环境/鉴权；
  `4` 网络/HTTP/API；`5` 响应/文件/数据库解析；`6` 资源不存在；`7` SQL 守卫拒绝；
  `8` 部分成功；`9` 反编译超时；`130` 取消。

## 标准工作流

1. `env test` 验证环境与鉴权。
2. `sql preset` 检索元数据标识（候选多个时显式选择）。
3. `metadata form --form <表单标识>`（内部解析实体标识并合并实体）；或直接
   `metadata entity --entity <实体标识>`。
4. 从实体文档 `storage.dbRoute` 取路由，执行 `sql query` 只读查询。
5. 需要类信息：`lib init`（首次）→ `lib find` → `lib source`。

## 参考资料（按需读取）

| 文件 | 何时读取 |
|---|---|
| `references/examples.md` | 需要某条命令的完整用法与实测输出（命令/结果/说明）时优先查阅 |
| `references/cli-usage.md` | 需要完整命令参数、配置字段、错误码细节时 |
| `references/api-script.md` | 需要扩展 API（AI-Tool，即 `sql_api_url` 指向的接口）请求/响应格式时 |
| `references/db-table-structure.md` | 按数据库类型（Oracle/PG/MySQL/达梦/SQL Server）生成表结构查询 SQL 时 |
| `references/db-index.md` | 按数据库类型生成索引查询 SQL 时 |

表结构/索引知识库要点：先确定数据库类型与 dbType，再匹配对应 SQL 模板（保留 `?`
占位符与表名大小写规则）；`dbRoute` 必须由调用方提供，不得推断或伪造。这些模板面向
AI-Tool 接口（由执行层绑定参数）；若改用 `cosmic.exe sql query` 执行，须先把 `?`
替换为经校验的内联字面量（工具拒绝占位符）。

## 常见错误

| 错误 | 处理 |
|---|---|
| `CONFIG_NOT_FOUND` / exit 3 | 先运行 init-config.ps1 并填写配置 |
| `ENV_NOT_FOUND` / `ENV_NOT_SELECTED` | `env list` 查看可用环境，或用 `--env` 指定 |
| `SQL_REJECTED` / exit 7 | 改为单条 SELECT/WITH，去掉 `?` 占位符与非只读关键字 |
| `SQL_API_URL_MISSING` | 环境未配置 `sql_api_url`，用 `env add` 或手动补充 |
| `METADATA_NOT_FOUND` | 表单元数据缺少根 `EntityId`；检查实体绑定或改用 `--format xml` |
| `LOCAL_FILE_READ_FAILED` / exit 5 | 检查 `--file` 路径是否存在且可读 |
| `LIB_DB_NOT_INITIALIZED` | 先执行 `lib init` |
| `LIB_CLASS_NOT_FOUND` | `lib sync` 后重试；确认 FQCN（内部类保留 `$`） |
| `LIB_CLASS_AMBIGUOUS` / `JAR_NOT_FOUND` | 用 `--jar-id`/`--jar-name` 限定 |
| `DECOMPILER_UNAVAILABLE` | 检查 `javaPath` 可用且 `tools/cfr.jar` 存在 |

## 安全约束

- SQL 仅允许只读语句，不要尝试绕过守卫。
- 凭据可存于本地配置，但不得写入日志或输出到日志/错误信封中。
- 工具不提供跳过 TLS 校验的选项；domain 必须包含 `/ierp`。
