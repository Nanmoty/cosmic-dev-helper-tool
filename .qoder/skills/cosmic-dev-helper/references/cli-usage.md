# cosmic CLI 参考

金蝶云苍穹开发辅助工具（Windows x64 命令行）。

覆盖能力：环境配置与验证、工作区绑定、远程/本地元数据获取（统一 JSON 文档）、
只读 SQL 查询与预置查询、Lib（JAR）索引检索与源码获取（sources.jar / CFR 反编译）。

> **平台限制**：仅支持 Windows 10/11 x64。不提供 Linux/macOS 支持。

---

## 1. 配置

工具目录解析顺序：`COSMIC_HOME` → 从 `cosmic.exe` 所在目录向上查找含
`config/config.json` 的目录 → 可执行文件目录。

### 1.1 `config/config.json`（全局）

| 字段 | 必填 | 说明 |
|---|---|---|
| `user` | 是 | 登录用户名；可被环境级覆盖 |
| `appId` | 是 | 应用 id；可被环境级覆盖 |
| `appSecret` | 是 | 应用密钥；可被环境级覆盖 |
| `tokenExpireSeconds` | 否 | 本地 token 有效期（默认 7200），实际取与服务端 `expire_time` 的较小值 |
| `defaultEnv` | 否 | 默认环境 id |
| `threads` | 否 | Lib 扫描线程数；`0` = 自动（1~8） |
| `httpTimeoutSeconds` | 否 | HTTP 超时（默认 60 秒） |
| `javaPath` | 否 | java 可执行文件（默认 `java`，可用绝对路径） |
| `cfrJar` | 否 | CFR jar 路径（相对工具目录或绝对路径，默认 `tools/cfr.jar`） |
| `maxNestedJarDepth` | 否 | 嵌套 jar 最大层数（默认 3） |

### 1.2 `config/environments.json`（环境列表）

| 字段 | 必填 | 说明 |
|---|---|---|
| `id` | 是 | 环境唯一标识 |
| `name` | 是 | 环境显示名 |
| `domain` | 是 | 苍穹地址，必须包含 `/ierp`（HTTP 会给出不安全警告） |
| `sql_api_url` | 否 | SQL API 路径；缺省时 `sql` 命令不可执行，`env test` 跳过 SQL 验证 |
| `user` / `appId` / `appSecret` | 否 | 环境级覆盖全局凭据 |
| `tenantid` | 是 | 租户 id |
| `accountId` | 是 | 账套 id |
| `lib_dir` | 否 | JAR 根目录（绝对路径，支持 `/` 分隔） |

### 1.3 `config/workspaces-registry.json`（可选）

```json
[ { "id": "cmhk_uat", "path": "D:/Kingdee/Project/Merchants/mservice-cosmic" } ]
```

### 1.4 环境选择优先级

1. `--env <id>` 参数
2. 环境变量 `COSMIC_ENV`
3. 工作区（`--workspace` / `COSMIC_WORKSPACE`）在注册表中的反查
4. `config.json` 的 `defaultEnv`
5. 配置中唯一的环境

仍无法确定时返回 `ENV_NOT_SELECTED`，不会静默选择第一个环境。

### 1.5 环境变量

| 变量 | 作用 |
|---|---|
| `COSMIC_HOME` | 覆盖工具目录 |
| `COSMIC_CONFIG` | 覆盖 `config.json` 路径 |
| `COSMIC_ENV` | 指定环境 id |
| `COSMIC_WORKSPACE` | 指定工作区路径 |
| `COSMIC_LOG_LEVEL` | 日志级别（`error`/`warn`/`info`/`debug`） |

---

## 2. 输出协议

### 2.1 信封结构

成功：

```json
{
  "success": true,
  "data": { },
  "error": null,
  "execution": {
    "command": "env.test",
    "requestId": "01J...",
    "durationMs": 123,
    "toolVersion": "0.1.0",
    "env": "cmhk_uat"
  }
}
```

失败：`success=false`，`data={}`，`error={code,message,details,hint}`，
`execution.env` 不涉及环境时为 `null`。

