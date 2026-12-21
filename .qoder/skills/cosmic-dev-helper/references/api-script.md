# 金蝶云苍穹扩展 API 脚本（AI-Tool）

> 用途：苍穹服务端扩展 API 的接口说明与参考脚本。该接口对应环境配置
> `environments.json` 中的 `sql_api_url`（如 `/kapi/v2/8b4t/8b4t_devportal_ext/AI-Tool`），
> `cosmic.exe sql query` 以 `type=custom` 调用它执行只读 SQL；也可用于按编码/名称
> 查询元数据实体信息。
>
> 响应外层结构：`{"data":{"result":...},"errorCode":"0","message":null,"status":true}`。
>
> 一致性说明：第 1 节脚本片段中，按编码查询读取的参数名为
> `$api.request.data.entityNumber`，而请求示例与实际部署脚本（见文末
> “附录：实际脚本源码”）使用 `keyword`；模糊查询的占位符写法也以实际脚本为准。

## 1. 脚本代码

```javascript
customresult = {}; // 初始化响应结果
// 库路由
var meta = "sys.meta"; // 元数据库

// 请求类型
var type = $api.request.data.type;
if (type == "custom") {
  // 库路由
  var dbRoute = $api.request.data.dbRoute;
  // sql语句
  var sql = $api.request.data.sql;
  // 数据异常处理
  if (dbRoute == null || dbRoute == "" || sql == null || sql == "") {
    throw "dbRoute或sql参数不能为空";
  }

  // 执行sql语句
  result = DB.queryList(dbRoute, sql, []);
}

// 根据编码查询元数据实体信息
if (type == "getMetaInfoByNumber") {
  var entityNumber = $api.request.data.entityNumber;
  var sql = "SELECT ed.fid, ed.fnumber, ed.fmodeltype, ed.fparentid, ed.ftype, ed.finheritpath, ed.fisv, ed.fistemplate, ed.fcreatedate, ed.fmodifydate, ed.fbizappid, ed.findustry, ed.fenabled, edl.fname FROM t_meta_entitydesign ed LEFT JOIN t_meta_entitydesign_l edl ON edl.fid = ed.fid AND edl.flocaleid = 'zh_CN' WHERE ed.fnumber = ?;";
  result = DB.queryOne(meta, sql, [entityNumber]);
}

// 根据名称或编码模糊查询元数据实体信息
if (type == "getMetaInfoByNumberOrNameLike") {
  var params = $api.request.data.params;
  var sql = "SELECT ed.fid, ed.fnumber, ed.fmodeltype, ed.fparentid, ed.ftype, ed.finheritpath, ed.fisv, ed.fistemplate, ed.fcreatedate, ed.fmodifydate, ed.fbizappid, ed.findustry, ed.fenabled, edl.fname FROM t_meta_entitydesign ed LEFT JOIN t_meta_entitydesign_l edl ON edl.fid = ed.fid AND edl.flocaleid = 'zh_CN' WHERE ed.fnumber like '%?%' or edl.fname like '%?%';";
  result = DB.queryList(meta, sql, params);
}

return result;

```

## 2. 接口信息

### 2.1 自定义SQL查询（custom）

- 请求参数
  ```json
  {
      "type":"custom",
      "dbRoute":"",
      "sql":""
  }
  ```
- 响应参数
  ```json
  {
      "data":{
          "result":[]
      },
      "errorCode":"0",
      "message":null,
      "status":true
  }
  ```

### 2.2 根据编码查询元数据实体信息（getMetaInfoByNumber）

- SQL
- 请求参数
  ```json
  {
      "type":"getMetaInfoByNumber",
      "keyword":"word_barcode_rule"
  }
  ```
- 响应参数
  ```json
  {
      "data":{
          "result":{
              "fid":"2CV/ZDY6R=PC",
              "fname":"条码规则",
              "fmodeltype":"BaseFormModel",
              "fparentid":"1942c188000065ac",
              "fisv":"word",
              "finheritpath":"1942c188000065ac",
              "fbizappid":"2I3WENWYL+IW",
              "fcreatedate":"2026-10-13 10:24:16",
              "ftype":"0",
              "fmodifydate":"2026-01-05 22:52:50",
              "fnumber":"word_barcode_rule",
              "findustry":"0",
              "fenabled":"1",
              "fistemplate":"0"
          }
      },
      "errorCode":"0",
      "message":null,
      "status":true
  }
  ```

### 2.3 根据名称或编码模糊查询元数据实体信息（getMetaInfoByNumberOrNameLike）

- sql
  ```sql
  SELECT 
      ed.fid,
      ed.fnumber,
      ed.fmodeltype,
      ed.fparentid,
      ed.ftype,
      ed.finheritpath,
      ed.fisv,
      ed.fistemplate,
      ed.fcreatedate,
      ed.fmodifydate,
      ed.fbizappid,
      ed.findustry,
      ed.fenabled,
      edl.fname
  FROM t_meta_entitydesign ed
  LEFT JOIN t_meta_entitydesign_l edl ON edl.fid = ed.fid AND edl.flocaleid = 'zh_CN'
  WHERE ed.fnumber like '?' or edl.fname like '?';
  ```
