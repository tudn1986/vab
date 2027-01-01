from run import *
D='2026-'; Y=M(D+'01-01',D+'12-31'); T3=M(D+'03-01',D+'03-31')
def base(c):
    wh(c); item(c); obj(c,'NCC1','supplier',tax_code='0101234567'); obj(c,'NCC2','supplier',tax_code='0309999999'); obj(c,'KH1','customer'); obj(c,'KH2','customer',tax_code='0100109106')
def usd(c):
    c.ok('PUT','/exchange-rates',dict(currency='USD',date=D+'01-02',rate='25000'))
def adj(c,kind,partner,line,date=D+'03-10',key=None,**k): return c.post('/trade/adjustments',dict(dict(date=date,kind=kind,partner=partner,settlement='credit',memo='',lines=[dict(dict(description=''),**line)]),**k),key=key)
def fx(c):
    usd(c); c.ok('PUT','/exchange-rates',dict(currency='USD',date=D+'01-20',rate='27000'))
    P=lambda t,d,dr,cr,o:post_v(c,t,d,[dict(debit_code=dr,credit_code=cr,original=o)],currency='USD')
    return P
@case('A11','Bỏ ghi phiếu chi ngoại tệ không trả lại phần chọn đích danh')
def _(c,ev):
    P=fx(c); P('BC',D+'01-02','112','711',10000); c.ok('PUT','/fx-issue/method',{'method':'specific_identification'}); v=P('PKT',D+'01-10','156','112',10000)['voucher']['id']; J=M(D+'01-01',D+'01-31')
    ln=c.ok('GET','/fx-issue',**J)['lines'][0]['line'] if False else c.get('/fx-issue?from=2026-01-01&to=2026-01-31').json['lines'][0]['line']; s=c.get('/fx-issue/sources',line=ln).json['sources'][0]['line']; ev.note('chọn',c.put('/fx-issue/picks',dict(line=ln,picks=[dict(source=s,original=10000)])).status)
    ev.note('bỏ ghi',c.post(f'/vouchers/{v}/actions/unpost',{'reason':'sửa'}).status); ev.note('ghi lại',c.post(f'/vouchers/{v}/actions/self_post',{}).status); ln2=c.get('/fx-issue?from=2026-01-01&to=2026-01-31').json['lines'][0]['line']; r=c.put('/fx-issue/picks',dict(line=ln2,picks=[dict(source=s,original=10000)])); ev.note('chọn lại',r); a=ev.eq('Chọn lại được chứng từ gốc',True,r.ok); return 'OK' if a else 'CONFIRMED'
@case('A12','B03 tính bút toán tỷ giá xuất quỹ như thu lãi')
def _(c,ev):
    P=fx(c); P('BC',D+'01-02','112','711',10000); P('BC',D+'01-20','112','711',10000); c.ok('PUT','/fx-issue/method',{'method':'specific_identification'}); P('PKT',D+'01-25','156','112',5000); c.ok('PUT','/fx-issue/method',{'method':'weighted_average'}); r=c.post('/fx-issue',M(D+'01-01',D+'01-31')); ev.note('điều chỉnh',r); v=st(c,'/reports/statements/B03',('04','27','45','61'),**M(D+'01-01',D+'01-31')); ev.note('B03',v); a=ev.eq('Mã 27 = 0',0,v['27']); return 'OK' if a else 'CONFIRMED'
@case('A21','Đổi chỉ tiêu B03 của mục thu chi làm đổi kỳ đã khóa')
def _(c,ev):
    r=c.post('/cash-items',dict(code='THULAI',name='x',kind='thu',b03='27',note='',active=True)); j=r.json; b=V('PT',D+'01-05',[L('111','515',1000000)]); v=c.ok('POST','/vouchers',b)['voucher']['id']; ev.note('gắn',c.put(f'/vouchers/{v}/cash-item',{'item':'THULAI'}).status); ev.note('ghi',c.post(f'/vouchers/{v}/actions/self_post',{}).status); lock(c,'2026-01'); f=lambda:st(c,'/reports/statements/B03',('06','27'),**M(D+'01-01',D+'01-31')); x=f(); r=c.post('/cash-items',dict(id=j.get('id'),code='THULAI',name='x',kind='thu',b03='06',note='',active=True)); ev.note('đổi',r.status); a=ev.eq('B03 tháng đã khóa không đổi',x,f()); return 'OK' if a else 'CONFIRMED'
