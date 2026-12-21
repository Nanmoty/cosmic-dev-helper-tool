# cosmic 命令示例集（实测）

> 完整命令示例，按「命令 / 结果 / 说明」整理。
>
> - `cosmic` 指本技能内 `<skill_dir>/scripts/cosmic/cosmic.exe`；示例运行时通过
>   `COSMIC_HOME` 指向含真实配置的工具目录（`config/config.json`）。
> - 结果均为 **2026-12-04** 用当前版本实测的 stdout 输出（单个 JSON 信封）；
>   为便于阅读，超长字段与长数组以 `…` 截断。远程命令（`env test`、`metadata form/entity`、
>   `sql query/preset`）在文档刷新时内网不可达，除网络错误用例外均标注「示意」。
> - 凭据类字段已脱敏；stderr 的 NDJSON 进度未在「结果」中展开。

---

## 1. env：环境管理

### 1.1 列出环境

命令:
```bash
cosmic env list
```

结果:
```json
{"success":true,"data":{"environments":[{"id":"cmhk_uat","name":"招商局UAT","domain":"https://cosmic-hk-uat-intra.uat.cmhk.com/ierp","sql_api_url":"/kapi/v2/8b4t/8b4t_devportal_ext/AI-Tool","tenantid":"cmhk-ierp","accountId":"853594409499886592","lib_dir":"D:/Kingdee/Project/Merchants/mservice-cosmic/lib","default":true}]},"error":null,"execution":{"command":"env.list","requestId":"01M8ZQJ4AJ678MSHBKWFVJP4GE","durationMs":1,"toolVersion":"0.1.0","env":null}}
```

说明:
- 只读本地配置，不联网；`default: true` 标注 `defaultEnv`。
- 退出码 0。

### 1.2 验证环境（鉴权 + 元数据 + SQL）

命令:
```bash
cosmic env test --id cmhk_uat
```

结果（本次内网不可达，网络错误实测）:
```json
{"success":false,"data":{},"error":{"code":"HTTP_NETWORK_ERROR","message":"Failed to connect to the server. endpoint=getAppToken","details":{"endpoint":"getAppToken"},"hint":"Check network, proxy and the configured domain, then retry."},"execution":{"command":"env.test","requestId":"01M8ZQJ7BM5YDB68TFMS1F389C","durationMs":14569,"toolVersion":"0.1.0","env":"cmhk_uat"}}
```

说明:
- 网络可用且配置正确时返回 `{"env":"<id>","appToken":"ok","accessToken":"ok","metadata":"ok","sql":"ok"}`；
  未配置 `sql_api_url` 时 `sql` 为 `skipped` 并在 stderr 告警 `SQL_API_URL_MISSING`。
- 依次验证应用 Token → Access Token → 元数据（`pc_devportal_main`）→ SQL 试查；任一步失败即返回对应错误码。
- 网络/HTTP 错误退出码 4；成功退出码 0。

### 1.3 显示环境配置（示意，脱敏）

命令:
```bash
cosmic env show --id cmhk_uat
```

结果（结构示意）:
```json
{
  "success": true,
  "data": {
    "id": "cmhk_uat",
    "name": "招商局UAT",
    "domain": "https://cosmic-hk-uat-intra.uat.cmhk.com/ierp",
    "sql_api_url": "/kapi/v2/8b4t/8b4t_devportal_ext/AI-Tool",
    "tenantid": "cmhk-ierp",
    "accountId": "853594409499886592",
    "lib_dir": "D:/Kingdee/Project/Merchants/mservice-cosmic/lib"
  },
  "error": null,
  "execution": {"command":"env.show","requestId":"01M8ZQ…","durationMs":1,"toolVersion":"0.1.0","env":"cmhk_uat"}
}
```

说明:
- `data` 为该环境配置对象（含 `user`/`appId`/`appSecret`，示例已脱敏）；**永不**显示运行时 token。
- 注意终端共享场景；退出码 0。

