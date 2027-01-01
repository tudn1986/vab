from run import *
D='2026-'; J={'from':D+'01-01','to':D+'01-31'}
def base(c,m='moving_average'): wh(c); item(c,method=m); obj(c,'NCC1','supplier',tax_code='0101234567')
def iss(c,date,qty,it='H1',w='K1'): return c.post('/stock/issues',dict(item=it,warehouse=w,date=date,qty=str(qty),memo=''))
def pret(c,date,amount,qty,it='H1',**k): return c.post('/trade/adjustments',dict(date=date,kind='purchase_return',partner='NCC1',settlement='credit',memo='',lines=[dict(description='',amount=amount,vat_code=None,item=it,warehouse='K1',qty=str(qty),**k)]))
@case('C1','Trả lại hàng mua theo giá hóa đơn làm giá trị kho âm, tính giá 500')
def _(c,ev):
    base(c); recv(c,'H1',D+'01-05',10,100000); recv(c,'H1',D+'01-10',10,500000); ev.note('xuất 15',iss(c,D+'01-12',15).status)
    r=pret(c,D+'01-15',200000,4); ev.note('trả 4',r)
    ev.note('kho',c.get('/stock/summary',**J)); ev.note('xuất 1',iss(c,D+'01-20',1)); r=c.post('/stock/costing',{'to':D+'01-31'}); a=ev.eq('Tính giá vốn không lỗi 500',True,r.status!=500); ev.note('tính giá',r)
    ev.note('summary',c.get('/stock/summary',**J)); return 'OK' if a else 'CONFIRMED'
@case('C1a','Giá trị kho âm, xuất nửa đơn vị: máy chủ rơi kết nối')
def _(c,ev):
    base(c); recv(c,'H1',D+'01-05',10,100000); recv(c,'H1',D+'01-10',10,500000); iss(c,D+'01-12',15); pret(c,D+'01-15',200000,4); iss(c,D+'01-20','0.5')
    try: r=c.get('/stock/summary',**J); ev.note('r',r); a=ev.eq('Báo cáo tồn kho trả lời bình thường',True,r.ok)
    except Exception as e: a=ev.eq('Báo cáo tồn kho trả lời bình thường',True,repr(e)[:200])
    ev.eq('máy chủ còn sống',None,c.srv.p.poll()); return 'OK' if a else 'CONFIRMED'
@case('C1b','Hết hàng nhưng còn giá trị âm trên TK 156')
def _(c,ev):
    base(c); recv(c,'H1',D+'01-05',10,100000); recv(c,'H1',D+'01-10',10,500000); iss(c,D+'01-12',10); ev.note('trả',pret(c,D+'01-15',500000,10)); ev.note('tính giá',c.post('/stock/costing',{'to':D+'01-31'}))
    a=ev.eq('Tồn 0 thì TK 156 = 0',(0,0),(onhand(c.srv,'H1',c.code),bal(c.srv,'156',code=c.code))); ev.note('đối chiếu',c.get('/stock/reconciliation',as_of=D+'01-31')); return 'OK' if a else 'CONFIRMED'
@case('C2','Trả lại hàng đích danh không chọn lô làm hỏng báo cáo kho toàn công ty')
def _(c,ev):
    base(c); item(c,'D1','specific'); recv(c,'D1',D+'01-05',10,1000000); recv(c,'H1',D+'01-05',10,1000000); r0=c.get('/stock/summary',**J); ev.eq('Trước: báo cáo chạy',200,r0.status)
    r=pret(c,D+'01-15',300000,3,'D1'); ev.note('trả lại',r); x=[]
    for p in ('/stock/summary?from=2026-01-01&to=2026-01-31','/stock/aging?as_of=2026-01-31','/stock/provisions/sheet?as_of=2026-01-31'): z=c.get(p); x.append(z.status); ev.note(p,z)
    a=ev.eq('Sau: ba báo cáo vẫn chạy',[200]*3,x); return 'OK' if a or not r.ok else 'CONFIRMED'
