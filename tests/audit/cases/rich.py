import sys; sys.path[:0]=[__import__('os').path.dirname(__import__('os').path.abspath(__file__))+x for x in('/..','/../cases')]
import vabx
from vabx import *
D='2026-'
def rich(c,log=print):
    """Bộ dữ liệu thử phủ nhiều phân hệ; trả về các mã để dùng tiếp."""
    I={}; s=c.srv
    def t(n,f):
        try:
            r=f()
            if hasattr(r,'ok') and not r.ok: log('  !',n,str(r)[:160]); return None
            I[n]=r.json if hasattr(r,'json') else r; return I[n]
        except Exception as e: log('  !!',n,str(e)[:200]); return None
    a=lambda x:acc_id(c,x)
    t('opening',lambda:c.post('/opening',dict(lines=[dict(account=a('112'),side='D',amount=500000000),dict(account=a('111'),side='D',amount=100000000),dict(account=a('4118'),side='C',amount=600000000)],replace='all',reason='đầu kỳ')))
    wh(c); wh(c,'K2')
    for i,m in (('H1','moving_average'),('H2','period_average'),('H3','fifo'),('D1','specific')): item(c,i,m)
    item(c,'TP1',inv='155'); item(c,'NVL',inv='152',cogs='621')
    kh=obj(c,'KH1')['id']; ncc=obj(c,'NCC1','supplier',tax_code='0101234567')['id']; obj(c,'KH2'); obj(c,'NH1','supplier'); nv=obj(c,'NVT','employee')['id']; I.update(kh=kh,ncc=ncc)
    for k,x in (('project','CT1'),('contract','HD1'),('department','PB1'),('expense_item','KM1'),('cost_object','SP1')): t('dim '+k,lambda:c.post('/dimensions',dict(kind=k,code=x,name=x)))
    t('branch',lambda:c.post('/branches',dict(code='CN1',name='CN 1')))
    for d,r in ((D+'01-02','25000'),(D+'03-31','25500')): t('rate'+d,lambda:c.put('/exchange-rates',dict(currency='USD',date=d,rate=r)))
    t('buy',lambda:buy(c,date=D+'01-05',amount=10000000,qty='100')); t('buy2',lambda:buy(c,no='0000102',date=D+'01-06',amount=3000000,qty='30',it='H2')); recv(c,'D1',D+'01-06',5,5000000); recv(c,'H3',D+'01-06',5,500000); recv(c,'NVL',D+'01-06',50,5000000)
    t('sell',lambda:sell(c,date=D+'01-10',line=dict(item='H1',warehouse='K1',qty='10'),amount=2000000)); t('sellsv',lambda:sell(c,no='0000202',date=D+'01-12',amount=5000000))
    t('adj',lambda:c.post('/trade/adjustments',dict(date=D+'01-15',kind='sale_return',partner='KH1',settlement='credit',memo='',lines=[dict(description='trả',amount=200000,vat_code='10',item='H1',warehouse='K1',qty='1',cost=100000)])))
    I['pt']=post_v(c,'PT',D+'01-20',[L('111','131',1000000,credit_object=kh)]); I['pc']=post_v(c,'PC',D+'01-21',[L('6427','111',300000)]); I['bc']=post_v(c,'BC',D+'01-22',[dict(debit_code='112',credit_code='711',original=10000)],currency='USD'); I['draft']=c.ok('POST','/vouchers',V('PKT',D+'01-25',[L('6427','111',50000)]))
    t('offset',lambda:c.post('/partners/offsets',dict(account='131',object_code='KH1',date=D+'01-31',auto=True)))
    t('order',lambda:c.post('/orders',dict(kind='sales_order',date=D+'01-08',partner='KH1',memo='',lines=[dict(description='DV',qty='1',unit_price=1000000,vat_code='10')])))
    t('contract',lambda:c.post('/sale-contracts',dict(side='sale',code='HDB1',name='HĐ',partner_code='KH1',signed_date=D+'01-02',value=11000000)))
    t('docr',lambda:c.post('/stock/docs',dict(kind='receipt',reason='NK_KHAC',date=D+'01-07',warehouse='K1',account='111',post=True,lines=[dict(item='H1',qty='5',amount=500000,lot_no='')])))
    t('docd',lambda:c.post('/stock/docs',dict(kind='issue',reason='XK_KHAC',date=D+'01-25',warehouse='K1',account='632',post=False,lines=[dict(item='H1',qty='1')])))
    t('tr',lambda:c.post('/stock/transfers',dict(item='H1',from_warehouse='K1',to_warehouse='K2',date=D+'01-12',qty='5',memo=''))); t('iss',lambda:iss(c,D+'01-13',2)); t('iss2',lambda:iss(c,D+'01-13',2,'NVL'))
    t('asm',lambda:c.post('/assemblies',dict(kind='assemble',date=D+'01-14',inputs=[dict(item='H1',warehouse='K1',qty='1')],outputs=[dict(item='TP1',warehouse='K1',qty='1')],memo='')))
    t('count',lambda:c.post('/stock/counts',dict(date=D+'01-31',warehouse='K1',purpose='',conclusion='',members=[],lines=[dict(item='H2',counted_qty='29',note='')])))
    t('cost',lambda:cost(c,D+'01-31'))
    t('asset',lambda:asset(c,'M1',in_service=D+'01-15')); t('prepaid',lambda:c.post('/assets',dict(code='CC1',name='CCDC',kind='prepaid',cost_account='',credit_account='242',expense_account='6423',cost=12000000,life_months=12,in_service=D+'01-05')))
    post_v(c,'PKT',D+'01-15',[L('211','112',60000000),L('242','112',12000000)]); t('arun',lambda:arun(c,'2026-01')); t('arun2',lambda:arun(c,'2026-02'))
    e=t('emp',lambda:emp(c)); t('dep',lambda:c.post(f'/payroll/employees/{e}/dependents',dict(name='B',relation='con',tax_code='8000000002',from_month='2026-01'))); p=t('prun',lambda:prun(c,'2026-01')); t('ppost',lambda:c.post(f"/payroll/runs/{p['id']}/post",{})); t('ppay',lambda:c.post(f"/payroll/runs/{p['id']}/pay",dict(date=D+'01-31',account='111'))); t('padv',lambda:c.post('/payroll/advances',dict(employee_id=e,date=D+'02-10',amount=1000000,account='111')))
    t('adv',lambda:post_v(c,'PC',D+'01-10',[L('141','111',2000000,debit_object=nv)])); t('advs',lambda:c.post('/advances/settlements',dict(date=D+'01-20',employee=nv,items=[],lines=[dict(debit_account='6427',amount=1500000)])))
    l=t('loan',lambda:c.post('/loan-contracts',dict(code='KU1',name='Vay',lender_code='NH1',amount=100000000,rate='10',start_date=D+'01-01',maturity_date=D+'12-31'))); t('draw',lambda:c.post(f"/loan-contracts/{l['id']}/vouchers",dict(kind='draw',date=D+'01-02',cash_account='112',principal=100000000))); t('int',lambda:c.post('/loan-interest',{'from':D+'01-01','to':D+'01-31','contracts':[{'contract_id':l['id']}]}))
    t('drv',lambda:post_v(c,'PKT',D+'01-02',[L('112','3387',12000000)])); t('def',lambda:c.post('/deferred-revenues',dict(code='DT01',name='x',revenue_account='511',amount=12000000,months=12,start_month='2026-01'))); t('defr',lambda:c.post('/deferred-revenues/runs',{'month':'2026-01'}))
    t('rec',lambda:c.post('/recurring',dict(code='DK1',name='Thuê nhà',voucher_type='PKT',memo='',day_of_month=5,start_month='2026-01',lines=[L('6427','335',1000000)],active=True)))
    post_v(c,'PKT',D+'01-16',[L('622','111',2000000)]); t('prod',lambda:c.post('/prodcost/runs',dict(month='2026-01',wip_close=0,outputs=[dict(code='TP1',qty='10',warehouse='K1')])))
    t('oh',lambda:(post_v(c,'PKT',D+'02-10',[L('6271','111',1000000)]),c.post('/overhead/runs',{'from':D+'02-01','to':D+'02-28','kind':'project','basis':'manual','targets':[dict(code='CT1',weight='1')]}))[1])
    t('user',lambda:c.post('/users',dict(username='kt1',password=PW,role_codes=['KTTH'],self_posting=True))); t('cash-item',lambda:c.post('/cash-items',dict(code='CHI01',name='x',kind='chi',b03='02',note='',active=True)))
    t('vat',lambda:c.post('/vat/offset',M(D+'01-01',D+'01-31'))); t('cit',lambda:c.post('/cit/adjustments',dict(date=D+'01-31',direction='add',amount=1000000,reason='x'))); t('close',lambda:c.post('/closing',{'from':D+'01-01','to':D+'01-31'}))
    t('stm',lambda:c.post('/reports/statements/B01',M(D+'01-01',D+'01-31'))); t('taxret',lambda:c.post('/tax-returns',dict(kind='gtgt01',**M(D+'01-01',D+'01-31')))); t('bank',lambda:c.post('/bank/statements',dict(account='112',lines=[dict(date=D+'01-22',description='x',amount=1000)])))
    t('count-cash',lambda:c.post('/cash-counts',dict(date=D+'01-31',account='111',lines=[]))); t('stoc',lambda:c.post('/assets/counts',{'date':D+'01-31'}))
    return I
if __name__=='__main__':
    s=Server(); c=create(s,'rich'); I=rich(c); print(verify(c)); print(sum(1 for (n,) in q(s,"SELECT name FROM sqlite_master WHERE type='table'",code='rich') if q(s,f'SELECT COUNT(*) FROM "{n}"',code='rich')[0][0]>0),'bảng có dữ liệu'); c.ok('POST','/system/backup')
    s.stop(); import shutil; shutil.copy(s.root+'/data/rich.vab',OUT+'/rich67.vab'); s.close()
