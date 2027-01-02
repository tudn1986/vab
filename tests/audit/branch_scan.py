"""PGV-24 (SEC-008): quét mọi đường API bằng người chỉ thuộc CN1, trên bộ dữ liệu nhiều phân hệ (rich.py) lập ở CN2.
Dùng: AUDIT_OUT=<thư mục> VAB_BIN=... python3 tests/audit/branch_scan.py   Kết quả: <AUDIT_OUT>/duong-chi-nhanh.tsv
Chạy trên bản chưa sửa (không có đường /user-branches) thì gán chi nhánh lúc tạo người dùng, vẫn quét được."""
import sys,os,re,json,io,zipfile,collections; H=os.path.dirname(os.path.abspath(__file__)); sys.path[:0]=[H,H+'/cases']
from vabx import *; from rich import rich
SKIP=('/gdt/captcha','/gdt/login','/gdt/sync','/gdt/query','/gdt/detail','/gdt/tvan/','/gdt/invoices/{id}/fetch-xml','/ai/settings/test','/auth/','/system/shutdown')
s=Server(); c=create(s,'rich')
for x in('CN1','CN2'): c.ok('POST','/branches',dict(code=x,name=x))
c.ok('PUT','/branches/current',{'branch':'CN2'}); bad=[]; I=rich(c,lambda *a:bad.append(a)); print('dữ liệu CN2 xong; bước không lập được:',len(bad),[str(b[1]) for b in bad])
c.ok('PUT','/branches/current',{'branch':'CN1'}); obj(c,'KHA'); post_v(c,'PKT',D+'01-28' if (D:='2026-') else '',[L('6427','111',777000)]); c.ok('PUT','/branches/current',{'branch':''})
c.ok('POST','/users',dict(username='lan',password=PW,role_codes=['KTT'],self_posting=True,all_branches=False,branches=['CN1'])); u=login(s,'lan',PW,'rich')
for old,new in((PW,PW+'-tam'),(PW+'-tam',PW)): u=Client(s,u.ok('POST','/auth/change-password',dict(old_password=old,new_password=new))['token'],'rich')
W="JOIN branch b ON b.id=v.branch_id WHERE b.code='CN2'"
import uuid as U
vs=q(s,f"SELECT v.id,v.voucher_no,v.voucher_type FROM voucher v {W}",code='rich'); ids=[str(U.UUID(bytes=x[0])) for x in vs]
trace={i:'mã chứng từ' for i in ids}; trace.update({x[1]:'số chứng từ' for x in vs if x[1]})
trace.update({x[0]:'số phiếu kho' for x in q(s,f"SELECT d.doc_no FROM stock_doc d JOIN voucher v ON v.id=d.voucher_id {W}",code='rich')})
def digest():
    o=[]
    for t,k in [('voucher','id'),('voucher_line','voucher_id'),('ledger_entry','voucher_id'),('trade_doc','voucher_id'),('trade_line','voucher_id'),('invoice_line','voucher_id'),('stock_move','voucher_id'),('stock_doc','voucher_id'),('payroll_run','voucher_id'),('payroll_payment','voucher_id'),('asset_run','voucher_id'),('advance_settlement','voucher_id'),('loan_voucher','voucher_id'),('loan_interest','voucher_id'),('assembly','completion_voucher_id')]:
        o.append((t,sorted(map(repr,q(s,f"SELECT t.* FROM {t} t JOIN voucher v ON v.id=t.{k} {W}",code='rich')))))
    return o
def text(r):
    if r.raw[:2]!=b'PK': return r.raw.decode('utf-8','replace')
    z=zipfile.ZipFile(io.BytesIO(r.raw)); return ' '.join(z.read(n).decode('utf-8','replace') for n in z.namelist())
tok=re.compile(r'[A-Za-z0-9_./-]+')
def leak(r):
    if not r.ok: return None
    t=set(tok.findall(text(r))); return next((x for x in trace if x in t),None)
