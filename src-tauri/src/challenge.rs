use super::*;

pub type Replies = Mutex<HashMap<String, SyncSender<Option<Vec<String>>>>>;
#[derive(serde::Serialize, Clone)]
pub struct Question {
    instructions: String,
    prompts: Vec<String>,
}
struct Conversation<F> {
    ask: F,
    cancelled: bool,
    rounds: u8,
}
impl<F: FnMut(Question) -> Option<Vec<String>>> ssh2::KeyboardInteractivePrompt
    for Conversation<F>
{
    fn prompt<'a>(
        &mut self,
        _: &str,
        instructions: &str,
        prompts: &[ssh2::Prompt<'a>],
    ) -> Vec<String> {
        if prompts.is_empty() || self.cancelled {
            return vec![];
        }
        self.rounds += 1;
        if self.rounds <= 8 && prompts.len() <= 8 {
            let q = Question {
                instructions: instructions.chars().take(500).collect(),
                prompts: prompts
                    .iter()
                    .map(|p| p.text.chars().take(200).collect())
                    .collect(),
            };
            if let Some(result) = (self.ask)(q) {
                if result.len() == prompts.len() {
                    return result;
                }
            }
        }
        self.cancelled = true;
        vec![]
    }
}
fn login(p: Profile, ask: impl FnMut(Question) -> Option<Vec<String>>) -> Result<ssh2::Session> {
    let (session, fp) = routed(p.host, p.port, p.jump.as_ref(), p.proxy.as_ref())?;
    if fp != p.pin {
        return Err("主机指纹已变更，拒绝认证".into());
    }
    let mut dialogue = Conversation {
        ask,
        cancelled: false,
        rounds: 0,
    };
    let auth = session.userauth_keyboard_interactive(&p.user, &mut dialogue);
    if dialogue.cancelled {
        return Err("交互认证已取消或超时".into());
    }
    auth.map_err(err)?;
    if !session.authenticated() {
        return Err("认证未完成".into());
    }
    Ok(session)
}
#[tauri::command]
pub fn answer(replies: State<Replies>, id: String, values: Option<Vec<String>>) -> Result<()> {
    replies
        .lock()
        .map_err(err)?
        .get(&id)
        .ok_or("认证已结束")?
        .try_send(values)
        .map_err(|_| "认证已结束".into())
}
#[tauri::command]
pub async fn interactive(
    pending: State<'_, Pending>,
    replies: State<'_, Replies>,
    id: String,
    profile: Profile,
    test: bool,
    files: bool,
    out: Channel<Question>,
) -> Result<()> {
    let (tx, rx) = sync_channel(1);
    replies.lock().map_err(err)?.insert(id.clone(), tx);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let s = login(profile, |q| {
            out.send(q).ok()?;
            rx.recv_timeout(Duration::from_secs(90)).ok()?
        })?;
        if test && files {
            s.sftp().map_err(err)?;
        }
        Ok::<_, String>(if test { None } else { Some(s) })
    })
    .await;
    replies.lock().map_err(err)?.remove(&id);
    if let Some(session) = result.map_err(err)?? {
        pending.lock().map_err(err)?.insert(id, session);
    }
    Ok(())
}
#[cfg(test)]
pub fn fixture(p: Profile) {
    let mut count = 0;
    let s = login(p, |q| {
        count += 1;
        assert_eq!(q.prompts.len(), 1);
        Some(vec![format!("fixture-{count}")])
    })
    .unwrap();
    assert!(s.authenticated());
    assert_eq!(count, 2)
}
