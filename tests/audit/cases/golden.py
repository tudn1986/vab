from run import *
D='2026-'
def tb(c,to):
    r=q(c.srv,"SELECT a.code,SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) FROM ledger_line l JOIN ledger_entry e ON e.id=l.entry_id JOIN account a ON a.id=l.account_id WHERE e.voided=0 AND e.posting_date<=? GROUP BY 1 HAVING SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END)<>0",to,code=c.code); return dict(r)
def cmp(ev,c,to,E,what='Số dư (truy vấn sổ cái độc lập)'):
    A=tb(c,to); a=True
    for k in sorted(set(A)|set(E)): a&=ev.eq(f'{what} TK {k}',E.get(k,0),A.get(k,0))
    r=c.get('/reports/trial-balance',**M(D+'01-01',to)); j=r.json; rows=j.get('rows') or j.get('lines') or []; B={}
    for x in rows:
        code=x.get('code') or x.get('account') or x.get('account_code'); v=(x.get('closing_debit') or x.get('close_debit') or 0)-(x.get('closing_credit') or x.get('close_credit') or 0)
        B[code]=v
    ev.note('mẫu dòng CĐPS',rows[0] if rows else None);
    for k in E: a&=ev.eq(f'Bảng cân đối phát sinh TK {k}',E[k],B.get(k,0))
    return a
@case('GOLD-B','Bộ dữ liệu B: mua, bán, kho, công nợ, thuế GTGT, ngoại tệ, kết chuyển')
def _(c,ev):
    a=lambda x:acc_id(c,x); c.ok('POST','/opening',dict(lines=[dict(account=a('111'),side='D',amount=200000000),dict(account=a('112'),side='D',amount=800000000),dict(account=a('4118'),side='C',amount=1000000000)],replace='all',reason='đầu kỳ')); wh(c); item(c); k=obj(c,'KH1')['id']; n=obj(c,'NCC1','supplier',tax_code='0101234567')['id']; obj(c,'NCC2','supplier')
    for d,r in((D+'01-22','25000'),(D+'01-31','25400')): c.ok('PUT','/exchange-rates',dict(currency='USD',date=d,rate=r))
    assert buy(c,no='101',date=D+'01-05',amount=10000000,qty='100').ok and buy(c,no='102',date=D+'01-08',amount=13000000,qty='100').ok
    assert sell(c,no='201',date=D+'01-10',amount=24000000,line=dict(item='H1',warehouse='K1',qty='120')).ok; ev.note('giá vốn lần 1',cost(c,D+'01-11').status)
    r=c.post('/trade/adjustments',dict(date=D+'01-12',kind='sale_return',partner='KH1',settlement='credit',memo='',original_invoice=dict(form_no='1',series='C26TBB',number='201',date=D+'01-10'),lines=[dict(description='trả',amount=2000000,vat_code='10',item='H1',warehouse='K1',qty='10',cost=1150000)])); assert r.ok,r
    post_v(c,'BC',D+'01-15',[L('112','131',20000000,credit_object=k)]); post_v(c,'BN',D+'01-18',[L('331','112',15000000,debit_object=n)])
    r=c.post('/trade/purchases',dict(date=D+'01-20',partner='NCC2',settlement='cash',invoice=dict(form_no='1',series='C26TCC',number='7',date=D+'01-20'),lines=[dict(description='DV',account='6427',amount=5000000,vat_code='10')])); assert r.ok,r
    post_v(c,'BC',D+'01-22',[dict(debit_code='112',credit_code='711',original=100000)],currency='USD'); ev.note('giá vốn',cost(c,D+'01-31').status); ev.note('đánh giá lại',c.post('/closing/fx-revaluation',{'date':D+'01-31'})); ev.note('bù trừ GTGT',c.post('/vat/offset',M(D+'01-01',D+'01-31'))); ev.note('kết chuyển',c.post('/closing',M(D+'01-01',D+'01-31')))
    E={'111':194500000,'112':830400000,'131':4200000,'1331':600000,'156':10350000,'331':-10300000,'4118':-1000000000,'4212':-29750000}; x=cmp(ev,c,D+'01-31',E)
    J=M(D+'01-01',D+'01-31'); t=st(c,'/reports/vat/return-01gtgt',('24','25','34','35','36','40','43'),**J); e={'25':2800000,'34':22000000,'35':2200000,'40':0,'43':600000}
    for m in e: x&=ev.eq(f'01/GTGT [{m}]',e[m],t.get(m))
    t=st(c,'/reports/statements/B02',('01','02','10','11','20','50','60'),**J); e={'01':24000000,'02':2000000,'10':22000000,'11':12650000,'20':9350000,'50':29750000}
    for m in e: x&=ev.eq(f'B02 mã {m}',e[m],t.get(m))
    t=st(c,'/reports/statements/B03',('01','50','60','61','70'),**J); e={'50':24500000,'60':1000000000,'61':400000,'70':1024900000}; ev.note('B03',t)
    for m in e: x&=ev.eq(f'B03 mã {m}',e[m],t.get(m))
    s_=summ(c,D+'01-01',D+'01-31').json; ev.eq('Tồn H1 (90 cái, 10.350.000)',('90',10350000),(s_[0]['closing_qty'],s_[0]['closing_amount'])); d=c.ok('GET','/partners/open-docs?account=131&object=KH1&as_of=2026-01-31'); ev.eq('Công nợ KH1 theo chứng từ',4200000,sum(z['open'] for z in d['raises'])-sum(z['open'] for z in d['settles'])); ev.eq('verify',(True,[]),verify(c)); return 'OK' if x else 'CONFIRMED'