@case('C3','Bỏ ghi phiếu nhập hai dòng cùng mặt hàng làm kho âm')
def _(c,ev):
    base(c); r=c.post('/stock/docs',dict(kind='receipt',reason='NK_KHAC',date=D+'01-05',warehouse='K1',account='111',person='',department='',memo='',ref_no='',attachments='',post=True,lines=[dict(item='H1',qty='5',amount=500000,memo='',lot_no=''),dict(item='H1',qty='5',amount=600000,memo='',lot_no='')])); ev.note('nhập',r); i=r.json.get('id') or r.json['doc']['id']
    iss(c,D+'01-10',5); r=c.post(f'/stock/docs/{i}/unpost',{'reason':'thử'}); ev.note('bỏ ghi',r); a=ev.eq('Bỏ ghi bị chặn vì sẽ âm kho',False,r.ok); ev.eq('Tồn >= 0',True,onhand(c.srv,'H1',c.code)>=0); ev.note('tính giá',c.post('/stock/costing',{'to':D+'01-31'})); return 'OK' if a else 'CONFIRMED'
@case('C4','Hủy phiếu chuyển kho khi kho nhận đã xuất tiếp')
def _(c,ev):
    base(c); wh(c,'K2'); recv(c,'H1',D+'01-06',10,1000000); r=c.post('/stock/transfers',dict(item='H1',from_warehouse='K1',to_warehouse='K2',date=D+'01-06',qty='10',memo='')); ev.note('chuyển',r); ev.note('xuất',iss(c,D+'01-10',10,w='K2').status)
    m=q(c.srv,"SELECT id FROM stock_move WHERE kind='transfer_out'",code=c.code)[0][0]; r=c.delete(f'/stock/transfers/{m}'); ev.note('hủy',r); a=ev.eq('Hủy bị chặn',False,r.ok)
    k2=q(c.srv,"SELECT SUM(CASE WHEN m.kind IN('receipt','transfer_in') THEN CAST(qty AS REAL) ELSE -CAST(qty AS REAL) END) FROM stock_move m JOIN warehouse w ON w.id=m.warehouse_id WHERE w.code='K2'",code=c.code)[0][0]; ev.eq('Tồn K2',0.0,k2); ev.note('tính giá',c.post('/stock/costing',{'to':D+'01-31'})); return 'OK' if a else 'CONFIRMED'
@case('C5','Hủy phiếu nhập thành phẩm của giá thành tháng từ Kho')
def _(c,ev):
    wh(c); item(c,'A',inv='155'); post_v(c,'PKT',D+'01-10',[L('621','111',6000000)]); r=c.post('/prodcost/runs',dict(month='2026-01',wip_close=0,outputs=[dict(code='A',qty='60',warehouse='K1')])); ev.note('tính',r); R=r.json['id']; M=r.json['outputs'][0]['receipt_move_id']
    r=c.post(f'/stock/receipts/{M}/cancel',{'reason':'thử'}); ev.note('hủy phiếu ở kho',r); a=ev.eq('Hủy ở Kho bị chặn',False,r.ok); ev.note('số dư 155,154',(bal(c.srv,'155',code=c.code),bal(c.srv,'154',code=c.code)))
    r=c.post(f'/prodcost/runs/{R}/cancel',{'reason':'thử'}); ev.note('hủy lần tính',r); ev.eq('Hủy lần tính còn làm được',True,r.ok); ev.note('tính lại',c.post('/prodcost/runs',dict(month='2026-01',wip_close=0,outputs=[dict(code='A',qty='60',warehouse='K1')]))); return 'OK' if a else 'CONFIRMED'