### 1.4 新增/更新环境（示意，未执行）

命令:
```bash
cosmic env add --id new_env --name 新环境 \
  --domain https://cosmic.example.com/ierp \
  --account-id <accountId> --tenantid <tenantid> \
  --app-id Develop_Tool --app-secret <secret> --user <user> \
  --sql-api-url "/kapi/v2/xxx/AI-Tool" \
  --lib-dir "D:/Kingdee/.../lib" \
  --set-default
```

结果（结构示意）:
```json
{"success":true,"data":{"env":"new_env","saved":true},"error":null,"execution":{"command":"env.add","requestId":"01M8ZQ…","durationMs":10230,"toolVersion":"0.1.0","env":"new_env"}}
```

说明:
- 示意（未实际执行，避免改动配置）。执行顺序：配置校验 → 鉴权 → 元数据检查（`pc_devportal_main`）→ SQL 验证（配置了 `sql_api_url` 时）→ 全部通过才写入 `environments.json`，任一步失败不落盘。
- `--set-default` 同时更新 `defaultEnv`。

---

## 2. workspace：工作区

```bash
cosmic workspace list
```

结果:
```json
{"success":true,"data":{"workspaces":[]},"error":null,"execution":{"command":"workspace.list","requestId":"01M8ZQMWHRHHRY3KAYFF315XE7","durationMs":0,"toolVersion":"0.1.0","env":null}}
```

说明:
- `workspace show --path <p>` 返回该路径绑定的 `{"workspace":{"id","path"}}`；未注册返回 `WORKSPACE_NOT_FOUND`。
- `workspace add --id <env> --path <p>` 要求环境存在且目录存在，成功返回同样结构。
- `workspace remove/scan` 为规划命令，返回 `COMMAND_NOT_IMPLEMENTED`（exit 2）。

---

## 3. metadata：元数据

### 3.1 本地表单（真实 XML）

命令:
```bash
cosmic metadata local --file metadata/forms/cas_payapplybill.xml
```

结果（截断）:
```json
{
  "success": true,
  "data": {
    "docId": "cas_payapplybill",
    "meta": {
      "sources": [{"path":".../metadata/forms/cas_payapplybill.xml","rootTag":"FormMetadata","role":"form"}],
      "schemaVersion": "1.0.0",
      "truncated": false,
      "stats": {"businessObjects":0,"entries":0,"fields":0,"pages":4,"controls":1053,"operations":0,"relations":868,"operationsIncluded":0,"controlsIncluded":1053,"plugins":66,"rules":39},
      "views": ["pcForm","pcList","mobForm","mobList"]
    },
    "identity": {"…":"…"},
    "classification": {"modeType":"BillFormModel","domain":"bill","role":"form","views":["pcForm","pcList","mobForm","mobList"],"hasEntityLayer":false,"hasLayout":true},
    "businessObjects": [],
    "pages": [{"…":"4 个页面，含控件树/数据绑定"}],
    "relations": [{"…":"868 条"}],
    "extensions": {"extElements":[]}
  },
  "error": null,
  "execution": {"command":"metadata.local","requestId":"01M8ZQJYRFXDPAG7DAGM8WAPDW","durationMs":455,"toolVersion":"0.1.0","env":null}
}
```

说明:
- 只有表单 XML 时 `hasEntityLayer=false`、`businessObjects=[]`，页面结构完整保留。
- `pages` 内含布局层级、控件属性与数据绑定；`relations` 记录控件/字段关联。
- 退出码 0。

### 3.2 本地实体（真实 XML）

命令:
```bash
cosmic metadata local --file metadata/entities/8b4t_cas_paybill_ext.xml
```

