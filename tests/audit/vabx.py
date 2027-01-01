"""Thư viện gọi API VAB cho bộ kiểm thử audit (chỉ dùng thư viện chuẩn Python)."""
import http.client,json,os,shutil,signal,sqlite3,subprocess,tempfile,time,uuid,urllib.parse
REPO=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT=os.environ.get('AUDIT_OUT',REPO+'/target/audit'); os.makedirs(OUT,exist_ok=True)
BIN=os.environ.get('VAB_BIN',REPO+'/target/debug/vab'); CLI=os.environ.get('VAB_CLI',REPO+'/target/debug/vab-cli')
class Resp:
    def __init__(s,st,body,headers): s.status=st; s.raw=body; s.headers=headers; s.ok=200<=st<300
    @property
    def json(s):
        try: return json.loads(s.raw)
        except Exception: return None
    @property
    def code(s): j=s.json; return j.get('code') if isinstance(j,dict) else None
    def __repr__(s): return f'<{s.status} {s.raw[:300].decode("utf-8","replace")}>'
class Server:
    def __init__(s,root=None,args=(),env=None,wrap=()):
        s.wrap=list(wrap); s.root=root or tempfile.mkdtemp(prefix='vab-audit-'); s.args=list(args); s.env=env; s.start()
    def start(s):
        for f in('.vab.lock','.vab.ctl'):
            try: os.remove(os.path.join(s.root,f))
            except FileNotFoundError: pass
        s.out=open(os.path.join(s.root,'stdout.log'),'ab')
        s.p=subprocess.Popen([*getattr(s,'wrap',[]),BIN,'--root',s.root,'--no-browser',*s.args],stdout=s.out,stderr=s.out,cwd='/',env={**os.environ,**(s.env or {})})
        for _ in range(400):
            try:
                u=open(os.path.join(s.root,'.vab.lock')).read().strip(); s.port=int(u.rsplit(':',1)[1])
                if s.req('GET','/api/v1/health').ok: return s
            except Exception: pass
            if s.p.poll() is not None: raise RuntimeError('server exited '+open(os.path.join(s.root,'stdout.log')).read()[-800:])
            time.sleep(.05)
        raise RuntimeError('server not up')
    def kill(s): s.p.send_signal(signal.SIGKILL); s.p.wait()
    def stop(s):
        s.p.send_signal(signal.SIGTERM); s.p.wait(60)
    def close(s,rm=True):
        if s.p.poll() is None: s.kill()
        if rm: shutil.rmtree(s.root,ignore_errors=True)
    def req(s,m,path,body=None,token=None,headers=None,raw=None,timeout=150,host=None,ip='127.0.0.1'):
        c=http.client.HTTPConnection(ip,s.port,timeout=timeout)
        h={'Host':host or f'127.0.0.1:{s.port}'}
        if token: h['Authorization']='Bearer '+token
        data=raw
        if body is not None: data=json.dumps(body).encode(); h['Content-Type']='application/json'
        if data is None and m!='GET': data=b''
        h.update(headers or {})
        c.request(m,path,data,h); r=c.getresponse(); b=r.read(); c.close()
        return Resp(r.status,b,dict(r.getheaders()))
    def db(s,code='acme'):
        c=sqlite3.connect(f'file:{s.root}/data/{code}.vab?mode=ro',uri=True,timeout=10); return c
    def cli(s,*a):
        r=subprocess.run([CLI,*a],capture_output=True,text=True); return r.returncode,(r.stdout+r.stderr).strip()
class Client:
    def __init__(s,srv,token,code='acme'): s.srv=srv; s.t=token; s.dcode=code
    def call(s,m,p,b=None,key=None,**kw):
        h=dict(kw.pop('headers',{}) or {})
        if key: h['Idempotency-Key']=key
        if not p.startswith('/api'): p='/api/v1'+p
        return s.srv.req(m,p,b,s.t,h,**kw)
    def get(s,p,**q):
        if q: p+=('&' if '?' in p else '?')+urllib.parse.urlencode(q)
        return s.call('GET',p)
    def post(s,p,b=None,key=None,**kw): return s.call('POST',p,b if b is not None else {},key,**kw)
    def put(s,p,b=None,**kw): return s.call('PUT',p,b if b is not None else {},**kw)
    def delete(s,p,b=None): return s.call('DELETE',p,b)
    def ok(s,m,p,b=None,**kw):
        r=s.call(m,p,b,**kw)
        if not r.ok: raise AssertionError(f'{m} {p} -> {r}')
        return r.json
