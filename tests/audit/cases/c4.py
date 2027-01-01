from run import *
D='2026-'
@case('A4','Bù trừ thuế GTGT ăn vào thuế phải nộp kỳ trước chưa nộp')
def _(c,ev):
    k=obj(c,'KH1')['id']; n=obj(c,'NCC1','supplier',tax_code='0101234567')['id']; ev.note('bán T1',sell(c,date=D+'01-10',amount=1000000000).status); ev.note('T1',c.post('/vat/offset',M(D+'01-01',D+'01-31')))
    r=c.post('/trade/purchases',dict(date=D+'02-10',partner='NCC1',settlement='credit',invoice=dict(form_no='1',series='C26TAA',number='0000101',date=D+'02-10'),lines=[dict(description='DV',account='6427',amount=500000000,vat_code='10')])); ev.note('mua T2',r.status)
    r=c.post('/vat/offset',M(D+'02-01',D+'02-28')); ev.note('T2',r); t=st(c,'/reports/vat/return-01gtgt',('25','40','41','43'),**M(D+'02-01',D+'02-28')); ev.note('01/GTGT T2',t); b=bal(c.srv,'1331',D+'02-28',c.code); a=ev.eq('Dư 1331 cuối T2 = chỉ tiêu [43] tờ khai T2',t['43'],b); ev.note('33311',bal(c.srv,'33311',D+'02-28',c.code)); return 'OK' if a else 'CONFIRMED'
def lockall(c):
    for p in c.ok('GET','/periods'): c.post(f"/periods/{p['id']}/lock",dict(reason='khóa'))
