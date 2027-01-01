import sys,os; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from vabx import OUT,REPO,CLI
import sqlite3,re,glob,os,subprocess,json,shutil,sys
D=REPO+'/crates/vab-store-sqlite/migrations'; CLI=CLI; W=OUT+'/mig'; shutil.rmtree(W,ignore_errors=True); os.makedirs(W)
ms=sorted((int(os.path.basename(f)[:4]),f) for f in glob.glob(D+'/*.sql')); RICH=OUT+'/rich67.vab'
def cols(c,t,db='main'): return [r[1] for r in c.execute(f'PRAGMA {db}.table_info("{t}")')]
def tabs(c,db='main'): return [r[0] for r in c.execute(f"SELECT name FROM {db}.sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")]
def norm(c): return {(r[0],r[1]):re.sub(r'\s+',' ',(r[2] or '')).replace('"','').strip() for r in c.execute("SELECT type,name,sql FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'")}
fresh=sqlite3.connect(':memory:',isolation_level=None)
for v,f in ms: fresh.executescript(open(f,encoding='utf-8').read())
F=norm(fresh); out=[]
def build(v,data=True):
    p=f'{W}/v{v:02}/data/d{v:02}.vab'; os.makedirs(os.path.dirname(p),exist_ok=True); c=sqlite3.connect(p,isolation_level=None); c.execute('PRAGMA journal_mode=WAL')
    for n,f in ms:
        if n<=v: c.executescript(open(f,encoding='utf-8').read())
    if data:
        c.execute('PRAGMA foreign_keys=OFF'); c.execute(f"ATTACH '{RICH}' AS r"); rt=set(tabs(c,'r')); trg=[(n,s) for n,s in c.execute("SELECT name,sql FROM sqlite_master WHERE type='trigger'")]
        for n,_ in trg: c.execute(f'DROP TRIGGER "{n}"')
        for t in tabs(c):
            if t not in rt or t=='meta': continue
            a=[x for x in cols(c,t) if x in cols(c,t,'r')]; l=','.join(f'"{x}"' for x in a)
            c.execute(f'DELETE FROM "{t}"'); c.execute(f'INSERT OR IGNORE INTO "{t}"({l}) SELECT {l} FROM r."{t}"')
        for _ in range(6):
            fk=c.execute('PRAGMA foreign_key_check').fetchall()
            if not fk: break
            for t,rid,_p,_i in fk:
                if rid is not None: c.execute(f'DELETE FROM "{t}" WHERE rowid=?',(rid,))
        for _,s in trg: c.execute(s)
        if v in(59,60,61): c.execute("DELETE FROM stock_reason WHERE code IN('CK_DI','CK_DEN','XK_DD')")
        c.execute('DETACH r')
    cnt={t:c.execute(f'SELECT COUNT(*) FROM "{t}"').fetchone()[0] for t in tabs(c)}; fk=len(c.execute('PRAGMA foreign_key_check').fetchall()); c.close(); return p,cnt,fk
R=[]
ONLY=set(map(int,sys.argv[1:]))
for v,_ in [m for m in ms[:-1] if not ONLY or m[0] in ONLY]:
    p,cnt,fk0=build(v); r=subprocess.run([CLI,'verify','--data',p],capture_output=True,text=True); c=sqlite3.connect(p); ver=c.execute("SELECT value FROM meta WHERE key='schema_version'").fetchone()[0]; now={t:c.execute(f'SELECT COUNT(*) FROM "{t}"').fetchone()[0] for t in tabs(c)}
    lost={t:(n,now.get(t)) for t,n in cnt.items() if now.get(t,0)<n}; diff=[k for k in F if norm(c).get(k)!=F[k]]+[k for k in norm(c) if k not in F] if ver=='67' else ['chưa nâng']
    x=dict(v=v,rows=sum(cnt.values()),fk0=fk0,rc=r.returncode,ver=ver,integ=c.execute('PRAGMA integrity_check').fetchone()[0],fk=len(c.execute('PRAGMA foreign_key_check').fetchall()),lost=lost,schema_diff=diff,backup=len(glob.glob(f'{W}/v{v:02}/backups/*before-migrate*'))+len(glob.glob(f'{W}/v{v:02}/data/backups/*before-migrate*')),msg=(r.stdout+r.stderr).strip()[:300]); R.append(x); c.close()
json.dump(R,open(OUT+'/migration_upgrade%s.json'%('_b' if ONLY else ''),'w'),ensure_ascii=False,indent=0)
ok=[x for x in R if x['ver']=='67' and x['integ']=='ok' and not x['fk'] and not x['lost'] and not x['schema_diff'] and x['backup']]
print(len(R),'phiên bản;',len(ok),'nâng sạch')
for x in R:
    if x not in ok or x['rc']: print({k:(v if k!='schema_diff' else v[:4]) for k,v in x.items()})
