"""Tiêm lỗi tại từng bảng: với mỗi nghiệp vụ, mỗi bảng nó ghi, đặt trigger RAISE(ABORT) sau dòng ghi đầu tiên rồi gọi API.
Mong: trả lỗi và mọi bảng khác không đổi (hoàn tác trọn). Không sửa mã nguồn; chỉ trên dữ liệu thử."""
import sys,json,hashlib,time,os; sys.path[:0]=[__import__('os').path.dirname(__import__('os').path.abspath(__file__))+x for x in('','/cases')]
import vabx; from vabx import *; import rich as R, sqlite3
SKIP={'session','sqlite_sequence'}
def digest(p):
    k=sqlite3.connect(f'file:{p}?mode=ro',uri=True,timeout=10); k.text_factory=bytes; d={}
    try:
        k.execute('BEGIN')
        for (n,) in k.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall():
            n=n.decode()
            if n in SKIP: continue
            h=hashlib.md5();
            for r in k.execute(f'SELECT * FROM "{n}"'): h.update(repr(r).encode())
            d[n]=h.digest()
    finally: k.close()
    return d
class FC(Client):
    mode=None; plan=None; rec=None; i=0; quiet=False
    def call(s,m,p,b=None,key=None,**kw):
        if m=='GET' or FC.mode is None or getattr(FC,'busy',0): return super().call(m,p,b,key,**kw)
        path=f'{s.srv.root}/data/{s.dcode}.vab'; i=FC.i; FC.i+=1
        if FC.mode=='rec':
            a=digest(path); r=super().call(m,p,b,key,**kw); z=digest(path); FC.rec.append(dict(i=i,op=f'{m} {p}',st=r.status,tables=sorted(t for t in z if z[t]!=a.get(t)))); return r
        pl=FC.plan[i] if i<len(FC.plan) else None
        if pl and pl['st']<300 and shape(pl['op'])==shape(f'{m} {p}'):
            for t in pl['tables']:
                k=sqlite3.connect(path,timeout=10,isolation_level=None)
                for o in('INSERT','UPDATE','DELETE'): k.execute(f'''CREATE TRIGGER "zz_{o}" AFTER {o} ON "{t}" BEGIN SELECT RAISE(ABORT,'audit failpoint'); END''')
                k.close(); a=digest(path); err=None
                try: r=super().call(m,p,b,key,**kw); st=r.status; body=r.raw[:160].decode('utf8','replace')
                except Exception as e: st=0; body=repr(e)
                z=digest(path); k=sqlite3.connect(path,timeout=10,isolation_level=None)
                for o in('INSERT','UPDATE','DELETE'): k.execute(f'DROP TRIGGER "zz_{o}"')
                k.close(); ch=sorted(x for x in z if z[x]!=a.get(x)); FC.rec.append(dict(i=i,op=shape(f'{m} {p}'),fail_at=t,status=st,changed=ch,resp=body))
                if 200<=st<300: return r
        elif pl and shape(pl['op'])!=shape(f'{m} {p}'): FC.rec.append(dict(i=i,op=f'{m} {p}',lech=pl['op']))
        return super().call(m,p,b,key,**kw)
