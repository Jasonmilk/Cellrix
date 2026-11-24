//! P1-D 的跨进程写者（测试用二进制；不开网络、不做业务）。
//! 用法：`cellrix-seq-writer <path> <count> [--naive]`
//! 退出码：0 成功；2 参数错误；3 写入失败。

use cellrix_transport::SeqStream;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: cellrix-seq-writer <path> <count> [--naive]");
        std::process::exit(2);
    }
    let path = &args[0];
    let count: usize = args[1].parse().unwrap_or(0);
    let naive = args.iter().any(|a| a == "--naive");
    // 反样本用：两个写者被指定同一个编号 ⇒ 必然重复（确定性，不靠抢时序）
    let fixed_seq = args.iter().position(|a| a == "--fixed-seq").and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<u64>().ok());
    let stream = SeqStream::new(path);
    for i in 0..count {
        let r: Result<(), std::io::Error> = if let Some(seq) = fixed_seq {
            stream.append_with_seq(seq, "probe", serde_json::json!({"i": i}))
        } else if naive {
            stream.naive_append("probe", serde_json::json!({"i": i})).map(|_| ())
        } else {
            stream.append("probe", serde_json::json!({"i": i})).map(|_| ())
        };
        if r.is_err() {
            std::process::exit(3);
        }
    }
}
