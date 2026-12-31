use super::*;
use serde::Serialize;

// Fixed, read-only Linux probe. No host, path or shell input is interpolated.
const PROBE: &str = r#"export LC_ALL=C
test -r /proc/stat && test -r /proc/meminfo || exit 1
awk '/^cpu /{print $2,$3,$4,$5,$6,$7,$8,$9;exit}' /proc/stat
awk '/^MemTotal:/{t=$2}/^MemAvailable:/{a=$2}/^SwapTotal:/{s=$2}/^SwapFree:/{f=$2}END{print t,a,s,f}' /proc/meminfo
awk '{print $1}' /proc/loadavg
awk '{print int($1)}' /proc/uptime
awk 'NR>2 && $1!="lo:"{r+=$2;t+=$10}END{printf "%.0f %.0f\n",r,t}' /proc/net/dev
df -Pk / | awk 'END{print $2,$3}'"#;

#[derive(Serialize)]
pub struct Sample {
    cpu: Option<f64>,
    mem: u64,
    available: u64,
    swap: u64,
    free: u64,
    load: f64,
    uptime: u64,
    rx: Option<f64>,
    tx: Option<f64>,
    disk: u64,
    used: u64,
}
struct Counters {
    total: u64,
    idle: u64,
    rx: u64,
    tx: u64,
    at: std::time::Instant,
}
fn parse(raw: &str, prev: &mut Option<Counters>) -> Result<Sample> {
    let fields: Vec<_> = raw.split_whitespace().collect();
    let invalid = "服务器未提供完整的 Linux 指标";
    if fields.len() != 18 {
        return Err(invalid.into());
    }
    let mut nums = [0u64; 18];
    for (i, n) in fields.iter().enumerate() {
        if i != 12 {
            nums[i] = n.parse().map_err(|_| invalid)?
        }
    }
    let load: f64 = fields[12].parse().map_err(|_| invalid)?;
    if !load.is_finite()
        || load < 0.
        || nums[8] == 0
        || nums[9] > nums[8]
        || nums[11] > nums[10]
        || nums[16] == 0
        || nums[17] > nums[16]
    {
        return Err(invalid.into());
    }
    let cur = Counters {
        total: nums[..8]
            .iter()
            .try_fold(0u64, |s, n| s.checked_add(*n))
            .ok_or(invalid)?,
        idle: nums[3] + nums[4],
        rx: nums[14],
        tx: nums[15],
        at: std::time::Instant::now(),
    };
    let mut sample = Sample {
        cpu: None,
        mem: nums[8],
        available: nums[9],
        swap: nums[10],
        free: nums[11],
        load,
        uptime: nums[13],
        rx: None,
        tx: None,
        disk: nums[16],
        used: nums[17],
    };
    if let Some(old) = prev {
        let dt = cur.at.duration_since(old.at).as_secs_f64().max(0.001);
        let ticks = cur.total.saturating_sub(old.total);
        if ticks > 0 && cur.idle >= old.idle {
            sample.cpu =
                Some(100. * ticks.saturating_sub(cur.idle - old.idle) as f64 / ticks as f64)
        }
        sample.rx = cur.rx.checked_sub(old.rx).map(|n| n as f64 / dt);
        sample.tx = cur.tx.checked_sub(old.tx).map(|n| n as f64 / dt);
    }
    *prev = Some(cur);
    Ok(sample)
}
fn read_sample(session: &ssh2::Session, prev: &mut Option<Counters>) -> Result<Sample> {
    let mut ch = session.channel_session().map_err(err)?;
    ch.exec(PROBE).map_err(err)?;
    let mut output = String::new();
    (&mut ch)
        .take(2048)
        .read_to_string(&mut output)
        .map_err(err)?;
    if output.len() == 2048 {
        return Err("采样结果过大".into());
    }
    parse(&output, prev)
}
pub type Watches = Mutex<HashMap<String, Sender<()>>>;
#[tauri::command]
pub fn stop_monitor(state: State<Watches>, pending: State<Pending>, id: String) -> Result<()> {
    let session = {
        let mut watches = state.lock().map_err(err)?;
        watches.remove(&id);
        pending.lock().map_err(err)?.remove(&id)
    };
    if let Some(session) = session {
        tauri::async_runtime::spawn_blocking(move || drop(session));
    }
    Ok(())
}
#[tauri::command]
pub async fn monitor(
    state: State<'_, Watches>,
    pending: State<'_, Pending>,
    id: String,
    out: Channel<Sample>,
) -> Result<()> {
    let (tx, rx) = channel();
    let session = {
        let mut watches = state.lock().map_err(err)?;
        let session = take(pending, &id)?;
        watches.insert(id.clone(), tx);
        session
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        session.set_timeout(6000);
        let mut prev = None;
        loop {
            if matches!(rx.try_recv(), Err(TryRecvError::Disconnected)) {
                break;
            }
            out.send(read_sample(&session, &mut prev)?).map_err(err)?;
            if !matches!(
                rx.recv_timeout(Duration::from_secs(3)),
                Err(RecvTimeoutError::Timeout)
            ) {
                break;
            }
        }
        Ok(())
    })
    .await;
    state.lock().map_err(err)?.remove(&id);
    result.map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counters_and_invalid_input() {
        let mut prev = None;
        let bad = "18446744073709551615 1 0 0 0 0 0 0 10 3 0 0 1 2 3 4 5 1";
        for text in ["", bad, "not linux"] {
            assert!(parse(text, &mut prev).is_err())
        }
        assert!(parse(
            "10 0 2 100 0 0 0 0 1024 512 0 0 0.1 60 100 10 5000 123",
            &mut prev
        )
        .unwrap()
        .cpu
        .is_none());
        let s = parse(
            "20 0 2 130 0 0 0 0 1024 456 0 0 0.2 63 220 9 5000 125",
            &mut prev,
        )
        .unwrap();
        assert_eq!(s.cpu, Some(25.));
        assert!(s.rx.unwrap() > 0.);
        assert!(s.tx.is_none())
    }
    #[test]
    #[ignore = "run via tests/metrics.py"]
    fn isolated_metrics() {
        let port = std::env::var("TN_STATS_PORT").unwrap().parse().unwrap();
        let (s, _) = handshake("127.0.0.1".into(), port).unwrap();
        s.userauth_password("fixture", "temporary").unwrap();
        let mut prev = None;
        for i in 0..30 {
            let m = read_sample(&s, &mut prev).unwrap();
            if i > 0 {
                assert_eq!(m.cpu, Some(25.));
            }
            assert_eq!(m.used, 333);
        }
    }
}
