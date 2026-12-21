# Rust 代码开发规范

**文档版本：** V1.0  
**文档语言：** 中文  
**适用范围：** 所有 Rust 项目  
**规范类型：** 编码规范、架构规范、代码质量规范、AI 辅助开发规范

---

# 第一章 基础规范

## 1.1 规范目的

建立统一的 Rust 项目开发标准，规范项目目录结构、代码组织、命名方式、类型设计、错误处理、日志管理、代码注释和测试要求，提高代码的可读性、可维护性、安全性和可扩展性。

本规范同时作为 AI 辅助开发、代码生成、代码重构和代码审查的依据。

## 1.2 基本原则

| 原则 | 具体要求 |
|---|---|
| 安全性 | 优先使用 Safe Rust，严格控制 Unsafe |
| 可读性 | 代码结构清晰，避免复杂嵌套 |
| 可维护性 | 模块职责单一，降低模块耦合 |
| 类型安全 | 优先通过类型系统约束业务数据 |
| 错误明确 | 使用 Result 和自定义错误类型处理异常 |
| 性能合理 | 优先使用借用，避免不必要的内存分配 |
| 统一风格 | 统一命名、格式、注释和代码组织方式 |
| 可测试性 | 业务逻辑应便于独立测试 |
| 可扩展性 | 设计时考虑合理的功能扩展空间 |

## 1.3 规范级别

| 级别 | 英文 | 说明 |
|---|---|---|
| 必须 | MUST | 强制遵循，不符合要求不得通过代码审查 |
| 禁止 | MUST NOT | 严禁使用 |
| 推荐 | SHOULD | 通常应遵循，特殊情况需要有合理理由 |
| 可选 | MAY | 根据项目实际情况决定 |

---

# 第二章 项目结构规范

## 2.1 推荐项目结构

采用模块化、分层化的项目结构，按照业务领域组织代码。

```text
my_project/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── rustfmt.toml
├── clippy.toml
├── .gitignore
├── README.md
│
├── config/
│   └── config.example.toml
│
├── migrations/
│   └── 001_init.sql
│
├── src/
│   ├── main.rs
│   ├── lib.rs
│   │
│   ├── config/
│   │   ├── mod.rs
│   │   └── settings.rs
│   │
│   ├── core/
│   │   ├── mod.rs
│   │   ├── error.rs
│   │   └── result.rs
│   │
│   ├── modules/
│   │   ├── mod.rs
│   │   │
│   │   ├── user/
│   │   │   ├── mod.rs
│   │   │   ├── model.rs
│   │   │   ├── service.rs
│   │   │   ├── repository.rs
│   │   │   ├── validator.rs
│   │   │   └── error.rs
│   │   │
│   │   └── order/
│   │       ├── mod.rs
│   │       ├── model.rs
│   │       ├── service.rs
│   │       ├── repository.rs
│   │       └── error.rs
│   │
│   ├── infrastructure/
│   │   ├── mod.rs
│   │   ├── database.rs
│   │   ├── cache.rs
│   │   └── logger.rs
│   │
│   ├── common/
│   │   ├── mod.rs
│   │   ├── response.rs
│   │   └── utils.rs
│   │
│   └── utils/
│       ├── mod.rs
│       └── helper.rs
│
├── tests/
│   └── integration_test.rs
│
└── examples/
    └── basic.rs
```

该结构为参考模板，不要求所有项目完全照搬。小型项目可以适当简化，大型项目可以按照业务领域进一步拆分。

## 2.2 目录职责

| 目录 | 职责 | 约束 |
|---|---|---|
| config | 配置加载和管理 | 不处理业务逻辑 |
| core | 核心基础能力、公共错误类型 | 不依赖具体业务模块 |
| modules | 业务领域模块 | 按业务职责拆分 |
| infrastructure | 数据库、缓存、日志等基础设施 | 提供技术实现 |
| common | 多个模块共享的通用能力 | 禁止存放具体业务逻辑 |
| utils | 通用辅助方法 | 禁止成为业务代码集中地 |
| tests | 集成测试 | 验证模块之间的协作 |
| examples | 使用示例 | 提供可运行的示例 |

## 2.3 项目结构要求

1. 必须按照业务职责组织模块。
2. 禁止将所有业务代码集中在 main.rs。
3. 禁止创建职责不明确的超大模块。
4. 禁止出现循环依赖。
5. 公共接口必须明确使用 pub 暴露。
6. 内部实现应尽可能保持私有。
7. 禁止为了追求目录层级而过度拆分。
8. 项目目录必须能够清晰体现业务职责和依赖关系。

---

# 第三章 命名规范

## 3.1 命名规则

| 对象 | 命名方式 | 示例 |
|---|---|---|
| 模块 | snake_case | user_service |
| 文件 | snake_case | user_repository.rs |
| 结构体 | PascalCase | UserInfo |
| 枚举 | PascalCase | UserStatus |
| Trait | PascalCase | UserRepository |
| 函数 | snake_case | get_user_info |
| 方法 | snake_case | find_by_id |
| 变量 | snake_case | user_name |
| 常量 | SCREAMING_SNAKE_CASE | MAX_RETRY_COUNT |
| 静态变量 | SCREAMING_SNAKE_CASE | GLOBAL_CONFIG |
| 泛型参数 | PascalCase | T、Item |
| 生命周期 | 小写 | 'a、'static |

## 3.2 命名要求

1. 必须使用有实际业务含义的名称。
2. 禁止使用拼音作为变量、函数和模块名称。
3. 禁止使用无意义名称，例如 data1、temp2、obj。
4. 布尔变量推荐使用 is_、has_、can_、should_ 前缀。
5. 查询方法使用 get_、find_、load_ 等语义明确的名称。
6. 转换方法根据所有权语义使用 as_、to_、into_ 前缀。
7. 禁止使用容易引起歧义的缩写。
8. 领域术语应在整个项目中保持一致。

示例：

```rust
pub struct UserInfo {
    pub user_id: u64,
    pub user_name: String,
    pub is_enabled: bool,
}

impl UserInfo {
    pub fn is_active(&self) -> bool {
        self.is_enabled
    }
}
```

