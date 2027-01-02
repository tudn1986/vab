"""Ca còn lại của đợt deep audit và ca tự kiểm các lỗi đợt tiêu chuẩn (STD-…) mà đợt này chưa thấy."""
from run import *
import threading,time,sqlite3,os
def g(c,p,**k): return c.get(p,**k).json
@case('G10','Bảng cân đối đọc nhiều ảnh chụp khi có người ghi xen giữa')
def _(c,ev):
    ev.steps_off=1; obj(c,'KH1'); o=[x['id'] for x in c.ok('GET','/objects') if x['code']=='KH1'][0]; stop=[]; c.quiet=True
    def w():
        while not stop: post_v(c,'PKT','2026-03-05',[L('131','511',1000,debit_object=o)])
    T=[threading.Thread(target=w) for _ in range(3)]; [t.start() for t in T]; bad=[]; n=0; t0=time.time()
    while time.time()-t0<20:
        r=c.get('/reports/ledger?account=131&from=2026-01-01&to=2026-12-31').json; n+=1
        L_=r.get('rows') or []; s=sum((x.get('debit') or 0)-(x.get('credit') or 0) for x in L_); cl=(r.get('close_debit') or 0)-(r.get('close_credit') or 0)
        t=c.get('/reports/trial-balance?from=2026-01-01&to=2026-12-31').json;
        if t.get('balanced') is False: bad.append(('tb',t.get('totals')))
        if s!=cl: bad.append(('sổ cái',s,cl))
    stop.append(1); [t.join() for t in T]; ev.note('số lần đọc',n); ev.note('khóa trả về',list(r)[:14]); ev.note('lệch',bad[:4]); a=ev.eq('Số lần báo cáo tự lệch',0,len(bad)); return 'OK' if a else 'CONFIRMED'
@case('G16','Đổi từ khai tháng sang khai quý làm [22] khác tờ đã nộp')
def _(c,ev):
    obj(c,'NCC1','supplier'); obj(c,'KH1');

    from vabx import buy,sell
    wh(c); item(c); iv=lambda no,d: dict(form_no='1',series='C26TAA',number=no,date=d)
    r=[buy(c,no='0000001',date='2026-10-05',amount=1000000,qty='100',invoice=iv('0000001','2026-10-05')),sell(c,no='0000002',date='2026-11-05',amount=1500000,invoice=iv('0000002','2026-11-05')),buy(c,no='0000003',date='2026-12-05',amount=800000,qty='10',invoice=iv('0000003','2026-12-05'))]; ev.note('lập',[getattr(x,'status',200) for x in r])
    f=lambda a,b: c.get('/reports/vat/return-01gtgt',**{'from':a,'to':b}).json
    def m(j,k):
        for r in j['rows']:
            for z in ('value','tax','amount'):
                v=r.get(z)
                if isinstance(v,dict) and str(v.get('code')).strip('[]')==k: return v.get('value',v.get('amount'))
    d=f('2026-12-01','2026-12-31'); qv=f('2027-01-01','2027-03-31'); th=f('2027-01-01','2027-01-31'); ev.note('mẫu',str(d)[:300]); ev.note('[43] 12/2026, [22] quý, [22] tháng',(m(d,'43'),m(qv,'22'),m(th,'22'))); a=ev.eq('[22] quý 1/2027 = [43] tháng 12/2026',m(d,'43'),m(qv,'22')); return 'OK' if a else 'CONFIRMED'
@case('G18','Cột năm trước của kỳ kết thúc 28/02 bỏ sót 29/02')
def _(c,ev):
    c2=vabx.create(c.srv,c.code+'b',books_start_date='2028-01-01'); c2.log=ev; post_v(c2,'PKT','2028-02-29',[L('111','511',5000000)]); r=c2.get('/reports/statements/B02?from=2029-02-01&to=2029-02-28').json
    x=[l for l in (r.get('lines') or r.get('rows') or []) if str(l.get('code'))=='01']; ev.note('mã 01',x); v=str(x); a=ev.eq('Cột năm trước có doanh thu 29/02/2028',True,'5000000' in v); return 'OK' if a else 'CONFIRMED'
