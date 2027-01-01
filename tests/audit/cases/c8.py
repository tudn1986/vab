from run import *
import socket,http.client,shutil,stat
D='2026-'; IP=socket.gethostbyname(socket.gethostname());
import subprocess as sp
IP=sp.run(['hostname','-I'],capture_output=True,text=True).stdout.split()[0]
def own(ev,**k): return Server(**k)
def remote(s,ev,m,p,b=None,t=None,ip=IP,**k):
    r=s.req(m,p,b,t,ip=ip,**k); ev.call('[máy khác '+ip+'] '+m,p,b,None,r); return r
@case('E1','Chế độ Docker mở LAN: người chưa đăng nhập tạo dữ liệu rồi tắt máy chủ')
def _(c,ev):
    s=Server(args=['--bind','0.0.0.0','--allow-host',f'{IP}:0']) if False else None
    import random; port=random.randint(20000,40000); s=Server(args=['--bind','0.0.0.0','--port',str(port),'--allow-host',f'{IP}:{port}'])
    try:
        create(s,'cty1'); H=f'{IP}:{port}'
        r=remote(s,ev,'POST','/api/v1/setup/data-files',dict(code='la',company_name='x',books_start_date='2026-01-01',admin_username='a',admin_password=PW),host=H); a=ev.eq('Máy khác, chưa đăng nhập, không tạo được dữ liệu',403,r.status)
        r=remote(s,ev,'POST','/api/v1/auth/login',dict(data='la',username='a',password=PW),host=H); t=r.json.get('token') if r.json else None
        r=remote(s,ev,'PUT','/api/v1/system/backup-config',dict(mode='hours',every_hours=1,daily_time='18:00',tz_offset_min=420,copy_dir=s.root+'/thu-muc-la'),t,host=H); ev.note('đặt thư mục chép trên máy chủ',(r.status,os.path.isdir(s.root+'/thu-muc-la')))
        r=remote(s,ev,'POST','/api/v1/system/shutdown',{},t,host=H); ev.note('shutdown',r); time.sleep(3); ev.eq('Máy chủ (dữ liệu thử) vẫn chạy',None,s.p.poll()); return 'OK' if a else 'CONFIRMED'
    finally: s.close()
@case('E3','Xuất Excel bỏ qua quyền con đã tắt')
def _(c,ev):
    ev.note('vai',c.put('/roles/KTTT',dict(grants=[dict(function='reports',actions=17),dict(function='tax_reports',actions=0),dict(function='cash_books',actions=0)])).status); u=user(c,'u',['KTTT']); u.log=ev; Q=M(D+'01-01',D+'03-31'); ev.eq('Xem bảng kê GTGT bị chặn',403,u.get('/reports/vat/invoices',direction='input',**Q).status); bad=0
    for n,k in(('vat-input',{}),('gtgt01',{}),('s61',{}),('cash-book',{'gl_account':'111'})): bad+=not ev.eq('Xuất '+n+' bị chặn',403,u.get('/reports/export/'+n,**k,**Q).status)
    return 'OK' if not bad else 'CONFIRMED'
@case('E4','Người có quyền Sửa người dùng tự nâng mình thành Kế toán trưởng')
def _(c,ev):
    k=user(c,'ktt1',['KTT']); c.put('/roles/KTTT',dict(grants=[dict(function='users',actions=7),dict(function='reports',actions=1)])); u=user(c,'u1',['KTTT']); u.log=ev; i=u.ok('GET','/auth/me')['user_id']; r=u.put(f'/users/{i}',dict(role_codes=['KTT'],self_posting=True)); a=ev.eq('Tự gán vai Kế toán trưởng bị chặn',403,r.status); g={x['function']:x['actions'] for x in u.ok('GET','/auth/me')['grants']}; ev.note('quyền mới',{z:g.get(z) for z in('period_unlock','payroll')}); kid=k.ok('GET','/auth/me')['user_id']; r=u.post(f'/users/{kid}/reset-password',{}); ev.eq('Đặt lại mật khẩu của Kế toán trưởng bị chặn',403,r.status); return 'OK' if a else 'CONFIRMED'