---

# 第四章 代码格式规范

## 4.1 基本格式

统一使用 Rust 官方 rustfmt 默认格式。

| 项目 | 规范 |
|---|---|
| 缩进 | 4 个空格 |
| Tab | 禁止使用 |
| 行宽 | 默认控制在 100 字符以内 |
| 大括号 | 遵循 Rust 官方格式 |
| 语句结束 | 使用分号，表达式除外 |
| 多行参数 | 每个参数独占一行 |
| 尾随逗号 | 多行列表末尾保留逗号 |
| 空行 | 合理区分逻辑代码块 |
| 行尾空格 | 禁止 |
| 导入 | 按模块和用途组织 |

## 4.2 推荐写法

```rust
pub fn create_user(
    user_name: &str,
    email: &str,
    age: u32,
) -> Result<UserInfo, UserError> {
    let user = UserInfo {
        user_name: user_name.to_string(),
        email: email.to_string(),
        age,
    };

    Ok(user)
}
```

## 4.3 禁止写法

```rust
pub fn create_user(user_name:&str,email:&str,age:u32)->Result<UserInfo,UserError>{let user=UserInfo{user_name:user_name.to_string(),email:email.to_string(),age};Ok(user)}
```

## 4.4 格式化命令

```bash
cargo fmt
cargo fmt --all -- --check
```

---

# 第五章 代码架构与拆分规范

## 5.1 基本原则

代码拆分的目的是降低代码耦合度、提高模块复用性和可维护性，而不是单纯减少代码行数。

必须遵循：

1. 单一职责：一个模块、结构体或函数应当具有明确职责。
2. 高内聚：相关业务逻辑应当放在同一业务模块中。
3. 低耦合：模块之间通过明确接口交互。
4. 分层设计：业务逻辑、数据访问和基础设施合理分离。
5. 适度拆分：避免过度拆分。
6. 依赖清晰：模块之间的依赖方向必须明确。
7. 便于测试：核心业务逻辑应当能够独立测试。

## 5.2 文件拆分规范

### 5.2.1 文件职责

| 文件类型 | 主要职责 |
|---|---|
| mod.rs | 模块声明和公共接口组织 |
| model.rs | 数据模型定义 |
| service.rs | 业务逻辑处理 |
| repository.rs | 数据访问 |
| handler.rs | 请求入口和参数处理 |
| error.rs | 错误类型定义 |
| converter.rs | 数据类型转换 |
| validator.rs | 数据校验 |
| constants.rs | 模块常量定义 |
| tests.rs | 模块测试 |

### 5.2.2 文件大小建议

| 文件规模 | 建议 |
|---|---|
| 1～200 行 | 通常无需拆分 |
| 200～400 行 | 评估是否存在独立职责 |
| 400～600 行 | 建议重点检查模块职责 |
| 600 行以上 | 应进行拆分评估 |
| 1000 行以上 | 原则上应重新审视文件设计 |

以上为工程管理参考，不是强制行数限制。

### 5.2.3 文件拆分要求

1. 一个文件原则上只承担一种主要职责。
2. 不同业务领域的代码禁止集中在同一个文件。
3. 公共数据模型与复杂业务处理逻辑应当分离。
4. 文件名称必须能够体现其主要职责。
5. 禁止创建大量只有一两个简单函数的文件。
6. 拆分时应优先考虑业务边界，而不是机械地按照代码类型拆分。

## 5.3 函数拆分规范

### 5.3.1 函数职责

一个函数应当完成一个明确的业务动作。

出现以下情况时，应考虑拆分：

- 同时承担参数校验、数据查询、业务计算和数据保存。
- 同一段业务逻辑在多个位置重复出现。
- 包含多个相互独立的处理阶段。
- 嵌套层级过深。
- 存在大量复杂分支。
- 参数数量过多。
- 难以针对不同业务阶段进行单元测试。

### 5.3.2 函数长度建议

| 函数长度 | 建议 |
|---|---|
| 1～30 行 | 通常较为合适 |
| 30～50 行 | 评估是否存在独立职责 |
| 50～100 行 | 建议考虑拆分 |
| 100 行以上 | 应重点检查函数设计 |

函数复杂度和职责数量比代码行数更重要。

### 5.3.3 推荐拆分方式

不推荐：

```rust
pub async fn create_user(
    request: CreateUserRequest,
) -> Result<User, UserError> {
    if request.name.is_empty() {
        return Err(UserError::InvalidData("用户名不能为空".into()));
    }

    let exists = query_user_by_name(&request.name).await?;

    if exists {
        return Err(UserError::InvalidData("用户已存在".into()));
    }

    let user = User {
        id: generate_user_id(),
        name: request.name,
        email: request.email,
    };

    save_user(&user).await?;

    Ok(user)
}
```

推荐：

```rust
pub async fn create_user(
    request: CreateUserRequest,
) -> Result<User, UserError> {
    validate_create_user(&request)?;
    check_user_exists(&request.name).await?;

    let user = build_user(request);

    save_user(&user).await?;

    Ok(user)
}

/// 校验用户创建参数。
fn validate_create_user(request: &CreateUserRequest) -> Result<(), UserError> {
    if request.name.trim().is_empty() {
        return Err(UserError::InvalidData("用户名不能为空".into()));
    }

    Ok(())
}

/// 检查用户名是否已经存在。
async fn check_user_exists(name: &str) -> Result<(), UserError> {
    if query_user_by_name(name).await? {
        return Err(UserError::InvalidData("用户已存在".into()));
    }

    Ok(())
}

/// 根据创建请求构建用户实体。
fn build_user(request: CreateUserRequest) -> User {
    User {
        id: generate_user_id(),
        name: request.name,
        email: request.email,
    }
}
```

主流程负责业务编排，具体处理逻辑由独立函数完成。

## 5.4 结构体拆分规范

当一个结构体承担过多职责时，应考虑拆分。

推荐根据实际架构使用以下类型：