O=c.ok('GET','/openapi.json')['paths']
NUM=[str(i) for i in range(1,7)]; KINDS=['purchase','sale','department','project','cash','receipts','receipt','issue','input','output','sales_order','purchase_order']
KD=['trial-balance','journal','ledger','by-dimension','deposit-book','deposit-summary','cash-book','vat-input','vat-output','gtgt01','s61','tndn03','kk05','qtt05','b09','b09a','B01','B02','B03','B03G','object']
VAL={'code':['B01','B02','B03','KH1','H1','HDB1'],'statement':['B02'],'list':['unit'],'action':['unpost','cancel','self_post'],'key':['period'],'month':['2026-01'],'date':[D+'01-31'],'currency':['USD'],'employee':NUM[:2],'rid':NUM[:2],'extra_id':['1'],'version':['1'],'section':['I'],'file':['x.vab'],'kind':KD,'voucher_id':ids[:3]}
sample=[next(i for i,x in zip(ids,vs) if x[2]==t) for t in dict.fromkeys(x[2] for x in vs)]
trd=[str(U.UUID(bytes=x[0])) for t in('trade_doc','trade_adjust_doc','purchase_cost') for x in q(s,f"SELECT voucher_id FROM {t} LIMIT 2",code='rich')]
sample=list(dict.fromkeys(sample+trd)); docs=['d'+n for n in NUM[:3]]+['m'+n for n in NUM]+['v'+i for i in trd[:2]]
def fill(p,read):
    o=[p]
    for n in re.findall(r'\{(\w+)\}',p):
        v=VAL.get(n) or (docs if '/stock/docs/' in p else sample+NUM); o=[x.replace('{'+n+'}',y,1) for x in o for y in v]
    return o
Q=lambda k:f'from={D}01-01&to={D}12-31&date={D}01-31&as_of={D}12-31&month=2026-01&year=2026&account=131&object=KH1&gl_account=111&item=H1&warehouse=K1&direction={"output" if k in("sale","output") else "input"}&kind={k}&form=S35-DN&prefix=6&type=PC&limit=500&bank_account=112&route=1&dim=CT1&contract=HDB1'
before=digest(); rows=[]; leaks=[]; calls=0
for p,ms in O.items():
    for m,op in ms.items():
        m=m.upper(); sp=p.replace('/api/v1','')
        if op.get('x-permission')=='public' or any(sp.startswith(x) for x in SKIP): rows.append((m,p,op.get('x-permission'),','.join(op.get('x-flags',[])),'không quét','')); continue
        cnt=collections.Counter(); hit=None
        for f in fill(sp,m=='GET'):
            for k in (KINDS if m=='GET' else ['purchase']):
                r=u.call(m,f+'?'+Q(k),None if m=='GET' else dict(reason='x',ids=ids[:1],voucher_id=ids[0])); calls+=1
                cnt[f"{r.status} {'' if r.ok else r.code or ''}".strip()]+=1; h=leak(r)
                if r.status>=500: leaks.append((m,f,k,'5xx',r.raw[:120]))
                if h: hit=h; leaks.append((m,f,k,h,trace[h]))
        rows.append((m,p,op.get('x-permission'),','.join(op.get('x-flags',[])),'; '.join(f'{a} ×{n}' for a,n in cnt.most_common()),'HỞ '+trace[hit] if hit else 'kín'))
open(OUT+'/duong-chi-nhanh.tsv','w').write('\n'.join('\t'.join(map(str,r)) for r in rows)+'\n')
print(len(rows),'đường;',calls,'lần gọi; hở:',len({x[:1]+(x[1].split('/')[1],) for x in leaks}),'nhóm,',sum(r[5].startswith('HỞ') for r in rows),'đường')
seen=set()
for x in leaks:
    if (x[0],re.sub(r'[0-9a-f-]{36}|\d+','#',x[1])) not in seen: seen.add((x[0],re.sub(r'[0-9a-f-]{36}|\d+','#',x[1]))); print('  ',x)
