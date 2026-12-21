# 金蝶云苍穹数据库表结构查询知识库

> 与 cosmic.exe 配合使用：本知识库模板使用 `?` 占位符（面向 AI-Tool 接口，由执行层
> 绑定参数）；而 `cosmic.exe sql query` 仅接受内联字面量并拒绝 `?`
> （`SQL_PLACEHOLDER_NOT_SUPPORTED`），执行前需将占位符替换为经校验的字面量。

> 用途：供 AI 根据用户自然语言描述，识别数据库类型、表名及 Schema，匹配对应数据库表结构 SQL，并构建金蝶云苍穹自定义 SQL 请求参数。
>
> SQL 来源：用户提供的 Java 源码中的 `tableDefinitionSql(...)` 方法。
>
> 重要原则：本知识库以现有源码为准。不得将未在源码中实现的能力描述为已支持能力，也不得擅自修改原始 SQL 的查询字段、条件或排序规则。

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
| `sql` | String | 根据数据库类型和表结构查询需求匹配 SQL 模板 |

### 1.2 dbRoute 规则

- `dbRoute` 由调用方提供。
- AI 不负责查询、计算或推断 `dbRoute`。
- 不得使用 `dbType`、数据库名称、Schema 或表名替代 `dbRoute`。
- 不得修改调用方提供的 `dbRoute`。
- 如果调用方没有提供 `dbRoute`，不得伪造值；应要求调用方补充。

### 1.3 SQL 参数规则

部分表结构 SQL 使用 `?` 占位符，原 Java 方法通过 `paramList` 传递绑定参数。但当前请求结构仅定义 `type`、`dbRoute`、`sql` 三个字段。

因此：

1. 必须保留 SQL 模板中的 `?` 占位符。
2. 不得擅自增加 `params`、`paramList` 等 JSON 字段。
3. 不得在未确认执行接口参数绑定机制前，将用户输入直接拼接进 SQL。
4. 参数绑定由调用方或后续 SQL 执行层负责。
5. 如果执行接口不支持独立参数绑定，应先确认接口规范及安全的标识符处理方式。

---

## 2. 数据库类型与 dbType 映射

以下映射根据现有 Java 源码整理，表示当前代码采用的 SQL 方言分组，不等同于所有苍穹版本的官方数据库类型定义。

| dbType | SQL 方言/实现分类 | 表结构查询 |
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
| `18` | 特殊 Oracle 风格 SQL | 支持 |
| `19` | MySQL | 支持 |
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

## 3. 表结构 SQL 模板

### 3.1 Oracle

**适用 dbType：`0`、`16`、`21`**

```sql
/*dialect*/
select
    t.TABLE_NAME,
    t.COLUMN_NAME,
    t.DATA_TYPE,
    t.DATA_LENGTH,
    t.DATA_PRECISION,
    t.NULLABLE,
    t.CHARACTER_SET_NAME,
    t.COLUMN_ID,
    c.COMMENTS
from
    user_tab_columns t,
    user_col_comments c
where
    t.table_name = c.table_name
    and t.column_name = c.column_name
    and t.table_name = ?
order by
    t.COLUMN_ID
```

参数：

| 位置 | 参数值 | 处理规则 |
|---|---|---|
| 1 | `tableName` | 转换为大写 |

源码参数处理：

```java
paramList.add(tableName.toUpperCase());
```

说明：

- `USER_TAB_COLUMNS` 提供当前用户可访问的表字段信息。
- `USER_COL_COMMENTS` 提供字段注释。
- 通过表名和字段名关联。
- 按 `COLUMN_ID` 升序排列。
- 当前 SQL 使用当前用户视图，没有显式 Schema 过滤条件。

### 3.2 PostgreSQL

**适用 dbType：`1`、`14`、`15`、`25`**

```sql
/*dialect*/
SELECT
    a.attnum,
    a.attname AS field,
    t.typname AS type,
    a.attlen AS length,
    a.atttypmod AS lengthvar,
    a.attnotnull AS notnull,
    b.description AS comment
FROM
    pg_class c,
    pg_attribute a
    LEFT OUTER JOIN pg_description b
        ON a.attrelid = b.objoid
        AND a.attnum = b.objsubid,
    pg_type t
WHERE
    c.relname = ?
    AND a.attnum > 0
    AND a.attrelid = c.oid
    AND a.atttypid = t.oid
ORDER BY
    a.attnum
```

参数：

| 位置 | 参数值 | 处理规则 |
|---|---|---|
| 1 | `tableName` | 转换为小写 |

源码参数处理：

```java
paramList.add(tableName.toLowerCase());
```

字段说明：

