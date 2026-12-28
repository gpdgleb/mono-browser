"""Windows integration fixture. Compile a test-only shell and measure private working sets."""
import http.server,threading,shutil,sys,subprocess,time,tempfile,json
from pathlib import Path
root=Path(__file__).resolve().parents[1]
smoke="--smoke" in sys.argv
background="--background" in sys.argv
base=next((Path(arg).resolve() for arg in sys.argv[1:] if not arg.startswith("--")),root)
work=Path(tempfile.mkdtemp(prefix="mono-bench-",dir=root/"target"))
print(work,flush=True)
class Local(http.server.BaseHTTPRequestHandler):
 def do_GET(self):
  doc=b"""<!doctype html><meta charset=utf-8><title>Mono test</title><style>body{background:#141414;color:#eee;font:20px sans-serif;margin:8vw}</style><h1>Mono / RAM</h1><script>window.sample=new Uint8Array(6*1024*1024).fill(39); for(let i=0;i<800;i++){let p=document.createElement('p');p.textContent='Local page '+location.pathname+' / '+i;document.body.append(p)}</script>"""
  if not smoke:
   doc+=b'''<input id="draft"><script>
   const draft=document.getElementById("draft");draft.value=location.pathname;
   </script>'''
  if smoke:
   if self.path=='/private' and self.headers.get('Cookie'):raise AssertionError('profile cookie leak')
   doc+=b'<link rel="icon" href="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII="><img src="http://sub.tracker.invalid/test.png">'
  self.send_response(200)
  if smoke and self.path=='/normal':self.send_header('Set-Cookie','mono_fixture=1; Path=/; SameSite=Lax')
  self.send_header('Content-Type','text/html');self.end_headers();self.wfile.write(doc)
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Local)
if '--distinct' in sys.argv:
 for i in range(2,6):
  other=http.server.ThreadingHTTPServer((f'127.0.0.{i}',server.server_port),Local)
  threading.Thread(target=other.serve_forever,daemon=True).start()
threading.Thread(target=server.serve_forever,daemon=True).start()
for n in ('src','ui'):shutil.copytree(base/n,work/n)
for n in ('Cargo.toml','Cargo.lock','build.rs'):shutil.copyfile(base/n,work/n)
manifest=work/'Cargo.toml'
manifest.write_text(manifest.read_text('utf8').replace('name = "Mono"','name = "MonoBench"'),'utf8')
if smoke:
 p=work/'src/shield.rs'
 p.write_text(p.read_text('utf8').replace('const DOMAINS: &[&str] = &[','const DOMAINS: &[&str] = &["tracker.invalid",'),'utf8')
if smoke:
 import zipfile
 with zipfile.ZipFile(work/'test.zip','w',zipfile.ZIP_DEFLATED) as z:
  z.writestr('addon/manifest.json',json.dumps(dict(name='Mono QA',version='1.0',manifest_version=3,action=dict(default_popup='popup.html'))))
  z.writestr('addon/popup.html','<title>Mono Popup</title>Hello')
 p=work/'src/extensions.rs'
 s=p.read_text('utf8').replace('let Some(source) = choose(h)', 'let Some(source) = Some(std::env::current_dir()?.join("test.zip"))').replace('if MessageBoxW(', 'if true || MessageBoxW(')
 p.write_text(s,'utf8')
