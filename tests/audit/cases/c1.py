from run import *
D='2026-'
@case('ACID-C1','Xóa sạch số dư đầu kỳ khi kỳ đã khóa')
def _(c,ev):
    s=c.srv; A=acc_id(c,'112'); B=acc_id(c,'4118')
    c.ok('POST','/opening',dict(lines=[dict(account=A,side='D',amount=5000000),dict(account=B,side='C',amount=5000000)],replace='all',reason='nhập số dư'))
    ev.eq('112 trước',5000000,bal(s,'112',code=c.code)); ev.note('khóa',lock(c,'2026-01').status)
    r=c.post('/opening',dict(lines=[dict(account=A,side='D',amount=7000000),dict(account=B,side='C',amount=7000000)],replace='all',reason='sửa')); ev.note('sửa số dư khi khóa',r); ev.eq('Sửa số dư đầu khi kỳ khóa bị chặn',False,r.ok)
    r=c.post('/opening',dict(lines=[],replace='all',reason='xóa')); ev.note('xóa hết',r)
    a=ev.eq('Xóa hết số dư đầu khi kỳ khóa bị chặn',False,r.ok); b=ev.eq('112 sau',5000000,bal(s,'112',code=c.code)); ev.note('verify',verify(c))
    return 'OK' if b else 'CONFIRMED'
@case('A1','Kết chuyển tháng 1 sau khi đã kết chuyển cả quý 1')
def _(c,ev):
    post_v(c,'PKT',D+'01-15',[L('112','511',100000000)])
    r=c.post('/closing',{'from':D+'01-01','to':D+'03-31'}); ev.note('q1',r)
    r=c.post('/closing',{'from':D+'01-01','to':D+'01-31'}); ev.note('t1',r)
    a=ev.eq('Lần kết chuyển thứ hai bị từ chối hoặc không có gì để làm',True,not r.ok or '"entry' not in r.raw.decode())
    b=ev.eq('4212 Nợ−Có đến 31/03',-100000000,bal(c.srv,'4212',D+'03-31',c.code)); ev.eq('511 đến 31/03',0,bal(c.srv,'511',D+'03-31',c.code))
    ev.note('verify',verify(c))
    return 'OK' if b else 'CONFIRMED'
@case('A2','Kết chuyển cặp 521→511 khi 511 có tài khoản con')
def _(c,ev):
    s=c.srv
    c.ok('POST','/accounts',dict(code='5111',name='Doanh thu bán hàng',parent=acc_id(c,'511')))
    k=obj(c,'KH1')['id']; post_v(c,'PKT',D+'01-10',[L('131','5111',100000000,debit_object=k)]); post_v(c,'PKT',D+'01-12',[L('521','131',10000000,credit_object=k)])
    ev.note('preview',c.get('/closing/preview',**{'from':D+'01-01','to':D+'01-31'})); r=c.post('/closing',{'from':D+'01-01','to':D+'01-31'}); ev.note('closing',r)
    b=ev.eq('4212 (lãi 90 triệu)',-90000000,bal(s,'4212',code=c.code)); a=ev.eq('TK cha 511 không có số dư riêng',0,bal(s,'511',code=c.code,prefix=False))
    ev.eq('Tổng nhóm 511',0,bal(s,'511',code=c.code)); ev.note('verify',verify(c))
    return 'OK' if a and b else 'CONFIRMED'
@case('A2b','Kết chuyển 621→154 khi 154 có tài khoản con')
def _(c,ev):
    s=c.srv
    c.ok('POST','/accounts',dict(code='1541',name='CPSX dở dang',parent=acc_id(c,'154')))
    post_v(c,'PKT',D+'01-10',[L('621','111',5000000)])
    r=c.post('/closing',{'from':D+'01-01','to':D+'01-31'}); ev.note('closing',r)
    a=ev.eq('TK cha 154 không bị ghi trực tiếp',0,bal(s,'154',code=c.code,prefix=False))
    r=c.post('/vouchers/save-and-post',V('PKT',D+'01-31',[L('1541','154',5000000)])); ev.note('chuyển tay 154→1541',r)
    return 'OK' if a else 'CONFIRMED'
def trade_base(c):
    wh(c); item(c); obj(c,'NCC1','supplier',tax_code='0101234567'); obj(c,'KH1','customer')
@case('B1','Ghi sổ lại chứng từ mua đã bỏ ghi từ màn Chứng từ')
def _(c,ev):
    s=c.srv; trade_base(c); r=buy(c); v=r.json.get('voucher_id') or r.json['id']; ev.note('buy',list(r.json.keys()))
    ev.note('unpost',c.post(f'/trade/documents/{v}/unpost',{'reason':'thử'}))
    r=c.post(f'/vouchers/{v}/actions/self_post',{}); ev.note('self_post',r)
    a=ev.eq('self_post bị từ chối',False,r.ok); ev.eq('TK 156 = giá trị sổ kho',bal(s,'156',code=c.code),(q(s,'SELECT COALESCE(SUM(amount),0) FROM stock_move',code=c.code)[0][0]))
    ev.note('đối chiếu kho',c.get('/stock/reconciliation',as_of='2026-03-31')); ev.note('verify',verify(c))
    return 'OK' if a else 'CONFIRMED'