after=digest(); print('Dữ liệu của CN2 giữ nguyên:',before==after); [print('   đổi:',a[0]) for a,b in zip(before,after) if a!=b]
kh=[o['id'] for o in u.ok('GET','/objects') if o['code']=='KH1'][0]; w=[]
def do(n,r): w.append((n,r.status,r.code,leak(r))); return r.json or {}
b=do('mua',buy(u,no='0009101',date=D+'03-05',amount=2000000,qty='20')); do('bán có xuất kho',sell(u,no='0009201',date=D+'03-10',line=dict(item='H1',warehouse='K1',qty='3'),amount=900000)); x=do('bán dịch vụ',sell(u,no='0009202',date=D+'03-10',amount=700000))
do('phiếu thu',u.post('/vouchers/save-and-post',V('PT',D+'03-12',[L('111','131',500000,credit_object=kh)]))); n=do('nháp PC',u.post('/vouchers',V('PC',D+'03-12',[L('6427','111',5000)]))); do('xóa nháp',u.delete('/vouchers/'+n['voucher']['id']))
do('phiếu nhập kho',u.post('/stock/docs',dict(kind='receipt',reason='NK_KHAC',date=D+'03-07',warehouse='K1',account='111',post=True,lines=[dict(item='H1',qty='5',amount=500000,lot_no='')])))
k=do('phiếu xuất kho',u.post('/stock/docs',dict(kind='issue',reason='XK_KHAC',date=D+'03-25',warehouse='K1',account='632',post=True,lines=[dict(item='H1',qty='1')]))); do('bỏ ghi phiếu xuất',u.post(f"/stock/docs/{k.get('key')}/unpost",dict(reason='x'))); do('chuyển kho',u.post('/stock/transfers',dict(item='H1',from_warehouse='K1',to_warehouse='K2',date=D+'03-12',qty='2',memo='')))
do('thẻ tài sản',u.post('/assets',dict(code='TSL',name='Máy',kind='fixed',cost_account='211',credit_account='2141',expense_account='6424',cost=60000000,life_months=60,in_service=D+'03-15'))); do('kiểm quỹ',u.post('/cash-counts',dict(date=D+'03-31',account='111',lines=[])))
do('trả lại hàng bán',u.post('/trade/adjustments',dict(date=D+'03-15',kind='sale_return',partner='KH1',settlement='credit',memo='',lines=[dict(description='trả',amount=100000,vat_code='10')]))); do('bỏ ghi chứng từ bán',u.post(f"/trade/documents/{x['voucher_id']}/unpost",dict(reason='x'))); do('hủy chứng từ bán',u.post(f"/trade/documents/{x['voucher_id']}/cancel",dict(reason='x')))
do('sao chép',u.get(f"/trade/documents/{b['voucher_id']}/copy")); do('đối trừ tự động',u.post('/partners/offsets',dict(account='131',object_code='KH1',date=D+'03-31',auto=True))); do('đối chiếu NH tự động',u.post('/bank/auto-match',dict(account='112',**M(D+'01-01',D+'12-31')))); do('chạy mẫu định kỳ',u.post('/recurring/run',dict(month='2026-03',items=[])))
do('đơn hàng',u.post('/orders',dict(kind='sales_order',date=D+'03-08',partner='KH1',memo='',lines=[dict(description='DV',qty='1',unit_price=1000000,vat_code='10')]))); do('lập B02',u.post('/reports/statements/B02',M(D+'01-01',D+'12-31'))); do('vay: rút vốn',u.post('/loan-contracts/1/vouchers',dict(kind='draw',date=D+'03-02',cash_account='112',principal=1000)))
do('chi tạm ứng lương',u.post('/payroll/advances',dict(employee=1,date=D+'03-05',amount=100000,account='111')))
print('Việc của người CN1:'); [print('  ',x) for x in w]
print('Mọi chứng từ mới của lan thuộc:',q(s,"SELECT b.code,COUNT(*) FROM voucher v JOIN app_user a ON a.id=v.created_by LEFT JOIN branch b ON b.id=v.branch_id WHERE a.username='lan' GROUP BY 1",code='rich'))
a2=digest(); print('CN2 vẫn giữ nguyên:',before==a2); [print('   đổi:',a[0],[y for y in b[1] if y not in a[1]][:1]) for a,b in zip(before,a2) if a!=b]; print('verify:',verify(c))
s.close()
