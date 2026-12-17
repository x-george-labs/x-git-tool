// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 x-george <work.george@outlook.com>
//
// This file is part of git-tool.
//
// git-tool is free software: you can redistribute it and/or modify it under the
// terms of the GNU Affero General Public License as published by the Free
// Software Foundation, either version 3 of the License, or (at your option) any
// later version.
//
// git-tool is distributed in the hope that it will be useful, but WITHOUT ANY
// WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
// A PARTICULAR PURPOSE. See the GNU Affero General Public License for more
// details.
//
// You should have received a copy of the GNU Affero General Public License
// along with git-tool. If not, see <https://www.gnu.org/licenses/>.
//
// A separate commercial license is available for closed-source use; see
// LICENSING.md and LICENSE-COMMERCIAL.md, or contact work.george@outlook.com.

use std::{
    collections::HashMap,
    error::Error as StdError,
    fmt, fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command as ProcessCommand, Stdio},
    sync::OnceLock,
};

use clap::{Arg, ArgMatches, Command, parser::ValueSource};

use reqwest::{Client, Url, header::HeaderValue, redirect};

use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq)]
enum Lang {
    Zh,
    En,
}

impl Lang {
    fn parse(s: &str) -> Option<Lang> {
        match s.to_ascii_lowercase().as_str() {
            "zh" => Some(Lang::Zh),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    /// Scan raw args for a `--lang`/`-L` override so help is localized too.
    fn from_args() -> Option<Lang> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            if let Some(value) = arg.strip_prefix("--lang=") {
                return Lang::parse(value);
            }
            if let Some(value) = arg.strip_prefix("-L=") {
                return Lang::parse(value);
            }
            if arg == "--lang" || arg == "-L" {
                if let Some(value) = iter.next() {
                    return Lang::parse(value);
                }
            }
        }
        None
    }

    fn from_env() -> Lang {
        for key in ["GIT_TOOL_LANG", "LANGUAGE", "LC_ALL", "LANG"] {
            if let Ok(value) = std::env::var(key) {
                if let Some(lang) = Lang::parse(&value) {
                    return lang;
                }
                if value.to_ascii_lowercase().contains("zh") {
                    return Lang::Zh;
                }
            }
        }
        Lang::En
    }
}

static LANG: OnceLock<Lang> = OnceLock::new();

fn current_lang() -> Lang {
    *LANG.get().unwrap_or(&Lang::En)
}

fn translate(key: &str) -> &'static str {
    let (zh, en) = match key {
        "about" => ("简易git工具", "Simple git tool"),
        "lang_help" => (
            "语言: zh(中文) 或 en(英文), 可选, 默认自动检测",
            "Language: zh (Chinese) or en (English), optional, default: auto-detect",
        ),
        "pull_about" => ("批量更新指定分支代码", "Batch update specified branch code"),
        "checkout_about" => ("批量切换分支", "Batch switch branches"),
        "init_about" => (
            "登录gitlab,拉取指定目录下的所有项目的指定分支",
            "Log in to GitLab and clone specified branches of all projects in a group",
        ),
        "directory_help" => (
            "指定项目文件夹的父文件夹(可选,默认当前文件夹)",
            "Parent folder of project folders (optional, default: current folder)",
        ),
        "branches_pull_help" => (
            "指定要更新的分支名称,多个分支用英文逗号分割(可选,默认master)",
            "Branch names to update, comma-separated (optional, default: master)",
        ),
        "branches_init_help" => (
            "克隆后要切换的分支名称,多个分支用英文逗号分割(可选,默认master)",
            "Branches to check out after cloning, comma-separated (optional, default: master)",
        ),
        "gitlab_base_help" => (
            "gitlab地址(未指定时读取环境变量或配置文件中的GITLAB_BASE_URL)",
            "GitLab base URL (falls back to GITLAB_BASE_URL env var or config file)",
        ),
        "gitlab_repo_group_help" => (
            "gitlab组ID(每次init时手动指定,不写入配置文件)",
            "GitLab group ID (specify manually for each init; not read from config)",
        ),
        "gitlab_access_token_help" => (
            "gitlab个人访问令牌(可选,未指定时读取环境变量或配置文件)",
            "GitLab personal access token (optional, falls back to env var or config file)",
        ),
        "env_file_help" => (
            "配置文件路径(默认 ~/.git-tool-env)",
            "Config file path (default: ~/.git-tool-env)",
        ),
        "profile_help" => (
            "配置分组名称(对应配置文件中的[分组名],多个分组时必填)",
            "Config profile name (matches [section] in the config file; required when multiple exist)",
        ),
        "init_gitlab" => ("初始化 GitLab: {}", "Initializing GitLab: {}"),
        "init_gitlab_group" => ("初始化 GitLab 组: {}", "Initializing GitLab group: {}"),
        "init_gitlab_token" => (
            "初始化 GitLab 访问令牌: {}",
            "Initializing GitLab access token: {}",
        ),
        "init_profile" => ("使用配置分组: {}", "Using config profile: {}"),
        "setting_git_identity" => (
            "设置仓库提交作者: {} <{}>",
            "Setting repo commit identity: {} <{}>",
        ),
        "request_url" => ("请求 URL: {}", "Request URL: {}"),
        "http_status" => ("HTTP 状态: {}", "HTTP status: {}"),
        "response_body" => ("响应内容: {}", "Response body: {}"),
        "cloning_repo" => ("拉取仓库: {}", "Cloning repo: {}"),
        "init_done" => ("所有仓库拉取完成！", "All repositories cloned!"),
        "updating_branches" => ("更新分支: {}", "Updating branches: {}"),
        "updating_directory" => ("更新目录: {}", "Updating directory: {}"),
        "checking_repo" => ("检查仓库: {}", "Checking repo: {}"),
        "not_git_repo" => ("仓库 {} 不是git仓库", "{} is not a git repository"),
        "branch_not_found" => (
            "仓库 {} 没有找到 {} 分支",
            "Repo {} does not have branch {}",
        ),
        "checking_branch" => ("检查分支: {}", "Checking branch: {}"),
        "running_git" => (
            "运行 git 命令: git {} in {}",
            "Running git command: git {} in {}",
        ),
        "git_done" => (
            "git {} 执行完成, 退出状态码: {}",
            "git {} finished, exit code: {}",
        ),
        "err_setting_missing" => (
            "未找到配置 {}: 命令行/环境变量未提供, 配置文件 {} 中也没有。可用分组: {} (多个分组时用 -p 指定)",
            "Missing {}: not provided via CLI/env vars or config file {}. Available profiles: {} (use -p when multiple exist)",
        ),
        "err_profile_not_found" => (
            "配置文件中不存在分组 [{}]: {}。可用分组: {}",
            "Profile [{}] not found in config file {}. Available profiles: {}",
        ),
        "no_profiles" => ("无", "none"),
        "err_env_file_read" => (
            "读取配置文件 {} 失败: {}",
            "Failed to read config file {}: {}",
        ),
        "err_empty_profile" => (
            "配置文件第 {} 行的分组名为空",
            "Empty profile name at config file line {}",
        ),
        "err_no_command" => (
            "请指定要执行的子命令: init、pull 或 checkout",
            "Please specify a subcommand: init, pull, or checkout",
        ),
        "err_directory" => (
            "请输入项目存储目录",
            "Please provide the project storage directory",
        ),
        "err_client" => (
            "初始化 HTTP 客户端失败: {}",
            "Failed to initialize the HTTP client: {}",
        ),
        "err_invalid_gitlab_url" => (
            "GitLab 地址无效 ({}): {}。请提供有效的 http:// 或 https:// 地址，且不要包含用户名、查询参数或片段。",
            "Invalid GitLab URL ({}): {}. Provide a valid http:// or https:// URL without userinfo, query, or fragment.",
        ),
        "err_invalid_gitlab_group" => (
            "GitLab 组 ID 无效 ({}): 不能包含路径分隔符、空白字符、?、# 或 ..",
            "Invalid GitLab group ID ({}): must not contain path separators, whitespace, ?, #, or ..",
        ),
        "err_invalid_token_header" => (
            "GitLab 访问令牌包含非法 HTTP 请求头字符，请检查配置。",
            "GitLab access token contains invalid HTTP header characters; please check your configuration.",
        ),
        "err_cross_origin_redirect" => (
            "已拒绝跨源重定向 ({} -> {})，防止访问令牌泄露到其他站点。请检查 GITLAB_BASE_URL 是否正确（例如协议是否为 https:// 或域名是否变更）。",
            "Refused cross-origin redirect ({} -> {}) to prevent leaking the access token to another site. Check GITLAB_BASE_URL (for example, whether it should use https:// or a different domain).",
        ),
        "err_token_source_mismatch" => (
            "已拒绝发送访问令牌以防止跨站点泄露：GITLAB_BASE_URL 来自 {}，但 GITLAB_ACCESS_TOKEN 来自 {}。请在同一来源中成对提供地址和令牌（都在同一配置分组、都在环境变量，或通过 -k 显式传入令牌）。",
            "Refused to send access token to prevent cross-site leakage: GITLAB_BASE_URL came from {}, while GITLAB_ACCESS_TOKEN came from {}. Provide both from the same source (same config profile, both via env vars, or pass -k explicitly).",
        ),
        "source_cli" => ("命令行参数", "command line"),
        "source_env" => ("环境变量", "environment variable"),
        "source_profile" => ("配置分组 [{}]", "config profile [{}]"),
        "source_shared" => ("配置文件顶层共享区", "shared config section"),
        "err_request" => (
            "请求 GitLab 失败: {}。请检查网络连接、GitLab 地址和代理设置。",
            "Failed to request GitLab: {}. Check your network, GitLab URL, and proxy settings.",
        ),
        "err_read_body" => (
            "读取 GitLab 响应失败: {}",
            "Failed to read the GitLab response: {}",
        ),
        "err_response_not_json" => (
            "GitLab 返回的内容不是有效 JSON (HTTP {}): {}。请确认地址和令牌是否正确。",
            "GitLab returned invalid JSON (HTTP {}): {}. Check the URL and access token.",
        ),
        "err_parse_projects" => (
            "GitLab 返回的项目列表格式不正确: {}",
            "The project list returned by GitLab has an invalid format: {}",
        ),
        "err_gitlab_api" => (
            "GitLab 接口返回错误 (HTTP {}): {}。请检查访问令牌、组 ID 和 GitLab 地址。",
            "GitLab API error (HTTP {}): {}. Check the access token, group ID, and GitLab URL.",
        ),
        "err_read_dir" => ("读取目录 {} 失败: {}", "Failed to read directory {}: {}"),
        "err_read_entry" => ("读取目录项失败: {}", "Failed to read a directory entry: {}"),
        "err_git_branch" => (
            "无法执行 git branch -a: {}。请确认已安装 git 并在 PATH 中。",
            "Failed to run git branch -a: {}. Make sure git is installed and on PATH.",
        ),
        "err_git_branch_status" => (
            "git branch -a 在 {} 执行失败: {}",
            "git branch -a failed in {}: {}",
        ),
        "err_run_git" => (
            "无法启动 git 命令: {}。请确认已安装 git 并在 PATH 中。",
            "Failed to start git: {}. Make sure git is installed and on PATH.",
        ),
        "err_wait_git" => (
            "等待 git 命令结束失败: {}",
            "Failed to wait for the git command: {}",
        ),
        _ => ("", ""),
    };
    match current_lang() {
        Lang::Zh => zh,
        Lang::En => en,
    }
}

