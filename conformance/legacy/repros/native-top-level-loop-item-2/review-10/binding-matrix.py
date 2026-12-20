import json
from pathlib import Path
# Reuse the bounded process-group runner from the first focused matrix.
source=Path(__file__).with_name('nested-default-forward-matrix.py').read_text()
exec(source.split('results=[]')[0])
results=[]
for name in ['array-binding','array-rest','loop-rest','loop-tuple','nested-no-default','object-rest','tuple-binding']:
 for which,builder in [('head',str(w/'target/debug/examples/build')),('base','/tmp/t44/build-base')]:
  for target in ['native','wasm','native-freestanding']:
   for opt in [0,3]:
    cmd=[builder,str(r/(name+'.fa')),'--target='+target,'-O'+str(opt),'--leak-check','--output=/tmp/t44/artifacts/r10-'+name+'-'+which+'-'+target+str(opt),'--run']
    result={'name':name,'which':which,'target':target,'opt':opt,'command':cmd,**run(cmd)}
    results.append(result)
 print(name,[(x['which'],x['target'],x['opt'],x['exit'],x['output'][:50]) for x in results if x['name']==name],flush=True)
(r/'binding-matrix.json').write_text(json.dumps(results,indent=2)+'\n')