| 类型 | 职责 |
|---|---|
| Entity | 领域实体 |
| DTO | 数据传输对象 |
| Request | 输入请求 |
| Response | 输出响应 |
| Repository | 数据访问抽象 |
| Service | 业务服务 |

禁止将数据库连接、业务校验、数据转换和业务处理全部放在同一个结构体中。

不要求每个项目都必须创建全部类型，应根据实际业务复杂度决定。

## 5.5 业务模块拆分规范

优先按照业务领域划分模块。

例如：

```text
modules/
├── user/
│   ├── mod.rs
│   ├── model.rs
│   ├── service.rs
│   ├── repository.rs
│   ├── validator.rs
│   └── error.rs
│
├── order/
│   ├── mod.rs
│   ├── model.rs
│   ├── service.rs
│   ├── repository.rs
│   └── error.rs
│
└── product/
    ├── mod.rs
    ├── model.rs
    ├── service.rs
    └── repository.rs
```

要求：

1. 每个业务模块具有独立职责。
2. 不同业务模块禁止直接依赖对方的内部实现。
3. 跨模块调用应优先通过公开接口完成。
4. 数据访问实现与业务规则应分离。
5. 公共模块不得反向依赖具体业务模块。
6. 避免创建职责不清晰的万能 common 模块。

## 5.6 函数拆分禁止事项

| 不合理方式 | 问题 |
|---|---|
| 一个函数拆成多个只有一行的函数 | 增加代码跳转成本 |
| 一个结构体拆成多个无意义结构体 | 增加数据转换成本 |
| 每个函数都单独创建文件 | 文件数量过多 |
| 创建万能工具模块 | 职责混乱 |
| 为了复用而过度抽象 | 增加理解难度 |
| 将完整业务流程拆散到多个无关模块 | 业务逻辑难以追踪 |
| 通过大量公共函数实现模块通信 | 破坏封装性 |

---

# 第六章 模块与可见性规范

## 6.1 模块设计

1. 一个模块应当具有明确的业务职责。
2. 模块内部实现默认私有。
3. 公共接口通过 pub 明确暴露。
4. 避免通过大量 pub 暴露内部实现。
5. 避免循环引用和循环依赖。
6. 公共模块应通过 mod.rs 或模块文件组织对外接口。

示例：

```rust
mod user_repository;
mod user_service;

pub use user_service::UserService;
```

## 6.2 可见性控制

| 关键字 | 作用 | 使用场景 |
|---|---|---|
| 默认私有 | 当前模块内部可见 | 内部实现 |
| pub | 对外公开 | 公共接口 |
| pub(crate) | 当前 crate 可见 | 项目内部共享 |
| pub(super) | 父模块可见 | 上层模块调用 |
| pub(in path) | 指定模块路径可见 | 特定模块共享 |

必须遵循最小可见性原则。

禁止为了方便调用而将所有结构体、字段和方法设置为 pub。

---

# 第七章 所有权与内存管理规范

## 7.1 所有权基本要求

必须理解并正确使用：

- 所有权（Ownership）
- 借用（Borrowing）
- 不可变引用（&T）
- 可变引用（&mut T）
- 生命周期（Lifetime）

基本要求：

1. 能借用时优先借用。
2. 能使用不可变引用时，不要使用可变引用。
3. 避免不必要的 clone()。
4. 避免不必要的 to_string() 和 to_owned()。
5. 不要通过 Box、Rc、Arc 解决本可以通过借用解决的问题。
6. 不得为了消除编译错误而随意改变数据所有权设计。

## 7.2 智能指针

| 类型 | 使用场景 |
|---|---|
| Box<T> | 堆分配、递归类型 |
| Rc<T> | 单线程共享所有权 |
| Arc<T> | 多线程共享所有权 |
| Cell<T> | 单线程内部可变性 |
| RefCell<T> | 单线程运行时借用检查 |
| Mutex<T> | 多线程互斥访问 |
| RwLock<T> | 多线程读写锁 |

要求：

- 优先使用普通所有权和引用。
- 不要随意引入引用计数。
- 避免 Rc 和 Arc 的循环引用。
- 多线程共享状态应选择合适的同步原语。

## 7.3 生命周期

1. 能由编译器推导的生命周期，不必手动声明。
2. 只有确实需要时才显式标注生命周期。
3. 避免为了消除生命周期错误而滥用 'static。
4. 生命周期设计必须符合实际数据有效期。

---

# 第八章 数据类型规范

## 8.1 基本类型选择

| 类型 | 使用场景 |
|---|---|
| bool | 布尔值 |
| i32、i64 | 有符号整数 |
| u32、u64 | 非负整数 |
| usize | 索引、长度 |
| f32、f64 | 浮点数 |
| String | 拥有所有权的字符串 |
| &str | 字符串借用 |
| Vec<T> | 动态数组 |
| HashMap<K,V> | 键值映射 |
| HashSet<T> | 去重集合 |
| Option<T> | 可选值 |
| Result<T,E> | 可能失败的操作 |

## 8.2 自定义业务类型

具有明确业务含义的数据应优先考虑自定义类型。

不推荐：

```rust
pub struct User {
    pub id: u64,
    pub status: i32,
}
```

推荐：

```rust
pub struct UserId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserStatus {
    Disabled,
    Enabled,
}

pub struct User {
    pub id: UserId,
    pub status: UserStatus,
}
```

## 8.3 Option 使用规范

禁止使用特殊数值表示空值。

不推荐：

```rust
let user_id: i64 = -1;
```

推荐：

```rust
let user_id: Option<u64> = None;
```

## 8.4 类型设计要求

1. 禁止滥用基本类型表达复杂业务状态。
2. 禁止使用魔法数字表示业务状态。
3. 优先使用枚举表达有限状态集合。
4. 优先使用 Option 表达可能不存在的数据。
5. 优先使用 Result 表达可能失败的操作。
6. 对外部输入必须进行类型和业务合法性校验。

---

# 第九章 函数设计规范

## 9.1 函数设计原则