fn tr_fmt(template: &str, args: &[String]) -> String {
    let mut out = template.to_string();
    for arg in args {
        out = out.replacen("{}", arg, 1);
    }
    out
}

/// 输出到 stdout；写入失败（例如管道已关闭）时忽略，不中断命令。
macro_rules! outln {
    ($($arg:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}

/// 输出到 stderr；写入失败时忽略，不中断命令。
macro_rules! errln {
    ($($arg:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

/// 输出用户可读的错误信息并以非零状态码退出。
///
/// 错误统一写到 stderr，便于脚本区分正常输出与失败。
fn fail(message: impl AsRef<str>) -> ! {
    errln!("❌ {}", message.as_ref());
    std::process::exit(1);
}

macro_rules! tr {
    ($key:literal) => {
        translate($key).to_string()
    };
    ($key:literal, $($arg:expr),+ $(,)?) => {
        tr_fmt(translate($key), &[$($arg.to_string()),+])
    };
}

#[tokio::main]
async fn main() {
    let lang = Lang::from_args().unwrap_or_else(Lang::from_env);
    let _ = LANG.set(lang);

    let matches = build_cli().get_matches();

    match matches.subcommand() {
        Some(("pull", sub_matches)) => {
            update_repo(sub_matches).await;
        }
        Some(("init", sub_matches)) => {
            init_repo(sub_matches).await;
        }
        Some(("checkout", sub_matches)) => {
            update_repo(sub_matches).await;
        }
        _ => fail(tr!("err_no_command")),
    }
}

fn build_cli() -> Command {
    Command::new("git-tool")
        .version("1.0")
        .author("x-george <work.george@outlook.com>")
        .about(tr!("about"))
        .subcommand_required(true)
        .arg_required_else_help(true)
        .arg(
            Arg::new("lang")
                .short('L')
                .long("lang")
                .global(true)
                .value_parser(["zh", "en"])
                .help(tr!("lang_help")),
        )
        .subcommand(
            Command::new("pull")
                .about(tr!("pull_about"))
                .arg(
                    Arg::new("directory")
                        .short('d')
                        .long("directory")
                        .default_value(".")
                        .help(tr!("directory_help")),
                )
                .arg(
                    Arg::new("branches")
                        .short('b')
                        .long("branches")
                        .help(tr!("branches_pull_help"))
                        .value_delimiter(',')
                        .default_value("master"),
                ),
        )
        .subcommand(
            Command::new("checkout")
                .about(tr!("checkout_about"))
                .arg(
                    Arg::new("directory")
                        .short('d')
                        .long("directory")
                        .default_value(".")
                        .help(tr!("directory_help")),
                )
                .arg(
                    Arg::new("branches")
                        .short('b')
                        .long("branches")
                        .help(tr!("branches_pull_help"))
                        .value_delimiter(',')
                        .default_value("master"),
                ),
        )
        .subcommand(
            Command::new("init")
                .about(tr!("init_about"))
                .arg(
                    Arg::new("profile")
                        .short('p')
                        .long("profile")
                        .help(tr!("profile_help"))
                        // 支持通过环境变量选择分组，便于在脚本/CI 中切换身份。
                        .env("GIT_TOOL_PROFILE"),
                )
                .arg(
                    Arg::new("gitlab_base")
                        .short('l')
                        .long("gitlab_base")
                        .help(tr!("gitlab_base_help"))
                        // 兼容旧用法：命令行显式指定时优先级最高；
                        // 未指定时从进程环境变量或环境文件读取。
                        .env("GITLAB_BASE_URL"),
                )
                .arg(
                    Arg::new("gitlab_repo_group")
                        .short('g')
                        .long("gitlab_repo_group")
                        .help(tr!("gitlab_repo_group_help"))
                        // 组 ID 每次 init 的目标都可能不同，必须由用户实时指定，
                        // 因此不提供环境变量或配置文件回退，避免误用上次的组。
                        .required(true),
                )
                .arg(
                    Arg::new("gitlab_access_token")
                        .short('k')
                        .long("gitlab_access_token")
                        .help(tr!("gitlab_access_token_help"))
                        // 兼容旧用法：命令行显式指定时优先级最高；
                        // 未指定时从进程环境变量或环境文件读取。
                        .env("GITLAB_ACCESS_TOKEN"),
                )
                .arg(
                    Arg::new("env_file")
                        .short('e')
                        .long("env-file")
                        .help(tr!("env_file_help")),
                )
                .arg(
                    Arg::new("directory")
                        .short('d')
                        .long("directory")
                        .help(tr!("directory_help"))
                        .default_value("."),
                )
                .arg(
                    Arg::new("branches")
                        .short('b')
                        .long("branches")
                        .help(tr!("branches_init_help"))
                        .value_delimiter(',')
                        .default_value("master"),
                ),
        )
}

#[derive(Deserialize)]
struct Project {
    name: String,
    description: Option<String>,
    path_with_namespace: String,
    ssh_url_to_repo: String,
    http_url_to_repo: String,
}

/// 默认的令牌配置文件路径：用户主目录下的 `.git-tool-env`。
/// Unix 使用 HOME，Windows 使用 USERPROFILE；两者都缺失时回退到当前目录，
/// 以便后续报出明确的“文件不存在”错误。
fn default_env_file() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".git-tool-env")
}

/// 配置文件内容：分组前的键为顶层共享配置，`[分组名]` 下的键归入对应分组。
#[derive(Default)]
struct ConfigFile {
    shared: HashMap<String, String>,
    profiles: HashMap<String, HashMap<String, String>>,
}

impl ConfigFile {
    /// 生成错误提示用的分组列表；无分组时返回本地化的“无”。
    /// 排序是为了让同一份配置每次提示的顺序稳定，便于用户对照。
    fn profile_names(&self) -> String {
        if self.profiles.is_empty() {
            return tr!("no_profiles");
        }
        let mut names: Vec<&str> = self.profiles.keys().map(String::as_str).collect();
        names.sort_unstable();
        names.join(", ")
    }
}

/// 读取并选择分组后的配置。
struct AppConfig {
    path: PathBuf,
    file: ConfigFile,
    profile: Option<String>,
}

impl AppConfig {
    /// 读取配置文件并确定当前分组。
    ///
    /// 分组选择规则：
    /// - `-p/--profile` 或环境变量 `GIT_TOOL_PROFILE` 显式指定时优先；
    /// - 未指定且文件中只有一个分组时自动使用该分组；
    /// - 存在多个分组但未指定时保持“未选择”，只有真正需要文件中的值时才
    ///   在错误信息里提示用户用 `-p` 指定，避免影响纯命令行用法。
    fn load(matches: &ArgMatches) -> AppConfig {
        let path = env_file_path(matches);
        // 文件不存在时按空配置处理，让错误信息聚焦到“缺少哪个配置”；
        // 其他读取错误（如权限不足、格式错误）直接报错，避免掩盖真实问题。
        let file = match read_config_file(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => ConfigFile::default(),
            Err(e) => fail(tr!("err_env_file_read", path.display(), e)),
        };

        let requested = matches
            .get_one::<String>("profile")
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());

        let profile = match requested {
            Some(name) => {
                if !file.profiles.contains_key(&name) {
                    // 指定了不存在的分组属于明确错误，直接终止并列出可用分组。
                    let message = tr_fmt(
                        translate("err_profile_not_found"),
                        &[name, path.display().to_string(), file.profile_names()],
                    );
                    fail(message);
                }
                Some(name)
            }
            None if file.profiles.len() == 1 => file.profiles.keys().next().cloned(),
            None => None,
        };

        AppConfig {
            path,
            file,
            profile,
        }
    }

    /// 按“当前分组 > 顶层共享配置”的顺序读取配置项。
    /// 分组内没有的键会回退到顶层，方便把提交身份等公共项只写一次。
    fn get(&self, key: &str) -> Option<&str> {
        self.get_with_source(key).map(|(value, _)| value)
    }

    /// 读取配置项并同时返回其来源（当前分组或顶层共享区），用于校验令牌绑定范围。
    fn get_with_source(&self, key: &str) -> Option<(&str, SettingSource)> {
        if let Some(name) = &self.profile {
            if let Some(value) = self
                .file
                .profiles
                .get(name)
                .and_then(|values| values.get(key))
            {
                return Some((value.as_str(), SettingSource::ConfigProfile(name.clone())));
            }
        }
        self.file
            .shared
            .get(key)
            .map(|value| (value.as_str(), SettingSource::ConfigShared))
    }

    /// 获取某个配置分组所绑定的 `GITLAB_BASE_URL`（分组内优先，否则回退到顶层共享区）。
    fn profile_bound_base_url(&self, profile_name: &str) -> Option<&str> {
        self.file
            .profiles
            .get(profile_name)
            .and_then(|values| values.get("GITLAB_BASE_URL"))
            .or_else(|| self.file.shared.get("GITLAB_BASE_URL"))
            .map(String::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
    }
}

/// 配置项的实际来源，用于防止来自某站点的令牌被意外发送到另一站点。
#[derive(Debug, Clone, PartialEq, Eq)]
enum SettingSource {
    CommandLine,
    EnvVar,
    ConfigProfile(String),
    ConfigShared,
}

impl SettingSource {
    fn display_label(&self) -> String {
        match self {
            SettingSource::CommandLine => tr!("source_cli"),
            SettingSource::EnvVar => tr!("source_env"),
            SettingSource::ConfigProfile(name) => tr!("source_profile", name),
            SettingSource::ConfigShared => tr!("source_shared"),
        }
    }
}

/// 读取 INI 风格的分组配置文件。
///
/// 语法示例：
/// ```ini
/// GITLAB_COMMIT_USER_NAME=公共作者
///
/// [work]
/// GITLAB_BASE_URL=https://gitlab.example.com
/// GITLAB_ACCESS_TOKEN=xxx
/// ```
///
/// 规则：
/// - `[分组名]` 开始一个分组，分组前的键作为顶层共享配置；
/// - 忽略空行和整行 `#` 注释，兼容 `export KEY=VALUE`；
/// - 去掉值两端的单/双引号，不做变量展开；
/// - 同名键后出现的覆盖先出现的，同名分组会合并。
fn read_config_file(path: &Path) -> std::io::Result<ConfigFile> {
    let content = fs::read_to_string(path)?;
    let mut file = ConfigFile::default();
    let mut current: Option<String> = None;

    for (index, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        // 分组头必须独占一行，形如 `[work]`。
        if let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let name = inner.trim();
            if name.is_empty() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    tr!("err_empty_profile", index + 1),
                ));
            }
            file.profiles.entry(name.to_string()).or_default();
            current = Some(name.to_string());
            continue;
        }

        // 兼容 shell 中常见的 `export KEY=VALUE` 写法，方便用户直接 source 该文件。
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }

        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .unwrap_or(value)
            .to_string();

        match &current {
            Some(name) => {
                // 正常流程中分组头已插入；用 entry 兼容重复分组头等边界情况。
                file.profiles
                    .entry(name.clone())
                    .or_default()
                    .insert(key.to_string(), value);
            }
            None => {
                file.shared.insert(key.to_string(), value);
            }
        }
    }

    Ok(file)
}

