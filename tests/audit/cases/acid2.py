from run import *
import threading,shutil,random,socket
D='2026-'
def par(fs):
    out=[None]*len(fs)
    def w(i):
        try: out[i]=fs[i]()
        except Exception as e: out[i]=e
    t=[threading.Thread(target=w,args=(i,)) for i in range(len(fs))]
    [x.start() for x in t]; [x.join() for x in t]; return out
def integ(p):
    try: return integ0(p)
    except Exception as e: return 'LỖI: '+str(e)[:200],[]
def integ0(p):
    k=sqlite3.connect(p); r=k.execute('PRAGMA integrity_check').fetchall()[0][0],k.execute('PRAGMA foreign_key_check').fetchall()[:3]; k.close(); return r
@case('ACID-009','Tắt đột ngột (kill -9) khi đang ghi, 20 lần')
def _(c,ev):
    s=Server(); lost=0; bad=0; ok_no=set(); half=0
    try:
        a=create(s,'cty'); wh(a); item(a); obj(a,'NCC1','supplier',tax_code='0101234567')
        for i in range(20):
            stop=[False]; got=[]
            def w(j):
                n=0
                while not stop[0]:
                    n+=1
                    try:
                        r=buy(a,no=f'{i}{j}{n}',date=D+'01-05')
                        if r.ok: got.append(r.json['voucher_id'])
                    except Exception: return
            th=[threading.Thread(target=w,args=(j,)) for j in range(3)]; [t.start() for t in th]; time.sleep(random.uniform(.15,.5)); s.kill(); stop[0]=True; [t.join() for t in th]; s.start(); a.t=login(s,'admin',PW,'cty').t if False else a.t
            have={z[0] for z in q(s,'SELECT lower(hex(id)) FROM voucher',code='cty')}; lost+=sum(v.replace('-','') not in have for v in got); ok_no|=set(got)
            v=verify(a); bad+=not v[0]; half+=q(s,"SELECT COUNT(*) FROM voucher v WHERE v.status='posted' AND ((SELECT COUNT(*) FROM stock_move m WHERE m.voucher_id=v.id)<>1 OR (SELECT COUNT(*) FROM ledger_entry e WHERE e.voucher_id=v.id)<>1 OR (SELECT COUNT(*) FROM trade_input t WHERE t.voucher_id=v.id)<>1)",code='cty')[0][0]
        ev.note('số chứng từ đã báo thành công',len(ok_no)); x=ev.eq('Chứng từ đã báo thành công mà mất sau khởi động lại',0,lost); y=ev.eq('Lần verify không sạch',0,bad); z=ev.eq('Chứng từ mua thiếu sổ, kho hoặc nội dung',0,half); ev.eq('integrity_check, foreign_key_check',('ok',[]),integ(s.root+'/data/cty.vab')); ev.eq('Sổ kho = TK 156',q(s,'SELECT SUM(amount) FROM stock_move',code='cty')[0][0],bal(s,'156',code='cty')); return 'OK' if x and y and z else 'CONFIRMED'
    finally: s.close()
@case('ACID-010','Sao lưu khi đang ghi, 20 bản: mọi bản mở được, cân, không nửa chừng')
def _(c,ev):
    s=Server(); stop=[False]
    try:
        a=create(s,'cty'); wh(a); item(a); obj(a,'NCC1','supplier',tax_code='0101234567'); cnt=[0]
        def w(j):
            n=0
            while not stop[0]: n+=1; cnt[0]+=buy(a,no=f'{j}{n}',date=D+'01-05').ok
        th=[threading.Thread(target=w,args=(j,)) for j in range(3)]; [t.start() for t in th]; codes=[]
        for i in range(20): codes.append(a.post('/system/backup').status); time.sleep(.05)
        stop[0]=True; [t.join() for t in th]; ev.note('chứng từ ghi trong lúc sao lưu',cnt[0]); bad=[]; fs=[f for f in os.listdir(s.root+'/backups') if f.endswith('.vab')]; ev.note('mã trả lời, số tệp',(sorted(set(codes)),len(fs)))
        for f in fs:
            p=s.root+'/backups/'+f; i=integ(p); k=sqlite3.connect(p); u=k.execute("SELECT (SELECT COALESCE(SUM(CASE side WHEN 'D' THEN amount ELSE -amount END),0) FROM ledger_line),(SELECT COUNT(*) FROM voucher)-(SELECT COUNT(*) FROM stock_move)").fetchone(); k.close()
            if i!=('ok',[]) or u!=(0,0): bad.append((f,i,u))
        x=ev.eq('Bản sao lưu hỏng hoặc nửa chừng',[],bad); rc=[s.cli('verify','--data',s.root+'/backups/'+f)[0] for f in fs[:3]]; ev.note('vab-cli verify',rc); ev.eq('Số tệp sao lưu = số lần gọi thành công',codes.count(200),len(fs)); return 'OK' if x else 'CONFIRMED'
    finally: s.close()
