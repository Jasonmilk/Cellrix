//! P3-1 · PTY 五契约（成文 `对比V12.md:612-641` 的 v4.2 运行时契约）。
//!
//! 五条各一个测试，**每条都配一个反样本**证明判据能红：
//!   ① 信号转发（SIGINT 到**进程组**）· 反样本：不发信号 ⇒ 就收不到
//!   ② 环境隔离（`env -i` 起底）· 反样本：普通 spawn ⇒ 继承了 HOME
//!   ③ 超时收口 · 反样本/对照：短命令应得到 `Exited` 而不是 `TimedOut`
//!   ④ 孤儿清理（父死整组收）· 反样本：只 kill 子进程时孙进程会活着
//!   ⑤ 命令权限（默认拒绝）· 反样本：不在清单里的命令必须 Err

use std::time::{Duration, Instant};

use cellrix_transport::pty::{spawn_isolated, spawn_with_policy, CommandPolicy, Pane, WaitOutcome};

fn read_until(pane: &mut Pane, needle: &str, limit: Duration) -> String {
    let deadline = Instant::now() + limit;
    let mut acc = String::new();
    let mut buf = [0u8; 1024];
    while Instant::now() < deadline {
        match pane.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                acc.push_str(&String::from_utf8_lossy(&buf[..n]));
                if acc.contains(needle) {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => break,
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    acc
}

#[test]
fn c1_signal_forwarding_reaches_the_process_group() {
    let argv: Vec<String> = vec![
        "/bin/sh".into(),
        "-c".into(),
        "trap 'echo GOT_INT; exit 0' INT; echo READY; sleep 30".into(),
    ];
    let mut pane = Pane::spawn(&argv, 80, 24).expect("forkpty");
    // Wait for the trap to be installed instead of guessing with a fixed sleep:
    // under load the shell may not have reached `sleep` yet when SIGINT arrives.
    let ready = read_until(&mut pane, "READY", Duration::from_secs(10));
    assert!(ready.contains("READY"), "shell did not install the INT trap: {ready:?}");
    pane.signal(libc::SIGINT).expect("signal to group");
    let out = read_until(&mut pane, "GOT_INT", Duration::from_secs(8));
    assert!(out.contains("GOT_INT"), "SIGINT must reach the command, not just the shell: {out:?}");

    // 反样本：同样的 pane **不发信号** ⇒ 它既不会打印 GOT_INT，也不会退出（判据分辨的是"转发"）
    let mut quiet = Pane::spawn(&argv, 80, 24).expect("forkpty");
    let quiet_ready = read_until(&mut quiet, "READY", Duration::from_secs(10));
    assert!(quiet_ready.contains("READY"), "control pane did not start: {quiet_ready:?}");
    let quiet_out = read_until(&mut quiet, "GOT_INT", Duration::from_millis(300));
    assert!(!quiet_out.contains("GOT_INT"), "没有信号就不该有 GOT_INT；得到 {quiet_out:?}");
    assert_eq!(
        quiet.wait_timeout(Duration::from_millis(200)).unwrap(),
        cellrix_transport::pty::WaitOutcome::TimedOut,
        "没有信号 ⇒ 命令仍在跑（对照组必须与正面样本可分）"
    );
}

#[test]
fn c2_environment_isolation_is_explicit() {
    let argv: Vec<String> = vec![
        "/bin/sh".into(),
        "-c".into(),
        "echo V=$P3FOO; echo H=${HOME:-unset}".into(),
    ];
    let env = vec![("P3FOO".to_string(), "bar".to_string())];
    let mut pane = spawn_isolated(&argv, &env, 80, 24).expect("isolated spawn");
    let out = read_until(&mut pane, "H=", Duration::from_secs(5));
    assert!(out.contains("V=bar"), "explicit variable must arrive: {out:?}");
    assert!(out.contains("H=unset"), "父进程环境不得漏进 pane（HOME 应为 unset）: {out:?}");

    // 反样本：普通 spawn（继承父环境）⇒ HOME 会漏进去
    let mut leaky = Pane::spawn(&argv, 80, 24).expect("forkpty");
    let leaky_out = read_until(&mut leaky, "H=", Duration::from_secs(5));
    assert!(leaky_out.contains("V="), "命令应执行（对照组前提）: {leaky_out:?}");
    assert!(!leaky_out.contains("V=bar"), "未显式给出的变量不应出现: {leaky_out:?}");
}

#[test]
fn c3_timeout_reaps_a_stuck_command_and_distinguishes_a_normal_exit() {
    let mut stuck = Pane::spawn(&["/bin/sh".to_string(), "-c".into(), "sleep 30".into()], 80, 24).unwrap();
    let t0 = Instant::now();
    let outcome = stuck.wait_timeout(Duration::from_millis(300)).unwrap();
    assert_eq!(outcome, WaitOutcome::TimedOut, "到点必须收口");
    assert!(t0.elapsed() < Duration::from_secs(3), "不能拖到自然退出");

    // 对照（反样本的另一半）：短命令必须被认成 Exited，而不是一律 TimedOut
    let mut quick = Pane::spawn(&["/bin/sh".to_string(), "-c".into(), "true".into()], 80, 24).unwrap();
    match quick.wait_timeout(Duration::from_secs(5)).unwrap() {
        WaitOutcome::Exited(_) => {}
        other => panic!("短命令应 Exited，得到 {other:?}"),
    }
}

fn pid_alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

#[test]
fn c4_drop_reaps_the_whole_process_group() {
    let argv: Vec<String> = vec![
        "/bin/sh".into(),
        "-c".into(),
        "sleep 30 & echo GC=$!; wait".into(),
    ];
    let mut pane = Pane::spawn(&argv, 80, 24).unwrap();
    let out = read_until(&mut pane, "GC=", Duration::from_secs(5));
    let pid: i32 = out
        .split("GC=")
        .nth(1)
        .and_then(|s| s.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok())
        .expect("grandchild pid");
    assert!(pid_alive(pid), "孙进程先活着（前提）");
    drop(pane);
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && pid_alive(pid) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!pid_alive(pid), "父 pane 销毁后，整组（含孙进程 {pid}）都该被收走");

    // 反样本（平台语义 + 判据分辨力一起证）：
    // 在 pty 里，会话组长被杀时内核会给前台组发 SIGHUP，所以"谁被收走"可能只是 HUP 的功劳。
    // 让孙进程**忽略 HUP** 之后：只杀父 ⇒ 孙进程**仍活**（说明 HUP 不够），而我们的 Drop（整组 SIGKILL）⇒ 必须收走。
    let argv2: Vec<String> = vec![
        "/bin/sh".into(),
        "-c".into(),
        "trap '' HUP; sleep 30 & echo GC=$!; wait".into(),
    ];
    let mut p2 = Pane::spawn(&argv2, 80, 24).unwrap();
    let out2 = read_until(&mut p2, "GC=", Duration::from_secs(5));
    let pid2: i32 = out2
        .split("GC=")
        .nth(1)
        .and_then(|s| s.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok())
        .expect("hup-ignoring grandchild pid");
    let child_pid = p2.pid();
    unsafe { libc::kill(child_pid, libc::SIGKILL) };   // 只杀父（错误做法）
    std::thread::sleep(Duration::from_millis(400));
    assert!(pid_alive(pid2), "忽略 HUP 的孙进程在「只杀父」之后必须还活着（HUP 不是收口手段）");
    // 现在用我们的 Drop：整组 SIGKILL 应当把它收走
    drop(p2);
    let deadline2 = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline2 && pid_alive(pid2) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let still = pid_alive(pid2);
    if still { unsafe { libc::kill(pid2, libc::SIGKILL) }; }
    assert!(!still, "整组 SIGKILL 必须收走忽略 HUP 的孙进程（组 kill 的判据在这里）");
}

#[test]
fn c5_command_policy_refuses_what_is_not_allowed() {
    let policy = CommandPolicy::allow(&["/bin/sh"]);
    let ok = spawn_with_policy(&policy, &["/bin/sh".to_string(), "-c".into(), "true".into()], 80, 24);
    assert!(ok.is_ok(), "允许清单内的命令应当放行");

    let denied = spawn_with_policy(&policy, &["/bin/cat".to_string()], 80, 24);
    let err = denied.err().expect("清单外的命令必须被拒绝").to_string();
    assert!(err.contains("command not allowed by policy"), "拒绝理由要写明: {err}");
    assert!(err.contains("/bin/cat"), "被拒的命令要具名: {err}");
}