import re
def shape(o): return re.sub(r'[0-9a-f]{8}-[0-9a-f-]{27}|/\d+(?=/|$)',lambda m:'/{n}' if m[0][0]=='/' else '{id}',o)
vabx.Client=FC
def extra(c,I):
    """Sửa, bỏ ghi, ghi lại, hủy, đảo, xóa: các luồng nhiều bảng rich.py chưa có."""
    def t(f):
        try: return f()
        except Exception as e: print('  !! extra',str(e)[:200])
    d=c.post('/vouchers',V('PC','2026-02-03',[L('6427','111',111000)])).json; vid=d['voucher']['id']
    b=V('PC','2026-02-03',[L('6427','111',222000),L('6428','111',3000)]); b['version']=d['voucher'].get('version',1); c.put(f'/vouchers/{vid}',b); act=lambda i,a,**k:c.post(f'/vouchers/{i}/actions/{a}',k)
    act(vid,'self_post'); v=c.get(f'/vouchers/{vid}').json['voucher']; act(vid,'unpost',reason='x'); act(vid,'self_post'); act(vid,'cancel',reason='x')
    d2=c.post('/vouchers',V('PC','2026-02-04',[L('6427','111',5000)])).json['voucher']['id']; c.delete(f'/vouchers/{d2}')
    pv=c.post('/vouchers/save-and-post',V('PKT','2026-02-05',[L('6427','335',5000)]),key='f1').json['voucher']['id']; act(pv,'reverse',date='2026-02-06',reason='x')
    p=buy(c,no='0000901',date='2026-02-07',amount=1000000,qty='10').json; i=p.get('id') or p.get('voucher_id') or p['voucher']['id']; bb=dict(date='2026-02-07',partner='NCC1',settlement='credit',invoice=dict(form_no='1',series='C26TAA',number='0000901',date='2026-02-07'),lines=[dict(item='H1',warehouse='K1',qty='12',amount=1200000,vat_code='10')])
    T=f'/trade/documents/{i}'; c.put(T,bb); c.post(T+'/unpost',{'reason':'x'}); c.post(T+'/post',{}); c.put(T+'/due',{'due_date':'2026-03-31'}); c.post(T+'/cancel',{'reason':'x'})
    R_={'reason':'x'}; I=I; g=lambda n,*k: next((I[n][z] for z in k if isinstance(I.get(n),dict) and I[n].get(z)),None) if I.get(n) is not None else None
    ls=lambda p: (lambda j: j if isinstance(j,list) else next((v for v in (j or {}).values() if isinstance(v,list)),[]))(c.get(p).json)
    def last(p,*k):
        x=ls(p); return next((x[0][z] for z in (k or ('id','run_id','voucher_id')) if x and x[0].get(z) is not None),'KHONG')
    c.post(f"/trade/adjustments/{last('/trade/adjustments')}/cancel",R_); c.post('/trade/purchase-costs',dict(date='2026-02-08',partner='NCC1',settlement='credit',amount=100000,vat_code='10',allocate='value',memo='',description='VC',targets=[dict(voucher_id=(I['buy'].get('id') or I['buy'].get('voucher_id') or (I['buy'].get('voucher') or {}).get('id')))]))
    c.post('/assets/runs/2026-02/cancel',R_); a_=ls('/assets');
    aid=a_[0]['id']; c.post(f'/assets/{aid}/transfer',dict(date='2026-02-10',department='PB1',expense_account='6427',reason='x')); c.post(f'/assets/{aid}/upgrade',dict(date='2026-02-11',amount=5000000,credit_account='111',reason='x')); c.post(f'/assets/{aid}/dispose',dict(date='2026-02-28',reason='x'))
    d=[x for x in ls('/stock/docs')];
    for x in d[:2]: c.post(f"/stock/docs/{x['id']}/post",{}); c.post(f"/stock/docs/{x['id']}/unpost",R_); c.post(f"/stock/docs/{x['id']}/cancel",R_)
    k=last('/stock/counts'); c.post(f'/stock/counts/{k}/process',{}); c.post(f'/stock/counts/{k}/cancel',R_); c.post(f"/prodcost/runs/{last('/prodcost/runs')}/cancel",R_); c.post(f"/overhead/runs/{last('/overhead/runs')}/cancel",R_); c.post(f"/assemblies/{last('/assemblies')}/cancel",R_)
    m=c.post('/payroll/runs',dict(month='2026-02',note='')).json; r=(m or {}).get('id') or last('/payroll/runs'); c.post(f'/payroll/runs/{r}/recalc',{}); c.post(f'/payroll/runs/{r}/post',{}); c.post(f'/payroll/runs/{r}/pay',dict(date='2026-02-28',account='112')); c.post(f'/payroll/runs/{r}/cancel',R_)
    c.post(f"/advances/settlements/{last('/advances/settlements')}/cancel",R_);
    l=last('/loan-contracts'); c.post('/loan-interest',{'from':'2026-03-01','to':'2026-03-31','contracts':[{'contract_id':l}]}); c.post(f"/loan-interest/{last('/loan-interest')}/cancel",R_)
    ks=c.post('/closing',{'from':'2026-02-01','to':'2026-02-28'})
    ob=obj(c,'KG1')['id']; post_v(c,'PKT','2026-02-20',[L('131','511',7000,debit_object=ob)]); c.post('/objects/KG1/merge',dict(into='KH2',date='2026-02-28',reason='x'))
    item(c,'G1'); item(c,'G2'); recv(c,'G1','2026-02-20',5,50000); c.post('/stock/items/G1/merge',dict(into='G2',date='2026-02-28',reason='x'))
    asset(c,'M9',in_service='2026-03-01'); z=[x for x in ls('/assets') if x.get('code')=='M9'][0]['id']; c.post(f'/assets/{z}/increase',dict(source_account='112',date='2026-03-01')); arun(c,'2026-02'); arun(c,'2026-03')
    c.post(f'/assets/{z}/upgrade',dict(added_cost=20000000,months=60,source_account='112',date='2026-04-10')); c.post(f'/assets/{z}/dispose',dict(date='2026-04-20',reason='bán',sale=dict(partner='KH1',amount=30000000,vat_code='10',description='Bán',invoice=dict(form_no='1',series='C26TBB',number='0000300',date='2026-04-20')))); c.post(f'/assets/{z}/undispose',{})
    c.post('/stock/provisions',dict(as_of='2026-03-31',memo='',lines=[dict(item='G2',nrv_unit=9000,note='')])); c.post('/jobcost/runs',dict(kind='project',code='CT1',date='2026-03-31',wip_close=0,memo=''))
    c.post('/stock/transfers',dict(item='G2',from_warehouse='K1',to_warehouse='K2',date='2026-03-02',qty='1',memo='')); c.post('/assemblies',dict(kind='assemble',date='2026-03-03',inputs=[dict(item='G2',warehouse='K1',qty='1')],outputs=[dict(item='TP1',warehouse='K1',qty='1')],memo='')); c.post(f"/assemblies/{last('/assemblies')}/cancel",R_)
    c.post('/trade/offset',dict(date='2026-03-05',customer='KH1',supplier='NCC1',amount=1000,memo='',reason='x',three_party_reason='Biên bản cấn trừ ba bên')); c.post('/payroll/advances',dict(employee=1,date='2026-03-05',amount=100000,account='111')); c.post('/deferred-revenues/runs',{'month':'2026-02'}); c.post('/deferred-revenues/runs/2026-02/cancel',R_)
    r0=c.post('/orders',dict(kind='purchase_order',date='2026-03-05',partner='NCC1',memo='',lines=[dict(description='DV',qty='1',unit_price=1000,vat_code='10')])).json
    c.post('/closing/fx-revaluation',dict(date='2026-03-31')); lock(c,'2026-01'); c.post(f"/periods/{pid(c,'2026-01')}/unlock",dict(reason='x',confirm=True,acknowledged=True)); c.put('/roles/KTTT',dict(grants=[dict(function='payroll',actions=1)])); c.post('/accounts',dict(code='64281',name='Con',parent=acc_id(c,'6428'))); c.put('/company',{**(c.get('/company').json or {}),'address':'HN2'})
