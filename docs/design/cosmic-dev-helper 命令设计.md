# cosmic-dev-helper 命令参考与设计规范

> 本文以现有 `cosmic-dev-helper` 命令和已提供的执行示例为基础整理。

## 1. 工具定位

`cosmic-dev-helper` 是面向金蝶云苍穹开发环境的本地命令行工具，负责连接开发环境、关联本地项目、获取元数据、执行 SQL 查询，以及建立 JAR / Class 索引并获取源码，为开发人员和 AI Agent 提供统一的开发信息入口。

核心功能域：

| 模块        | 职责                     | 当前能力                                     |
| ----------- | ------------------------ | -------------------------------------------- |
| `env`       | 开发环境配置与连通性验证 | 初始化、列出、查看、新增/更新、验证环境      |
| `workspace` | 项目目录与环境关联       | 列出、查看、新增/更新工作区                  |
| `metadata`  | 苍穹元数据获取           | 远程表单、远程实体、本地元数据               |
| `sql`       | 数据库查询               | 自定义 SQL、SQL 文件、预置 SQL               |
| `lib`       | JAR 索引与源码获取       | 初始化、增量同步、同步预览、类查找、源码获取 |

设计目标：

1. 为开发人员提供稳定、可组合的命令行接口。
2. 为 AI Agent 提供结构化、可判定、可追踪的工具调用结果。
3. 以元数据和 SDK / JAR 源码为基础，逐步形成苍穹开发知识上下文。
4. 保持命令职责单一，复杂开发任务通过多个基础命令组合完成，必要时再提供聚合命令。

## 2. 安装目录与配置文件

### 2.1 目录结构

发布包结构：

```text
cosmic-dev-helper/
├── cosmic-dev-helper.exe
├── cosmic-dev-helper使用文档.md
├── LICENSE
└── THIRD-PARTY-NOTICES.md
```

说明：

- `cosmic-dev-helper.exe`：命令行程序。
- `cosmic-dev-helper使用文档.md`：使用文档。
- `config/` 与 `db/` 不随发布包分发，由命令在工具目录生成：
  - `config/config.json`：全局配置（`env init` 生成）。
  - `config/environments.json`：环境配置列表（`env init` 生成）。
  - `config/workspaces-registry.json`：工作区与环境的关联配置（`env init` 生成）。
  - `db/`：各环境对应的 Lib 索引数据库（`{env_id}-lib.db`，`lib init` 生成）及相关缓存。

### 2.2 config.json：全局配置

| 参数                 | 类型    | 必填 | 默认值 | 说明                                                                   |
| -------------------- | ------- | ----:| ------ | ---------------------------------------------------------------------- |
| `user`               | string  | 是   | -      | 登录用户名，可被环境级配置覆盖                                         |
| `appId`              | string  | 是   | -      | 应用 ID，可被环境级配置覆盖                                            |
| `appSecret`          | string  | 是   | -      | 应用密钥，可被环境级配置覆盖                                           |
| `tokenExpireSeconds` | integer | 否   | `7200` | 本地 Token 有效期；实际有效期取本地配置与服务端 `expire_time` 的较小值 |
| `defaultEnv`         | string  | 否   | 空     | 默认环境 ID                                                            |
| `threads`            | integer | 否   | `0`    | Lib 扫描线程数；`0` 表示自动选择，自动范围为 1～8                      |
| `httpTimeoutSeconds` | integer | 否   | `60`   | HTTP 请求超时时间，单位秒                                              |
| `maxNestedJarDepth`  | integer | 否   | `3`    | 嵌套 JAR 最大扫描层数                                                  |

示例：

```json
{
  "user": "<登录用户>",
  "appId": "demo_app",
  "appSecret": "<应用密钥>",
  "tokenExpireSeconds": 7200,
  "defaultEnv": "",
  "threads": 0,
  "httpTimeoutSeconds": 60,
  "maxNestedJarDepth": 3
}
```

### 2.3 environments.json：环境配置

`environments.json` 是 JSON 数组，每个元素代表一个苍穹环境。

| 参数          | 类型   | 必填 | 说明                                                                   |
| ------------- | ------ | ----:| ---------------------------------------------------------------------- |
| `id`          | string | 是   | 环境唯一标识，也是命令中 `--env` 使用的值                              |
| `name`        | string | 是   | 环境显示名称                                                           |
| `domain`      | string | 是   | 苍穹服务地址                                                           |
| `sql_api_url` | string | 否   | SQL API 路径；未配置时，`sql query` 不可执行，`env test` 跳过 SQL 验证 |
| `user`        | string | 否   | 环境级登录用户名，覆盖全局 `user`                                      |
| `appId`       | string | 否   | 环境级应用 ID，覆盖全局 `appId`                                        |
| `appSecret`   | string | 否   | 环境级应用密钥，覆盖全局 `appSecret`                                   |
| `tenantid`    | string | 是   | 租户 ID                                                                |
| `accountId`   | string | 是   | 账套 ID                                                                |
| `lib_dir`     | string | 否   | JAR 根目录，建议使用绝对路径；支持 `/` 分隔符                          |

示例：

```json
[
  {
    "id": "demo_uat",
    "name": "示例UAT",
    "domain": "https://example.com/ierp",
    "sql_api_url": "/kapi/v2/<app>/<api>",
    "user": "<登录用户>",
    "appId": "demo_app",
    "appSecret": "<应用密钥>",
    "tenantid": "<租户ID>",
    "accountId": "<账套ID>",
    "lib_dir": "D:/Kingdee/Project/example/lib"
  }
]
```

### 2.4 workspaces-registry.json：工作区注册表

该文件维护环境 ID 与本地项目路径的关联。

| 参数   | 类型   | 必填 | 说明                                       |
| ------ | ------ | ----:| ------------------------------------------ |
| `id`   | string | 是   | 环境 ID，关联 `environments.json` 中的环境 |
| `path` | string | 是   | 本地项目绝对路径                           |

示例：

