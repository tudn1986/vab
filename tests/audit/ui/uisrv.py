import sys; sys.path[:0]=[__import__('os').path.dirname(__import__('os').path.abspath(__file__))+x for x in('/..','/../cases')]
from vabx import *; from rich import rich; import json,time
s=Server(); a=create(s,'conga',company_name='CÔNG TY A THỬ'); I=rich(a,lambda *x:None); b=create(s,'congb',company_name='CÔNG TY B THỬ',tax_code='0309876543'); post_v(b,'PC','2026-01-10',[L('6427','111',123456)]) ; a.put('/company',dict())
json.dump(dict(port=s.port,root=s.root,ta=a.t,tb=b.t,pid=s.p.pid),open(OUT+'/srv.json','w')); print('up',s.port,flush=True)
while s.p.poll() is None and not os.path.exists(OUT+'/stop'): time.sleep(.5)
s.close()