def go(mode,plan=None):
    s=Server(); c=create(s,'rich'); FC.rec=[]; FC.i=0; FC.plan=plan; FC.mode=mode
    try: I=R.rich(c,log=lambda *a:print(mode,*a) if mode=='rec' else None); extra(c,I)
    finally: FC.mode=None; vf=c.get('/system/verify').raw[:200]; s.close()
    return FC.rec,vf
if __name__=='__main__':
    t=time.time(); plan,v=go('rec'); print('nghiệp vụ',len(plan),'thành công',sum(x['st']<300 for x in plan),'lượt bảng',sum(len(x['tables']) for x in plan if x['st']<300),round(time.time()-t),'s',v)
    for x in plan:
        if x['st']>=300: print('  hỏng ở lượt ghi nhận',x['i'],x['op'],x['st'])
    json.dump(plan,open(OUT+'/fault_plan.json','w'),ensure_ascii=False,indent=0)
    if len(sys.argv)>1: sys.exit()
    rec,v=go('fault',plan); json.dump(rec,open(OUT+'/fault_result.json','w'),ensure_ascii=False,indent=0); n=[r for r in rec if 'fail_at' in r]; print('lượt tiêm',len(n),'| hoàn tác trọn',sum(1 for r in n if not r['changed'] and not 200<=r['status']<300),round(time.time()-t),'s',v)
    for r in rec:
        if 'lech' in r or r.get('changed') or 200<=r.get('status',0)<300: print('  ',str(r)[:420])
