//! Measures a *new process* to first painted, responsive edit control on Windows.
//! The provider fixtures (smoke mode) never invoke a real runtime.
#[cfg(not(windows))]
fn main() {
    eprintln!("Windows desktop required.");
    std::process::exit(2);
}

#[cfg(windows)]
#[path = "../tests/fixtures/fake.rs"]
mod fake;

#[cfg(windows)]
fn main() {
    if std::env::var_os("RUNDEEP_TEST_PROVIDER").is_some() {
        fake::respond();
        return;
    }
    if let Err(e) = probe::check() {
        eprintln!("FAIL: {e}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod probe {
    use super::fake::PROMPT;
    use std::{
        env,
        path::Path,
        process::Command,
        ptr::{null, null_mut},
        thread::sleep,
        time::{Duration, Instant},
    };
    use windows_sys::{
        core::w,
        Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    };

    unsafe fn find(pid: u32) -> HWND {
        let mut h = null_mut();
        loop {
            h = FindWindowExW(null_mut(), h, w!("RunDeep.Native"), null());
            if h.is_null() {
                return h;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(h, &mut owner);
            if owner == pid {
                return h;
            }
        }
    }
    unsafe fn msg(h: HWND, id: u32, w: usize, l: isize) -> usize {
        let mut result = 0;
        if !h.is_null()
            && SendMessageTimeoutW(h, id, w, l, SMTO_ABORTIFHUNG | SMTO_BLOCK, 250, &mut result)
                != 0
        {
            result
        } else {
            0
        }
    }
    unsafe fn write(h: HWND, id: i32, value: &str) -> bool {
        let v = value.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        msg(GetDlgItem(h, id), WM_SETTEXT, 0, v.as_ptr() as isize) != 0
    }
    unsafe fn read(h: HWND, id: i32) -> String {
        let mut buf = [0u16; 1024];
        let n = msg(
            GetDlgItem(h, id),
            WM_GETTEXT,
            buf.len(),
            buf.as_mut_ptr() as isize,
        );
        String::from_utf16_lossy(&buf[..n.min(buf.len())])
    }
    unsafe fn click(h: HWND, id: i32) {
        msg(GetDlgItem(h, id), BM_CLICK, 0, 0);
    }
    unsafe fn smoke(h: HWND) -> Result<(), String> {
        let temp = env::temp_dir();
        if !write(h, 30, &temp.to_string_lossy()) {
            return Err("cannot select test folder".into());
        }
        for (id, answer) in [
            (20, "DSH OK"),
            (52, "DSH resume OK"),
            (21, "Codex OK"),
            (22, "Claude OK"),
        ] {
            click(h, id);
            if !write(h, 50, PROMPT) {
                return Err("cannot enter test prompt".into());
            }
            click(h, 51);
            let start = Instant::now();
            while read(h, 41) != answer {
                if start.elapsed() > Duration::from_secs(8) {
                    return Err(format!("{answer} not observed; status: {}", read(h, 40)));
                }
                sleep(Duration::from_millis(40));
            }
            println!("fixture: {answer}");
        }
        Ok(())
    }
    fn sample(app: &Path, with_smoke: bool) -> Result<f64, String> {
        let mut command = Command::new(app);
        let fixture = env::current_exe().map_err(|e| e.to_string())?;
        for var in ["RUNDEEP_DSH", "RUNDEEP_CODEX", "RUNDEEP_CLAUDE"] {
            command.env(var, &fixture);
        }
        command.env("RUNDEEP_TEST_PROVIDER", "1");
        let start = Instant::now();
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        // SAFETY: only HWNDs found under this child PID; standard edit messages
        // are marshaled by Windows. The custom readiness message has no pointers.
        let result = unsafe {
            loop {
                if start.elapsed() > Duration::from_secs(8) {
                    break Err("paint/input timeout".into());
                }
                let h = find(child.id());
                if !h.is_null()
                    && msg(h, WM_APP + 4, 0, 0) == 1
                    && write(h, 50, "test")
                    && read(h, 50) == "test"
                {
                    let ms = start.elapsed().as_secs_f64() * 1000.;
                    let ok = if with_smoke { smoke(h) } else { Ok(()) };
                    PostMessageW(h, WM_CLOSE, 0, 0);
                    break ok.map(|()| ms);
                }
                sleep(Duration::from_millis(2));
            }
        };
        let closing = Instant::now();
        while let Ok(None) = child.try_wait() {
            if closing.elapsed() > Duration::from_secs(3) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(result.err().unwrap_or_else(|| "shutdown timeout".into()));
            }
            sleep(Duration::from_millis(10));
        }
        result
    }
    pub(super) fn check() -> Result<(), String> {
        let args: Vec<_> = env::args_os().collect();
        if args.len() != 3 {
            return Err("Usage: probe.exe <path to rundeep.exe> <smoke|1|25>".into());
        }
        let app = Path::new(&args[1]);
        if args[2] == "smoke" {
            return sample(app, true).map(|_| ());
        }
        let count = args[2]
            .to_string_lossy()
            .parse::<usize>()
            .map_err(|_| "expected a sample count")?;
        if !(1..=100).contains(&count) {
            return Err("use 1..100 samples".into());
        }
        let mut times = Vec::new();
        for n in 1..=count {
            let ms = sample(app, false)?;
            println!("{n},{ms:.2}");
            times.push(ms);
        }
        if count >= 20 {
            let first = times[0];
            times.sort_by(f64::total_cmp);
            let p95 = times[(count * 95).div_ceil(100) - 1];
            println!("New process to usable edit (not OS cold boot), n={count}, first={first:.2} ms, P50={:.2} ms, P95={p95:.2} ms",times[count.div_ceil(2)-1]);
            if p95 > 1000. {
                return Err("P95 > 1 second".into());
            }
        }
        Ok(())
    }
}
