//! Offline stand-in, compiled directly for CLI tests and linked by the GUI probe.
use std::{
    io::{self, Read},
    time::Duration,
};
pub const PROMPT: &str = "检查空格与引号 \" & | ^ %PATH% $HOME --option";
pub fn respond() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    if input == "cancel" {
        std::thread::sleep(Duration::from_secs(30));
        return;
    }
    assert!(input == PROMPT || input == "bad-exit");
    assert!(!args.iter().any(|a| a.contains("PATH")));
    let say = |s: &str| println!("{s}");
    eprintln!("not for display");
    match args[0].as_str() {
        "headless" => {
            assert_eq!(
                &args[..6],
                [
                    "headless",
                    "--json",
                    "--permission-mode",
                    "read-only",
                    "--approval-policy",
                    "never"
                ]
            );
            let resume = args.len() > 7;
            if resume {
                assert_eq!(&args[6..], ["--session-id", "session-test", "-"]);
            } else {
                assert_eq!(&args[6..], ["-"]);
            }
            say(r#"{"type":"session","sessionId":"session-test"}"#);
            say(r#"{"type":"thinking","text":"not for display"}"#);
            say(r#"{"type":"tool_result","status":"completed"}"#);
            if resume {
                say(
                    r#"{"type":"final","sessionId":"session-test","reason":{"kind":"completed"},"text":"DSH resume OK"}"#,
                );
            } else {
                say(
                    r#"{"type":"final","sessionId":"session-test","reason":{"kind":"completed"},"text":"DSH OK"}"#,
                );
            }
        }
        "exec" => {
            assert_eq!(
                args,
                [
                    "exec",
                    "--sandbox",
                    "read-only",
                    "--ephemeral",
                    "--json",
                    "-"
                ]
            );
            say(r#"{"type":"thread.started","thread_id":"test"}"#);
            say(r#"{"type":"item.completed","item":{"type":"agent_message","text":"Codex OK"}}"#);
            say(r#"{"type":"turn.completed"}"#);
        }
        "-p" => {
            assert_eq!(
                args,
                [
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
                    "mcp__*"
                ]
            );
            say(r#"{"type":"result","subtype":"success","is_error":false,"result":"Claude OK"}"#);
        }
        _ => panic!("unknown invocation"),
    }
    if input == "bad-exit" {
        std::process::exit(17);
    }
}

#[allow(dead_code)]
fn main() {
    respond();
}
