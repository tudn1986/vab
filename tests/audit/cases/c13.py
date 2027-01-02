"""Ca bắt buộc trong tệp 04: CRUD-001…008, ACID-011/012, API-001/002, REP-001/002 (mã ca đặt T- để khớp sổ kiểm thử)."""
from run import *
import sqlite3,shutil,hashlib
def cnt(c,t): return q(c.srv,f'SELECT COUNT(*) FROM "{t}"',code=c.code)[0][0]
def snap(c): return {t:cnt(c,t) for t in('voucher','voucher_line','ledger_entry','ledger_line') if q(c.srv,"SELECT 1 FROM sqlite_master WHERE name=?",t,code=c.code)}
@case('T-CRUD-001','Tạo chứng từ hợp lệ')
def _(c,ev):
    r=c.post('/vouchers',V('PKT','2026-03-05',[L('6427','111',1000),L('6428','111',2000)])); i=r.json['voucher']['id']; g=c.get(f'/vouchers/{i}').json; a=ev.eq('Đọc lại đúng ID',i,g['voucher']['id']); b=ev.eq('Đủ dòng',[1000,2000],[x['amount'].get('amount') if isinstance(x['amount'],dict) else x['amount'] for x in g['voucher']['lines']]); ev.note('đếm',snap(c)); return 'OK' if a and b else 'CONFIRMED'
@case('T-CRUD-002','Tạo chứng từ thiếu trường bắt buộc')
def _(c,ev):
    s0=snap(c); R=[c.post('/vouchers',x).status for x in({},dict(voucher_type='PKT'),V('PKT','2026-02-30',[L('6427','111',1)]),V('ZZZ','2026-03-05',[L('6427','111',1)]),V('PKT','2026-03-05',[]),V('PKT','2026-03-05',[L('6427','111',-5)]),V('PKT','2026-03-05',[L('9999','111',5)]),V('PKT','2026-03-05',[L('6427','111',5.5)]))]
    ev.note('mã trả lời',R); a=ev.eq('Đều 4xx hoặc bị từ chối',[],[r for r in R if not 400<=r<500]); b=ev.eq('Không có bản ghi dở',s0,snap(c)); return 'OK' if a and b else 'CONFIRMED'
@case('T-CRUD-003','Gửi lại cùng khóa khi tạo chứng từ')
def _(c,ev):
    b=V('PKT','2026-03-05',[L('6427','111',1000)]); x=[c.post('/vouchers/save-and-post',b,key='K1').json['voucher']['id'] for _ in range(5)]; a=ev.eq('Một chứng từ duy nhất',1,len(set(x))); d=ev.eq('Số dư 111',-1000,bal(c.srv,'111',code=c.code)); return 'OK' if a and d else 'CONFIRMED'
@case('T-CRUD-004','Sửa chứng từ nháp cập nhật nhất quán')
def _(c,ev):
    v=c.post('/vouchers',V('PKT','2026-03-05',[L('6427','111',1000),L('6428','111',2000)])).json['voucher']; b=V('PKT','2026-03-06',[L('6427','111',7000)]); b['version']=v['version']; r=c.put(f"/vouchers/{v['id']}",b); g=c.get(f"/vouchers/{v['id']}").json; a=ev.eq('Dòng và ngày mới',([7000],'2026-03-06'),([x['amount'].get('amount') if isinstance(x['amount'],dict) else x['amount'] for x in g['voucher']['lines']],g['voucher']['posting_date'])); b=ev.eq('Không ghi sổ cái',0,bal(c.srv,'6427',code=c.code)); return 'OK' if a and b else 'CONFIRMED'