结果（截断）:
```json
{
  "success": true,
  "data": {
    "docId": "2K5IJJLXW2U9",
    "meta": {
      "stats": {"businessObjects":1,"entries":8,"fields":680,"pages":0,"controls":0,"operations":210,"relations":310,"operationsIncluded":210,"controlsIncluded":0,"plugins":291,"rules":9},
      "sources": [{"path":".../metadata/entities/8b4t_cas_paybill_ext.xml","rootTag":"EntityMetadata","role":"entity"}]
    },
    "classification": {"modeType":"BillFormModel","domain":"bill","role":"entity","views":[],"hasEntityLayer":true,"hasLayout":false},
    "businessObjects": [{
      "key": "8b4t_cas_paybill_ext",
      "storage": {"tableName":"T_CAS_PaymentBill","dbRoute":"cas","pkId":"00305e8b000007ac","pkField":"FId"},
      "fields": [{"…":"358 个主实体字段"}],
      "entries": [{"…":"8 个单据体/子单据体，保留层级"}],
      "operations": [{"…":"210 个操作"}],
      "permissions": {"controlFunction":true,"dimension":{"…":"维度控制"},"items":["…"]}
    }]
  },
  "error": null,
  "execution": {"command":"metadata.local","requestId":"01M8ZQK34ZSQ8K0Q0JXPGNB9Q5","durationMs":75,"toolVersion":"0.1.0","env":null}
}
```

说明:
- 实体文档 `docId` 取实体 `Id`（该 XML 无 `Key`）；`fields+entries` 共 680 个唯一字段标识。
- `storage.dbRoute` / `storage.tableName` 用于后续 `sql query`。
- 退出码 0。

### 3.3 本地部署文件（真实 .dym）

命令:
```bash
cosmic metadata local --file metadata/loca/8b4t_bei_intelpay_ext.dym
```

结果（截断）:
```json
{
  "success": true,
  "data": {
    "docId": "8b4t_bei_intelpay_ext",
    "meta": {"stats":{"designs":2,"forms":1,"entities":1}},
    "classification": {"domain":"deploy","role":"deploy","views":[],"hasEntityLayer":true,"hasLayout":true},
    "businessObjects": [],
    "pages": [],
    "deploy": {
      "id": "2W+Q5A/WIBPK",
      "version": "1795580697608",
      "bosVersion": "1.0",
      "designs": [
        {"role":"form","kind":"DesignFormMeta","number":"8b4t_bei_intelpay_ext","document":{"pages":["…4 个页面"],"businessObjects":["…实体层"]}},
        {"role":"entity","kind":"DesignEntityMeta","number":"8b4t_bei_intelpay_ext","document":{}}
      ]
    }
  },
  "error": null,
  "execution": {"command":"metadata.local","requestId":"01M8ZQKAQT1A34FT066FW60GF6","durationMs":41,"toolVersion":"0.1.0","env":null}
}
```

说明:
- 部署文档把同 `Number` 的表单/实体设计配对，合并后的子文档挂在表单设计项的 `document` 上；实体设计项不再重复存储同一份内容。
- 扩展控件 `ParentId` 指向基础表单容器时无法挂入控件树，保留在 `pages[].orphanControls`（含 `parentId` 与 `xmlAttributes`）；本样例表单文档约 281 个 orphan 控件。
- 退出码 0。

### 3.4 远程表单+实体（示意）

命令:
```bash
cosmic metadata form --form pc_devportal_main --env cmhk_uat
```

结果（结构示意）:
```json
{
  "success": true,
  "data": {
    "docId": "pc_devportal_main",
    "meta": {"sources":[{"path":"metadata/forms/pc_devportal_main.xml","rootTag":"FormMetadata","role":"form"},{"path":"metadata/entities/<EntityId>.xml","rootTag":"EntityMetadata","role":"entity"}],"…":"…"},
    "classification": {"domain":"…","role":"form","views":["pcForm"],"hasEntityLayer":true,"hasLayout":true},
    "businessObjects": [{"…":"实体层"}],
    "pages": [{"…":"页面控件树，entityId 指向实体"}],
    "relations": ["…"],
    "extensions": {"extElements":[]}
  },
  "error": null,
  "execution": {"command":"metadata.form","requestId":"01M8ZQ…","durationMs":5200,"toolVersion":"0.1.0","env":"cmhk_uat"}
}
```

