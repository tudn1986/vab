"""Chạy các ca tái hiện: python3 tests/audit/run.py tests/audit/cases/<tệp ca>.py [mã ca ...]. Bằng chứng ghi vào target/audit/evidence/<mã>.json"""
import sys,os,json,importlib.util,time,traceback,re,threading
from concurrent.futures import ThreadPoolExecutor
sys.path[:0]=[__import__('os').path.dirname(__import__('os').path.abspath(__file__))+x for x in('','/cases')]
import vabx
from vabx import *
EV=os.environ.get('EVDIR',OUT+'/evidence'); os.makedirs(EV,exist_ok=True)
CASES=[]
def case(cid,title=''):
    def d(f): CASES.append((cid,title,f)); return f
    return d
class Log:
    """Ghi lại từng lời gọi của một ca; che mật khẩu, mã phiên."""
    def __init__(s): s.steps=[]; s.checks=[]; s.notes=[]
    def call(s,m,p,b,key,r):
        bb=json.loads(re.sub(r'("[a-z_]*password"\s*:\s*)"[^"]*"',r'\1"***"',json.dumps(b,ensure_ascii=False))) if b is not None else None
        t=r.raw[:700].decode('utf-8','replace'); t=re.sub(r'("token"\s*:\s*)"[^"]*"',r'\1"***"',t)
        s.steps.append(dict(req=f'{m} {p}',body=bb,key=key,status=r.status,resp=t))
    def note(s,k,v): s.notes.append({k:v})
    def eq(s,what,expected,actual):
        ok=expected==actual; s.checks.append(dict(what=what,expected=expected,actual=actual,ok=ok)); return ok
class LC(Client):
    log=None
    def call(s,m,p,b=None,key=None,**kw):
        r=super().call(m,p,b,key,**kw)
        if s.log is not None and not getattr(s,'quiet',False): s.log.call(m,p,b,key,r)
        return r
vabx.Client=LC
def run_one(srv,cid,title,f):
    code=re.sub(r'[^a-z0-9]','',cid.lower())+'x'; log=Log(); t=time.time()
    try:
        c=vabx.create(srv,code); c.log=log; c.code=code
        res=f(c,log)
    except Exception as e:
        res='ERROR'; log.note('exception',traceback.format_exc()[-1500:])
    o=dict(id=cid,title=title,result=res,checks=log.checks,notes=log.notes,steps=log.steps,secs=round(time.time()-t,1),build='23c5d2442866…',data=code)
    json.dump(o,open(f'{EV}/{cid}.json','w'),ensure_ascii=False,indent=1,default=str)
    return o
def main():
    sys.modules['run']=sys.modules['__main__']
    sp=importlib.util.spec_from_file_location('cases',sys.argv[1]); m=importlib.util.module_from_spec(sp); sp.loader.exec_module(m)
    want=set(sys.argv[2:]); cs=[c for c in CASES if not want or c[0] in want]
    srv=Server()
    try:
        with ThreadPoolExecutor(4) as ex:
            for o in ex.map(lambda c: run_one(srv,*c),cs):
                print(f"{o['id']:7} {str(o['result']):10} {o['secs']}s {o['title'][:90]}")
                for k in o['checks']:
                  if os.environ.get('V') or not k['ok'] or o['result'] not in('CONFIRMED',): print('      ','ok ' if k['ok'] else 'LỆCH',k['what'],'| mong:',str(k['expected'])[:120],'| thực:',str(k['actual'])[:200])
                if os.environ.get('V') or o['result']!='CONFIRMED':
                    for n in o['notes']: print('       ·',str(n)[-600:] if 'exception' in n else str(n)[:330])
    finally:
        if srv.p.poll() is not None: print('SERVER DIED',srv.p.returncode)
        srv.close()
if __name__=='__main__': main()