1. 一个函数尽量只负责一项明确工作。
2. 函数参数数量应保持合理。
3. 优先使用明确的返回类型。
4. 避免函数过长和多层嵌套。
5. 避免使用全局变量传递业务数据。
6. 避免在函数内部承担过多无关职责。
7. 复杂业务流程应拆分为多个具有明确语义的私有方法。

## 9.2 参数设计

参数较多且具有业务关联时，推荐使用结构体封装。

```rust
pub struct CreateUserRequest {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub address: String,
    pub age: u32,
}

fn create_user(request: CreateUserRequest) {
}
```

## 9.3 返回值设计

1. 返回类型必须清晰表达函数结果。
2. 不要通过修改全局变量传递返回结果。
3. 不要使用无意义的元组隐藏复杂业务结果。
4. 多个相关返回值应考虑定义专用结构体。
5. 可能失败的业务操作应返回 Result。

---

# 第十章 Trait 与泛型规范

## 10.1 Trait 设计

Trait 用于抽象行为，不应仅为了增加抽象层而创建 Trait。

推荐：

```rust
pub trait UserRepository {
    fn find_by_id(&self, id: u64) -> Result<Option<User>, UserError>;

    fn save(&self, user: &User) -> Result<(), UserError>;
}
```

## 10.2 泛型设计

1. 泛型参数必须具有明确的业务或技术意义。
2. 优先使用 Trait Bound 约束泛型能力。
3. 避免不必要的泛型嵌套。
4. 避免为了代码复用创建过度复杂的泛型框架。
5. 复杂约束推荐使用 where。

示例：

```rust
pub fn print_data<T: std::fmt::Display>(data: T) {
    println!("{data}");
}
```

复杂约束：

```rust
pub fn process_data<T, E>(data: T) -> Result<(), E>
where
    T: AsRef<str>,
    E: std::fmt::Display,
{
    println!("{}", data.as_ref());
    Ok(())
}
```

---

# 第十一章 错误处理规范

## 11.1 基本原则

1. 必须使用 Result<T,E> 表达可预期的失败。
2. 必须使用 Option<T> 表达可能不存在的值。
3. 禁止使用 unwrap() 和 expect() 处理正常业务流程中的失败。
4. 禁止随意吞掉错误。
5. 错误信息应包含必要的业务上下文。
6. 底层错误应保留来源。
7. 不建议将所有业务错误简单转换为字符串。

## 11.2 推荐写法

```rust
fn get_user(id: u64) -> Result<User, UserError> {
    let user = find_user(id)?;
    Ok(user)
}
```

## 11.3 自定义错误

```rust
#[derive(Debug, thiserror::Error)]
pub enum UserError {
    #[error("用户不存在，用户ID：{0}")]
    NotFound(u64),

    #[error("用户数据无效：{0}")]
    InvalidData(String),

    #[error("数据库操作失败：{0}")]
    Database(#[from] sqlx::Error),
}
```

## 11.4 错误处理依赖

| 库 | 适用场景 |
|---|---|
| thiserror | 定义业务错误和库错误 |
| anyhow | 应用层错误传播和上下文补充 |

---

# 第十二章 日志规范

## 12.1 日志级别

| 级别 | 使用场景 |
|---|---|
| error! | 业务执行失败、系统异常 |
| warn! | 非预期情况，但程序仍可继续 |
| info! | 关键业务流程、系统运行状态 |
| debug! | 调试信息、关键参数 |
| trace! | 详细执行过程 |

## 12.2 日志要求

1. 关键业务操作必须记录日志。
2. 错误日志应包含错误上下文。
3. 禁止在循环中无意义地输出大量日志。
4. 禁止记录密码、Token、密钥等敏感信息。
5. 推荐使用结构化日志。
6. 不要在多个层级重复记录同一个错误。
7. 日志内容应当能够帮助定位问题。

## 12.3 推荐实现

使用 tracing 和 tracing-subscriber 构建结构化日志体系。

```rust
use tracing::{error, info};

pub async fn create_user(user_id: u64) -> Result<(), UserError> {
    info!(user_id, "开始创建用户");

    match save_user(user_id).await {
        Ok(()) => {
            info!(user_id, "用户创建成功");
            Ok(())
        }
        Err(err) => {
            error!(user_id, error = %err, "用户创建失败");
            Err(err)
        }
    }
}
```

---

# 第十三章 集合与迭代器规范

## 13.1 集合选择

| 类型 | 使用场景 |
|---|---|
| Vec<T> | 有序、可变长度数据 |
| VecDeque<T> | 双端队列 |
| HashMap<K,V> | 无序键值查询 |
| BTreeMap<K,V> | 有序键值查询 |
| HashSet<T> | 无序去重 |
| BTreeSet<T> | 有序去重 |

## 13.2 迭代器使用

推荐优先使用 Rust 迭代器表达数据转换。

```rust
let result: Vec<String> = users
    .iter()
    .filter(|user| user.is_enabled)
    .map(|user| user.user_name.clone())
    .collect();
```

要求：

1. 不要为了使用迭代器而强行复杂化简单逻辑。
2. 能使用 iter() 时，不要无必要地使用 into_iter()。
3. 需要修改集合元素时使用 iter_mut()。
4. 避免重复遍历同一个集合。
5. 大数据量场景应评估是否需要 with_capacity()。
6. 避免不必要的集合复制和临时分配。

---

# 第十四章 异步与并发规范

## 14.1 基本原则

1. IO 密集型任务优先考虑异步处理。
2. CPU 密集型任务不应直接长时间阻塞异步运行时。
3. 禁止在异步执行过程中随意执行阻塞操作。
4. 避免在持有锁的情况下执行长时间 .await。
5. 避免无控制地创建大量并发任务。
6. 对并发任务设置合理的超时和并发限制。
7. 根据项目需求选择异步运行时。
8. 不要同时引入多个不必要的异步运行时。

## 14.2 常用技术

| 技术 | 使用场景 |
|---|---|
| tokio::spawn | 创建异步任务 |
| tokio::select! | 多个异步任务竞争执行 |
| tokio::time::timeout | 超时控制 |
| tokio::sync::Mutex | 异步任务间互斥 |
| tokio::sync::RwLock | 异步任务间读写控制 |
| tokio::sync::Semaphore | 限制并发数量 |
| JoinSet | 管理一组异步任务 |

