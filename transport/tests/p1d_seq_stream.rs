//! P1-D · 跨进程写序列化（成文 `对比V12.md:558-588`）。
//!
//! 三条读数：
//!   ① 单进程两线程并发写 ⇒ 编号唯一且连续
//!   ② **两个进程**并发写同一文件 ⇒ 编号唯一且连续（真正的跨进程串行化）
//!   ③ 反样本：把"锁内取号"换成"先读 max 再写" ⇒ **必须出现重复编号**（判据能分辨）

use std::process::Command;

use cellrix_transport::{numbering_is_sound, SeqStream};

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join("cellrix-p1d");
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join(name);
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn threads_serialize_without_duplicates() {
    let p = tmp("threads.jsonl");
    let s = SeqStream::new(&p);
    std::thread::scope(|sc| {
        for t in 0..2 {
            let s = s.clone();
            sc.spawn(move || {
                for i in 0..100 {
                    s.append("t", serde_json::json!({"t": t, "i": i})).unwrap();
                }
            });
        }
    });
    let seqs = s.seqs().unwrap();
    assert_eq!(seqs.len(), 200, "两次写者的条数都要在账上");
    assert!(numbering_is_sound(&seqs), "编号必须唯一且连续：{seqs:?}");
}

#[test]
fn two_processes_serialize_without_duplicates() {
    let p = tmp("procs.jsonl");
    let bin = env!("CARGO_BIN_EXE_cellrix-seq-writer");
    let mut kids = Vec::new();
    for _ in 0..2 {
        kids.push(
            Command::new(bin)
                .arg(&p)
                .arg("50")
                .spawn()
                .expect("spawn writer"),
        );
    }
    for mut k in kids {
        assert!(k.wait().unwrap().success(), "写者必须正常退出");
    }
    let seqs = SeqStream::new(&p).seqs().unwrap();
    assert_eq!(seqs.len(), 100, "两个进程各自的 50 条都要落盘");
    assert!(numbering_is_sound(&seqs), "跨进程编号必须唯一且连续：{seqs:?}");
}

/// 反样本（确定性，跨进程）：两个写者进程都被指定写同一个编号 ⇒ 必然重复。
/// 这正是"先读 max 再写"的竞态结果，但把它做成**不靠抢时序**的证据。
#[test]
fn two_processes_writing_the_same_seq_produce_a_duplicate() {
    let p = tmp("race.jsonl");
    let bin = env!("CARGO_BIN_EXE_cellrix-seq-writer");
    SeqStream::new(&p).append("seed", serde_json::json!({})).unwrap();
    let mut kids = Vec::new();
    for _ in 0..2 {
        kids.push(Command::new(bin).arg(&p).arg("1").arg("--fixed-seq").arg("1").spawn().expect("spawn"));
    }
    for mut k in kids {
        assert!(k.wait().unwrap().success());
    }
    let raw = std::fs::read_to_string(&p).unwrap_or_default();
    let lines = raw.lines().filter(|l| !l.trim().is_empty()).count();
    let seqs = SeqStream::new(&p).seqs().unwrap();
    let mut deduped = seqs.clone();
    deduped.sort_unstable();
    deduped.dedup();
    let duplicates = seqs.len() - deduped.len();
    let corrupt = lines.saturating_sub(seqs.len());
    // 无锁双写的坏法有两种，任一被抓住都算判据有效：
    //   ① 编号重复（两个写者写同一个 max+1）
    //   ② 字节级交错 ⇒ 行被写坏（连 JSON 都不成立，比重复更早暴露）
    assert!(
        duplicates > 0 || corrupt > 0,
        "并发写必须被判据抓成重复或坏行（否则判据无分辨力）：lines={lines} parsed={} dup={duplicates} corrupt={corrupt}",
        seqs.len()
    );
    if duplicates > 0 {
        assert!(!numbering_is_sound(&seqs), "有重复就必须判不合规");
    } else {
        assert!(corrupt > 0, "若没抓成重复，就必须抓成坏行（二者必有其一）：lines={lines}");
    }
}