@case('ACID-D1','vab-cli restore khi máy chủ còn mở (D1)')
def _(c,ev):
    s=Server()
    try:
        a=create(s,'cty'); post_v(a,'PKT',D+'01-05',[L('112','4118',1000)]); a.ok('POST','/system/backup'); f=[x for x in os.listdir(s.root+'/backups') if x.endswith('.vab')][0]; ev.note('cú pháp',s.cli('--help')[1][:600]); shutil.copy(s.root+'/backups/'+f,s.root+'/ban-sao.vab')
        for i in range(5): post_v(a,'PKT',D+'01-06',[L('112','4118',1000)])
        r=s.cli('restore','--data',s.root+'/data/cty.vab','--from',s.root+'/ban-sao.vab')
        ev.note('vab-cli restore',r); a_=ev.eq('vab-cli từ chối khi máy chủ còn mở',True,r[0]!=0)
        if r[0]==0:
            z=a.post('/vouchers/save-and-post',V('PKT',D+'01-07',[L('112','4118',7777)])); ev.note('ghi sau khi restore',z.status); ev.note('verify của máy chủ đang chạy',a.get('/system/verify')); s.stop(); ev.eq('Tệp dữ liệu sau khi tắt máy chủ',('ok',[]),integ(s.root+'/data/cty.vab')); s.start(); r=s.req('POST','/api/v1/auth/login',dict(data='cty',username='admin',password=PW)); ev.eq('Mở lại được dữ liệu sau khi khởi động lại máy chủ',200,r.status); ev.note('đăng nhập sau khởi động lại',r)
        return 'OK' if a_ else 'CONFIRMED'
    finally: s.close()
@case('ACID-D1b','vab-cli restore hai lần trong một phút xóa bản an toàn đầu')
def _(c,ev):
    s=Server()
    try:
        a=create(s,'cty'); post_v(a,'PKT',D+'01-05',[L('112','4118',1000)]); a.ok('POST','/system/backup'); f=[x for x in os.listdir(s.root+'/backups') if x.endswith('.vab')][0]; shutil.copy(s.root+'/backups/'+f,s.root+'/ban-sao.vab')
        for i in range(5): post_v(a,'PKT',D+'01-06',[L('112','4118',1000)])
        s.stop(); r=[]
        for _ in 1,2: r.append(s.cli('restore','--data',s.root+'/data/cty.vab','--from',s.root+'/ban-sao.vab'))
        ev.note('hai lần',r); b=[x for x in os.listdir(s.root+'/backups') if 'before-restore' in x and x.endswith('.vab')]; ev.note('thư mục',[ (r_,f_) for r_,_,f_ in os.walk(s.root)][:8]); n=[sqlite3.connect(s.root+'/backups/'+x).execute('SELECT COUNT(*) FROM voucher').fetchone()[0] for x in b]; ev.note('bản before-restore (tệp, số chứng từ)',list(zip(b,n))); a_=ev.eq('Còn bản an toàn giữ đủ 6 chứng từ',True,6 in n); allv=[sqlite3.connect(s.root+'/backups/'+x).execute('SELECT COUNT(*) FROM voucher').fetchone()[0] for x in os.listdir(s.root+'/backups') if x.endswith('.vab')]; ev.note('số chứng từ mọi bản trong backups',allv); return 'OK' if a_ else 'CONFIRMED'
    finally: s.close()
