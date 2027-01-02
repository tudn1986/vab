import sys,os; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from vabx import OUT,REPO,CLI
import re,sys,csv,collections
S=sys.argv[1]; out=sys.argv[2]
src=open(S+'/endpoints.rs',encoding='utf-8').read()
alias=dict((a,m) for m,a in re.findall(r'(handlers_\w+) as (\w+)',src))
rows=[]
for m in re.finditer(r'^\s*(GET|POST|PUT|DELETE|PATCH) "([^"]+)" => (\w+)::(\w+), (Public|Auth|Admin|Perm\(F::(\w+), A::(\w+)\)), "((?:[^"\\]|\\.)*)"([^;]*);',src,re.M):
    line=src[:m.start()].count('\n')+1
    rows.append(dict(method=m[1],path=m[2],handler=alias.get(m[3],m[3])+'::'+m[4],gate=m[5],func=m[6] or '',act=m[7] or '',summary=m[8],schema=m[9].strip(),line=line))
print(len(rows))
decl=re.findall(r'^\s*(GET|POST|PUT|DELETE|PATCH) "/api',src,re.M); print('declared lines',len(decl))
c=collections.Counter(r['method'] for r in rows); print(c)
print(collections.Counter(r['gate'].split('(')[0] for r in rows))
w=csv.DictWriter(open(out,'w',encoding='utf-8-sig',newline=''),fieldnames=list(rows[0])); w.writeheader(); w.writerows(rows)
print('dup',[k for k,v in collections.Counter((r['method'],r['path']) for r in rows).items() if v>1])
