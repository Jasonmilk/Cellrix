//! **最小终端屏幕还原**（2026-12-10 · 第六次量具教训的硬化解）。
//!
//! 为什么必须有：pty 的**原始字节流不能直接搜字符串**——渲染器逐格发光标移动，
//! `[think:41]` 与 `账本` 都可能被转义序列切开。本会话因此误判过五次。
//!
//! 这里只实现 TUI 实际用到的子集：CUP(`CSI H`)、擦除(`CSI J/K`)、CR/LF、可打印字符。
//! **不追求通用**，追求"对本仓的输出可自证"——自证方式见文件末尾的测试。

/// 把一段 pty 字节流还原成**屏幕文本**（行以 `\n` 连接，行尾空白裁掉）。
pub fn screen_text(bytes: &[u8], cols: u16, rows: u16) -> String {
    let (w, h) = (cols as usize, rows as usize);
    let mut grid = vec![vec![' '; w]; h];
    let (mut x, mut y) = (0usize, 0usize);
    let text = String::from_utf8_lossy(bytes);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\u{1b}' => {
                // ESC [ params final
                if it.peek() == Some(&'[') {
                    it.next();
                    /* 私有模式前缀（`CSI ? 25 l` / `CSI > …`）必须先吃掉：
                     * 不吃的话 `?` 会被当成终止符，剩下的 `25l` 会**当正文打印**——
                     * 实测它污染了状态行（`[think:5025lsrc:live]`）。 */
                    if matches!(it.peek(), Some('?') | Some('>') | Some('=')) {
                        it.next();
                    }
                    let mut params = String::new();
                    while let Some(&n) = it.peek() {
                        if n.is_ascii_digit() || n == ';' {
                            params.push(n);
                            it.next();
                        } else {
                            break;
                        }
                    }
                    let fin = it.next().unwrap_or(' ');
                    let nums: Vec<usize> =
                        params.split(';').filter_map(|p| p.parse().ok()).collect();
                    match fin {
                        'H' | 'f' => {
                            y = nums.first().copied().unwrap_or(1).saturating_sub(1).min(h - 1);
                            x = nums.get(1).copied().unwrap_or(1).saturating_sub(1).min(w - 1);
                        }
                        'J' => {
                            if nums.first().copied().unwrap_or(0) == 2 {
                                grid = vec![vec![' '; w]; h];
                                x = 0;
                                y = 0;
                            }
                        }
                        'K' => {
                            for cx in x..w {
                                grid[y][cx] = ' ';
                            }
                        }
                        _ => {}
                    }
                } else {
                    let _ = it.next();
                }
            }
            '\r' => x = 0,
            '\n' => y = (y + 1).min(h - 1),
            c if !c.is_control() => {
                if x < w && y < h {
                    grid[y][x] = c;
                }
                x += 1;
                if x >= w {
                    x = 0;
                    y = (y + 1).min(h - 1);
                }
            }
            _ => {}
        }
    }
    grid.into_iter()
        .map(|row| row.into_iter().collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **自证**：用"光标定位 + 分次写入"的方式拼出一个已知字符串，
    /// 原始字节流里它是**断开的**，还原后必须**连起来**。
    #[test]
    fn a_string_written_with_cursor_moves_is_reassembled() {
        let raw = b"\x1b[1;1H[thi\x1b[1;5Hnk:4\x1b[1;9H1]";
        let screen = screen_text(raw, 40, 3);
        assert!(screen.contains("[think:41]"), "还原后必须连起来：{screen:?}");
        assert!(!String::from_utf8_lossy(raw).contains("[think:41]"), "原始流里确实是断的");
    }

    /// **私有模式序列不得当正文打印**（实测它污染过状态行）。
    #[test]
    fn private_mode_sequences_leave_no_debris() {
        let raw = b"\x1b[?25lA\x1b[?25hB";
        let screen = screen_text(raw, 10, 2);
        assert!(screen.contains("AB"), "纯净文本：{screen:?}");
        assert!(!screen.contains("25"), "不得留下 25 之类的残渣：{screen:?}");
    }
}
