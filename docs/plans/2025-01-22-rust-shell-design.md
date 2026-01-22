# Rust Shell 设计文档

**项目目标**
创建一个 Rust 实现的类 bash shell，作为学习项目来理解 Unix shell 原理和 Rust 语言特性。

## 核心架构

采用经典的 REPL（Read-Eval-Print Loop）架构：

1. **读取阶段** - 从用户输入或脚本文件读取命令
2. **解析阶段** - 将输入字符串转换为结构化的命令表示
3. **执行阶段** - 执行命令（内部命令或外部程序）
4. **输出阶段** - 显示结果或错误信息

## 项目结构

```
shell_in_rust/
├── Cargo.toml           # 项目配置和依赖
├── src/
│   ├── main.rs          # 程序入口和 REPL 循环
│   ├── parser.rs        # 命令行解析
│   ├── executor.rs      # 命令执行器
│   ├── builtin.rs       # 内置命令实现
│   ├── pipeline.rs      # 管道处理
│   ├── redirect.rs      # 重定向处理
│   ├── jobs.rs          # 作业控制
│   └── env.rs           # 环境变量管理
└── docs/
    └── plans/           # 设计文档
```

## 依赖库

- `rustyline` - 提供命令行编辑和历史记录功能
- `nix` - Unix 系统调用的安全封装
- `libc` - 底层系统调用（需要时）

## 核心数据结构

### 命令表示

```rust
enum Command {
    External(String, Vec<String>),  // 程序名和参数
    Builtin(BuiltinCmd),            // 内置命令
    Pipeline(Vec<Command>),         // 管道命令链
    List(Vec<Command>),             // 命令序列（用 ; 分隔）
}

struct BuiltinCmd {
    name: String,
    args: Vec<String>,
    redirects: Vec<Redirection>,
}

enum Redirection {
    Stdin(PathBuf),      // <
    Stdout(PathBuf),     // >
    StdoutAppend(PathBuf), // >>
    Stderr(PathBuf),     // 2>
}
```

### 进程管理

```rust
struct Job {
    id: usize,           // 作业 ID
    pgid: u32,           // 进程组 ID
    commands: Vec<Command>,
    state: JobState,     // Running/Stopped/Done
}

enum JobState {
    Running,
    Stopped,
    Done(i32),           // 退出码
    Failed(String),      // 错误信息
}
```

### 环境变量存储

```rust
struct Environment {
    vars: HashMap<String, String>,      // shell 变量
    exports: HashSet<String>,            // 已导出到环境的变量
}
```

## 执行流程

### 主循环（REPL）

```
初始化环境
├── 加载配置文件（如 ~/.shellrc）
└── 设置信号处理

循环：
├── 显示提示符 (包括当前目录)
├── 读取输入（rustyline 处理历史和编辑）
├── 解析命令 → Command 结构
├── 执行命令
│   ├── 内置命令 → 直接执行
│   └── 外部命令 → fork + exec
├── 更新作业状态
└── 处理退出状态
```

### 外部命令执行流程

1. 解析命令和参数
2. 处理重定向（打开/关闭文件描述符）
3. fork 创建子进程
4. 子进程：设置进程组，exec 执行程序
5. 父进程：
   - 前台作业：等待子进程完成
   - 后台作业：记录作业信息，立即返回
6. 回收僵尸进程

### 管道处理

管道中的命令作为一个进程组执行：
```
cmd1 | cmd2 | cmd3
```
1. 创建管道（pipe 系统调用）
2. fork 每个命令
3. 每个子进程重定向 stdin/stdout 到管道
4. 设置相同的进程组 ID
5. 父进程等待整个进程组完成

## 错误处理

### 错误类型

```rust
enum ShellError {
    // 解析错误
    ParseError(String),
    UnclosedQuote,
    InvalidRedirection,

    // 执行错误
    CommandNotFound(String),
    PermissionDenied(String),
    IOError(io::Error),

    // 作业控制错误
    JobNotFound(usize),

    // 信号相关
    TerminatedBySignal(i32),
}
```

### 错误恢复

- 解析错误：显示友好的错误信息，继续 REPL 循环
- 执行错误：显示错误，设置退出状态码，继续运行
- 信号处理：Ctrl+C 显示新行，Ctrl+D 退出 shell
- 僵尸进程：在每次命令执行后自动回收

### 边界情况处理

1. **空输入** - 只显示新的提示符
2. **注释** - 支持 `#` 开头的注释行
3. **多行命令** - 支持反斜杠 `\` 续行
4. **引号处理** - 单引号、双引号、转义字符
5. **变量展开** - `$VAR` 和 `${VAR}` 语法
6. **波浪号展开** - `~` 展开为用户主目录
7. **命令替换** - 后续支持 `$(cmd)` 语法
8. **通配符** - 后续支持 `*`, `?` 等模式匹配

### 信号处理

- SIGINT (Ctrl+C): 中断当前前台作业
- SIGTSTP (Ctrl+Z): 暂停当前前台作业
- SIGCHLD: 子进程状态变化时回收

## 功能需求

需要实现的功能：
- **A. 基本命令执行** - 运行外部程序（如 `ls`, `cat`, `grep` 等）
- **B. 内置命令** - 实现一些内置命令（如 `cd`, `pwd`, `echo`, `exit` 等）
- **C. 管道和重定向** - 支持 `|`, `>`, `<` 等操作符
- **D. 变量和环境** - 支持环境变量和/或 shell 变量
- **E. 作业控制** - 前台/后台任务（`&`, `fg`, `bg` 等）
- **F. 脚本执行** - 能够运行 shell 脚本文件

## 实现阶段

### 阶段 1：基础框架
- 初始化 Rust 项目
- 实现 REPL 循环
- 简单的命令读取和显示
- 基本的退出功能

### 阶段 2：解析器
- 分词（tokenization）
- 命令解析
- 引号和转义处理
- 基本测试用例

### 阶段 3：外部命令执行
- fork/exec 实现
- 等待子进程
- 退出状态码处理
- 环境变量传递

### 阶段 4：内置命令
- `cd`, `pwd`, `echo`, `exit`
- `export`, `env`
- `jobs`, `fg`, `bg`

### 阶段 5：管道和重定向
- 管道实现
- 输入/输出重定向
- 组合使用

### 阶段 6：作业控制
- 后台任务（&）
- 信号处理
- 作业状态管理

### 阶段 7：脚本执行
- 脚本文件解析
- 非交互模式
- shebang 支持

## 测试策略

- **单元测试**：解析器、内置命令
- **集成测试**：执行外部命令
- **手动测试**：交互式使用

## 学习重点

- Rust 所有权和生命周期在系统编程中的应用
- Unix 进程模型（fork, exec, wait）
- 信号处理和进程组
- 字符串解析技术

## 设计决策

- **实现方式**：逐步迭代，每个阶段都能运行
- **依赖选择**：使用辅助库（rustyline, nix）来处理底层细节
- **命令行界面**：基础提示符 + 上下箭头历史
- **错误处理**：友好模式，清晰的错误信息