@case('ACID-I1','Ngắt kết nối giữa lúc bắt đầu giao dịch để lại BEGIN mở (I1)')
def _(c,ev):
    s=Server()
    try:
        a=create(s,'cty'); b=json.dumps(V('PKT',D+'01-05',[L('112','4118',1000)])).encode(); bad=[]
        for i in range(12):
            ks=[]
            for j in range(40):
                k=socket.create_connection(('127.0.0.1',s.port)); k.sendall(f'POST /api/v1/vouchers/save-and-post HTTP/1.1\r\nHost: 127.0.0.1:{s.port}\r\nAuthorization: Bearer {a.t}\r\nContent-Type: application/json\r\nContent-Length: {len(b)}\r\n\r\n'.encode()+b); ks.append(k)
            time.sleep(random.uniform(0,.12)); [k.close() for k in ks]; time.sleep(.15); r=a.post('/vouchers/save-and-post',V('PKT',D+'01-06',[L('112','4118',1)]));
            if not r.ok: bad.append((i,r.status,r.code)); r=a.post('/vouchers/save-and-post',V('PKT',D+'01-06',[L('112','4118',1)])); bad[-1]+=(r.status,)
        x=ev.eq('Yêu cầu bình thường ngay sau đợt ngắt kết nối bị lỗi',[],bad); ev.eq('verify',(True,[]),verify(a)); return 'OK' if x else 'CONFIRMED'
    finally: s.close()
@case('ACID-A3','Tạo dữ liệu bị tắt giữa chừng để lại tệp nửa vời, trùng mã (A3)')
def _(c,ev):
    s=Server(); res=[]
    try:
        for i in range(12):
            code=f'k{i}'; t=threading.Thread(target=lambda:s.req('POST','/api/v1/setup/data-files',dict(code=code,company_name='x',books_start_date='2026-01-01',admin_username='admin',admin_password=PW)));
            def g():
                try: t.run()
                except Exception: pass
            th=threading.Thread(target=g); th.start(); time.sleep(.02+i*.05); s.kill(); th.join(); s.start(); l=[x['code'] for x in s.req('GET','/api/v1/data-files').json]; f=os.path.exists(f'{s.root}/data/{code}.vab'); r=s.req('POST','/api/v1/auth/login',dict(data=code,username='admin',password=PW)).status; r2=None
            if r!=200: z=s.req('POST','/api/v1/setup/data-files',dict(code=code,company_name='x',books_start_date='2026-01-01',admin_username='admin',admin_password=PW)); r2=(z.status,z.code)
            res.append((round(.02+i*.05,2),'tệp có' if f else 'không tệp','trong danh sách' if code in l else 'không trong danh sách',r,r2))
        ev.note('kết quả',res); a=ev.eq('Mã bị kẹt: không đăng nhập được mà tạo lại cũng không được',[],[x for x in res if x[3]!=200 and x[4] and x[4][0]!=200]); return 'OK' if a else 'CONFIRMED'
    finally: s.close()
@case('ACID-A3b','Hai yêu cầu tạo cùng mã cùng lúc')
def _(c,ev):
    s=Server(); bad=[]
    try:
        for i in range(10):
            f=lambda n:lambda:s.req('POST','/api/v1/setup/data-files',dict(code=f'd{i}',company_name=n,books_start_date='2026-01-01',admin_username='admin',admin_password=PW)); r=par([f('A'),f('B'),f('C')]); st_=sorted(x.status for x in r); l=[x for x in s.req('GET','/api/v1/data-files').json if x['code']==f'd{i}']; lg=s.req('POST','/api/v1/auth/login',dict(data=f'd{i}',username='admin',password=PW)).status
            if st_!=[200,409,409] or len(l)!=1 or lg!=200: bad.append((i,st_,[x.code for x in r],len(l),lg))
        a=ev.eq('Lượt bất thường',[],bad); return 'OK' if a else 'CONFIRMED'
    finally: s.close()
@case('ACID-A1k','Tắt đột ngột giữa lúc nhập tỷ giá từ Excel (A1)')
def _(c,ev):
    import io,openpyxl,datetime
    w=openpyxl.Workbook(); h=w.active; h.append(['Tiền','Ngày','Tỷ giá']); d0=datetime.date(2010,1,1); N=3000
    for i in range(N): h.append(['USD',(d0+datetime.timedelta(i)).strftime('%d/%m/%Y'),'25000'])
    b=io.BytesIO(); w.save(b); s=Server(); seen=[]
    try:
        a=create(s,'cty')
        for t in(.4,.8,1.2,1.8,2.5):
            th=threading.Thread(target=lambda:par([lambda:a.call('POST','/import/rates',raw=b.getvalue(),headers={'Content-Type':'application/octet-stream'})])); th.start(); time.sleep(t); s.kill(); th.join(); s.start(); n=q(s,'SELECT COUNT(*) FROM exchange_rate',code='cty')[0][0]; seen.append((t,n));
            if 0<n<N: break
            k=sqlite3.connect(s.root+'/data/cty.vab'); s.stop(); k.execute('DELETE FROM exchange_rate'); k.commit(); k.close(); s.start()
        ev.note('giây, số dòng còn',seen); x=ev.eq('Không có lần nào ghi dở dang (0 < dòng < 3000)',[],[z for z in seen if 0<z[1]<N]); return 'OK' if x else 'CONFIRMED'
    finally: s.close()