| 字段 | 含义 |
|---|---|
| `attnum` | 字段序号 |
| `field` | 字段名称 |
| `type` | 字段类型名称 |
| `length` | 字段长度信息 |
| `lengthvar` | 字段类型修饰信息 |
| `notnull` | 是否非空 |
| `comment` | 字段注释 |

**Schema 限制：** 当前源码只使用 `c.relname = ?` 过滤表名，没有使用 Schema 条件。不同 Schema 下存在同名表时，可能产生匹配歧义。用户明确指定 Schema 时，必须识别并保留该信息，但不能将 Schema 拼接进表名参数，也不能声称原始 SQL 已实现 Schema 精确过滤。

### 3.3 MySQL

**适用 dbType：`2`、`17`、`19`、`22`、`24`**

```sql
/*dialect*/
SELECT
    TABLE_NAME,
    COLUMN_NAME,
    COLUMN_TYPE,
    IS_NULLABLE,
    COLUMN_KEY,
    COLUMN_DEFAULT,
    NUMERIC_PRECISION,
    NUMERIC_SCALE,
    CHARACTER_SET_NAME,
    COLLATION_NAME,
    COLUMN_COMMENT,
    TABLE_SCHEMA
FROM
    information_schema.COLUMNS
WHERE
    TABLE_SCHEMA = ?
    AND TABLE_NAME = ?
```

参数：

| 位置 | 参数值 | 处理规则 |
|---|---|---|
| 1 | `dbInstance` | 原样传入 |
| 2 | `tableName` | 原样传入 |

源码参数处理：

```java
paramList.add(dbInstance);
paramList.add(tableName);
```

字段说明：

| 字段 | 含义 |
|---|---|
| `TABLE_SCHEMA` | 数据库名称 |
| `TABLE_NAME` | 表名 |
| `COLUMN_NAME` | 字段名称 |
| `COLUMN_TYPE` | 完整字段类型 |
| `IS_NULLABLE` | 是否允许为空 |
| `COLUMN_KEY` | 字段键/索引属性 |
| `COLUMN_DEFAULT` | 默认值 |
| `NUMERIC_PRECISION` | 数值精度 |
| `NUMERIC_SCALE` | 数值小数位数 |
| `COLUMN_COMMENT` | 字段注释 |

注意：MySQL 查询必须提供数据库实例（Schema）和表名两个参数。不得只使用表名代替 `dbInstance`。

### 3.4 达梦 DM

**适用 dbType：`3`**

```sql
/*dialect*/
select
    t.TABLE_NAME,
    t.COLUMN_NAME,
    t.DATA_TYPE,
    t.DATA_LENGTH,
    t.DATA_PRECISION,
    t.NULLABLE,
    t.CHARACTER_SET_NAME,
    t.COLUMN_ID,
    c.COMMENTS
from
    user_tab_columns t,
    user_col_comments c
where
    t.table_name = c.table_name
    and t.column_name = c.column_name
    and t.table_name = ?
order by
    t.COLUMN_ID
```

参数：

| 位置 | 参数值 | 处理规则 |
|---|---|---|
| 1 | `tableName` | 转换为大写 |

源码参数处理：

```java
paramList.add(tableName.toUpperCase());
```

说明：当前达梦 SQL 与 Oracle 的表结构 SQL 基本一致，使用 `USER_TAB_COLUMNS` 和 `USER_COL_COMMENTS` 查询字段及注释。

### 3.5 SQL Server

**适用 dbType：`6`**

```sql
/*dialect*/
SELECT
    TABLE_NAME,
    COLUMN_NAME,
    TABLE_CATALOG,
    TABLE_SCHEMA,
    ORDINAL_POSITION,
    COLUMN_DEFAULT,
    IS_NULLABLE,
    DATA_TYPE,
    CHARACTER_MAXIMUM_LENGTH,
    CHARACTER_OCTET_LENGTH,
    NUMERIC_PRECISION,
    NUMERIC_PRECISION_RADIX,
    NUMERIC_SCALE,
    DATETIME_PRECISION,
    CHARACTER_SET_CATALOG,
    CHARACTER_SET_SCHEMA,
    CHARACTER_SET_NAME,
    COLLATION_CATALOG,
    COLLATION_SCHEMA,
    COLLATION_NAME,
    DOMAIN_CATALOG,
    DOMAIN_SCHEMA,
    DOMAIN_NAME
FROM
    INFORMATION_SCHEMA.COLUMNS
WHERE
    table_name = ?
```

参数：

| 位置 | 参数值 | 处理规则 |
|---|---|---|
| 1 | `tableName` | 原样传入 |

源码参数处理：

```java
paramList.add(tableName);
```