@case('E5','Đổi chi nhánh phiếu chi khi không có quyền phiếu chi')
def _(c,ev):
    c.post('/branches',dict(code='CN1',name='CN 1')); c.put('/roles/KTTH',dict(grants=[dict(function='general_journal',actions=7)])); a_=user(c,'tt',['KTTT']); a_.log=ev; x=user(c,'x',['KTTH']); x.log=ev; v=a_.ok('POST','/vouchers',V('PC',D+'01-05',[L('6427','111',100000)]))['voucher']['id']; ev.eq('Đối chứng: X sửa phiếu chi bị chặn',403,x.put(f'/vouchers/{v}',V('PC',D+'01-05',[L('6427','111',1)])).status); r=x.put(f'/vouchers/{v}/branch',{'branch':'CN1'}); a=ev.eq('X đổi chi nhánh phiếu chi bị chặn',403,r.status); ev.eq('Người lập phiếu chi đổi được chi nhánh phiếu của mình',200,a_.put(f'/vouchers/{v}/branch',{'branch':'CN1'}).status); return 'OK' if a else 'CONFIRMED'
@case('E6','Bản phục hồi thành dữ liệu mới vẫn mang mã cũ: mở lại sao lưu thì mời thay dữ liệu gốc')
def _(c,ev):
    s=Server()
    try:
        c=create(s,'cty'); c.log=ev; post_v(c,'PKT',D+'01-05',[L('112','4118',100)]); c.ok('POST','/system/backup'); f=c.ok('GET','/system/backups'); f=(f if isinstance(f,list) else f['files'])[0]; fn=f.get('file') or f.get('name'); ev.note('phục hồi mới',c.post('/system/backups/restore-copy',dict(file=fn,new_code='cty2',new_name='Bản thử')).status); d=login(s,'admin',PW,'cty2'); d.log=ev; d.ok('POST','/system/backup'); b=sorted(x for x in os.listdir(s.root+'/backups') if x.startswith('cty2-')); raw=open(f'{s.root}/backups/{b[-1]}','rb').read(); r=s.req('POST','/api/v1/setup/restore?name='+b[-1],raw=raw,headers={'Content-Type':'application/octet-stream'}); ev.note('tải lên',r); a=ev.eq('Mã dữ liệu nhận ra từ tệp sao lưu cty2','cty2',(r.json or {}).get('code')); return 'OK' if a else 'CONFIRMED'
    finally: s.close()
@case('E7','Mã phiên cũ dùng được trên bản phục hồi, kể cả người đã ngừng')
def _(c,ev):
    s=Server()
    try:
        c=create(s,'cty'); u=user(c,'u1',['KTTT']); c.ok('POST','/system/backup'); i=u.ok('GET','/auth/me')['user_id']; c.ok('PUT',f'/users/{i}',{'active':False}); ev.eq('Mã phiên u1 hết hiệu lực ở dữ liệu gốc',401,u.get('/auth/me').status); f=c.ok('GET','/system/backups'); f=(f if isinstance(f,list) else f['files'])[0]; c.ok('POST','/system/backups/restore-copy',dict(file=f.get('file') or f.get('name'),new_code='cty2',new_name='x')); r=s.req('GET','/api/v1/auth/me',token='cty2~'+u.t.split('~',1)[1]); ev.note('r',r.status); a=ev.eq('Mã phiên cũ trên bản phục hồi',401,r.status); return 'OK' if a else 'CONFIRMED'
    finally: s.close()
@case('E8','GET /% không đăng nhập làm sập cổng giao diện 8082')
def _(c,ev):
    p=28082+os.getpid()%1000; n=sp.Popen(['node',REPO+'/web/server/serve.mjs'],env={**os.environ,'PORT':str(p),'DIST':REPO+'/apps/vab-server/ui-web','VAB_UPSTREAM':f'127.0.0.1:{c.srv.port}'},stdout=sp.PIPE,stderr=sp.STDOUT); time.sleep(1.5); h=http.client.HTTPConnection('127.0.0.1',p); h.request('GET','/'); ev.note('GET /',h.getresponse().status); k=socket.create_connection(('127.0.0.1',p)); k.sendall(b'GET /% HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n'); time.sleep(1.5); a=ev.eq('Tiến trình giao diện còn chạy',None,n.poll());
    if n.poll() is None: n.kill()
    ev.note('lỗi',n.stdout.read().decode()[-500:]); return 'OK' if a else 'CONFIRMED'