同步锁与异步锁应根据实际场景选择。临界区较短且不跨越 .await 时，可以考虑普通同步锁。

---

# 第十五章 Unsafe 安全规范

## 15.1 基本要求

1. 没有充分理由禁止使用 unsafe。
2. 必须明确 unsafe 的使用必要性。
3. 必须明确内存安全不变量。
4. 必须明确指针有效性、生命周期和对齐要求。
5. 必须避免数据竞争和未定义行为。
6. 尽量将 unsafe 封装在较小的模块或函数内部。
7. 对外提供安全接口。
8. unsafe 代码必须经过单独审查。

## 15.2 Safety 注释

```rust
/// 获取指定位置的数据。
///
/// # Safety
///
/// 调用方必须保证：
/// - ptr 指向有效且可读取的内存区域。
/// - 内存区域至少包含一个 u32。
/// - 指针满足 u32 的对齐要求。
pub unsafe fn read_value(ptr: *const u32) -> u32 {
    unsafe { *ptr }
}
```

---

# 第十六章 代码注释规范

## 16.1 基本原则

代码注释必须使用中文，Rust 技术术语可以保留英文。

注释的主要作用是解释代码的业务含义、设计目的、实现原理和使用约束，而不是简单重复代码本身。

必须遵循：

1. 注释准确：必须与实际代码逻辑一致。
2. 注释完整：重要业务逻辑不能缺少必要说明。
3. 注释清晰：使用准确、简洁的中文描述。
4. 注释及时：修改代码时同步更新。
5. 注释有价值：重点解释为什么这样做。
6. 注释统一：整个项目采用一致的注释风格。
7. 禁止虚假注释：不允许描述代码中不存在的功能。

## 16.2 注释类型

| 类型 | 语法 | 使用场景 |
|---|---|---|
| 普通注释 | // | 代码内部逻辑说明 |
| 文档注释 | /// | 函数、结构体、枚举、Trait |
| 模块注释 | //! | 模块整体职责说明 |
| 多行注释 | /* */ | 特殊场景，不作为常规首选 |

## 16.3 模块注释规范

每个主要业务模块应当添加模块级文档注释。

```rust
//! 用户管理模块。
//!
//! 负责用户信息的创建、查询、修改和删除。
//!
//! 模块主要包含：
//! - model：用户数据模型。
//! - service：用户业务逻辑。
//! - repository：用户数据访问。
//! - validator：用户数据校验。
//!
//! 本模块不负责处理 HTTP 请求和底层数据库连接管理。
```

## 16.4 结构体注释规范

公共结构体必须添加文档注释。

必须说明：

- 结构体的业务用途。
- 主要职责。
- 重要字段的含义。
- 特殊字段的使用约束。

示例：

```rust
/// 用户信息实体。
///
/// 用于描述系统中的用户基本信息，
/// 由用户服务负责创建和维护。
///
/// # 字段说明
///
/// - id：用户唯一标识。
/// - name：用户名称。
/// - email：用户邮箱。
#[derive(Debug, Clone)]
pub struct User {
    /// 用户唯一标识。
    pub id: u64,

    /// 用户名称，不允许为空。
    pub name: String,

    /// 用户邮箱地址。
    pub email: String,
}
```

## 16.5 枚举注释规范

枚举及其业务枚举值应当有明确说明。

```rust
/// 用户状态。
///
/// 用于控制用户是否允许正常使用系统。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserStatus {
    /// 已启用，可以正常使用。
    Enabled,

    /// 已禁用，不允许正常使用。
    Disabled,

    /// 待审核，暂时不允许正常使用。
    Pending,
}
```

## 16.6 函数注释规范

公共函数必须使用 /// 添加完整的文档注释。

建议按照以下结构编写：

| 注释项目 | 要求 | 说明 |
|---|---|---|
| 功能说明 | 必须 | 描述函数主要用途 |
| 业务规则 | 适用时必须 | 描述关键业务约束 |
| Arguments | 有参数时必须 | 说明参数含义 |
| Returns | 有返回值时必须 | 说明返回内容 |
| Errors | 返回 Result 时必须 | 说明可能发生的错误 |
| Examples | 复杂公共 API 推荐 | 提供调用示例 |
| Panics | 可能发生 Panic 时必须 | 说明触发条件 |
| Safety | unsafe 函数必须 | 说明安全约束 |

推荐模板：