@case('D23','Thẻ khấu hao theo ngày cũ hơn sổ mất tháng lẻ cuối')
def _(c,ev):
    c2=vabx.create(c.srv,c.code+'b',books_start_date='2026-07-01'); c2.log=ev; r=asset(c2,'M1',cost=120000000,life_months=60,in_service='2026-03-15',start_rule='by_day'); ev.note('thẻ',str(r)[:600]); j=c2.get('/assets').json; j=j if isinstance(j,list) else j.get('rows') or j.get('assets'); ev.note('mức tháng',[(x.get('monthly'),x.get('months')) for x in j]); a=ev.eq('Mức khấu hao tháng của thẻ cũ theo ngày',2000000,j[0].get('monthly')); return 'OK' if a else 'CONFIRMED'
@case('F15','Tỷ giá so theo ngày chứng từ, màn hình điền theo ngày hạch toán')
def _(c,ev):
    for d,r in (('2026-01-01','25000'),('2026-03-01','25500')): ev.note('đặt',c.put('/exchange-rates',dict(currency='USD',date=d,rate=r)));
    ev.note('bảng',c.get('/exchange-rates')); obj(c,'NCC1','supplier'); o=c.ok('GET','/objects')[0]['id']
    b=lambda vd:V('BN','2026-03-05',[dict(L('331','112',2550000,debit_object=o),original=10000)],currency='USD',exchange_rate='25500',rate_reason='');
    x=b(0); x['voucher_date']='2026-02-28'; r=c.post('/vouchers',x); y=b(0); r2=c.post('/vouchers',y); ev.note('ngày chứng từ 28/02',r); ev.note('cùng ngày',r2); a=ev.eq('Lõi nhận tỷ giá màn hình điền sẵn',True,r.ok); return 'OK' if a or not r2.ok else 'CONFIRMED'
@case('F12','Dòng lương, quyết toán, vai trò, công ty: người sau ghi đè người trước')
def _(c,ev):
    e=emp(c); eid=e.get('id') if isinstance(e,dict) else e; r=prun(c); rid=r.get('id'); lines=r.get('lines') or c.ok('GET',f'/payroll/runs/{rid}').get('lines'); eid=lines[0].get('employee') or lines[0].get('employee_id')
    A=dict(salary=25000000,taxable_other=2000000,exempt_other=0,advance=0,include=True); B=dict(salary=20000000,taxable_other=0,exempt_other=0,advance=0,include=True)
    x=c.put(f'/payroll/runs/{rid}/lines/{eid}',A); y=c.put(f'/payroll/runs/{rid}/lines/{eid}',B); ev.note('A, B',(x.status,y.status)); a=ev.eq('Lần ghi sau trên bản cũ bị báo xung đột',409,y.status); return 'OK' if a else 'CONFIRMED'
@case('STD-25','Dòng thiếu một vế ghi vào TK chờ, trả lời có cảnh báo không')
def _(c,ev):
    r=c.post('/vouchers/save-and-post',V('PKT','2026-03-05',[dict(debit_code='6427',credit_code='',amount=1000000)])); ev.note('r',r); ev.note('381/3381',bal(c.srv,'3381',code=c.code)); a=ev.eq('Trả lời báo tài khoản đã được điền thay',True,r.status>=400 or '3381' in str(r.json.get('warnings'))); return 'OK' if a else 'CONFIRMED'
@case('STD-38','Danh sách không có trần số dòng')
def _(c,ev):
    c.quiet=True
    with ThreadPoolExecutor(4) as ex: list(ex.map(lambda i: post_v(c,'PKT','2026-03-05',[L('111','4118',1000)]),range(1200)))
    c.quiet=False; r=c.get('/vouchers?limit=100000').json; n=len(r if isinstance(r,list) else r.get('rows') or r.get('vouchers')); a=ev.eq('Có trần số dòng (≤ 1000)',True,n<=1000); ev.note('số dòng',n); return 'OK' if a else 'CONFIRMED'
@case('STD-40','Bận ghi quá 5 giây trả mã gì')
def _(c,ev):
    k=sqlite3.connect(f'{c.srv.root}/data/{c.code}.vab',timeout=5,isolation_level=None); k.execute('BEGIN IMMEDIATE'); t=time.time(); r=c.post('/vouchers/save-and-post',V('PKT','2026-03-05',[L('111','4118',1000)])); k.execute('ROLLBACK'); ev.note('giây',round(time.time()-t,1)); ev.note('r',r); a=ev.eq('Báo đang bận, thử lại (không phải 500)',True,r.status!=500); return 'OK' if a else 'CONFIRMED'