@case('A5','Khóa năm khi 911 còn số dư')
def _(c,ev):
    post_v(c,'PKT',D+'12-01',[L('111','4118',1000000)]); post_v(c,'PKT',D+'12-10',[L('6428','111',400000)]); post_v(c,'PKT',D+'12-31',[L('911','6428',400000)]); lockall(c); y=q(c.srv,'SELECT lower(hex(id)) FROM fiscal_year',code=c.code)[0][0]; y='-'.join((y[:8],y[8:12],y[12:16],y[16:20],y[20:])); r=c.post(f'/years/{y}/close',{'reason':'khóa năm'}); ev.note('khóa năm',r)
    a=ev.eq('Khóa năm bị từ chối vì 911 còn dư',False,r.ok); ev.note('911 cuối',bal(c.srv,'911',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('A6','Kiểm soát quỹ chặn nhập lại số dư đầu và sửa chứng từ bán thu tiền mặt')
def _(c,ev):
    A=acc_id(c,'111');B=acc_id(c,'4118'); o=lambda n,**k:c.post('/opening',dict(lines=[dict(account=A,side='D',amount=n),dict(account=B,side='C',amount=n)],replace='all',**k)); ev.note('sd',o(100000000,reason='nhập').status); post_v(c,'PKT',D+'01-05',[L('6428','111',10000000)]); c.ok('PUT','/settings/cash-control',{'block_negative_cash':True})
    r=o(120000000,reason='sửa'); ev.note('nhập lại số dư đầu 120tr',r); a=ev.eq('Nhập lại số dư đầu được (quỹ cuối 110 triệu)',True,r.ok); return 'OK' if a else 'CONFIRMED'
@case('A6b','Kiểm soát quỹ chặn sửa diễn giải chứng từ bán thu tiền mặt')
def _(c,ev):
    obj(c,'KH1'); r=sell(c,date=D+'03-10',amount=5000000,settlement='cash'); ev.note('bán',r); v=r.json['voucher_id']; post_v(c,'PC',D+'03-11',[L('6428','111',5500000)]); c.ok('PUT','/settings/cash-control',{'block_negative_cash':True}); i=c.ok('GET',f'/trade/documents/{v}/input'); i['memo']='sửa'; r=c.put(f'/trade/documents/{v}',i); ev.note('sửa',r); a=ev.eq('Sửa diễn giải được',True,r.ok); return 'OK' if a else 'CONFIRMED'
@case('A7','Kiểm soát quỹ cộng gộp nhiều quỹ')
def _(c,ev):
    i=acc_id(c,'111')
    for k in('1111','1112'): c.ok('POST','/accounts',dict(code=k,name='Quỹ '+k,parent=i))
    c.ok('PUT','/settings/cash-control',{'block_negative_cash':True}); post_v(c,'PKT',D+'01-02',[L('1112','4118',100000000),L('1111','4118',5000000)]); r=c.post('/vouchers/save-and-post',V('PKT',D+'01-03',[L('6428','1111',50000000)])); a=ev.eq('Chi vượt quỹ 1111 bị chặn',False,r.ok); ev.eq('1111 không âm',True,bal(c.srv,'1111',code=c.code)>=0); ev.note('r',r.status); return 'OK' if a else 'CONFIRMED'
def loan(c,cap=1000000000): obj(c,'NH1','supplier',tax_code='0101234567'); obj(c,'NH2','supplier',tax_code='0101234567'); return c.ok('POST','/loan-contracts',LB(cap))['id']
def LB(cap=1000000000,**k): return dict(dict(code='KU1',name='Vay',lender_code='NH1',amount=cap,rate='8',start_date=D+'01-01',maturity_date=D+'12-31'),**k)
def lv(c,i,kind,d,p,**k): return c.post(f'/loan-contracts/{i}/vouchers',dict(dict(kind=kind,date=d,cash_account='112',principal=p),**k))
@case('A8','Trả nợ gốc hai lần khi lùi ngày; hủy nhận nợ khi đã trả')
def _(c,ev):
    i=loan(c); d=lv(c,i,'draw',D+'01-01',1000000000); lv(c,i,'settle',D+'03-01',1000000000); r=lv(c,i,'settle',D+'02-01',1000000000); ev.note('trả lùi ngày',r); a=ev.eq('Trả lần hai bị chặn',False,r.ok); ev.eq('3411',0,bal(c.srv,'3411',code=c.code)); r=c.post(f"/loan-vouchers/{d.json['id']}/cancel",{'reason':'x'}); ev.note('hủy nhận nợ',r); ev.eq('Hủy nhận nợ bị chặn khi đã trả',False,r.ok); return 'OK' if a else 'CONFIRMED'
@case('A9','Tính lãi vay bỏ sót tháng 2')
def _(c,ev):
    i=loan(c); lv(c,i,'draw',D+'01-01',1000000000); f=lambda a,b:c.post('/loan-interest',{'from':a,'to':b,'contracts':[{'contract_id':i}]}); ev.note('T1',f(D+'01-01',D+'01-31')); r=f(D+'03-01',D+'03-31'); ev.note('T3',r); p=c.get('/loan-interest/preview',**M(D+'02-01',D+'02-28')); ev.note('T2',p)
    r2=f(D+'02-01',D+'02-28'); ev.note('ghi T2',r2); a=ev.eq('Bước T3 bị từ chối/cảnh báo, hoặc T2 còn ghi bù được',True,(not r.ok) or r2.ok); return 'OK' if a else 'CONFIRMED'
@case('A10','Đổi bên cho vay, TK lãi sau khi đã trích lãi')
def _(c,ev):
    i=loan(c); lv(c,i,'draw',D+'01-01',1000000000); ev.note('lãi',c.post('/loan-interest',{'from':D+'01-01','to':D+'01-31','contracts':[{'contract_id':i}]}).status); r=c.put(f'/loan-contracts/{i}',LB(lender_code='NH2',accrual_account='3388')); ev.note('sửa',r); a=ev.eq('Đổi bên cho vay, TK lãi bị chặn khi đã có chứng từ',False,r.ok); return 'OK' if a else 'CONFIRMED'
@case('A13','Đánh giá lại ngoại tệ ngày sớm sau ngày muộn')
def _(c,ev):
    for d,r in((D+'01-02','25000'),(D+'01-31','25200'),(D+'03-31','25500')): c.ok('PUT','/exchange-rates',dict(currency='USD',date=d,rate=r))
    post_v(c,'BC',D+'01-02',[dict(debit_code='112',credit_code='4118',original=10000)],currency='USD'); ev.note('T3',c.post('/closing/fx-revaluation',{'date':D+'03-31'})); r=c.post('/closing/fx-revaluation',{'date':D+'01-31'}); ev.note('T1',r); a=ev.eq('112 tại 31/03 = 100 USD × 25.500',2550000,bal(c.srv,'112',D+'03-31',c.code)); return 'OK' if a else 'CONFIRMED'
@case('A14','Hủy phiếu tạm ứng đã quyết toán theo số dư')
def _(c,ev):
    e=obj(c,'NV01','employee')['id']; p=post_v(c,'PC',D+'03-01',[L('141','111',10000000,debit_object=e)]); r=c.post('/advances/settlements',dict(date=D+'03-10',employee=e,items=[],lines=[dict(debit_account='6427',amount=8000000)],difference=dict(method='cash',account='111'))); ev.note('quyết toán',r); r=c.post(f"/vouchers/{p['voucher']['id']}/actions/cancel",{'reason':'x'}); ev.note('hủy',r); a=ev.eq('Hủy phiếu tạm ứng bị chặn',False,r.ok); ev.note('141',bal(c.srv,'141',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('A15','Mở TK con 33871: doanh thu chưa thực hiện không phân bổ được nữa')
def _(c,ev):
    post_v(c,'PKT',D+'01-02',[L('112','3387',120000000)]); r=c.post('/deferred-revenues',dict(code='DT01',name='Thẻ',revenue_account='511',amount=120000000,months=12,start_month='2026-01')); ev.note('khoản',r); i=r.json['id']; ev.note('T1',c.post('/deferred-revenues/runs',{'month':'2026-01'}).status); ev.note('mở',c.post('/accounts',dict(code='33871',name='Thẻ',parent=acc_id(c,'3387'),move_balance=D+'02-01'))); r=c.post('/deferred-revenues/runs',{'month':'2026-02'}); ev.note('T2',r); a=ev.eq('Phân bổ tháng 2 chạy được',True,r.ok); return 'OK' if a else 'CONFIRMED'
@case('A16','Hủy chứng từ cũ của TK cha sau khi đã mở TK con')
def _(c,ev):
    v=post_v(c,'PKT',D+'01-05',[L('1388','111',100000000)])['voucher']['id']; ev.note('mở',c.post('/accounts',dict(code='13881',name='x',parent=acc_id(c,'1388'),move_balance=D+'01-31'))); r=c.post(f'/vouchers/{v}/actions/cancel',{'reason':'x'}); ev.note('hủy',r); a=ev.eq('Không để lại số dư kẹt ở TK cha 1388',0,bal(c.srv,'1388',code=c.code,prefix=False)); return 'OK' if a else 'CONFIRMED'
@case('A17','Thuế TNDN bỏ qua năm tài chính lệch')
def _(c,ev):
    n=c.code+'fy'; r=c.srv.req('POST','/api/v1/setup/data-files',dict(code=n,company_name='x',tax_code='0101234567',address='x',books_start_date=D+'04-01',fy_start_month=4,foreign_enabled=True,admin_username='admin',admin_password=PW)); ev.note('tạo',r.status); d=vabx.login(c.srv,'admin',PW,n); d.log=ev; r=d.post('/cit/preview',dict(year=2026,period='Y')); ev.note('r',r); a=ev.eq('Khoảng tính thuế',(D+'04-01','2027-03-31'),(r.json.get('from'),r.json.get('to'))); return 'OK' if a else 'CONFIRMED'
@case('A18','Khóa tháng 3 khi tháng 1 còn mở, ghi lùi làm đổi B01')
def _(c,ev):
    r=lock1(c,'2026-03'); ev.note('khóa T3 khi T1,T2 mở',r)
    if r.status==409: return 'OK' if ev.eq('Từ chối, nêu kỳ phải khóa trước',True,'01/2026' in r.raw.decode()) else 'CONFIRMED'
    b=lambda:st(c,'/reports/statements/B01',('270','440'),**M(D+'01-01',D+'03-31')); x=b(); r=c.post('/vouchers/save-and-post',V('PKT',D+'01-10',[L('112','4118',50000000)])); a=ev.eq('B01 31/03 sau khi khóa không đổi',x,b()); ev.note('ghi',r.status); return 'OK' if a else 'CONFIRMED'
@case('A19','Điều chỉnh TNDN, quyết toán tạm ứng không chống gửi trùng')
def _(c,ev):
    b=dict(date=D+'03-31',direction='add',amount=50000000,reason='Chi không hóa đơn')
    for _ in 1,2: r=c.post('/cit/adjustments',b,key='K9')
    ev.note('r',r); n=q(c.srv,'SELECT COUNT(*) FROM cit_adjustment',code=c.code)[0][0]; a=ev.eq('Số dòng điều chỉnh khi gửi 2 lần cùng khóa',1,n); e=obj(c,'NV01','employee')['id']; post_v(c,'PC',D+'03-01',[L('141','111',10000000,debit_object=e)]); b=dict(date=D+'03-10',employee=e,items=[],lines=[dict(debit_account='6427',amount=2000000)])
    for _ in 1,2: r=c.post('/advances/settlements',b,key='K8'); ev.note('qt',r)
    ev.eq('6427',2000000,bal(c.srv,'6427',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('A20','Đánh giá lại bằng tỷ giá cũ không nói ngày')
def _(c,ev):
    c.ok('PUT','/exchange-rates',dict(currency='USD',date=D+'01-02',rate='25000')); post_v(c,'BC',D+'01-02',[dict(debit_code='112',credit_code='4118',original=10000,rate='24000')],currency='USD',rate_reason='x'); r=c.get('/closing/fx-revaluation',date=D+'12-31'); ev.note('r',r); a=ev.eq('Trả lời nêu ngày của tỷ giá',True,'2026-01-02' in r.raw.decode()); return 'OK' if a else 'CONFIRMED'