/// 令牌展示脱敏：只保留前 4 位和后 3 位，避免日志/终端记录完整凭证。
/// 长度不足 8 位时无法安全保留片段，整体以 `****` 代替。
fn mask_token(token: &str) -> String {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() < 8 {
        return "****".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 3..].iter().collect();
    format!("{}***{}", head, tail)
}

/// 配置文件路径：`-e/--env-file` 优先，否则使用用户目录的默认路径。
fn env_file_path(matches: &ArgMatches) -> PathBuf {
    matches
        .get_one::<String>("env_file")
        .map(PathBuf::from)
        .unwrap_or_else(default_env_file)
}

/// 按优先级解析必填配置并返回其来源：
/// 1. 命令行参数
/// 2. 进程环境变量（由 clap 的 `.env(...)` 自动注入为参数值）
/// 3. 当前分组，最后回退到顶层共享配置
///
/// 都缺失时直接终止程序，避免带着空值继续请求导致难以理解的错误。
fn resolve_required_with_source(
    matches: &ArgMatches,
    config: &AppConfig,
    arg_id: &str,
    env_key: &str,
) -> (String, SettingSource) {
    if let Some(value) = matches
        .get_one::<String>(arg_id)
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
    {
        let source = match matches.value_source(arg_id) {
            Some(ValueSource::EnvVariable) => SettingSource::EnvVar,
            _ => SettingSource::CommandLine,
        };
        return (value.to_string(), source);
    }

    if let Some((value, source)) = config.get_with_source(env_key) {
        let value = value.trim();
        if !value.is_empty() {
            return (value.to_string(), source);
        }
    }

    let message = tr_fmt(
        translate("err_setting_missing"),
        &[
            env_key.to_string(),
            config.path.display().to_string(),
            config.file.profile_names(),
        ],
    );
    fail(message)
}

