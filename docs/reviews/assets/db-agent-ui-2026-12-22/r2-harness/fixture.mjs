const root='run-demo-0001';
const p1='run-demo-0001-p0001';
const p2='run-demo-0001-p0002';
const reply1 = [
'这是对热力学的整理：自然段落保持 **680px** 阅读宽度，长句不会横跨整个主区。参考 [NIST 热力学数据](https://webbook.nist.gov/chemistry/) 与静态标签、`inline_code()` 的差异。',
'',
'### 关键点',
'- 关键词 #热力学 是主题卡入口；#熵增 是另一个主题。inline_code() 则用等宽代码。',
'- 状态与操作应分开：运行中、成功、警告、失败各自成对，不借品牌蓝冒充成功。',
'- 代码块可以占到 760px：',
'',
'```ts',
'// 只用于样式走查的示例',
'const contextWindow = 524288;',
'const outputReserve = 65536;',
'const remaining = contextWindow - outputReserve - promptTokens;',
'console.log({ contextWindow, outputReserve, remaining });',
'```',
'',
'| 维度 | 预算 | 说明 |',
'| --- | --- | --- |',
'| 输入估算 | 32K | Helix 自己的工作预算 |',
'| 模型窗口 | 512K | 由 FlowModus 声明，Anaphase 计算余额 |',
'',
'结论：窗口剩余与工作预算不混，记忆检索过程留在本轮，不另起一个大面板。'
].join('\n');
const reply2 = '第二轮回复：较短，用于验证多轮与详情同步。\n\n- 可按 Shift+点击从指定轮分支\n- 详情抽屉标题应包含 Turn 标识';
const driver1='请整理热力学第一定律与知识库的关系，并给出可核对的来源。';
const driver2='再补充一下熵与信息的关系。';
const episodes=[
 {node_id:'mem-1',included:true,kind:'episode',tier:'L3',when:'2026-12-21T18:10:09Z',speaker:'user',source_session:root,chars:155,dropped_reason:null},
 {node_id:'mem-2',included:true,kind:'episode',tier:'L2',when:'2026-12-20T12:34:36Z',speaker:'helix',source_session:'run-old-0002',chars:266,dropped_reason:null},
 {node_id:'mem-3',included:false,kind:'episode',tier:'L1',when:'2026-12-19T09:00:00Z',speaker:'helix-craft',source_session:'run-old-0003',chars:590,dropped_reason:'budget'}
];
const memNodes=[
 {id:'mem-1',tier:'L3',phase:'liquid',activation:0.5,recessive:false,when:'2026-12-21T18:10:09Z',content:'User said: 热力学第一定律就是能量守恒在热现象中的表达。\nTail metadata stripped.\nLONGTAIL:'+('甲'.repeat(720))+'\nSession: '+root},
 {id:'mem-2',tier:'L2',phase:'solid',activation:0.7,recessive:false,when:'2026-12-20T12:34:36Z',content:'Helix said: 熵增原理描述孤立系统自发过程的方向性。\nSession: run-old-0002'},
 {id:'mem-3',tier:'L1',phase:'liquid',activation:0.2,recessive:true,when:'2026-12-19T09:00:00Z',content:'Helix craft said: 一条因预算裁剪而未注入的较长记忆，用来验证 dropped 分组。\nSession: run-old-0003'}
];
const manifest={
 schema:'context-manifest-v0',
 instructions:{lane:'instruction',included:true,chars:5322},
 claims:{lane:'claim',retrieved:1,items:[{claim_id:'claim-1',name:'能量守恒',use_class:'Citable',phase:'solid',supported:2,total:2,scope:['热力学'],formal_json:'{"claim":"energy conservation"}'}]},
 episodes:{lane:'episode',retrieved:3,items:episodes}
};
const mem={trace_id:'trace-demo-1',query:driver1,keywords:['热力学','第一定律','知识库'],latency_ms:12,is_partial:false,nodes_returned:3,nodes:memNodes,edges_absent:true,assembly:{nodes_kept:2,nodes_total:3,nodes_dropped:1,used_chars:421,budget_chars:1200}};
const trace1={ok:true,period_id:p1,events:[
 {type:'user/message',time:'2026-12-22T03:10:00Z',data:{text:driver1}},
 {type:'context/inject',time:'2026-12-22T03:10:01Z',data:{choice:{context_manifest:manifest,memory_retrieval:mem}}},
 {type:'assistant/think',time:'2026-12-22T03:10:02Z',data:{text:'先确认第一定律的定义，再关联知识库节点，并说明窗口预算与输出预留。'.repeat(3)}},
 {type:'assistant/usage',time:'2026-12-22T03:10:03Z',data:{model:'agnes-2.5-flash',prompt_tokens:3285,completion_tokens:433,cached_tokens:256,reasoning_tokens:237}},
 {type:'tool/call',time:'2026-12-22T03:10:03Z',data:{index:0,tool:'lodestone',args:{op:'recall',card:'热力学',queries:['热力学 第一定律']}}},
 {type:'tool/result',time:'2026-12-22T03:10:04Z',data:{index:0,ok:true,outcome:'召回 2 片；引用别名 @r1 可用于定位。',duration_ms:123}},
 {type:'assistant/attempt',time:'2026-12-22T03:10:04Z',data:{say:'正在整理要点。'}},
 {type:'framework/note',time:'2026-12-22T03:10:05Z',data:{text:'系统备注：本轮记忆注入 2/3 条。'}},
 {type:'user/message',time:'2026-12-22T03:10:05Z',data:{steer:true,text:'用户插话：记得区分窗口与预算。'}},
 {type:'assistant/reply',time:'2026-12-22T03:10:06Z',data:{text:reply1}},
 {type:'turn/end',time:'2026-12-22T03:10:06Z',data:{}}
]};
const trace2={ok:true,period_id:p2,events:[
 {type:'user/message',time:'2026-12-22T03:20:00Z',data:{text:driver2}},
 {type:'assistant/usage',time:'2026-12-22T03:20:03Z',data:{model:'agnes-2.5-pro',prompt_tokens:1200,completion_tokens:180,reasoning_tokens:40}},
 {type:'assistant/reply',time:'2026-12-22T03:20:04Z',data:{text:reply2}},
 {type:'turn/end',time:'2026-12-22T03:20:04Z',data:{}}
]};
const periods=[
 {period_id:root,conversation_id:root,job_id:'run-demo',parent:null,name:'热力学与知识库整理',preview:driver1,reply:'preview only',first_ts:'2026-12-22T03:10:00Z',last_ts:'2026-12-22T03:10:06Z',model:'agnes-2.5-flash'},
 {period_id:p1,conversation_id:root,job_id:'run-demo',parent:root,name:null,preview:driver1,reply:reply1,first_ts:'2026-12-22T03:10:00Z',last_ts:'2026-12-22T03:10:06Z',model:'agnes-2.5-flash'},
 {period_id:p2,conversation_id:root,job_id:'run-demo',parent:p1,name:null,preview:driver2,reply:reply2,first_ts:'2026-12-22T03:20:00Z',last_ts:'2026-12-22T03:20:04Z',model:'agnes-2.5-pro'}
];
const state={
 status:'ready',activity:null,took_ms:2,
 nodes:[
  {id:'status',type:'Status',label:'状态',content:{state:'Perception',mode:'partner',episode_step:7,ledger_entries:12,conversation_root:root,active_model:{supplier_id:'agnes-ai',model_id:'agnes-2.5-flash',model:'agnes-2.5-flash',policy:'auto',contract_digest:'sha256:demo'},model_preference:{mode:'auto'},context_budget:{used_percent:24,remaining_tokens:24320,budget_tokens:32000,used_tokens_est:7680,used_chars:15360,warning:false,over:false,model_window_tokens:524288,model_output_reserve_tokens:65536,model_remaining_tokens:451072}}},
  {id:'sessions',type:'ConversationTree',label:'经历',content:{conversation_ids:[root,root],branches:['会话根', '热力学与知识库整理']}},
  {id:'panel',type:'TextPanel',label:'调试面板',content:{text:'状态投影样例'}}
 ],
 actions:[{id:'send_message',label:'发送'},{id:'resume_session'},{id:'set_model_preference'}],
 messages:{items:[{seq:1,role:'driver',text:driver1,anchor:'#1'},{seq:2,role:'helix',text:reply1,anchor:'#2'},{seq:3,role:'driver',text:driver2,anchor:'#3'},{seq:4,role:'helix',text:reply2,anchor:'#4'}],unprojected:false,as_of_seq:4,has_more:false},
 meta:{caps:{actions:['send_message','resume_session','set_model_preference']},conversation:{root,window:100,hidden:0,empty:0,projection_mismatch:false}}
};
const lodestone={ok:true,cards:[
 {card:'热力学',read:{text:'# 热力学第一定律  [aligned]\n# 熵与信息  [converged]\n# 待整理的概念  [draft]\n',slugs:['first-law','entropy','pending'],handles:['h1','h2','h3']}},
 {card:'知识库',read:{text:'# L2 与 L3  [aligned]\n',slugs:['layers'],handles:['h4']}}
]};
const llm={ok:true,registry_digest:'sha256:demo',models:[
 {supplier_id:'agnes-ai',model_id:'agnes-2.5-flash',display_name:'Agnes 2.5 Flash',tier:'fast',verified:false,capabilities:{context_window:null,max_output_tokens:null}},
 {supplier_id:'agnes-ai',model_id:'agnes-2.5-pro',display_name:'Agnes 2.5 Pro',tier:'pro',verified:true,capabilities:{context_window:1048576,max_output_tokens:65536}},
 {supplier_id:'agnes-ai',model_id:'agnes-3.0-flash',display_name:'Agnes 3.0 Flash',tier:'fast',verified:true,capabilities:{context_window:524288,max_output_tokens:65536}}
],routing_groups:[{id:'fast',display_name:'快速文本',description:'低延迟文本模型'}]};
const fixture={root,p1,p2,state,periods,traces:{[p1]:trace1,[p2]:trace2,[root]:trace1},lodestone,llm,reply1,reply2};
const runtime=`
(function(){
 const F=window.__FIXTURE; const clone=x=>JSON.parse(JSON.stringify(x));
 window.__pendingActions=[]; window.__actionBodies=[]; window.__actionMode='ok'; window.__actionDelay=0;
 function json(obj){ return Promise.resolve(new Response(JSON.stringify(obj),{status:200,headers:{'content-type':'application/json'}})); }
 const realFetch=window.fetch.bind(window);
 window.fetch=function(url,opts){
  const u=String(url);
  if(u.startsWith('/api/state')) return json(clone(window.__FIXTURE.state));
  if(u.startsWith('/api/session-index')) return json({ok:true,periods:clone(F.periods),configured:true,truncated:false});
  if(u.startsWith('/api/sessions')) return json({ok:true,periods:clone(F.periods)});
  if(u.startsWith('/api/trace?period=')){ const p=decodeURIComponent(u.split('period=')[1].split('&')[0]); return json(clone(F.traces[p]||{ok:false,error:'no trace'})); }
  if(u.startsWith('/api/latest-trace')) return json(clone(F.traces[F.p1]));
  if(u.startsWith('/api/lodestone')){ const card=new URL(u,location.origin).searchParams.get('card'); if(card){ return json({ok:true,read:{text:'# 正文示例\\n这是主题卡正文，用于走查。'}}); } return json(clone(F.lodestone)); }
  if(u.startsWith('/api/llm-options')) return json(clone(F.llm));
  if(u.startsWith('/api/action')){
   let body={}; try{ body=JSON.parse(opts&&opts.body||'{}'); }catch(e){}
   window.__actionLog=(window.__actionLog||[]); window.__actionLog.push(body.action_id||'?'); window.__actionBodies.push(body);
   if(window.__actionMode==='hang') return new Promise((resolve,reject)=>{ const sig=opts&&opts.signal; const abort=()=>reject(new DOMException('The operation was aborted.','AbortError')); if(sig){ if(sig.aborted) abort(); else sig.addEventListener('abort',abort,{once:true}); } });
   if(window.__actionMode==='network') return Promise.reject(new TypeError('Failed to fetch'));
   if(window.__actionMode==='fail') return json({ok:false,error:'send_failed',detail:'fixture failure',recoverable:true});
   if(body.action_id==='send_message'){
    return new Promise((resolve)=>{
     const finish=()=>{ const text=(body.parameters||{}).message||''; window.__FIXTURE.state.messages.items.push({seq:window.__FIXTURE.state.messages.items.length+1,role:'driver',text,anchor:'#'+(window.__FIXTURE.state.messages.items.length+1)}); window.__FIXTURE.state.messages.items.push({seq:window.__FIXTURE.state.messages.items.length+1,role:'helix',text:'已收到：'+text,anchor:'#'+(window.__FIXTURE.state.messages.items.length+1)}); window.__FIXTURE.state.activity=null; window.__FIXTURE.state.nodes[0].content.state='Perception'; resolve(new Response(JSON.stringify({ok:true}),{status:200,headers:{'content-type':'application/json'}})); };
     if(window.__actionDelay>0) setTimeout(finish,window.__actionDelay); else { window.__pendingActions.push(finish); }
    });
   }
   if(body.action_id==='resume_session') return json({ok:true});
   if(body.action_id==='set_model_preference') return json({ok:true});
   return json({ok:false,error:'undeclared_action'});
  }
  return realFetch(url,opts);
 };
 window.EventSource=function(){ this.onmessage=null; this.close=function(){}; };
})();
`;
export function fixtureInit(){ return 'window.__FIXTURE='+JSON.stringify(fixture)+';'+runtime; }
export {root,p1,p2,driver1,driver2,reply1,reply2};