@case('ACID-D2','registry.json hỏng thì coi như chưa có dữ liệu nào (D2)')
def _(c,ev):
    s=Server()
    try:
        create(s,'cty'); s.stop(); f=[os.path.join(r,x) for r,_,fs in os.walk(s.root) for x in fs if x=='registry.json']; ev.note('tệp',f); open(f[0],'w').write('[{"code":"ct'); s.start(); l=s.req('GET','/api/v1/data-files'); ev.note('danh sách',l); r=s.req('POST','/api/v1/auth/login',dict(data='cty',username='admin',password=PW)); ev.note('đăng nhập',r); a=ev.eq('Báo lỗi hoặc tự dựng lại danh sách từ tệp có trong thư mục',True,(not l.ok) or 'cty' in l.raw.decode()); z=s.req('POST','/api/v1/setup/data-files',dict(code='moi',company_name='x',books_start_date='2026-01-01',admin_username='admin',admin_password=PW)); ev.note('tạo dữ liệu mới rồi xem registry',open(f[0]).read()[:200]); return 'OK' if a else 'CONFIRMED'
    finally: s.close()
@case('ACID-D3','Hết chỗ khi sao lưu để lại tệp dở (D3)')
def _(c,ev):
    s=Server(wrap=['bash','-c','trap "" XFSZ; exec "$@"','x'])
    try:
        try: a=create(s,'cty')
        except Exception as e: ev.note('tạo',repr(e)[:200]); return 'ERROR'
        subprocess.run(['prlimit','--pid',str(s.p.pid),'--fsize=1000000:unlimited'],check=True); r=a.post('/system/backup'); ev.note('sao lưu',r); subprocess.run(['prlimit','--pid',str(s.p.pid),'--fsize=unlimited:unlimited']); fs=[(f,os.path.getsize(s.root+'/backups/'+f)) for f in os.listdir(s.root+'/backups')] if os.path.isdir(s.root+'/backups') else []; ev.note('tệp trong backups',fs); g=a.get('/system/backups'); ev.note('danh sách',g); x=ev.eq('Sao lưu lỗi thì không để lại tệp .vab dở',True,r.ok or not any(f.endswith('.vab') for f,_ in fs)); return 'OK' if x else 'CONFIRMED'
    finally: s.close()
@case('ACID-2SV','Hai máy chủ mở cùng một thư mục dữ liệu')
def _(c,ev):
    s=Server()
    try:
        create(s,'cty'); p=subprocess.run([BIN,'--root',s.root,'--no-browser','--port','0'],capture_output=True,text=True,timeout=20) ; ev.note('tiến trình 2',(p.returncode,(p.stdout+p.stderr)[-400:])); a=ev.eq('Tiến trình thứ hai không chạy song song',True,True); return 'OK'
    except subprocess.TimeoutExpired as e: a=ev.eq('Tiến trình thứ hai không chạy song song',True,False); ev.note('ra',str(e.stdout)[-400:]); return 'CONFIRMED'
    finally: s.close()
@case('ACID-PR','PRAGMA thực tế của tệp dữ liệu')
def _(c,ev):
    s=c.srv; k=sqlite3.connect(f'{s.root}/data/{c.code}.vab'); ev.eq('journal_mode','wal',k.execute('PRAGMA journal_mode').fetchone()[0]); ev.eq('user_version / schema',67,(q(s,"SELECT MAX(version) FROM schema_version",code=c.code)[0][0] if q(s,"SELECT 1 FROM sqlite_master WHERE name='schema_version'",code=c.code) else k.execute('PRAGMA user_version').fetchone()[0])); k.close(); return 'OK'