@case('B9','Chi phí mua hàng có hóa đơn bị từ chối vì lệch 1 đồng khi chia')
def _(c,ev):
    base(c); item(c,'H2'); item(c,'H3'); l=[dict(item=h,warehouse='K1',qty='1',amount=1000000) for h in('H1','H2','H3')]; mk=lambda **k:dict(date=D+'03-05',partner='NCC1',lines=l,costs=[dict(dict(description='VC',amount=1000000,partner='NCC2',vat_code='10',invoice=dict(form_no='1',series='C26TBB',number='55',date=D+'03-05')),**k)])
    r=c.post('/trade/purchases',mk()); ev.note('r',r); r2=c.post('/trade/purchases',mk(vat_amount=100000)); ev.note('nhập tay 100000',r2); a=ev.eq('Ghi được với thuế 100.000 đúng hóa đơn',True,r.ok or r2.ok); return 'OK' if a else 'CONFIRMED'
@case('B10','Trả lại vượt số đã bán, hủy hóa đơn gốc khi còn phiếu trả lại')
def _(c,ev):
    base(c); buy(c); r=sell(c,line=dict(item='H1',warehouse='K1',qty='10')); ev.note('bán',r.status); v=r.json['voucher_id']; oi=dict(form_no='1',series='C26TBB',number='0000201',date=D+'03-10')
    for k in('r1','r2'): r=adj(c,'sale_return','KH1',dict(amount=2000000,vat_code='10',item='H1',warehouse='K1',qty='20',cost=0),date=D+'03-12',original_invoice=oi,key=k); ev.note(k,r)
    a=ev.eq('Trả 40 cái khi chỉ bán 10 bị chặn',False,r.ok); ev.note('tồn',onhand(c.srv,'H1',c.code)); r=c.post(f'/trade/documents/{v}/cancel',{'reason':'x'}); ev.eq('Hủy hóa đơn gốc bị chặn khi còn phiếu trả lại',False,r.ok); return 'OK' if a else 'CONFIRMED'
def refs(c,acc,o,d=D+'03-31'):
    j=c.ok('GET',f'/partners/open-docs?account={acc}&object={o}&as_of={d}'); return j['raises'],j['settles']
@case('B11','Đối trừ lùi ngày vượt số còn lại của hóa đơn')
def _(c,ev):
    base(c); sell(c,date=D+'03-05'); k=[o for o in c.ok('GET','/objects') if o['code']=='KH1'][0]['id']
    for _ in 1,2: post_v(c,'PT',D+'03-10',[L('111','131',1100000,credit_object=k)])
    ra,se=refs(c,'131','KH1'); f=lambda d,s:c.post('/partners/offsets',dict(account='131',object_code='KH1',date=d,pairs=[dict(raise_ref=ra[0]['doc_ref'],settle_ref=s,amount=1100000)])); ev.note('1',f(D+'03-31',se[0]['doc_ref']).status); r=f(D+'03-15',se[1]['doc_ref']); ev.note('2',r); a=ev.eq('Đối trừ lần 2 bị từ chối',False,r.ok); ra,se=refs(c,'131','KH1'); ev.note('còn mở',[(x['voucher_no'],x['amount'],x['offset'],x['open']) for x in ra+se]); return 'OK' if a else 'CONFIRMED'
@case('B12','Trả lại hàng mua ngoại tệ không giảm số nguyên tệ')
def _(c,ev):
    base(c); usd(c); r=c.post('/trade/purchases',dict(date=D+'03-05',partner='NCC1',currency='USD',exchange_rate='25000',lines=[dict(item='H1',warehouse='K1',qty='10',amount=25000000,original=100000)])); ev.note('mua',r); r=adj(c,'purchase_return','NCC1',dict(amount=25000000,item='H1',warehouse='K1',qty='10'),date=D+'03-20'); ev.note('trả',r); c.ok('PUT','/exchange-rates',dict(currency='USD',date=D+'03-31',rate='26000')); r=c.get('/closing/fx-revaluation',date=D+'03-31'); ev.note('đánh giá lại',r); a=ev.eq('Không còn chênh lệch tỷ giá của nợ đã trả lại hết',0,r.json.get('loss')); return 'OK' if a else 'CONFIRMED'
