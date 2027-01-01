from run import *
D='2026-'
@case('D4','Người phụ thuộc khai trùng')
def _(c,ev):
    e=emp(c); b=dict(name='Nguyễn B',relation='con',tax_code='8000000002',from_month='2026-01')
    for _ in 1,2: r=c.post(f'/payroll/employees/{e}/dependents',b); ev.note('r',r.status)
    l=prun(c)['lines'][0]; a=ev.eq('Số người phụ thuộc trên bảng lương',1,l.get('dependents')); ev.note('giảm trừ',l.get('deduction')); return 'OK' if a else 'CONFIRMED'
@case('D5','Chạy lại khấu hao tháng trước điều chuyển ghi sang bộ phận mới')
def _(c,ev):
    i=asset(c); arun(c,'2026-04'); arun(c,'2026-05'); r=c.put(f'/assets/{i}',dict(code='M1',name='Máy',kind='fixed',cost_account='211',credit_account='2141',expense_account='6414',cost=60000000,life_months=60,in_service=D+'03-15')); ev.note('điều chuyển',r.json.get('transfers') if r.ok else r); ev.note('hủy T5',c.post('/assets/runs/2026-05/cancel',{'reason':'x'}).status); ev.note('T5',arun(c,'2026-05').status); a=ev.eq('Chi phí T5 vào 6424 (bộ phận cũ)',1000000,bal(c.srv,'6424',D+'05-31',c.code,frm=D+'05-01')); ev.eq('6414 T5',0,bal(c.srv,'6414',D+'05-31',c.code,frm=D+'05-01')); return 'OK' if a else 'CONFIRMED'
@case('D6','Hủy ghi tăng tài sản đã chạy khấu hao')
def _(c,ev):
    i=asset(c); ev.note('ghi tăng',c.post(f'/assets/{i}/increase',dict(source_account='112',date=D+'03-15')).status); arun(c,'2026-04'); arun(c,'2026-05'); r=c.post(f'/assets/{i}/increase/cancel',{'reason':'nhầm'}); ev.note('hủy ghi tăng',r); a=ev.eq('Bị chặn vì đã có khấu hao',False,r.ok); r=arun(c,'2026-06'); ev.note('T6 vẫn khấu hao',r); ev.note('211, 2141',(bal(c.srv,'211',code=c.code),bal(c.srv,'2141',code=c.code))); return 'OK' if a else 'CONFIRMED'
@case('D7','Một thẻ thiếu tháng trong kỳ khóa chặn khấu hao toàn công ty')
def _(c,ev):
    asset(c); ev.note('T4',arun(c,'2026-04').status); lock(c,'2026-04'); asset(c,'M9',in_service=D+'03-20',life_months=36); r=arun(c,'2026-05'); ev.note('T5',r); ev.note('T4 bù',arun(c,'2026-04')); a=ev.eq('Khấu hao tháng 5 của các thẻ khác chạy được',True,r.ok); return 'OK' if a else 'CONFIRMED'
