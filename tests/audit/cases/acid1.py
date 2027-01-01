from run import *
import threading,shutil
D='2026-'
def par(fs):
    out=[None]*len(fs)
    def w(i):
        try: out[i]=fs[i]()
        except Exception as e: out[i]=e
    t=[threading.Thread(target=w,args=(i,)) for i in range(len(fs))]
    for x in t: x.start()
    for x in t: x.join()
    return out
def sts(r): return sorted([x.status if hasattr(x,'status') else type(x).__name__ for x in r],key=str)
@case('ACID-001','Mua hàng lỗi giữa chừng: không để lại gì')
def _(c,ev):
    wh(c); item(c); obj(c,'NCC1','supplier',tax_code='0101234567'); s=c.srv; T=['voucher','voucher_line','ledger_entry','ledger_line','stock_move','trade_input','invoice_line','object_balance']; n=lambda:{t:q(s,f'SELECT COUNT(*) FROM {t}',code=c.code)[0][0] for t in T}; a0=n(); na=q(s,'SELECT COUNT(*) FROM audit_event',code=c.code)[0][0]
    r=c.post('/trade/purchases',dict(date=D+'01-05',partner='NCC1',lines=[dict(item='H1',warehouse='K1',qty='10',amount=1000000),dict(item='H1',warehouse='KHONG',qty='1',amount=1)])); ev.note('dòng 2 sai kho',r); b=ev.eq('Số dòng các bảng không đổi',a0,n()); ev.eq('Nhật ký không ghi việc không thành',na,q(s,'SELECT COUNT(*) FROM audit_event',code=c.code)[0][0]); return 'OK' if b and not r.ok else 'CONFIRMED'
@case('ACID-002','Ghi sổ đồng thời cùng một nháp, 20 lượt × 8 yêu cầu')
def _(c,ev):
    s=c.srv; bad=0; hist={}
    for i in range(20):
        v=c.ok('POST','/vouchers',V('PKT',D+'01-05',[L('112','4118',1000)]))['voucher']['id']; r=par([lambda:c.post(f'/vouchers/{v}/actions/self_post',{})]*8); k=tuple(sts(r)); hist[k]=hist.get(k,0)+1
        n=q(s,"SELECT COUNT(*) FROM ledger_entry e WHERE lower(hex(e.voucher_id))=? AND voided=0",v.replace('-',''),code=c.code)[0][0]; bad+=n!=1
    ev.note('kết quả',{str(k):v for k,v in hist.items()}); a=ev.eq('Số nháp có khác 1 bút toán',0,bad); b=ev.eq('112',20000,bal(s,'112',code=c.code)); ev.eq('verify',(True,[]),verify(c)); return 'OK' if a and b else 'CONFIRMED'
@case('ACID-003','Đánh số chứng từ đồng thời, 20 lượt × 10')
def _(c,ev):
    s=c.srv;
    for i in range(20): r=par([lambda:c.post('/vouchers/save-and-post',V('PT',D+'01-05',[L('111','4118',1000)]))]*10)
    x=q(s,"SELECT voucher_no FROM voucher WHERE voucher_type='PT' ORDER BY 1",code=c.code); n=[int(z[0].split('-')[-1]) for z in x]; a=ev.eq('200 số, không trùng, không hở',list(range(1,201)),sorted(n)); e=[z[0] for z in q(s,'SELECT entry_no FROM ledger_entry ORDER BY 1',code=c.code)]; ev.eq('Số bút toán liên tục',list(range(1,201)),e); ev.eq('verify',(True,[]),verify(c)); return 'OK' if a else 'CONFIRMED'