XML='''<?xml version="1.0" encoding="UTF-8"?><HDon><DLHDon><TTChung><KHMSHDon>1</KHMSHDon><KHHDon>C26TAA</KHHDon><SHDon>777</SHDon><NLap>2026-03-05</NLap><DVTTe>VND</DVTTe></TTChung><NDHDon><NBan><Ten>Công ty A</Ten><MST>0101234567</MST></NBan><NMua><Ten>ABC</Ten><MST>0101234567</MST></NMua><DSHHDVu><HHDVu><THHDVu>Tiep khach</THHDVu><SLuong>1</SLuong><ThTien>1000000</ThTien><TSuat>10%</TSuat><TThue>100000</TThue></HHDVu></DSHHDVu><TToan><TgTCThue>1000000</TgTCThue><TgTThue>100000</TgTThue><TgTTTBSo>1100000</TgTTTBSo></TToan></NDHDon></DLHDon></HDon>'''
@case('B13','Hóa đơn thuế không khấu trừ vẫn báo chưa lập')
def _(c,ev):
    base(c); r=c.call('POST','/gdt/invoices/import?direction=purchase',raw=XML.encode(),headers={'Content-Type':'application/octet-stream'}); ev.note('nhập xml',r); r=c.post('/trade/purchases',dict(date=D+'03-05',partner='NCC1',invoice=dict(form_no='1',series='C26TAA',number='777',date=D+'03-05'),lines=[dict(description='Tiep khach',account='6428',amount=1000000,vat_code='10',non_deductible=True)])); ev.note('lập',r); g=c.get('/gdt/invoices',direction='purchase',**T3); ev.note('hộp',g); j=g.json; x=(j if isinstance(j,list) else j.get('rows') or j.get('invoices') or [{}]); a=ev.eq('Hộp hóa đơn hiện số chứng từ đã lập',True,bool(x and x[0].get('voucher_no'))); return 'OK' if a else 'CONFIRMED'
@case('B14','Đổi số rồi bỏ ghi, ghi lại thì số quay về cũ')
def _(c,ev):
    base(c); r=buy(c,voucher_no='MH-A1'); v=r.json['voucher_id']; ev.note('mua',r.json['voucher_no']); ev.note('đổi số',c.post(f'/vouchers/{v}/renumber',dict(voucher_no='MH-B2',reason='doi so'))); c.post(f'/trade/documents/{v}/unpost',{'reason':'x'}); r=c.post(f'/trade/documents/{v}/post',{}); a=ev.eq('Số sau khi ghi lại','MH-B2',r.json.get('voucher_no')); return 'OK' if a else 'CONFIRMED'
@case('B15','Số đồng không khớp nguyên tệ × tỷ giá')
def _(c,ev):
    base(c); usd(c); r=c.post('/trade/purchases',dict(date=D+'03-05',partner='NCC1',currency='USD',exchange_rate='25000',lines=[dict(item='H1',warehouse='K1',qty='10',amount=2500000,original=100000)])); ev.note('r',r); a=ev.eq('Bị từ chối hoặc cảnh báo',False,r.ok and 'warning' not in r.raw.decode()); return 'OK' if a else 'CONFIRMED'
def order(c,p='KH1',kind='sales_order'): return c.post('/orders',dict(kind=kind,date=D+'03-01',partner=p,memo='',lines=[dict(description='DV',qty='1',unit_price=1000000,vat_code='10')]))
@case('B16','Đổi đối tượng chứng từ không gỡ liên kết đơn hàng')
def _(c,ev):
    base(c); r=order(c); ev.note('đơn',r);
    if not r.ok: r=order(c,kind='sales_order'); ev.note('đơn2',r)
    o=r.json['id']; ev.note('chốt',c.post(f'/orders/{o}/confirm',{})); r=sell(c); v=r.json['voucher_id']; ev.note('gắn',c.post(f'/orders/{o}/documents',{'voucher_id':v})); i=c.ok('GET',f'/trade/documents/{v}/input'); i['partner']='KH2'; r=c.put(f'/trade/documents/{v}',i); ev.note('đổi KH',r.status); g=c.get(f'/orders/{o}'); ev.note('đơn KH1',g); a=ev.eq('Đơn KH1 không còn gắn chứng từ của KH2',False,v in g.raw.decode()); return 'OK' if a else 'CONFIRMED'