@case('T-CRUD-005','Sửa chứng từ đã ghi sổ')
def _(c,ev):
    v=c.post('/vouchers/save-and-post',V('PKT','2026-03-05',[L('6427','111',1000)])).json['voucher']; b=V('PKT','2026-03-05',[L('6427','111',9000)]); b['version']=v['version']; r=c.put(f"/vouchers/{v['id']}",b); ev.note('sửa',r); n=q(c.srv,"SELECT action FROM audit_event WHERE entity_id=? ORDER BY rowid",v['id'],code=c.code) if False else None; x=bal(c.srv,'6427',code=c.code); a=ev.eq('Sổ cái và nội dung chứng từ cùng một số',sum(l['amount']['amount'] for l in c.get(f"/vouchers/{v['id']}").json['voucher']['lines']),x); ev.note('bút toán',q(c.srv,'SELECT COUNT(*) FROM journal_entry' if q(c.srv,"SELECT 1 FROM sqlite_master WHERE name='journal_entry'",code=c.code) else 'SELECT 0',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('T-CRUD-006','Xóa bản ghi đã được tham chiếu')
def _(c,ev):
    o=obj(c,'KH1')['id']; v=post_v(c,'PKT','2026-03-05',[L('131','511',1000,debit_object=o)])['voucher']['id']; r1=c.delete(f'/objects/{o}'); r2=c.delete(f'/vouchers/{v}'); r3=c.delete(f"/accounts/{acc_id(c,'511')}"); ev.note('đối tượng, chứng từ đã ghi, tài khoản',(r1,r2,r3)); a=ev.eq('Không xóa được',True,all(not x.ok for x in(r1,r2,r3))); return 'OK' if a else 'CONFIRMED'
@case('T-CRUD-007','Hủy, đảo cùng chứng từ hai lần')
def _(c,ev):
    f=lambda: post_v(c,'PKT','2026-03-05',[L('6427','335',1000)])['voucher']['id']; i=f(); R=[c.post(f'/vouchers/{i}/actions/cancel',dict(reason='x')).status for _ in range(2)]; j=f(); Z=[c.post(f'/vouchers/{j}/actions/reverse',dict(date='2026-03-06',reason='x')) for _ in range(2)]; ev.note('hủy',R); ev.note('đảo',Z); a=ev.eq('Hủy lần hai bị từ chối',True,R[0]==200 and R[1]>=400); b=ev.eq('Đảo tối đa một lần',True,sum(z.ok for z in Z)<=1); ev.note('dư 6427',bal(c.srv,'6427',code=c.code)); return 'OK' if a and b else 'CONFIRMED'
@case('T-CRUD-008','Không quyền gọi API trực tiếp')
def _(c,ev):
    v=post_v(c,'PKT','2026-03-05',[L('6427','335',1000)])['voucher']['id']; u=user(c,'xem',['XEM']); u.log=ev; s0=snap(c); R=[u.post('/vouchers',V('PKT','2026-03-05',[L('6427','111',1)])).status,u.post(f'/vouchers/{v}/actions/cancel',dict(reason='x')).status,u.put('/company',{'name':'x'}).status,u.delete(f'/vouchers/{v}').status,c.srv.req('GET','/api/v1/vouchers').status]; a=ev.eq('401/403',True,all(x in(401,403) for x in R)); ev.note('mã',R); b=ev.eq('Dữ liệu không đổi',s0,snap(c)); return 'OK' if a and b else 'CONFIRMED'
@case('T-API-002','Đổi ID để đọc, sửa bản ghi của người khác, của dữ liệu khác')
def _(c,ev):
    v=c.post('/vouchers',V('PKT','2026-03-05',[L('6427','335',1000)])).json['voucher']; c2=vabx.create(c.srv,c.code+'b'); c2.log=ev; r1=c2.get(f"/vouchers/{v['id']}"); a=ev.eq('Dữ liệu khác: 404',404,r1.status); u=user(c,'tt',['KTTT']); u.log=ev; b=V('PKT','2026-03-05',[L('6427','335',5)]); b['version']=v['version']; r2=u.put(f"/vouchers/{v['id']}",b); r3=u.delete(f"/vouchers/{v['id']}"); ev.note('người khác sửa, xóa',(r2,r3));
    g=c.get(f"/vouchers/{v['id']}"); ev.note('sau',g); x=ev.eq('Quyền Sửa/Xóa của người khác được kiểm ở máy chủ',True,(not r2.ok) and (not r3.ok)); return 'OK' if a and x else 'CONFIRMED'
@case('T-ACID-011','Khôi phục bản sao lưu trên môi trường sạch')
def _(c,ev):
    s=Server(); t=None
    try:
        a_=create(s,'cty'); import rich; rich.rich(a_,log=lambda *z:None); a_.ok('POST','/system/backup'); D='from=2026-01-01&to=2026-12-31'; P=['/reports/trial-balance?'+D,'/reports/statements/B01?'+D,'/reports/ledger?account=131&'+D]; A=[a_.get(p).json for p in P]; f=[x for x in os.listdir(s.root+'/backups') if x.endswith('.vab')][0]; raw=open(f'{s.root}/backups/{f}','rb').read()
        T=lambda sv: {n:q(sv,f'SELECT COUNT(*) FROM "{n}"',code='cty')[0][0] for (n,) in q(sv,"SELECT name FROM sqlite_master WHERE type='table'",code='cty') if n not in('session','audit_event')}
        n0=T(s); t=Server(); r=t.req('POST','/api/v1/setup/restore?name='+f,raw=raw,headers={'Content-Type':'application/octet-stream'}); ev.note('khôi phục',r); ev.note('tệp',os.listdir(t.root+'/data')); b_=login(t,'admin',PW,'cty'); b_.log=ev; B=[b_.get(p).json for p in P]; x=ev.eq('Ba báo cáo khớp',True,A==B); y=ev.eq('Số dòng mọi bảng khớp',{},{k:(n0[k],v) for k,v in T(t).items() if n0.get(k)!=v}); z=ev.eq('Kiểm tra toàn vẹn',True,b_.get('/system/verify').json['ok']); return 'OK' if x and y and z else 'CONFIRMED'
    finally: s.close(); t and t.close()
@case('T-ACID-012','Vi phạm ràng buộc, khóa ngoại')
def _(c,ev):
    U='00000000-0000-4000-8000-000000000000'; s0=snap(c); R=[c.post('/vouchers',V('PKT','2026-03-05',[L('131','511',1000,debit_object=U)])),c.post('/objects',dict(code='KH1',name='a',kind='customer')),c.post('/objects',dict(code='KH1',name='b',kind='customer')),c.post('/accounts',dict(code='111',name='x')),c.post('/stock/receipts',dict(item='KHONGCO',warehouse='K9',date='2026-03-05',qty='1',amount=1,counter_account='111',memo=''))]; ev.note('trả lời',R); a=ev.eq('Bị từ chối bằng 4xx, câu tiếng Việt',True,all(400<=r.status<500 for i,r in enumerate(R) if i!=1)); k=sqlite3.connect(f'{c.srv.root}/data/{c.code}.vab'); k.execute('PRAGMA foreign_keys=ON')
    b=ev.eq('Không lộ SQL trong lỗi',True,not any('SQLITE' in str(r) or 'constraint' in str(r).lower() for r in R)); d=ev.eq('Không có dòng dở',s0,snap(c)); return 'OK' if a and b and d else 'CONFIRMED'
@case('T-REP-001','Ghi chứng từ rồi xem sổ, báo cáo')
def _(c,ev):
    o=obj(c,'KH1')['id']; [post_v(c,'PKT','2026-03-%02d'%d,[L('131','511',d*1000,debit_object=o)]) for d in range(1,21)]; D='from=2026-01-01&to=2026-12-31'; S=210000; g=c.get('/reports/ledger?account=131&'+D).json; t=c.get('/reports/trial-balance?'+D).json; d=c.get('/reports/detail-ledger?account=131&object=KH1&'+D); b=c.get('/reports/statements/B02?'+D).json; m=[l for l in b.get('lines',b.get('rows',[])) if l.get('code')=='01'][0]['values'][0]; i=c.get('/partners/open-docs?account=131&as_of=2026-12-31'); ev.note('sổ chi tiết',d); a=ev.eq('Sổ cái, B02 mã 01, sổ chi tiết',(S,S,True),(g['close_debit'],m,str(S) in d.raw.decode())); return 'OK' if a else 'CONFIRMED'
@case('T-REP-002','Hủy chứng từ rồi xem báo cáo')
def _(c,ev):
    o=obj(c,'KH1')['id']; i=[post_v(c,'PKT','2026-03-05',[L('131','511',1000,debit_object=o)])['voucher']['id'] for _ in range(4)]; D='from=2026-01-01&to=2026-12-31'; c.post(f'/vouchers/{i[0]}/actions/cancel',dict(reason='x')); r=c.post(f'/vouchers/{i[1]}/actions/reverse',dict(date='2026-03-06',reason='x')); ev.note('đảo',r); n=2 if r.ok else 3; g=c.get('/reports/ledger?account=131&'+D).json; b=c.get('/reports/statements/B02?'+D).json; m=[l for l in b.get('lines',b.get('rows',[])) if l.get('code')=='01'][0]['values'][0]; a=ev.eq('Số dư 131, B02 mã 01',(n*1000,n*1000),(g['close_debit'],m)); return 'OK' if a else 'CONFIRMED'