注意：当前源码只按 `table_name` 过滤，没有增加 `TABLE_SCHEMA` 条件。用户指定 Schema 时，不得将 `schema.table` 直接作为表名参数，也不得声称当前 SQL 支持 Schema 精确过滤。

### 3.6 dbType 18

**适用 dbType：`18`**

```sql
/*dialect*/
SELECT
    T.COLUMN_NAME,
    T.DATA_TYPE,
    T.DATA_LENGTH_OCTET,
    DATA_PRECISION,
    NULLABLE,
    C.COMMENTS
FROM
    USER_TAB_COLUMNS T
    INNER JOIN USER_COL_COMMENTS C
        ON T.TABLE_NAME = C.TABLE_NAME
        AND T.COLUMN_NAME = C.COLUMN_NAME
WHERE
    T.TABLE_NAME = ?
```

参数：

| 位置 | 参数值 | 处理规则 |
|---|---|---|
| 1 | `tableName` | 转换为大写 |

源码参数处理：

```java
paramList.add(tableName.toUpperCase());
```

注意：dbType 18 使用独立 SQL 模板，不能直接用 dbType 0 的模板替代。两者查询字段不同。

### 3.7 dbType 20

**适用 dbType：`20`**

```sql
/*dialect*/
select
    t.TABLE_NAME,
    t.COLUMN_NAME,
    t.DATA_TYPE,
    t.DATA_LENGTH,
    t.DATA_PRECISION,
    t.NULLABLE,
    t.COLUMN_ID,
    c.COMMENTS
from
    user_tab_columns t,
    user_col_comments c
where
    t.table_name = c.table_name
    and t.column_name = c.column_name
    and t.table_name = ?
order by
    t.COLUMN_ID
```

参数：

| 位置 | 参数值 | 处理规则 |
|---|---|---|
| 1 | `tableName` | 转换为大写 |

源码参数处理：

```java
paramList.add(tableName.toUpperCase());
```

注意：dbType 20 与 Oracle 表结构 SQL 相似，但不包含 `CHARACTER_SET_NAME` 字段。

---

## 4. dbType 与表结构 SQL 模板映射

| dbType | SQL 模板 |
|---|---|
| `0` | OracleTableStructure |
| `1` | PostgreSQLTableStructure |
| `2` | MySQLTableStructure |
| `3` | DMTableStructure |
| `6` | SQLServerTableStructure |
| `14` | PostgreSQLTableStructure |
| `15` | PostgreSQLTableStructure |
| `16` | OracleTableStructure |
| `17` | MySQLTableStructure |
| `18` | DBType18TableStructure |
| `19` | MySQLTableStructure |
| `20` | DBType20TableStructure |
| `21` | OracleTableStructure |
| `22` | MySQLTableStructure |
| `24` | MySQLTableStructure |
| `25` | PostgreSQLTableStructure |

---

## 5. 自然语言需求识别规则

AI 应支持用户通过自然语言提出表结构查询需求，不要求用户提供固定格式的技术参数。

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

以下表达均表示表结构查询：

- 查询表结构
- 查看表结构
- 查询表字段
- 查看字段信息
- 查询字段类型
- 查看字段定义
- 查询字段注释
- 获取表的列信息

### 5.3 表名识别

例如用户输入：

```text
查询 t_meta_entitydesign 表结构
```

识别结果：

- `tableName`：`t_meta_entitydesign`
- `operation`：`tableStructure`

表名必须完整保留。仅按对应 SQL 模板要求处理大小写，不得擅自增加或删除前缀。

### 5.4 Schema 和数据库名称识别

用户可能描述：

```text
查询 public 下的 user_info 表结构
```

```text
查询 sys.meta 元数据库下的 t_meta_entitydesign 表结构
```

AI 必须区分数据库名称、Schema 名称和表名称。不能仅根据 `.` 自行判断名称层级。

对于 PostgreSQL，数据库与 Schema 是不同层级。若用户的表达无法明确判断 `sys.meta` 是一个 Schema 名称，还是数据库名称与 Schema 名称的组合，应要求澄清。

### 5.5 Schema 支持情况

| 数据库 | 当前 SQL 是否包含 Schema 精确过滤 |
|---|---|
| Oracle | 否，使用 USER 视图 |
| PostgreSQL | 否 |
| MySQL | 是，通过 TABLE_SCHEMA |
| 达梦 DM | 否，使用 USER 视图 |
| SQL Server | 否 |
| dbType 18 | 否 |
| dbType 20 | 否 |

用户指定 Schema，但当前模板不支持 Schema 精确过滤时，必须说明限制。不得擅自修改原始 SQL 并将其描述为源码已有能力。

---

## 6. 请求生成规则

