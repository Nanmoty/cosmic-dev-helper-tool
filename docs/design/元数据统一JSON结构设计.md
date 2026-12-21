# 金蝶云苍穹元数据统一 JSON 结构设计

- 版本：1.0.0
- 日期：2026-12-03
- 语料：`metadata/forms` 10 个 FormMetadata XML，`metadata/entities` 9 个 EntityMetadata XML
- 示例文件：[unified-metadata-sample.json](file:///C:/Users/south/Desktop/cosmic-dev-helper-tool/docs/design/samples/unified-metadata-sample.json)
- 证据口径：A=XML 直接出现；B=同一 XML 内的稳定结构规律；C=跨文件实测归纳；D=推测（本文不采用 D 级结论作为结构依据）

---

# 第一部分：元数据分析结果

## 1.1 语料、对象与证据口径

本次分析只基于用户提供的真实元数据，不引入未观察到的属性。语料清单与样本归属如下。

| 分类 | 文件 | ModelType | 说明 |
|---|---|---|---|
| 表单 | `cas_payapplybill.xml` | BillFormModel | 付款申请单，PC 单据完整四视图 |
| 表单 | `8b4t_cas_otherpaybill.xml` | BillFormModel | 其他业务付款单，EntityId 复用付款申请单实体，未纳入 JSON 示例 |
| 表单 | `8b4t_cas_paybill_ext.xml` | BillFormModel | 付款单扩展，实体 680 字段、210 操作，样本裁剪 |
| 表单 | `8b4t_cas_payapplybil_ext.xml` | DynamicFormModel | 动态表单，仅 PC 视图 |
| 表单 | `8b4t_cas_transap_entry_mb.xml` | MobileBillFormModel | 移动单据，mobForm + mobList |
| 表单 | `8b4t_paybill_dif_analysis.xml` | ReportFormModel | 报表，ReportListAp / ReportQueryPlugin |
| 表单 | `8b4t_ssc_param_ext.xml` | ParameterFormModel_application | 应用参数，ParameterEntity |
| 表单 | `cas_paymentbilltype.xml` | BaseFormModel | 基础资料，BasedataFormAp |
| 表单 | `tnd_project_card.xml` | WidgetFormModel | 卡片控件，MainEntity 无字段 |
| 表单 | `tsate_api_log.xml` | LogBillFormModel | 日志单据，LogBillEntity |
| 实体 | 9 个同名实体文件 | 与对应表单一致 | 实体侧 ModelType 镜像表单类型，不是独立实体分类 |

共 10 个表单文件、9 个实体文件；9 个“表单 + 实体”Bundle 生成 9 篇 JSON 文档。`8b4t_cas_otherpaybill` 与 `cas_payapplybill` 共用实体 `1G4PRG/KA6WK`，作为变体未重复生成文档，但不影响 modeType 覆盖。

## 1.2 实际存在的 modeType 清单与功能判断

共观察 10 种 modeType。出现次数按“表单根 + 嵌套模板”统计；实体文件的 ModelType 只做镜像，不重复计数。

| modeType | 出现位置与次数 | 根外壳 | 视图 | 实体容器 | 功能说明（基于内容） | 关键结构差异 |
|---|---|---|---|---|---|---|
| BillFormModel | 表单根 3 次 | BillFormAp | pcForm、pcList、mobForm、mobList | BillEntity + EntryEntity | 业务单据：编号、状态、分录、权限、BOTP、工作流、打印 | 四视图完整；ListMeta/MobMeta/MobListMeta 三种模板齐全 |
| BaseFormModel | 表单根 1 次 | BasedataFormAp | 同上四视图 | BaseEntity | 基础资料：编码/名称字段、禁用状态、权限维度 | 无分录；`NumberFieldId`/`NameFieldId`/`ForbidStatusName` |
| DynamicFormModel | 表单根 1 次 | FormAp | pcForm | 由实体承载字段 | 动态表单：无列表/移动模板，字段与操作仍来自实体 | 仅单 PC 视图；实体可有分录 |
| MobileBillFormModel | 表单根 1 次；嵌套 MobMeta 4 次 | MobileBillFormAp | mobForm、mobList | BillEntity + EntryEntity | 移动单据：卡片式录入、移动列表 | 根外壳只有移动视图；可作为 PC 单据的 MobMeta 模板 |
| MobileListModel | 嵌套 MobListMeta 5 次 | 无独立根 | mobList | 复用宿主实体 | 移动列表：宿主单据的移动列表模板 | 只以模板形式出现，不单独成文档 |
| BillListCardViewModel | 嵌套 ListMeta 5 次 | 无独立根 | pcList | 复用宿主实体 | PC 列表卡片视图：BillListAp、ListCardViewAp、列绑定 | 只以模板形式出现；与移动列表 key 可同名 |
| WidgetFormModel | 表单根 1 次 | FormAp | pcForm | MainEntity（0 字段） | 卡片控件：标题区、内容区、卡片列表、矢量图标 | 无字段/无操作；控件树即产品主体 |
| LogBillFormModel | 表单根 1 次 | LogBillFormAp | pcForm、pcList | LogBillEntity | 日志单据：接口日志查询、清理 | 字段少；操作由实体提供 |
| ReportFormModel | 表单根 1 次 | ReportFormAp | pcForm | ReportEntity | 报表：过滤面板、ReportListAp、报表查询插件 | 报表控件与 `ReportQueryPlugin` 专属结构 |
| ParameterFormModel_application | 表单根 1 次 | ParameterFormAp | pcForm | ParameterEntity | 应用参数：参数分组与参数项页面 | 无列表模板；字段较少 |

结论：

1. modeType 不能只按名称判断。`WidgetFormModel` 的 `MainEntity` 没有任何字段，产品语义完全由卡片控件树表达；`MobileBillFormModel` 既可以是根表单，也可以作为 PC 单据的 `MobMeta` 模板；`BillListCardViewModel`、`MobileListModel` 只以模板出现。
2. 根外壳与视图存在稳定对应：`BillFormAp/BasedataFormAp/ParameterFormAp/ReportFormAp/LogBillFormAp/FormAp → pcForm`，`ListFormAp → pcList`，`MobileBillFormAp → mobForm`，`MobileListFormAp → mobList`。每个视图恰好一个无 `ParentId` 的根外壳。
3. 模板不是顶层 Items 子节点。`ListMeta/MobMeta/MobListMeta` 位于根外壳内部，各自包裹一份完整 `FormMetadata`。因此三者在统一结构中作为“独立页面”而不是控件子节点。

## 1.3 共性与差异

### 公共结构（所有表单）

- `FormMetadata`：`Id/Key/Name/Number/ModelType/EntityId/InheritPath/DevType/Isv/BizappId/ParentId/Items`。
- `Items` 是扁平集合，层级由 `ParentId + Index` 表达，相同 `Index` 时按文档顺序稳定排序。
- 每个视图一个根外壳；根外壳可携带 `Plugins/JsPlugins/Rules/ClientRules`。
- 页面控件、操作插件、表单规则使用统一的 ID/Key/ClassName 引用体系。
- 实体侧独立成文件，通过表单 `EntityId` 关联；实体、分录、字段、操作、规则、权限、能力控制均在该文件中。

### 类型专属结构

| 差异点 | 单据/基础资料 | 动态表单 | 移动单据/列表 | 报表 | 参数 | 卡片控件 | 日志单据 |
|---|---|---|---|---|---|---|---|
| 根外壳 | BillFormAp / BasedataFormAp | FormAp | MobileBillFormAp | ReportFormAp | ParameterFormAp | FormAp | LogBillFormAp |
| 列表模板 | ListMeta + MobMeta + MobListMeta | 无 | MobListMeta | 无 | 无 | 无 | ListMeta |
| 实体容器 | BillEntity / BaseEntity | MainEntity | BillEntity | ReportEntity | ParameterEntity | MainEntity | LogBillEntity |
| 分录 | 有 | 可有 | 有 | 无 | 无 | 无 | 无 |
| 操作 | 实体级完整 | 实体级少量 | 实体级完整 | 报表查询操作 | 少量 | 无 | 少量 |
| 专属控件 | 单据体/工具栏/审批记录 | 常规控件 | 移动卡片/列表 | ReportFilter/ReportList | 参数面板 | CardRowPanel/CardFlexPanel | 列表/日志字段 |
| 专属能力 | BOTP/工作流/打印/编码规则 | 无 | 移动网络控制 | 报表查询插件 | 无 | 卡片模板插件 | 默认页面设置 |

## 1.4 功能分区与依据

按“元数据的功能职责”而不是 XML 文件名分区，得到 12 个功能区。计数为全语料实测值（含未纳入示例的文件）。

| 序号 | 功能分区 | 承载内容 | 实测计数 | 结构依据 |
|---|---|---|---|---|
| 1 | 标识与路由 | 文档 Id/Key/Name、ModelType、EntityId、视图、来源路径 | 10 个表单 / 8 种根 modeType / 4 类视图 | `FormMetadata` 头字段、根外壳、`EntityId` |
| 2 | 业务对象 | 主实体、类型、继承路径、存储、能力、权限 | 9 个实体 / 6 种主容器（另 25 个 EntryEntity） | `EntityMetadata/Items/*Entity` |
| 3 | 实体结构 | 主实体与分录、表名、主键、索引 | 25 个 EntryEntity，0 个子分录 | `EntryEntity`、`TableName/PkId` |
| 4 | 字段 | 字段类型、物理列、必录、默认值、引用、选项、状态 | 40 类字段标签 / 1589 个字段 | `*Field`、`BizUniqueCode`、`FlexField` |
| 5 | 页面与布局 | 视图页面、根外壳、模板页面 | 20 个页面对象（示例） | 根外壳 + `ListMeta/MobMeta/MobListMeta` |
| 6 | 控件 | 控件类型、父子层级、可见/锁定、绑定 | 46 类 Ap 标签 / 4354 个 Ap 节点（根视图 Items 2687，模板 1667） | `Items` 中 `*Ap` 的 `ParentId/Index` |
| 7 | 操作与行为 | 操作类型、参数、权限项、刷新字段、消息 | 454 个操作 / 71 种 OperationType；206 个参数 / 21 种参数 | `Operation`、`*Parameter` |
| 8 | 插件与扩展 | 服务端/JS/报表插件、扩展锁定 | 640 个插件实例 / 405 个唯一类；7 组 ExtElement | `Plugins/JsPlugins/PlugIns/ReportQueryPlugin/ReportPlugin/ExtElements` |
| 9 | 校验与规则 | 表单规则、业务规则、客户端规则、操作校验 | FormRule 171、BizRule 24、ClientRule 16、Validation 100（6 类） | `Rules/ClientRules/Validations/OpBizRules` |
| 10 | 权限 | 功能权限、维度、权限项 | 7/9 实体带权限结构 | `PermissionControl/PermissionDimension/PermissionItems` |
| 11 | 关联与引用 | 页面-实体、控件-字段/分录/操作、字段引用、扩展锁定 | 示例 2144 条边 / 19 类关系 | 各绑定字段与 ExtElement |
| 12 | 其他扩展 | 未识别属性、拆分表、用户选项/单据参数模板、默认页面 | `unmapped=0`；splitTables 2；template 引用 4 | `SplitTables/UserOption/BillParameter/DefaultPageSetting` |

## 1.5 业务对象层级与关联关系

### 层级事实

1. 文档层：1 个 JSON 文档对应 1 个表单文件 + 1 个实体文件（本语料 9/9 命中）。
2. 业务对象层：实体文件中恰好 1 个非分录主容器（BillEntity/BaseEntity/MainEntity/LogBillEntity/ReportEntity/ParameterEntity）。
3. 分录层：`EntryEntity` 的 `ParentId` 指向主实体；全语料 25 个分录，**没有子分录**，因此不建立不存在的二级分录。
4. 字段层：表头字段无 `ParentId`；分录字段 `ParentId=分录 Id`；实测 0 个孤儿字段。
5. 页面层：页面 → 根外壳 → 控件树；控件树由 `ParentId` 递归，`Index` 排序；模板页面独立于宿主控件树。
6. 操作层：操作属于实体而不是页面；页面控件通过 `OperationKey` 引用操作，因此不把操作挂到控件下面，只建立关系。

### 关联关系（实测）

| 关系类 | 起点 | 终点 | 绑定键 | 实测结果 |
|---|---|---|---|---|
| 页面-实体 | page | entity | `FormMetadata/EntityId` | pcForm 命中；移动模板可指向外部实体 |
| 页面-模板 | 根页面 | 模板页面 | `ListMeta/MobMeta/MobListMeta` | 11 条，全部可解析 |
| 控件-字段 | FieldAp/EntryFieldAp/CardEntryFieldAp | 字段 | `FieldId` → 字段 **Id** | 965 条，仅 1 条未解析 |
| 列表列-字段 | CardListColumnAp/CardDateListColumnAp | 字段 | `ListFieldId` → 字段 **Key** | 84 条，22 条为路径/平台列 |
| 过滤控件-字段 | 过滤行 | 字段 Key 路径 | `FieldName` | 163 条，70 条为 `org.name` 类路径 |
| 控件-分录 | EntryAp/CardEntryAp | EntryEntity | `EntryId` → 分录 Id | 20 条，全部命中 |
| 控件-实体 | BillListAp/FilterContainerAp | 实体 | `EntityId` | 13 条，7 条指向外部移动实体 |
| 控件-操作 | 按钮/工具栏项 | 操作 | `OperationKey` → 操作 Key | 223 条，1 条为动态操作 |
| 控件-数据控件 | ReportFormAp | ReportListAp | `DataControl` | 1 条，命中 |
| 字段-基础资料实体 | 字段 | entity | `BaseEntityId/BillEntityId` | 213 条，外部基础资料实体不在语料内 |
| 字段-字段 | 字段 | 字段 | `RefBaseFieldId/CurrencyFieldId/TypeFieldId/OrgFieldId` 等 | 226 条，部分跨实体 |
| 扩展-元素 | ExtElement | 字段/实体/操作/规则 | `Items/Item/Id + Props/Prop/Id` | 205 条，1 条为外部继承规则 |

关键结论：

- **控件绑定字段用 Id，列表列绑定字段用 Key**。这与知识库中“FieldId→Key”的旧描述不同，本文以 9 个 Bundle 的实测为准；因此统一结构用 `bind.fieldId` 与 `bind.listFieldKey` 两个字段明确区分键空间。
- 列表列与过滤器的路径键（如 `creator.number`、`applyorg.name`、`fseq`）不一定对应实体字段，属平台列或嵌套属性路径，关系保留 `resolved=false` 而不是丢弃。
- `ExtElement/Type=Field` 的 Item Id 可能是**实体的 PkId**（如 `00305e8b000007ac`），不是字段 Id；此类关系指向实体并标记 `scope="entity"`。

## 1.6 modeType 与结构差异矩阵（汇总）

| 结构维度 | BillFormModel | BaseFormModel | DynamicFormModel | MobileBillFormModel | BillListCardViewModel | MobileListModel | WidgetFormModel | LogBillFormModel | ReportFormModel | ParameterFormModel_application |
|---|---|---|---|---|---|---|---|---|---|---|
| 顶层文档 | 是 | 是 | 是 | 是 | 否（模板） | 否（模板） | 是 | 是 | 是 | 是 |
| 根外壳 | BillFormAp | BasedataFormAp | FormAp | MobileBillFormAp | 无 | 无 | FormAp | LogBillFormAp | ReportFormAp | ParameterFormAp |
| PC 表单 | 是 | 是 | 是 | 否 | 否 | 否 | 是 | 是 | 是 | 是 |
| PC 列表 | 是 | 是 | 否 | 否 | 是 | 否 | 否 | 是 | 否 | 否 |
| 移动表单 | 是 | 是 | 否 | 是 | 否 | 否 | 否 | 否 | 否 | 否 |
| 移动列表 | 是 | 是 | 否 | 是 | 否 | 是 | 否 | 否 | 否 | 否 |
| 有分录 | 是 | 否 | 可有 | 是 | 复用宿主 | 复用宿主 | 否 | 否 | 否 | 否 |
| 有操作 | 是 | 是 | 是 | 是 | 复用宿主 | 复用宿主 | 否 | 是 | 是 | 是 |

---

# 第二部分：JSON 总体结构设计

## 2.1 设计原则

1. **文档即 Bundle**：一篇 JSON 文档承载一个表单及其实体，避免把不同实体强行合并，也避免一个实体被多个表单重复展开。
2. **树形优先**：业务对象 → 分录 → 字段、页面 → 控件递归树使用真实 `ParentId/Index`，不扁平化。
3. **引用不复制**：控件不复制字段属性，只保留绑定标识；字段不复制页面信息；操作不复制插件类定义。跨分区通过 `relations` 唯一标识引用。
4. **统一信封**：所有核心节点使用 `id/key/name/kind`；容器字段使用稳定键名；空容器统一输出 `[]` 或 `{}`。
5. **类型专属隔离**：公共属性在信封层，类型专属属性进入 `props`、`ref`、`capabilities`、`permissions`、`extensions`，不污染公共层。
6. **裁剪可审计**：示例生成时的控件/操作截断由 `meta.truncated`、`meta.stats.*Included`、`pages[].truncated` 明确标记；结构本身不受裁剪影响。
7. **未知不丢弃**：未识别属性进入 `props`（标量/结构）或 `extensions.unmapped`；本语料 `unmapped=0`。

## 2.2 顶层结构

```json
{
  "schemaVersion": "1.0.0",
  "generatedAt": "2026-12-03",
  "generator": "build_unified_sample.py (from real XML)",
  "documents": []
}
```

| 节点 | 职责 |
|---|---|
| `schemaVersion` | 结构版本，新增 modeType/属性时保持向后兼容 |
| `generatedAt` | 生成日期（非元数据业务属性） |
| `generator` | 生成器标识，便于追溯 |
| `documents` | 文档数组，每项 = 一个表单 Bundle |

## 2.3 document 七分区

```json
{
  "docId": "cas_payapplybill",
  "meta": {},
  "identity": {},
  "classification": {},
  "businessObjects": [],
  "pages": [],
  "relations": [],
  "extensions": {}
}
```

| 分区 | 职责 | 主要内容 |
|---|---|---|
| `meta` | 来源与技术元信息 | `sources/schemaVersion/truncated/stats/views` |
| `identity` | 文档级标识与继承 | `key/name/id/entityId/bizAppId/parentId/inheritPath/devType/isv/language` |
| `classification` | 类型与能力判定 | `modeType/domain/role/views/hasEntityLayer/hasLayout` |
| `businessObjects` | 实体业务对象树 | 主对象、分录、字段、操作、规则、能力、权限 |
| `pages` | 视图页面与控件树 | 每个视图/模板一篇 page，含递归 layout |
| `relations` | 跨分区引用图 | 页面、控件、字段、操作、扩展之间的 19 类边 |
| `extensions` | 扩展与未映射 | `extElements`、`unmapped`（无内容时省略） |

## 2.4 业务对象组织

```json
{
  "id": "1G4PRG/KA6WK",
  "key": "cas_payapplybill",
  "name": "付款申请单",
  "kind": "BillEntity",
  "level": 0,
  "identity": {},
  "storage": {},
  "capabilities": {},
  "permissions": {},
  "fields": [],
  "entries": [],
  "operations": [],
  "rules": []
}
```

- 一个文档当前恰好 1 个 `level=0` 业务对象；未来多主对象时 `businessObjects` 直接追加，`level` 表达层级。
- 分录固定放在 `entries`，不放进 `fields`；分录字段放在 `entry.fields`。
- `capabilities/permissions/fields/entries/operations/rules` 始终存在；无内容时为 `{}` 或 `[]`，保证 AI 读取键路径稳定。
- `identity.modeType` 保留实体文件自身的 ModelType；`storage` 记录表名、库路由、PkId、PkField。
- 能力与权限是实体级属性，不复制到页面。

## 2.5 字段存储

字段在“所属对象”内就地存储：

- 表头字段：`businessObject.fields[]`，无 `parentId`。
- 分录字段：`entry.fields[]`，`parentId`=分录 Id。
- 类型专属：`ref/options/statusItems/features/filter/props`，公共属性只保留各字段类型都成立的键。

```json
{
  "id": "oDqTuAa0K9",
  "key": "e_payee",
  "name": "收款人基础资料",
  "kind": "ItemClassField",
  "dataType": "itemClass",
  "fieldName": "fepayee",
  "parentId": "3SbfEvlGY7",
  "ref": {
    "typeFieldId": "zYJBzPbCsP",
    "orgFieldId": "IyFQuw0xGm"
  },
  "features": {
    "allowVoucher": true,
    "multiFillable": true
  },
  "props": {
    "editSearchProp": "name"
  }
}
```

设计要点：

1. `kind` 保留 XML 标签（40 类，含 `BizUniqueCode/FlexField`）；`dataType` 是供代码生成/AI 使用的语义类型，不由名称臆造，按实测标签映射。
2. `fieldName` 仅在实际存在时输出；虚拟字段（如部分状态/关联字段）没有物理列。
3. `ref` 只存引用 ID，不展开被引用对象；引用解析结果在 `relations` 中给出。
4. 其他类型专属属性进入 `props`（原始标签转 camelCase，true-only 布尔属性才输出 true）；不保留纯样式/布局冗余。

## 2.6 操作存储

```json
{
  "id": "b599405400000eac",
  "key": "delete",
  "name": "删除",
  "kind": "Operation",
  "operationType": "delete",
  "logEnabled": true,
  "permissionItem": {"itemId": "4715e1f1000000ac", "index": 0},
  "parameters": [],
  "validations": [],
  "bizRules": [],
  "plugins": []
}
```

- 操作挂在实体上，不挂在页面控件上；页面通过 `bind.operationKey` 引用。
- `parameters` 保留参数种类与参数 props（21 种参数标签统一为 `{kind, props}`）。
- `validations` 与 `bizRules` 是操作执行语义的一部分，和表单规则分开。
- `plugins` 统一为插件对象（2.7），`container` 记录来源容器。
- 核心数组始终输出，保证“无参数/无校验/无插件”也可被稳定读取。

## 2.7 插件统一结构

```json
{
  "className": "kd.fi.cas.opplugin.payapply.PayApplyDelDraftOp",
  "kind": "server",
  "container": "Plugins",
  "enabled": true,
  "description": "付款申请单票据信息删除",
  "order": 2
}
```

| 字段 | 说明 |
|---|---|
| `className` | 实现类全名；报表 `ReportPlugin` 为裸类名 |
| `kind` | `server` / `js` / `reportQuery` / `report` |
| `container` | `Plugins` / `JsPlugins` / `PlugIns` / `ReportQueryPlugin` / `ReportPlugin` |
| `enabled` | 缺省为 true（XML 无 Enabled 时） |
| `description/order` | 仅在 XML 有值时输出 |
| `fpk/bizAppId/type/scriptNumber/sourceNumber/sourceName` | 类型专属可选属性 |

插件可出现在：控件、操作、页面根外壳、实体 LinkSet。统一结构使“插件影响面分析”只需按 `className` 聚合。

## 2.8 规则、动作、校验

- `rules` 统一容纳 `FormRule/BizRule/ClientRule`：
  - 公共：`id/kind/enabled/description/preDescription/ruleType/preCondition/triggerField/seq`
  - 动作：`trueActions/falseActions[]`，每项 `{id,kind,actionType,ret,description,fieldIds,expression,fieldName,displayStyles}`。
- 操作级校验使用 `validations[]`：`{id,kind,ruleType,enabled,description,message,expression,keyword,trueThrow,...}`。
- 操作业务规则使用 `bizRules[]`：保留 `id/name/key/ruleType` 等业务规则字段。
- 页面级 `Rules` 与 `ClientRules` 都进入控件 `rules`；规则永远不复制到字段节点。

## 2.9 页面与控件

### 页面对象

```json
{
  "id": "pcForm:cas_payapplybill",
  "view": "pcForm",
  "origin": "root",
  "modeType": "BillFormModel",
  "key": "cas_payapplybill",
  "name": "付款申请单",
  "entityId": "1G4PRG/KA6WK",
  "layoutRoot": "1G4PRG/KA6WK",
  "layout": {},
  "truncated": true
}
```

- `id = view:key`；模板 key 冲突时追加 Id，保证全局唯一。
- `origin = root | ListMeta | MobMeta | MobListMeta`；模板页面 `entityFromTemplate` 表示实体是否继承自模板。
- 每个页面只含一棵 `layout` 树，不再在控件树里内嵌模板。

### 控件对象

```json
{
  "id": "ly3FCeIeSA",
  "key": "payeecurrency",
  "name": "申请币别",
  "kind": "FieldAp",
  "index": 1,
  "bind": {"fieldId": "ly3FCeIeSA"},
  "props": {"fireUpdEvt": true},
  "plugins": [],
  "rules": [],
  "children": []
}
```

- 控件自身属性（`visible/lock/hidden/invisible/props`）与绑定字段属性严格分离：字段的必录、长度、默认值等只在 `businessObject.fields` 中。
- `bind` 是关系摘要（fieldId/entryId/entityId/listFieldKey/fieldName/operationKey/dataControlId），具体边在 `relations`。
- `children` 始终存在，递归表达真实层级；`Index` 保留显示顺序。
- 样式、布局尺寸、主题等不影响业务逻辑的 XML 属性丢弃，统一在 `props` 保留少量可解释属性。

## 2.10 关联关系与命名空间

```json
{"type": "controlField", "from": "control:pcForm:cas_payapplybill/ly3FCeIeSA", "to": "field:ly3FCeIeSA", "via": "FieldId", "resolved": true}
```

| 前缀 | 命名空间 |
|---|---|
| `page:` | 页面 Id（含视图） |
| `control:` | 页面内控件 Id |
| `field:` | 字段 Id |
| `fieldKey:` | 字段 Key（列表/过滤路径） |
| `entity:` | 实体 Id |
| `operation:` | 操作 Id 或 Key（由 via 区分） |
| `formRule:` | 规则 Id |
| `ext:` | 扩展元素类型 |

关系类型 19 种：`pageEntity/pageTemplate/controlField/controlEntry/controlEntity/listColumnField/controlFilterField/controlOperation/controlDataControl/fieldBaseData/fieldRefBill/fieldRefField/fieldCurrency/fieldCurrencyOriginal/fieldCurrencyTarget/fieldType/fieldOrg/fieldExchangeRate/extElementLock`。所有关系可带 `resolved`；跨文档未命中时保留原始目标并标 false。

## 2.11 继承、扩展与模板表达

- 继承：`identity.inheritPath/parentId/masterId`；实体与表单各自保留。
- 扩展：`identity.devType/isv/enableGlobalExtLimits` + `extensions.extElements`。`ExtElement` 按 `Field/Operation/FormRule` 分命名空间；字段目标可能是实体 PkId，映射为实体并加 `scope="entity"`；外部规则保留 `external=true`。
- 模板：`ListMeta/MobMeta/MobListMeta` 变成独立 `page`；宿主页面通过 `pageTemplate` 关系指向模板，而不是把模板塞进控件树。
- 视图：`classification.views` 与 `meta.views` 双重表达；`meta.views` 给出每视图的 modeType、来源、控件数与纳入数。

## 2.12 裁剪与统计

- 生成器级裁剪：主视图控件 400、模板控件 160、操作 150；仅为控制示例体积，不改变 schema。
- 审计字段：`meta.truncated`、`meta.stats.controls/controlsIncluded/operations/operationsIncluded/controlsTruncated/operationsTruncated`、`pages[].truncated`。
- 完整抽取时移除上限即可，结构与属性不变。

## 2.13 为什么不是“按 XML 文件/按 modeType 平铺”

- 按文件平铺会丢失“表单-实体-页面-操作”的功能分区，AI 需要跨文件猜测。
- 按 modeType 平铺会把公共属性与类型专属属性混在一起，新增 modeType 时结构不稳定。
- 本设计的文档内分区稳定（7 个），节点类型稳定（业务对象/分录/字段/操作/插件/规则/页面/控件/关系），modeType 只影响 `classification` 和可选能力对象，因此新增 modeType 不需要推翻现有结构。

---

# 第三部分：完整 JSON 示例

## 3.1 示例文件与生成方式

- 完整可解析示例：[docs/design/samples/unified-metadata-sample.json](file:///C:/Users/south/Desktop/cosmic-dev-helper-tool/docs/design/samples/unified-metadata-sample.json)
- 生成器：`build_unified_sample.py`，仅读取 `metadata/forms` 与 `metadata/entities` 的真实 XML。
- 校验：Python `json.load` 通过；无注释、无尾随逗号、无非标准类型。
- 文件规模：约 3.7 MB，9 篇文档；`meta.truncated` 标记裁剪，未裁剪文档为 false。

## 3.2 覆盖矩阵

| docId | modeType | 视图 | 业务对象/分录/字段 | 页面/控件（纳入） | 操作（纳入） | 关系 | 插件 | 规则 |
|---|---|---|---|---|---|---|---|---|
| cas_payapplybill | BillFormModel | pcForm/pcList/mobForm/mobList | 1/11/527 | 4/1053(705) | 125(125) | 721 | 117 | 49 |
| cas_paymentbilltype | BaseFormModel | pcForm/pcList/mobForm/mobList | 1/0/17 | 4/102(102) | 34(34) | 75 | 16 | 5 |
| 8b4t_cas_payapplybil_ext | DynamicFormModel | pcForm | 1/2/167 | 1/189(189) | 8(8) | 210 | 9 | 7 |
| 8b4t_cas_paybill_ext | BillFormModel | pcForm/pcList/mobForm/mobList | 1/8/680 | 4/1730(730) | 210(150) | 889 | 371 | 103 |
| 8b4t_cas_transap_entry_mb | MobileBillFormModel | mobForm/mobList | 1/4/118 | 2/51(51) | 67(67) | 131 | 22 | 4 |
| tnd_project_card | WidgetFormModel | pcForm | 1/0/0 | 1/16(16) | 0(0) | 5 | 2 | 0 |
| tsate_api_log | LogBillFormModel | pcForm/pcList | 1/0/8 | 2/34(34) | 3(3) | 21 | 3 | 0 |
| 8b4t_paybill_dif_analysis | ReportFormModel | pcForm | 1/0/45 | 1/58(58) | 6(6) | 64 | 2 | 0 |
| 8b4t_ssc_param_ext | ParameterFormModel_application | pcForm | 1/0/27 | 1/68(68) | 1(1) | 28 | 2 | 2 |

覆盖结论：

- 10 种实际 modeType 全部覆盖：8 种作为文档根类型，`BillListCardViewModel`、`MobileListModel` 作为嵌套模板页面，`MobileBillFormModel` 同时覆盖根表单与 MobMeta 模板。
- 4 类视图全部覆盖：pcForm、pcList、mobForm、mobList。
- 嵌套层级覆盖：主业务对象 → 分录 → 字段；页面 → 控件递归树；模板页面独立；关系图含 19 类边。
- `8b4t_cas_otherpaybill` 与付款申请单共用实体，作为同模式变体未重复收录；其 XML 统计已计入第一部分。

## 3.3 文档头与分区（真实摘录）

以下片段均摘自示例文件；为控制篇幅，长数组只保留代表项，标题会注明“节选”。完整节点以示例文件为准。

```json
{
  "docId": "cas_payapplybill",
  "meta": {
    "sources": [
      {"path": "metadata/forms/cas_payapplybill.xml", "rootTag": "FormMetadata", "role": "form"},
      {"path": "metadata/entities/cas_payapplybill.xml", "rootTag": "EntityMetadata", "role": "entity"}
    ],
    "schemaVersion": "1.0.0",
    "truncated": true
  },
  "identity": {
    "key": "cas_payapplybill",
    "name": "付款申请单",
    "id": "1G4PRG/KA6WK",
    "entityId": "1G4PRG/KA6WK",
    "bizAppId": "d2bb1733000000ac",
    "parentId": "10517f8400015eac",
    "inheritPath": "00305e8b000006ac,10517f8400015eac",
    "devType": "0",
    "isv": "kingdee",
    "enableGlobalExtLimits": true,
    "language": "zh_CN"
  },
  "classification": {
    "modeType": "BillFormModel",
    "domain": "bill",
    "role": "form",
    "views": ["pcForm", "pcList", "mobForm", "mobList"],
    "hasEntityLayer": true,
    "hasLayout": true
  }
}
```

## 3.4 业务对象、分录、字段与规则（真实摘录）

```json
{
  "id": "SojKBvCSVx",
  "key": "cas_payapplypaidentry",
  "name": "已付款明细分录",
  "kind": "EntryEntity",
  "storage": {"tableName": "t_cas_payapplypaidentry"},
  "index": 21,
  "fields": [
    {
      "id": "fkLSWPFYto",
      "key": "e_payedamount",
      "name": "收款金额",
      "kind": "AmountField",
      "dataType": "amount",
      "fieldName": "fpayedamount",
      "parentId": "SojKBvCSVx",
      "defaultValue": "0",
      "features": {"allowVoucher": true, "multiFillable": true},
      "props": {"dataScope": "[0,]"}
    },
    {
      "id": "X7XMK0eoJe",
      "key": "e_paymentid",
      "name": "付款单id",
      "kind": "BigIntField",
      "dataType": "long",
      "fieldName": "fpaymentid",
      "parentId": "SojKBvCSVx",
      "index": 1,
      "defaultValue": "0"
    }
  ],
  "rules": []
}
```

主业务对象头（节选）：

```json
{
  "id": "1G4PRG/KA6WK",
  "key": "cas_payapplybill",
  "name": "付款申请单",
  "kind": "BillEntity",
  "level": 0,
  "identity": {
    "modeType": "BillFormModel",
    "inheritPath": "00305e8b000006ac,10517f8400015eac",
    "devType": "0",
    "isv": "kingdee",
    "parentId": "10517f8400015eac",
    "bizAppId": "d2bb1733000000ac",
    "enableGlobalExtLimits": true
  },
  "storage": {
    "tableName": "t_cas_payapplybill",
    "dbRoute": "cas",
    "pkId": "00305e8b000007ac",
    "pkField": "FId"
  },
  "capabilities": {
    "businessControl": {
      "voucher": true,
      "billType": true,
      "botp": true,
      "isPrint": true,
      "codeNumber": true,
      "workFlow": true
    },
    "billStatusFieldId": "6q69iznvHX",
    "mainOrg": "kGQLEU4OhY"
  },
  "permissions": {
    "controlFunction": true,
    "dimension": {
      "dimensionControl": "DIM_ORG",
      "dataDimension": "kGQLEU4OhY",
      "dataDimensionField": "payorg",
      "publishApps": ["/SIQN87JDP2A", "0HAJN6NF6DOV", "1P1ZB7OT4RY/", "d2bb1733000000ac"],
      "id": "ZNux9TYD",
      "key": "permissiondimension",
      "name": "维度控制"
    }
  }
}
```

表单规则（位于根外壳 `rules`）：

```json
{
  "id": "1G5ODO8YN0QW",
  "kind": "FormRule",
  "enabled": true,
  "description": "收款币种锁定",
  "preDescription": "isdiffcur = false",
  "ruleType": "FormRule",
  "preCondition": "isdiffcur = false",
  "seq": 1,
  "trueActions": [
    {
      "id": "1MKSAGB22RBV",
      "kind": "LockFieldAction",
      "actionType": "LockFieldAction",
      "ret": 251,
      "description": "锁定字段",
      "fieldIds": ["du2uqgjcK8"]
    }
  ],
  "falseActions": [
    {
      "id": "1MKSAGB24S3V",
      "kind": "UnlockFieldAction",
      "actionType": "UnlockFieldAction",
      "ret": 251,
      "description": "解锁字段",
      "fieldIds": ["du2uqgjcK8"]
    }
  ]
}
```

## 3.5 操作、参数、校验、插件（真实摘录）

```json
{
  "id": "b599405400000eac",
  "key": "delete",
  "name": "删除",
  "kind": "Operation",
  "operationType": "delete",
  "logEnabled": true,
  "permissionItem": {"itemId": "4715e1f1000000ac", "index": 0},
  "parameters": [
    {
      "kind": "DelParameter",
      "props": {"operationKey": "next", "listDelScope": "seldata"}
    }
  ],
  "validations": [
    {
      "id": "1d11920c000004ac",
      "kind": "ConditionValidation",
      "ruleType": "FormValidate",
      "enabled": true,
      "description": "合法性校验",
      "message": "只能删除暂存的数据。",
      "expression": "billstatus = 'A'",
      "keyword": "billstatus"
    },
    {
      "id": "1+9OXACHMV3M",
      "kind": "ConditionValidation",
      "ruleType": "FormValidate",
      "enabled": true,
      "description": "下游单据存在性校验",
      "message": "存在下游单据，不能删除。",
      "expression": "IsPush()",
      "trueThrow": true
    }
  ],
  "bizRules": [],
  "plugins": [
    {
      "className": "kd.bos.coderule.CodeRuleDeleteOp",
      "kind": "server",
      "container": "Plugins",
      "enabled": true
    },
    {
      "className": "kd.fi.cas.opplugin.payapply.PayApplyInvalidOp",
      "kind": "server",
      "container": "Plugins",
      "enabled": true,
      "order": 1
    },
    {
      "className": "kd.fi.cas.opplugin.payapply.PayApplyDelDraftOp",
      "kind": "server",
      "container": "Plugins",
      "enabled": true,
      "description": "付款申请单票据信息删除",
      "order": 2
    },
    {
      "className": "kd.cmhk.image.jk.service.DestroyImageOpPlugin",
      "kind": "server",
      "container": "Plugins",
      "enabled": true,
      "description": "对接影像系统",
      "order": 3
    }
  ]
}
```

## 3.6 页面、模板页面与控件树（真实摘录）

```json
{
  "id": "pcList:cardviewdesigner",
  "view": "pcList",
  "origin": "ListMeta",
  "modeType": "BillListCardViewModel",
  "key": "cardviewdesigner",
  "name": "付款申请单",
  "entityId": "1G4PRG/KA6WK",
  "layoutRoot": "b599405400000aac",
  "entityFromTemplate": false
}
```

```json
{
  "id": "ly3FCeIeSA",
  "key": "payeecurrency",
  "name": "申请币别",
  "kind": "FieldAp",
  "index": 1,
  "bind": {"fieldId": "ly3FCeIeSA"},
  "props": {"fireUpdEvt": true},
  "children": []
}
```

单据体控件（一级控件引用分录）：

```json
{
  "id": "4pHV8JwpXb",
  "key": "apcaseinfo",
  "name": "案件信息",
  "kind": "EntryAp",
  "bind": {"entryId": "4pHV8JwpXb"},
  "lock": "edit,new,view,audit,submit",
  "props": {"showSeq": true, "autoRowHeight": true, "showSelChexkbox": true},
  "children": [
    {
      "id": "wNNd1QYd1M",
      "key": "casenumber",
      "name": "案件编码",
      "kind": "EntryFieldAp",
      "index": 1,
      "bind": {"fieldId": "wNNd1QYd1M"},
      "children": []
    }
  ]
}
```

页面与模板关系：

```json
[
  {"type": "pageEntity", "from": "page:pcForm:cas_payapplybill", "to": "entity:1G4PRG/KA6WK", "via": "FormMetadata/EntityId", "resolved": true},
  {"type": "pageEntity", "from": "page:mobForm:cas_payapplybill_mob", "to": "entity:2PKNIG6QGCCI", "via": "FormMetadata/EntityId", "resolved": false},
  {"type": "pageTemplate", "from": "page:pcForm:cas_payapplybill", "to": "page:pcList:cardviewdesigner", "via": "ListMeta"},
  {"type": "pageTemplate", "from": "page:pcForm:cas_payapplybill", "to": "page:mobForm:cas_payapplybill_mob", "via": "MobMeta"},
  {"type": "pageTemplate", "from": "page:pcForm:cas_payapplybill", "to": "page:mobList:cardviewdesigner", "via": "MobListMeta"}
]
```

## 3.7 关系图（真实摘录）

```json
[
  {"type": "controlField", "from": "control:pcForm:cas_payapplybill/ly3FCeIeSA", "to": "field:ly3FCeIeSA", "via": "FieldId", "resolved": true},
  {"type": "listColumnField", "from": "control:pcList:cardviewdesigner/b5994054000011ac", "to": "fieldKey:billno", "via": "ListFieldId", "resolved": true},
  {"type": "controlEntry", "from": "control:pcForm:cas_payapplybill/4pHV8JwpXb", "to": "entry:4pHV8JwpXb", "via": "EntryId", "resolved": true},
  {"type": "controlOperation", "from": "control:pcForm:cas_payapplybill/OIH3zXe3q8", "to": "operation:delete", "via": "OperationKey", "resolved": true},
  {"type": "fieldBaseData", "from": "field:mGJPp5Qux7", "to": "entity:68bde9ca00000eac", "via": "entityId", "resolved": false},
  {"type": "extElementLock", "from": "ext:Field", "to": "entity:1G4PRG/KA6WK", "via": "MainOrg", "lockType": "lock", "resolved": true, "scope": "entity"}
]
```

## 3.8 扩展结构（真实摘录）

`cas_payapplybill` 的扩展元素（只列代表项）：

```json
{
  "extElements": [
    {
      "type": "Field",
      "items": [
        {
          "id": "fkLSWPFYto",
          "props": [
            {"id": "CurrencyFieldId", "lockType": "lock"},
            {"id": "AmountPrecisionType", "lockType": "lock"}
          ]
        }
      ]
    },
    {
      "type": "Operation",
      "items": [
        {
          "id": "b599405400000dac",
          "props": [{"id": "network", "lockType": "lock"}]
        }
      ]
    }
  ]
}
```

外部继承规则（`8b4t_cas_paybill_ext`，目标不在当前文件规则集中）：

```json
{
  "type": "FormRule",
  "items": [
    {
      "id": "00305e8b000005ac",
      "props": [{"id": "5/2ST2+DWKYD", "lockType": "unlock"}]
    }
  ]
}
```

对应关系保留 `resolved=false, external=true`。

## 3.9 其他类型代表文档

| modeType | 关键差异在示例中的落点 |
|---|---|
| BaseFormModel | 根外壳 `BasedataFormAp`；`capabilities.numberFieldId/nameFieldId/forbidStatusName` |
| DynamicFormModel | 仅 `pcForm`；实体 167 字段、2 分录 |
| MobileBillFormModel | `MobileBillFormAp`；`mobForm/mobList` 两页；移动实体 `cas_transferapply` |
| WidgetFormModel | 根 `FormAp`；0 字段、0 操作、16 控件；CardListColumnAp 绑定 `listFieldKey` |
| LogBillFormModel | `LogBillFormAp`；8 字段；`defaultPageSetting` |
| ReportFormModel | `ReportFormAp`；`ReportListAp` + `ReportQueryPlugin`；`DataControl` 关系 |
| ParameterFormModel_application | `ParameterFormAp`；ParameterEntity 27 字段；无列表模板 |

---

# 第四部分：属性说明文档

说明：“是否必需”中“是”表示所有该节点必定输出；“条件”表示由源 XML 存在性或类型决定；“否”为可选。

## 4.1 顶层与 document

| 属性名称 | 数据类型 | 是否必需 | 属性说明 | 来源 |
|---|---|---|---|---|
| schemaVersion | string | 是 | JSON 结构版本 | 生成器常量 |
| generatedAt | string | 是 | 生成日期 | 生成器 |
| generator | string | 是 | 生成器标识 | 生成器 |
| documents | array | 是 | 文档数组 | 生成器 |
| docId | string | 是 | 文档标识，默认表单 Key | FormMetadata/Key |
| meta | object | 是 | 来源、版本、统计、视图信息 | 生成器 |
| meta.sources | array | 是 | 源 XML 路径、根标签、角色 | 输入文件 |
| meta.schemaVersion | string | 是 | 文档结构版本 | 生成器 |
| meta.truncated | boolean | 是 | 是否存在裁剪 | 生成器 |
| meta.stats | object | 是 | 各类节点计数 | 生成器统计 |
| meta.views | array | 是 | 视图、modeType、来源、控件数/纳入数 | 根外壳与模板解析 |
| identity | object | 是 | 文档级标识与继承 | FormMetadata |
| identity.key | string | 是 | 表单 Key | FormMetadata/Key |
| identity.name | string | 是 | 表单名称 | FormMetadata/Name |
| identity.id | string | 是 | 表单 Id | FormMetadata/Id |
| identity.entityId | string | 是 | 关联实体 Id | FormMetadata/EntityId |
| identity.bizAppId | string | 是 | 业务应用 Id | FormMetadata/BizappId |
| identity.parentId | string | 条件 | 父表单 Id | FormMetadata/ParentId |
| identity.masterId | string | 条件 | 主表单 Id | FormMetadata/MasterId |
| identity.inheritPath | string | 条件 | 继承路径 | FormMetadata/InheritPath |
| identity.devType | string | 是 | 开发类型（0 标准/2 扩展等） | FormMetadata/DevType |
| identity.isv | string | 是 | 开发商 | FormMetadata/Isv |
| identity.enableGlobalExtLimits | boolean | 条件 | 全局扩展限制开关 | FormMetadata/EnableGlobalExtLimits |
| identity.language | string | 是 | 默认语言 | 根外壳/Language |
| classification | object | 是 | 类型与能力判定 | 生成器 |
| classification.modeType | string | 是 | 表单 modeType | FormMetadata/ModelType |
| classification.domain | string | 是 | 业务域（bill/basedata/mobile/report/param/widget/log/dynamic） | modeType + 内容判定 |
| classification.role | string | 是 | form/entity 角色 | 生成器 |
| classification.views | array | 是 | 视图列表 | 根外壳与模板 |
| classification.hasEntityLayer | boolean | 是 | 是否有实体层 | EntityId + 实体文件 |
| classification.hasLayout | boolean | 是 | 是否有页面布局 | 根外壳 |
| classification.entityModeType | string | 条件 | 实体 ModelType（与表单不同时输出） | EntityMetadata/ModelType |
| businessObjects | array | 是 | 业务对象树 | EntityMetadata |
| pages | array | 是 | 页面与控件树 | FormMetadata/Items |
| relations | array | 是 | 跨分区引用边 | 解析结果 |
| extensions | object | 是 | 扩展与未映射 | ExtElements 等 |

## 4.2 业务对象

| 属性名称 | 数据类型 | 是否必需 | 属性说明 | 来源 |
|---|---|---|---|---|
| id | string | 是 | 主实体 Id | EntityMetadata/Items/*Entity/Id |
| key | string | 是 | 实体 Key | 同上/Key |
| name | string | 是 | 实体名称 | 同上/Name |
| kind | string | 是 | BillEntity/BaseEntity/MainEntity/LogBillEntity/ReportEntity/ParameterEntity | 实体容器标签 |
| level | integer | 是 | 层级，当前主对象为 0 | 生成器 |
| identity | object | 是 | 类型、继承、开发商标识 | EntityMetadata 头 |
| identity.modeType | string | 是 | 实体 ModelType | EntityMetadata/ModelType |
| identity.inheritPath | string | 条件 | 继承路径 | EntityMetadata/InheritPath |
| identity.devType | string | 是 | 开发类型 | EntityMetadata/DevType |
| identity.isv | string | 是 | 开发商 | EntityMetadata/Isv |
| identity.parentId | string | 条件 | 父实体 Id | EntityMetadata/ParentId |
| identity.masterId | string | 条件 | 主实体 Id | EntityMetadata/MasterId |
| identity.bizAppId | string | 条件 | 业务应用 Id | EntityMetadata/BizappId |
| identity.enableGlobalExtLimits | boolean | 条件 | 全局扩展限制 | EntityMetadata/EnableGlobalExtLimits |
| storage | object | 是 | 存储信息 | 主实体 |
| storage.tableName | string | 条件 | 物理表名 | 主实体/TableName |
| storage.dbRoute | string | 是 | 数据库路由 | 主实体/dbRoute |
| storage.pkId | string | 是 | 设计态主键 Id | 主实体/PkId |
| storage.pkField | string | 条件 | 主键字段 | 主实体/PkFieldName |
| capabilities | object | 是 | 业务能力 | 主实体各能力标签 |
| capabilities.businessControl | object | 条件 | 单据业务控制 | BusinessControl |
| capabilities.networkControl | array | 条件 | 网络控制操作 | NetworkControl/NetCtrlOperation |
| capabilities.linkSet | object | 条件 | 关联配置、跟踪表、插件 | LinkSet |
| capabilities.ctLinkSet | object | 条件 | 关联跟踪表配置 | CtLinkSet |
| capabilities.splitTables | array | 条件 | 拆分表配置 | SplitTables/SplitTable |
| capabilities.billStatusFieldId | string | 条件 | 单据状态字段 Id | BillStatus |
| capabilities.billParameterTemplate | string | 条件 | 单据参数模板 | BillParameter |
| capabilities.userOptionTemplate | string | 条件 | 用户选项模板 | UserOption |
| capabilities.numberFieldId | string | 条件 | 基础资料编码字段 | NumberFieldId |
| capabilities.nameFieldId | string | 条件 | 基础资料名称字段 | NameFieldId |
| capabilities.forbidStatusName | string | 条件 | 禁用状态名称 | ForbidStatusName |
| capabilities.mainOrg | string | 条件 | 主组织字段 | MainOrg |
| capabilities.defaultPageSetting | object | 条件 | 默认页面设置 | DefaultPageSetting |
| capabilities.enableExtendProperty | boolean | 条件 | 允许扩展属性 | EnableExtendProperty |
| capabilities.enableInheritProperty | boolean | 条件 | 允许继承属性 | EnableInheritProperty |
| permissions | object | 是 | 权限控制 | 主实体 |
| permissions.controlFunction | boolean | 条件 | 功能权限开关 | PermissionControl/ControlFunction |
| permissions.dimension | object | 条件 | 权限维度 | PermissionDimension |
| permissions.dimension.dimensionControl | string | 条件 | 维度控制类型 | PermissionDimension/DimensionControl |
| permissions.dimension.dataDimension | string | 条件 | 数据维度 | PermissionDimension/DataDimension |
| permissions.dimension.dataDimensionField | string | 条件 | 数据维度字段 | PermissionDimension/DataDimensionField |
| permissions.dimension.publishApps | array | 条件 | 发布应用 | PermissionDimension/PublishApps（JSON） |
| permissions.items | array | 条件 | 权限项列表 | PermissionItems/PermissionItem |
| permissions.items[].itemId | string | 条件 | 权限项 Id | PermissionItem/ItemId |
| permissions.items[].index | integer | 条件 | 权限项顺序 | PermissionItem/Index |
| fields | array | 是 | 表头字段 | Items/*Field |
| entries | array | 是 | 分录 | Items/EntryEntity |
| operations | array | 是 | 操作 | 主实体/Operations/Operation |
| rules | array | 是 | 业务规则 | 主实体/Rules |

## 4.3 分录

| 属性名称 | 数据类型 | 是否必需 | 属性说明 | 来源 |
|---|---|---|---|---|
| id | string | 是 | 分录 Id | EntryEntity/Id |
| key | string | 是 | 分录 Key | EntryEntity/Key |
| name | string | 是 | 分录名称 | EntryEntity/Name |
| kind | string | 是 | EntryEntity（本语料无子分录） | EntryEntity 标签 |
| storage | object | 条件 | 存储信息 | EntryEntity |
| storage.tableName | string | 条件 | 分录表名 | EntryEntity/TableName |
| storage.dbRoute | string | 条件 | 数据库路由 | EntryEntity/dbRoute |
| storage.pkId | string | 条件 | 设计态主键 | EntryEntity/PkId |
| index | integer | 条件 | 分录顺序 | EntryEntity/Index |
| props | object | 条件 | 其他专属属性（如 keyFieldId） | EntryEntity 其余标签 |
| fields | array | 是 | 分录字段 | ParentId=分录 Id |
| rules | array | 是 | 分录业务规则 | EntryEntity/Rules |

## 4.4 字段

| 属性名称 | 数据类型 | 是否必需 | 属性说明 | 来源 |
|---|---|---|---|---|
| id | string | 是 | 字段 Id | *Field/Id |
| key | string | 是 | 字段 Key | *Field/Key |
| name | string | 是 | 字段名称 | *Field/Name |
| kind | string | 是 | XML 字段标签（40 类） | *Field 标签 |
| dataType | string | 是 | 语义类型（text/amount/date/combo/long 等） | 标签映射 |
| fieldName | string | 条件 | 物理列名 | *Field/FieldName |
| parentId | string | 条件 | 所属分录 Id；表头字段省略 | *Field/ParentId |
| index | integer | 条件 | 字段顺序 | *Field/Index |
| required | boolean | 条件 | 是否必录 | *Field/MustInput |
| requiredCondition | string | 条件 | 条件必录表达式 | *Field/MustInputCondition |
| defaultValue | string | 条件 | 默认值 | *Field/DefValue |
| defaultValueExpression | string | 条件 | 默认值表达式 | *Field/DefValueDesign |
| maxLength | integer | 条件 | 最大长度 | *Field/MaxLength |
| minLength | integer | 条件 | 最小长度 | *Field/MinLength |
| precision | integer | 条件 | 精度 | *Field/Precision |
| scale | integer | 条件 | 小数位 | *Field/Scale |
| ref | object | 条件 | 引用对象集合 | *Field 引用标签 |
| ref.entityId | string | 条件 | 基础资料实体 Id | BaseEntityId |
| ref.billEntityId | string | 条件 | 引用单据实体 Id | BillEntityId |
| ref.baseFieldId | string | 条件 | 引用基础字段 Id | RefBaseFieldId |
| ref.refDisplayProp | string | 条件 | 引用显示属性 | RefDisplayProp |
| ref.currencyFieldId | string | 条件 | 币别字段 | CurrencyFieldId |
| ref.originalCurrencyFieldId | string | 条件 | 原币字段 | OriginalCurrencyFieldId |
| ref.targetCurrencyFieldId | string | 条件 | 目标币字段 | TargetCurrencyFieldId |
| ref.typeFieldId | string | 条件 | 类型字段 | TypeFieldId |
| ref.orgFieldId | string | 条件 | 组织字段 | OrgFieldId |
| ref.exchangeRateDateFieldId | string | 条件 | 汇率日期字段 | ExRateDateFieldId |
| ref.exchangeRateQuotationId | string | 条件 | 汇率报价 | ExRateQuotationId |
| ref.exchangeRateTypeFieldId | string | 条件 | 汇率类型字段 | ExRateTypeFieldId |
| options | array | 条件 | 下拉选项（caption/value/seq） | ComboItems |
| statusItems | array | 条件 | 状态项（statusKey/statusName/operatorKey/operationDateKey/clearOperationKey） | StatusItems |
| features | object | 条件 | 字段能力（copyable/allowVoucher/multiFillable 等） | Features |
| filter | object | 条件 | 字段过滤条件 | Filter/FilterCondition |
| props | object | 条件 | 其他专属属性（tips/itemTypes/dataScope 等） | 其余标签 |

## 4.5 操作、参数、校验、业务规则

| 属性名称 | 数据类型 | 是否必需 | 属性说明 | 来源 |
|---|---|---|---|---|
| id | string | 是 | 操作 Id | Operation/Id |
| key | string | 是 | 操作 Key（控件引用键） | Operation/Key |
| name | string | 是 | 操作名称 | Operation/Name |
| kind | string | 是 | 固定 Operation | 生成器 |
| operationType | string | 是 | 操作类型（71 种实测） | Operation/OperationType |
| logEnabled | boolean | 条件 | 是否记录日志 | Operation/LogEnable |
| messageEnabled | boolean | 条件 | 是否启用操作消息 | Operation/OpMessageEnable |
| confirmMessage | string | 条件 | 确认消息 | ConfirmMsg |
| successMessage | string | 条件 | 成功消息 | SuccessMsg |
| permissionItem | object | 条件 | 权限项与序号 | PermissionItem |
| refreshFieldIds | array | 条件 | 刷新字段 Id 列表 | RefreshFields/FieldId |
| parameters | array | 是 | 参数列表 | 各类 *Parameter |
| parameters[].kind | string | 是 | 参数标签（21 种） | *Parameter 标签 |
| parameters[].props | object | 条件 | 参数属性 | 参数子标签 |
| validations | array | 是 | 操作校验 | Operation/Validations |
| validations[].id | string | 条件 | 校验 Id | *Validation/Id |
| validations[].kind | string | 是 | 校验类型（6 种） | *Validation 标签 |
| validations[].ruleType | string | 条件 | 校验规则类型 | RuleType |
| validations[].enabled | boolean | 条件 | 是否启用 | Enabled |
| validations[].message | string | 条件 | 校验提示 | Message |
| validations[].expression | string | 条件 | 校验表达式 | Expression |
| validations[].keyword | string | 条件 | 关键字 | Keyword |
| validations[].trueThrow | boolean | 条件 | 是否抛异常 | TrueThrow |
| bizRules | array | 是 | 操作业务规则 | OpBizRules |
| bizRules[].id | string | 条件 | 规则 Id | OpBizRuleElement/Id |
| bizRules[].name | string | 条件 | 规则名称 | Name |
| bizRules[].key | string | 条件 | 规则 Key | Key |
| bizRules[].ruleType | string | 条件 | 规则类型 | RuleType |
| plugins | array | 是 | 操作插件 | Plugins/JsPlugins |

## 4.6 插件

| 属性名称 | 数据类型 | 是否必需 | 属性说明 | 来源 |
|---|---|---|---|---|
| className | string | 是 | 插件实现类全名（报表插件可为裸类名） | ClassName / ReportPlugin |
| kind | string | 是 | server/js/reportQuery/report | 容器映射 |
| container | string | 是 | Plugins/JsPlugins/PlugIns/ReportQueryPlugin/ReportPlugin | 源容器标签 |
| enabled | boolean | 是 | 是否启用，缺省 true | Enabled 或默认 |
| description | string | 条件 | 插件说明 | Description |
| order | integer | 条件 | 执行顺序 | Order/Seq |
| fpk | string | 条件 | 插件指纹 | FPK |
| bizAppId | string | 条件 | 业务应用 Id | BizAppId |
| type | string | 条件 | 插件类型 | Type |
| sourceNumber | string | 条件 | 来源编号 | SourceNumber |
| sourceName | string | 条件 | 来源名称 | SourceName |
| scriptNumber | string | 条件 | 脚本编号 | ScriptNumber |

## 4.7 规则与动作

| 属性名称 | 数据类型 | 是否必需 | 属性说明 | 来源 |
|---|---|---|---|---|
| id | string | 是 | 规则 Id | FormRule/BizRule/ClientRule/Id |
| kind | string | 是 | FormRule/BizRule/ClientRule | 容器标签 |
| enabled | boolean | 条件 | 是否启用 | Enabled |
| description | string | 条件 | 规则描述 | Description |
| preDescription | string | 条件 | 前置条件文本 | PreConditionDescription |
| ruleType | string | 条件 | 规则类型 | RuleType |
| preCondition | string | 条件 | 前置条件表达式 | PreCondition |
| triggerField | string | 条件 | 触发字段 | TriggerField |
| seq | integer | 条件 | 执行顺序 | Seq |
| trueActions | array | 条件 | 条件成立动作 | TrueActions |
| falseActions | array | 条件 | 条件不成立动作 | FalseActions |
| actions[].id | string | 是 | 动作 Id | Action/Id |
| actions[].kind | string | 是 | 动作标签 | Action 标签 |
| actions[].actionType | string | 是 | 动作类型（15 种实测） | ActionType |
| actions[].ret | integer | 条件 | 返回码 | Ret |
| actions[].description | string | 条件 | 动作说明 | Description |
| actions[].fieldIds | array | 条件 | 目标字段 Id | Fields/FieldId |
| actions[].fieldName | string \| object | 条件 | 目标字段名；可为对象（TakeBaseProperty） | FieldName |
| actions[].expression | string \| object | 条件 | 表达式（公式/条件）或结构化取值定义 | Expression / TakeValueId |
| actions[].displayStyles | string | 条件 | 显示样式 | DisplayStyles |

## 4.8 页面与控件

| 属性名称 | 数据类型 | 是否必需 | 属性说明 | 来源 |
|---|---|---|---|---|
| pages[].id | string | 是 | 页面 Id（view:key） | 生成器 |
| pages[].view | string | 是 | pcForm/pcList/mobForm/mobList | 根外壳映射 |
| pages[].origin | string | 是 | root/ListMeta/MobMeta/MobListMeta | 模板解析 |
| pages[].modeType | string | 是 | 页面 modeType | 根或模板 FormMetadata |
| pages[].key | string | 是 | 页面 Key | 根外壳/模板 Key |
| pages[].name | string | 是 | 页面名称 | 根外壳/模板 Name |
| pages[].entityId | string | 是 | 页面关联实体 | FormMetadata/EntityId |
| pages[].layoutRoot | string | 是 | 根控件 Id | 根外壳 Id |
| pages[].layout | object | 是 | 控件树根 | 根外壳 |
| pages[].truncated | boolean | 条件 | 该页控件是否裁剪 | 生成器 |
| pages[].entityFromTemplate | boolean | 条件 | 实体是否继承自模板 | 生成器判定 |
| control.id | string | 是 | 控件 Id | *Ap/Id |
| control.key | string | 是 | 控件 Key | *Ap/Key |
| control.name | string | 条件 | 控件名称 | *Ap/Name |
| control.kind | string | 是 | 控件标签（46 类 Ap） | *Ap 标签 |
| control.index | integer | 条件 | 同级顺序 | *Ap/Index |
| control.bind | object | 条件 | 绑定摘要 | *Ap 绑定标签 |
| control.bind.fieldId | string | 条件 | 字段 Id（FieldId） | FieldAp/EntryFieldAp/CardEntryFieldAp |
| control.bind.entryId | string | 条件 | 分录 Id（EntryId） | EntryAp/CardEntryAp |
| control.bind.entityId | string | 条件 | 实体 Id（EntityId） | BillListAp/FilterContainerAp |
| control.bind.listFieldKey | string | 条件 | 列表列字段 Key（ListFieldId） | CardListColumnAp 等 |
| control.bind.fieldName | string | 条件 | 过滤字段路径（FieldName） | FilterRow |
| control.bind.operationKey | string | 条件 | 操作 Key（OperationKey） | 按钮/工具栏项 |
| control.bind.dataControlId | string | 条件 | 数据控件 Id（DataControl） | ReportFormAp |
| control.visible | string | 条件 | 可见状态表达式 | Visible |
| control.lock | string | 条件 | 锁定状态 | Lock |
| control.hidden | boolean | 条件 | 是否隐藏 | Hidden |
| control.invisible | boolean | 条件 | 是否不可见 | Invisible |
| control.props | object | 条件 | 控件专属属性（tips/dropdownItems/filter/sortFields/options/operationColumns 等） | 其余标签 |
| control.plugins | array | 条件 | 控件插件 | Plugins/JsPlugins |
| control.rules | array | 条件 | 控件规则 | Rules/ClientRules |
| control.children | array | 是 | 子控件（递归） | ParentId 索引 |

## 4.9 关系

| 属性名称 | 数据类型 | 是否必需 | 属性说明 | 来源 |
|---|---|---|---|---|
| type | string | 是 | 19 类关系之一 | 生成器 |
| from | string | 是 | 起点命名空间 Id | 生成器 |
| to | string | 是 | 终点命名空间 Id | 生成器 |
| via | string | 是 | 绑定属性名 | 源 XML 标签 |
| resolved | boolean | 条件 | 目标是否在当前文档索引命中 | 生成器 |
| lockType | string | 条件 | 扩展锁定/解锁 | ExtElement/Props/Prop/LockType |
| scope | string | 条件 | 目标作用域（如 entity） | 生成器判定 |
| external | boolean | 条件 | 目标为外部/继承元素 | 生成器判定 |

## 4.10 扩展

| 属性名称 | 数据类型 | 是否必需 | 属性说明 | 来源 |
|---|---|---|---|---|
| extensions.extElements | array | 条件 | 扩展元素组 | ExtElements/ExtElement |
| extElements[].type | string | 是 | Field/Operation/FormRule | ExtElement/Type |
| extElements[].items | array | 是 | 被锁定元素 | Items/Item |
| items[].id | string | 是 | 元素 Id（字段/实体 PkId/操作/规则） | Item/Id |
| items[].props | array | 是 | 锁定属性 | Props/Prop |
| props[].id | string | 是 | 属性 Id | Prop/Id |
| props[].lockType | string | 条件 | lock/unlock | Prop/LockType |
| extensions.unmapped | array | 条件 | 未识别属性（本语料为空省略） | 生成器 |

---

# 第五部分：设计合理性检查

## 5.1 检查结论总表

| 检查项 | 结论 | 证据 |
|---|---|---|
| modeType 覆盖 | 通过 | 10/10 实际 modeType；8 种根文档 + 3 种模板角色（MobileBillFormModel 双重角色） |
| 功能分区合理性 | 通过 | 12 分区均有 XML 结构依据与计数；无按文件/按 modeType 硬切 |
| 业务对象层级正确性 | 通过 | 9 个主对象、25 个分录、0 子分录；字段 0 孤儿；页面/模板分离 |
| 控件与字段属性分离 | 通过 | 控件仅 bind 摘要；字段必录/长度/默认值只在实体字段 |
| 属性重复/信息丢失 | 通过（有边界） | 无重复展开；纯样式属性丢弃；unmapped=0；外部引用保留 false |
| 复杂嵌套表达 | 通过 | 控件 children 递归；模板独立页面；关系图跨分区 |
| 扩展性 | 通过 | 新增 modeType 只影响 classification/可选能力；新增属性入 props/unmapped |
| AI 检索与二开适用性 | 通过 | 稳定键路径、唯一 Id、关系可图遍历、插件可按类聚合 |

## 5.2 设计过程中发现并已调整的问题

| 问题 | 风险 | 调整 |
|---|---|---|
| 最初把 ListMeta/MobMeta/MobListMeta 当作控件子节点 | 控件树层级错误、模板控件重复 | 改为独立 page，宿主通过 pageTemplate 关联 |
| 模板 key 相同（两个 cardviewdesigner） | 页面 Id 冲突 | page id 采用 `view:key`，冲突再追加 Id |
| 统一用 FieldId→Key 解析 | 965 条控件绑定全部错位 | 实测区分 `fieldId→Id`、`listFieldKey→Key`、`fieldName→路径` |
| 操作 Key 截断导致 controlOperation 伪未解析 | 关系误报 | 先对实体全部 Operation 建 Key 索引，再做控件关系 |
| ExtElement Field 指向实体 PkId | 字段命名空间误判 | 建 PkId→实体 Id 映射，输出 entity + `scope=entity` |
| XML 布尔值以字符串输出 | 类型不一致 | true/false 统一 boolean；true-only 属性才输出 true |
| 复杂结构节点落入 unmapped（tips/dropdown/filter 等） | 信息丢失 | 增加专用解析并归一化；最终 unmapped=0 |
| ReportPlugin 与 ReportQueryPlugin 重复 | 插件重复计数 | 同类名去重，保留 container 来源 |
| 空能力/权限/操作/规则节点缺失 | AI 键路径不稳定 | 业务对象、分录、操作统一空容器 |

## 5.3 残余限制（明确已知）

1. **外部规则 1 条未解析**：`8b4t_cas_paybill_ext` 的 `FormRule:00305e8b000005ac` 是父级/继承规则，不在当前文件规则集内，保留 `resolved=false, external=true`。
2. **移动实体缺失**：付款申请单 MobMeta 指向 `2PKNIG6QGCCI`，语料未提供该实体文件；`pageEntity` 2 条、`controlEntity` 7 条未解析。这是语料边界，不是结构缺陷。
3. **基础资料实体未随包**：`fieldBaseData` 212 条全部指向语料外实体（如 `68bde9ca00000eac`）；`fieldCurrency` 25 条、`fieldOrg` 6 条跨实体未解析。
4. **平台/路径列**：列表列 22 条 `fseq`、`creator.number`、`applyorg.name` 等不对应实体字段；过滤 70 条路径键未解析，均保留原值。
5. **动态操作**：`submit_test` 1 条在实体操作集中不存在，可能由扩展动态注册；保留 false。
6. **modeType 范围**：知识库提到 22 种 ModelType，本语料实际仅出现 10 种；本设计只对实测 10 种做完整覆盖，其余按同一信封扩展，不凭名称虚构结构。
7. **裁剪**：`cas_payapplybill` 控件 1053→705、`8b4t_cas_paybill_ext` 控件 1730→730、操作 210→150；示例通过 stats 与 truncated 明示，完整抽取时取消上限。
8. **`8b4t_cas_otherpaybill` 未单独成文档**：与 `cas_payapplybill` 共用实体，属同模式变体；不影响 modeType/分区/层级结论。
9. **未做部署验证**：结构正确不等于可部署；示例只验证 XML→JSON 的结构保真与引用解析，不验证运行时行为。
10. **部分实体无 tableName**：9 个实体中 5 个有物理表名；无表名的为模板/虚拟/卡片类实体，属源数据事实，不做补造。

## 5.4 最终判断

该结构满足任务的核心目标：

- 全量覆盖实际出现的 10 种 modeType，并正确表达模板型 modeType 的非根角色；
- 按元数据功能划分为 12 个稳定分区，而不是按 XML 文件或 modeType 平铺；
- 业务对象、分录、字段、页面、控件、操作、插件、规则、权限、关系各有明确归属；
- 公共属性统一，类型专属属性隔离到 `props/ref/capabilities/permissions/extensions`；
- 树形层级全部有 `ParentId/Index` 或容器归属依据，没有虚构父子关系；
- 跨分区引用使用唯一 Id 与关系图，不重复复制属性；
- 新增 modeType、对象类型或属性时，无需推翻现有结构。

示例 JSON 与本文档共同构成 AI 元数据知识库和后续代码生成工具的数据基础。

---

# 第六部分：本地部署元数据（DeployMetadata）补充设计

> 本节于 2026-12-04 基于 `Metadata/loca/` 下 3 份真实 `.dym` 文件补充，
> 对应 `metadata local --file <path>` 的 JSON 输出。

## 6.1 语料与结构事实

| 事实 | 说明 |
|---|---|
| 根节点 | `DeployMetadata` |
| 部署头字段 | `Multilanguage / MasterId / BizappId / Id / Version / BOSVersion / BizunitId` |
| 设计清单 | `DesignMetas/DesignFormMeta`、`DesignMetas/DesignEntityMeta` |
| 设计头字段 | `Number / Id / ModelType / DevType / Isv / ParentId / MasterId / InheritPath / EntityId / Version / ModifyDate / ModifierId / BizappId / IsvSign` |
| 内嵌元数据 | 每个设计项的 `DataXml` 内嵌一份完整 `FormMetadata` 或 `EntityMetadata` |
| 配对关系 | 同一 `Number` 的表单设计与实体设计成对出现 |
| 扩展控件 | 扩展表单中部分控件的 `ParentId` 指向基础表单容器，当前文件内不存在该父节点 |

## 6.2 设计约定

1. 部署文档沿用统一信封的七分区，并新增 `deploy` 分区；部署文档自身的
   `businessObjects/pages/relations` 为空数组，避免复制内嵌内容。
2. 同 `Number` 的表单设计与实体设计配对，调用统一表单转换器生成**一份**
   合并文档（表单页面 + 实体层），挂在该表单设计项的 `document` 上。
3. 为避免同一内容重复存储，已配对的实体设计项 `document` 为空对象
   （`{}`）；未配对的设计项独立转换。
4. `meta.stats` 输出 `designs/forms/entities` 计数；`classification` 为
   `domain=deploy / role=deploy`，`hasEntityLayer`、`hasLayout` 按设计项统计。
5. `meta.sources` 记录部署文件路径、`rootTag=DeployMetadata`、`role=deploy`。

## 6.3 `deploy` 分区字段

| 字段 | 类型 | 必填 | 说明 | XML 来源 |
|---|---|---|---|---|
| deploy.multilanguage | string | 条件 | 多语言标识 | DeployMetadata/Multilanguage |
| deploy.masterId | string | 条件 | 主元数据 Id | DeployMetadata/MasterId |
| deploy.bizAppId | string | 条件 | 业务应用 Id | DeployMetadata/BizappId |
| deploy.id | string | 是 | 部署元数据 Id | DeployMetadata/Id |
| deploy.version | string | 条件 | 部署版本 | DeployMetadata/Version |
| deploy.bosVersion | string | 条件 | BOS 版本 | DeployMetadata/BOSVersion |
| deploy.bizunitId | string | 条件 | 业务单元 Id | DeployMetadata/BizunitId |
| deploy.designs | array | 是 | 设计项清单（按原顺序） | DesignMetas/* |
| designs[].role | string | 是 | `form` / `entity` | 标签名 |
| designs[].kind | string | 是 | `DesignFormMeta` / `DesignEntityMeta` | 标签名 |
| designs[].design | object | 是 | 设计头字段（见 6.1） | 设计节点直属子元素 |
| designs[].document | object | 是 | 统一文档；已配对实体设计为空对象 | DataXml |

部署文档的 `identity` 记录 `key`（首个设计 `Number`）与部署头标识；
`docId` 取首个设计 `Number`，缺省回退部署 `Id`。

## 6.4 控件孤儿（orphanControls）

扩展部署包只包含新增/修改控件，其 `ParentId` 可能指向基础表单中的容器。
这些控件无法挂入当前控件树，且不得虚构父节点，因此保留在所属页面：

| 字段 | 说明 |
|---|---|
| `pages[].orphanControls[]` | 未能挂入控件树的控件 |
| `id` / `key` / `name` | 控件标识与名称（来自控件本身） |
| `parentId` | XML 中的原始 `ParentId` |
| `xmlAttributes` | 控件节点全部 XML 属性（如 `action`、`oid`），避免信息丢失 |

## 6.5 示例（`8b4t_bei_intelpay_ext.dym` 实测摘录）

```json
{
  "docId": "8b4t_bei_intelpay_ext",
  "meta": {
    "sources": [{"path": ".../8b4t_bei_intelpay_ext.dym", "rootTag": "DeployMetadata", "role": "deploy"}],
    "schemaVersion": "1.0.0",
    "truncated": false,
    "stats": {"designs": 2, "forms": 1, "entities": 1},
    "views": []
  },
  "identity": {"key": "8b4t_bei_intelpay_ext", "id": "2W+Q5A/WIBPK", "version": "1795580697608", "language": "..."},
  "classification": {"domain": "deploy", "role": "deploy", "views": [], "hasEntityLayer": true, "hasLayout": true},
  "businessObjects": [],
  "pages": [],
  "relations": [],
  "extensions": {"extElements": []},
  "deploy": {
    "id": "2W+Q5A/WIBPK",
    "version": "1795580697608",
    "bosVersion": "1.0",
    "designs": [
      {"role": "form", "kind": "DesignFormMeta", "number": "8b4t_bei_intelpay_ext", "design": {"...": "..."}, "document": {"pages": ["..."], "businessObjects": ["..."]}},
      {"role": "entity", "kind": "DesignEntityMeta", "number": "8b4t_bei_intelpay_ext", "design": {"...": "..."}, "document": {}}
    ]
  }
}
```

## 6.6 残余限制

1. 3 份语料均为「表单设计在前、实体设计在后」，未覆盖实体设计在前的顺序；
   当前实现下配对结果挂在表单设计项，与顺序无关，但未用实体在前的样本实测。
2. 部署文档不表达设计项之间的版本/依赖关系（XML 未提供）。
3. `DataXml` 内嵌元数据按普通表单/实体规则转换，未验证部署后运行时行为。
