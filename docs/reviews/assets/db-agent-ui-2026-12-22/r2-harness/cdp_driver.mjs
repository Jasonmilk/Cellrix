import {spawn} from 'node:child_process';
import {mkdirSync} from 'node:fs';
const CHROME='/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

export class CDP {
  constructor(wsUrl, proc){ this.wsUrl=wsUrl; this.proc=proc; this.id=0; this.pending=new Map(); this.listeners=new Map(); this.session=''; }
  static async launch(profileDir='/tmp/cellrix-ui/chrome-cdp'){
    mkdirSync(profileDir,{recursive:true});
    const args=['--headless','--disable-gpu','--no-first-run','--no-default-browser-check','--disable-extensions','--disable-background-networking','--remote-debugging-port=0',`--user-data-dir=${profileDir}`,'about:blank'];
    const p=spawn(CHROME,args,{stdio:['ignore','pipe','pipe']});
    const wsUrl=await new Promise((resolve,reject)=>{
      let err=''; const tm=setTimeout(()=>reject(new Error('chrome start timeout: '+err.slice(-500))),15000);
      const onData=d=>{ err+=d; const m=/DevTools listening on (ws:\/\/[^\s]+)/.exec(err); if(m){ clearTimeout(tm); resolve(m[1]); } };
      p.stderr.on('data',onData); p.stdout.on('data',onData); p.on('exit',c=>reject(new Error('chrome exited '+c+': '+err.slice(-500))));
    });
    const c=new CDP(wsUrl,p); await c.connect(); return c;
  }
  connect(){ return new Promise((resolve,reject)=>{ this.ws=new WebSocket(this.wsUrl); this.ws.onopen=()=>resolve(); this.ws.onerror=e=>reject(new Error('ws error')); this.ws.onmessage=(ev)=>{ const msg=JSON.parse(ev.data); if(msg.id&&this.pending.has(msg.id)){ const {res,rej}=this.pending.get(msg.id); this.pending.delete(msg.id); if(msg.error) rej(new Error(JSON.stringify(msg.error))); else res(msg.result); } else if(msg.method){ const ls=this.listeners.get(msg.method)||[]; for(const fn of ls) fn(msg.params,msg.sessionId); } }; }); }
  send(method,params={},sessionId=this.session){ const id=++this.id; return new Promise((res,rej)=>{ this.pending.set(id,{res,rej}); this.ws.send(JSON.stringify({id,method,params,...(sessionId?{sessionId}:{})})); }); }
  on(method,fn){ if(!this.listeners.has(method)) this.listeners.set(method,[]); this.listeners.get(method).push(fn); }
  async newPage(url='about:blank', viewport={width:1440,height:900}, initScript=null){
    const {targetId}=await this.send('Target.createTarget',{url:'about:blank'});
    const {sessionId}=await this.send('Target.attachToTarget',{targetId,flatten:true});
    this.session=sessionId;
    await this.send('Page.enable'); await this.send('Runtime.enable'); await this.send('Log.enable');
    this.on('Runtime.exceptionThrown',(p)=>{ this.lastExceptions=this.lastExceptions||[]; this.lastExceptions.push(p.exceptionDetails?.text+': '+(p.exceptionDetails?.exception?.description||'')); });
    this.on('Runtime.consoleAPICalled',(p)=>{ this.lastConsole=this.lastConsole||[]; this.lastConsole.push(p.type+': '+p.args.map(a=>a.value??a.description??'').join(' ')); });
    await this.send('Emulation.setDeviceMetricsOverride',{width:viewport.width,height:viewport.height,deviceScaleFactor:1,mobile:false});
    if(initScript) await this.send('Page.addScriptToEvaluateOnNewDocument',{source:initScript});
    await this.send('Page.navigate',{url});
    await this.waitFor('document.readyState==="complete"',10000);
    return sessionId;
  }
  async eval(expr, awaitPromise=true){ const r=await this.send('Runtime.evaluate',{expression:expr,returnByValue:true,awaitPromise}); if(r.exceptionDetails) throw new Error('eval error: '+(r.exceptionDetails.exception?.description||r.exceptionDetails.text)); return r.result.value; }
  async waitFor(expr, timeout=10000, poll=100){ const t0=Date.now(); while(Date.now()-t0<timeout){ try{ if(await this.eval(expr)) return true; }catch(e){} await new Promise(r=>setTimeout(r,poll)); } throw new Error('waitFor timeout: '+expr); }
  async screenshot(path){ const {data}=await this.send('Page.captureScreenshot',{format:'png',fromSurface:true}); const {writeFileSync}=await import('node:fs'); writeFileSync(path,Buffer.from(data,'base64')); }
  async setViewport(width,height){ await this.send('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:1,mobile:false}); await new Promise(r=>setTimeout(r,150)); }
  async close(){ try{ await this.send('Browser.close'); }catch(e){} try{ this.ws.close(); }catch(e){} try{ this.proc.kill('SIGTERM'); }catch(e){} }
}