@case('STD-41','Trả lại hàng 8% từ 01/01/2027 không có hóa đơn gốc')
def _(c,ev):
    obj(c,'KH1'); r=c.post('/trade/adjustments',dict(kind='sale_return',partner='KH1',posting_date='2027-01-05',voucher_date='2027-01-05',date='2027-01-05',settlement='credit',lines=[dict(description='x',amount=1000000,vat_code='8')])); ev.note('r',r); return 'UNVERIFIED'
@case('STD-35','Mở khóa kỳ chỉ cần một người')
def _(c,ev):
    lock(c,'2026-01'); r=c.post(f"/periods/{pid(c,'2026-01')}/unlock",dict(reason='sửa số',confirm=True,acknowledged=True)); ev.note('r',r); a=ev.eq('Cần người duyệt thứ hai',True,not r.ok); return 'OK' if a else 'CONFIRMED'
@case('STD-20','Gói quy tắc nháp vẫn xuất tờ khai XML')
def _(c,ev):
    r=c.get('/reports/tax-xml/gtgt01?from=2026-01-01&to=2026-01-31'); ev.note('r',(r.status,[r.raw.decode('utf8','replace')[max(0,i-80):i+80] for i in [r.raw.decode('utf8','replace').lower().find('nháp'),r.raw.decode('utf8','replace').find('DRAFT')] if i>=0])); a=ev.eq('Xuất XML bị chặn hoặc ghi rõ bản nháp',True,(not r.ok) or b'DRAFT' in r.raw or 'nháp' in r.raw.decode('utf8','replace').lower()); return 'OK' if a else 'CONFIRMED'
@case('STD-33','Đường API thiếu mô tả thân yêu cầu')
def _(c,ev):
    j=json.load(open(OUT+'/openapi.json')); n=[f'{m} {p}' for p,x in j['paths'].items() for m,o in x.items() if m in('post','put') and not o.get('requestBody')]; z=[f'{m} {p}' for p,x in j['paths'].items() for m,o in x.items() if m in('get','post','put','delete') and not any((v or {}).get('content') for v in o.get('responses',{}).values())]; ev.note('không có mô tả thân',len(n)); ev.note('không có mô tả trả lời',len(z)); a=ev.eq('Mọi POST, PUT có mô tả thân',0,len(n)); return 'OK' if a else 'CONFIRMED'
@case('B20','Báo cáo mua hàng cắt ở 20.000 dòng không báo')
def _(c,ev):
    c.quiet=True; wh(c); item(c); obj(c,'NCC1','supplier')
    f=lambda i: c.post('/trade/purchases',dict(date='2026-03-05',partner='NCC1',settlement='credit',invoice=dict(form_no='1',series='C26TAA',number='%07d'%i,date='2026-03-05'),lines=[dict(description='DV',account='6427',amount=1000,vat_code='10') for _ in range(300)])).status
    ev.note('mã',sorted({f(i) for i in range(70)})); n=q(c.srv,"SELECT COUNT(*) FROM voucher_line",code=c.code)[0][0]; r=c.get('/reports/purchase/detail?from=2026-01-01&to=2026-12-31').json; r=r if isinstance(r,list) else r.get('rows'); a=ev.eq('Số dòng báo cáo chi tiết = số dòng mua',21000,len(r)); return 'OK' if a else 'CONFIRMED'
@case('N1','Tổng hợp mua hàng theo nhân viên cộng đôi dòng dịch vụ không có mã hàng')
def _(c,ev):
    obj(c,'NCC1','supplier'); c.ok('POST','/trade/purchases',dict(date='2026-03-05',partner='NCC1',settlement='credit',invoice=dict(form_no='1',series='C26TAA',number='0000001',date='2026-03-05'),lines=[dict(description='DV',account='6427',amount=1000000,vat_code='10')])); r=c.get('/reports/purchase/by-buyer?from=2026-01-01&to=2026-12-31').json; a=ev.eq('Giá trị mua của nhân viên = Nợ 6427',bal(c.srv,'6427',code=c.code),r[0]['amount']); return 'OK' if a else 'CONFIRMED'