p=work/'src/engine.rs'
p.write_text(p.read_text('utf8').replace('match op {','''match op {
            "probe-dom"=>{
                let web=&self.views[&self.active].web;
                web.ExecuteScript(windows::core::w!("if(window.sample[123]===39&&document.querySelector('input').value===location.pathname)document.title='Ready '+Date.now()"),None)?;
            }
            "screen-test"=>{
                let page=&self.views[&self.active];
                let mut r=RECT::default();
                GetWindowRect(self.content,&mut r)?;
                let mut info=MONITORINFO{cbSize:std::mem::size_of::<MONITORINFO>() as u32,..Default::default()};
                GetMonitorInfoW(MonitorFromWindow(hwnd,MONITOR_DEFAULTTONEAREST),&mut info).ok()?;
                let mut visible=BOOL::default();
                self.views[&0].ctrl.IsVisible(&mut visible)?;
                let mut outer=RECT::default();
                GetWindowRect(hwnd,&mut outer)?;
                self.post(json!({"event":"screen-test","fills":r==info.rcMonitor,"bar":visible.as_bool(),"max":IsZoomed(hwnd).as_bool(),"outer":[outer.left,outer.top,outer.right,outer.bottom]}));
                if let Some(on)=c["on"].as_bool(){
                    let expr=if on {"document.documentElement.requestFullscreen()"} else {"document.exitFullscreen()"};
                    let args=json!({"expression":expr,"userGesture":true});
                    page.web.CallDevToolsProtocolMethod(windows::core::w!("Runtime.evaluate"),&HSTRING::from(args.to_string()),&CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_,_|Ok(()))))?;
                }
            }
            "fixture"=>fs::write(self.folder.join("result.json"),c.to_string())?,''',1),'utf8')
p=work/'src/main.rs'
s=p.read_text('utf8')
s=s[:s.index("fn profile()")]+ 'fn profile()->PathBuf{ PathBuf::from(r"'+str(work/'profile')+'") }\n'+s[s.index("unsafe fn run()"):]
p.write_text(s,'utf8')
with (work/'ui/browser.js').open('a',encoding='utf8') as f:
 f.write('\nconst testStore='+json.dumps('--store' in sys.argv)+';\nconst testAdblock='+json.dumps('--adblock' in sys.argv)+';\nconst benchmarkBackground='+json.dumps(background)+';\n'+(root/'tools'/('smoke.js' if smoke else 'bench.js')).read_text('utf8').replace('PORT',str(server.server_port)).replace('127.0.0.1:', '127.0.0."+i+":' if '--distinct' in sys.argv else '127.0.0.1:'))
subprocess.run(['cargo','build','--release','--locked','--target-dir',str(root/'target')],cwd=work,check=True)
shutil.copyfile(root/'target/release/MonoBench.exe',work/'Mono.exe')
loader=root/'target/release/WebView2Loader.dll'
if loader.exists():shutil.copyfile(loader,work/'WebView2Loader.dll')
if smoke:
 profile=work/'profile'
 for private in [False,True]:
  report=profile/'result.json'
  if report.exists():report.unlink()
  prefs=profile/'preferences.json'
  original=prefs.read_bytes() if prefs.exists() else None
  subprocess.run([str(work/'Mono.exe')]+(['--private'] if private else []),cwd=work,check=True,timeout=240 if "--store" in sys.argv else 45)
  results=json.loads(report.read_text('utf8'))
  print(results,flush=True)
  assert results['ok'] and results['incognito']==private
  if private:assert original==prefs.read_bytes()
  else:
   data=json.loads(prefs.read_bytes())
   assert data['pins'] and data['history'] and data['session']
 sys.exit(0)
proc=subprocess.Popen([str(work/'Mono.exe')],cwd=work)
start=time.monotonic()
for t in ((6,21) if background else (6,21,40,50,60)):
 time.sleep(max(0,t-time.monotonic()+start))
 if proc.poll() is not None:break
 command="$ids=(Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\"|Where-Object CommandLine -like '*"+work.name+"*').ProcessId; $ids=@($ids)+"+str(proc.pid)+"; $m=Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object IDProcess -in $ids; [math]::Round(($m|Measure-Object WorkingSetPrivate -Sum).Sum/1MB,1)"
 n=subprocess.check_output(['pwsh','-NoProfile','-Command',command],text=True).strip()
 hist=work/'profile/preferences.json'
 print(f'{t}s {n} MiB history={len(json.loads(hist.read_text("utf8"))["history"]) if hist.exists() else 0}',flush=True)
proc.wait(timeout=25)

if not background:
 result=json.loads((work/'profile/result.json').read_text('utf8'))
 print('DOM response ms',result['times'])
 assert len(result['times'])==5 and all(0<=t<500 for t in result['times'])