```rust
/// 根据用户 ID 查询用户信息。
///
/// 通过用户唯一标识查询用户记录。
/// 用户不存在时返回 None，不视为查询异常。
///
/// # Arguments
///
/// * user_id - 用户唯一标识，不允许为 0。
///
/// # Returns
///
/// 返回查询到的用户信息。
/// 如果用户不存在，返回 None。
///
/// # Errors
///
/// * UserError::Database - 数据库查询失败。
///
/// # Examples
///
/// ```
/// let user = service.find_user(1001).await?;
/// ```
pub async fn find_user(
    user_id: u64,
) -> Result<Option<User>, UserError> {
    // 具体实现
}
```

## 16.7 内部逻辑注释规范

私有函数不一定需要完整的 API 文档，但复杂逻辑必须添加普通注释。

以下情况必须考虑添加注释：

1. 复杂业务规则。
2. 多条件组合判断。
3. 特殊数据转换。
4. 复杂算法。
5. 特殊兼容性处理。
6. 数据库事务处理。
7. 并发控制和锁操作。
8. 性能优化逻辑。
9. 非直观的代码实现。

推荐：

```rust
// 先检查用户状态，再执行权限判断。
// 禁用用户即使拥有对应权限，也不能执行当前操作。
if user.status == UserStatus::Disabled {
    return Err(UserError::UserDisabled);
}
```

## 16.8 注释必须解释业务规则

不推荐：

```rust
// 判断用户是否启用
if user.status == 1 {
    return Ok(());
}
```

推荐：

```rust
// 只有已启用的用户才能执行当前业务操作。
// 禁用状态和待审核状态均不允许通过。
if user.status == UserStatus::Enabled {
    return Ok(());
}
```

## 16.9 TODO、FIXME、NOTE 注释规范

统一使用以下标记：

| 标记 | 含义 | 使用场景 |
|---|---|---|
| TODO | 待完成 | 尚未实现的功能 |
| FIXME | 需要修复 | 已知问题 |
| NOTE | 特别说明 | 需要注意的实现细节 |
| HACK | 临时方案 | 非理想实现的过渡方案 |
| SAFETY | 安全约束 | Unsafe 代码安全说明 |

示例：

```rust
// TODO: 后续增加用户批量导入功能。
// FIXME: 当前分页查询在数据量较大时存在性能问题。
// NOTE: 此处必须使用事务，保证用户和角色数据的一致性。
// HACK: 临时兼容旧版本接口，后续统一迁移。
```

要求：

1. TODO 应注明后续处理目标。
2. FIXME 应明确问题原因。
3. HACK 应说明临时方案的原因和替代方向。
4. 禁止使用没有实际意义的 TODO 注释。

## 16.10 注释与代码同步规范

以下情况必须更新注释：

- 函数参数发生变化。
- 函数返回值发生变化。
- 业务规则发生变化。
- 结构体字段发生变化。
- 枚举值含义发生变化。
- 错误处理逻辑发生变化。
- 模块职责发生变化。
- 示例代码不再适用。

禁止保留已经失效的注释。

---

# 第十七章 依赖管理规范

## 17.1 基本要求

1. 必须通过 Cargo.toml 管理项目依赖。
2. 引入依赖前应评估维护状态、许可证、版本和安全性。
3. 优先使用成熟、维护活跃的开源库。
4. 避免引入功能重复的依赖。
5. 不允许随意升级生产环境依赖。
6. 应用程序项目应提交 Cargo.lock。
7. 库项目通常不提交 Cargo.lock，除非项目另有约定。
8. 不允许将第三方库的实现细节散布在整个业务层。

## 17.2 常用依赖建议

| 依赖 | 用途 |
|---|---|
| serde | 数据序列化和反序列化 |
| serde_json | JSON 处理 |
| tokio | 异步运行时 |
| tracing | 结构化日志 |
| tracing-subscriber | 日志订阅和输出 |
| thiserror | 自定义错误 |
| anyhow | 应用层错误处理 |
| chrono | 日期时间处理 |
| uuid | UUID 生成 |
| config | 配置管理 |
| sqlx | 异步数据库访问 |
| reqwest | HTTP 客户端 |
| clap | 命令行参数解析 |
| validator | 数据校验 |

以上依赖仅为候选项，应根据项目需求选择。

## 17.3 依赖检查

```bash
cargo tree
cargo audit
cargo outdated
```

其中 cargo audit 和 cargo outdated 需要安装对应工具。

---

# 第十八章 配置管理规范

## 18.1 基本要求

1. 配置文件必须与业务代码分离。
2. 不允许将数据库密码、Token 等敏感信息提交到 Git。
3. 必须提供配置示例文件。
4. 必须对配置项进行类型定义和合法性校验。
5. 必须提供必要的默认值。
6. 必须明确区分开发、测试和生产环境配置。

## 18.2 配置文件示例

```toml
[app]
name = "my-project"
port = 8080
environment = "development"

[database]
host = "127.0.0.1"
port = 3306
database = "test"
username = "root"
password = ""
```

## 18.3 配置结构体

```rust
use serde::Deserialize;

/// 应用程序配置。
#[derive(Debug, Deserialize)]
pub struct AppConfig {
    /// 应用基础配置。
    pub app: AppSettings,

    /// 数据库连接配置。
    pub database: DatabaseSettings,
}

/// 应用基础设置。
#[derive(Debug, Deserialize)]
pub struct AppSettings {
    /// 应用名称。
    pub name: String,

    /// 服务监听端口。
    pub port: u16,

    /// 运行环境。
    pub environment: String,
}

/// 数据库连接设置。
#[derive(Debug, Deserialize)]
pub struct DatabaseSettings {
    /// 数据库地址。
    pub host: String,

    /// 数据库端口。
    pub port: u16,

    /// 数据库名称。
    pub database: String,

    /// 数据库用户名。
    pub username: String,

    /// 数据库密码。
    pub password: String,
}
```

---

# 第十九章 测试规范

## 19.1 测试分类

| 测试类型 | 位置 | 目标 |
|---|---|---|
| 单元测试 | 源代码内部 cfg(test) | 测试单个函数和模块 |
| 集成测试 | tests/ | 测试模块协作 |
| 文档测试 | 文档注释 | 验证代码示例 |
| 性能测试 | 独立 Benchmark | 评估性能表现 |

## 19.2 测试要求

1. 核心业务逻辑必须有单元测试。
2. 关键业务流程必须有集成测试。
3. 必须覆盖正常流程和异常流程。
4. 必须覆盖边界条件。
5. 测试代码应具有可重复性。
6. 测试之间不应存在不必要的执行依赖。
7. 禁止通过删除断言或忽略失败测试掩盖问题。

## 19.3 测试示例

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_user_status() {
        let user = User {
            id: UserId(1),
            status: UserStatus::Enabled,
        };

        assert_eq!(user.status, UserStatus::Enabled);
    }
}
```

## 19.4 测试命令

```bash
cargo test
cargo test user_service
cargo test --doc
```

---

# 第二十章 安全开发规范

| 检查项 | 开发要求 |
|---|---|
| SQL | 使用参数化查询，禁止拼接不可信输入 |
| 文件操作 | 校验路径，避免路径穿越 |
| 网络请求 | 设置超时，校验请求目标 |
| 密码 | 使用成熟密码哈希算法，不得明文存储 |
| Token | 不得写入日志和代码仓库 |
| 反序列化 | 对外部输入进行校验 |
| 内存 | 避免越界访问和非法指针操作 |
| 并发 | 避免数据竞争和锁使用错误 |
| 依赖 | 定期检查第三方依赖安全漏洞 |
| 权限 | 遵循最小权限原则 |