**唯一例外**：`metadata form|entity|local --format xml` 且未指定 `--output` 时，
stdout 直接输出原始 XML 字节（失败仍为 JSON 信封）。

### 2.2 stderr（NDJSON）

```json
{"type":"progress","stage":"lib.scan","current":32,"total":128,"jar":"cas-api.jar"}
{"type":"warning","code":"JAR_CORRUPT","message":"...","path":"..."}
```

`--quiet` / `--no-progress` 抑制 progress；`--verbose` 增加 debug 行。
stderr 不输出源码、SQL 结果行与 token。

### 2.3 `--output`

- JSON 类命令：把完整成功信封写入文件，同时 stdout 打印信封。
- `--format xml`：把 XML 写入文件，stdout 打印 `{"output","bytes","format"}` 摘要。

### 2.4 退出码

| 码 | 含义 |
|---|---|
| `0` | 成功 |
| `1` | 未分类内部错误/panic |
| `2` | 参数错误/格式冲突/规划命令未实现 |
| `3` | 配置缺失/环境未初始化/鉴权配置错误 |
| `4` | 网络/HTTP/API 错误 |
| `5` | 响应/文件/数据库解析错误 |
| `6` | 资源不存在（元数据/类/本地文件） |
| `7` | 安全守卫拒绝（SQL 非只读/占位符） |
| `8` | 部分成功（部分 jar 损坏被跳过，结果仍返回） |
| `9` | 超时/取消（HTTP 超时归 4；CFR 进程超时归 9） |
| `130` | Ctrl-C |

---

## 3. 命令参考

全局参数（所有子命令可用）：

```
--env <id>       指定环境
--workspace <p>  指定工作区
--output <p>     输出到文件
--config <p>     指定 config.json
--verbose        debug 日志到 stderr
--quiet          不输出进度
--no-progress    不输出进度（CI）
```

### 3.1 `env`：环境管理

| 命令 | 说明 |
|---|---|
| `env init` | 仅创建缺失的配置文件，返回 `data:{}` |
| `env add ...` | 先验证（鉴权→元数据→SQL），全部通过后写入；返回 `{env,saved}` |
| `env list` | 输出 `data.environments[]`（含 `default`） |
| `env show --id <id>` | `data` 为环境配置对象（凭据原样回显，无运行时 token） |
| `env test --id <id>` | 返回 `env/appToken/accessToken/metadata/sql` 状态 |
| `env remove/default` | 规划命令，返回 `COMMAND_NOT_IMPLEMENTED`（exit 2） |

`env add` 参数：`--id --name --domain --account-id --tenantid` 必填；
`--app-id --app-secret --user --sql-api-url --lib-dir --set-default` 可选。

### 3.2 `workspace`：工作区管理

| 命令 | 说明 |
|---|---|
| `workspace list` | 输出 `data.workspaces[]`（id/path） |
| `workspace show --path <p>` | 返回 `{"workspace":{"id","path"}}`；未注册 `WORKSPACE_NOT_FOUND` |
| `workspace add --id <env> --path <p>` | 环境与目录须存在；成功返回同上 |
| `workspace remove/scan` | 规划命令，返回 `COMMAND_NOT_IMPLEMENTED`（exit 2） |

### 3.3 `metadata`：元数据

| 命令 | 来源 | 环境要求 |
|---|---|---|
| `metadata form --form <标识>` | 远程表单 + 其实体 | 必须 `--env` 或 `--workspace` |
| `metadata entity --entity <标识>` | 远程实体 | 必须 `--env` 或 `--workspace` |
| `metadata local --file <路径>` | 本地文件 | 不依赖环境 |

通用参数：`--format json`（默认）| `xml`；`--output <path>`（JSON 写完整信封，
`--format xml` 写原始 XML 并返回文件摘要，行为与 `lib` 一致）。

**form 流程**：取表单 XML → 只从根节点 `FormMetadata/EntityId` 解析实体标识 →
取实体 XML → 合并为一篇统一文档。根节点缺少 `EntityId` 返回 `METADATA_NOT_FOUND`。

**entity**：按传入实体标识直接获取，不再推导。