### 6.1 单个表结构查询

用户只要求查询一个表的结构时，生成一个请求：

```json
{
  "type": "custom",
  "dbRoute": "调用方提供的dbRoute",
  "sql": "匹配后的表结构SQL"
}
```

### 6.2 请求字段约束

- `type` 固定为 `custom`。
- `dbRoute` 必须来自调用方，并原样填充。
- `sql` 必须匹配本知识库中的对应数据库模板。
- 不允许增加未经接口定义的字段。
- 不允许将 `dbType` 写入请求 JSON。
- 不允许将 Schema 或表名写入 `dbRoute`。

### 6.3 参数绑定约束

SQL 中存在 `?` 时必须保留。参数由调用方或 SQL 执行层绑定。不得擅自增加 JSON 参数字段，也不得直接拼接未经校验的用户输入。

---

## 7. 示例

### 示例一：PostgreSQL 查询表结构

用户：

```text
系统是 PGSQL，查询 t_meta_entitydesign 表结构。
```

识别结果：

| 项目 | 值 |
|---|---|
| 数据库类型 | PostgreSQL |
| 查询类型 | 表结构 |
| 表名 | `t_meta_entitydesign` |
| 表名处理 | 小写 |
| dbRoute | 调用方提供 |

生成请求：

```json
{
  "type": "custom",
  "dbRoute": "${调用方提供的dbRoute}",
  "sql": "/*dialect*/SELECT a.attnum,a.attname AS field,t.typname AS type,a.attlen AS length,a.atttypmod AS lengthvar,a.attnotnull AS notnull,b.description AS comment FROM pg_class c,pg_attribute a LEFT OUTER JOIN pg_description b ON a.attrelid=b.objoid AND a.attnum=b.objsubid,pg_type t WHERE c.relname=? AND a.attnum>0 AND a.attrelid=c.oid AND a.atttypid=t.oid ORDER BY a.attnum"
}
```

注意：`?` 需要由执行层绑定实际表名。

### 示例二：MySQL 查询指定数据库下的表结构

用户：

```text
系统使用 MySQL，查询 test_db 数据库下的 user_info 表结构。
```

识别结果：

| 项目 | 值 |
|---|---|
| 数据库类型 | MySQL |
| 数据库名称 | `test_db` |
| 表名 | `user_info` |
| 查询类型 | 表结构 |

SQL 使用 MySQL 模板，参数顺序为：

1. `test_db`
2. `user_info`

当前请求结构没有参数绑定字段，因此必须由执行层完成参数绑定。

### 示例三：Oracle 查询表结构

用户：

```text
系统使用 Oracle，查询 T_BD_MATERIAL 表结构。
```

识别结果：

- 数据库类型：Oracle
- 查询类型：表结构
- 表名：`T_BD_MATERIAL`
- 表名处理：大写
- SQL 模板：OracleTableStructure

### 示例四：用户指定 PostgreSQL Schema

用户：

```text
系统是 PGSQL，查询 public 下的 user_info 表结构。
```

AI 必须识别：

- 数据库类型：PostgreSQL
- Schema：`public`
- 表名：`user_info`
- 查询类型：表结构

但当前 PostgreSQL SQL 模板没有 Schema 过滤条件。必须明确说明该限制，不得声称已精确限定 `public` Schema。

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
| SQL 模板不存在 | 明确说明不支持，不得自行编造 SQL |

---

## 9. SQL 安全约束

1. 优先使用 SQL 参数占位符。
2. 不允许将未经校验的用户输入直接拼接到 SQL。
3. Schema、表名属于 SQL 标识符，不能简单当作普通值参数处理。
4. 如果执行层需要动态拼接标识符，必须进行合法标识符校验和必要的引用处理。
5. 不允许将用户输入解释为额外 SQL 片段。
6. 不允许生成与表结构查询无关的写入、更新或删除语句。
7. 不得擅自修改原始 SQL 的字段、条件和排序规则。

---

## 10. AI 执行优先级

AI 生成表结构查询请求时，按照以下优先级处理：

1. **调用方提供的 dbRoute**：确定请求路由，原样透传。
2. **调用方提供的 dbType 或数据库类型映射配置**：确定 SQL 方言。
3. **用户自然语言**：识别查询操作、Schema 和表名。
4. **本知识库 SQL 模板**：选择对应 SQL。
5. **本知识库参数规则**：处理大小写、占位符及请求结构。

当信息不足以唯一确定 SQL 模板或查询对象时，应先要求补充信息，不得猜测。

**最终原则：调用方负责提供数据库路由和数据库类型上下文，用户负责表达查询目标，AI 根据本知识库匹配表结构 SQL 并构建请求 JSON。**