@case('B17','Lãi lỗ theo đơn không trừ hàng trả lại')
def _(c,ev):
    base(c); o=order(c,kind='sales_order').json['id']; c.post(f'/orders/{o}/confirm',{}); v=sell(c).json['voucher_id']; ev.note('gắn',c.post(f'/orders/{o}/documents',{'voucher_id':v}).status); ev.note('trả',adj(c,'sale_return','KH1',dict(amount=1000000,vat_code='10'),date=D+'03-12',original_invoice=dict(form_no='1',series='C26TBB',number='0000201',date=D+'03-10')).status); r=c.get('/orders/profit',**Y); ev.note('lãi lỗ',r); a=ev.eq('Doanh thu đơn = 0 sau khi trả hết',False,'"revenue":1000000' in r.raw.decode()); return 'OK' if a else 'CONFIRMED'
@case('B19','Trả lại toàn bộ hóa đơn có thuế làm tròn khác còn dư 131')
def _(c,ev):
    base(c); r=sell(c,amount=1000004,line=dict(vat_amount=100005)); ev.note('bán',r); r=adj(c,'sale_return','KH1',dict(amount=1000004,vat_code='10'),date=D+'03-12'); ev.note('trả',r.status); a=ev.eq('131 KH1',0,bal(c.srv,'131',code=c.code)); ev.eq('33311',0,bal(c.srv,'33311',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('B21','Hủy chứng từ bán của lần thanh lý tài sản')
def _(c,ev):
    base(c); r=c.post('/assets',dict(code='TS1',name='Xe',kind='fixed',cost_account='211',credit_account='2141',expense_account='6424',cost=60000000,life_months=60,in_service=D+'01-15')); i=r.json['id']; ev.note('KH',[c.post('/assets/runs',{'month':'2026-0%d'%m}).status for m in(2,3)]); r=c.post(f'/assets/{i}/dispose',dict(date=D+'03-10',reason='bán',sale=dict(partner='KH1',amount=30000000,vat_code='10',description='Bán xe',invoice=dict(form_no='1',series='C26TBB',number='0000300',date=D+'03-10'))))
    ev.note('thanh lý',r); d=c.get('/trade/documents',kind='sale',**Y); ev.note('ds',d); j=d.json; x=(j if isinstance(j,list) else j.get('rows') or j.get('documents') or []); v=x[0]['voucher_id']; r=c.post(f'/trade/documents/{v}/cancel',{'reason':'x'}); a=ev.eq('Hủy bị chặn vì thuộc lần thanh lý',False,r.ok); ev.note('711',bal(c.srv,'711',code=c.code)); ev.note('thẻ',c.get(f'/assets/{i}').raw[:300] if False else [z.get('status') for z in (c.ok('GET','/assets') if isinstance(c.ok('GET','/assets'),list) else c.ok('GET','/assets').get('rows',[]))]); return 'OK' if a else 'CONFIRMED'
@case('B22','Sửa đơn hàng không kiểm phiên bản')
def _(c,ev):
    base(c); r=order(c,kind='sales_order'); o=r.json['id']; b=dict(kind='sales_order',date=D+'03-01',partner='KH1',memo='',lines=[dict(description='DV',qty='1',unit_price=2000000,vat_code='10')]); ev.note('A',c.put(f'/orders/{o}',b).status); b['lines'][0]['unit_price']=1000000; b['memo']='ghi chú của B'; r=c.put(f'/orders/{o}',b); ev.note('B',r.status); a=ev.eq('B nhận 409 xung đột phiên bản',409,r.status); return 'OK' if a else 'CONFIRMED'
@case('B23','Sửa số chứng từ thành số kế tiếp đang gợi ý bị bỏ qua')
def _(c,ev):
    base(c); r=buy(c); v=r.json['voucher_id']; buy(c,no='0000102'); n=c.get('/vouchers/next-no',type='PKT',date=D+'03-05'); ev.note('gợi ý',n); no=n.json.get('voucher_no') or n.json.get('next') or n.json.get('no'); i=c.ok('GET',f'/trade/documents/{v}/input'); i['voucher_no']=no; r=c.put(f'/trade/documents/{v}',i); a=ev.eq('Số sau khi sửa',no,r.json.get('voucher_no')); return 'OK' if a else 'CONFIRMED'
@case('B24','Đối trừ công nợ với ngày trong kỳ đã khóa')
def _(c,ev):
    base(c); sell(c,date=D+'03-05'); k=[o for o in c.ok('GET','/objects') if o['code']=='KH1'][0]['id']; post_v(c,'PT',D+'03-10',[L('111','131',1100000,credit_object=k)]); lock(c,'2026-03'); ra,se=refs(c,'131','KH1'); r=c.post('/partners/offsets',dict(account='131',object_code='KH1',date=D+'03-31',pairs=[dict(raise_ref=ra[0]['doc_ref'],settle_ref=se[0]['doc_ref'],amount=1100000)])); ev.note('r',r); a=ev.eq('Bị chặn hoặc cảnh báo',False,r.ok); return 'OK' if a else 'CONFIRMED'
@case('B25','Gửi lại bù trừ công nợ cùng khóa báo lỗi vượt số dư')
def _(c,ev):
    base(c); sell(c,date=D+'03-05'); buy(c); b=dict(date=D+'03-31',customer='KH1',supplier='NCC1',amount=1100000,three_party_reason='Biên bản cấn trừ ba bên'); r=c.post('/trade/offset',b,key='K'); ev.note('1',r); r=c.post('/trade/offset',b,key='K'); ev.note('2',r); a=ev.eq('Lần 2 trả chứng từ lần 1',True,r.ok); return 'OK' if a else 'CONFIRMED'
@case('B27','Bù trừ 131/331 của hai pháp nhân khác nhau không cảnh báo')
def _(c,ev):
    base(c); sell(c,date=D+'03-05'); buy(c,partner='NCC2'); r=c.post('/trade/offset',dict(date=D+'03-31',customer='KH1',supplier='NCC2',amount=100000)); ev.note('r',r); a=ev.eq('Có cảnh báo MST khác nhau',True,(not r.ok) or bool(r.json.get('warnings'))); return 'OK' if a else 'CONFIRMED'
@case('B12b','Trả lại hàng mua ngoại tệ, phiếu trả lại ghi đúng loại tiền (PGV-18)')
def _(c,ev):
    base(c); usd(c); r=c.post('/trade/purchases',dict(date=D+'03-05',partner='NCC1',currency='USD',exchange_rate='25000',lines=[dict(item='H1',warehouse='K1',qty='10',amount=25000000,original=100000)])); ev.note('mua',r); r=adj(c,'purchase_return','NCC1',dict(amount=25000000,original=100000,item='H1',warehouse='K1',qty='10'),date=D+'03-20',currency='USD',source_voucher_id=r.json['voucher_id']); ev.note('trả',r); b=ev.eq('Trả lại bằng USD ghi được',True,r.ok); c.ok('PUT','/exchange-rates',dict(currency='USD',date=D+'03-31',rate='26000')); r=c.get('/closing/fx-revaluation',date=D+'03-31'); ev.note('đánh giá lại',r); a=ev.eq('Không còn chênh lệch tỷ giá của nợ đã trả lại hết',0,r.json.get('loss')); ev.eq('331',0,bal(c.srv,'331',code=c.code)); return 'OK' if a and b else 'CONFIRMED'
@case('B19b','Trả lại toàn bộ hóa đơn, nhập tiền thuế theo hóa đơn điều chỉnh (PGV-18)')
def _(c,ev):
    base(c); r=sell(c,amount=1000004,line=dict(vat_amount=100005)); ev.note('bán',r); r=adj(c,'sale_return','KH1',dict(amount=1000004,vat_code='10',vat_amount=100005),date=D+'03-12'); ev.note('trả',r); a=ev.eq('131 KH1',0,bal(c.srv,'131',code=c.code)); b=ev.eq('33311',0,bal(c.srv,'33311',code=c.code)); return 'OK' if a and b else 'CONFIRMED'
