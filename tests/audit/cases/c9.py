from run import *
import io,openpyxl
D='2026-'; J=M(D+'01-01',D+'01-31')
def xl(rows):
    w=openpyxl.Workbook(); s=w.active
    for r in rows: s.append(r)
    b=io.BytesIO(); w.save(b); return b.getvalue()
def ob(c,*ls): return c.ok('POST','/opening',dict(lines=[dict(account=acc_id(c,a),side=s,amount=n) for a,s,n in ls],replace='all',reason='x'))
def base(c): wh(c); item(c); obj(c,'NCC1','supplier',tax_code='0101234567'); obj(c,'KH1')
@case('G6','Bù trừ thuế GTGT bỏ qua TK con 13311')
def _(c,ev):
    base(c); ev.note('mở',c.post('/accounts',dict(code='13311',name='x',parent=acc_id(c,'1331'))).status); ev.note('mua',c.post('/trade/purchases',dict(date=D+'01-05',partner='NCC1',invoice=dict(form_no='1',series='C26TAA',number='1',date=D+'01-05'),lines=[dict(item='H1',warehouse='K1',qty='1',amount=600000,vat_code='10',vat_account='13311')]))); sell(c,date=D+'01-10'); r=c.post('/vat/offset',J); ev.note('bù trừ',r); a=ev.eq('Số bù trừ',60000,(r.json or {}).get('amount')); ev.note('13311',bal(c.srv,'1331',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('G7','Bảng tổng hợp thuế kỳ đầu bỏ sót số dư đầu 133')
def _(c,ev):
    ob(c,('1331','D',5000000),('4118','C',5000000)); r=c.get('/reports/vat/summary',**J); ev.note('r',r); t=st(c,'/reports/vat/return-01gtgt',('22',),**J); a=ev.eq('carried_in = chỉ tiêu [22]',t['22'],(r.json or {}).get('carried_in')); return 'OK' if a else 'CONFIRMED'
@case('G8','XML 01/GTGT có thẻ <ct> không mã khi có thuế suất 8%')
def _(c,ev):
    base(c); r=c.post('/trade/sales',dict(date=D+'01-10',partner='KH1',invoice=dict(form_no='1',series='C26TBB',number='1',date=D+'01-10'),lines=[dict(description='DV',amount=10000000,vat_code='8')])); ev.note('bán',r); r=c.get('/reports/tax-xml/gtgt01',**J); t=r.raw.decode('utf-8','replace'); import re; ev.note('thẻ',re.findall(r'<ct>[^<]*</ct>',t)); ev.note('status',(r.status,len(t))); a=ev.eq('Không có thẻ <ct> trống mã',0,len(re.findall(r'<ct>',t))); return 'OK' if a else 'CONFIRMED'
@case('G9','B01 TT133 không cân khi 611 còn số dư')
def _(c,ev):
    s=c.srv; pk=None
    for k in('VN-TT133-2016',):
        n=c.code+'t'; r=s.req('POST','/api/v1/setup/data-files',dict(code=n,company_name='x',tax_code='0101234567',address='x',books_start_date='2026-01-01',rule_package=k,admin_username='admin',admin_password=PW)); ev.note(k,r.status if r.ok else r)
        if r.ok: break
    d=vabx.login(s,'admin',PW,n); d.log=ev; post_v(d,'PKT',D+'01-05',[L('1111','4118',1000000)]); post_v(d,'PKT',D+'01-10',[L('611','1111',100000)]); r=d.get('/reports/statements/B01',**J); o={}
    for x in r.json.get('rows',[]):
        if any(w in x.get('name','').lower() or w in x.get('label','').lower() for w in('tổng cộng tài sản','tổng cộng nguồn vốn')): o[x.get('name') or x.get('label')]=x['values'][0]
    ev.note('B01',o); v=list(o.values()); a=ev.eq('Tổng tài sản = tổng nguồn vốn',True,len(v)>=2 and v[0]==v[1]); return 'OK' if a else 'CONFIRMED'
@case('G11','S36 cộng hai lần chi phí 621 đã kết chuyển 154')
def _(c,ev):
    post_v(c,'PKT',D+'01-05',[L('621','111',100000)]); post_v(c,'PKT',D+'01-10',[L('154','621',100000)]); post_v(c,'PKT',D+'01-15',[L('155','154',80000)]); r=c.get('/reports/books/expense',**J); t=r.raw.decode(); ev.note('r',t[:1600]); a=ev.eq('Có số 120000 (cộng trùng)',False,'120000' in t); return 'OK' if a else 'CONFIRMED'
@case('G12','Gộp mặt hàng theo dõi lô mất số lô')
def _(c,ev):
    base(c); item(c,'H2'); r=c.post('/stock/docs',dict(kind='receipt',reason='NK_KHAC',date=D+'01-05',warehouse='K1',account='111',post=True,lines=[dict(item='H1',qty='10',amount=1000000,lot_no='L1',expiry='2027-01-01')])); ev.note('nhập',r.status); ev.note('gộp',c.post('/stock/items/H1/merge',dict(into='H2',date=D+'01-31',reason='trùng'))); x=q(c.srv,"SELECT i.code,m.kind,m.lot_no,m.qty FROM stock_move m JOIN stock_item i ON i.id=m.item_id",code=c.code); ev.note('sổ kho',x); a=ev.eq('Phần nhận sang H2 giữ lô L1',True,any(z[0]=='H2' and z[2]=='L1' for z in x)); return 'OK' if a else 'CONFIRMED'
@case('G13','Lưu báo cáo tài chính khi đang xem chi nhánh thì lưu số toàn công ty')
def _(c,ev):
    c.post('/branches',dict(code='CN1',name='CN 1')); post_v(c,'PKT',D+'01-05',[L('112','4118',1000000)]); a1=c.get('/reports/statements/B01',branch='CN1',**J); r=c.post('/reports/statements/B01?branch=CN1',J); ev.note('lưu',r); f=lambda j:[x['values'][0] for x in j.get('rows',[]) if x.get('code')=='110'] ; s_=r.json or {}; ev.note('xem CN1',f(a1.json)); t=r.raw.decode(); x=q(c.srv,"SELECT name FROM sqlite_master WHERE name LIKE '%snapshot%'",code=c.code); ev.note('bảng',x); y=q(c.srv,'SELECT * FROM report_snapshot',code=c.code) if ('report_snapshot',) in x else []; ev.note('bản lưu',str(y)[:300]); a=ev.eq('Bản lưu không phải số toàn công ty',False,'1000000' in (str(y)+t)); return 'OK' if a else 'CONFIRMED'
@case('G14','Nhập tồn đầu kỳ Excel: "1.000" thành 1')
def _(c,ev):
    base(c); b=xl([['Mặt hàng','Kho','Ngày','Số lượng','Giá trị','TK'],['H1','K1','01/01/2026','1.000','10.000.000','']]); r=c.call('POST','/import/stock-opening',raw=b,headers={'Content-Type':'application/octet-stream'}); ev.note('r',r); x=q(c.srv,'SELECT qty,amount FROM stock_move',code=c.code); a=ev.eq('Số lượng','1000',x[0][0] if x else None); return 'OK' if a else ('CONFIRMED' if x else 'ERROR')
@case('G15','Một nhóm thuế nhận nhiều hóa đơn, nhiều thuế suất')
def _(c,ev):
    k=obj(c,'KH1')['id']; iv=lambda n:dict(kind='gtgt',form_no='1',series='C26TBB',number=n,date=D+'01-10',direction='output',party_name='x',party_tax_code='0309876543'); r=c.post('/vouchers/save-and-post',V('PKT',D+'01-10',[L('131','511',1000000,debit_object=k,tax=dict(group='1',role='goods',vat_code='10',invoice=iv('1'))),L('131','511',1000000,debit_object=k,tax=dict(group='1',role='goods',vat_code='8',invoice=iv('2'))),L('131','33311',180000,debit_object=k,tax=dict(group='1',role='vat',vat_code='10',invoice=iv('1'),manual=True))])); ev.note('r',r); a=ev.eq('Bị từ chối',False,r.ok); g=c.get('/reports/vat/invoices',direction='output',**J); ev.note('bảng kê',g); return 'OK' if a else 'CONFIRMED'

@case('G17','Ngừng TK con còn số dư không cảnh báo')
def _(c,ev):
    c.ok('POST','/accounts',dict(code='1561',name='x',parent=acc_id(c,'156'))); post_v(c,'PKT',D+'01-05',[L('1561','111',100000)]); i=acc_id(c,'1561'); g=[a for a in c.ok('GET','/accounts') if a['code']=='1561'][0]; r=c.call('PUT',f'/accounts/{i}/active',{'active':False});
    if r.status in(404,405): r=c.call('PUT',f'/accounts/{i}',dict(g,active=False))
    ev.note('ngừng',r); a=ev.eq('Bị chặn hoặc cảnh báo',True,(not r.ok) or 'số dư' in r.raw.decode()); return 'OK' if a else 'CONFIRMED'
