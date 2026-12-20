import json
from pathlib import Path
source=Path(__file__).with_name('nested-default-forward-matrix.py').read_text()
exec(source.split('results=[]')[0])
results=[]
def record(cmd):
 result={'command':list(map(str,cmd)),**run(list(map(str,cmd)))};results.append(result);return result
for name in ['parameter-pattern','present-field-default']:
 f=r/(name+'.fa')
 for action in ['check','run']: print(name,action,record([w/'target/debug/fa',action,f]),flush=True)
 for target in ['node','web']:
  out=r/'js'/name
  record([w/'target/debug/fa','build',f,'--target='+target,'--output='+str(out)])
  cmd=['node',out/target/'main.js'] if target=='node' else ['node','--no-warnings','--experimental-vm-modules',w/'packages/cli/tests/programs/web-runner.mjs',out/target/'main.js']
  print(name,target,record(cmd),flush=True)
for name in ['object-binding-unique.foreign.fa','catch-forward-unique.foreign.fa','when-forward-unique.foreign.fa']:
 print(name,record([w/'target/debug/fa','check',r/name]),flush=True)
record([w/'target/debug/fa','run',r/'object-binding-unique.foreign.fa'])
(r/'supplement.json').write_text(json.dumps(results,indent=2)+'\n')
