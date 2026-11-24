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
                // 子进程：exec；失败则立刻退出（不留僵尸 shell）
                unsafe {
                    libc::execvp(ptrs[0], ptrs.as_ptr());
                    libc::_exit(127);
                }
            }
            pid => Ok(Self { master, child: pid, closed: false }),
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
            return Err(io::Error::last_os_error());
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
            libc::kill(self.child, libc::SIGTERM);
        }
    }
}
