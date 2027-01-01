from run import *
D='2026-'; J=(D+'01-01',D+'01-31')
def base(c,m='moving_average'): wh(c); wh(c,'K2'); item(c,method=m); obj(c,'NCC1','supplier',tax_code='0101234567'); obj(c,'KH1')
def dim(c,kind,code): return c.ok('POST','/dimensions',dict(kind=kind,code=code,name=code))['id']
@case('C10','Chi phí gắn hai chiều bị kết chuyển sang 154 hai lần')
def _(c,ev):
    p=dim(c,'project','CT1'); h=dim(c,'contract','HD1'); post_v(c,'PKT',D+'01-10',[L('621','111',1000000,dims=dict(project=p,contract=h))]); f=lambda k,x:c.post('/jobcost/runs',dict(kind=k,code=x,date=D+'01-31',wip_close=0,memo='')); ev.note('1',f('project','CT1')); r=f('contract','HD1'); ev.note('2',r); a=ev.eq('621 cuối kỳ',0,bal(c.srv,'621',code=c.code)); ev.eq('632',1000000,bal(c.srv,'632',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('C11','Sửa dở dang đầu kỳ của công đoạn sau khi đã tính giá thành')
def _(c,ev):
    dim(c,'cost_object','CD1'); dim(c,'cost_object','CD2'); r=c.post('/stagecost/routes',dict(code='QT1',name='QT',steps=[dict(cost_object='CD1',name='B1'),dict(cost_object='CD2',name='B2')])); ev.note('quy trình',r); rt=r.json; A=acc_id(c,'154');B=acc_id(c,'4118'); c.ok('POST','/opening',dict(lines=[dict(account=A,side='D',amount=100000),dict(account=B,side='C',amount=100000)],replace='all',reason='x'))
    w=lambda m:c.put('/opening/wip',dict(lines=[dict(kind='cost_object',code='CD1',name='',account='154',material=m,labor=0,machine=0,overhead=0)])); ev.note('dd đầu',w(100000)); ids=[s.get('id') or s.get('step_id') for s in rt['steps']]; r=c.post('/stagecost/runs',dict(month='2026-01',route_id=rt['id'],memo='',steps=[dict(step_id=i,completed='10') for i in ids])); ev.note('tính T1',r); r=w(150000); ev.note('sửa dd đầu',r); a=ev.eq('Sửa dở dang đầu kỳ bị chặn sau khi đã tính',False,r.ok); return 'OK' if a else 'CONFIRMED'
@case('C12','Lắp ráp lùi ngày trước khi nhập linh kiện')
def _(c,ev):
    base(c); item(c,'LK1'); item(c,'TP',inv='155'); recv(c,'LK1',D+'03-20',10,1000000); r=c.post('/assemblies',dict(kind='assemble',date=D+'03-10',inputs=[dict(item='LK1',warehouse='K1',qty='5')],outputs=[dict(item='TP',warehouse='K1',qty='1')],memo='')); ev.note('lắp ráp',r); r2=c.post('/stock/docs',dict(kind='issue',reason='XK_KHAC',date=D+'03-10',warehouse='K1',account='632',post=True,lines=[dict(item='LK1',qty='1')])); ev.note('đối chứng phiếu xuất',r2); a=ev.eq('Bị chặn 409 như phiếu xuất',False,r.ok); ev.note('tính giá',cost(c,D+'03-31')); return 'OK' if a else 'CONFIRMED'
@case('C13','Chèn phiếu nhập lùi ngày vào kỳ đã tính giá không có cảnh báo')
def _(c,ev):
    base(c,'period_average'); recv(c,'H1',D+'01-05',10,1000000); iss(c,D+'01-20',5); ev.note('giá 1',cost(c,J[1])); r=recv(c,'H1',D+'01-15',10,2000000); ev.note('nhập chen',r); r=cost(c,J[1]); ev.note('giá 2',r); a=ev.eq('632 sau khi tính giá lại',750000,bal(c.srv,'632',code=c.code)); return 'OK' if a or 'chang' in r.raw.decode() else 'CONFIRMED'
@case('C14','Khóa kỳ khi còn phiếu xuất chưa tính giá')
def _(c,ev):
    base(c); buy(c,date=D+'01-05'); sell(c,date=D+'01-10',line=dict(item='H1',warehouse='K1',qty='5')); i=pid(c,'2026-01'); r=c.get(f'/periods/{i}/pre-close-check'); t=r.raw.decode(); ev.note('kiểm tra',t[:1500]); a=ev.eq('Kiểm tra trước khóa sổ có nhắc giá vốn hoặc kho',True,any('kho' in x['name'].lower().split() and 'đủ' not in x['name'] or 'giá vốn' in x['name'].lower() for x in r.json['checks'])); ev.note('tên mục',[x['name'] for x in r.json['checks']]); r=lock(c,'2026-01'); ev.note('khóa',r); ev.eq('Khóa bị chặn hoặc cảnh báo',True,(not r.ok) or 'giá vốn' in r.raw.decode()); ev.note('632',bal(c.srv,'632',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('C15','Lập dự phòng tồn kho lùi ngày cộng trùng 2294')
def _(c,ev):
    base(c); recv(c,'H1',D+'01-05',10,1000000); f=lambda d,n:c.post('/stock/provisions',dict(as_of=d,memo='',lines=[dict(item='H1',nrv_unit=n,note='')])); ev.note('31/12',f(D+'12-31',90000)); r=f(D+'06-30',92000); ev.note('30/06',r); a=ev.eq('2294 tại 31/12',-100000,bal(c.srv,'2294',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('C16','Dự phòng thiếu giá trị hàng chuyển kho chưa tính giá')
def _(c,ev):
    base(c); recv(c,'H1',D+'01-05',10,1000000); c.ok('POST','/stock/transfers',dict(item='H1',from_warehouse='K1',to_warehouse='K2',date=D+'01-06',qty='8',memo='')); r=c.get('/stock/provisions/sheet',as_of=D+'12-31'); ev.note('bảng',r); a=ev.eq('Giá gốc trên bảng dự phòng = 1.000.000',True,'1000000' in r.raw.decode()); return 'OK' if a or not r.ok else 'CONFIRMED'
@case('C17','Bình quân cuối kỳ làm tròn từng dòng: tồn âm giá trị')
def _(c,ev):
    base(c,'period_average'); recv(c,'H1',D+'01-05',6,3)
    for i in range(5): iss(c,D+'01-1%d'%i,1)
    ev.note('giá T1',cost(c,J[1])); v=bal(c.srv,'156',code=c.code); a=ev.eq('156 không âm khi còn 1 cái',True,v>=0); ev.note('156',v); recv(c,'H1',D+'02-05',5,5000); iss(c,D+'02-10',1); r=cost(c,D+'02-28'); ev.note('giá T2',r); ev.eq('Tính giá T2 chạy được',True,r.ok); return 'OK' if a else 'CONFIRMED'
@case('C18','Sửa dở dang đầu kỳ khi kỳ đầu đã khóa')
def _(c,ev):
    dim(c,'cost_object','CD1'); A=acc_id(c,'154');B=acc_id(c,'4118'); c.ok('POST','/opening',dict(lines=[dict(account=A,side='D',amount=100000),dict(account=B,side='C',amount=100000)],replace='all',reason='x')); ev.note('nhập',c.put('/opening/wip',dict(lines=[dict(kind='cost_object',code='CD1',name='',account='154',material=100000,labor=0,machine=0,overhead=0)])).status); lock(c,'2026-01'); r=c.put('/opening/wip',{'lines':[]}); ev.note('xóa',r); a=ev.eq('Bị chặn vì kỳ đã khóa',False,r.ok); return 'OK' if a else 'CONFIRMED'
@case('C19','Phiếu xuất đơn lẻ, lắp ráp không chống gửi trùng')
def _(c,ev):
    base(c); recv(c,'H1',D+'01-05',10,1000000); iss(c,D+'01-10',2,key='k1'); iss(c,D+'01-10',2,key='k1'); a=ev.eq('Tồn sau 2 lần gửi cùng khóa',8.0,onhand(c.srv,'H1',c.code)); return 'OK' if a else 'CONFIRMED'
@case('C20','Sửa phiếu kho bỏ version ghi đè người khác')
def _(c,ev):
    base(c); recv(c,'H1',D+'01-05',100,1000000); b=lambda qy,**k:dict(dict(kind='issue',reason='XK_KHAC',date=D+'01-10',warehouse='K1',account='632',post=False,lines=[dict(item='H1',qty=qy)]),**k); r=c.post('/stock/docs',b('5')); ev.note('nháp',r); i=r.json['id']; r=c.put(f'/stock/docs/{i}',b('50',version=r.json.get('version',1))); ev.note('B sửa',r.status); r=c.put(f'/stock/docs/{i}',b('7')); ev.note('C sửa không version',r.status); a=ev.eq('PUT thiếu version bị từ chối',False,r.ok); r=c.post(f'/stock/docs/{i}/post',{}); ev.note('A ghi sổ không gửi version',r.status); return 'OK' if a else 'CONFIRMED'
@case('C21','Số lượng thành phẩm quá 4 số lẻ')
def _(c,ev):
    wh(c); item(c,'A',inv='155'); post_v(c,'PKT',D+'01-10',[L('621','111',6000000)]); r=c.post('/prodcost/runs',dict(month='2026-01',wip_close=0,outputs=[dict(code='A',qty='10.123456',warehouse='K1')])); ev.note('r',r); a=ev.eq('Bị từ chối quá 4 số lẻ',False,r.ok); x=iss(c,D+'01-31','10.123456','A'); ev.note('xuất hết',x); return 'OK' if a else 'CONFIRMED'
@case('C22','TK kho 111, đổi đơn vị tính khi đã có phát sinh')
def _(c,ev):
    base(c); r=c.post('/stock/items',dict(code='X1',name='x',unit='cái',method='fifo',inventory_account='111',cogs_account='632')); a=ev.eq('TK kho 111 bị từ chối',False,r.ok); recv(c,'H1',D+'01-05',10,1000000); g=[x for x in c.ok('GET','/stock/items') if x['code']=='H1'][0]; r=c.put('/stock/items/H1',dict(code='H1',name='H',unit='thùng',method='moving_average',inventory_account='156',cogs_account='632')); ev.note('đổi ĐVT',r); ev.eq('Đổi đơn vị khi đã có phiếu bị từ chối',False,r.ok); return 'OK' if a else 'CONFIRMED'
@case('C23','Ngừng theo dõi mặt hàng còn tồn')
def _(c,ev):
    base(c); recv(c,'H1',D+'01-05',10,1000000); r=c.put('/stock/items/H1/active',{'active':False}); ev.note('ngừng',r); ev.eq('Có nhắc còn tồn',True,not r.ok or 'tồn' in r.raw.decode()); r=c.get('/stock/card',item='H1',**M(*J)); ev.note('thẻ kho',r); a=ev.eq('Thẻ kho vẫn xem được',True,r.ok); r=c.get('/stock/counts/sheet',date=J[1],warehouse='K1'); ev.note('bảng kiểm kê có H1','H1' in r.raw.decode()); return 'OK' if a else 'CONFIRMED'