@case('GOLD-C','Bộ dữ liệu C: lương, thuế TNCN, tài sản, trả trước, vay, tạm ứng, hủy chứng từ')
def _(c,ev):
    a=lambda x:acc_id(c,x); c.ok('POST','/opening',dict(lines=[dict(account=a('112'),side='D',amount=500000000),dict(account=a('4118'),side='C',amount=500000000)],replace='all',reason='đầu kỳ')); nv=obj(c,'NVT','employee')['id']; obj(c,'NH1','supplier')
    post_v(c,'BN',D+'01-05',[L('211','112',120000000),L('1332','112',12000000)]); post_v(c,'BN',D+'01-05',[L('242','112',12000000)]); asset(c,'M1',cost=120000000,in_service=D+'01-05'); r=c.post('/assets',dict(code='CC1',name='CCDC',kind='prepaid',cost_account='',credit_account='242',expense_account='6423',cost=12000000,life_months=12,in_service=D+'01-05',start_rule='same_month')); ev.note('thẻ trả trước',r if not r.ok else r.json['first_month'])
    if not r.ok: r=c.post('/assets',dict(code='CC1',name='CCDC',kind='prepaid',cost_account='',credit_account='242',expense_account='6423',cost=12000000,life_months=12,in_service=D+'01-05')); ev.note('thẻ trả trước 2',r if not r.ok else (r.json['first_month'],r.json['start_rule']))
    ev.note('PB T1',arun(c,'2026-01')); ev.note('KH T2',arun(c,'2026-02')); e=emp(c,insurance_salary=30000000); p=prun(c,'2026-02'); ev.note('dòng lương',p['lines'][0]); assert c.post(f"/payroll/runs/{p['id']}/post",{}).ok; r=c.post(f"/payroll/runs/{p['id']}/pay",dict(date=D+'02-28',account='112')); assert r.ok,r
    l=c.ok('POST','/loan-contracts',dict(code='KU1',name='Vay',lender_code='NH1',amount=100000000,rate='10',start_date=D+'02-01',maturity_date=D+'12-31'))['id']; assert c.post(f'/loan-contracts/{l}/vouchers',dict(kind='draw',date=D+'02-01',cash_account='112',principal=100000000)).ok; ev.note('lãi',c.post('/loan-interest',{'from':D+'02-01','to':D+'02-28','contracts':[{'contract_id':l}]}))
    v=post_v(c,'BN',D+'02-10',[L('6427','112',7777777)])['voucher']['id']; ev.note('hủy',c.post(f'/vouchers/{v}/actions/cancel',{'reason':'nhập nhầm'}).status); post_v(c,'BN',D+'02-10',[L('141','112',5000000,debit_object=nv)]); r=c.post('/advances/settlements',dict(date=D+'02-20',employee=nv,items=[],lines=[dict(debit_account='6427',amount=4000000)],difference=dict(method='bank',account='112'))); assert r.ok,r
    ev.note('kết chuyển',[c.post('/closing',M(*z)).status for z in((D+'01-01',D+'01-31'),(D+'02-01',D+'02-28'))])
    E={'112':425785000,'1332':12000000,'211':120000000,'2141':-2000000,'242':10000000,'3335':-635000,'3383':-7650000,'3384':-1350000,'3386':-600000,'3382':-600000,'3411':-100000000,'335':-767123,'4118':-500000000,'4212':45817123}; x=cmp(ev,c,D+'02-28',E); ev.eq('Thực lĩnh',26215000,p['lines'][0].get('net')); ev.eq('Thuế TNCN khấu trừ',635000,p['lines'][0].get('pit')); t=st(c,'/reports/statements/B02',('50','60'),**M(D+'01-01',D+'02-28')); x&=ev.eq('B02 mã 50',-45817123,t.get('50')); ev.eq('verify',(True,[]),verify(c)); return 'OK' if x else 'CONFIRMED'
