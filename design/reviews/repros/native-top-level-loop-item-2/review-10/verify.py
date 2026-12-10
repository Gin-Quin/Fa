import json
from pathlib import Path
source=Path(__file__).with_name('nested-default-forward-matrix.py').read_text()
exec(source.split('results=[]')[0])
results=[]
def record(cmd):
 result={'command':list(map(str,cmd)),**run(list(map(str,cmd)))}
 results.append(result)
 return result
positives=[r.parent/'review-9'/n for n in ['pattern-default-closure.fa','pattern-default-forward.fa','pattern-default-call.fa']]+[r/n for n in ['borrowing-patterns.foreign.fa','loop-object.fa','tuple-literal.fa']]+[w/'packages/cli/tests/programs/default-callback-escapes.fa']
for f in positives:
 expected=record([w/'target/debug/fa','run',f]);good=expected['exit']==0
 for target in ['native','wasm','native-freestanding']:
  for opt in [0,3]:
   actual=record([w/'target/debug/examples/build',f,'--target='+target,'-O'+str(opt),'--leak-check','--output='+str(r/'artifacts'/f.stem/(target+str(opt))),'--run'])
   good &= (actual['exit'],actual['output'])==(expected['exit'],expected['output'])
 print(f.name,'PASS' if good else 'FAIL',flush=True)
for name in ['nested-default-forward','object-binding-forward','array-binding','array-rest','loop-rest','loop-tuple','nested-no-default','object-rest','tuple-binding','catch-forward','when-field','when-value']:
 f=r/(name+'.fa')
 checked=record([w/'target/debug/fa','check',f]);expected=record([w/'target/debug/fa','run',f]);good=checked['exit']==0 and expected['exit']==0
 for target in ['node','web']:
  out=r/'js'/name
  built=record([w/'target/debug/fa','build',f,'--target='+target,'--output='+str(out)])
  if built['exit']!=0:
   print(name,target,'refused',built['output'][:200],flush=True);continue
  cmd=['node',out/target/'main.js'] if target=='node' else ['node','--no-warnings','--experimental-vm-modules',w/'packages/cli/tests/programs/web-runner.mjs',out/target/'main.js']
  actual=record(cmd);good &= (actual['exit'],actual['output'])==(expected['exit'],expected['output'])
 print(name,'JS PASS' if good else 'JS FAIL',repr(expected['output']),flush=True)
for name in ['when-field','when-value','catch-forward']:
 for which,builder in [('head',w/'target/debug/examples/build'),('base','/tmp/t44/build-base')]:
  actual=record([builder,r/(name+'.fa'),'--target=native','-O0','--leak-check','--output='+str(r/'artifacts'/name/which),'--run'])
  print(name,which,actual['exit'],actual['output'][:200],flush=True)
for f in [r/'object-binding-unique.foreign.fa',r.parent/'review-9/pattern-default-unique.foreign.fa']:
 actual=record([w/'target/debug/fa','check',f]);print(f.name,actual['exit'],actual['output'][:200],flush=True)
(r/'verify.json').write_text(json.dumps(results,indent=2)+'\n')