/// 解析可选配置：进程环境变量优先，其次是当前分组/顶层共享配置。
fn resolve_optional(config: &AppConfig, env_key: &str) -> Option<String> {
    std::env::var(env_key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .or_else(|| {
            config
                .get(env_key)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        })
}

/// 解析 GitLab 实例地址及其来源，优先级见 [`resolve_required_with_source`]。
fn resolve_gitlab_base(matches: &ArgMatches, config: &AppConfig) -> (String, SettingSource) {
    resolve_required_with_source(matches, config, "gitlab_base", "GITLAB_BASE_URL")
}

/// 解析 GitLab 访问令牌及其来源，优先级见 [`resolve_required_with_source`]。
fn resolve_access_token(matches: &ArgMatches, config: &AppConfig) -> (String, SettingSource) {
    resolve_required_with_source(
        matches,
        config,
        "gitlab_access_token",
        "GITLAB_ACCESS_TOKEN",
    )
}

/// 校验并解析 GitLab 实例地址，防止协议异常、authority 伪装或查询/片段注入。
fn parse_gitlab_base_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    let url = Url::parse(trimmed).map_err(|e| tr!("err_invalid_gitlab_url", trimmed, e))?;

    if !matches!(url.scheme(), "http" | "https") {
        return Err(tr!(
            "err_invalid_gitlab_url",
            trimmed,
            format!("unsupported scheme '{}'", url.scheme())
        ));
    }
    if url.host().is_none() || !url.origin().is_tuple() {
        return Err(tr!("err_invalid_gitlab_url", trimmed, "missing host"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(tr!(
            "err_invalid_gitlab_url",
            trimmed,
            "userinfo is not allowed"
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(tr!(
            "err_invalid_gitlab_url",
            trimmed,
            "query or fragment is not allowed"
        ));
    }

    Ok(url)
}

/// 严格判断两个 URL 是否同源（协议、规范化主机名与有效端口完全一致）。
fn is_same_origin(a: &Url, b: &Url) -> bool {
    a.origin().is_tuple() && a.origin() == b.origin()
}

/// 构造 GitLab 项目列表 API URL，并确保组 ID 无法篡改路径、查询或目标站点。
fn build_projects_api_url(base_url: &Url, group_id: &str) -> Result<Url, String> {
    let group_id = group_id.trim();
    if group_id.is_empty()
        || group_id == "."
        || group_id == ".."
        || group_id.contains("..")
        || group_id
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '/' | '\\' | '?' | '#'))
    {
        return Err(tr!("err_invalid_gitlab_group", group_id));
    }

    let raw_api_url = format!(
        "{}/api/v4/groups/{}/projects",
        base_url.as_str().trim_end_matches('/'),
        group_id
    );
    let api_url =
        Url::parse(&raw_api_url).map_err(|e| tr!("err_invalid_gitlab_url", raw_api_url, e))?;
    if !is_same_origin(base_url, &api_url) {
        return Err(tr!(
            "err_invalid_gitlab_url",
            raw_api_url,
            "origin mismatch"
        ));
    }

    Ok(api_url)
}

/// 校验 `GITLAB_BASE_URL` 与 `GITLAB_ACCESS_TOKEN` 的来源绑定关系，
/// 防止将某站点配置分组或环境变量中的令牌意外发送到另一个站点。
fn validate_token_binding(
    base_url: &Url,
    base_source: &SettingSource,
    token_source: &SettingSource,
    config: &AppConfig,
    env_base_url: Option<&str>,
) -> Result<(), String> {
    // 同一来源（同为命令行、同为环境变量、同一配置分组或同为顶层共享区）天然匹配。
    if base_source == token_source {
        return Ok(());
    }

    // 用户本次在命令行显式传入 -k，视为明确指定用于当前目标。
    if *token_source == SettingSource::CommandLine {
        return Ok(());
    }

    let matches_bound_url = |bound_raw: Option<&str>| -> bool {
        bound_raw
            .and_then(|raw| parse_gitlab_base_url(raw).ok())
            .map(|bound_url| is_same_origin(&bound_url, base_url))
            .unwrap_or(false)
    };

    let allowed = match token_source {
        SettingSource::CommandLine => true,
        // 令牌来自配置分组：目标站点必须与该分组绑定的 GITLAB_BASE_URL 同源。
        SettingSource::ConfigProfile(profile_name) => {
            matches_bound_url(config.profile_bound_base_url(profile_name))
        }
        // 令牌来自顶层共享区：目标站点必须与顶层共享区的 GITLAB_BASE_URL 同源，
        // 防止分组覆写 GITLAB_BASE_URL 后误用顶层旧令牌。
        SettingSource::ConfigShared => {
            let shared_url = config
                .file
                .shared
                .get("GITLAB_BASE_URL")
                .map(String::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty());
            matches_bound_url(shared_url)
        }
        // 令牌来自环境变量：仅允许搭配命令行 -l 且环境变量未绑定其他站点；
        // 不允许环境变量令牌静默覆盖配置分组/共享区中的站点请求。
        SettingSource::EnvVar => match base_source {
            SettingSource::CommandLine => {
                let env_base = env_base_url.map(str::trim).filter(|v| !v.is_empty());
                match env_base {
                    None => true,
                    Some(raw) => matches_bound_url(Some(raw)),
                }
            }
            SettingSource::EnvVar => true,
            SettingSource::ConfigProfile(_) | SettingSource::ConfigShared => false,
        },
    };

    if allowed {
        Ok(())
    } else {
        Err(tr!(
            "err_token_source_mismatch",
            base_source.display_label(),
            token_source.display_label()
        ))
    }
}

/// 跨源重定向拦截错误：用于阻断 `reqwest` 将 `PRIVATE-TOKEN` 转发到其他站点或降级协议。
#[derive(Debug)]
struct CrossOriginRedirectError {
    from: String,
    to: String,
}

impl fmt::Display for CrossOriginRedirectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "blocked cross-origin redirect from {} to {}",
            self.from, self.to
        )
    }
}

