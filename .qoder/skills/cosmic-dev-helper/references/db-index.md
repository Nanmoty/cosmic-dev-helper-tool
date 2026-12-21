# 金蝶云苍穹数据库索引查询知识库

> 与 cosmic.exe 配合使用：部分模板通过字符串拼接表名（AI-Tool 接口由执行层校验收表名）；
> 用 `cosmic.exe sql query` 执行时，`/*dialect*/` 前缀保留与否均可，但需自行完成
> 表名校验与大小写处理（Oracle/达梦大写、PostgreSQL 小写），且 SQL 中不得残留 `?`。

> 用途：供 AI 根据用户自然语言描述，识别数据库类型、表名及 Schema，匹配对应数据库索引 SQL，并构建金蝶云苍穹自定义 SQL 请求参数。
>
> SQL 来源：用户提供的 Java 源码中的 `getTableIndexSql()`、`getDMTableIndexSql()`、`getOracleTableIndexSQL()`、`getLikePgIndexSQL()` 方法。
>
> 重要原则：本知识库以现有源码为准。不得将未在源码中实现的能力描述为已支持能力，也不得擅自修改原始 SQL 的查询字段和查询条件。

---

## 1. 请求参数规范

### 1.1 请求格式

```json
{
  "type": "custom",
  "dbRoute": "",
  "sql": ""
}
```

| 字段 | 类型 | 规则 |
|---|---|---|
| `type` | String | 固定为 `custom` |
| `dbRoute` | String | 由调用方提供，AI 必须原样填充 |
| `sql` | String | 根据数据库类型和索引查询需求匹配 SQL 模板 |

### 1.2 dbRoute 规则

- `dbRoute` 由调用方提供。
- AI 不负责查询、计算或推断 `dbRoute`。
- 不得使用 `dbType`、数据库名称、Schema 或表名替代 `dbRoute`。
- 不得修改调用方提供的 `dbRoute`。
- 如果调用方没有提供 `dbRoute`，不得伪造值；应要求调用方补充。

### 1.3 SQL 参数与标识符规则

当前索引 SQL 并非全部使用 `?` 占位符：

- Oracle、达梦：源码通过字符串拼接表名。
- PostgreSQL：源码通过字符串拼接表名。
- MySQL：源码将表名拼接到 `SHOW INDEX FROM` 命令。
- SQL Server：源码将表名拼接到 `sp_helpindex` 命令。

表名属于 SQL 标识符，不能简单视为普通值参数。执行层必须对动态表名进行合法标识符校验和必要的引用处理，防止 SQL 注入。不得将未经校验的用户输入直接拼接到 SQL。

---

## 2. 数据库类型与 dbType 映射

以下映射根据现有 Java 源码整理，表示当前代码采用的 SQL 方言分组，不等同于所有苍穹版本的官方数据库类型定义。

| dbType | SQL 方言/实现分类 | 索引查询 |
|---|---|---|
| `0` | Oracle | 支持 |
| `1` | PostgreSQL | 支持 |
| `2` | MySQL | 支持 |
| `3` | 达梦 DM | 支持 |
| `6` | SQL Server | 支持 |
| `14` | PostgreSQL | 支持 |
| `15` | PostgreSQL | 支持 |
| `16` | Oracle | 支持 |
| `17` | MySQL | 支持 |
| `18` | PostgreSQL 索引 SQL | 支持 |
| `19` | MySQL | **未实现** |
| `20` | Oracle 风格 SQL | 支持 |
| `21` | Oracle | 支持 |
| `22` | MySQL | 支持 |
| `24` | MySQL | 支持 |
| `25` | PostgreSQL | 支持 |

### 2.1 自然语言数据库名称识别

| 用户描述 | 识别的数据库类型 |
|---|---|
| PGSQL、PostgreSQL、Postgres | PostgreSQL |
| Oracle、Oracle 数据库 | Oracle |
| MySQL、MySQL 数据库 | MySQL |
| 达梦、DM、DM 数据库 | 达梦 DM |
| SQL Server、MSSQL | SQL Server |

数据库类型对应多个 `dbType` 时，必须优先使用调用方提供的具体 `dbType` 或明确的映射配置。仅知道数据库名称而无法确定具体编号，且不同编号可能对应不同 SQL 实现时，不得随意选择编号。

---

## 3. 索引 SQL 模板

### 3.1 Oracle

**适用 dbType：`0`、`16`、`20`、`21`**