@case('D8','Hoàn ứng lùi ngày làm 141 của nhân viên âm')
def _(c,ev):
    e=emp(c); ev.note('ứng',c.post('/payroll/advances',dict(employee_id=e,date=D+'05-10',amount=5000000,account='111')).status); p=prun(c,'2026-06'); r=c.put(f"/payroll/runs/{p['id']}/lines/{e}",dict(salary=30000000,advance=5000000)); ev.note('trừ lương',r.status); ev.note('ghi',c.post(f"/payroll/runs/{p['id']}/post",{}).status); r=c.post('/payroll/advances/refund',dict(employee_id=e,date=D+'06-20',amount=5000000,account='111')); ev.note('hoàn ứng',r); a=ev.eq('141 nhân viên không âm',0,bal(c.srv,'141',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('D9','Trả lương lập PKT và chi hai lần')
def _(c,ev):
    e=emp(c); p=prun(c); i=p['id']; ev.note('ghi',c.post(f'/payroll/runs/{i}/post',{}).status); o=emp_obj(c,'NV1'); net=c.ok('GET',f'/payroll/runs/{i}')['totals']['net']; post_v(c,'PC',D+'12-05',[L('334','111',net,debit_object=o)]); r=c.post(f'/payroll/runs/{i}/pay',dict(date=D+'12-05',account='111')); ev.note('trả lương',r); a=ev.eq('Trả lương lần 2 bị chặn hoặc cảnh báo',False,r.ok); ev.eq('334 cuối',0,bal(c.srv,'334',code=c.code)); t=q(c.srv,"SELECT voucher_type,COUNT(*) FROM voucher GROUP BY 1",code=c.code); ev.note('loại chứng từ',t); return 'OK' if a else 'CONFIRMED'
@case('D10','Sửa lương trên bảng nháp không ghi nhật ký')
def _(c,ev):
    e=emp(c); p=prun(c); n=q(c.srv,'SELECT COUNT(*) FROM audit_event',code=c.code)[0][0]; r=c.put(f"/payroll/runs/{p['id']}/lines/{e}",dict(salary=90000000)); ev.note('sửa',r.status); a=ev.eq('Có thêm dòng nhật ký khi sửa lương',True,q(c.srv,'SELECT COUNT(*) FROM audit_event',code=c.code)[0][0]>n); return 'OK' if a else 'CONFIRMED'
@case('D11','Ghi sổ bảng lương khi bảng công đã đổi, còn sót nhân viên')
def _(c,ev):
    e=emp(c); w=lambda d:c.put('/payroll/attendance',dict(month='2026-11',employee_id=e,std_days='26',worked_days=d)); ev.note('công',w('26').status); p=prun(c); w('13'); emp(c,'NV2','Tran Binh',tax_code='8000000003',start_date=D+'11-01'); r=c.post(f"/payroll/runs/{p['id']}/post",{}); t=r.raw.decode(); ev.note('ghi',r); a=ev.eq('Có cảnh báo bảng công đổi hoặc sót nhân viên',True,(not r.ok) or 'NV2' in t or 'bảng công' in t); return 'OK' if a else 'CONFIRMED'
@case('D12','Người vào ngày 25/11 nhận đủ lương tháng, không cảnh báo')
def _(c,ev):
    emp(c,start_date=D+'11-25'); l=prun(c)['lines'][0]; ev.note('dòng',{k:l.get(k) for k in('salary','gross','warnings','base_social','start_date')}); a=ev.eq('Lương < cả tháng hoặc có cảnh báo',True,l.get('salary',l.get('gross',0))<30000000 or bool(l.get('warnings'))); return 'OK' if a else 'CONFIRMED'
@case('D13','Đối chiếu tài sản tại ngày quá khứ cộng cả thẻ sau ngày đó')
def _(c,ev):
    i=asset(c,in_service=D+'11-10',cost=200000000); c.post(f'/assets/{i}/increase',dict(source_account='112')); r=c.get('/assets/reconciliation',as_of=D+'10-31'); ev.note('r',r); j=r.json; x=j if isinstance(j,list) else j.get('rows') or j.get('accounts') or []; a=ev.eq('Chênh lệch tại 31/10 (chưa có tài sản)',0,sum(abs(z.get('difference',0)) for z in x)); return 'OK' if a else 'CONFIRMED'
@case('D14','Đợt kiểm kê tài sản trùng số sau khi xóa đợt cũ')
def _(c,ev):
    asset(c); f=lambda:c.post('/assets/counts',{'date':D+'12-31'}); a1=f(); ev.note('1',a1); f(); i=a1.json['summary']['id']; ev.note('xóa',c.delete(f'/assets/counts/{i}').status); r=f(); ev.note('3',r); a=ev.eq('Mở đợt mới được',True,r.ok); return 'OK' if a else 'CONFIRMED'
@case('D15','Thẻ cũ hết thời gian nhưng còn giá trị không được khấu hao')
def _(c,ev):
    r=c.post('/assets',dict(code='OLD1',kind='fixed',cost=60000000,life_months=60,in_service='2020-01-10',depreciated_before=50000000,expense_account='6424',name='x',cost_account='211',credit_account='2141')); ev.note('thẻ',{k:r.json.get(k) for k in('months','monthly','remaining','warnings','status')} if r.ok else r); a=ev.eq('Bị từ chối, cảnh báo, hoặc còn lịch khấu hao',True,(not r.ok) or r.json.get('months',0)>0 or bool(r.json.get('warnings'))); ev.note('T1',arun(c,'2026-01')); return 'OK' if a else 'CONFIRMED'
@case('D16','Quyền Chấm công thấy lương hợp đồng')
def _(c,ev):
    e=emp(c); c.put('/payroll/attendance',dict(month='2026-11',employee_id=e,std_days='26',worked_days='26')); ev.note('vai',c.put('/roles/KTTH',dict(grants=[dict(function='attendance',actions=3),dict(function='payroll',actions=0)])).status); u=user(c,'cc',['KTTH']); u.log=ev; ev.eq('Xem bảng lương bị chặn',403,u.get('/payroll/runs').status); r=u.get('/payroll/attendance',month='2026-11'); ev.note('bảng công',r); a=ev.eq('Bảng công không lộ lương',False,'30000000' in r.raw.decode()); return 'OK' if a else 'CONFIRMED'
@case('D17','Thủ quỹ xem được mã số thuế/CCCD của nhân viên ở danh mục đối tượng')
def _(c,ev):
    emp(c,tax_code='001099012345'); u=user(c,'tq',['TQ']); u.log=ev; r=u.get('/objects'); a=ev.eq('Danh mục đối tượng không trả số định danh nhân viên cho Thủ quỹ',False,'001099012345' in r.raw.decode()); return 'OK' if a else 'CONFIRMED'
@case('D18','Xóa nhân viên còn dư tạm ứng 141')
def _(c,ev):
    e=emp(c,'NV9'); ev.note('ứng',c.post('/payroll/advances',dict(employee_id=e,date=D+'11-05',amount=3000000,account='111')).status); r=c.delete(f'/payroll/employees/{e}'); ev.note('xóa',r); a=ev.eq('Bị chặn vì còn số dư 141',False,r.ok); g=c.get('/payroll/advances',date=D+'11-30'); ev.note('sổ tạm ứng',g); ev.note('141',bal(c.srv,'141',code=c.code)); return 'OK' if a else 'CONFIRMED'
@case('D19','Xóa nhân viên có đợt nghỉ báo lỗi 500')
def _(c,ev):
    e=emp(c); ev.note('nghỉ',c.post('/payroll/leaves',dict(employee_id=e,kind='unpaid',from_date=D+'11-01',to_date=D+'11-05')).status); r=c.delete(f'/payroll/employees/{e}'); ev.note('xóa',r); a=ev.eq('Không lỗi 500',True,r.status!=500); return 'OK' if a else 'CONFIRMED'
@case('D20','Xóa người phụ thuộc đã dùng trong bảng lương đã ghi sổ')
def _(c,ev):
    e=emp(c); r=c.post(f'/payroll/employees/{e}/dependents',dict(name='Nguyễn B',relation='con',tax_code='8000000002',from_month='2026-01')); ev.note('npt',r); p=prun(c); c.post(f"/payroll/runs/{p['id']}/post",{}); i=q(c.srv,'SELECT id FROM dependent',code=c.code)[0][0]; r=c.delete(f'/payroll/dependents/{i}'); ev.note('xóa',r); a=ev.eq('Bị chặn hoặc cảnh báo',False,r.ok); return 'OK' if a else 'CONFIRMED'
@case('D21','05/QTT cộng cả người chưa có MST')
def _(c,ev):
    e=emp(c,tax_code='',id_number='001099012345'); p=prun(c); c.post(f"/payroll/runs/{p['id']}/post",{}); ev.note('ủy quyền',c.put('/payroll/pit-authorizations',dict(year=2026,employee_ids=[e],authorized=True)).status); r=c.get('/payroll/pit-qtt',year=2026); ev.note('r',r.raw[:1500].decode()); return 'UNVERIFIED'
@case('D22','Xuất Excel 05/QTT kiểm sai quyền')
def _(c,ev):
    emp(c); c.put('/roles/KTTH',dict(grants=[dict(function='payroll',actions=17),dict(function='pit_reports',actions=0),dict(function='reports',actions=17)])); c.put('/roles/KTTT',dict(grants=[dict(function='payroll',actions=0),dict(function='pit_reports',actions=17),dict(function='reports',actions=17)])); A=user(c,'aa',['KTTH']);B=user(c,'bb',['KTTT']); A.log=B.log=ev; f=lambda u:(u.get('/payroll/pit-qtt',year=2026).status,u.get('/reports/export/qtt05',**M(D+'01-01',D+'12-31')).status); x,y=f(A),f(B); a=ev.eq('A không có quyền Báo cáo thuế TNCN: xem và xuất',(403,403),x); ev.eq('B có quyền Báo cáo thuế TNCN: xem và xuất',(200,200),y); return 'OK' if a else 'CONFIRMED'
@case('D24','Kiểm kê tài sản không ghi nhật ký')
def _(c,ev):
    i=asset(c); r=c.post('/assets/counts',{'date':D+'12-31'}); k=r.json['summary']['id']; n=q(c.srv,'SELECT COUNT(*) FROM audit_event',code=c.code)[0][0]
    for x in('missing','found'): r=c.post(f'/assets/counts/{k}/line',dict(asset_id=i,result=x)); ev.note(x,r.status)
    a=ev.eq('Có dòng nhật ký đổi kết quả kiểm kê',True,q(c.srv,'SELECT COUNT(*) FROM audit_event',code=c.code)[0][0]>n); return 'OK' if a else 'CONFIRMED'
