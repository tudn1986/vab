from run import *
import io,openpyxl
D='2026-'; J={'from':D+'01-01','to':D+'01-31'}
def xl(rows):
    w=openpyxl.Workbook(); s=w.active
    for r in rows: s.append(r)
    b=io.BytesIO(); w.save(b); return b.getvalue()
def rowv(c,p,codes,**q):
    r=c.get(p,**q); j=r.json; rows=j.get('rows') or j.get('lines') or []
    return {x.get('code'):(x.get('values') or [x.get('amount')])[0] for x in rows if x.get('code') in codes}
@case('A3','B03 sau đánh giá lại ngoại tệ qua TK 413')
def _(c,ev):
    for d,r in((D+'06-10','25000'),(D+'12-31','25500')): ev.note('tỷ giá',c.put('/exchange-rates',dict(currency='USD',date=d,rate=r)).status)
    post_v(c,'BC',D+'06-10',[dict(debit_code='112',credit_code='711',original=10000)],currency='USD')
    ev.note('đánh giá lại',c.post('/closing/fx-revaluation-413',{'date':D+'12-31'})); v=rowv(c,'/reports/statements/B03',('04','27','45','61','70'),**{'from':D+'01-01','to':D+'12-31'}); ev.note('B03',v)
    a=ev.eq('B03 mã 27 (thu lãi, cổ tức) khi không thu lãi',0,v.get('27')); ev.eq('B03 mã 45',0,v.get('45')); ev.eq('B03 mã 61',50000,v.get('61')); return 'OK' if a else 'CONFIRMED'
@case('D1','Vai trò không có quyền Lương xem được lương từng người qua sổ chi tiết 334')
def _(c,ev):
    for i,n in enumerate(('Nguyen An','Tran Binh')): ev.note('nv',c.post('/payroll/employees',dict(code=f'NV{i+1}',name=n,group='admin',base_salary=20000000+i*7000000,insurance_salary=5310000,insured=True,unemployment=True,start_date=D+'01-01')))
    r=c.post('/payroll/runs',dict(month='2026-01',note='')); ev.note('bảng lương',r); ev.note('ghi sổ',c.post(f"/payroll/runs/{r.json['id']}/post",{}))
    bad=0
    for role in('XEM','TQ','KTTT'):
        u=user(c,'u'+role.lower(),[role]); u.log=ev; ev.eq(role+': danh sách bảng lương bị chặn',403,u.get('/payroll/runs').status); r=u.get('/reports/detail-ledger',account='334',**J); t=r.raw.decode(); bad+=not ev.eq(role+': sổ chi tiết 334 không lộ lương từng người',False,r.ok and 'Tran Binh' in t and '27000000' in t)
        x=u.get('/reports/detail-lines',account='334',**J); ev.note(role+' detail-lines',(x.status,'Tran Binh' in x.raw.decode()))
        if role=='XEM': r=u.get('/vouchers',type='PKT'); ev.note('XEM /vouchers',r.status)
    return 'OK' if not bad else 'CONFIRMED'