说明:
- 执行流程：取表单 XML → 只从根节点 `FormMetadata/EntityId` 解析实体标识 → 取实体 XML → 合并为一篇文档。
- 表单根缺少 `EntityId` 时返回 `METADATA_NOT_FOUND`（exit 6）；未传 `--env`/`--workspace` 时返回 `INVALID_ARGUMENT`（exit 2）。
- 本次内网不可达，未实测远程输出；结构由本地转换与设计文档保证。

### 3.5 远程实体（示意）

```bash
cosmic metadata entity --entity kdtest_bill --env cmhk_uat
```

说明:
- 按传入实体标识直接获取并转换，不再自行推导；`--format xml` 返回原始实体 XML。
- 未传 `--env`/`--workspace` 时返回 `INVALID_ARGUMENT`（exit 2，实测）:
  ```json
  {"success":false,"data":{},"error":{"code":"INVALID_ARGUMENT","message":"远程元数据命令需要 --env 或 --workspace","details":{},"hint":"传入 `--env <id>` 或绑定工作区后重试。"},"execution":{"command":"metadata.form","requestId":"01M8ZQMNKXZZ3TAW23H1BCF3VP","durationMs":0,"toolVersion":"0.1.0","env":null}}
  ```

### 3.6 原样 XML 输出（实测，本地）

命令:
```bash
cosmic metadata local --file metadata/forms/tsate_api_log.xml --format xml --output "D:/AI-Agent-Workspace-Temp/cosmic-dev-helper-tool/examples/out.xml"
```

结果:
```json
{"success":true,"data":{"output":"D:/AI-Agent-Workspace-Temp/cosmic-dev-helper-tool/examples/out.xml","bytes":12135,"format":"xml"},"error":null,"execution":{"command":"metadata.local","requestId":"01M8ZQMWM6G65ZFSTH25603FQF","durationMs":1,"toolVersion":"0.1.0","env":null}}
```

说明:
- `--format xml` 且指定 `--output` 时，内容写入文件，stdout 返回摘要；未指定 `--output` 时直接输出原始 XML（无 JSON 信封）。
- 本地文件不存在返回 `LOCAL_FILE_READ_FAILED`（exit 5）。

### 3.7 JSON 信封输出到文件（实测，本地）

命令:
```bash
cosmic metadata local --file metadata/forms/tsate_api_log.xml --output "D:/AI-Agent-Workspace-Temp/cosmic-dev-helper-tool/examples/out.json"
```

结果:
```json
{"success":true,"data":{"docId":"tsate_api_log","…":"…"},"error":null,"execution":{"command":"metadata.local","requestId":"01M8Z…","durationMs":6,"toolVersion":"0.1.0","env":null}}
```

说明:
- 与 `lib` 的 `--output` 行为一致：文件写入完整成功信封（格式化 JSON，`out.json` 实测 20397 字节），stdout 仍打印同一信封。
- 文件内容与 stdout 信封除缩进外一致；`metadata --format xml` 例外，见 3.6。

---

## 4. sql：只读查询

### 4.1 仅校验（实测）

命令:
```bash
cosmic sql query --db-route sys --sql "SELECT 1" --dry-run
```

结果:
```json
{"success":true,"data":{"allowed":true,"normalizedFirstKeyword":"SELECT","dbRoute":"sys"},"error":null,"execution":{"command":"sql.query","requestId":"01M8ZQMGZ1GYEV0MHM6YE1GD6M","durationMs":0,"toolVersion":"0.1.0","env":null}}
```

说明:
- 只做守卫与路由校验：不加载配置、不发 HTTP、无需 `--env`；退出码 0。