---

# 第二十一章 代码审查规范

## 21.1 审查维度

| 检查维度 | 检查内容 |
|---|---|
| 功能 | 是否满足业务需求 |
| 结构 | 模块职责是否清晰 |
| 拆分 | 是否存在过长函数和超大文件 |
| 命名 | 是否符合 Rust 命名规则 |
| 类型 | 是否正确使用类型系统 |
| 所有权 | 是否存在不必要的克隆和所有权转移 |
| 错误处理 | 是否存在错误吞掉和不合理的 unwrap() |
| 性能 | 是否存在明显的重复计算和不必要分配 |
| 安全 | 是否存在不安全操作和敏感数据泄露 |
| 日志 | 是否记录必要的业务信息 |
| 注释 | 是否提供必要的中文文档 |
| 测试 | 是否覆盖核心逻辑和异常情况 |
| 依赖 | 是否引入不必要的第三方依赖 |

## 21.2 代码审查要求

1. 不符合必须级规则的代码不得通过审查。
2. 发现复杂业务逻辑时，应检查是否需要拆分。
3. 发现公共接口缺少文档注释时，应要求补充。
4. 发现不必要的抽象时，应评估是否简化。
5. 发现业务逻辑变更时，应检查对应测试。
6. 发现 Unsafe 时，应进行专项审查。

---

# 第二十二章 自动化代码质量检查

## 22.1 必备工具

| 工具 | 用途 | 优先级 |
|---|---|---|
| rustfmt | 代码格式检查 | 必须 |
| clippy | 静态代码分析 | 必须 |
| rustc | 编译检查 | 必须 |
| cargo test | 自动化测试 | 必须 |
| cargo audit | 依赖安全检查 | 推荐 |
| cargo deny | 许可证、依赖来源检查 | 推荐 |
| cargo nextest | 测试执行管理 | 可选 |

## 22.2 统一检查命令

```bash
# 1. 检查代码格式
cargo fmt --all -- --check

# 2. 检查代码规范
cargo clippy --all-targets --all-features -- -D warnings

# 3. 编译检查
cargo check --all-targets --all-features

# 4. 执行测试
cargo test --all-features

# 5. 检查依赖安全
cargo audit
```

## 22.3 Clippy 配置

在 src/lib.rs 或 src/main.rs 中配置：

```rust
#![deny(unsafe_op_in_unsafe_fn)]
#![deny(unused_must_use)]
#![warn(clippy::all)]
```

建议逐步引入更严格的 lint，不要在不了解影响的情况下直接对全部规则使用 deny。

## 22.4 rustfmt 配置

rustfmt.toml：

```toml
edition = "2021"
max_width = 100
tab_spaces = 4
hard_tabs = false
```

edition 应与项目实际使用的 Rust Edition 保持一致。

---

# 第二十三章 AI 辅助开发规范

## 23.1 基本要求

AI 生成和修改 Rust 代码时，必须遵循项目已有架构和本规范。

## 23.2 代码生成要求

1. 必须遵循项目现有目录结构和模块职责。
2. 必须使用符合 Rust 习惯的命名方式。
3. 优先使用 Rust 标准库，必要时再引入第三方依赖。
4. 禁止随意增加 unsafe。
5. 禁止通过大量 clone() 规避所有权问题。
6. 必须合理使用 Result 和 Option。
7. 必须考虑异步任务、锁和并发安全。
8. 公共 API 必须添加完整中文文档注释。
9. 修改代码时不得破坏现有公共接口，除非明确要求。
10. 重构必须保持原有业务逻辑和功能。
11. 新增功能必须提供必要的测试。
12. 完成修改后必须执行格式、编译、Lint 和测试检查。
13. 不允许为了通过编译而随意屏蔽编译警告。
14. 不允许编造不存在的 API、第三方库方法或依赖能力。
15. 发现现有架构问题时，应先分析再提出重构方案。

## 23.3 代码拆分要求

1. 编写代码前必须明确模块职责。
2. 禁止将大量业务逻辑集中在单个文件或函数中。
3. 必须遵循单一职责、高内聚、低耦合原则。
4. 复杂业务函数必须按照业务处理阶段进行拆分。
5. 主流程函数负责业务编排，具体业务处理由独立函数承担。
6. 重复代码应优先提取为可复用的方法或模块。
7. 数据模型、业务逻辑、数据访问和基础设施应合理分离。
8. 必须控制模块可见性，默认使用私有访问权限。
9. 禁止创建职责不明确的工具模块和万能模块。
10. 禁止为了减少代码行数而过度拆分函数。
11. 重构时必须保证原有业务逻辑、接口行为和数据处理规则不变。

## 23.4 代码注释要求

1. 所有注释必须使用中文。
2. 公共结构体、枚举、Trait 和函数必须添加完整文档注释。
3. 函数注释必须说明功能、参数、返回值和可能发生的错误。
4. 结构体注释必须说明业务用途，重要字段必须说明具体含义。
5. 复杂业务逻辑、特殊判断、算法和数据转换必须添加注释。
6. 注释必须重点说明业务规则、实现目的和特殊约束。
7. 禁止仅重复代码本身含义的无效注释。
8. 禁止使用与实际代码不一致的注释。
9. 修改代码时必须同步更新受影响的注释。
10. Unsafe 代码必须说明安全约束和调用方责任。
11. TODO、FIXME、HACK 必须说明具体问题或后续处理目标。

## 23.5 代码交付要求

1. 新增代码必须符合项目现有架构和命名规范。
2. 修改代码不得随意改变原有接口。
3. 拆分代码时必须明确每个文件、模块和函数的职责。
4. 必须保留完整的业务处理逻辑。
5. 不得使用省略号、伪代码或未实现代码代替完整实现。
6. 必须检查代码格式、编译错误和 Clippy 警告。
7. 核心业务逻辑必须提供必要的测试。
8. 最终交付必须包含完整代码和必要的中文注释。

---

# 第二十四章 规范编号与执行标准

## 24.1 规范编号

