//! One test process, one isolated set of environment overrides. No real provider.
#[path = "fixtures/fake.rs"]
mod fake;
use rundeep::{run, Control, Mode};
use std::{
    env, fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};

#[test]
fn subprocess_suite() {
    let base = env::temp_dir().join(format!(
        "RunDeep fixture {} {}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&base).unwrap();
    let runtime = base.join("模拟 CLI.exe");
    let other = base.join("other");
    fs::create_dir(&other).unwrap();
    assert!(Command::new("rustc")
        .args(["--edition", "2021", "tests/fixtures/fake.rs", "-o"])
        .arg(&runtime)
        .status()
        .unwrap()
        .success());
    for var in ["RUNDEEP_DSH", "RUNDEEP_CODEX", "RUNDEEP_CLAUDE"] {
        env::set_var(var, &runtime);
    }
    let ctl = Control::default();
    let dsh = run(Mode::DeepSeek, &base, fake::PROMPT, None, &ctl).unwrap();
    assert_eq!(dsh.text, "DSH OK");
    let id = dsh.session.as_ref();
    assert_eq!(
        run(Mode::DeepSeek, &base, fake::PROMPT, id, &ctl)
            .unwrap()
            .text,
        "DSH resume OK"
    );
    assert!(run(Mode::DeepSeek, &other, fake::PROMPT, id, &ctl).is_err());
    assert!(run(Mode::Codex, &base, fake::PROMPT, id, &ctl).is_err());
    assert_eq!(
        run(Mode::Codex, &base, fake::PROMPT, None, &ctl)
            .unwrap()
            .text,
        "Codex OK"
    );
    assert_eq!(
        run(Mode::Claude, &base, fake::PROMPT, None, &ctl)
            .unwrap()
            .text,
        "Claude OK"
    );
    for m in Mode::ALL {
        assert!(run(m, &base, "bad-exit", None, &ctl).is_err());
    }
    let timer = Instant::now();
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(150));
            ctl.cancel();
        });
        assert!(run(Mode::Codex, &base, "cancel", None, &ctl).is_err());
    });
    assert!(timer.elapsed() < Duration::from_secs(4));
    let shim = base.join("fake.cmd");
    fs::write(&shim, "exit /b 37").unwrap();
    env::set_var("RUNDEEP_CLAUDE", &shim);
    assert!(run(Mode::Claude, &base, fake::PROMPT, None, &Control::default()).is_err());
    // Remove only the isolated test directory just created by this test.
    fs::remove_dir_all(base).unwrap();
}
