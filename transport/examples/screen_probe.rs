//! 用**还原器**看一段 pty 字节流到底画成了什么（诊断用，不是测试）。
//! 用法：cargo run -p cellrix-transport --example screen_probe -- <file> [cols] [rows]
fn main() {
    let mut a = std::env::args().skip(1);
    let path = a.next().expect("需要字节流文件路径");
    let cols: u16 = a.next().and_then(|s| s.parse().ok()).unwrap_or(120);
    let rows: u16 = a.next().and_then(|s| s.parse().ok()).unwrap_or(34);
    let bytes = std::fs::read(&path).expect("读文件");
    let screen = cellrix_transport::screen::screen_text(&bytes, cols, rows);
    for (i, line) in screen.lines().enumerate() {
        if !line.trim().is_empty() {
            println!("{i:02}|{line}");
        }
    }
}