@case('E9','Có proxy trên cùng máy: máy khác xem được sao lưu, đổi cấu hình LAN')
def _(c,ev):
    s=Server(); p=29082+os.getpid()%1000; n=None
    try:
        a_=create(s,'cty'); a_.ok('POST','/system/backup'); n=sp.Popen(['node',REPO+'/web/server/serve.mjs'],env={**os.environ,'PORT':str(p),'DIST':REPO+'/apps/vab-server/ui-web','VAB_UPSTREAM':f'127.0.0.1:{s.port}'},stdout=sp.DEVNULL,stderr=sp.DEVNULL); time.sleep(1.5)
        def f(m,path,b=None):
            h=http.client.HTTPConnection(IP,p); h.request(m,path,json.dumps(b) if b is not None else None,{'Content-Type':'application/json'}); r=h.getresponse(); x=Resp(r.status,r.read(),{}); ev.call('[máy khác qua 8082] '+m,path,b,None,x); return x
        r=f('GET','/api/v1/setup/backups'); a=ev.eq('Danh sách sao lưu bị chặn với máy khác',403,r.status); r=f('PUT','/api/v1/start/lan',dict(enabled=True,port=9999,https=False)); ev.eq('Đổi cấu hình chia sẻ LAN bị chặn',403,r.status); r=f('POST','/api/v1/start/probe',dict(address='http://127.0.0.1:1')); ev.eq('Nhờ máy chủ dò địa chỉ bị chặn',403,r.status); return 'OK' if a else 'CONFIRMED'
    finally:
        if n: n.kill()
        s.close()
@case('E10','Lỗi 500 không để lại nguyên nhân trong nhật ký')
def _(c,ev):
    s=Server()
    try:
        c=create(s,'cty'); c.log=ev; shutil.rmtree(s.root+'/backups',ignore_errors=True); open(s.root+'/backups','w').write('x'); r=c.post('/system/backup'); ev.note('r',r); time.sleep(.5); t=''.join(open(os.path.join(s.root,'logs',f),errors='replace').read() for f in os.listdir(s.root+'/logs')) if os.path.isdir(s.root+'/logs') else ''; t+=open(s.root+'/stdout.log').read(); ev.note('nhật ký',t[-900:]); a=ev.eq('Nhật ký có nêu đường dẫn API hoặc nguyên nhân',True,'system/backup' in t or 'backups' in t[-1500:].replace('--','')); return 'OK' if a or r.status!=500 else 'CONFIRMED'
    finally: s.close()
@case('E11','Tệp Excel nhỏ với ô XFD1048576 làm sập máy chủ')
def _(c,ev):
    import openpyxl,io; s=Server(wrap=['prlimit','--as=8000000000'])
    try:
        c=create(s,'cty'); u=user(c,'xem',['XEM']); w=openpyxl.Workbook(); w.active['A1']='x'; w.active['XFD1048576']='y'; b=io.BytesIO(); w.save(b); ev.note('cỡ tệp',len(b.getvalue()))
        try: r=u.call('POST','/import/vouchers',raw=b.getvalue(),headers={'Content-Type':'application/octet-stream'}); ev.note('r',r)
        except Exception as e: ev.note('kết nối',repr(e))
        time.sleep(1); a=ev.eq('Máy chủ còn chạy sau khi vai Chỉ xem gửi tệp',None,s.p.poll()); ev.note('log',open(s.root+'/stdout.log').read()[-300:]); return 'OK' if a else 'CONFIRMED'
    finally: s.close()
@case('E12','Khóa chứng chỉ gốc đọc được bởi mọi tài khoản trên máy')
def _(c,ev):
    s=Server(args=['--lan'])
    try:
        f=s.root+'/tls/vab-ca.key'; time.sleep(1); m=oct(stat.S_IMODE(os.stat(f).st_mode)); a=ev.eq('Quyền tệp vab-ca.key','0o600',m); t=sp.run(['openssl','x509','-in',s.root+'/tls/vab-ca.crt','-noout','-text'],capture_output=True,text=True).stdout; ev.eq('Chứng chỉ gốc có giới hạn tên',True,'Name Constraints' in t); return 'OK' if a else 'CONFIRMED'
    finally: s.close()