@case('B2','Cùng Idempotency-Key, nội dung khác')
def _(c,ev):
    trade_base(c); r=buy(c,key='K1'); v=r.json.get('voucher_id') or r.json['id']
    r=buy(c,key='K1',amount=2000000); ev.note('gửi lại',r)
    a=ev.eq('Lần 2 khác nội dung → 409',409,r.status)
    i=c.ok('GET',f'/trade/documents/{v}/input'); b=ev.eq('trade_input giữ số cũ',1000000,i['lines'][0]['amount'])
    ev.eq('Sổ cái 156',1000000,bal(c.srv,'156',code=c.code))
    ev.note('unpost',c.post(f'/trade/documents/{v}/unpost',{'reason':'x'})); ev.note('post',c.post(f'/trade/documents/{v}/post',{}))
    ev.eq('Sổ cái 156 sau bỏ ghi rồi ghi lại, không sửa gì',1000000,bal(c.srv,'156',code=c.code))
    return 'OK' if b else 'CONFIRMED'
@case('B3','Vai trò bị bỏ quyền Bán hàng vẫn lập trả lại hàng bán')
def _(c,ev):
    trade_base(c); ev.note('role',c.put('/roles/KTTH',dict(grants=[dict(function='trade',actions=159),dict(function='sale',actions=1),dict(function='general_journal',actions=223)])))
    u=user(c,'an',['KTTH']); u.log=ev; r=sell(u); a=ev.eq('Lập bán bị chặn',403,r.status)
    r=u.post('/trade/adjustments',dict(date=D+'03-10',kind='sale_return',partner='KH1',lines=[dict(description='trả',amount=5000000,vat_code='10')])); b=ev.eq('Lập trả lại hàng bán bị chặn',403,r.status)
    ev.note('adj',r)
    if r.ok:
        v=r.json.get('voucher_id') or r.json.get('id'); r=u.post(f'/trade/adjustments/{v}/cancel',{'reason':'x'}); ev.eq('Hủy bị chặn',403,r.status)
    ev.note('role',c.put('/roles/KTTH',dict(grants=[dict(function='trade',actions=159),dict(function='sale',actions=159),dict(function='purchase',actions=0),dict(function='general_journal',actions=223)])))
    x=buy(c); v=x.json.get('voucher_id') or x.json['id']; ev.note('mua',x.status)
    r=u.get('/trade/documents',kind='purchase',**{'from':D+'01-01','to':D+'12-31'}); d=ev.eq('Xem danh sách mua bị chặn khi quyền Mua hàng = 0',403,r.status)
    r=u.get(f'/trade/documents/{v}/input'); ev.eq('Xem chi tiết mua bị chặn',403,r.status); ev.eq('Lập chứng từ mua bị chặn (đối chứng)',403,buy(u,no='0000999').status); ev.note('me',[g for g in u.ok('GET','/auth/me')['grants'] if g['function'] in('trade','sale','purchase')])
    return 'OK' if b and d else 'CONFIRMED'
@case('B4','Trùng hóa đơn mua, bán')
def _(c,ev):
    trade_base(c); a=buy(c,key='A'); r=buy(c,key='B'); ev.note('mua lần 2',r)
    x=ev.eq('Mua trùng hóa đơn bị chặn hoặc có cảnh báo trong trả lời',True,(not r.ok) or 'duplicate' in r.raw.decode() or 'trùng' in r.raw.decode())
    sell(c,key='A2'); r=sell(c,key='B2'); y=ev.eq('Bán trùng số hóa đơn bị chặn hoặc có cảnh báo',True,(not r.ok) or 'duplicate' in r.raw.decode() or 'trùng' in r.raw.decode())
    ev.eq('Thuế đầu vào trên bảng kê (1 hóa đơn)',1,len(q(c.srv,"SELECT 1 FROM invoice_line WHERE direction='input' AND role='vat'",code=c.code)))
    return 'OK' if x and y else 'CONFIRMED'
@case('B5','Đối tượng hai vai trò không lập được chứng từ mua')
def _(c,ev):
    wh(c); item(c); o=obj(c,'DT01','supplier',tax_code='0101234567'); r=buy(c,partner='DT01'); ev.note('mua trước',r.status); oid=o['id']
    ev.note('roles',c.put(f'/objects/{oid}/roles',{'roles':['customer','supplier']}))
    r=buy(c,partner='DT01',no='0000102'); a=ev.eq('Mua được khi đối tượng có thêm vai khách hàng',True,r.ok); ev.note('mua sau',r)
    return 'OK' if a else 'CONFIRMED'