**local**：按根节点自动分派，支持 `FormMetadata` / `EntityMetadata` /
`DeployMetadata`（`.dym`）；其他根节点返回 `CONFIG_INVALID`（含 `rootTag`）。
部署文件把同 `Number` 的表单/实体设计配对，合并子文档挂在表单设计项；
无法挂入控件树的扩展控件保留在 `pages[].orphanControls`（含 `parentId`、
`xmlAttributes`）。

**统一 JSON 顶层字段**：

| 字段 | 说明 |
|---|---|
| `docId` | 表单取根节点 `Key`；实体取 `Key` 或 `Id`；部署取首个设计 `Number` |
| `meta` | `sources/schemaVersion/truncated/stats/views` |
| `identity` | 元数据标识与版本信息 |
| `classification` | `domain/role/views/hasEntityLayer/hasLayout` |
| `businessObjects` | 实体层：主实体/单据体/子单据体、字段、操作、权限、规则 |
| `pages` | 表单层：页面、控件树、属性、数据绑定、页面-实体关联 |
| `relations` | 控件/字段/扩展关联 |
| `extensions` | 扩展元素 |
| `deploy` | 部署文档：部署头信息与 `designs[]` |

数据库路由取 `data.businessObjects[].storage.dbRoute`。

**标识检索流程**：`sql preset --type getMetaInfoByNumberOrNameLike` 返回候选 →
显式选择（不默认取第一条）→ `metadata form` → 解析实体标识 → `metadata entity`。
不得用扩展标识或布局标识代替实体元数据标识。

### 3.4 `sql`：查询

`sql query --db-route <route> (--sql <text> | --file <path>) [--dry-run]`

- `--db-route` 必填，工具不自动推断；取自实体文档 `storage.dbRoute`。
- `--sql` 与 `--file` 互斥且必填其一；`--dry-run` 只做守卫与路由校验（无需环境）。
- 结果字段：`dbRoute/sql/rowCount/columns/rows/api/elapsedMs`。
- `--output <path>` 与 `lib` 一致：把完整成功信封写入文件，stdout 仍打印信封。

只读守卫（拒绝时 `SQL_REJECTED`，exit 7）：仅首关键字 `SELECT`/`WITH`；
拒绝 DML/DDL、多语句、`?` 占位符（`SQL_PLACEHOLDER_NOT_SUPPORTED`）、
`INTO/OUTFILE/LOAD_FILE`、`FOR UPDATE`、`SLEEP/BENCHMARK/WAITFOR`、`sp_`/`xp_` 等；
字符串与注释内的关键字不误判。

`sql preset --type <type> --keyword <text>`：当前类型
`getMetaInfoByNumberOrNameLike`；结果字段 `presetType/keyword/rowCount/columns/
rows/api/elapsedMs`，单对象结果归一化为单元素数组。

### 3.5 `lib`：JAR 索引与源码

索引数据库：`db/{env}_lib.db`（SQLite，按环境隔离）。

| 命令 | 说明 |
|---|---|
| `lib init [--force]` | 建索引；已存在返回 `LIB_DB_EXISTS`；`--force` 删除重建 |
| `lib sync [--preview]` | 增量同步；`--preview` 只输出差异不写库 |
| `lib find --class <名> [--package <p>] [--jar-name <j>]` | 查找类；多匹配 `ambiguous=true` |
| `lib source --class <名> [--jar-id <id>｜--jar-name <j>] [--force]` | 获取源码 |
| `lib methods/fields/hierarchy/references/annotations/dependencies` | 规划命令（exit 2） |

`lib init` 输出：`dbPath/env/rootPath/jarCount/classCount/nestedJarCount/
skippedJarCount/durationMs`；`skippedJarCount > 0` 时 exit 8。

`lib sync` 输出：`added/updated/removed/unchanged`、对应 jar 相对路径列表、
`jarList[]`（`catalog/jarName/sha256/oldSha256/updateTime`）、`classCount/
cacheInvalidated/preview/skippedJarCount/durationMs`。