@case('C6','Phân bổ chi phí chung hai lần cùng khoản 627')
def _(c,ev):
    ev.note('dim',c.post('/dimensions',dict(kind='project',code='CT1',name='CT1'))); post_v(c,'PKT',D+'01-10',[L('6271','111',1000000)]); b=lambda t: {'from':D+'01-01','to':t,'kind':'project','basis':'manual','targets':[dict(code='CT1',weight='1')]}
    ev.note('lần 1',c.post('/overhead/runs',b(D+'01-31'))); r=c.post('/overhead/runs',b(D+'01-15')); ev.note('lần 2',r); a=ev.eq('6271 sau hai lần',0,bal(c.srv,'6271',code=c.code)); ev.eq('154',1000000,bal(c.srv,'154',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('C7','Tính giá thành tháng trước sau tháng sau')
def _(c,ev):
    post_v(c,'PKT',D+'01-10',[L('154','111',200000)]); post_v(c,'PKT',D+'02-10',[L('621','111',100000)]); o=[dict(code='A',qty='10')]
    ev.note('T2',c.post('/prodcost/runs',dict(month='2026-02',wip_close=0,outputs=o))); r=c.post('/prodcost/runs',dict(month='2026-01',wip_close=0,outputs=o)); ev.note('T1',r); a=ev.eq('154 cuối T2',0,bal(c.srv,'154',D+'02-28',c.code)); ev.eq('155',300000,bal(c.srv,'155',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('C8','Tính giá theo mặt hàng đã nhận hàng gộp mã')
def _(c,ev):
    base(c); item(c,'H2'); recv(c,'H1',D+'01-05',10,1000000); recv(c,'H2',D+'01-06',5,600000); ev.note('gộp',c.post('/stock/items/H1/merge',dict(into='H2',date=D+'01-20',reason='trùng'))); iss(c,D+'01-25',3,'H2')
    r=c.post('/stock/costing/items',dict(to=D+'01-31',items=['H2'])); ev.note('tính theo mặt hàng',r); a=ev.eq('Giá vốn 632 = 320.000',320000,bal(c.srv,'632',code=c.code)); ev.note('tính đủ',c.post('/stock/costing',{'to':D+'01-31'})); ev.eq('632 sau khi tính đủ',320000,bal(c.srv,'632',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('C9','Các đường ghi sổ kho trong kỳ đã khóa')
def _(c,ev):
    base(c); wh(c,'K2'); item(c,'H2'); item(c,'TP'); item(c,'LK1');
    for x in('H1','H2','LK1'): recv(c,x,D+'01-05',100,10000000)
    m=iss(c,D+'01-06',1).json; t=c.post('/stock/transfers',dict(item='H1',from_warehouse='K1',to_warehouse='K2',date=D+'01-06',qty='1',memo='')).json
    ids=lambda k: q(c.srv,f"SELECT id FROM stock_move WHERE kind='{k}' ORDER BY id",code=c.code)[0][0]; mi,mt=ids('issue'),ids('transfer_out')
    ev.note('khóa',lock(c,'2026-01').status); n=lambda: q(c.srv,"SELECT COUNT(*),COALESCE(SUM(CAST(qty AS REAL)),0) FROM stock_move WHERE move_date<='2026-01-31'",code=c.code)[0]
    T=[('Đối chứng: phiếu nhập /stock/receipts','POST','/stock/receipts',dict(item='H1',warehouse='K1',date=D+'01-20',qty='1',amount=1,counter_account='111',memo='')),('Phiếu xuất /stock/issues','POST','/stock/issues',dict(item='H1',warehouse='K1',date=D+'01-20',qty='1',memo='')),('Chuyển kho /stock/transfers','POST','/stock/transfers',dict(item='H1',from_warehouse='K1',to_warehouse='K2',date=D+'01-20',qty='1',memo='')),('Phiếu xuất nhiều dòng /stock/slips/issue','POST','/stock/slips/issue',dict(warehouse='K1',date=D+'01-20',memo='',lines=[dict(item='H1',qty='1',memo='')])),('Phiếu chuyển nhiều dòng /stock/slips/transfer','POST','/stock/slips/transfer',dict(from_warehouse='K1',to_warehouse='K2',date=D+'01-20',memo='',lines=[dict(item='H1',qty='1',memo='')])),('Hủy phiếu xuất','DELETE',f'/stock/issues/{mi}',None),('Hủy phiếu chuyển','DELETE',f'/stock/transfers/{mt}',None),('Lắp ráp /assemblies','POST','/assemblies',dict(kind='assemble',date=D+'01-20',inputs=[dict(item='LK1',warehouse='K1',qty='1')],outputs=[dict(item='TP',warehouse='K1',qty='1')],memo='')),('Kiểm kê thiếu /stock/stocktakes','POST','/stock/stocktakes',dict(item='H2',warehouse='K1',date=D+'01-31',counted_qty='99',memo='')),('Gộp mặt hàng','POST','/stock/items/H1/merge',dict(into='H2',date=D+'01-31',reason='x'))]
    bad=0
    for nm,me,p,b in T:
        a0=n(); r=c.call(me,p,b); a1=n(); ok=a0==a1; bad+=not ok; ev.eq(nm+' không đổi sổ kho kỳ khóa',a0,a1); ev.note(nm,f'{r.status} {r.code}')
    r=c.post('/stock/costing',{'to':D+'02-28'}); ev.note('tính giá đến 28/02',r); return 'OK' if not bad else 'CONFIRMED'
@case('C9b','Các đường ghi sổ kho trong kỳ đã khóa (tính giá vốn trước để khóa được kỳ)')
def _(c,ev):
    base(c); wh(c,'K2'); item(c,'H2'); item(c,'TP'); item(c,'LK1');
    for x in('H1','H2','LK1'): recv(c,x,D+'01-05',100,10000000)
    m=iss(c,D+'01-06',1).json; t=c.post('/stock/transfers',dict(item='H1',from_warehouse='K1',to_warehouse='K2',date=D+'01-06',qty='1',memo='')).json
    ids=lambda k: q(c.srv,f"SELECT id FROM stock_move WHERE kind='{k}' ORDER BY id",code=c.code)[0][0]; mi,mt=ids('issue'),ids('transfer_out')
    c.ok('POST','/stock/costing',{'to':D+'01-31'}); k=lock(c,'2026-01'); ev.note('khóa',k.status); assert k.ok,k; n=lambda: q(c.srv,"SELECT COUNT(*),COALESCE(SUM(CAST(qty AS REAL)),0) FROM stock_move WHERE move_date<='2026-01-31'",code=c.code)[0]
    T=[('Đối chứng: phiếu nhập /stock/receipts','POST','/stock/receipts',dict(item='H1',warehouse='K1',date=D+'01-20',qty='1',amount=1,counter_account='111',memo='')),('Phiếu xuất /stock/issues','POST','/stock/issues',dict(item='H1',warehouse='K1',date=D+'01-20',qty='1',memo='')),('Chuyển kho /stock/transfers','POST','/stock/transfers',dict(item='H1',from_warehouse='K1',to_warehouse='K2',date=D+'01-20',qty='1',memo='')),('Phiếu xuất nhiều dòng /stock/slips/issue','POST','/stock/slips/issue',dict(warehouse='K1',date=D+'01-20',memo='',lines=[dict(item='H1',qty='1',memo='')])),('Phiếu chuyển nhiều dòng /stock/slips/transfer','POST','/stock/slips/transfer',dict(from_warehouse='K1',to_warehouse='K2',date=D+'01-20',memo='',lines=[dict(item='H1',qty='1',memo='')])),('Hủy phiếu xuất','DELETE',f'/stock/issues/{mi}',None),('Hủy phiếu chuyển','DELETE',f'/stock/transfers/{mt}',None),('Lắp ráp /assemblies','POST','/assemblies',dict(kind='assemble',date=D+'01-20',inputs=[dict(item='LK1',warehouse='K1',qty='1')],outputs=[dict(item='TP',warehouse='K1',qty='1')],memo='')),('Kiểm kê thiếu /stock/stocktakes','POST','/stock/stocktakes',dict(item='H2',warehouse='K1',date=D+'01-31',counted_qty='99',memo='')),('Gộp mặt hàng','POST','/stock/items/H1/merge',dict(into='H2',date=D+'01-31',reason='x'))]
    bad=0
    for nm,me,p,b in T:
        a0=n(); r=c.call(me,p,b); a1=n(); ok=a0==a1; bad+=not ok; ev.eq(nm+' không đổi sổ kho kỳ khóa',a0,a1); ev.note(nm,f'{r.status} {r.code}')
    r=c.post('/stock/costing',{'to':D+'02-28'}); ev.note('tính giá đến 28/02',r); return 'OK' if not bad else 'CONFIRMED'