impl StdError for CrossOriginRedirectError {}

/// 移除 URL 中的凭证、查询参数和片段，仅保留安全可展示的来源与路径。
fn sanitize_url_for_display(url: &Url) -> String {
    let mut sanitized = url.clone();
    let _ = sanitized.set_username("");
    let _ = sanitized.set_password(None);
    sanitized.set_query(None);
    sanitized.set_fragment(None);
    sanitized.to_string()
}

/// 构造仅允许同源重定向的策略：
/// `reqwest` 默认只对 `Authorization`/`Cookie` 等标准头做跨源剥离，不会剥离
/// GitLab 使用的自定义头 `PRIVATE-TOKEN`；此处在发往不同协议、主机或端口前直接阻断。
fn build_same_origin_redirect_policy(expected_url: &Url) -> redirect::Policy {
    let expected_origin = expected_url.origin();
    let expected_display = sanitize_url_for_display(expected_url);

    redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("too many redirects");
        }
        if attempt.url().origin().is_tuple() && attempt.url().origin() == expected_origin {
            attempt.follow()
        } else {
            let from = attempt
                .previous()
                .first()
                .map(sanitize_url_for_display)
                .unwrap_or_else(|| expected_display.clone());
            let to = sanitize_url_for_display(attempt.url());
            attempt.error(CrossOriginRedirectError { from, to })
        }
    })
}

/// 构造带同源重定向保护的 GitLab HTTP 客户端。
fn build_gitlab_client(expected_url: &Url) -> Result<Client, reqwest::Error> {
    Client::builder()
        .redirect(build_same_origin_redirect_policy(expected_url))
        .build()
}

/// 从 `reqwest::Error` 错误链中提取跨源重定向拦截错误，以便输出明确的本地化提示。
fn find_cross_origin_redirect_error<'a>(
    err: &'a (dyn StdError + 'static),
) -> Option<&'a CrossOriginRedirectError> {
    let mut current: Option<&'a (dyn StdError + 'static)> = Some(err);
    while let Some(e) = current {
        if let Some(redirect_err) = e.downcast_ref::<CrossOriginRedirectError>() {
            return Some(redirect_err);
        }
        current = e.source();
    }
    None
}

/// 构造脱敏标记的 `PRIVATE-TOKEN` 请求头值。
fn build_private_token_header(token: &str) -> Result<HeaderValue, String> {
    let mut header =
        HeaderValue::from_str(token).map_err(|_| tr!("err_invalid_token_header"))?;
    header.set_sensitive(true);
    Ok(header)
}