@case('ACID-004','Hai người sửa cùng một nháp có version, 20 lượt')
def _(c,ev):
    bad=0
    for i in range(20):
        v=c.ok('POST','/vouchers',V('PKT',D+'01-05',[L('112','4118',1000)]))['voucher']; f=lambda n:lambda:c.put(f"/vouchers/{v['id']}",V('PKT',D+'01-05',[L('112','4118',n)],version=v.get('version',1))); r=par([f(2000),f(3000),f(4000)]); bad+=sts(r).count(200)!=1
    ev.note('ví dụ',sts(r)); a=ev.eq('Số lượt có khác 1 người thắng',0,bad); r=c.put(f"/vouchers/{v['id']}",V('PKT',D+'01-05',[L('112','4118',9)])); b=ev.eq('PUT thiếu version bị từ chối',False,r.ok); return 'OK' if a and b else 'CONFIRMED'
@case('ACID-005','Xuất kho đồng thời vượt tồn, 20 lượt × 6')
def _(c,ev):
    wh(c); s=c.srv; bad=0
    for i in range(20):
        it='A%d'%i; item(c,it); recv(c,it,D+'01-05',10,1000); r=par([lambda:iss(c,D+'01-10',4,it)]*6); bad+=onhand(s,it,c.code)!=2 or sts(r).count(200)!=2
    ev.note('ví dụ',sts(r)); a=ev.eq('Số lượt tồn khác 2 hoặc không đúng 2 phiếu',0,bad); return 'OK' if a else 'CONFIRMED'
@case('ACID-006','Cùng Idempotency-Key gửi đồng thời, 20 lượt × 6')
def _(c,ev):
    s=c.srv; bad=0
    for i in range(20): r=par([lambda:c.post('/vouchers/save-and-post',V('PKT',D+'01-05',[L('112','4118',1000)]),key=f'idem-{i}')]*6); bad+=len({x.json['voucher']['id'] for x in r if x.ok})!=1
    n=q(s,'SELECT COUNT(*) FROM voucher',code=c.code)[0][0]; a=ev.eq('Số chứng từ',20,n); ev.eq('Lượt trả hai chứng từ khác nhau',0,bad); return 'OK' if a and not bad else 'CONFIRMED'
@case('ACID-007','Bù trừ công nợ đồng thời vượt số dư, 20 lượt × 4')
def _(c,ev):
    s=c.srv; bad=0
    for i in range(20):
        k,n=f'K{i}',f'N{i}'; obj(c,k); obj(c,n,'supplier'); a=sell(c,no=str(1000+i),date=D+'01-05',partner=k); b=c.post('/trade/purchases',dict(date=D+'01-05',partner=n,lines=[dict(description='x',account='6427',amount=1100000)])); r=par([lambda:c.post('/trade/offset',dict(date=D+'01-31',customer=k,supplier=n,amount=1100000))]*4); bad+=sts(r).count(200)!=1
    ev.note('ví dụ',sts(r)); a=ev.eq('Số lượt có khác 1 lần bù trừ',0,bad); return 'OK' if a else 'CONFIRMED'
@case('ACID-008','Đăng nhập sai đồng thời: bộ đếm khóa tài khoản (I3)')
def _(c,ev):
    user(c,'u1',['XEM']); f=lambda:c.srv.req('POST','/api/v1/auth/login',dict(data=c.code,username='u1',password='sai'))
    r=par([f]*4); n=q(c.srv,"SELECT failed_attempts FROM app_user WHERE username='u1'",code=c.code)[0][0]; ev.note('mã',sts(r)); a=ev.eq('Bộ đếm sau 4 lần sai đồng thời',4,n); return 'OK' if a else 'CONFIRMED'
