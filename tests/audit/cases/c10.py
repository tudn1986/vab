from run import *
def payload(n):
    x='1'
    for _ in range(n):
        t='['*120+x+']'*120; t=t.replace('\\','\\u005c').replace('"','\\u0022'); x='{"$serde_json::private::RawValue":"'+t+'"}'
    return x
@case('E21','JSON lồng sâu (RUSTSEC-2026-0650) làm tràn ngăn xếp, sập máy chủ')
def _(c,ev):
    s=Server()
    try:
        a_=create(s,'cty'); u=user(a_,'xem',['XEM']); g=user(a_,'tt',['KTTT']);
        r=g.post('/ai/conversations',{}); ev.note('hội thoại',r); i=(r.json or {}).get('id',1)
        for n in(5,60,120,200):
            b='{"text":"x","context":'+payload(n)+'}'
            try: r=g.call('POST',f'/ai/conversations/{i}/turns',raw=b.encode(),headers={'Content-Type':'application/json'}); ev.note(f'n={n} ({len(b)} B)',r)
            except Exception as e: ev.note(f'n={n} ({len(b)} B)',repr(e))
            time.sleep(.3)
            if s.p.poll() is not None: break
        a=ev.eq('Máy chủ còn chạy',None,s.p.poll()); ev.note('stderr',open(s.root+'/stdout.log').read()[-200:]); return 'OK' if a else 'CONFIRMED'
    finally: s.close()