`lib find` 匹配项：`className/simpleName/packageName/jarId/jarName/jarPath/
relativePath/jarSha256/nestedDepth/classEntry/sourceStatus/projectSourcePath`；
未命中 `LIB_CLASS_NOT_FOUND`（exit 6）。

`lib source` 顺序：项目源码 → 缓存（jar SHA 校验）→ sources.jar → CFR
（超时 120s，成功写缓存）。输出 `className/packageName/source/sourceInfo`，
`sourceInfo` 含 `sourceType/jarId/jarName/jarSha256/classEntry/sourcePath/
cached/totalLines/returnedLines/truncated`。`--jar-id` 与 `--jar-name` 互斥；
jar id 不存在返回 `JAR_NOT_FOUND`。

---

## 4. 典型工作流

```powershell
cosmic env test --id cmhk_uat
cosmic sql preset --type getMetaInfoByNumberOrNameLike --keyword barcode --env cmhk_uat
cosmic metadata form --form pc_devportal_main --env cmhk_uat
cosmic metadata entity --entity <实体标识> --env cmhk_uat
cosmic sql query --db-route sys --sql "SELECT fid,fnumber FROM t_sec_user WHERE fid = 1;"
cosmic lib init
cosmic lib sync --preview
cosmic lib find --class IDataModel
cosmic lib source --class kd.bos.entity.datamodel.IDataModel
```

---

## 5. 常见错误

| 错误 | 处理 |
|---|---|
| exit 3，`CONFIG_NOT_FOUND` | 缺少 `config/config.json`；先 `cosmic env init` 或复制示例填写 |
| exit 3，`ENV_NOT_FOUND` / `ENV_NOT_SELECTED` | `env list` 查看，或用 `--env`/`--workspace` 指定 |
| `CONFIG_INVALID_DOMAIN` | domain 必须包含 `/ierp` |
| `SQL_API_URL_MISSING` | 环境未配置 `sql_api_url`；`env add` 或手动补充 |
| exit 7，`SQL_REJECTED` / `SQL_PLACEHOLDER_NOT_SUPPORTED` | 改单条 SELECT/WITH；`?` 换成内联字面量 |
| `LIB_DB_EXISTS` | 增量用 `lib sync`，重建用 `lib init --force` |
| `LIB_DB_NOT_INITIALIZED` | 先执行 `cosmic lib init` |
| `LIB_DIR_MISSING` | 环境未配置 `lib_dir` 或路径不存在 |
| exit 8，`PARTIAL_SUCCESS` | 部分 jar 损坏被跳过；检查 stderr `JAR_CORRUPT` 等告警 |
| `DECOMPILER_UNAVAILABLE` / `DECOMPILE_TIMEOUT` | 检查 `javaPath`、`cfrJar`；或提供 sources.jar |
| `LIB_CLASS_NOT_FOUND` | 先 `lib init/sync`；确认 FQCN（内部类保留 `$`） |
| `LIB_CLASS_AMBIGUOUS` / `JAR_NOT_FOUND` | 用 `--jar-id`/`--jar-name` 限定 |
| `WORKSPACE_NOT_FOUND` | `cosmic workspace add` 注册 |
| `METADATA_NOT_FOUND` | 表单元数据缺少根 `EntityId`；检查实体绑定或改用 `--format xml` |
| `LOCAL_FILE_READ_FAILED` | `--file` 路径不存在或不可读（exit 5） |
| `UNSUPPORTED_METADATA_ROOT` / `CONFIG_INVALID` | 本地文件不是受支持的三种根节点；检查 `rootTag` |
| `COMMAND_NOT_IMPLEMENTED` | 调用了保留的规划命令（exit 2） |

---

## 6. 安全说明

- 配置文件允许明文保存凭据（本地使用要求），但日志、stderr、错误信封中
  **永不**出现 token / Cookie / appSecret。
- token 仅保存在内存；刷新在 HTTP 301/302/307/308/401 时自动进行一次。
- SQL 工具仅允许只读语句；服务端仍建议使用只读数据库账号。
- SQL 文本仅在 `--verbose` 时写入日志，且截断至 2KB。
- 不提供跳过 TLS 校验的选项。
- `env show` 按使用者要求原样显示配置，注意终端共享场景。