async fn init_repo(sub_matches: &ArgMatches) {
    // 配置只读取一次，后续所有键都从同一份快照解析，避免文件在运行中被修改
    // 导致不同配置项来自不同分组。
    let config = AppConfig::load(sub_matches);
    let (gitlab_base, gitlab_base_source) = resolve_gitlab_base(sub_matches, &config);
    // 组 ID 只能由命令行实时传入，clap 的 required 已保证此处一定有值。
    let gitlab_repo_group = sub_matches
        .get_one::<String>("gitlab_repo_group")
        .unwrap_or_else(|| fail(tr!("err_gitlab_group")));
    let (gitlab_access_token, token_source) = resolve_access_token(sub_matches, &config);

    let base_url = parse_gitlab_base_url(&gitlab_base).unwrap_or_else(|msg| fail(msg));
    let env_base_url = std::env::var("GITLAB_BASE_URL").ok();
    validate_token_binding(
        &base_url,
        &gitlab_base_source,
        &token_source,
        &config,
        env_base_url.as_deref(),
    )
    .unwrap_or_else(|msg| fail(msg));
    let api_url =
        build_projects_api_url(&base_url, gitlab_repo_group).unwrap_or_else(|msg| fail(msg));
    let token_header =
        build_private_token_header(&gitlab_access_token).unwrap_or_else(|msg| fail(msg));

    let commit_user_name = resolve_optional(&config, "GITLAB_COMMIT_USER_NAME");
    let commit_user_email = resolve_optional(&config, "GITLAB_COMMIT_USER_EMAIL");
    let directory = sub_matches
        .get_one::<String>("directory")
        .unwrap_or_else(|| fail(tr!("err_directory")));
    // 克隆成功后逐个切换分支；-b 支持逗号分隔多个分支。
    let branches: Vec<String> = sub_matches
        .get_many::<String>("branches")
        .unwrap_or_default()
        .map(|branch| branch.to_string())
        .collect();
    if let Some(profile) = &config.profile {
        outln!("{}", tr!("init_profile", profile));
    }
    outln!("{}", tr!("init_gitlab", gitlab_base));
    outln!("{}", tr!("init_gitlab_group", gitlab_repo_group));
    // 日志中只显示脱敏后的令牌，防止完整凭证进入终端记录或 CI 日志。
    outln!(
        "{}",
        tr!("init_gitlab_token", mask_token(&gitlab_access_token))
    );

    // 限制客户端仅允许同源重定向，避免 PRIVATE-TOKEN 在跨站点/降级重定向时泄露。
    let client =
        build_gitlab_client(&base_url).unwrap_or_else(|e| fail(tr!("err_client", e)));
    outln!("{}", tr!("request_url", api_url));
    let response = client
        .get(api_url.clone())
        .header("PRIVATE-TOKEN", token_header)
        .send()
        .await
        .unwrap_or_else(|e| {
            if let Some(redirect_err) = find_cross_origin_redirect_error(&e) {
                fail(tr!(
                    "err_cross_origin_redirect",
                    redirect_err.from,
                    redirect_err.to
                ));
            }
            fail(tr!("err_request", e))
        });

    if !is_same_origin(&base_url, response.url()) {
        fail(tr!(
            "err_cross_origin_redirect",
            sanitize_url_for_display(&api_url),
            sanitize_url_for_display(response.url())
        ));
    }

    let status = response.status();
    outln!("{}", tr!("http_status", status));
    let body = response
        .text()
        .await
        .unwrap_or_else(|e| fail(tr!("err_read_body", e)));
    outln!("{}", tr!("response_body", body));

    // 非 JSON 响应（例如代理返回 HTML 错误页）时提示 HTTP 状态和解析错误，
    // 便于定位地址、令牌或代理配置问题。
    let res: Value = serde_json::from_str(&body)
        .unwrap_or_else(|e| fail(tr!("err_response_not_json", status.as_u16(), e)));

    // GitLab 的常见错误响应形如 {"message": "401 Unauthorized"}，
    // 直接提取 message/error，避免只显示一句笼统的失败提示。
    if res.is_object() {
        if let Some(error) = res.get("message").or_else(|| res.get("error")) {
            let detail = error
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| error.to_string());
            fail(tr!("err_gitlab_api", status.as_u16(), detail));
        }
    }

    let projects: Vec<Project> =
        serde_json::from_value(res).unwrap_or_else(|e| fail(tr!("err_parse_projects", e)));

    for project in projects {
        let repo_path = format!(
            "{}/{}",
            project.description.unwrap_or_default(),
            project.path_with_namespace
        );
        outln!("=========================================================");
        outln!("{}", tr!("cloning_repo", repo_path));
        let cloned = run_git(
            &std::path::PathBuf::from(directory.clone()),
            &["clone", &project.ssh_url_to_repo],
        );

        // 只有克隆成功后才设置本地提交身份；仓库已存在导致 clone 失败时不覆盖
        // 用户已有配置。身份只写入该仓库的 .git/config，不修改全局配置。
        if cloned {
            if let Some(repo_name) = repo_dir_name(&project.ssh_url_to_repo) {
                let repo_path = std::path::PathBuf::from(directory.as_str()).join(repo_name);
                apply_commit_identity(
                    &repo_path,
                    commit_user_name.as_deref(),
                    commit_user_email.as_deref(),
                );

                for branch in &branches {
                    run_git(&repo_path, &["checkout", branch.as_str()]);
                }
            }
        }
    }

    outln!("{}", tr!("init_done"));
}

async fn update_repo(sub_matches: &ArgMatches) {
    let directory = sub_matches
        .get_one::<String>("directory")
        .unwrap_or_else(|| fail(tr!("err_directory")));
    let branches = sub_matches
        .get_many::<String>("branches")
        .unwrap_or_default()
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    outln!("{}", tr!("updating_branches", format!("{:?}", branches)));
    outln!("{}", tr!("updating_directory", directory));

    let repo_path = std::path::PathBuf::from(directory);

    let entries = fs::read_dir(&repo_path)
        .unwrap_or_else(|e| fail(tr!("err_read_dir", repo_path.display(), e)));

    for entry in entries {
        // 单个目录项读取失败不应中断整个批处理，提示后继续处理其他仓库。
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                errln!("⚠️  {}", tr!("err_read_entry", e));
                continue;
            }
        };
        let path = entry.path();
        if path.is_dir() && path.join(".git").exists() {
            outln!("=========================================================");
            outln!("{}", tr!("checking_repo", path.display()));
            process_repo(&path, &branches, &None);
        } else {
            outln!("{}", tr!("not_git_repo", path.display()));
        }
    }
}

fn process_repo(
    repo_path: &std::path::Path,
    target_branches: &Vec<String>,
    remote: &Option<String>,
) {
    let branches = get_branches(repo_path);

    for branch in target_branches {
        let short = branch.strip_prefix("origin/").unwrap_or(branch);
        if !branches.iter().any(|b| b.as_str() == short) {
            outln!("{}", tr!("branch_not_found", repo_path.display(), branch));
            continue;
        }
        outln!("{}", tr!("checking_branch", branch));

        run_git(repo_path, &["checkout", branch]);
        outln!("--------------------------------------------------------------");
        run_git(repo_path, &["pull", "origin", branch]);
        outln!("========================================================\r\n");
    }
}