所有强制规则使用统一编号，便于后续扩展、引用和自动化检查。

| 前缀 | 规范范围 |
|---|---|
| RUST-BASE | 基础规范 |
| RUST-PROJECT | 项目结构 |
| RUST-NAME | 命名规范 |
| RUST-FORMAT | 代码格式 |
| RUST-ARCH | 架构与代码拆分 |
| RUST-MODULE | 模块设计 |
| RUST-MEM | 所有权与内存 |
| RUST-TYPE | 数据类型 |
| RUST-FUNC | 函数设计 |
| RUST-TRAIT | Trait 与泛型 |
| RUST-ERR | 错误处理 |
| RUST-LOG | 日志规范 |
| RUST-COLLECTION | 集合与迭代器 |
| RUST-ASYNC | 异步与并发 |
| RUST-UNSAFE | Unsafe 安全 |
| RUST-COMMENT | 代码注释 |
| RUST-DEPENDENCY | 依赖管理 |
| RUST-CONFIG | 配置管理 |
| RUST-TEST | 测试规范 |
| RUST-SECURITY | 安全开发 |
| RUST-REVIEW | 代码审查 |
| RUST-QUALITY | 自动化质量检查 |
| RUST-AI | AI 辅助开发 |

## 24.2 核心强制规则清单

| 编号 | 规则 | 级别 |
|---|---|---|
| RUST-ARCH-001 | 模块必须具有明确职责 | 必须 |
| RUST-ARCH-002 | 禁止出现循环依赖 | 必须 |
| RUST-ARCH-003 | 业务逻辑与基础设施实现应合理分离 | 必须 |
| RUST-ARCH-004 | 复杂函数应按业务职责拆分 | 必须 |
| RUST-ARCH-005 | 禁止为了减少代码行数进行过度拆分 | 必须 |
| RUST-ARCH-006 | 公共接口必须控制可见性 | 必须 |
| RUST-COMMENT-001 | 公共函数必须添加中文文档注释 | 必须 |
| RUST-COMMENT-002 | 公共结构体必须添加中文文档注释 | 必须 |
| RUST-COMMENT-003 | 公共枚举必须添加中文文档注释 | 必须 |
| RUST-COMMENT-004 | 复杂业务逻辑必须添加注释 | 必须 |
| RUST-COMMENT-005 | 注释必须准确描述实际逻辑 | 必须 |
| RUST-COMMENT-006 | 修改代码必须同步更新注释 | 必须 |
| RUST-COMMENT-007 | 注释统一使用中文 | 必须 |
| RUST-COMMENT-008 | 禁止无意义和重复代码的注释 | 必须 |
| RUST-COMMENT-009 | Unsafe 必须说明安全约束 | 必须 |
| RUST-AI-001 | AI 生成代码必须遵循项目架构 | 必须 |
| RUST-AI-002 | AI 重构必须保持原有业务行为 | 必须 |
| RUST-AI-003 | AI 交付必须包含完整实现 | 必须 |
| RUST-AI-004 | AI 修改必须同步更新注释 | 必须 |
| RUST-AI-005 | AI 修改后必须执行质量检查 | 必须 |

---

# 第二十五章 参考资料

| 资料 | 用途 |
|---|---|
| Rust 官方文档 | Rust 语言和标准库 |
| Rust Style Guide | 官方代码格式规范 |
| Rust API Guidelines | API 设计规范 |
| Clippy 官方文档 | 静态代码检查 |
| Rustfmt 官方文档 | 自动格式化 |
| The Rust Programming Language | Rust 语言基础和实践 |
| Google Rust Style Guide | 工程代码风格参考 |

官方资源：

- Rust 官方网站：https://www.rust-lang.org/
- Rust 官方文档：https://doc.rust-lang.org/
- Rust API Guidelines：https://rust-lang.github.io/api-guidelines/
- Rust Style Guide：https://doc.rust-lang.org/style-guide/
- Clippy：https://doc.rust-lang.org/clippy/
- Rustfmt：https://github.com/rust-lang/rustfmt

---

# 附录一：代码提交前检查清单

## 架构与代码拆分

- [ ] 模块职责是否清晰？
- [ ] 是否存在超大文件？
- [ ] 是否存在超长函数？
- [ ] 是否存在重复业务逻辑？
- [ ] 是否存在循环依赖？
- [ ] 是否存在过度抽象？
- [ ] 是否遵循最小可见性原则？

## 代码注释

- [ ] 公共函数是否有完整中文文档注释？
- [ ] 公共结构体是否有完整中文文档注释？
- [ ] 公共枚举是否有完整中文文档注释？
- [ ] 复杂业务逻辑是否有必要注释？
- [ ] 参数和返回值说明是否准确？
- [ ] 错误说明是否完整？
- [ ] 修改代码后是否同步更新注释？
- [ ] 是否存在无意义或过期注释？

## 代码质量

- [ ] 是否存在不必要的 clone()？
- [ ] 是否正确使用 Result 和 Option？
- [ ] 是否存在不合理的 unwrap()？
- [ ] 是否存在不必要的 unsafe？
- [ ] 是否存在敏感数据泄露？
- [ ] 是否存在不必要的第三方依赖？

## 测试与交付

- [ ] 是否完成代码格式检查？
- [ ] 是否完成编译检查？
- [ ] 是否完成 Clippy 检查？
- [ ] 是否完成必要的单元测试？
- [ ] 是否完成必要的集成测试？
- [ ] 是否验证原有业务功能没有被破坏？

---

# 附录二：统一质量检查命令

```bash
# 格式检查
cargo fmt --all -- --check

# 静态代码检查
cargo clippy --all-targets --all-features -- -D warnings

# 编译检查
cargo check --all-targets --all-features

# 执行测试
cargo test --all-features

# 依赖安全检查
cargo audit
```

以上检查全部通过后，方可作为正常交付版本。

---

**文档结束**

本规范为项目通用开发基线。具体项目可以在此基础上增加数据库、HTTP API、CLI、桌面应用、插件系统等专项开发规范，但不得降低本规范中的强制性安全和质量要求。