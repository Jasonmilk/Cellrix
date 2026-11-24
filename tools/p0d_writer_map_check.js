#!/usr/bin/env node
/**
 * p0d_writer_map_check.js —— P0d 单一性（成文 `对比V12.md:496-534`）。
 *
 * 判据：
 *   ① 每个状态字段**有且仅有一个写入者**（同一字段由两个模块写 ⇒ 红；即使第二写入器是确定性的，也红）
 *   ② 绕过计数器**归零**（P0c 存量 130 ⇒ 本格要求 0）
 *   ③ 缺一则该格无效：字段私有 / 反序列化走 apply / 无 Cell·RefCell / 写入 API 模块外不可构造 /
 *      test 构造器受约束 / 除写入者外无模块依赖写入 API —— 这六项本脚本**只报不改**（需 Rust newtype）
 *
 * 用法：node tools/p0d_writer_map_check.js [--list] [--json]
 *      rc=0 全绿；rc=1 有判据红；rc=4 不可测
 */
const fs = require('fs');
const path = require('path');
const ROOT = path.resolve(__dirname, '..');

/* P0a 的 37 字段（docs/hash-domain.md 为准，此处只取名字用于定位写入者） */
const FIELDS = [
  ['SemanticSnapshot', 'protocol/src/snapshot.rs', ['epoch_time','status','metrics','semantic_tree','active_focus','layout_overrides','pfp','sap']],
  ['SemanticNode', 'protocol/src/snapshot.rs', ['id','node_type','label','content','slot_binding','focused']],
  ['AppState', 'ui/src/app/state.rs', ['snapshot','cockpit','prove_track','active_view','error','focus_manager','last_heartbeat','slot_nodes','active_slot_nodes','manual_slot_overrides','is_zen_mode','mouse_capture','active_agents','current_agent','input_action','chat_focused','input_buffer','chat_history','last_response','pending_chat']],
  ['HashContext', 'protocol/src/view_hash.rs', ['snapshot','slot_bindings','theme_version']],
];

const DIRS = ['ui/src', 'protocol/src', 'transport/src', 'cli/src'];
function walk(dir, out = []) {
  const abs = path.join(ROOT, dir);
  if (!fs.existsSync(abs)) return out;
  for (const e of fs.readdirSync(abs, { withFileTypes: true })) {
    const rel = path.join(dir, e.name);
    if (e.isDirectory()) { if (e.name !== 'target' && e.name !== 'tests') walk(rel, out); }
    else if (e.name.endsWith('.rs')) out.push(rel);
  }
  return out;
}

try {
  const files = DIRS.flatMap(d => walk(d));
  const sources = new Map(files.map(f => [f, fs.readFileSync(path.join(ROOT, f), 'utf8').split('\n')]));
  const rows = [];
  for (const [struct, declFile, fields] of FIELDS) {
    for (const f of fields) {
      const writers = [];
      for (const [file, lines] of sources) {
        lines.forEach((line, i) => {
          if (/^\s*(\/\/|\*)/.test(line)) return;
          /* 写入形态：`x.<field> = ` / `x.<field>.<mutator>(` / `<field>: ` 只在构造器里算一次（不入写入者） */
          const asg = new RegExp(`[a-z_][a-z0-9_]*\\.${f}\\s*=`);
          const mut = new RegExp(`[a-z_][a-z0-9_]*\\.${f}\\.(insert|clear|push|extend|remove|retain|drain)\\s*\\(`);
          if (asg.test(line) || mut.test(line)) writers.push(`${file}:${i + 1}`);
        });
      }
      rows.push({ struct, field: f, decl: declFile, writers, unique: new Set(writers.map(w => w.split(':')[0])).size });
    }
  }

  const multi = rows.filter(r => r.unique >= 2);
  const single = rows.filter(r => r.unique === 1);
  const none = rows.filter(r => r.unique === 0);

  let baseline = { count: null };
  const bp = path.join(ROOT, 'docs/bypass-baseline.json');
  if (fs.existsSync(bp)) baseline = JSON.parse(fs.readFileSync(bp, 'utf8'));

  if (process.argv.includes('--json')) {
    console.log(JSON.stringify({ total: rows.length, single: single.length, multi: multi.length, none: none.length, bypass: baseline.count, rows }, null, 1));
    process.exit(multi.length === 0 && baseline.count === 0 ? 0 : 1);
  }

  if (process.argv.includes('--list')) {
    for (const r of rows) console.log(`  ${r.unique >= 2 ? 'MULTI' : r.unique === 1 ? 'single' : 'none '} ${r.struct}.${r.field}  ${r.writers.slice(0, 4).join(' ')}`);
    process.exit(0);
  }

  console.log(`  字段=${rows.length} · 唯一写入者=${single.length} · 多写入者=${multi.length} · 无写入点=${none.length}`);
  console.log(`  绕过计数器=${baseline.count}（P0d 要求 0）`);
  if (multi.length) {
    console.log('  FAIL 多写入者字段：');
    for (const r of multi.slice(0, 10)) console.log(`    ${r.struct}.${r.field} ← ${[...new Set(r.writers.map(w => w.split(':')[0]))].join(', ')}`);
    if (multi.length > 10) console.log(`    …另 ${multi.length - 10} 个`);
  }
  if (baseline.count !== 0) console.log(`  FAIL 棘轮未归零：${baseline.count} 个直写点仍在（P0d 退出条件）`);
  const red = multi.length > 0 || baseline.count !== 0;
  console.log(red ? '  RED 单一性未成立' : '  PASS 每字段唯一写入者且棘轮归零');
  process.exit(red ? 1 : 0);
} catch (e) {
  console.error('UNMEASURABLE:', e.message);
  process.exit(4);
}
