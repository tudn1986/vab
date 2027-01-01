import sys,csv,json,re,collections,time; sys.path[:0]=[__import__('os').path.dirname(__import__('os').path.abspath(__file__))+x for x in('','/cases')]
from vabx import *; import vabx
from rich import rich
from concurrent.futures import ThreadPoolExecutor
O=json.load(open(OUT+'/openapi.json')); S=O['components']['schemas']
R=list(csv.DictReader(open(OUT+'/routes.csv',encoding='utf-8-sig'))); res=collections.defaultdict(dict); Z='00000000-0000-7000-8000-000000000000'
def fill(p,mode='uuid'):
    def f(m):
        n=m.group(1)
        if n in('month',): return '2026-01'
        if n in('date',): return '2026-01-31'
        if n=='currency': return 'USD'
        return {'uuid':Z,'num':'1','bad':'%27%20OR%201%3D1','neg':'-1','big':'99999999999999999999'}[mode]
    return re.sub(r'\{(\w+)\}',f,p)
def gen(v,mode,d=0):
    if '$ref' in v: v=S.get(v['$ref'].split('/')[-1],{})
    if 'enum' in v: return v['enum'][0]
    for k in('oneOf','anyOf','allOf'):
        if k in v: x=[y for y in v[k] if y.get('type')!='null']; return gen(x[0],mode,d+1) if x and d<6 else None
    t=v.get('type'); t=[x for x in t if x!='null'][0] if isinstance(t,list) else t
    if t=='object' or 'properties' in v:
        return {k:gen(x,mode,d+1) for k,x in v.get('properties',{}).items()} if d<6 else {}
    if t=='array': return [gen(v.get('items',{}),mode,d+1)] if d<6 else []
    if t in('integer','number'): return {'max':9223372036854775807,'min':-9223372036854775808,'zero':0,'str':1}[mode]
    if t=='boolean': return True
    if t=='string':
        if v.get('format')=='uuid': return Z
        if v.get('format')=='date' or 'ngày' in v.get('description','').lower(): return '9999-12-31' if mode=='max' else '2026-01-31'
        return {'max':'x','min':'','zero':'2026-01-31','str':'\u0000\'"<>;--%'+'Ầ'*3000}[mode]
    return None
def body(m,p):
    o=O['paths'].get(p,{}).get(m.lower(),{}); b=(o.get('requestBody') or {}).get('content',{}); return next(iter(b.values()),{}).get('schema') if b else None
def call(srv,tok,m,p,b=None,raw=None,ct='application/json'):
    try:
        r=srv.req(m,p,b,tok,raw=raw,headers={'Content-Type':ct} if raw is not None else None,timeout=60); return r.status,r.code,r
    except Exception as e: return -1,type(e).__name__,None
s=Server(); c=create(s,'rich'); rich(c,lambda *a:None); print('dữ liệu xong',flush=True)
ex=ThreadPoolExecutor(6)
def f1(r): st,cd,_=call(s,None,r['method'],fill(r['path']),{} if r['method']!='GET' else None); return r,st,cd
bad1=[(r['method'],r['path'],r['gate'][:6],st,cd) for r,st,cd in ex.map(f1,[r for r in R if not r['gate'].startswith('Public')]) if st!=401]
print('Không mã phiên: khác 401:',bad1)
c.ok('PUT','/roles/XEM',dict(grants=[])); u0=user(c,'khong',['XEM'])
def f2(r): st,cd,x=call(s,u0.t,r['method'],fill(r['path']),{} if r['method']!='GET' else None); return r,st,cd,x
rr=list(ex.map(f2,[r for r in R if not r['gate'].startswith('Public') and 'logout' not in r['path']])); bad2=[(r['method'],r['path'],r['gate'],st,cd) for r,st,cd,_ in rr if not r['gate'].startswith('Auth') and st!=403]; print('Không quyền: route Perm/Admin khác 403:',bad2)
print('Không quyền, route Auth trả 200:',[(r['method'],r['path'],len(x.raw)) for r,st,cd,x in rr if r['gate'].startswith('Auth') and st==200])
A=dict(USE=1,CREATE=2,EDIT=4);
src=open(REPO+'/crates/vab-domain/src/permission.rs').read(); bits={m.group(1):(int(eval(m.group(2).replace('_',''))).bit_length()-1) for m in re.finditer(r'const (\w+)\s*=\s*([0-9xa-fb_<< ]+);',src)}; print('cờ quyền',bits)
json.dump(bits,open(OUT+'/bits.json','w')); snake=lambda x:re.sub(r'(?<!^)(?=[A-Z])','_',x).lower(); M_={}
for role in('KTT','KTTH','KTTT','TQ'):
    u=user(c,'r'+role.lower(),[role]); g={x['function']:x['actions'] for x in u.ok('GET','/auth/me')['grants']}
    def f3(r): st,cd,_=call(s,u.t,r['method'],fill(r['path']),{} if r['method']!='GET' else None); return r,st,cd
    for r,st,cd in ex.map(f3,[r for r in R if r['gate'].startswith('Perm') or r['gate'].startswith('Admin')]):
        if r['gate'].startswith('Admin'): allow=False
        else: allow=bool(g.get(snake(r['func']),0)>>bits[r['act']]&1)
        M_.setdefault((r['method'],r['path']),{})[role]=(allow,st)
