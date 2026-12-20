//! 命令行接口定义

use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "psqc",
    version,
    about = "psqc — 工程结构快速生成器（Project Structure Quick Creator）",
    long_about = "psqc 按模板一键生成规范工程结构，也可以把任意文件夹直接当作模板。\n\n\
        常用：\n  \
        psqc javaweb my-app            直接创建（模板名 + 工程名）\n  \
        psqc ./my-folder shop          用文件夹作为模板直接生成\n  \
        psqc pack ./my-folder --register   把文件夹注册成可复用模板\n  \
        psqc ui                        交互式模板选择器（搜索 + 预览）\n  \
        psqc search react              智能搜索模板\n  \
        psqc list                      查看全部模板\n  \
        psqc sync javaweb              给当前工程补齐模板里缺失的文件\n  \
        psqc deps java-web             查看模板依赖、版本与各平台安装命令\n  \
        psqc pkg go                    用本机包管理器装工具（winget/brew/apt/pacman/pip…）\n  \
        psqc doctor --fix              检查工具链并自动补装缺失的\n  \
        psqc version                   版本信息\n  \
        psqc update                    检查新版本\n\n\
        配置文件：%APPDATA%\\psqc\\psqc.toml（macOS/Linux 为 ~/.config/psqc）；用户模板目录：%APPDATA%\\psqc\\templates\\",
    after_help = "提示：模板名支持别名与模糊匹配（拼错一点也能认出来）；不带任何参数在终端里直接打开交互界面，←→ 切换模式。",
    disable_help_flag = false,
    propagate_version = true
)]
pub struct Cli {
    /// 指定配置文件
    #[arg(short = 'C', long, global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// 禁用彩色输出
    #[arg(long, global = true)]
    pub no_color: bool,

    /// 禁用动态效果（进度条 / 扫光 / 逐行浮现）
    #[arg(long, global = true)]
    pub no_anim: bool,

    /// 界面语言（zh/en/ja/ko/es/pt/fr/de/ru/it），优先级高于配置文件
    #[arg(long, global = true, value_name = "CODE")]
    pub lang: Option<String>,

    #[command(subcommand)]
    pub cmd: Option<Cmd>,
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// 按模板创建工程（模板也可以是文件夹路径）
    #[command(alias = "create", alias = "c", alias = "init")]
    New(NewArgs),

    /// 在已有工程里执行模板的后续步骤（装依赖 / 起服务）
    Run(RunArgs),

    /// 列出全部模板
    #[command(alias = "ls", alias = "templates")]
    List(ListArgs),

    /// 智能搜索模板（支持中文口语与拼写纠错）
    #[command(alias = "find")]
    Search(SearchArgs),

    /// 查看模板详情（结构、变量、下一步）
    Info {
        /// 模板 id、别名或文件夹路径
        template: String,
        /// 以 JSON 输出
        #[arg(long)]
        json: bool,
    },

    /// 交互式模板选择器（搜索、预览、直接生成）
    #[command(alias = "pick", alias = "tui", alias = "explore")]
    Ui(UiArgs),

    /// 把文件夹打包成模板（可 --register 注册到用户模板库；也可当"案例库"长期沉淀结构）
    #[command(alias = "case", alias = "save")]
    Pack(PackArgs),

    /// 向已有工程补齐模板中缺失的文件
    #[command(alias = "apply")]
    Sync(SyncArgs),

    /// 查看最近的生成记录
    History(HistoryArgs),

    /// 撤销最近一次生成（只删除 psqc 创建且仍存在的文件）
    Undo(UndoArgs),

    /// 检查本机工具链（java/node/python/rust 等），--fix 用本机包管理器补装缺失的常用工具
    Doctor {
        /// 以 JSON 输出
        #[arg(long)]
        json: bool,
        /// 自动安装缺失的常用工具（winget / brew / apt / pacman / pip …）
        #[arg(long)]
        fix: bool,
    },

    /// 查看模板依赖：版本、用途、官网、各平台安装命令
    #[command(alias = "dep", alias = "dependencies")]
    Deps(DepsArgs),

    /// 用本机包管理器安装一个工具（winget / brew / apt / pacman / pip / cargo / npm）
    #[command(alias = "install")]
    Pkg(PkgArgs),

    /// 版本信息：版本号、目标平台、模板数量、配置目录、更新状态
    #[command(alias = "ver")]
    Version(VersionArgs),

    /// 检查更新 / 下载当前平台的新版本
    Update(UpdateArgs),

    /// 配置管理
    #[command(subcommand)]
    Config(ConfigCmd),