- 请求参数
  ```json
  {
      "type":"getMetaInfoByNumberOrNameLike",
      "keyword":"word_barcode_rule"
  }
  ```
- 响应参数
  ```json
  {
      "data":{
          "result":[
              {
                  "fid":"2CV/ZDY6R=PC",
                  "fname":"条码规则",
                  "fmodeltype":"BaseFormModel",
                  "fparentid":"1942c188000065ac",
                  "fisv":"word",
                  "finheritpath":"1942c188000065ac",
                  "fbizappid":"2I3WENWYL+IW",
                  "fcreatedate":"2026-10-13 10:24:16",
                  "ftype":"0",
                  "fmodifydate":"2026-01-05 22:52:50",
                  "fnumber":"word_barcode_rule",
                  "findustry":"0",
                  "fenabled":"1",
                  "fistemplate":"0"
              },
              {
                  "fid":"2CV3/FAZ5MBP",
                  "fname":"条码规则-列表",
                  "fmodeltype":"DynamicFormModel",
                  "fparentid":"6fb46130000000ac",
                  "fisv":"kingdee",
                  "finheritpath":"6fb46130000000ac",
                  "fbizappid":"2I3WENWYL+IW",
                  "fcreatedate":"2026-10-13 10:24:16",
                  "ftype":"0",
                  "fmodifydate":"2022-06-20 11:41:17",
                  "fnumber":"word_barcode_rule_list",
                  "findustry":"0",
                  "fenabled":"1",
                  "fistemplate":"0"
              },
              {
                  "fid":"67+KN1S1EY/D",
                  "fname":"条码规则",
                  "fmodeltype":"BaseFormModel",
                  "fparentid":"2CV/ZDY6R=PC",
                  "fisv":"word",
                  "finheritpath":"1942c188000065ac,2CV/ZDY6R=PC",
                  "fbizappid":"67+KM9K3A869",
                  "fcreatedate":"2026-11-15 12:58:06",
                  "ftype":"2",
                  "fmodifydate":"2026-11-15 12:58:06",
                  "fnumber":"word_barcode_rule_ext",
                  "findustry":"0",
                  "fenabled":"1",
                  "fistemplate":"0"
              },
              {
                  "fid":"67+XU=UWTLND",
                  "fname":"条码规则_继承",
                  "fmodeltype":"BaseFormModel",
                  "fparentid":"2CV/ZDY6R=PC",
                  "fisv":"word",
                  "finheritpath":"1942c188000065ac,2CV/ZDY6R=PC",
                  "fbizappid":"67+KM9K3A869",
                  "fcreatedate":"2026-11-15 14:56:14",
                  "ftype":"0",
                  "fmodifydate":"2026-11-15 14:56:14",
                  "fnumber":"word_barcode_rule_inh",
                  "findustry":"0",
                  "fenabled":"1",
                  "fistemplate":"0"
              }
          ]
      },
      "errorCode":"0",
      "message":null,
      "status":true
  }
  ```

---

## 附录：实际脚本源码

与部署版本一致的扩展 API 脚本（来源：`苍穹脚本API.js`）：

```javascript
customresult = {}; // 初始化响应结果
// 库路由
var meta = "sys.meta"; // 元数据库

// 请求类型
var type = $api.request.data.type;
if (type == "custom") {
  // 库路由
  var dbRoute = $api.request.data.dbRoute;
  // sql语句
  var sql = $api.request.data.sql;
  // 数据异常处理
  if (dbRoute == null || dbRoute == "" || sql == null || sql == "") {
    throw "dbRoute或sql参数不能为空";
  }

  // 执行sql语句
  result = DB.queryList(dbRoute, sql, []);
}

// 根据编码查询元数据实体信息
if (type == "getMetaInfoByNumber") {
  var keyword = $api.request.data.keyword;
  var sql = "SELECT ed.fid, ed.fnumber, ed.fmodeltype, ed.fparentid, ed.ftype, ed.finheritpath, ed.fisv, ed.fistemplate, ed.fcreatedate, ed.fmodifydate, ed.fbizappid, ed.findustry, ed.fenabled, edl.fname FROM t_meta_entitydesign ed LEFT JOIN t_meta_entitydesign_l edl ON edl.fid = ed.fid AND edl.flocaleid = 'zh_CN' WHERE ed.fnumber = ?;";
  result = DB.queryOne(meta, sql, [keyword]);
}

// 根据名称或编码模糊查询元数据实体信息
if (type == "getMetaInfoByNumberOrNameLike") {
  var keyword = $api.request.data.keyword;
  var sql = "SELECT ed.fid, ed.fnumber, ed.fmodeltype, ed.fparentid, ed.ftype, ed.finheritpath, ed.fisv, ed.fistemplate, ed.fcreatedate, ed.fmodifydate, ed.fbizappid, ed.findustry, ed.fenabled, edl.fname FROM t_meta_entitydesign ed LEFT JOIN t_meta_entitydesign_l edl ON edl.fid = ed.fid AND edl.flocaleid = 'zh_CN' WHERE ed.fnumber like ? or edl.fname like ?;";
  result = DB.queryList(meta, sql, ['%'+keyword+'%', '%'+keyword+'%']);
}

return result;
```