```sql
/*dialect*/
select
    a.TABLE_NAME,
    a.UNIQUENESS,
    a.index_name,
    b.COLUMN_NAME,
    b.COLUMN_POSITION,
    b.COLUMN_LENGTH,
    b.DESCEND,
    a.index_type,
    a.TABLE_TYPE,
    a.table_owner,
    a.last_analyzed
from
    user_indexes a,
    user_ind_columns b
where
    a.table_name = b.table_name
    and a.index_name = b.index_name
    and a.table_name = '表名'
order by
    a.uniqueness desc
```

表名处理规则：

```java
tableName.toUpperCase()
```

源码逻辑：

```java
String where = "where a.table_name=b.table_name and a.index_name = b.index_name and a.table_name = '" 
        + tableName.toUpperCase() + "' order by a.uniqueness desc";
```

查询对象：

- `USER_INDEXES`：当前用户索引信息。
- `USER_IND_COLUMNS`：当前用户索引字段信息。

主要返回字段：

| 字段 | 含义 |
|---|---|
| `TABLE_NAME` | 表名 |
| `UNIQUENESS` | 索引唯一性 |
| `INDEX_NAME` | 索引名称 |
| `COLUMN_NAME` | 索引字段名称 |
| `COLUMN_POSITION` | 字段在索引中的顺序 |
| `COLUMN_LENGTH` | 索引字段长度 |
| `DESCEND` | 字段排序方向 |
| `INDEX_TYPE` | 索引类型 |
| `TABLE_TYPE` | 表类型 |
| `TABLE_OWNER` | 表所属用户 |
| `LAST_ANALYZED` | 最近分析时间 |

注意：当前 SQL 使用当前用户视图，没有显式 Schema/Owner 过滤条件。

### 3.2 PostgreSQL

**适用 dbType：`1`、`14`、`15`、`18`、`25`**

```sql
/*dialect*/
select *
from pg_indexes
where tablename = '表名'
```

表名处理规则：

```java
tableName.toLowerCase()
```

源码逻辑：

```java
String where = "where tablename= '" + table.toLowerCase() + "'";
```

查询对象：`pg_indexes`。

常见返回字段：

| 字段 | 含义 |
|---|---|
| `schemaname` | Schema 名称 |
| `tablename` | 表名 |
| `indexname` | 索引名称 |
| `tablespace` | 表空间 |
| `indexdef` | 索引定义 |

**Schema 限制：** 当前源码只使用 `tablename` 过滤，没有使用 `schemaname` 条件。不同 Schema 下存在同名表时，可能返回多组索引。用户明确指定 Schema 时，必须识别并保留该信息，但不能将 Schema 拼接到表名中，也不能声称原始 SQL 已实现 Schema 精确过滤。

### 3.3 MySQL

**适用 dbType：`2`、`17`、`22`、`24`**

```sql
/*dialect*/
show index from 表名
```

表名处理规则：保持原样。

源码逻辑：

```java
sql = "/*dialect*/show index from " + tableName;
```

查询命令：`SHOW INDEX`。

常见返回字段：

| 字段 | 含义 |
|---|---|
| `Table` | 表名 |
| `Non_unique` | 是否非唯一索引 |
| `Key_name` | 索引名称 |
| `Seq_in_index` | 索引字段顺序 |
| `Column_name` | 索引字段名称 |
| `Collation` | 字段排序方式 |
| `Cardinality` | 索引基数 |
| `Sub_part` | 索引字段前缀长度 |
| `Index_type` | 索引类型 |
| `Comment` | 索引注释 |

注意：

- 当前源码没有显式指定 Schema。
- 查询范围依赖数据库当前连接上下文。
- 如果用户指定数据库名称或 Schema，应确认连接上下文是否已切换到对应数据库。
- 不得擅自改变原始 SQL 并将其描述为源码已有能力。

### 3.4 达梦 DM

**适用 dbType：`3`**

```sql
/*dialect*/
select
    a.TABLE_NAME,
    a.UNIQUENESS,
    a.index_name,
    b.COLUMN_NAME,
    b.COLUMN_POSITION,
    b.COLUMN_LENGTH,
    b.DESCEND,
    a.index_type,
    a.TABLE_TYPE,
    a.table_owner,
    a.last_analyzed
from
    user_indexes a,
    user_ind_columns b
where
    a.table_name = b.table_name
    and a.index_name = b.index_name
    and a.table_name = '表名'
order by
    a.uniqueness desc
```

表名处理规则：

```java
tableName.toUpperCase()
```

查询对象：

- `USER_INDEXES`
- `USER_IND_COLUMNS`

当前达梦 SQL 与 Oracle 索引 SQL 基本一致。

### 3.5 SQL Server

**适用 dbType：`6`**

```sql
/*dialect*/
exec sp_helpindex 表名
```

表名处理规则：保持原样。

源码逻辑：

