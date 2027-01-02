import sys,time,json,statistics as S,random; sys.path[:0]=[__import__('os').path.dirname(__import__('os').path.abspath(__file__))+x for x in('','/cases')]
import os; pass
from vabx import *; from concurrent.futures import ThreadPoolExecutor
N=int(sys.argv[1]) if len(sys.argv)>1 else 6000
s=Server(); c=create(s,'perf'); wh(c); item(c);
for i in range(50): obj(c,f'KH{i}')
ids=[o['id'] for o in c.ok('GET','/objects') if o['code'].startswith('KH')]; random.seed(1); lat=[]
def one(i):
    d='2026-%02d-%02d'%(i%12+1,i%28+1); l=[L('131','511',random.randint(1,900)*1000,debit_object=ids[i%50]) for _ in range(4)]; t=time.time(); r=c.post('/vouchers/save-and-post',V('PKT',d,l)); lat.append(time.time()-t); return r.ok
t=time.time();
with ThreadPoolExecutor(6) as ex: ok=sum(ex.map(one,range(N)))
dt=time.time()-t; P=lambda x,p:round(sorted(x)[min(len(x)-1,int(len(x)*p))]*1000,1)
R=dict(chung_tu=ok,dong_so=q(s,'SELECT COUNT(*) FROM ledger_line',code='perf')[0][0],giay=round(dt,1),ct_moi_giay=round(ok/dt,1),luu_ghi=dict(p50=P(lat,.5),p95=P(lat,.95),p99=P(lat,.99)),tep_MB=round(os.path.getsize(s.root+'/data/perf.vab')/1e6,1))
rd={}
Q={'trial-balance':'/reports/trial-balance?from=2026-01-01&to=2026-12-31','ledger 131 cả năm':'/reports/ledger?account=131&from=2026-01-01&to=2026-12-31','sổ chi tiết 131 một KH':f'/reports/detail-ledger?account=131&object=KH1&from=2026-01-01&to=2026-12-31','B01':'/reports/statements/B01?from=2026-01-01&to=2026-12-31','B02':'/reports/statements/B02?from=2026-01-01&to=2026-12-31','bàn làm việc':'/reports/dashboard?as_of=2026-12-31&months=6','danh sách chứng từ':'/vouchers?type=PKT','tuổi nợ 131':'/reports/debt-invoices?account=131&as_of=2026-12-31','lưới chứng từ':'/vouchers/grid?types=PKT&from=2026-01-01&to=2026-12-31','verify':'/system/verify'}
for n,p in Q.items():
    x=[]; r=None
    for _ in range(12 if n!='verify' else 3): t=time.time(); r=c.get(p); x.append(time.time()-t)
    rd[n]=dict(ma=r.status,p50=P(x,.5),p95=P(x,.95),KB=round(len(r.raw)/1024))
R['doc_ms']=rd
w=[]; stop=[0]
def wr(k):
    x=[]
    for i in range(60): t=time.time(); c.post('/vouchers/save-and-post',V('PKT','2026-12-20',[L('112','4118',1000)])); x.append(time.time()-t)
    return x
def rdx(k):
    x=[]
    for i in range(6): t=time.time(); c.get(Q['trial-balance'] if i%2 else Q['bàn làm việc']); x.append(time.time()-t)
    return x
with ThreadPoolExecutor(12) as ex: a=[ex.submit(wr,k) for k in range(2)]; b=[ex.submit(rdx,k) for k in range(10)]; W=sum((z.result() for z in a),[]); B=sum((z.result() for z in b),[])
R['dong_thoi_10_doc_2_ghi']=dict(ghi=dict(p50=P(W,.5),p95=P(W,.95),p99=P(W,.99)),doc=dict(p50=P(B,.5),p95=P(B,.95)))
rss=[l for l in open(f'/proc/{s.p.pid}/status') if l.startswith(('VmRSS','VmHWM'))]; R['ram']=[x.split(':')[1].strip() for x in rss]
t=time.time(); r=c.post('/system/backup'); R['sao_luu_giay']=round(time.time()-t,2); t=time.time(); s.stop(); R['tat_giay']=round(time.time()-t,2); t=time.time(); s.start(); R['mo_lai_giay']=round(time.time()-t,2)
print(json.dumps(R,ensure_ascii=False,indent=1)); json.dump(R,open(OUT+'/perf.json','w'),ensure_ascii=False,indent=1); s.close()