@case('D2','Thanh lý tài sản khấu hao theo sản lượng rồi chạy khấu hao tháng thanh lý')
def _(c,ev):
    r=c.post('/assets',dict(code='U1',name='Máy',kind='fixed',cost_account='211',credit_account='2141',expense_account='6274',cost=120000000,life_months=60,in_service=D+'03-15',method='units',total_units=100000)); ev.note('thẻ',r); i=r.json['id']
    c.ok('PUT',f'/assets/{i}/output',dict(month='2026-04',units=1000)); ev.note('T4',c.post('/assets/runs',{'month':'2026-04'})); c.ok('PUT',f'/assets/{i}/output',dict(month='2026-05',units=2000))
    r=c.post(f'/assets/{i}/dispose',dict(date=D+'05-20',reason='hỏng')); ev.note('thanh lý',r); r5=c.post('/assets/runs',{'month':'2026-05'}); ev.note('T5',r5)
    if not r.ok and r5.ok: ev.note("thanh lý lại sau khi chạy T5",c.post(f"/assets/{i}/dispose",dict(date=D+"05-20",reason="hỏng")))
    a=ev.eq('2141 sau khi thanh lý = 0',0,bal(c.srv,'2141',code=c.code)); ev.eq('Tổng chi phí 811+6274 = nguyên giá',120000000,bal(c.srv,'811',code=c.code)+bal(c.srv,'6274',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('G1','Mở TK con 1561 khi 156 còn tồn')
def _(c,ev):
    wh(c); item(c); recv(c,'H1',D+'01-05',10,1000000); r=c.post('/accounts',dict(code='1561',name='Hàng hóa kho 1',parent=acc_id(c,'156'),policy_note='thử',move_balance=D+'01-31')); ev.note('mở TK con',r)
    r=c.post('/stock/issues',dict(item='H1',warehouse='K1',date=D+'02-05',qty='2',memo='')); ev.note('xuất',r); r=c.post('/stock/costing',{'to':D+'02-28'}); ev.note('tính giá',r); a=ev.eq('Tính giá vốn chạy được',True,r.ok); ev.eq('632',200000,bal(c.srv,'632',code=c.code)); ev.note('đối chiếu',c.get('/stock/reconciliation',as_of=D+'02-28')); return 'OK' if a else 'CONFIRMED'
@case('G2','Nhập Excel: "1.500.000,00" thành 150.000.000')
def _(c,ev):
    f=xl([['x']]*1+[['TK','Bên','Số tiền']]) if False else None
    b=xl([['Loại','Số','Ngày','Diễn giải','TK Nợ','TK Có','Số tiền','ĐT Nợ','ĐT Có','DG dòng'],['PKT','NK1','15/01/2026','thử','112','4118','1.500.000,00','','',''],['PKT','NK2','16/01/2026','thử','111','4118','1,500,000.00','','','']])
    r=c.call('POST','/import/vouchers',raw=b,headers={'Content-Type':'application/octet-stream'}); ev.note('nhập chứng từ',r)
    x=q(c.srv,"SELECT v.voucher_no, l.amount FROM voucher v JOIN voucher_line l ON l.voucher_id=v.id",code=c.code); ev.note('dòng đã lưu',x); a=ev.eq('Số tiền đọc từ Excel (1.500.000,00)',True,all(y[1]==1500000 for y in x) if x else not r.ok); return 'OK' if a else 'CONFIRMED'
@case('G3','Gộp đối tượng có khế ước vay')
def _(c,ev):
    obj(c,'A','supplier',tax_code='0101234567'); obj(c,'B','supplier',tax_code='0101234567'); r=c.post('/loan-contracts',dict(code='KU1',name='Vay',lender_code='A',account='3411',amount=100000000,rate='10',start_date=D+'01-01',maturity_date=D+'12-31')); ev.note('khế ước',r); i=r.json['id']
    ev.note('nhận nợ',c.post(f'/loan-contracts/{i}/vouchers',dict(kind='draw',date=D+'01-02',cash_account='112',principal=100000000))); r=c.post('/objects/A/merge',dict(into='B',date=D+'01-31',reason='trùng')); ev.note('gộp',r)
    x=q(c.srv,"SELECT o.code,SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) FROM ledger_line l JOIN ledger_entry e ON e.id=l.entry_id JOIN account a ON a.id=l.account_id LEFT JOIN accounting_object o ON o.id=l.object_id WHERE a.code='3411' AND e.voided=0 GROUP BY 1",code=c.code); ev.note('3411 theo đối tượng',x)
    r=c.post(f'/loan-contracts/{i}/vouchers',dict(kind='settle',date=D+'02-10',cash_account='112',principal=10000000)); ev.note('trả nợ',r); a=ev.eq('Trả nợ vay được sau khi gộp',True,r.ok); return 'OK' if a else 'CONFIRMED'
@case('G4','Bút toán kết chuyển 911 lập tay làm báo cáo quản trị và thuế TNDN về 0')
def _(c,ev):
    post_v(c,'PKT',D+'01-10',[L('111','511',10000000)]); post_v(c,'PKT',D+'01-31',[L('511','911',10000000)]); ev.note('B02',rowv(c,'/reports/statements/B02',('01','10','50','60'),**J))
    p=c.get('/reports/management/pnl',**J); ev.note('pnl',p); d=c.get('/reports/dashboard',as_of=D+'01-31',months=1); ev.note('dashboard',d); t=c.post('/cit/preview',dict(year=2026,period='Q1')); ev.note('TNDN',t); a=ev.eq('Lợi nhuận tính thuế quý 1',True,'10000000' in t.raw.decode()); return 'OK' if a else 'CONFIRMED'
@case('G5','Tờ khai 01/GTGT khi đang chọn chi nhánh')
def _(c,ev):
    A=acc_id(c,'1331');B=acc_id(c,'4118'); c.ok('POST','/opening',dict(lines=[dict(account=A,side='D',amount=5000000),dict(account=B,side='C',amount=5000000)],replace='all',reason='x')); ev.note('cn',c.post('/branches',dict(code='CN1',name='CN 1'))); obj(c,'KH1'); ev.note('bán',sell(c,date=D+'01-10').status)
    def g(r):
        o={}
        def w(x):
            if isinstance(x,dict):
                if 'code' in x and any(k in x for k in('amount','value')) and not isinstance(x.get('value'),dict): o[x['code']]=x.get('amount',x.get('value'))
                for y in x.values(): w(y)
            elif isinstance(x,list):
                for y in x: w(y)
        w(r.json); return {k:v for k,v in o.items() if k in('22','25','34','35','36','40','40a','41','43')}
    r=c.get('/reports/vat/return-01gtgt',**J); r2=c.get('/reports/vat/return-01gtgt',branch='CN1',**J)
    ev.note('toàn công ty',g(r)); ev.note('CN1',g(r2)); a=ev.eq('Tờ khai chọn CN1 = tờ khai toàn công ty',g(r),g(r2)); return 'OK' if a else 'CONFIRMED'
@case('F2','Phiếu chi có Mục thu chi: gửi lại cùng khóa sau khi sửa số')
def _(c,ev):
    c.ok('PUT','/settings/cash-control',{'block_negative_cash':True}); post_v(c,'PT',D+'03-01',[L('111','4118',2000000)]); b=V('PC',D+'03-05',[L('6427','111',10000000)]); v=c.ok('POST','/vouchers',b,key='v-1')['voucher']['id']
    ev.note('ghi sổ',c.post(f'/vouchers/{v}/actions/self_post',{})); b['lines'][0]['amount']=1000000; r=c.post('/vouchers',b,key='v-1'); ev.note('gửi lại',r); x=q(c.srv,'SELECT amount FROM voucher_line l JOIN voucher v ON v.id=l.voucher_id WHERE v.voucher_type=?','PC',code=c.code); a=ev.eq('409 hoặc lưu số mới 1.000.000',True,r.status==409 or x[0][0]==1000000)
    post_v(c,'PT',D+'03-05',[L('111','4118',20000000)]); r=c.post(f'/vouchers/{v}/actions/self_post',{}); ev.note('ghi sổ lại',r.status); ev.eq('6427 theo số người dùng đã sửa',1000000,bal(c.srv,'6427',code=c.code)); return 'OK' if a else 'CONFIRMED'
