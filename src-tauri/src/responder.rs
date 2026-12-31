use super::*;
use regex::bytes::{Regex, RegexBuilder};
use std::collections::VecDeque;
#[derive(serde::Deserialize)]
pub struct Step {
    expect: String,
    send: String,
    regex: bool,
    sensitive: bool,
}
pub struct Script {
    steps: VecDeque<(Regex, String)>,
    buffer: Vec<u8>,
    started: std::time::Instant,
}
impl Script {
    pub fn new(items: Vec<Step>) -> Result<Self> {
        if items.len() > 16 {
            return Err("最多 16 步".into());
        }
        let mut steps = VecDeque::new();
        for item in items {
            if item.expect.trim().is_empty()
                || item.expect.len() > 512
                || item.send.len() > 2048
                || item.send.chars().any(char::is_control)
            {
                return Err("登录脚本包含无效步骤".into());
            }
            let pattern = if item.regex {
                item.expect
            } else {
                regex::escape(&item.expect)
            };
            let re = RegexBuilder::new(&pattern)
                .case_insensitive(!item.sensitive)
                .size_limit(512 * 1024)
                .dfa_size_limit(512 * 1024)
                .build()
                .map_err(|_| "登录脚本表达式无效")?;
            if re.is_match(b"") {
                return Err("登录提示不能匹配空串".into());
            }
            steps.push_back((re, item.send))
        }
        Ok(Self {
            steps,
            buffer: Vec::new(),
            started: std::time::Instant::now(),
        })
    }
    pub fn cancel(&mut self) {
        self.steps.clear();
        self.buffer.clear()
    }
    pub fn feed(&mut self, data: &[u8]) -> Option<String> {
        if self.steps.is_empty() {
            return None;
        }
        if self.started.elapsed() > Duration::from_secs(60) {
            self.cancel();
            return None;
        }
        self.buffer.extend_from_slice(data);
        if self.steps.front()?.0.is_match(&self.buffer) {
            self.buffer.clear();
            self.started = std::time::Instant::now();
            Some(self.steps.pop_front()?.1 + "\r")
        } else {
            let offset = self.buffer.len().saturating_sub(4096);
            self.buffer.drain(..offset);
            None
        }
    }
}
#[test]
fn prompts() {
    let steps = || {
        serde_json::from_str(r#"[{"expect":"选择:","send":"2","regex":false,"sensitive":true},{"expect":"ready[0-9]","send":"pwd","regex":true,"sensitive":false}]"#).unwrap()
    };
    let mut s = Script::new(steps()).unwrap();
    let b = "选择:".as_bytes();
    assert!(s.feed(&b[..2]).is_none());
    assert_eq!(s.feed(&b[2..]).unwrap(), "2\r");
    assert_eq!(s.feed(b"READY1").unwrap(), "pwd\r");
    assert!(s.feed(b"ready2").is_none());
    let mut s = Script::new(steps()).unwrap();
    s.cancel();
    assert!(s.feed(b).is_none());
}
