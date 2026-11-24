//! P3 · bridge 声明 + 项目注册表（`对比V12.md:612-641`）。
//!
//! 判据原文：「新增一个项目 = 只加一份 bridge 声明，本系统**零改动**」；变异：需要改 Cellrix 代码
//! 才能接入新项目 ⇒ 红。因此这里的**唯一事实源是声明文件**（JSON），注册表只做「读、校验、列出」：
//! 不认识某个项目的名字，也不知道任何项目的细节——它只是把声明变成可寻址的条目。
//!
//! ⚠️ PTY 那一半不在这里：真 PTY + 交互式 pane 是 transport/进程轴的事（P3 的另一件），
//! 本模块只承担"声明即接入"，不冒充"终端已能跑"。

use serde::{Deserialize, Serialize};

/// 一份 bridge 声明：项目自报「怎么拉起、暴露什么」。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BridgeDecl {
    /// 寻址名（注册表键）。不得为空。
    pub id: String,
    /// 拉起命令（数组形式：不经过 shell，避免注入面）。
    pub launch: Vec<String>,
    /// 能力标签（自由字符串，本层不解释语义）。
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// 期望的 pane 尺寸（列, 行）。缺省由调用方决定。
    #[serde(default)]
    pub size: Option<(u16, u16)>,
}

/// 一个项目在注册表里的样子。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectEntry {
    pub id: String,
    pub launch: Vec<String>,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Default)]
pub struct ProjectRegistry {
    entries: Vec<ProjectEntry>,
}

impl ProjectRegistry {
    /// 从声明目录装载。目录里每个 `*.json` 是一份声明；坏声明**不静默吞掉**（返回错误）。
    pub fn load_dir(dir: &std::path::Path) -> Result<Self, String> {
        let mut decls: Vec<BridgeDecl> = Vec::new();
        let rd = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let decl: BridgeDecl =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            decls.push(decl);
        }
        Self::from_decls(decls)
    }

    pub fn from_decls(decls: Vec<BridgeDecl>) -> Result<Self, String> {
        let mut entries: Vec<ProjectEntry> = Vec::new();
        for d in decls {
            if d.id.trim().is_empty() {
                return Err("bridge declaration with empty id".into());
            }
            if d.launch.is_empty() {
                return Err(format!("bridge declaration '{}' has no launch command", d.id));
            }
            if entries.iter().any(|e| e.id == d.id) {
                return Err(format!("duplicate project id '{}'", d.id));
            }
            entries.push(ProjectEntry { id: d.id, launch: d.launch, capabilities: d.capabilities });
        }
        entries.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(Self { entries })
    }

    pub fn ids(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.id.as_str()).collect()
    }

    pub fn get(&self, id: &str) -> Option<&ProjectEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decl(id: &str, cmd: &str) -> BridgeDecl {
        BridgeDecl { id: id.into(), launch: vec![cmd.into()], capabilities: vec!["pane".into()], size: Some((80, 24)) }
    }

    /// 判据：新增一个项目 = 只加一份声明，**注册表代码零改动**。
    #[test]
    fn adding_a_second_project_needs_only_a_declaration() {
        let one = ProjectRegistry::from_decls(vec![decl("alpha", "/bin/alpha")]).unwrap();
        let two = ProjectRegistry::from_decls(vec![decl("alpha", "/bin/alpha"), decl("beta", "/bin/beta")]).unwrap();
        assert_eq!(one.ids(), vec!["alpha"]);
        assert_eq!(two.ids(), vec!["alpha", "beta"], "no code change, only data");
        assert_eq!(two.get("beta").unwrap().launch, vec!["/bin/beta".to_string()]);
    }

    /// 变异：坏声明必须显式报错（不静默吞掉 ⇒ 不会出现"接了但没生效"）。
    #[test]
    fn a_bad_declaration_is_named_not_swallowed() {
        let err = ProjectRegistry::from_decls(vec![BridgeDecl { id: "".into(), launch: vec!["x".into()], capabilities: vec![], size: None }]).unwrap_err();
        assert!(err.contains("empty id"), "got: {err}");
        let err2 = ProjectRegistry::from_decls(vec![BridgeDecl { id: "p".into(), launch: vec![], capabilities: vec![], size: None }]).unwrap_err();
        assert!(err2.contains("no launch command"), "got: {err2}");
        let dup = ProjectRegistry::from_decls(vec![decl("a", "/x"), decl("a", "/y")]).unwrap_err();
        assert!(dup.contains("duplicate"), "got: {dup}");
    }

    /// 声明是唯一事实源：注册表不认识任何具体项目名。
    #[test]
    fn registry_knows_no_project_by_name() {
        let r = ProjectRegistry::from_decls(vec![decl("alpha", "/bin/alpha")]).unwrap();
        assert!(r.get("tuck").is_none());
        assert!(r.get("flowmodus").is_none());
        assert_eq!(r.len(), 1);
    }
}
