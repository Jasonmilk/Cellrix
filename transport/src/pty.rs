//! P3 · 真 PTY（`对比V12.md:612-641`）。
//!
//! 判据原文：「一个外部 TUI 活在 pane 里且**可被语义感知**」；变异：「只显示不能交互 ⇒ 红（那是截图不是桥）」。
//! 所以这里必须给的是**真伪终端**（`forkpty`），不是管道：管道没有窗口尺寸、没有 `SIGWINCH`、
//! 子进程会以为自己在被脚本调用 ⇒ 交互式 TUI 会直接退化。
//!
//! 范围（成文限定）：本地 unix 进程，不绑网络；权限分级推迟到 P4+。

use std::ffi::CString;
use std::io;
use std::os::unix::io::RawFd;

/// 一个活着的 pane：master fd + 子进程 pid。
#[derive(Debug)]
pub struct Pane {
    master: RawFd,
    child: libc::pid_t,
    closed: bool,
}

impl Pane {
    /// 在伪终端里拉起一个命令。`argv[0]` 必须是可执行文件路径。
    pub fn spawn(argv: &[String], cols: u16, rows: u16) -> io::Result<Self> {
        if argv.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty argv"));
        }
        let c_argv: Vec<CString> = argv
            .iter()
            .map(|a| CString::new(a.as_str()))
            .collect::<Result<_, _>>()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let mut ptrs: Vec<*const libc::c_char> = c_argv.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());

        let mut ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        let mut master: RawFd = -1;
        let pid = unsafe {
            libc::forkpty(
                &mut master as *mut libc::c_int,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut ws as *mut libc::winsize,
            )
        };
        match pid {
            -1 => Err(io::Error::last_os_error()),
            0 => {
                /* 子进程：**先把被忽略的信号恢复默认**，再 exec（2026-12-13）。
                 *
                 * 为什么：`forkpty` 只做 `setsid`/`login_tty`，**不改信号处置** ⇒ 子进程继承父进程
                 * 的处置。若父进程（测试脚手架/被 `nohup`、`&`、`trap "" INT` 起的环境）把 SIGINT
                 * 设成 `SIG_IGN`，那么非交互 `sh` **无法**再为它装 trap（POSIX：进入时被忽略的信号
                 * 在非交互 shell 里忽略且不可 trap）⇒ 信号"发到了"也没有任何反应。
                 *
                 * 实测：`bash -c 'trap "" INT; cargo test -p cellrix-transport --test p3_pty_contracts'`
                 * 稳定复现 `SIGINT must reach the command ... ""`（5.1s 超时）；前台跑则 6/6 绿。
                 * 这正是本会话那条 flake 的机理——**不是测试不稳，是 spawn 器把环境的"忽略"带给了子进程**。
                 *
                 * 这也与 `posix_spawn` 的默认语义一致（`POSIX_SPAWN_SETSIGDEF` 只复位"被忽略的"）。
                 */
                unsafe {
                    for sig in [libc::SIGINT, libc::SIGQUIT, libc::SIGTERM, libc::SIGPIPE, libc::SIGHUP] {
                        libc::signal(sig, libc::SIG_DFL);
                    }
                    /* 也清空继承来的 signal mask（2027-01-02）。
                     * 只复位 handler 不够：若父进程用 sigprocmask 屏蔽了 SIGINT（CI/非交互
                     * 执行器常见），exec 后 mask 仍被继承，非交互 sh 的 trap 收不到信号。
                     * fork 后的单线程子进程里用 sigprocmask 将整张 mask 置空。 */
                    let mut empty: libc::sigset_t = std::mem::zeroed();
                    libc::sigemptyset(&mut empty);
                    libc::sigprocmask(libc::SIG_SETMASK, &empty, std::ptr::null_mut());
                    libc::execvp(ptrs[0], ptrs.as_ptr());
                    libc::_exit(127);
                }
            }
            pid => {
                /* 读侧非阻塞：`read` 返回 EAGAIN 表示"还没数据"，调用方可带期限轮询。
                 * 阻塞读会让"什么都不发生的对照组"把测试挂住（那是把等待当判据）。 */
                unsafe { libc::fcntl(master, libc::F_SETFL, libc::O_NONBLOCK) };
                Ok(Self { master, child: pid, closed: false })
            }
        }
    }

    /// 写按键/输入到 pane。
    pub fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut off = 0;
        while off < bytes.len() {
            let n = unsafe {
                libc::write(self.master, bytes[off..].as_ptr() as *const libc::c_void, bytes.len() - off)
            };
            if n < 0 {
                return Err(io::Error::last_os_error());
            }
            off += n as usize;
        }
        Ok(())
    }

    /// 读 pane 的输出（非阻塞语义由调用方用线程/超时处理；EOF 返回 Ok(0)）。
    pub fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = unsafe { libc::read(self.master, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if n < 0 {
            let e = io::Error::last_os_error();
            // 非阻塞下"暂时没数据"必须与"读到 EOF(0)"区分开
            if e.kind() == io::ErrorKind::WouldBlock {
                return Err(e);
            }
            return Err(e);
        }
        Ok(n as usize)
    }

    /// 改窗口尺寸并通知子进程（`SIGWINCH`）——成文 v4.2 明确要求这一条。
    pub fn resize(&mut self, cols: u16, rows: u16) -> io::Result<()> {
        let ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        let rc = unsafe { libc::ioctl(self.master, libc::TIOCSWINSZ, &ws as *const libc::winsize) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        unsafe { libc::kill(self.child, libc::SIGWINCH) };
        Ok(())
    }

    /// 等子进程结束（返回其退出状态；被信号杀死返回负值）。
    pub fn wait(&mut self) -> i32 {
        let mut status: libc::c_int = 0;
        unsafe { libc::waitpid(self.child, &mut status, 0) };
        status
    }

    pub fn pid(&self) -> i32 {
        self.child
    }
}


/// 等子进程的结果（超时判据要能区分"自己退了"和"到点被收口"）。
#[derive(Debug, PartialEq, Eq)]
pub enum WaitOutcome {
    /// 子进程自己退出了（附状态）。
    Exited(i32),
    /// 到点仍未退出 ⇒ 已被本进程收口（进程组 SIGKILL）。
    TimedOut,
}

/// 外部命令策略：默认只允许清单内的可执行文件（成文 v4.2「外部命令权限」）。
#[derive(Debug, Clone)]
pub struct CommandPolicy {
    allow: Vec<String>,
}

impl CommandPolicy {
    pub fn allow(executables: &[&str]) -> Self {
        Self { allow: executables.iter().map(|s| s.to_string()).collect() }
    }

    /// 允许清单为空 ⇒ 一律拒绝（**默认拒绝**，不是默认放行）。
    pub fn check(&self, argv0: &str) -> io::Result<()> {
        if self.allow.iter().any(|a| a == argv0) {
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("command not allowed by policy: {argv0} (allowed: {:?})", self.allow),
        ))
    }
}