```json
[
  {
    "id": "demo_uat",
    "path": "D:/Kingdee/Projects/demo/app"
  }
]
```

### 2.5 配置解析与覆盖规则

**优化规范：** 建议统一按以下顺序解析环境：

1. 命令显式传入 `--env`。
2. 命令传入 `--workspace`，根据工作区注册表解析关联环境。
3. 使用 `config.json` 中的 `defaultEnv`。
4. 仍无法确定时，返回明确错误，不应静默选择第一个环境。

环境凭据字段的覆盖关系：环境级字段有有效值时优先使用环境级配置，否则回退全局配置。`tenantid`、`accountId`、`domain` 等环境属性不从全局配置继承。

> 上述优先级是建议统一的行为规范；如当前程序实现不同，应先确认实现，再决定是否调整程序。

## 3. 命令使用约定

### 3.1 命令基本格式

```bash
cosmic-dev-helper <module> <action> [options]
```

模块：`env`、`workspace`、`metadata`、`sql`、`lib`。

### 3.2 参数命名

**优化规范：** 新增参数统一使用 kebab-case，例如：

- `--env`
- `--workspace`
- `--db-route`
- `--sql`
- `--jar-id`
- `--jar-name`
- `--class`

为兼容已有调用，旧版本已支持的驼峰参数（如 `--jarName`、`--jarId`）可在过渡期保留别名；是否已经兼容需以程序实现为准。文档中的新示例统一使用 kebab-case。

### 3.3 环境与工作区参数

| 参数                 | 适用范围             | 说明                               |
| -------------------- | -------------------- | ---------------------------------- |
| `--env <id>`         | 需要远程环境的命令   | 指定环境 ID                        |
| `--workspace <path>` | 支持工作区解析的命令 | 指定本地工作区路径，并解析关联环境 |

`metadata` 命令当前要求 `--env` 和 `--workspace` 至少传入一个。其他命令是否支持这两个参数，应以各命令定义为准。

### 3.4 输出约定

- 默认输出 JSON，便于人工阅读和 Agent 解析。
- 标准输出只输出命令结果；诊断日志、进度信息建议输出到标准错误。
- JSON 字段名保持稳定，不因展示需要随意变更。
- `--output <path>` 为全局参数：JSON 类命令把完整成功信封写入文件，stdout 仍打印信封；
  `metadata --format xml` 把原始 XML 写入文件，stdout 返回 `{output,bytes,format}` 摘要。
  该行为对 `metadata`、`sql`、`lib` 一致。
- `--output-summary` 为全局参数：JSON 类命令配合 `--output` 时，stdout 仅打印
  `{output,bytes,format:"json"}` 摘要信封，文件保留完整信封。
- 命令失败且指定 `--output` 时，错误信封同样写入该文件；stdout 仍打印错误信封并返回对应退出码。
- `source` 等大文本字段应明确说明可能返回较大内容；后续可规划文件输出或分页读取能力。

## 4. 统一响应结构

### 4.1 推荐响应结构

**优化规范：** 建议统一采用以下结构：

