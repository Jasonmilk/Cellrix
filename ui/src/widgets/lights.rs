//! 三个灯的**状态语义**（单一来源）。
//!
//! 为什么要有它：界面此前只在跑起来之后"看起来正常"，**没有**任何一处能回答
//! "anaphase 亮了吗 / 安全吗 / 短路了吗"。灯不是装饰，是把**已有读数**变成一眼可见的三态。
//!
//! 语义（四档，颜色在调用方给）：
//! - `Connecting` 已配置、还没有数据 ⇒ 黄
//! - `Ok` 拿到数据/通过校验 ⇒ 绿
//! - `Secure` 拿到数据 **且** 有签名/凭据校验 ⇒ 蓝
//! - `Fail` 出错 ⇒ 红
//! - `Off` 没配置 ⇒ 灰（**不假装绿灯**）

use ratatui::style::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lamp {
    Off,
    Connecting,
    Ok,
    Secure,
    Fail,
}

impl Lamp {
    pub fn dot(self) -> &'static str {
        match self {
            Lamp::Off => "○",
            Lamp::Connecting => "◐",
            Lamp::Ok | Lamp::Secure => "●",
            Lamp::Fail => "✗",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Lamp::Off => Color::Rgb(113, 113, 122),
            Lamp::Connecting => Color::Rgb(229, 192, 123),
            Lamp::Ok => Color::Rgb(152, 195, 121),
            Lamp::Secure => Color::Rgb(97, 175, 239),
            Lamp::Fail => Color::Rgb(224, 108, 117),
        }
    }

    /// 一条灯面的文本：`名字 ●`。名字由调用方给（anaphase / tuck / mind）。
    pub fn label(self, name: &str) -> String {
        format!("{name} {} ", self.dot())
    }
}

#[cfg(test)]
mod tests {
    use super::Lamp;

    /// 四档必须**互不相同**（灯靠形状+颜色分辨；同形同色等于没做）。
    /// 反样本：把 Ok 和 Secure 都画成 ● 且同色 ⇒ 本判据红。
    #[test]
    fn the_four_states_are_distinguishable() {
        let all = [Lamp::Off, Lamp::Connecting, Lamp::Ok, Lamp::Secure, Lamp::Fail];
        for (i, a) in all.iter().enumerate() {
            for b in all.iter().skip(i + 1) {
                assert!(
                    a.dot() != b.dot() || a.color() != b.color(),
                    "{a:?} 与 {b:?} 无法区分"
                );
            }
        }
        assert_eq!(Lamp::Off.color(), ratatui::style::Color::Rgb(113, 113, 122), "没配置=灰，不冒充绿");
    }
}