@case('B6','Sửa diễn giải chứng từ bán làm mất đối trừ công nợ')
def _(c,ev):
    trade_base(c); a=sell(c,'0000201','2026-03-05').json; b=sell(c,'0000202','2026-03-10').json; vb=b.get('voucher_id') or b['id']
    k=[o for o in c.ok('GET','/objects') if o['code']=='KH1'][0]['id']
    pt=post_v(c,'PT',D+'03-15',[L('111','131',1100000,credit_object=k)])
    d=c.ok('GET','/partners/open-docs?account=131&object=KH1&as_of=2026-03-31'); ev.note('open',str(d)[:1500])
    P=[x for v_ in d.values() if isinstance(v_,list) for x in v_]; hd2=[x for x in P if x.get('voucher_id')==vb or '0000202' in str(x) or b['voucher_no'] in str(x)][0]; tt=[x for x in P if pt['voucher']['voucher_no'] in str(x)][0]
    ref=lambda x: x.get('doc_ref') or x.get('ref') or x.get('key')
    r=c.post('/partners/offsets',dict(account='131',object_code='KH1',date=D+'03-31',pairs=[dict(raise_ref=ref(hd2),settle_ref=ref(tt),amount=1100000)])); ev.note('đối trừ',r)
    n0=q(c.srv,'SELECT COUNT(*) FROM debt_offset',code=c.code)[0][0]; ev.eq('Số dòng đối trừ trước khi sửa',1,n0)
    i=c.ok('GET',f'/trade/documents/{vb}/input'); i['memo']='sửa diễn giải'; r=c.put(f'/trade/documents/{vb}',i); ev.note('sửa',r)
    a=ev.eq('Số dòng đối trừ sau khi chỉ sửa diễn giải',1,q(c.srv,'SELECT COUNT(*) FROM debt_offset',code=c.code)[0][0])
    ev.eq('Trả lời có báo đã gỡ đối trừ',True,'đối trừ' in r.raw.decode()); au=c.get('/audit').raw.decode(); ev.note('nhật ký nhắc đối trừ sau khi sửa','gỡ' in au)
    return 'OK' if a else 'CONFIRMED'
@case('B7','Tiến độ hợp đồng thiếu thuế GTGT')
def _(c,ev):
    trade_base(c); r=c.post('/sale-contracts',dict(side='sale',code='HD01',name='HD',partner_code='KH1',signed_date=D+'03-01',value=1100000)); ev.note('hd',r); i=r.json['id']
    r=sell(c,line=dict(dims={'contract':'HD01'})); ev.note('ban',r.status)
    r=c.get(f'/sale-contracts/{i}',as_of=D+'03-31'); ev.note('tiến độ',r)
    j=r.json; p=j.get('progress',j); a=ev.eq('Đã xuất hóa đơn (gồm thuế, như giá trị hợp đồng)',1100000,(p.get('invoiced') if isinstance(p,dict) else j.get('invoiced')))
    return 'OK' if a else 'CONFIRMED'
@case('B8','Trả lại hàng mua hai dòng cùng mặt hàng vượt tồn')
def _(c,ev):
    trade_base(c); buy(c)
    r=c.post('/trade/adjustments',dict(date=D+'03-10',kind='purchase_return',partner='NCC1',settlement='credit',memo='',lines=[dict(description='',amount=600000,vat_code='10',item='H1',warehouse='K1',qty='6')]*2)); ev.note('trả 6+6',r)
    a=ev.eq('Tồn không âm',True,onhand(c.srv,'H1',c.code)>=0); ev.note('tồn',onhand(c.srv,'H1',c.code))
    r=c.post('/stock/costing',{'to':D+'03-31'}); ev.note('tính giá',r); ev.note('summary',c.get('/stock/summary',**{'from':D+'03-01','to':D+'03-31'}));
    return 'OK' if a else 'CONFIRMED'
@case('B8b','Trả lại hàng mua lùi ngày trước ngày nhập')
def _(c,ev):
    trade_base(c); buy(c)
    r=c.post('/trade/adjustments',dict(date=D+'03-01',kind='purchase_return',partner='NCC1',settlement='credit',memo='',lines=[dict(description='',amount=500000,vat_code='10',item='H1',warehouse='K1',qty='5')])); a=ev.eq('Trả lại ngày 01/03 trước khi nhập 05/03 bị từ chối',False,r.ok); ev.note('r',r); ev.eq('Tồn đến 04/03',0,onhand(c.srv,'H1',c.code,D+'03-04'))
    return 'OK' if a else 'CONFIRMED'