fn get_branches(repo_path: &std::path::Path) -> Vec<String> {
    let output = ProcessCommand::new("git")
        .args(&["branch", "-a"])
        .current_dir(repo_path)
        .output()
        .unwrap_or_else(|e| fail(tr!("err_git_branch", e)));

    // 命令能启动但返回非零通常说明目录不是有效仓库或 git 权限异常；
    // 把 stderr 一起带上，避免用户只看到“失败”却不知道原因。
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        fail(tr!(
            "err_git_branch_status",
            repo_path.display(),
            stderr.trim()
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);

    stdout
        .lines()
        .filter_map(|line| {
            let name = line.trim().trim_start_matches("* ").trim();
            // Skip the remote HEAD symbolic ref ("remotes/origin/HEAD -> origin/master").
            // Normalize "remotes/origin/dev" to "dev" so it matches a plain -b dev request.
            if name.is_empty() || name.contains(" -> ") {
                return None;
            }
            Some(
                name.strip_prefix("remotes/origin/")
                    .unwrap_or(name)
                    .to_string(),
            )
        })
        .collect()
}

/// 从仓库 URL 推断 `git clone` 生成的目录名。
/// 同时兼容 `git@host:group/repo.git` 和 `https://host/group/repo.git`。
fn repo_dir_name(url: &str) -> Option<&str> {
    url.trim_end_matches('/')
        .rsplit('/')
        .next()
        .map(|name| name.strip_suffix(".git").unwrap_or(name))
        .filter(|name| !name.is_empty())
}

/// 把分组中的提交身份写入指定仓库的本地配置。
///
/// 只修改该仓库的 `.git/config`，避免污染用户的全局 git 配置；
/// 名称和邮箱都是可选项，配置了哪个就设置哪个。
fn apply_commit_identity(repo_path: &Path, name: Option<&str>, email: Option<&str>) {
    if name.is_none() && email.is_none() {
        return;
    }

    outln!(
        "{}",
        tr!(
            "setting_git_identity",
            name.unwrap_or("-"),
            email.unwrap_or("-")
        )
    );

    if let Some(name) = name {
        run_git(repo_path, &["config", "user.name", name]);
    }
    if let Some(email) = email {
        run_git(repo_path, &["config", "user.email", email]);
    }
}

/// 运行 git 命令并返回是否成功，便于调用方只在成功时执行后续操作。
fn run_git(repo_path: &std::path::Path, args: &[&str]) -> bool {
    outln!(
        "{}",
        tr!("running_git", args.join(" "), repo_path.display())
    );

    // 启动失败（例如未安装 git）时提示并返回 false，
    // 让批处理按“该仓库失败”继续处理其他仓库。
    let mut child = match ProcessCommand::new("git")
        .args(args)
        .current_dir(repo_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            errln!("❌ {}", tr!("err_run_git", e));
            return false;
        }
    };

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            if let Ok(line) = line {
                outln!("📥 {}", line);
            }
        }
    }

    if let Some(stderr) = child.stderr.take() {
        let reader = BufReader::new(stderr);
        for line in reader.lines() {
            if let Ok(line) = line {
                errln!("⚠️  {}", line);
            }
        }
    }

    let status = match child.wait() {
        Ok(status) => status,
        Err(e) => {
            errln!("❌ {}", tr!("err_wait_git", e));
            return false;
        }
    };
    outln!(
        "✅ {}",
        tr!("git_done", args.join(" "), status.code().unwrap_or(-1))
    );
    status.success()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    fn make_config(
        shared: &[(&str, &str)],
        profiles: &[(&str, &[(&str, &str)])],
        selected: Option<&str>,
    ) -> AppConfig {
        let mut file = ConfigFile::default();
        for (k, v) in shared {
            file.shared.insert((*k).to_string(), (*v).to_string());
        }
        for (name, entries) in profiles {
            let mut map = HashMap::new();
            for (k, v) in *entries {
                map.insert((*k).to_string(), (*v).to_string());
            }
            file.profiles.insert((*name).to_string(), map);
        }
        AppConfig {
            path: PathBuf::from(".git-tool-env"),
            file,
            profile: selected.map(str::to_string),
        }
    }

    #[test]
    fn parse_gitlab_base_url_validates_scheme_userinfo_and_query() {
        assert!(parse_gitlab_base_url("https://gitlab.example.com").is_ok());
        assert!(parse_gitlab_base_url("https://gitlab.example.com/").is_ok());
        assert!(parse_gitlab_base_url("https://gitlab.example.com:8443/gitlab").is_ok());
        assert!(parse_gitlab_base_url("http://127.0.0.1:8080").is_ok());

        assert!(parse_gitlab_base_url("https://gitlab.example.com@evil.com").is_err());
        assert!(parse_gitlab_base_url("https://user:pass@gitlab.example.com").is_err());
        assert!(parse_gitlab_base_url("ftp://gitlab.example.com").is_err());
        assert!(parse_gitlab_base_url("file:///etc/passwd").is_err());
        assert!(parse_gitlab_base_url("https://gitlab.example.com?x=1").is_err());
        assert!(parse_gitlab_base_url("https://gitlab.example.com#frag").is_err());
    }

    #[test]
    fn build_projects_api_url_blocks_traversal_and_preserves_valid_groups() {
        let base = parse_gitlab_base_url("https://gitlab.example.com/").unwrap();
        let api = build_projects_api_url(&base, "123").unwrap();
        assert_eq!(
            api.as_str(),
            "https://gitlab.example.com/api/v4/groups/123/projects"
        );

        let encoded = build_projects_api_url(&base, "parent%2Fchild").unwrap();
        assert_eq!(
            encoded.as_str(),
            "https://gitlab.example.com/api/v4/groups/parent%2Fchild/projects"
        );

        assert!(build_projects_api_url(&base, "../other").is_err());
        assert!(build_projects_api_url(&base, "123/projects").is_err());
        assert!(build_projects_api_url(&base, "123?foo=bar").is_err());
        assert!(build_projects_api_url(&base, "123#frag").is_err());
        assert!(build_projects_api_url(&base, "   ").is_err());
    }

    #[test]
    fn same_origin_checks_scheme_host_and_port() {
        let base = Url::parse("https://gitlab.example.com/api/v4/groups/1/projects").unwrap();
        let same_default_port =
            Url::parse("https://GITLAB.EXAMPLE.COM:443/api/v4/groups/2/projects").unwrap();
        let diff_host = Url::parse("https://evil.example.com/api/v4/groups/1/projects").unwrap();
        let diff_subdomain =
            Url::parse("https://sub.gitlab.example.com/api/v4/groups/1/projects").unwrap();
        let diff_port =
            Url::parse("https://gitlab.example.com:8443/api/v4/groups/1/projects").unwrap();
        let downgrade = Url::parse("http://gitlab.example.com/api/v4/groups/1/projects").unwrap();

        assert!(is_same_origin(&base, &same_default_port));
        assert!(!is_same_origin(&base, &diff_host));
        assert!(!is_same_origin(&base, &diff_subdomain));
        assert!(!is_same_origin(&base, &diff_port));
        assert!(!is_same_origin(&base, &downgrade));
    }

    #[test]
    fn private_token_header_is_sensitive_and_redacts_errors() {
        let header = build_private_token_header("glpat-secret-value-123").unwrap();
        assert!(header.is_sensitive());

        let err = build_private_token_header("glpat-secret\r\nEvil: 1").unwrap_err();
        assert!(!err.contains("glpat-secret"));
    }

    #[test]
    fn token_binding_allows_safe_pairs_and_blocks_cross_site_mixes() {
        let work_url = parse_gitlab_base_url("https://gitlab.work.com").unwrap();
        let personal_url = parse_gitlab_base_url("https://gitlab.com").unwrap();
        let other_url = parse_gitlab_base_url("https://gitlab.other.com").unwrap();

        let cfg = make_config(
            &[
                ("GITLAB_BASE_URL", "https://gitlab.work.com"),
                ("GITLAB_ACCESS_TOKEN", "shared-work-token"),
            ],
            &[
                (
                    "work",
                    &[
                        ("GITLAB_BASE_URL", "https://gitlab.work.com"),
                        ("GITLAB_ACCESS_TOKEN", "work-token"),
                    ],
                ),
                ("personal", &[("GITLAB_BASE_URL", "https://gitlab.com")]),
                ("team-a", &[("GITLAB_ACCESS_TOKEN", "team-a-token")]),
            ],
            Some("work"),
        );

        // Same source combinations are allowed.
        assert!(
            validate_token_binding(
                &work_url,
                &SettingSource::ConfigProfile("work".into()),
                &SettingSource::ConfigProfile("work".into()),
                &cfg,
                None,
            )
            .is_ok()
        );
        assert!(
            validate_token_binding(
                &other_url,
                &SettingSource::CommandLine,
                &SettingSource::CommandLine,
                &cfg,
                None,
            )
            .is_ok()
        );
        assert!(
            validate_token_binding(
                &other_url,
                &SettingSource::EnvVar,
                &SettingSource::EnvVar,
                &cfg,
                Some("https://gitlab.other.com"),
            )
            .is_ok()
        );

        // Explicit CLI -k is allowed for a profile URL.
        assert!(
            validate_token_binding(
                &personal_url,
                &SettingSource::ConfigProfile("personal".into()),
                &SettingSource::CommandLine,
                &cfg,
                None,
            )
            .is_ok()
        );

        // Profile inheriting shared base URL with its own token is allowed.
        assert!(
            validate_token_binding(
                &work_url,
                &SettingSource::ConfigShared,
                &SettingSource::ConfigProfile("team-a".into()),
                &cfg,
                None,
            )
            .is_ok()
        );

        // CLI -l matching exact same origin as [work] is allowed.
        let work_url_slash = parse_gitlab_base_url("https://gitlab.work.com/").unwrap();
        assert!(
            validate_token_binding(
                &work_url_slash,
                &SettingSource::CommandLine,
                &SettingSource::ConfigProfile("work".into()),
                &cfg,
                None,
            )
            .is_ok()
        );

        // CLI -l with different origin MUST NOT reuse [work] token.
        assert!(
            validate_token_binding(
                &other_url,
                &SettingSource::CommandLine,
                &SettingSource::ConfigProfile("work".into()),
                &cfg,
                None,
            )
            .is_err()
        );

        // Env GITLAB_BASE_URL with different origin MUST NOT reuse [work] token.
        assert!(
            validate_token_binding(
                &other_url,
                &SettingSource::EnvVar,
                &SettingSource::ConfigProfile("work".into()),
                &cfg,
                Some("https://gitlab.other.com"),
            )
            .is_err()
        );

        // [personal] overriding GITLAB_BASE_URL MUST NOT inherit shared token from another site.
        assert!(
            validate_token_binding(
                &personal_url,
                &SettingSource::ConfigProfile("personal".into()),
                &SettingSource::ConfigShared,
                &cfg,
                None,
            )
            .is_err()
        );

        // Stale env GITLAB_ACCESS_TOKEN MUST NOT override a config profile's site.
        assert!(
            validate_token_binding(
                &personal_url,
                &SettingSource::ConfigProfile("personal".into()),
                &SettingSource::EnvVar,
                &cfg,
                None,
            )
            .is_err()
        );

        // CLI -l + env token allowed only when env GITLAB_BASE_URL is unset or matches origin.
        assert!(
            validate_token_binding(
                &other_url,
                &SettingSource::CommandLine,
                &SettingSource::EnvVar,
                &cfg,
                None,
            )
            .is_ok()
        );
        assert!(
            validate_token_binding(
                &other_url,
                &SettingSource::CommandLine,
                &SettingSource::EnvVar,
                &cfg,
                Some("https://gitlab.work.com"),
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn same_origin_redirect_is_followed_and_keeps_token() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            // First request: 302 same-origin redirect.
            let (mut stream1, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let _ = stream1.read(&mut buf).await.unwrap();
            let resp1 = "HTTP/1.1 302 Found\r\nLocation: /api/v4/groups/123/projects?final=1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            stream1.write_all(resp1.as_bytes()).await.unwrap();
            drop(stream1);

            // Second request: verify token header is present and respond 200.
            let (mut stream2, _) = listener.accept().await.unwrap();
            let n = stream2.read(&mut buf).await.unwrap();
            let req2 = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
            assert!(req2.contains("private-token: glpat-same-origin"));
            let resp2 = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]";
            stream2.write_all(resp2.as_bytes()).await.unwrap();
        });

        let base_url = Url::parse(&format!("http://{}", addr)).unwrap();
        let api_url = build_projects_api_url(&base_url, "123").unwrap();
        let client = Client::builder()
            .no_proxy()
            .redirect(build_same_origin_redirect_policy(&base_url))
            .build()
            .unwrap();
        let token_header = build_private_token_header("glpat-same-origin").unwrap();

        let resp = client
            .get(api_url)
            .header("PRIVATE-TOKEN", token_header)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        assert_eq!(resp.text().await.unwrap(), "[]");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn cross_origin_redirect_is_blocked_and_never_leaks_token() {
        let origin_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin_addr = origin_listener.local_addr().unwrap();

        let target_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target_addr = target_listener.local_addr().unwrap();
        let target_hits = Arc::new(AtomicUsize::new(0));
        let target_hits_clone = Arc::clone(&target_hits);

        // Victim/attacker server on a different origin (different port).
        let target_server = tokio::spawn(async move {
            let _ = tokio::time::timeout(std::time::Duration::from_millis(400), async {
                if let Ok((mut stream, _)) = target_listener.accept().await {
                    target_hits_clone.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf).await;
                    let _ = stream
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]")
                        .await;
                }
            })
            .await;
        });

        // Origin server redirects to the other origin.
        let origin_server = tokio::spawn(async move {
            let (mut stream, _) = origin_listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf).await.unwrap();
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://{}/steal?token_check=1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                target_addr
            );
            stream.write_all(resp.as_bytes()).await.unwrap();
        });

        let base_url = Url::parse(&format!("http://{}", origin_addr)).unwrap();
        let api_url = build_projects_api_url(&base_url, "123").unwrap();
        let client = Client::builder()
            .no_proxy()
            .redirect(build_same_origin_redirect_policy(&base_url))
            .build()
            .unwrap();
        let token_header = build_private_token_header("glpat-super-secret").unwrap();

        let err = client
            .get(api_url)
            .header("PRIVATE-TOKEN", token_header)
            .send()
            .await
            .unwrap_err();

        let redirect_err = find_cross_origin_redirect_error(&err)
            .expect("expected CrossOriginRedirectError in error chain");
        assert!(redirect_err.from.contains(&origin_addr.to_string()));
        assert!(redirect_err.to.contains(&target_addr.to_string()));
        assert!(!redirect_err.to.contains("token_check=1"));

        origin_server.await.unwrap();
        target_server.await.unwrap();
        assert_eq!(
            target_hits.load(Ordering::SeqCst),
            0,
            "cross-origin target server must never receive a request or token"
        );
    }

    #[tokio::test]
    async fn cross_host_and_scheme_redirect_is_blocked() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf).await.unwrap();
            let resp = "HTTP/1.1 301 Moved Permanently\r\nLocation: https://attacker.invalid/collect\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            stream.write_all(resp.as_bytes()).await.unwrap();
        });

        let base_url = Url::parse(&format!("http://{}", addr)).unwrap();
        let api_url = build_projects_api_url(&base_url, "123").unwrap();
        let client = Client::builder()
            .no_proxy()
            .redirect(build_same_origin_redirect_policy(&base_url))
            .build()
            .unwrap();
        let token_header = build_private_token_header("glpat-super-secret").unwrap();

        let err = client
            .get(api_url)
            .header("PRIVATE-TOKEN", token_header)
            .send()
            .await
            .unwrap_err();

        let redirect_err = find_cross_origin_redirect_error(&err)
            .expect("expected CrossOriginRedirectError for cross-host redirect");
        assert_eq!(redirect_err.to, "https://attacker.invalid/collect");
        server.await.unwrap();
    }
}