mis=[(k,role,v) for k,d in M_.items() for role,v in d.items() if (v[1]==403)==v[0]]; print('Lệch ma trận quyền:',len(mis)); [print('  ',x) for x in mis[:40]]
json.dump([dict(method=k[0],path=k[1],**{r:v for r,v in d.items()}) for k,d in M_.items()],open(OUT+'/authz_matrix.json','w'))
skip=('shutdown','change-password','logout','/start/','gdt','tvan','ai/settings/test'); bad4=[]; cnt=0; stat=collections.Counter()
def f4(a):
    r,mode,pm=a; p=fill(r['path'],pm); sc=body(r['method'],r['path'])
    if r['method']=='GET':
        qs={'zero':'?from=abc&to=9999-99-99&as_of=x&account=%27&year=99999&month=2026-13&date=x&q=%00&page=-1&limit=999999999','max':'?from=0001-01-01&to=9999-12-31&as_of=9999-12-31&account=111&year=9999&month=9999-12&date=9999-12-31&object=KH1&item=H1','str':'?from=2026-01-01&to=2026-12-31&as_of=2026-12-31&account=131&year=2026&month=2026-01&date=2026-01-31&q=a'}.get(mode,''); st,cd,x=call(s,c.t,'GET',p+qs)
    elif mode=='raw': st,cd,x=call(s,c.t,r['method'],p,raw=b'{"a":[1,2')
    elif mode=='arr': st,cd,x=call(s,c.t,r['method'],p,[1,'x',None])
    elif sc: st,cd,x=call(s,c.t,r['method'],p,gen(sc,mode))
    else: st,cd,x=call(s,c.t,r['method'],p,raw=b'\x00\xff\x01abc',ct='application/octet-stream')
    return r,mode,pm,st,cd
jobs=[(r,m,pm) for r in R if not any(k in r['path'] for k in skip) for m,pm in(('raw','num'),('arr','num'),('max','num'),('min','num'),('zero','num'),('str','num'),('zero','uuid'),('zero','bad'),('zero','big')) if not(r['method']=='GET' and m in('raw','arr','min'))]
order=sorted(jobs,key=lambda a:a[0]['method']=='DELETE'); t=time.time()
for r,mode,pm,st,cd in ex.map(f4,order):
    stat[st]+=1
    if st>=500 or st==-1: bad4.append((r['method'],r['path'],mode,pm,st,cd))
print('Yêu cầu dữ liệu xấu:',len(order),dict(stat),round(time.time()-t),'s'); print('Máy chủ còn chạy:',s.p.poll() is None)
g=collections.OrderedDict()
for m,p,mode,pm,st,cd in bad4: g.setdefault((m,p,st),[]).append(f'{mode}/{pm}')
for k,v in g.items(): print('  5xx/đứt:',k,v)
json.dump(bad4,open(OUT+'/sweep_5xx.json','w')); v=c.get('/system/verify'); print('verify sau quét',v)
s.close()