### 4.2 执行查询（示意）

```bash
cosmic sql query --db-route sys --sql "SELECT fid,fnumber FROM t_sec_user WHERE fid = 1;" --env cmhk_uat
```

结果（结构示意）:
```json
{"success":true,"data":{"dbRoute":"sys","sql":"SELECT fid,fnumber FROM t_sec_user WHERE fid = 1;","rowCount":1,"columns":["fid","fnumber"],"rows":[{"fid":"1","fnumber":"administrator"}],"api":{"errorCode":"0","message":"","status":true},"elapsedMs":4300},"error":null,"execution":{"command":"sql.query","requestId":"01M8ZQ…","durationMs":4302,"toolVersion":"0.1.0","env":"cmhk_uat"}}
```

说明:
- `--db-route` 必填且不自动推断；从实体文档 `data.businessObjects[].storage.dbRoute` 获取。
- `--sql` 与 `--file` 互斥且必填其一；本次内网不可达，未实测。

### 4.3 预置查询：元数据标识模糊检索（示意）

```bash
cosmic sql preset --type getMetaInfoByNumberOrNameLike --keyword barcode --env cmhk_uat
```

结果（结构示意）:
```json
{"success":true,"data":{"presetType":"getMetaInfoByNumberOrNameLike","keyword":"barcode","rowCount":2,"columns":["fid","fname","fnumber","fmodeltype"],"rows":[{"fid":"…","fname":"…","fnumber":"…","fmodeltype":"BillFormModel"}],"api":{"errorCode":"0","message":"","status":true},"elapsedMs":180},"error":null,"execution":{"command":"sql.preset","requestId":"01M8ZQ…","durationMs":182,"toolVersion":"0.1.0","env":"cmhk_uat"}}
```

说明:
- 服务端返回单个对象时也归一化为单元素数组，调用方始终读 `rows[]`。
- 候选多个时必须由开发人员/Agent 显式选择，不默认取第一条。

### 4.4 拒绝写操作（实测）

```bash
cosmic sql query --db-route sys --sql "UPDATE t_sec_user SET fname='x' WHERE fid=1" --dry-run
```

结果:
```json
{"success":false,"data":{},"error":{"code":"SQL_REJECTED","message":"Only SELECT statements are allowed.","details":{"reason":"DML_KEYWORD","keyword":"UPDATE","position":0},"hint":"Remove the write statement or use --dry-run to validate."},"execution":{"command":"sql.query","requestId":"01M8ZQMH1D0YQQ9WBDMPQ9FFVJ","durationMs":0,"toolVersion":"0.1.0","env":null}}
```

说明:
- 仅允许单条 `SELECT`/`WITH`；DML/DDL、多语句、`FOR UPDATE`、`INTO` 等均被拒绝；`details.reason` 给出原因与位置；退出码 7。

### 4.5 拒绝占位符（实测）

```bash
cosmic sql query --db-route sys --sql "SELECT fid FROM t_sec_user WHERE fnumber = ?" --dry-run
```

结果:
```json
{"success":false,"data":{},"error":{"code":"SQL_PLACEHOLDER_NOT_SUPPORTED","message":"SQL parameter placeholders (?) are not supported.","details":{"reason":"PLACEHOLDER","keyword":"?","position":43},"hint":"Inline a validated literal instead of using bound parameters."},"execution":{"command":"sql.query","requestId":"01M8ZQMH3V3JY7CRFX7TPXA7JC","durationMs":0,"toolVersion":"0.1.0","env":null}}
```

说明:
- 知识库中的 `?` 占位符模板需替换为经校验的内联字面量后再执行；退出码 7。

### 4.6 JSON 信封输出到文件（实测）

命令:
```bash
cosmic sql query --db-route sys --sql "SELECT 1" --dry-run --output "D:/AI-Agent-Workspace-Temp/cosmic-dev-helper-tool/examples/sql.json"
```

