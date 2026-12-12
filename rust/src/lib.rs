//! Rust owns the UI and lifecycle, providers own their own tools and authentication.
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

mod events;
#[cfg(windows)]
mod job;
mod transport;
pub use transport::{run, Control, Stage};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    DeepSeek,
    Codex,
    Claude,
}
impl Mode {
    pub const ALL: [Self; 3] = [Self::DeepSeek, Self::Codex, Self::Claude];
    pub fn label(self) -> &'static str {
        match self {
            Self::DeepSeek => "DeepSeek Harness",
            Self::Codex => "OpenAI Codex",
            Self::Claude => "Claude Code",
        }
    }

    fn spec(self) -> (&'static str, &'static str, Option<&'static str>) {
        match self {
            Self::DeepSeek => (
                "RUNDEEP_DSH",
                "dsh.exe",
                Some("@deepseek-ai/dsh/lib/bin.js"),
            ),
            Self::Codex => (
                "RUNDEEP_CODEX",
                "codex.exe",
                Some("@openai/codex/bin/codex.js"),
            ),
            Self::Claude => ("RUNDEEP_CLAUDE", "claude.exe", None),
        }
    }

    fn command(self, resume: Option<&Session>, cwd: &Path) -> Result<Command, &'static str> {
        let (var, exe, npm) = self.spec();
        let runtime = locate(var, exe, npm).ok_or(match self {
            Self::DeepSeek => "未找到 DSH。请配置 RUNDEEP_DSH，指向官方 lib/bin.js 或 dsh.exe。",
            Self::Codex => "未找到 Codex。请配置 RUNDEEP_CODEX，指向官方 codex.exe 或 codex.js。",
            Self::Claude => "未找到 Claude Code。请配置 RUNDEEP_CLAUDE，指向官方 claude.exe。",
        })?;
        let mut cmd = if is_ext(&runtime, "js") {
            let node = locate("RUNDEEP_NODE", "node.exe", None)
                .ok_or("未找到 Node.js。请配置 RUNDEEP_NODE，指向 node.exe。")?;
            let mut c = Command::new(node);
            c.arg(runtime);
            c
        } else {
            Command::new(runtime)
        };
        if let Some(session) = resume {
            if self != Self::DeepSeek || session.workspace != cwd {
                return Err("不能跨目录或跨引擎继续会话。");
            }
        }
        match self {
            Self::DeepSeek => {
                cmd.args([
                    "headless",
                    "--json",
                    "--permission-mode",
                    "read-only",
                    "--approval-policy",
                    "never",
                ]);
                if let Some(session) = resume {
                    cmd.args(["--session-id", &session.id]);
                }
                cmd.arg("-");
            }
            Self::Codex => {
                cmd.args([
                    "exec",
                    "--sandbox",
                    "read-only",
                    "--ephemeral",
                    "--json",
                    "-",
                ]);
            }
            Self::Claude => {
                cmd.args([
                    "-p",
                    "--output-format",
                    "json",
                    "--no-session-persistence",
                    "--restricted",
                    "--permission-mode",
                    "dontAsk",
                    "--tools",
                    "Read,Glob,Grep",
                    "--strict-mcp-config",
                    "--disallowedTools",
                    "mcp__*",
                ]);
            }
        }
        Ok(cmd)
    }
}
pub struct Session {
    workspace: PathBuf,
    id: String,
}
pub struct Answer {
    pub text: String,
    pub session: Option<Session>,
}

fn is_ext(path: &Path, ext: &str) -> bool {
    path.extension()
        .and_then(|v| v.to_str())
        .is_some_and(|v| v.eq_ignore_ascii_case(ext))
}
fn acceptable(path: &Path, npm: bool) -> bool {
    path.is_absolute() && (is_ext(path, "exe") || npm && is_ext(path, "js")) && path.is_file()
}

// No shell, npm command shim, relative PATH entry or implicit CWD lookup.
// A broken explicit override is a hard failure, never fallback to another binary.
fn locate(var: &str, exe: &str, npm: Option<&str>) -> Option<PathBuf> {
    if let Some(v) = env::var_os(var) {
        let path = PathBuf::from(v);
        return acceptable(&path, npm.is_some()).then_some(path);
    }
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path).filter(|d| d.is_absolute()) {
        let bin = dir.join(exe);
        if acceptable(&bin, false) {
            return Some(bin);
        }
        if let Some(js) = npm {
            let script = dir.join("node_modules").join(js);
            if acceptable(&script, true) {
                return Some(script);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_is_deepseek() {
        assert_eq!(Mode::default(), Mode::DeepSeek);
    }
    #[test]
    fn no_non_executable_shims() {
        for p in [
            "dsh.exe",
            "relative/node_modules/cli.js",
            "/tmp/code.cmd",
            "/tmp/code.ps1",
            "/tmp/bin.bat",
        ] {
            assert!(!acceptable(Path::new(p), true));
        }
    }
}