```java
sql = "/*dialect*/exec sp_helpindex " + tableName;
```

调用 SQL Server 系统存储过程 `sp_helpindex` 查询指定表的索引。

常见返回信息：

| 字段 | 含义 |
|---|---|
| `index_name` | 索引名称 |
| `index_description` | 索引描述 |
| `index_keys` | 索引字段 |

注意：表名由执行层按合法 SQL 标识符规则校验和处理。

---

## 4. dbType 与索引 SQL 模板映射

| dbType | SQL 模板 |
|---|---|
| `0` | OracleTableIndex |
| `1` | PostgreSQLTableIndex |
| `2` | MySQLTableIndex |
| `3` | DMTableIndex |
| `6` | SQLServerTableIndex |
| `14` | PostgreSQLTableIndex |
| `15` | PostgreSQLTableIndex |
| `16` | OracleTableIndex |
| `17` | MySQLTableIndex |
| `18` | PostgreSQLTableIndex |
| `19` | **不支持，源码未实现** |
| `20` | OracleTableIndex |
| `21` | OracleTableIndex |
| `22` | MySQLTableIndex |
| `24` | MySQLTableIndex |
| `25` | PostgreSQLTableIndex |

---

## 5. 自然语言需求识别规则

AI 应支持用户通过自然语言提出索引查询需求，不要求用户提供固定格式的技术参数。

### 5.1 数据库类型识别

| 用户表达 | 识别类型 |
|---|---|
| 系统是 PGSQL | PostgreSQL |
| 使用 PostgreSQL | PostgreSQL |
| 当前数据库是 Oracle | Oracle |
| 使用 MySQL 数据库 | MySQL |
| 使用达梦数据库 | 达梦 DM |
| 系统是 SQL Server | SQL Server |

如果调用上下文没有数据库类型，且用户也没有说明，必须要求补充，不能默认选择某种数据库。

### 5.2 查询操作识别

以下表达均表示索引查询：

- 查询表索引
- 查看表索引
- 查询索引信息
- 查看索引定义
- 查询索引字段
- 查看唯一索引
- 查询普通索引
- 获取表的索引信息

### 5.3 表名识别

例如用户输入：

```text
查询 t_meta_entitydesign 表索引
```

识别结果：

- `tableName`：`t_meta_entitydesign`
- `operation`：`tableIndex`

表名必须完整保留，仅按对应 SQL 模板要求处理大小写。

### 5.4 Schema 和数据库名称识别

用户可能描述：

```text
查询 public 下的 user_info 表索引
```

```text
查询 sys.meta 元数据库下的 t_meta_entitydesign 表索引
```

AI 必须区分数据库名称、Schema 名称和表名称。不能仅根据 `.` 自行判断名称层级。

对于 PostgreSQL，数据库与 Schema 是不同层级。如果用户的表达无法明确判断 `sys.meta` 是一个 Schema 名称，还是数据库名称与 Schema 名称的组合，应要求澄清。

### 5.5 Schema 支持情况

| 数据库 | 当前索引 SQL 是否包含 Schema 精确过滤 |
|---|---|
| Oracle | 否，使用 USER 视图 |
| PostgreSQL | 否 |
| MySQL | 未显式指定 |
| 达梦 DM | 否，使用 USER 视图 |
| SQL Server | 由存储过程及连接上下文决定 |

用户指定 Schema，但当前模板不支持 Schema 精确过滤时，必须说明限制。不得擅自修改原始 SQL 并将其描述为源码已有能力。

---

## 6. 请求生成规则

### 6.1 单个索引查询

用户只要求查询索引时，生成一个请求：

```json
{
  "type": "custom",
  "dbRoute": "调用方提供的dbRoute",
  "sql": "匹配后的索引SQL"
}
```

### 6.2 请求字段约束

- `type` 固定为 `custom`。
- `dbRoute` 必须来自调用方，并原样填充。
- `sql` 必须匹配本知识库中的对应数据库模板。
- 不允许增加未经接口定义的字段。
- 不允许将 `dbType` 写入请求 JSON。
- 不允许将 Schema 或表名写入 `dbRoute`。

### 6.3 多个查询请求

如果用户同时要求查询表结构和索引，应分别读取表结构知识库和本索引知识库，分别生成两个独立请求。不得将两条 SQL 合并为一条 SQL。

### 6.4 表名安全约束

当前源码中的索引 SQL 使用字符串拼接表名。执行层必须对用户输入的表名进行合法标识符校验和必要的引用处理。

不得将未经校验的用户输入直接拼接到 SQL。不得将用户输入解释为额外 SQL 语句或条件。

---

## 7. 自然语言查询示例