impl Pane {
    /// 把信号发给**进程组**（forkpty 让子进程成为会话/组长 ⇒ `-pid` 就是整组）。
    /// 只发给子进程 pid 会漏掉它派生的命令——那正是"命令在被执行但收不到 Ctrl-C"的来源。
    pub fn signal(&self, sig: i32) -> io::Result<()> {
        let rc = unsafe { libc::kill(-self.child, sig) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// 带超时等待：到点仍未退出 ⇒ 收口进程组并返回 [`WaitOutcome::TimedOut`]。
    pub fn wait_timeout(&mut self, limit: std::time::Duration) -> io::Result<WaitOutcome> {
        let deadline = std::time::Instant::now() + limit;
        loop {
            let mut status: libc::c_int = 0;
            let pid = unsafe { libc::waitpid(self.child, &mut status, libc::WNOHANG) };
            if pid == self.child {
                return Ok(WaitOutcome::Exited(status));
            }
            if pid < 0 {
                return Err(io::Error::last_os_error());
            }
            if std::time::Instant::now() >= deadline {
                let _ = self.signal(libc::SIGKILL);
                unsafe { libc::waitpid(self.child, &mut status, 0) };
                return Ok(WaitOutcome::TimedOut);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

/// 在**受控环境**里拉起（`env -i` 起底 ⇒ 父进程的环境不会漏进 pane）。
/// 环境隔离是判据：pane 里的变量要么显式给出，要么不存在；"继承了一大堆"不算隔离。
pub fn spawn_isolated(
    argv: &[String],
    env: &[(String, String)],
    cols: u16,
    rows: u16,
) -> io::Result<Pane> {
    let mut cmd: Vec<String> = vec!["/usr/bin/env".to_string(), "-i".to_string()];
    for (k, v) in env {
        cmd.push(format!("{k}={v}"));
    }
    cmd.extend(argv.iter().cloned());
    Pane::spawn(&cmd, cols, rows)
}

/// 按策略拉起：不在允许清单里 ⇒ **明确拒绝**（不执行、不猜）。
pub fn spawn_with_policy(
    policy: &CommandPolicy,
    argv: &[String],
    cols: u16,
    rows: u16,
) -> io::Result<Pane> {
    let argv0 = argv.first().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "empty argv"))?;
    policy.check(argv0)?;
    Pane::spawn(argv, cols, rows)
}

impl Drop for Pane {
    fn drop(&mut self) {
        if self.closed {
            return;
        }
        // P0c：新代码的直写点必须显式走宏（理由：Drop 的幂等标记，不属状态树）
        cellrix_protocol::bypass!("Pane::drop idempotence flag");
        self.closed = true;
        unsafe {
            libc::close(self.master);
            /* 孤儿清理：先整组 SIGTERM，再整组 SIGKILL 兜底。
             * 只 kill 子进程 pid 会把它的派生命令留成孤儿（"父死子未收"）。 */
            libc::kill(-self.child, libc::SIGTERM);
            libc::kill(-self.child, libc::SIGKILL);
        }
    }
}