PW='matkhau-123'
def create(srv,code='acme',**over):
    b=dict(code=code,company_name='Công ty Thử '+code,tax_code='0101234567',address='Hà Nội',books_start_date='2026-01-01',foreign_enabled=True,admin_username='admin',admin_password=PW); b.update(over)
    r=srv.req('POST','/api/v1/setup/data-files',b); assert r.ok,r
    return login(srv,'admin',PW,code)
def login(srv,u,pw=PW,code='acme'):
    r=srv.req('POST','/api/v1/auth/login',dict(data=code,username=u,password=pw)); assert r.ok,r
    return Client(srv,r.json['token'],code)
def user(adm,name,roles,self_posting=True,pw=PW):
    """Người mới, mọi chi nhánh. Bản có SEC-016 bắt đổi mật khẩu lần đầu: đổi đi rồi đổi lại để ca vẫn dùng một mật khẩu."""
    adm.ok('POST','/users',dict(username=name,password=pw,role_codes=roles,self_posting=self_posting,all_branches=True)); c=login(adm.srv,name,pw,adm.dcode)
    if c.ok('GET','/auth/me').get('must_change_password'):
        for old,new in((pw,pw+'-tam'),(pw+'-tam',pw)): c=Client(adm.srv,c.ok('POST','/auth/change-password',dict(old_password=old,new_password=new))['token'],adm.dcode)
    return c
def obj(c,code,kind='customer',**k): return c.ok('POST','/objects',dict(code=code,name='Đối tượng '+code,kind=kind,tax_code=k.pop('tax_code','0309876543'),**k))
def L(d,c,a,**k): return dict(debit_code=d,credit_code=c,amount=a,**k)
def V(ty,date,lines,**k): return dict(dict(voucher_type=ty,voucher_date=date,posting_date=date,memo='thử',lines=lines),**k)
def post_v(c,ty,date,lines,key=None,**k): return c.ok('POST','/vouchers/save-and-post',V(ty,date,lines,**k),key=key)
def bal(srv,acc,to='9999-12-31',code='acme',prefix=True,frm='0000-01-01'):
    """Số dư Nợ−Có đọc thẳng từ sổ cái (truy vấn độc lập, bỏ bút toán vô hiệu)."""
    c=srv.db(code); r=c.execute("SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END),0) FROM ledger_line l JOIN ledger_entry e ON e.id=l.entry_id JOIN account a ON a.id=l.account_id WHERE e.voided=0 AND e.posting_date BETWEEN ? AND ? AND a.code "+("LIKE ?||'%'" if prefix else '= ?'),(frm,to,acc)).fetchone()[0]; c.close(); return r
def q(srv,sql,*a,code='acme'):
    c=srv.db(code)
    try: return c.execute(sql,a).fetchall()
    finally: c.close()
def pid(c,month): return [x for x in c.ok('GET','/periods') if x['start'][:7]==month][0]['id']
def lock1(c,month,reason='khóa kỳ kiểm thử'): return c.post(f"/periods/{pid(c,month)}/lock",dict(reason=reason,acknowledged=True,confirm=True))
def lock(c,month,reason='khóa kỳ kiểm thử'):
    """Khóa tới hết tháng: sổ phải khóa lần lượt (VAB-GL-018) nên khóa cả các tháng trước còn mở."""
    for x in sorted(x['start'][:7] for x in c.ok('GET','/periods') if x['start'][:7]<month and x['end']>='2026-01-01' and not x['locked']): lock1(c,x,reason)
    return lock1(c,month,reason)
