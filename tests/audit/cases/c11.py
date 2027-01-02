from run import *
@case('API-P1','Ngày 9999-12-31 làm báo cáo panic, đứt kết nối')
def _(c,ev):
    bad=[]
    for m,p,b in(('GET','/reports/dashboard?as_of=9999-12-31&months=12',None),('GET','/reports/notes-b09a?from=0001-01-01&to=9999-12-31',None),('GET','/reports/management/compare?from=0001-01-01&to=9999-12-31',None),('GET','/payroll/pit-return?from=0001-01-01&to=9999-12-31&year=9999&month=9999-12',None),('PUT','/opening/wip',dict(lines=[dict(kind='cost_object',code='x',name='x',account='154',material=9223372036854775807,labor=9223372036854775807,machine=1,overhead=1)]))):
        try: r=c.call(m,p,b); ev.note(p,r)
        except Exception as e: bad.append(p); ev.note(p,repr(e))
    a=ev.eq('Đường gọi bị đứt kết nối (panic)',[],bad); ev.note('stderr',open(c.srv.root+'/stdout.log').read()[-1200:]); return 'OK' if a else 'CONFIRMED'
@case('API-P2','Sao lưu trả 500 sau khi đặt thư mục chép không hợp lệ')
def _(c,ev):
    s=Server()
    try:
        a=create(s,'cty'); a.log=ev; ev.note('1',a.post('/system/backup').status); r=a.put('/system/backup-config',dict(mode='hours',every_hours=1,daily_time='18:00',tz_offset_min=420,copy_dir='x')); ev.note('cấu hình copy_dir=x',r); r=a.post('/system/backup'); ev.note('2',r); ev.note('tệp',os.listdir(s.root+'/backups')); r=a.put('/system/backup-config',dict(mode='hours',every_hours=1,daily_time='18:00',tz_offset_min=420,copy_dir='/khong/co')); ev.note('copy_dir=/khong/co',r); r=a.post('/system/backup'); ev.note('3',r); x=ev.eq('Sao lưu không trả 500',True,r.status!=500); return 'OK' if x else 'CONFIRMED'
    finally: s.close()
@case('API-P3','Nhiều yêu cầu sao lưu cùng lúc: chỉ một thành công, còn lại lỗi 500')
def _(c,ev):
    from acid2 import par
    s=Server()
    try:
        a=create(s,'cty'); r=par([lambda:a.post('/system/backup')]*6); ev.note('mã',sorted(x.status for x in r)); ev.note('tệp',os.listdir(s.root+'/backups')); x=ev.eq('Không có 500',0,sum(z.status==500 for z in r)); return 'OK' if x else 'CONFIRMED'
    finally: s.close()