@case('ACID-A1','Nhập Excel tỷ giá, đối tượng ghi từng dòng (A1)')
def _(c,ev):
    import io,openpyxl
    def xl(rows):
        w=openpyxl.Workbook(); s=w.active
        for r in rows: s.append(r)
        b=io.BytesIO(); w.save(b); return b.getvalue()
    b=xl([['Mã','Tên','Loại','MST'],['A1','Một','customer','0101234567'],['A2','Hai','customer','0101234567'],['A 3 sai','Ba','customer','0101234567'],['A4','Bốn','customer','0101234567']]); n0=len(c.ok('GET','/objects')); r=c.call('POST','/import/objects',raw=b,headers={'Content-Type':'application/octet-stream'}); ev.note('nhập đối tượng',r); n1=len(c.ok('GET','/objects')); ev.note('số đối tượng thêm',n1-n0)
    b=xl([['Tiền','Ngày','Tỷ giá'],['USD','01/01/2026','25000'],['USD','02/01/2026','25100'],['ZZZ','03/01/2026','1']]); r2=c.call('POST','/import/rates',raw=b,headers={'Content-Type':'application/octet-stream'}); ev.note('nhập tỷ giá',r2); m=q(c.srv,'SELECT COUNT(*) FROM exchange_rate',code=c.code)[0][0]; a=ev.eq('Tệp lỗi giữa chừng thì không dòng nào được ghi',(0,0),((n1-n0) if not r.ok else 0,m if not r2.ok else 0)); return 'OK' if a else 'CONFIRMED'
@case('ACID-C3','Idempotency-Key bị bỏ qua ở tạm ứng lương, chứng từ vay, nâng cấp tài sản (C3)')
def _(c,ev):
    e=emp(c)
    for _ in 1,2: r=c.post('/payroll/advances',dict(employee_id=e,date=D+'05-10',amount=5000000,account='111'),key='K1')
    a=ev.eq('141 sau 2 lần gửi cùng khóa',5000000,bal(c.srv,'141',code=c.code)); obj(c,'NH1','supplier'); i=c.ok('POST','/loan-contracts',dict(code='KU1',name='V',lender_code='NH1',amount=1000000000,rate='8',start_date=D+'01-01',maturity_date=D+'12-31'))['id']
    for _ in 1,2: c.post(f'/loan-contracts/{i}/vouchers',dict(kind='draw',date=D+'01-02',cash_account='112',principal=100000000),key='K2')
    ev.eq('3411 sau 2 lần gửi cùng khóa',-100000000,bal(c.srv,'3411',code=c.code)); t=asset(c); c.post(f'/assets/{t}/increase',dict(source_account='112',date=D+'03-15'))
    for _ in 1,2: r=c.post(f'/assets/{t}/upgrade',dict(added_cost=20000000,months=60,source_account='112',date=D+'04-10'),key='K3')
    ev.note('nâng cấp',r); ev.eq('211 sau 2 lần nâng cấp cùng khóa',80000000,bal(c.srv,'211',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('ACID-C4','Khóa kỳ chỉ ở tầng ứng dụng, cơ sở dữ liệu không chặn (C4)')
def _(c,ev):
    s=Server()
    try:
        d=create(s,'cty'); post_v(d,'PKT',D+'01-05',[L('112','4118',1000)]); lock(d,'2026-01'); s.stop(); k=sqlite3.connect(s.root+'/data/cty.vab'); k.execute('PRAGMA foreign_keys=ON'); err=None
        try:
            k.execute("INSERT INTO ledger_entry(id,entry_no,kind,period_id,posting_date,source,source_key,posted_by,posted_at) SELECT randomblob(16),(SELECT MAX(entry_no)+1 FROM ledger_entry),'normal',period_id,posting_date,'thu','x1',posted_by,posted_at FROM ledger_entry LIMIT 1"); k.execute("INSERT INTO ledger_line(entry_id,line_no,account_id,side,amount) SELECT (SELECT id FROM ledger_entry WHERE source_key='x1'),1,account_id,'D',5 FROM ledger_line LIMIT 1"); k.commit()
        except Exception as e: err=str(e)
        k.close(); a=ev.eq('CSDL từ chối bút toán lệch trong kỳ khóa',True,err is not None); s.start(); d=login(s,'admin',PW,'cty'); ev.note('verify phát hiện',str(verify(d))[:400]); return 'OK' if a else 'CONFIRMED'
    finally: s.close()