### 示例一：PostgreSQL 查询索引

用户：

```text
系统是 PGSQL，查询 t_meta_entitydesign 表索引。
```

识别结果：

| 项目 | 值 |
|---|---|
| 数据库类型 | PostgreSQL |
| 查询类型 | 索引 |
| 表名 | `t_meta_entitydesign` |
| 表名处理 | 小写 |
| dbRoute | 调用方提供 |

生成请求：

```json
{
  "type": "custom",
  "dbRoute": "${调用方提供的dbRoute}",
  "sql": "/*dialect*/select * from pg_indexes where tablename = 't_meta_entitydesign'"
}
```

注意：这是源码原始 SQL，不包含 Schema 过滤条件。

### 示例二：Oracle 查询索引

用户：

```text
系统是 Oracle，查询 T_BD_MATERIAL 表索引。
```

识别结果：

- 数据库类型：Oracle
- 查询类型：索引
- 表名：`T_BD_MATERIAL`
- 表名处理：大写
- SQL 模板：OracleTableIndex

生成请求时，使用 Oracle 索引 SQL 模板，并将调用方提供的 `dbRoute` 原样填充。

### 示例三：MySQL 查询索引

用户：

```text
系统使用 MySQL，查询 user_info 表索引。
```

识别结果：

- 数据库类型：MySQL
- 查询类型：索引
- 表名：`user_info`
- 表名处理：原样
- SQL 模板：MySQLTableIndex

SQL：

```sql
/*dialect*/
show index from user_info
```

### 示例四：达梦查询索引

用户：

```text
使用达梦数据库，查询 T_BD_MATERIAL 表索引。
```

识别结果：

- 数据库类型：达梦 DM
- 查询类型：索引
- 表名：`T_BD_MATERIAL`
- 表名处理：大写
- SQL 模板：DMTableIndex

### 示例五：PostgreSQL 指定 Schema 查询索引

用户：

```text
系统是 PGSQL，查询 public 下的 user_info 表索引。
```

AI 必须识别：

- 数据库类型：PostgreSQL
- Schema：`public`
- 表名：`user_info`
- 查询类型：索引

但当前 PostgreSQL SQL 模板没有 Schema 过滤条件。必须明确说明该限制，不得声称已精确限定 `public` Schema。

### 示例六：同时查询表结构和索引

用户：

```text
系统是 PGSQL，查询 t_meta_entitydesign 表结构和索引。
```

AI 应分别读取：

1. 《金蝶云苍穹数据库表结构查询知识库》
2. 《金蝶云苍穹数据库索引查询知识库》

并分别构建表结构请求和索引请求。两个请求使用同一个调用方 `dbRoute`。

---

## 8. 异常处理规则

| 场景 | 处理要求 |
|---|---|
| 未提供数据库类型 | 要求补充数据库类型 |
| 无法确定具体 dbType | 要求补充 dbType 或明确映射配置 |
| 未提供表名 | 要求补充表名 |
| 无法区分数据库名称和 Schema | 要求澄清 |
| 指定 Schema 但 SQL 不支持过滤 | 明确说明限制 |
| 未提供 dbRoute | 要求调用方提供 |
| dbType 为 19 | 明确说明当前源码未实现索引查询 |
| SQL 模板不存在 | 明确说明不支持，不得自行编造 SQL |

---

## 9. SQL 安全约束

1. 当前索引 SQL 模板通过动态表名构建查询，必须进行标识符合法性校验。
2. 不允许将未经校验的用户输入直接拼接到 SQL。
3. Schema、表名属于 SQL 标识符，不能简单当作普通值参数处理。
4. 如果执行层需要动态拼接标识符，必须进行合法标识符校验和必要的引用处理。
5. 不允许将用户输入解释为额外 SQL 片段。
6. 不允许生成与索引查询无关的写入、更新或删除语句。
7. 不得擅自修改原始 SQL 的字段和查询条件。

---

## 10. AI 执行优先级

AI 生成索引查询请求时，按照以下优先级处理：

1. **调用方提供的 dbRoute**：确定请求路由，原样透传。
2. **调用方提供的 dbType 或数据库类型映射配置**：确定 SQL 方言。
3. **用户自然语言**：识别查询操作、Schema 和表名。
4. **本知识库 SQL 模板**：选择对应 SQL。
5. **本知识库参数规则**：处理表名大小写、标识符安全及请求结构。

当信息不足以唯一确定 SQL 模板或查询对象时，应先要求补充信息，不得猜测。

**最终原则：调用方负责提供数据库路由和数据库类型上下文，用户负责表达查询目标，AI 根据本知识库匹配索引 SQL 并构建请求 JSON。**