@case('E13','HTTPS hỏng thì lặng lẽ mở HTTP cho cả mạng')
def _(c,ev):
    s=Server(args=['--lan'])
    try:
        time.sleep(1); lp=open(s.root+'/.vab.lock').read(); ev.note('lock',lp); s.kill(); open(s.root+'/tls/vab-ca.key','w').write('x'); s.start(); time.sleep(1); t=open(s.root+'/stdout.log').read(); ev.note('stdout',t[-900:]); import re as R; port=None
        for m in R.findall(r'http://[0-9.]+:(\d+)',t[-1500:]): port=int(m)
        r=None
        for p in {port,8686}-{None}:
            try: h=http.client.HTTPConnection(IP,p,timeout=5); h.request('GET','/api/v1/health',headers={'Host':f'{IP}:{p}'}); z=h.getresponse(); r=(p,z.status,z.read()[:80]); break
            except Exception as e: ev.note('thử '+str(p),repr(e))
        ev.note('HTTP từ mạng',r); a=ev.eq('Không phục vụ HTTP cho máy khác',True,not(r and r[1]==200)); return 'OK' if a else 'CONFIRMED'
    finally: s.close()
@case('E14','Nhật ký không ghi quyền đã đổi, mở lại người dùng, đăng nhập sai')
def _(c,ev):
    u=user(c,'u1',['KTTT']); i=u.ok('GET','/auth/me')['user_id']; c.put('/roles/KTTT',dict(grants=[dict(function='payroll',actions=735)])); c.put(f'/users/{i}',{'active':False}); c.put(f'/users/{i}',{'active':True})
    for _ in range(3): c.srv.req('POST','/api/v1/auth/login',dict(data=c.code,username='u1',password='sai'))
    x=q(c.srv,'SELECT * FROM audit_event ORDER BY rowid DESC LIMIT 8',code=c.code); t=str(x); ev.note('nhật ký',t[:1500]); a=ev.eq('Nhật ký nêu quyền đã đổi',True,'payroll' in t); ev.eq('Có ghi đăng nhập sai',True,'login' in t and 'fail' in t); return 'OK' if a else 'CONFIRMED'
@case('E15','Khóa tài khoản người khác bằng 5 lần nhập sai, dò được tên đăng nhập')
def _(c,ev):
    f=lambda n,p='x':c.srv.req('POST','/api/v1/auth/login',dict(data=c.code,username=n,password=p))
    for _ in range(5): r=f('admin')
    r=f('admin',PW); ev.note('đúng mật khẩu',r); a=ev.eq('Đúng mật khẩu vẫn vào được sau 5 lần người khác nhập sai',200,r.status)
    for _ in range(6): r2=f('khongco')
    ev.note('tên không có',r2); ev.eq('Câu trả lời không lộ tên đăng nhập có thật',r.code,r2.code); return 'OK' if a else 'CONFIRMED'
@case('E16','Trang web lạ gửi được yêu cầu phục hồi dữ liệu')
def _(c,ev):
    s=Server()
    try:
        a_=create(s,'cty'); a_.ok('POST','/system/backup'); f=[x for x in os.listdir(s.root+'/backups') if x.endswith('.vab')][0]; raw=open(f'{s.root}/backups/{f}','rb').read(); t=Server()
        try: r=t.req('POST','/api/v1/setup/restore?name='+f,raw=raw,headers={'Origin':'http://evil.example','Content-Type':'text/plain'}); ev.note('r',r); a=ev.eq('Origin lạ bị chặn',403,r.status); ev.note('data-files',t.req('GET','/api/v1/data-files')); return 'OK' if a else 'CONFIRMED'
        finally: t.close()
    finally: s.close()
@case('E17','Mật khẩu yếu, đổi lại đúng mật khẩu tạm')
def _(c,ev):
    r=c.post('/users',dict(username='kt2',password='12345678',role_codes=['KTT'])); a=ev.eq('Mật khẩu 12345678 bị từ chối',False,r.ok); i=r.json.get('id') or r.json.get('user_id');
    if not i: i=c.ok('POST','/users',dict(username='kt2',password=PW,role_codes=['KTT']))['id']
    r=c.post(f'/users/{i}/reset-password',{}); p=[v for v in r.json.values() if isinstance(v,str)][-1]; p=r.json.get('password') or r.json.get('temp_password') or p; u=vabx.login(c.srv,'kt2',p,c.code); r=u.call('POST','/auth/change-password',dict(old_password=p,new_password=p)); ev.note('đổi',r); ev.eq('Đổi lại đúng mật khẩu tạm bị từ chối',False,r.ok); return 'OK' if a else 'CONFIRMED'