@case('STD-39','Cổng web đọc được thư mục cạnh dist')
def _(c,ev):
    import tempfile,shutil,subprocess,socket
    d=tempfile.mkdtemp(); shutil.copytree(REPO+'/web/server',d+'/server'); os.makedirs(d+'/dist'); open(d+'/dist/index.html','w').write('ok'); os.makedirs(d+'/dist-cu'); open(d+'/dist-cu/a.txt','w').write('BI-MAT'); k=socket.socket(); k.bind(('127.0.0.1',0)); p=k.getsockname()[1]; k.close()
    t=open(d+'/server/serve.mjs').read(); ev.note('cấu hình',[l for l in t.splitlines() if 'process.env' in l or 'DIST =' in l][:8]); x=subprocess.Popen(['node',d+'/server/serve.mjs'],env={**os.environ,'PORT':str(p),'VAB_WEB_PORT':str(p),'VAB_WEB_BIND':'127.0.0.1','VAB_CORE':f'http://127.0.0.1:{c.srv.port}'},stdout=subprocess.PIPE,stderr=subprocess.STDOUT); time.sleep(1.2)
    import http.client
    try: h=http.client.HTTPConnection('127.0.0.1',p,timeout=5); h.request('GET','/..%2fdist-cu%2fa.txt'); r=h.getresponse().read()
    except Exception as e: r=repr(e).encode()
    x.kill(); ev.note('ra',x.stdout.read()[:300]); ev.note('trả về',r[:100]); a=ev.eq('Không đọc được tệp ngoài dist',False,b'BI-MAT' in r); shutil.rmtree(d); return 'OK' if a else 'CONFIRMED'
@case('E20','Người ở chi nhánh 2 đọc, sửa, xóa chứng từ của chi nhánh 1')
def _(c,ev):
    [c.ok('POST','/branches',dict(code=x,name=x)) for x in('CN1','CN2')]; ev.note('đổi cn admin',c.put('/branches/current',{'branch':'CN1'}).status); v=c.post('/vouchers',V('PKT','2026-03-05',[L('6427','335',1000)])).json['voucher']; u=user(c,'u2',['KTTH']); ev.note('gán u2 chỉ CN2',c.put('/user-branches/'+u.ok('GET','/auth/me')['user_id'],{'branches':['CN2']}).status); u.log=ev; ev.note('đổi cn u2',u.put('/branches/current',{'branch':'CN2'}).status)
    r1=u.get(f"/vouchers/{v['id']}"); b=V('PKT','2026-03-05',[L('6427','335',9000)]); b['version']=v['version']; r2=u.put(f"/vouchers/{v['id']}",b); r3=u.delete(f"/vouchers/{v['id']}"); ev.note('đọc, sửa, xóa',(r1.status,r2.status,r3.status)); a=ev.eq('Đọc chứng từ chi nhánh khác bị chặn',True,not r1.ok); ev.eq('Xóa bị chặn',True,not r3.ok); return 'OK' if a else 'CONFIRMED'
@case('F3','Cùng khóa chống trùng nhưng nội dung khác: trả lại chứng từ cũ mà không báo')
def _(c,ev):
    a_=c.post('/vouchers/save-and-post',V('PKT','2026-03-05',[L('6427','335',1000)]),key='Z1'); r=c.post('/vouchers/save-and-post',V('PKT','2026-03-05',[L('6427','335',9000)]),key='Z1'); ev.note('lần 2',r); a=ev.eq('Nội dung khác thì báo xung đột',409,r.status); ev.note('6427',bal(c.srv,'6427',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('X42','vab-cli verify nâng cấu trúc tệp đang kiểm')
def _(c,ev):
    import subprocess,glob; f=sorted(glob.glob(OUT+'/mig/**/*v50*.vab',recursive=True)+glob.glob(OUT+'/mig/**/*.vab',recursive=True)); d='/tmp/x42'; import shutil; shutil.rmtree(d,ignore_errors=True); os.makedirs(d)
    ver=lambda p:sqlite3.connect(f'file:{p}?mode=ro',uri=True).execute("SELECT value FROM meta WHERE key='schema_version'").fetchone()[0]
    old=[p for p in f if str(ver(p))!='67'] if f else []; ev.note('tệp cũ có sẵn',len(old)); src=old[0]; p=d+'/x.vab'; shutil.copy(src,p); v0=ver(p); r=c.srv.cli('verify','--data',p); ev.note('ra',r); a=ev.eq('Cấu trúc tệp không đổi',str(v0),str(ver(p))); ev.note('tệp',os.listdir(d)); return 'OK' if a else 'CONFIRMED'
