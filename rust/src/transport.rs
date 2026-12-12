use super::{events, Answer, Mode, Session};
use std::{
    io::Write,
    path::Path,
    process::Stdio,
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Starting,
    Running,
    Tool,
}
#[derive(Default, Clone)]
pub struct Control {
    stop: Arc<AtomicBool>,
    stage: Arc<AtomicU8>,
}
impl Control {
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Release);
    }
    pub fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    pub(crate) fn set(&self, s: Stage) {
        self.stage.store(s as u8, Ordering::Relaxed);
    }
    pub fn stage(&self) -> Stage {
        match self.stage.load(Ordering::Relaxed) {
            1 => Stage::Running,
            2 => Stage::Tool,
            _ => Stage::Starting,
        }
    }
}
const CANCELLED: &str = "已停止本地任务。";
const TIMEOUT: &str = "任务超过 10 分钟，已停止本地进程。";
const EXIT: &str = "引擎异常退出。请核对 CLI 版本、认证及项目权限。";
const PIPE: &str = "未能与引擎完成通信。";
const LIMIT: Duration = Duration::from_secs(600);

/// Blocking API. The desktop invokes this only on a worker thread after submission.
/// All returned errors are static safe-to-present messages, never raw stderr.
pub fn run(
    mode: Mode,
    dir: &Path,
    prompt: &str,
    resume: Option<&Session>,
    ctl: &Control,
) -> Result<Answer, &'static str> {
    if ctl.cancelled() {
        return Err(CANCELLED);
    }
    if prompt.trim().is_empty() || prompt.contains('\0') || prompt.len() > 128 * 1024 {
        return Err("请输入任务，最多 128 KiB。");
    }
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("请填写已有的、可信的项目文件夹绝对路径。");
    }
    let cwd = dir.canonicalize().map_err(|_| "无法访问项目文件夹。")?;
    let mut cmd = mode.command(resume, &cwd)?;
    cmd.current_dir(&cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    }
    if ctl.cancelled() {
        return Err(CANCELLED);
    }
    let mut child = cmd
        .spawn()
        .map_err(|_| "无法启动引擎。请核对官方程序路径或 Node.js 安装。")?;
    #[cfg(windows)]
    let job = match super::job::enroll(&child) {
        Ok(job) => job,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
    };
    thread::scope(|scope| {
        let mut stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        // Concurrent I/O keeps cancel and deadline responsive even on a full pipe.
        let writer = scope.spawn(move || stdin.write_all(prompt.as_bytes()));
        let reader = scope
            .spawn(move || events::parse(mode, stdout, cwd, resume.map(|s| s.id.as_str()), ctl));
        let start = Instant::now();
        let outcome = loop {
            if ctl.cancelled() {
                break Err(CANCELLED);
            }
            if start.elapsed() >= LIMIT {
                break Err(TIMEOUT);
            }
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break Ok(()),
                Ok(Some(_)) | Err(_) => break Err(EXIT),
                Ok(None) => thread::sleep(Duration::from_millis(25)),
            }
        };
        #[cfg(windows)]
        drop(job);
        if outcome.is_err() {
            let _ = child.kill();
        }
        let _ = child.wait();
        let sent = writer.join();
        let parsed = reader.join();
        outcome?;
        sent.map_err(|_| PIPE)?.map_err(|_| PIPE)?;
        parsed.map_err(|_| PIPE)?
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelled_before_runtime_discovery() {
        let c = Control::default();
        c.cancel();
        assert!(matches!(
            run(Mode::DeepSeek, Path::new(""), "hello", None, &c),
            Err(CANCELLED)
        ));
    }
    #[test]
    fn reject_invalid_input() {
        for t in ["", "\0", "  "] {
            assert!(run(Mode::Codex, Path::new(""), t, None, &Control::default()).is_err());
        }
    }
}