结果:
```json
{"success":true,"data":{"allowed":true,"normalizedFirstKeyword":"SELECT","dbRoute":"sys"},"error":null,"execution":{"command":"sql.query","requestId":"01M8Z…","durationMs":0,"toolVersion":"0.1.0","env":null}}
```

说明:
- 与 `lib` 的 `--output` 行为一致：文件写入完整成功信封（格式化 JSON），stdout 仍打印同一信封。
- `sql preset` 同样支持 `--output`，语义一致。

---

## 5. lib：JAR 索引与源码

### 5.1 增量同步预览（实测）

命令:
```bash
cosmic lib sync --preview
```

结果（stderr 扫描进度未展开）:
```json
{"success":true,"data":{"added":0,"updated":0,"removed":0,"unchanged":3713,"addedJars":[],"updatedJars":[],"removedJars":[],"jarList":[],"classCount":715710,"cacheInvalidated":0,"preview":true,"skippedJarCount":0,"durationMs":9255},"error":null,"execution":{"command":"lib.sync","requestId":"01M8ZQM44Z6AR1S9YXK08FPTAA","durationMs":9255,"toolVersion":"0.1.0","env":"cmhk_uat"}}
```

说明:
- 按 `relativePath + SHA-256` 判定新增/变更/删除；`--preview` 只预览不写库（本次无差异，`jarList` 为空）。
- 有差异时 `jarList[]` 每项含 `catalog/jarName/sha256/oldSha256/updateTime`；删除项 `sha256=null`，新增项 `oldSha256=null`。
- `skippedJarCount > 0`（部分 jar 损坏被跳过）时 exit 8。退出码 0。

### 5.2 按全限定名查找类（实测）

命令:
```bash
cosmic lib find --class kd.bos.entity.datamodel.IDataModel
```

结果:
```json
{"success":true,"data":{"matches":[{"className":"kd.bos.entity.datamodel.IDataModel","simpleName":"IDataModel","packageName":"kd.bos.entity.datamodel","jarId":"3436b71958d66f7496df8e6a0a339dca41abccd23b6217e24240c713b01e23e4","jarName":"bos-entity-metadata-8.0.jar","jarPath":"D:/Kingdee/Project/Merchants/mservice-cosmic/lib\\bos\\bos-entity-metadata-8.0.jar","relativePath":"bos/bos-entity-metadata-8.0.jar","jarSha256":"49f3b221f68e2a6eba9c42c73dfbcf68bd79887a7bc897b50d52841dfc17b12e","nestedDepth":0,"classEntry":"kd/bos/entity/datamodel/IDataModel.class","sourceStatus":"cache","projectSourcePath":null}],"ambiguous":false},"error":null,"execution":{"command":"lib.find","requestId":"01M8ZQKX4HW3SPZ4438DRPE5DX","durationMs":17,"toolVersion":"0.1.0","env":"cmhk_uat"}}
```

说明:
- 可用 `--package` / `--jar-name` 精确过滤；本例已有反编译缓存（`sourceStatus=cache`）。
- 退出码 0。

### 5.3 查找未命中（实测）

```bash
cosmic lib find --class com.example.NotExist
```

结果:
```json
{"success":false,"data":{},"error":{"code":"LIB_CLASS_NOT_FOUND","message":"类不在索引：com.example.NotExist","details":{"className":"com.example.NotExist"},"hint":"运行 `cosmic lib init` 或 `cosmic lib sync` 后重试。"},"execution":{"command":"lib.find","requestId":"01M8ZQMNEGCAG3S98G0EPNRY13","durationMs":17,"toolVersion":"0.1.0","env":null}}
```

说明:
- 确认 FQCN（内部类保留 `$`）；必要时先 `lib sync`。退出码 6。

### 5.4 获取类源码（实测）

命令:
```bash
cosmic lib source --class kd.bos.entity.datamodel.IDataModel
```