```json
{
  "success": true,
  "data": {},
  "error": null,
  "execution": {
    "command": "metadata.form",
    "requestId": "01M8TYR2R17ES16FGG6TFSFCP5",
    "durationMs": 120,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

### 4.2 顶层字段

| 字段        | 类型                           | 必填 | 说明                                                |
| ----------- | ------------------------------ | ----:| --------------------------------------------------- |
| `success`   | boolean                        | 是   | 命令是否成功                                        |
| `data`      | object / array / string / null | 是   | 业务数据；具体类型由命令定义，不能统一限定为 object |
| `error`     | object / null                  | 是   | 失败时返回错误对象；成功时为 `null`                 |
| `execution` | object                         | 是   | 命令执行元信息                                      |

### 4.3 error 对象

| 字段      | 类型   | 必填 | 说明                               |
| --------- | ------ | ----:| ---------------------------------- |
| `code`    | string | 是   | 稳定的错误码，供程序判断           |
| `message` | string | 是   | 面向开发人员的错误描述             |
| `details` | object | 是   | 结构化错误详情；无详情时为空对象   |
| `hint`    | string | 是   | 建议的处理方式；无建议时为空字符串 |

失败示例：

```json
{
  "success": false,
  "data": {},
  "error": {
    "code": "LIB_CLASS_AMBIGUOUS",
    "message": "发现多个同名类",
    "details": {
      "className": "IDataModel",
      "matchCount": 4
    },
    "hint": "请根据 packageName、jarName 选择目标类"
  },
  "execution": {
    "command": "lib.find",
    "requestId": "01M8TYVXPSV53CVS3TEH5BFBGS",
    "durationMs": 31,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

### 4.4 execution 对象

| 字段          | 类型          | 必填 | 说明                                     |
| ------------- | ------------- | ----:| ---------------------------------------- |
| `command`     | string        | 是   | 实际执行的命令标识，如 `lib.find`        |
| `requestId`   | string        | 是   | 请求唯一标识，用于日志关联和问题追踪     |
| `durationMs`  | number        | 是   | 本次命令总耗时，单位毫秒                 |
| `toolVersion` | string        | 是   | 工具版本号                               |
| `env`         | string / null | 是   | 实际使用的环境 ID；不涉及环境时为 `null` |

**规范说明：**

- `execution` 统一为必填，避免文档中“可选”与示例不一致。
- `durationMs` 只在 `execution` 中保留。业务数据中如确实存在阶段耗时，应使用有明确含义的字段，例如 `scanDurationMs`。
- `data` 类型由命令定义。原始元数据返回 JSON 字符串、XML 字符串或结构化对象时，应在对应命令章节说明。
- 成功时 `error` 为 `null`；失败时 `error` 为对象。
- 无环境上下文时 `execution.env` 为 `null`，不要省略字段。

### 4.5 建议错误码

**优化规范：** 错误码应稳定、可枚举，并避免让 Agent 通过解析 `message` 判断错误类型。

| 错误码                   | 适用场景               | 处理建议                             |
| ------------------------ | ---------------------- | ------------------------------------ |
| `CONFIG_NOT_FOUND`       | 配置文件不存在         | 执行 `env init`                      |
| `CONFIG_INVALID`         | 配置文件格式或字段错误 | 根据 `details` 修正配置              |
| `ENV_NOT_FOUND`          | 环境 ID 不存在         | 检查 `env list` 结果                 |
| `ENV_CONNECTION_FAILED`  | 环境连接失败           | 检查 domain、网络和超时配置          |
| `ENV_AUTH_FAILED`        | 鉴权失败               | 检查用户及应用凭据                   |
| `METADATA_NOT_FOUND`     | 元数据不存在           | 检查元数据标识或环境                 |
| `SQL_EXECUTION_FAILED`   | SQL 执行失败           | 检查 SQL、数据库路由和服务端错误     |
| `SQL_PERMISSION_DENIED`  | SQL 权限不足           | 检查当前应用及数据库权限             |
| `LIB_DB_NOT_INITIALIZED` | Lib 数据库未初始化     | 执行 `lib init`                      |
| `LIB_DB_EXISTS`          | 初始化时数据库已存在   | 使用已有数据库或确认后执行 `--force` |
| `LIB_CLASS_NOT_FOUND`    | 类不存在               | 检查类名和 JAR 索引                  |
| `LIB_CLASS_AMBIGUOUS`    | 简单类名匹配多个结果   | 使用全限定名或 JAR 条件缩小范围      |
| `LIB_SOURCE_NOT_FOUND`   | 无法获取类源码         | 检查索引、JAR 和反编译结果           |
| `INTERNAL_ERROR`         | 未分类的内部错误       | 根据 requestId 查看日志              |

> 错误码表属于建议规范，不代表当前版本已经实现全部错误码。新增错误码时应同步更新命令文档和机器可读 Schema。

## 5. env：环境管理

### 5.1 命令总览

| 命令                    | 能力                   | 状态                                              |
| ----------------------- | ---------------------- | ------------------------------------------------- |
| `env init`              | 初始化配置文件         | 现有能力                                          |
| `env list`              | 列出环境               | 现有能力                                          |
| `env show --id <id>`    | 查询环境配置           | 现有能力                                          |
| `env add`               | 新增或更新环境         | 现有能力                                          |
| `env test --id <id>`    | 验证鉴权、元数据和 SQL | 现有能力                                          |
| `env remove --id <id>`  | 删除环境               | 规划能力                                          |
| `env default --id <id>` | 设置默认环境           | 规划能力；当前可通过 `env add --set-default` 设置 |

### 5.2 初始化配置

在 `cosmic-dev-helper.exe` 所在目录的 `config/` 下创建 `config.json`、`environments.json` 和 `workspaces-registry.json`。

```bash
cosmic-dev-helper env init
```

成功结果示例：

```json
{
  "success": true,
  "data": {},
  "error": null,
  "execution": {
    "command": "env.init",
    "requestId": "01M8TYGQH4HS9AX4X5ABFWFY5P",
    "durationMs": 2,
    "toolVersion": "0.1.0",
    "env": null
  }
}
```

### 5.3 列出环境

```bash
cosmic-dev-helper env list
```

`data.environments` 返回环境配置列表。原始示例包含 `id`、`name`、`domain`、`sql_api_url`、凭据、租户、账套及 `lib_dir` 等字段。

### 5.4 查询环境

```bash
cosmic-dev-helper env show --id demo_uat
```

返回指定环境的完整配置对象，结构与 `environments.json` 中对应元素一致。

### 5.5 新增或更新环境

```bash
cosmic-dev-helper env add \
  --id demo_uat \
  --name "示例UAT" \
  --domain "https://example.com/ierp" \
  --account-id "<账套ID>" \
  --tenantid "<租户ID>" \
  --app-id demo_app \
  --app-secret "<应用密钥>" \
  --user "<登录用户>" \
  --sql-api-url "/kapi/v2/<app>/<api>" \
  --lib-dir "D:/Kingdee/Project/example/lib" \
  --set-default
```

说明：

- `--id` 用于确定新增或更新的环境。
- `--set-default` 表示将该环境设置为默认环境。
- 新增/更新行为应以 `id` 为唯一匹配依据。
- 参数名称中的连字符形式是推荐文档规范；当前程序是否同时支持 `--account-id`、`--app-id` 等写法，需要按实际 CLI 参数解析实现确认。

### 5.6 环境验证

```bash
cosmic-dev-helper env test --id demo_uat
```

当前验证流程包含：

1. 应用 Token 获取。
2. Access Token 获取。
3. 元数据接口验证。
4. SQL 接口验证；未配置 `sql_api_url` 时按现有配置说明跳过 SQL 验证。

结果示例：

```json
{
  "success": true,
  "data": {
    "env": "demo_uat",
    "appToken": "ok",
    "accessToken": "ok",
    "metadata": "ok",
    "sql": "ok"
  },
  "error": null,
  "execution": {
    "command": "env.test",
    "requestId": "01M8TYKRV24F5DN01ZTYVMV729",
    "durationMs": 10218,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

### 5.7 删除环境（规划）

删除指定环境配置。删除前应校验环境是否存在；如果该环境仍被工作区引用，应返回明确的引用信息，避免产生失效的工作区关联。删除默认环境时，应要求用户先设置新的默认环境，或同步清空 `defaultEnv`。

命令：

```bash
cosmic-dev-helper env remove --id demo_uat
```

成功结果示例：

```json
{
  "success": true,
  "data": {
    "removed": true,
    "environment": {
      "id": "demo_uat",
      "name": "示例UAT"
    }
  },
  "error": null,
  "execution": {
    "command": "env.remove",
    "requestId": "01M8TYR2R17ES16FGG6TFSLAP5",
    "durationMs": 3,
    "toolVersion": "0.1.0",
    "env": null
  }
}
```

### 5.8 设置默认环境（规划）

将指定环境设置为全局默认环境，更新 `config.json` 中的 `defaultEnv`。设置前必须确认环境 ID 已存在。

命令：

```bash
cosmic-dev-helper env default --id demo_uat
```

成功结果示例：

```json
{
  "success": true,
  "data": {
    "defaultEnv": "demo_uat",
    "environment": {
      "id": "demo_uat",
      "name": "示例UAT"
    }
  },
  "error": null,
  "execution": {
    "command": "env.default",
    "requestId": "01M8TYR2R17ES16FGG6TFSLAP5",
    "durationMs": 2,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

## 6. workspace：工作区管理

### 6.1 命令总览

| 命令                                    | 能力               | 状态     |
| --------------------------------------- | ------------------ | -------- |
| `workspace list`                        | 列出已注册工作区   | 现有能力 |
| `workspace show --path <path>`          | 查询工作区关联环境 | 现有能力 |
| `workspace add --id <id> --path <path>` | 新增或更新工作区   | 现有能力 |
| `workspace remove --path <path>`        | 删除工作区关联     | 规划能力 |

### 6.2 列出工作区

```bash
cosmic-dev-helper workspace list
```

返回 `data.workspaces`，每项包含环境 `id` 和本地项目 `path`。

### 6.3 查询工作区

```bash
cosmic-dev-helper workspace show --path "D:/Kingdee/Projects/demo/app"
```

返回该路径对应的工作区信息及关联环境 ID。

### 6.4 新增或更新工作区

```bash
cosmic-dev-helper workspace add \
  --id demo_uat \
  --path "D:/Kingdee/Projects/demo/app"
```

**规划能力：** `workspace scan` 可识别项目根目录、`datamodel`、`src`、`lib`、`metadata` 等目录，并输出项目结构信息。该能力应只负责识别，不应擅自修改项目文件。

### 6.5 删除工作区（规划）

从工作区注册表中删除指定工作区关联。该命令只移除 `workspaces-registry.json` 中的注册记录，不删除磁盘上的项目目录，也不修改项目文件。

命令：

```bash
cosmic-dev-helper workspace remove --path "D:/Kingdee/Projects/demo/app"
```

成功结果示例：

```json
{
  "success": true,
  "data": {
    "removed": true,
    "workspace": {
      "id": "demo_uat",
      "path": "D:/Kingdee/Projects/demo/app"
    }
  },
  "error": null,
  "execution": {
    "command": "workspace.remove",
    "requestId": "01M8TYR2R17ES16FGG6TFSLAP5",
    "durationMs": 2,
    "toolVersion": "0.1.0",
    "env": null
  }
}
```

## 7. metadata：元数据

### 7.1 支持范围

Metadata 模块只负责获取和解析元数据，保留三个基础命令，不单独提供元数据搜索、关联查询、树形转换或差异比较命令。

| 命令              | 能力                     | 状态     |
| ----------------- | ------------------------ | -------- |
| `metadata form`   | 获取远程表单/页面元数据  | 现有能力 |
| `metadata entity` | 获取远程实体元数据       | 现有能力 |
| `metadata local`  | 读取并解析本地元数据文件 | 现有能力 |

**统一输出约定：**

- 默认返回 JSON 树形结构，不返回平铺结构。
- `--format` 默认值为 `json`。
- 可保留 `--format xml`，用于需要查看原始 XML 的场景。
- JSON 树结构由 Metadata 命令负责生成；不要求调用方再执行 `metadata tree`。
- 树结构字段应来自实际元数据内容，无法解析或不存在的字段不得伪造。

### 7.2 通用参数

| 参数                   | 类型   | 说明                                                                 |
| ---------------------- | ------ | -------------------------------------------------------------------- |
| `--format <json\|xml>` | string | 输出格式，默认 `json`；`json` 返回结构化树，`xml` 返回原始 XML       |
| `--summary`            | bool   | 仅 `json` 可用，返回精简摘要；与 `--format xml` 同时使用返回 `FORMAT_CONFLICT`（exit 2） |
| `--env <id>`           | string | 指定远程环境                                                         |
| `--workspace <path>`   | string | 根据本地工作区解析关联环境                                           |
| `--output <path>`      | string | 输出到文件；JSON 写完整信封，`--format xml` 写原始 XML 并返回摘要    |

远程 `metadata form` 和 `metadata entity` 要求 `--env`、`--workspace` 至少传入一个。本地 `metadata local` 通过 `--file` 读取文件，不应强制要求远程环境参数。

### 7.3 获取表单元数据

```bash
cosmic-dev-helper metadata form \
  --form pc_devportal_main \
  --env demo_uat
```

参数：

| 参数                    | 必填   | 说明                                       |
| ----------------------- | ------:| ------------------------------------------ |
| `--form`                | 是     | 表单/页面元数据标识                        |
| `--env` / `--workspace` | 二选一 | 确定查询环境                               |
| `--format`              | 否     | 输出格式，默认 `json`，可选 `xml`          |
| `--summary`             | 否     | 输出精简摘要（仅 JSON，docId/identity/classification/stats/businessObjects 概要） |
| `--output`              | 否     | 输出到文件，行为与 `lib` 的 `--output` 一致 |

默认返回表单元数据的 JSON 树形结构。

### 7.4 获取实体元数据

```bash
cosmic-dev-helper metadata entity \
  --entity <实体元数据标识> \
  --env demo_uat
```

参数：

| 参数                    | 必填   | 说明                                       |
| ----------------------- | ------:| ------------------------------------------ |
| `--entity`              | 是     | 实体元数据标识                             |
| `--env` / `--workspace` | 二选一 | 确定查询环境                               |
| `--format`              | 否     | 输出格式，默认 `json`，可选 `xml`          |
| `--summary`             | 否     | 输出精简摘要（仅 JSON）                    |
| `--output`              | 否     | 输出到文件，行为与 `lib` 的 `--output` 一致 |

**实体标识来源约束：** 当通过表单元数据进一步获取实体元数据时，应先解析页面元数据中的实体元数据标识。不能使用扩展标识或布局标识代替实体元数据标识。

### 7.5 获取本地元数据

```bash
cosmic-dev-helper metadata local \
  --file "metadata/loca/demo_paybill.dym"
```

参数：

| 参数       | 必填 | 说明                                       |
| ---------- | ----:| ------------------------------------------ |
| `--file`   | 是   | 本地元数据文件路径                         |
| `--format` | 否   | 输出格式，默认 `json`，可选 `xml`          |
| `--summary`| 否   | 输出精简摘要（仅 JSON）                    |
| `--output` | 否   | 输出到文件，行为与 `lib` 的 `--output` 一致 |

默认读取并解析本地元数据，返回 JSON 树形结构。该命令只依赖本地文件，不要求 `--env` 或 `--workspace`。

### 7.6 元数据标识检索与获取流程

元数据名称或标识的模糊查询由 SQL 模块负责，Metadata 模块不增加搜索命令。优先使用现有预置 SQL：

```bash
cosmic-dev-helper sql preset \
  --type getMetaInfoByNumberOrNameLike \
  --keyword barcode \
  --env demo_uat
```

推荐调用流程：

```text
sql preset（按名称或标识模糊查询）
        ↓
读取候选列表：fid、fname、fnumber、fmodeltype 等
        ↓
候选唯一？
   ├─ 是：使用目标元数据标识
   └─ 否：由开发人员或 Agent 根据候选信息选择
        ↓
metadata form --form <表单元数据标识>
        ↓
从页面元数据中解析实体元数据标识
        ↓
metadata entity --entity <实体元数据标识>
```

约束：

1. SQL 模糊查询只负责返回候选元数据，不直接替代 Metadata 获取。
2. 候选结果包含多个匹配项时，不应由工具静默选择第一条；应由 Agent 或开发人员根据名称、标识和模型类型明确选择。
3. `metadata form` 的参数使用选定的表单元数据标识。
4. 实体元数据标识从页面元数据中解析，不使用扩展标识或布局标识代替。
5. `metadata entity` 只负责按传入的实体元数据标识获取实体元数据。

### 7.7 JSON 树结构约定

`metadata form`、`metadata entity` 和 `metadata local` 默认返回 JSON 树形结构。树结构应忠实表达原始元数据的层级和关联，不应将不同类型的节点全部平铺到同一层级。

JSON: 元数据统一JSON结构设计.md

## 8. sql：SQL 查询

### 8.1 当前支持能力

| 命令               | 能力                  | 状态     |
| ------------------ | --------------------- | -------- |
| `sql query --sql`  | 执行自定义 SQL        | 现有能力 |
| `sql query --file` | 从 SQL 文件读取并执行 | 现有能力 |
| `sql columns`      | 按方言查询表字段清单  | 现有能力 |
| `sql preset`       | 执行预置 SQL          | 现有能力 |

### 8.2 自定义 SQL 查询

```bash
cosmic-dev-helper sql query \
  --db-route sys \
  --sql "SELECT fid, fnumber FROM t_sec_user WHERE fid = 1;" \
  --env demo_uat
```

参数：

| 参数         | 必填               | 说明                                             |
| ------------ | ------------------:| ------------------------------------------------ |
| `--db-route` | 是                 | 数据库路由                                       |
| `--sql`      | 与 `--file` 二选一 | SQL 语句                                         |
| `--file`     | 与 `--sql` 二选一  | SQL 文件路径                                     |
| `--env`      | 按环境解析规则     | 指定执行环境；具体是否可省略取决于默认环境配置   |
| `--max-rows` | 否                 | 大于 0；服务端返回后本地截断 `rows`，输出增加 `truncated`/`totalRowCount` 并告警 |
| `--retry`    | 否                 | 只读重试次数，默认 1，最大按 5 处理，0 关闭 |
| `--dry-run`  | 否                 | 仅守卫与路由校验，不加载配置、不发 HTTP          |
| `--output`   | 否                 | 输出到文件，行为与 `lib` 的 `--output` 一致      |

结果中的 `data.rows` 为查询结果数组。当前示例中数据库字段值以字符串形式返回；建议在接口契约中明确字段类型转换规则，不要假设所有数据库类型都能保留原生 JSON 类型。

### 8.2.1 表字段清单查询

```bash
cosmic-dev-helper sql columns \
  --db-route sys.meta \
  --table t_meta_entitydesign \
  --dialect mysql \
  --env demo_uat
```

| 参数         | 必填 | 说明 |
| ------------ | ---- | ---- |
| `--db-route` | 是   | 数据库路由 |
| `--table`    | 是   | 表名；仅允许 ASCII 字母、数字、`_`、`$` |
| `--dialect`  | 否   | `mysql`（默认）/`oracle`/`postgres`/`sqlserver`/`dm` |
| `--schema`   | 否   | schema/数据库名；同表名校验规则 |
| `--retry`    | 否   | 只读重试次数，默认 1 |
| `--output`   | 否   | 输出到文件 |

非法表名/schema 在远程调用前返回 `INVALID_ARGUMENT`（`reason=INVALID_IDENTIFIER`，exit 2）。
输出增加 `dialect`、`table`、可选 `schema` 与 `columnCount`。

### 8.3 SQL 文件查询

```bash
cosmic-dev-helper sql query \
  --db-route sys \
  --file "./query.sql" \
  --env demo_uat
```

`--sql` 与 `--file` 应互斥：同一次调用只允许指定其中一个，避免输入来源不明确。

### 8.4 预置 SQL 查询

```bash
cosmic-dev-helper sql preset \
  --type getMetaInfoByNumberOrNameLike \
  --keyword word_barcode_rule \
  --env demo_uat
```

当前示例的预置 SQL 类型为 `getMetaInfoByNumberOrNameLike`，用于根据元数据标识或名称关键字查询元数据信息。

`sql preset` 同样支持 `--output <path>`：把完整 JSON 信封写入文件，stdout 仍打印信封，行为与 `lib` 一致。

建议后续为每种预置 SQL 维护统一定义：

| 属性           | 说明                     |
| -------------- | ------------------------ |
| `type`         | 唯一预置查询类型         |
| `description`  | 查询用途                 |
| `parameters`   | 参数名称、类型、必填规则 |
| `resultSchema` | 返回字段及类型           |
| `examples`     | 可执行示例               |

### 8.5 SQL 执行约束建议

本工具面向开发环境，不将 SQL 强制限定为只读；但仍建议提供可配置的执行保护，避免误操作和资源耗尽。

| 控制项   | 建议                                        |
| -------- | ------------------------------------------- |
| 执行超时 | 支持命令级覆盖全局 HTTP 超时或单独 SQL 超时 |
| 返回行数 | 已提供 `--max-rows`（本地截断并告警）        |
| 多语句   | 只读守卫已拒绝多语句                         |
| 只读守卫 | 已拒绝 `SELECT *` 与占位符；服务端 KSQL 拒绝映射为 `SQL_REJECTED`（exit 7） |
| 瞬时重试 | SQL 只读命令默认 `--retry 1`，仅重试 `retryable=true` 的错误 |

## 9. lib：JAR 索引与源码

### 9.1 当前支持能力

| 命令                 | 能力                            | 状态     |
| -------------------- | ------------------------------- | -------- |
| `lib init`           | 初始化 Lib 索引数据库并扫描 JAR | 现有能力 |
| `lib sync`           | 增量同步 JAR 索引               | 现有能力 |
| `lib sync --preview` | 预览待同步差异                  | 现有能力 |
| `lib find`           | 按类名查找类                    | 现有能力 |
| `lib source`         | 获取类源码                      | 现有能力 |
| `lib methods`        | 查询类的方法                    | 规划能力 |
| `lib fields`         | 查询类的字段                    | 规划能力 |
| `lib hierarchy`      | 查询继承关系                    | 规划能力 |
| `lib references`     | 查询类引用                      | 规划能力 |
| `lib annotations`    | 查询注解                        | 规划能力 |
| `lib dependencies`   | 查询类或 JAR 依赖               | 规划能力 |

### 9.2 初始化索引数据库

首次初始化：

```bash
cosmic-dev-helper lib init
```

删除并重建：

```bash
cosmic-dev-helper lib init --force
```

说明：

- 首次初始化时扫描环境配置中的 `lib_dir`。
- 已存在数据库时，当前示例说明会返回 `LIB_DB_EXISTS`。
- `--force` 会删除并重建索引数据库，源码缓存可能丢失，执行前应确认。

结果字段：

| 字段              | 说明               |
| ----------------- | ------------------ |
| `dbPath`          | Lib 索引数据库路径 |
| `rootPath`        | JAR 根目录         |
| `jarCount`        | 扫描到的 JAR 数量  |
| `classCount`      | 索引的 Class 数量  |
| `nestedJarCount`  | 嵌套 JAR 数量      |
| `skippedJarCount` | 跳过的 JAR 数量    |

总执行耗时统一以 `execution.durationMs` 为准；如果 `data` 需要提供扫描阶段耗时，应使用不同字段名，避免重复定义 `durationMs`。

### 9.3 增量同步

```bash
cosmic-dev-helper lib sync
```

根据 JAR 文件变化更新索引。建议明确 `jarCount`、`classCount` 在同步结果中的语义：是本次新增/更新数量，还是同步后总量。原始示例无法确认这一点，应在实现和文档中统一定义。

### 9.4 增量同步预览

```bash
cosmic-dev-helper lib sync --preview
```

预览差异，不执行实际同步。

建议 `data.jarList` 中每项字段统一命名：

| 当前示例字段 | 建议字段     | 说明                                                   |
| ------------ | ------------ | ------------------------------------------------------ |
| `catalog`    | `catalog`    | JAR 分类目录                                           |
| `jarName`    | `jarName`    | JAR 文件名                                             |
| `has256`     | `sha256`     | 当前文件 SHA-256；原字段疑似拼写错误，需确认实现后调整 |
| `old_has256` | `oldSha256`  | 索引中记录的旧 SHA-256；需确认原字段语义               |
| `updateTime` | `updateTime` | 文件更新时间                                           |

字段改名涉及接口兼容性，应在版本升级时处理，不能只改文档。

### 9.5 按类名查找

全限定名查询：

```bash
cosmic-dev-helper lib find \
  --class kd.bos.entity.datamodel.IDataModel
```

简单类名查询：

```bash
cosmic-dev-helper lib find --class IDataModel
```

结果中的 `data.matches` 为匹配列表，`data.ambiguous` 表示是否存在多个匹配结果。

匹配项当前包含：

| 字段                | 说明                                |
| ------------------- | ----------------------------------- |
| `className`         | 类全限定名                          |
| `simpleName`        | 类简单名                            |
| `packageName`       | 包名                                |
| `jarId`             | JAR 索引 ID                         |
| `jarName`           | JAR 文件名                          |
| `jarPath`           | JAR 绝对路径                        |
| `relativePath`      | 相对于 JAR 根目录的路径             |
| `jarSha256`         | JAR 文件 SHA-256                    |
| `nestedDepth`       | 嵌套 JAR 深度                       |
| `classEntry`        | Class 在 JAR 中的条目路径           |
| `sourceStatus`      | 源码状态，例如 `cache`、`decompile` |
| `projectSourcePath` | 项目源码路径；无项目源码时为 `null` |

**规划优化：** `lib find` 建议增加可选过滤条件，例如：

```bash
cosmic-dev-helper lib find \
  --class IDataModel \
  --package kd.bos.entity.datamodel \
  --jar-name bos-entity-metadata-8.0.jar
```

其中 `--package`、`--jar-name` 为规划参数。规划实现时，`lib find` 应支持组合过滤，并在响应中保留完整的 JAR 来源信息；当匹配多条记录时继续通过 `ambiguous` 明确告知，不得静默取第一条。

规划命令示例：

```bash
cosmic-dev-helper lib find \
  --class IDataModel \
  --package kd.bos.entity.datamodel \
  --jar-name bos-entity-metadata-8.0.jar
```

规划响应示例：

```json
{
  "success": true,
  "data": {
    "matches": [
      {
        "className": "kd.bos.entity.datamodel.IDataModel",
        "simpleName": "IDataModel",
        "packageName": "kd.bos.entity.datamodel",
        "jarId": "3436b719...",
        "jarName": "bos-entity-metadata-8.0.jar",
        "jarSha256": "49f3b221...",
        "classEntry": "kd/bos/entity/datamodel/IDataModel.class"
      }
    ],
    "ambiguous": false
  },
  "error": null,
  "execution": {
    "command": "lib.find",
    "requestId": "01M8TYNQ3VDV5XREDY5Q8CND0M",
    "durationMs": 27,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

### 9.6 获取类源码

当前能力支持通过 `--jar-id` 或 `--jar-name` 限定 JAR；两者只需传入其一。未指定时可能匹配多个源码。

建议统一命令写法：

```bash
cosmic-dev-helper lib source \
  --jar-name bos-entity-metadata-8.0.jar \
  --class kd.bos.entity.datamodel.IDataModel
```

**推荐响应结构：**

源码内容继续使用 `source` 字符串，不拆分成逐行数组或 JSON 语法树。源码是文本内容，字符串形式便于 AI 直接阅读、分析和引用，也能完整保留缩进、换行及注释。

```json
{
  "success": true,
  "data": {
    "className": "kd.bos.entity.datamodel.IDataModel",
    "packageName": "kd.bos.entity.datamodel",
    "sourceInfo": {
      "sourceType": "decompile",
      "jarId": "3436b719...",
      "jarName": "bos-entity-metadata-8.0.jar",
      "jarSha256": "49f3b221...",
      "classEntry": "kd/bos/entity/datamodel/IDataModel.class",
      "sourcePath": null,
      "cached": true,
      "totalLines": 255,
      "returnedLines": 255,
      "truncated": false
    },
    "source": "package kd.bos.entity.datamodel;\n\npublic interface IDataModel {\n    ...\n}"
  },
  "error": null,
  "execution": {
    "command": "lib.source",
    "requestId": "01M8TYP4NYXREWZY0B89VJWSF5",
    "durationMs": 10,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

字段定义：

| 字段                       | 类型          | 说明                                               |
| -------------------------- | ------------- | -------------------------------------------------- |
| `className`                | string        | 类全限定名                                         |
| `packageName`              | string        | 包名                                               |
| `sourceInfo.sourceType`    | string        | 源码来源，例如 `cache`、`decompile`、`project`     |
| `sourceInfo.jarId`         | string / null | 实际命中的 JAR ID                                  |
| `sourceInfo.jarName`       | string / null | 实际命中的 JAR 名称                                |
| `sourceInfo.jarSha256`     | string / null | JAR 文件 SHA-256                                   |
| `sourceInfo.classEntry`    | string / null | Class 在 JAR 中的条目路径；项目源码场景可为 `null` |
| `sourceInfo.sourcePath`    | string / null | 项目源码路径；非项目源码时为 `null`                |
| `sourceInfo.cached`        | boolean       | 是否命中源码缓存                                   |
| `sourceInfo.totalLines`    | integer       | 完整源码总行数                                     |
| `sourceInfo.returnedLines` | integer       | 本次实际返回的源码行数                             |
| `sourceInfo.truncated`     | boolean       | 本次返回的源码是否被截断                           |
| `source`                   | string        | Java 源码文本                                      |

**JAR 匹配规则：**

1. 显式传入 `--jar-id` 或 `--jar-name` 时，结果必须与指定 JAR 匹配。
2. 未指定 JAR 且匹配多个结果时，返回候选列表或 `LIB_CLASS_AMBIGUOUS`，不应静默选择其他 JAR。
3. 返回结果始终包含实际命中的 `jarId`、`jarName` 和 `jarSha256`；项目源码不属于 JAR 时，对应 JAR 字段允许为 `null`。
4. 如果支持回退搜索，应通过显式参数控制，并在响应中说明是否发生回退及实际命中来源。

**与当前响应的兼容：** 当前响应中的 `className`、`sourceType`、`jarName`、`jarSha256`、`classEntry`、`sourcePath`、`cached`、`source` 等信息均有保留价值。建议采用 `sourceInfo` 对来源信息分组，并增加 `packageName`、`jarId`、`totalLines`、`returnedLines`、`truncated`。这是响应结构优化建议，涉及程序兼容性时应通过版本升级实施。

### 9.7 源码获取与上下文长度

默认行为建议返回完整源码，不主动截断，避免 AI 分析时缺少方法实现或类定义。

对于特别大的源码，后续可增加：

| 参数           | 用途                                     | 状态     |
| -------------- | ---------------------------------------- | -------- |
| `--start-line` | 指定源码起始行                           | 规划能力 |
| `--end-line`   | 指定源码结束行                           | 规划能力 |
| `--output`     | 将完整源码写入指定文件，响应返回文件信息 | 规划能力 |

如果启用行范围读取，响应应增加本次返回的 `startLine`、`endLine`、`totalLines` 和 `truncated`，并明确行号以原始源码文件为准。

规划命令示例：

```bash
cosmic-dev-helper lib source \
  --jar-name bos-entity-metadata-8.0.jar \
  --class kd.bos.entity.datamodel.IDataModel \
  --start-line 1 \
  --end-line 120
```

将完整源码写入文件：

```bash
cosmic-dev-helper lib source \
  --jar-name bos-entity-metadata-8.0.jar \
  --class kd.bos.entity.datamodel.IDataModel \
  --output "./output/IDataModel.java"
```

规划响应示例（文件输出）：

```json
{
  "success": true,
  "data": {
    "className": "kd.bos.entity.datamodel.IDataModel",
    "sourceInfo": {
      "sourceType": "decompile",
      "jarName": "bos-entity-metadata-8.0.jar",
      "totalLines": 255,
      "returnedLines": 255,
      "startLine": 1,
      "endLine": 255,
      "truncated": false
    },
    "output": {
      "path": "./output/IDataModel.java",
      "written": true
    }
  },
  "error": null,
  "execution": {
    "command": "lib.source",
    "requestId": "01M8TYP4NYXREWZY0B89VJWSF5",
    "durationMs": 10,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

### 9.8 规划：源码结构分析

源码结构分析能力基于已建立的 JAR / Class 索引和源码解析结果，提供类成员、继承关系、注解、引用关系及依赖关系查询。以下命令均为规划能力，参数和响应结构作为接口设计建议。

#### 查询类方法

命令：

```bash
cosmic-dev-helper lib methods --class kd.bos.entity.datamodel.IDataModel --jar-name bos-entity-metadata-8.0.jar
```

结果示例：

```json
{
  "success": true,
  "data": {
    "className": "kd.bos.entity.datamodel.IDataModel",
    "methods": [
      {
        "name": "getEntity",
        "returnType": "kd.bos.entity.Entity",
        "parameters": [],
        "modifiers": ["public", "abstract"]
      }
    ]
  },
  "error": null,
  "execution": {
    "command": "lib.methods",
    "requestId": "01M8TYP4NYXREWZY0B89VJWSF5",
    "durationMs": 8,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

#### 查询类字段

命令：

```bash
cosmic-dev-helper lib fields --class kd.bos.entity.datamodel.IDataModel --jar-name bos-entity-metadata-8.0.jar
```

结果示例：

```json
{
  "success": true,
  "data": {
    "className": "kd.bos.entity.datamodel.IDataModel",
    "fields": [
      {
        "name": "FIELD_NAME",
        "type": "java.lang.String",
        "modifiers": ["public", "static", "final"]
      }
    ]
  },
  "error": null,
  "execution": {
    "command": "lib.fields",
    "requestId": "01M8TYP4NYXREWZY0B89VJWSF5",
    "durationMs": 5,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

#### 查询继承关系

命令：

```bash
cosmic-dev-helper lib hierarchy --class kd.bos.entity.datamodel.IDataModel --jar-name bos-entity-metadata-8.0.jar
```

结果示例：

```json
{
  "success": true,
  "data": {
    "className": "kd.bos.entity.datamodel.IDataModel",
    "superClass": null,
    "interfaces": ["java.io.Serializable"],
    "inheritance": []
  },
  "error": null,
  "execution": {
    "command": "lib.hierarchy",
    "requestId": "01M8TYP4NYXREWZY0B89VJWSF5",
    "durationMs": 4,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

#### 查询注解

命令：

```bash
cosmic-dev-helper lib annotations --class kd.bos.entity.datamodel.IDataModel --jar-name bos-entity-metadata-8.0.jar
```

结果示例：

```json
{
  "success": true,
  "data": {
    "className": "kd.bos.entity.datamodel.IDataModel",
    "annotations": [
      {
        "target": "class",
        "name": "java.lang.Deprecated",
        "attributes": {}
      }
    ]
  },
  "error": null,
  "execution": {
    "command": "lib.annotations",
    "requestId": "01M8TYP4NYXREWZY0B89VJWSF5",
    "durationMs": 4,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

#### 查询类引用关系

命令：

```bash
cosmic-dev-helper lib references --class kd.bos.entity.datamodel.IDataModel --direction both
```

结果示例：

```json
{
  "success": true,
  "data": {
    "className": "kd.bos.entity.datamodel.IDataModel",
    "references": [
      {
        "className": "kd.bos.entity.datamodel.DataModel",
        "relation": "implements"
      }
    ]
  },
  "error": null,
  "execution": {
    "command": "lib.references",
    "requestId": "01M8TYP4NYXREWZY0B89VJWSF5",
    "durationMs": 12,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

#### 查询 JAR / Class 依赖

命令：

```bash
cosmic-dev-helper lib dependencies --class kd.bos.entity.datamodel.IDataModel --depth 2
```

结果示例：

```json
{
  "success": true,
  "data": {
    "className": "kd.bos.entity.datamodel.IDataModel",
    "dependencies": [
      {
        "className": "kd.bos.entity.Entity",
        "jarName": "bos-entity-metadata-8.0.jar",
        "dependencyType": "class"
      }
    ],
    "depth": 2
  },
  "error": null,
  "execution": {
    "command": "lib.dependencies",
    "requestId": "01M8TYP4NYXREWZY0B89VJWSF5",
    "durationMs": 15,
    "toolVersion": "0.1.0",
    "env": "demo_uat"
  }
}
```

以上响应为规划阶段的结构示例，实际字段应以实现时确定的 Schema 为准。涉及调用关系的能力应明确静态分析边界，不应将字节码引用直接表述为运行时真实调用链。

## 10. 面向 AI Agent 的接口增强

### 10.1 设计原则

1. **可发现**：Agent 能查询工具版本、命令清单和参数 Schema。
2. **可判定**：响应字段稳定，错误码可枚举，歧义状态明确。
3. **可组合**：基础命令职责单一，支持 Agent 编排多个步骤。
4. **可追踪**：每次调用有 `requestId`，错误信息能定位到具体命令。
5. **可控量**：大文本和大结果集支持限制、分页或文件输出。
6. **不隐式猜测**：存在多个候选项时返回候选列表，让 Agent 或开发人员明确选择。

### 10.2 规划：命令能力发现

建议增加：

```bash
cosmic-dev-helper version
cosmic-dev-helper help --json
cosmic-dev-helper schema
```

建议机器可读描述包含：

| 字段           | 说明                                     |
| -------------- | ---------------------------------------- |
| `name`         | 命令唯一名称                             |
| `description`  | 命令用途                                 |
| `parameters`   | 参数名称、类型、必填、默认值、枚举和说明 |
| `requires`     | 前置条件，例如环境、工作区或 Lib 数据库  |
| `resultSchema` | 成功结果结构                             |
| `errors`       | 可能返回的错误码                         |
| `examples`     | 标准调用示例                             |