    /// 导出合并后的完整配置（含全部内置模板）
    Export {
        /// 输出文件，默认写到 stdout
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// 覆盖已存在的文件
        #[arg(long)]
        force: bool,
    },

    /// 生成 shell 补全脚本
    Completions {
        /// powershell / bash / zsh / fish / elvish
        shell: clap_complete::Shell,
    },

    /// 查看或切换界面语言
    Lang(LangArgs),
}

#[derive(Args, Debug)]
pub struct LangArgs {
    /// 语言代码（zh/en/ja/ko/es/pt/fr/de/ru/it）；省略则显示当前语言
    pub code: Option<String>,

    /// 只本次生效，不写入配置文件
    #[arg(long)]
    pub temp: bool,

    /// 以 JSON 输出
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct NewArgs {
    /// 模板 id / 别名，或一个文件夹路径（如 ./my-template）
    pub template: String,

    /// 工程名（省略则交互询问或用模板默认名）
    pub name: Option<String>,

    /// 输出到指定父目录
    #[arg(short, long, value_name = "DIR")]
    pub dir: Option<PathBuf>,

    /// 目标非空时仍然写入（同名文件会被覆盖）
    #[arg(short, long)]
    pub force: bool,

    /// 只预演，不写磁盘
    #[arg(long)]
    pub dry_run: bool,

    /// 不询问工程名，直接用默认值
    #[arg(short = 'y', long)]
    pub yes: bool,

    /// 生成后自动执行安装步骤（npm install / pip install …）
    #[arg(long)]
    pub run: bool,

    /// 连长驻命令（npm run dev / cargo run）也执行，隐含 --run
    #[arg(long = "run-all", alias = "run-dev")]
    pub run_all: bool,

    /// 生成后既不询问也不执行任何命令
    #[arg(long = "no-run")]
    pub no_run: bool,

    /// 执行失败时按诊断库自动修复并重试；缺工具时用 winget 安装
    #[arg(long = "auto-fix")]
    pub auto_fix: bool,

    /// 交互式向导：依次确认工程名、包名前缀、作者、描述
    #[arg(short = 'w', long)]
    pub wizard: bool,

    /// 创建后执行 git init
    #[arg(long = "git")]
    pub git_init: bool,

    /// 启用模板可选项，可重复：--option redis --option security；all / none 表示全开 / 全关
    #[arg(long = "option", alias = "opt", value_name = "ID")]
    pub options: Vec<String>,

    /// 启用全部可选项
    #[arg(long = "all-options")]
    pub all_options: bool,

    /// 自定义变量，KEY=VALUE，可多次
    #[arg(short = 'v', long = "var", value_name = "KEY=VALUE")]
    pub vars: Vec<String>,

    /// 工程描述（写入 README / package.json 等，等价于 --var description=...）
    #[arg(long = "desc", value_name = "TEXT")]
    pub desc: Option<String>,

    /// 文件夹模板：关闭智能名称替换（原样复制）
    #[arg(long)]
    pub no_smart: bool,

    /// 文件夹模板：额外忽略规则（glob，可多次）
    #[arg(long = "exclude", value_name = "GLOB")]
    pub excludes: Vec<String>,

    /// 不打印目录树
    #[arg(long)]
    pub no_tree: bool,

    /// 以 JSON 输出结果
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct RunArgs {
    /// 模板 id / 别名（用它提供的「下一步」）
    pub template: String,

    /// 工程目录，默认当前目录
    #[arg(short, long, value_name = "DIR")]
    pub dir: Option<PathBuf>,

    /// 连长驻进程（dev server）也执行
    #[arg(long = "dev", alias = "run-dev")]
    pub dev: bool,

    /// 构建 / 测试等其余命令也执行，隐含 --dev
    #[arg(long)]
    pub all: bool,

    /// 失败时按诊断库自动修复并重试；缺工具时用 winget 安装
    #[arg(long = "auto-fix")]
    pub auto_fix: bool,
}

#[derive(Args, Debug)]
pub struct ListArgs {
    /// 按标签过滤
    #[arg(short, long)]
    pub tag: Option<String>,

    /// 按语言过滤
    #[arg(short, long)]
    pub language: Option<String>,

    /// 按关键词过滤（模糊匹配）
    #[arg(short, long)]
    pub search: Option<String>,

    /// 以 JSON 输出
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct SearchArgs {
    /// 关键词，可以写多个（如：react 后台 / 游戏）
    #[arg(required = true, num_args = 1..)]
    pub query: Vec<String>,

    /// 最多显示多少条
    #[arg(short = 'n', long)]
    pub limit: Option<usize>,

    /// 以 JSON 输出
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct UiArgs {
    /// 生成到指定父目录
    #[arg(short, long, value_name = "DIR")]
    pub dir: Option<PathBuf>,

    /// 预选模板（仍可在界面里改）
    #[arg(short, long)]
    pub template: Option<String>,

    /// 创建后执行 git init（界面里也可以按 Ctrl+G 切换）
    #[arg(long = "git")]
    pub git_init: bool,
}

#[derive(Args, Debug)]
pub struct PackArgs {
    /// 要打包的文件夹
    pub folder: PathBuf,

    /// 输出的 TOML 文件（默认打印到标准输出）
    #[arg(short, long)]
    pub out: Option<PathBuf>,

    /// 模板 id（默认取 .psqc.toml 或文件夹名）
    #[arg(long)]
    pub id: Option<String>,

    /// 模板显示名
    #[arg(long)]
    pub name: Option<String>,

    /// 注册到用户模板目录，之后 `psqc <id>` 直接可用
    #[arg(short, long)]
    pub register: bool,

    /// 覆盖已存在的输出文件
    #[arg(long)]
    pub force: bool,

    /// 关闭智能名称替换（不把文件夹名替换成 {{slug}} 等占位符）
    #[arg(long)]
    pub no_smart: bool,

    /// 把二进制文件以 base64 一并打包（体积会变大）
    #[arg(long)]
    pub binary: bool,

    /// 额外忽略规则（glob，可多次）
    #[arg(long = "exclude", value_name = "GLOB")]
    pub excludes: Vec<String>,

    /// 以 JSON 输出统计信息（不输出 TOML）
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct SyncArgs {
    /// 模板 id / 别名 / 文件夹路径
    pub template: String,

    /// 要同步的工程目录（默认当前目录）
    #[arg(short, long, value_name = "DIR")]
    pub dir: Option<PathBuf>,

    /// 工程名（默认取目录名）
    #[arg(long)]
    pub name: Option<String>,

    /// 同时覆盖内容不同的文件
    #[arg(long)]
    pub overwrite: bool,

    /// 只报告差异，不写入
    #[arg(long)]
    pub dry_run: bool,

    /// 文件夹模板：关闭智能名称替换
    #[arg(long)]
    pub no_smart: bool,

    /// 以 JSON 输出
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct HistoryArgs {
    /// 最多显示几条
    #[arg(short = 'n', long, default_value_t = 15)]
    pub limit: usize,

    /// 清空历史记录
    #[arg(long)]
    pub clear: bool,

    /// 以 JSON 输出
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct UndoArgs {
    /// 不询问直接撤销
    #[arg(short = 'y', long)]
    pub yes: bool,

    /// 只预览会删除哪些文件
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct DepsArgs {
    /// 模板 id / 别名 / 文件夹路径；省略则列出所有模板用到的依赖
    pub template: Option<String>,

    /// 连没有被任何模板引用的目录条目也列出
    #[arg(long)]
    pub all: bool,

    /// 只看本机还没安装的
    #[arg(long)]
    pub missing: bool,

    /// 把依赖清单写进当前目录的 DEPENDENCIES.md
    #[arg(long)]
    pub write: bool,

    /// 以 JSON 输出
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct PkgArgs {
    /// 工具名（node / go / java / mvn / cmake / pnpm …）
    pub tool: String,

    /// 只看会执行什么命令，不真的安装
    #[arg(long = "dry-run")]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct VersionArgs {
    /// 以 JSON 输出
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct UpdateArgs {
    /// 强制联网检查（忽略 24 小时缓存）
    #[arg(long)]
    pub force: bool,

    /// 下载当前平台的新版本压缩包到指定目录（不给目录时为当前目录）
    #[arg(short, long, value_name = "DIR", num_args = 0..=1, default_missing_value = ".")]
    pub download: Option<PathBuf>,

    /// 以 JSON 输出
    #[arg(long)]
    pub json: bool,
}

#[derive(Subcommand, Debug)]
pub enum ConfigCmd {
    /// 打印当前生效的设置与自定义模板
    Show,
    /// 显示配置文件查找路径
    Path,
    /// 显示用户模板目录与已注册模板
    Dir,
    /// 生成一份可编辑的配置文件
    Init {
        /// 写入位置（默认当前目录 psqc.toml）
        path: Option<PathBuf>,
        /// 覆盖已存在文件
        #[arg(long)]
        force: bool,
    },
}