结果（`source` 截断）:
```json
{"success":true,"data":{"className":"kd.bos.entity.datamodel.IDataModel","packageName":"kd.bos.entity.datamodel","sourceInfo":{"sourceType":"cache","jarId":"3436b71958d66f7496df8e6a0a339dca41abccd23b6217e24240c713b01e23e4","jarName":"bos-entity-metadata-8.0.jar","jarSha256":"49f3b221f68e2a6eba9c42c73dfbcf68bd79887a7bc897b50d52841dfc17b12e","classEntry":"kd/bos/entity/datamodel/IDataModel.class","sourcePath":null,"cached":true,"totalLines":254,"returnedLines":254,"truncated":false},"source":"/*\n * Decompiled with CFR 0.152.\n *  …（共 254 行）"},"error":null,"execution":{"command":"lib.source","requestId":"01M8ZQM0MV8W5NHDSNJ7EYGF0V","durationMs":8,"toolVersion":"0.1.0","env":"cmhk_uat"}}
```

说明:
- 源码获取顺序：工作区项目源码 → 本地缓存（jar SHA 校验）→ 同名 sources.jar → CFR 反编译（超时 120s，成功后写缓存）。
- `sourceType` 可为 `project`/`cache`/`sources_jar`/`decompile`；`--force` 跳过缓存；
  `--jar-id` 与 `--jar-name` 只能传其一（同时传 exit 2，`JAR_NOT_FOUND` 表示 jar id 不存在）。

### 5.5 规划命令（实测）

```bash
cosmic lib methods --class kd.bos.entity.datamodel.IDataModel
```

结果:
```json
{"success":false,"data":{},"error":{"code":"COMMAND_NOT_IMPLEMENTED","message":"`cosmic lib methods` 为规划能力，当前版本尚未实现。","details":{"command":"lib.methods","class":"kd.bos.entity.datamodel.IDataModel"},"hint":"该命令已在正式设计文档中保留，后续版本实现。"},"execution":{"command":"lib.methods","requestId":"01M8ZQMNHFK1WGNBSJEEAF0WSJ","durationMs":0,"toolVersion":"0.1.0","env":null}}
```

说明:
- `lib fields/hierarchy/references/annotations/dependencies` 行为相同；退出码 2。

---

## 6. 退出码实测汇总

| 场景 | 退出码 |
|---|---|
| `env list/show/test` 成功、`workspace list` 成功 | 0 |
| `metadata local` 转换成功、`--format xml --output` 成功 | 0 |
| `sql query` 成功 / `--dry-run` 通过 | 0 |
| `lib find/sync/source` 成功 | 0 |
| `metadata form/entity` 未传 `--env`/`--workspace` | 2 |
| `COMMAND_NOT_IMPLEMENTED`（规划命令） | 2 |
| `ENV_NOT_FOUND` | 3 |
| `LIB_DB_EXISTS` | 3 |
| `HTTP_NETWORK_ERROR`（本次内网不可达实测） | 4 |
| `LOCAL_FILE_READ_FAILED` | 5 |
| `LIB_CLASS_NOT_FOUND` | 6 |
| `SQL_REJECTED` / `SQL_PLACEHOLDER_NOT_SUPPORTED` | 7 |
| `PARTIAL_SUCCESS`（部分 jar 损坏被跳过） | 8 |

## 7. 补充约定

- stdout 恒为单个 JSON 信封 `{success,data,error,execution}`；失败时 `data` 为 `{}`。
  唯一例外：`metadata --format xml` 且未指定 `--output`。
- `--output <path>`：JSON 类命令仍打印信封到 stdout；XML 命令写文件并打印
  `{output,bytes,format}` 摘要。
- stderr 为 NDJSON 进度/告警（`--quiet`/`--no-progress` 可抑制；`--verbose` 增加 debug）。
- 所有示例命令均为只读操作；`env add` 示意示例未实际执行，避免改动配置。
