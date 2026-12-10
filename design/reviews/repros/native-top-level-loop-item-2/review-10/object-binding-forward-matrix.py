import json, os, selectors, signal, subprocess, time
from pathlib import Path
r=Path(__file__).parent
w=Path('/home/castor/benches/fa/t44-top-level-loop-item')
os.environ['PATH']=os.path.expanduser('~/.cargo/bin:~/.bun/bin:~/.local/bin').replace('~/',os.path.expanduser('~/'))+':'+os.environ['PATH']
os.environ['LD_LIBRARY_PATH']=os.path.expanduser('~/.local/llvm18/usr/lib/x86_64-linux-gnu')
def run(cmd):
 p=subprocess.Popen(cmd,cwd=w,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,start_new_session=True)
 s=selectors.DefaultSelector(); s.register(p.stdout,selectors.EVENT_READ)
 data=bytearray(); end=time.monotonic()+5; reason=''
 while s.get_map():
  if time.monotonic()>end or len(data)>4096:
   reason='timeout' if time.monotonic()>end else 'output limit'
   try: os.killpg(p.pid,signal.SIGKILL)
   except ProcessLookupError: pass
   break
  for key,_ in s.select(.05):
   piece=os.read(key.fileobj.fileno(),4096)
   if piece: data.extend(piece)
   else: s.unregister(key.fileobj)
 p.wait(); s.close();p.stdout.close()
 return {'exit':p.returncode,'stop':reason,'output':data[:4096].decode(errors='replace')}
results=[]
for which,builder in [('head',str(w/'target/debug/examples/build')),('base','/tmp/t44/build-base')]:
 for target in ['native','wasm','native-freestanding']:
  for opt in [0,3]:
   cmd=[builder,str(r/'object-binding-forward.fa'),'--target='+target,'-O'+str(opt),'--leak-check','--output=/tmp/t44/artifacts/r10-object-binding-forward-'+which+'-'+target+str(opt),'--run']
   result={'which':which,'target':target,'opt':opt,'command':cmd,**run(cmd)}
   results.append(result);print(json.dumps(result),flush=True)
(r/'object-binding-forward-matrix.json').write_text(json.dumps(results,indent=2)+'\n')