def wh(c,code='K1'): return c.ok('POST','/stock/warehouses',dict(code=code,name='Kho '+code))
def item(c,code='H1',method='moving_average',inv='156',cogs='632',unit='cái',**k): return c.ok('POST','/stock/items',dict(code=code,name='Hàng '+code,unit=unit,method=method,inventory_account=inv,cogs_account=cogs,**k))
def recv(c,item,date,qty,amount,w='K1',acc='111',**k): return c.ok('POST','/stock/receipts',dict(item=item,warehouse=w,date=date,qty=str(qty),amount=amount,counter_account=acc,memo='',**k))
def acc_id(c,code): return [a for a in c.ok('GET','/accounts') if a['code']==code][0]['id']
def buy(c,no='0000101',date='2026-03-05',amount=1000000,qty='10',it='H1',w='K1',partner='NCC1',key=None,**k):
    b=dict(date=date,partner=partner,settlement='credit',invoice=dict(form_no='1',series='C26TAA',number=no,date=date),lines=[dict(item=it,warehouse=w,qty=qty,amount=amount,vat_code='10')]); b.update(k)
    return c.post('/trade/purchases',b,key=key)
def sell(c,no='0000201',date='2026-03-10',amount=1000000,partner='KH1',key=None,line=None,**k):
    l=dict(description='Dịch vụ',amount=amount,vat_code='10'); l.update(line or {})
    b=dict(date=date,partner=partner,settlement='credit',invoice=dict(form_no='1',series='C26TBB',number=no,date=date),lines=[l]); b.update(k)
    return c.post('/trade/sales',b,key=key)
def onhand(srv,it,code,to='9999-12-31',w=None):
    s="SELECT COALESCE(SUM(CASE WHEN m.kind IN ('receipt','transfer_in','opening') THEN CAST(m.qty AS REAL) ELSE -CAST(m.qty AS REAL) END),0) FROM stock_move m JOIN stock_item i ON i.id=m.item_id WHERE i.code=? AND m.move_date<=?"
    return q(srv,s,it,to,code=code)[0][0]
def verify(c):
    j=c.ok('GET','/system/verify'); return j['ok'],j['issues']

M=lambda a,b:{'from':a,'to':b}
def st(c,p,codes,**q):
    r=c.get(p,**q); o={}
    def w(x):
        if isinstance(x,dict):
            if 'code' in x:
                v=x.get('values') or x.get('amount',x.get('value')); v=v[0] if isinstance(v,list) and v else v
                if not isinstance(v,(dict,list)): o[x['code']]=v
            for y in x.values(): w(y)
        elif isinstance(x,list):
            for y in x: w(y)
    w(r.json); return {k:o.get(k) for k in codes}
def iss(c,date,qty,it='H1',w='K1',key=None): return c.post('/stock/issues',dict(item=it,warehouse=w,date=date,qty=str(qty),memo=''),key=key)
def cost(c,to): return c.post('/stock/costing',{'to':to})
def summ(c,a,b): return c.get('/stock/summary',**M(a,b))
def emp(c,code='NV1',name='Nguyen An',**k):
    r=c.post('/payroll/employees',dict(dict(code=code,name=name,group='admin',base_salary=30000000,insurance_salary=5310000,insured=True,unemployment=True,start_date='2026-01-01',tax_code='8000000001'),**k)); assert r.ok,r; return r.json['id']
def prun(c,m='2026-11'): r=c.post('/payroll/runs',dict(month=m,note='')); assert r.ok,r; return r.json
def emp_obj(c,code): return [o for o in c.ok('GET','/objects') if o['code']==code][0]['id']
def asset(c,code='M1',**k):
    r=c.post('/assets',dict(dict(code=code,name='Máy '+code,kind='fixed',cost_account='211',credit_account='2141',expense_account='6424',cost=60000000,life_months=60,in_service='2026-03-15'),**k)); assert r.ok,r; return r.json['id']
def arun(c,m): return c.post('/assets/runs',{'month':m})
