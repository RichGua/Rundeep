use super::{Answer, Control, Mode, Session, Stage};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read},
    path::PathBuf,
};

const LINE_LIMIT: u64 = 4 * 1024 * 1024;
const STREAM_LIMIT: u64 = 32 * 1024 * 1024;
const BAD: &str = "引擎响应不完整或协议不匹配，请核对 CLI 版本。";
const FAILED: &str = "引擎未正常完成。请检查官方 CLI 登录、权限和工作目录。";
const LIMIT: &str = "输出超限，请缩小任务范围。";

pub(crate) fn parse(
    mode: Mode,
    input: impl Read,
    cwd: PathBuf,
    expected: Option<&str>,
    ctl: &Control,
) -> Result<Answer, &'static str> {
    let mut source = BufReader::new(input);
    let mut total = 0;
    let mut finished = false;
    let mut text = String::new();
    let mut sid: Option<String> = None;
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = source
            .by_ref()
            .take(LINE_LIMIT + 1)
            .read_until(b'\n', &mut line)
            .map_err(|_| BAD)? as u64;
        if n == 0 {
            break;
        }
        total += n;
        if n > LINE_LIMIT || total > STREAM_LIMIT {
            return Err(LIMIT);
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if finished {
            return Err(BAD);
        }
        let v: Value = serde_json::from_slice(&line).map_err(|_| BAD)?;
        let ty = v["type"].as_str().ok_or(BAD)?;
        ctl.set(Stage::Running);
        match (mode, ty) {
            (_, "error") | (Mode::Codex, "turn.failed") => return Err(FAILED),
            (Mode::DeepSeek, "session") => {
                let id = v["sessionId"].as_str().ok_or(BAD)?;
                if sid.is_some()
                    || !id.starts_with("session-")
                    || id.len() > 128
                    || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    || expected.is_some_and(|s| s != id)
                {
                    return Err(BAD);
                }
                sid = Some(id.to_owned());
            }
            (Mode::DeepSeek, "final") => {
                if sid.is_none() || v["sessionId"].as_str() != sid.as_deref() {
                    return Err(BAD);
                }
                if v["reason"]["kind"] != "completed" {
                    return Err(FAILED);
                }
                text = v["text"].as_str().ok_or(BAD)?.to_owned();
                finished = true;
            }
            (Mode::DeepSeek, "tool_call") | (Mode::Codex, "item.started") => ctl.set(Stage::Tool),
            (Mode::DeepSeek, _) if sid.is_none() => return Err(BAD),
            (Mode::Codex, "item.completed") if v["item"]["type"] == "agent_message" => {
                text = v["item"]["text"].as_str().ok_or(BAD)?.to_owned();
            }
            (Mode::Codex, "turn.completed") => finished = true,
            (Mode::Claude, "result") => {
                if v["subtype"] != "success" || v["is_error"] != false {
                    return Err(FAILED);
                }
                text = v["result"].as_str().ok_or(BAD)?.to_owned();
                finished = true;
            }
            // Never render tool arguments, reasoning, raw diagnostic output or auth data.
            _ => {}
        }
    }
    if !finished || text.trim().is_empty() || text.contains('\0') {
        return Err(BAD);
    }
    Ok(Answer {
        text,
        session: sid.map(|id| Session { workspace: cwd, id }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn decode(m: Mode, s: &str) -> Result<Answer, &'static str> {
        parse(m, s.as_bytes(), "project".into(), None, &Control::default())
    }
    const FIRST: &str = "{\"type\":\"session\",\"sessionId\":\"session-1\"}\n";
    #[test]
    fn dsh_requires_run_completion() {
        for s in [
            r#"{"type":"tool_result","status":"completed"}"#,
            r#"{"type":"final","sessionId":"session-1","reason":{"kind":"cancelled"},"text":"no"}"#,
            r#"{"type":"final","sessionId":"session-2","reason":{"kind":"completed"},"text":"wrong"}"#,
            r#"{"type":"result","output":"old wire"}"#,
        ] {
            assert!(decode(Mode::DeepSeek, &format!("{FIRST}{s}")).is_err());
        }
    }
    #[test]
    fn dsh_ignores_sensitive_events() {
        let data = format!(
            "{FIRST}{}\n{}",
            r#"{"type":"thinking","text":"hidden"}"#,
            r#"{"type":"final","sessionId":"session-1","reason":{"kind":"completed"},"text":"你好"}"#
        );
        let a = decode(Mode::DeepSeek, &data).unwrap();
        assert_eq!(a.text, "你好");
        assert_eq!(a.session.unwrap().id, "session-1");
        assert!(parse(
            Mode::DeepSeek,
            data.as_bytes(),
            "project".into(),
            Some("session-other"),
            &Control::default()
        )
        .is_err());
    }
    #[test]
    fn codex_only_last_completed_message() {
        let data = r#"{"type":"item.completed","item":{"type":"agent_message","text":"progress"}}
{"type":"item.completed","item":{"type":"agent_message","text":"answer"}}
{"type":"turn.completed"}"#;
        assert_eq!(decode(Mode::Codex, data).unwrap().text, "answer");
        assert!(decode(
            Mode::Codex,
            &format!("{data}\n{{\"type\":\"turn.failed\"}}")
        )
        .is_err());
        assert!(decode(Mode::Codex, r#"{"type":"turn.completed"}"#).is_err());
    }
    #[test]
    fn claude_requires_success() {
        for s in [
            r#"{"type":"result","subtype":"success","is_error":true,"result":"no"}"#,
            r#"{"type":"result","subtype":"error_max_turns","is_error":false,"result":"no"}"#,
            "bad JSON",
            "",
        ] {
            assert!(decode(Mode::Claude, s).is_err());
        }
    }
    #[test]
    fn limits_lines() {
        assert!(matches!(
            decode(Mode::Codex, &"x".repeat(LINE_LIMIT as usize + 1)),
            Err(LIMIT)
        ));
    }
}
