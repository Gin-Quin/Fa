import json,os,subprocess
from pathlib import Path
r=Path(__file__).parent
w=Path('/home/castor/benches/fa/t44-top-level-loop-item')
os.environ['PATH']=str(Path.home()/'.bun/bin')+':'+str(Path.home()/'.local/bin')+':'+os.environ['PATH']
os.environ['LD_LIBRARY_PATH']=str(Path.home()/'.local/llvm18/usr/lib/x86_64-linux-gnu')
results=[]
for f in sorted(r.glob('*.fa')):
 for mode in ['check','bun','wasm0']:
  if mode=='check': cmd=[w/'target/debug/fa','check',f]
  elif mode=='bun': cmd=[w/'target/debug/fa','run',f]
  else: cmd=[w/'target/debug/examples/build',f,'--target=wasm','-O0','--leak-check','--output='+str(r/'artifacts'/f.stem/mode),'--run']
  p=subprocess.run(list(map(str,cmd)),capture_output=True,timeout=10)
  record={'file':f.name,'mode':mode,'command':list(map(str,cmd)),'exit':p.returncode,'stdout':p.stdout.decode(),'stderr':p.stderr.decode()}
  results.append(record)
  print(f.name,mode,p.returncode,repr(record['stdout'][:160]),record['stderr'][:350],flush=True)
(r/'probe.json').write_text(json.dumps(results,indent=2)+'\n')
