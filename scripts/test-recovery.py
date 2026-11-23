#!/usr/bin/env python3
"""Disposable-only live recovery checks. Never attaches to the normal datadir."""
from pathlib import Path
import argparse,hashlib,json,os,selectors,signal,socket,subprocess,tempfile,time,shutil

REPO=Path(__file__).resolve().parent.parent
parser=argparse.ArgumentParser();parser.add_argument('--baseline',action='store_true');parser.add_argument('--binary',type=Path);parser.add_argument('--keep',action='store_true');args=parser.parse_args()
OUT=REPO/'work/recovery-v063';OUT.mkdir(parents=True,exist_ok=True)
BINARY=args.binary or REPO/'work/build-v063/debug/dammp-recovery-harness'
BUNDLE=Path('/Applications/DAMMP.app/Contents/Resources/phpmyadmin-vendor.tar.gz')
assert hashlib.sha256(BUNDLE.read_bytes()).hexdigest()==(REPO/'components/phpmyadmin/vendor-bundle.sha256').read_text().strip()
for port in [3307,8741,8742]:
 with socket.socket() as check:
  check.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);check.bind(('127.0.0.1',port));check.listen()
HOME=Path(tempfile.mkdtemp(prefix='dr63-',dir='/private/tmp'));(HOME/'.dammp-recovery-test').write_text('disposable-only')
ROOT=HOME/'Library/Application Support/Dillon Local Stack';ENV=os.environ.copy();ENV.update(HOME=str(HOME),DAMMP_VENDOR_BUNDLE=str(BUNDLE))
results=[];manager=None;clients=[]
def fingerprint(base):
 h=hashlib.sha256()
 for p in sorted(base.rglob('*')):
  if p.is_file() and not p.is_symlink():
   h.update(str(p.relative_to(base)).encode())
   with p.open('rb') as f:
    for chunk in iter(lambda:f.read(1048576),b''):h.update(chunk)
 return h.hexdigest()
normal=Path.home()/'Library/Application Support/Dillon Local Stack'
protected={str(p):fingerprint(p) for p in [normal/'data',normal/'backups']}
def line(process,timeout=50):
 sel=selectors.DefaultSelector();sel.register(process.stdout,selectors.EVENT_READ)
 try:
  if not sel.select(timeout):raise TimeoutError('Disposable test process timed out')
  value=process.stdout.readline()
  if not value:raise RuntimeError('Disposable process exited; inspect private test log')
  return value
 finally:sel.close()
def start():
 global manager
 log=(OUT/'runtime-private.log').open('a')
 manager=subprocess.Popen([str(BINARY)],env=ENV,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=log,text=True,bufsize=1);log.close()
 assert line(manager)=='READY\n'
def send(action,**kwargs):manager.stdin.write(json.dumps(dict(action=action,**kwargs))+'\n');manager.stdin.flush()
def reply():return json.loads(line(manager,100))
def command(action,**kwargs):send(action,**kwargs);return reply()
def ok(action,**kwargs):
 r=command(action,**kwargs);assert r['ok'],r;return r['value']
def record(name,passed,detail):
 results.append(dict(test=name,passed=bool(passed),detail=detail));print(('PASS ' if passed else 'FAIL ')+name,flush=True)
def wait_until(test,timeout=15):
 end=time.monotonic()+timeout
 while time.monotonic()<end:
  if test():return True
  time.sleep(.03)
 return False
def port_closed(port):
 with socket.socket() as s:s.settimeout(.15);return s.connect_ex(('127.0.0.1',port))!=0
def db_session(query):
 p=subprocess.Popen(['/opt/homebrew/opt/mariadb@11.8/bin/mariadb',f'--defaults-file={ROOT}/config/client.cnf','--batch','--skip-column-names','--unbuffered'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,bufsize=1)
 clients.append(p);p.stdin.write(query+"; SELECT 'SESSION_READY';\n");p.stdin.flush();assert line(p,10).strip()=='SESSION_READY';return p
def close_client(p,query='ROLLBACK'):
 if p.poll() is None:
  try:p.stdin.write(query+'; quit\n');p.stdin.flush();p.wait(timeout=8)
  except (BrokenPipeError,subprocess.TimeoutExpired):p.terminate();p.wait(timeout=8)
def processes():
 rows=[]
 for l in subprocess.check_output(['/bin/ps','axww','-o','pid=,ppid=,command='],text=True).splitlines():
  v=l.strip().split(None,2)
  if len(v)==3:rows.append((int(v[0]),int(v[1]),v[2]))
 return rows
def tar_processes():return [(pid,ppid,cmd) for pid,ppid,cmd in processes() if (cmd.startswith('/usr/bin/tar ') or cmd.startswith('tar ') or cmd.startswith('bsdtar ')) and str(ROOT/'www') in cmd]
def quit_manager():
 if manager and manager.poll() is None:ok('quit');manager.wait(timeout=45)
def normalize_services():
 for i in [0,1,2]:ok('start',index=i)
try:
 start();ok('sql',value='CREATE DATABASE sandbox_recovery; CREATE TABLE sandbox_recovery.items(id INT PRIMARY KEY, value LONGTEXT) ENGINE=InnoDB; INSERT INTO sandbox_recovery.items VALUES(1,"committed");')
 # A held table lock keeps the backup paused long enough for deterministic recovery injection.
 lock=db_session('LOCK TABLES sandbox_recovery.items WRITE')
 send('backup',value='sandbox_recovery');assert wait_until(lambda:port_closed(8741))
 config=ROOT/'config/php-fpm.conf';saved=config.read_text();config.write_text(saved+'\ninvalid_recovery_test_directive=yes\n')
 close_client(lock,'UNLOCK TABLES');r=reply();state=ok('status')
 record('Caddy recovery attempted after PHP restart fails',not r['ok'] and state==[True,False,True],{'state':state,'error':r.get('error')})
 config.write_text(saved);normalize_services()
 lock=db_session('LOCK TABLES sandbox_recovery.items WRITE')
 send('backup',value='sandbox_recovery');assert wait_until(lambda:port_closed(8741))
 config.write_text(saved+'\ninvalid_recovery_test_directive=yes\n')
 blocker=socket.socket();blocker.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);blocker.bind(('127.0.0.1',8741));blocker.listen()
 close_client(lock,'UNLOCK TABLES');r=reply()
 record('Both recovery failures are reported',not r['ok'] and 'PHP-FPM' in r.get('error','') and 'Caddy' in r.get('error',''),{'error':r.get('error')})
 record('Recovery never terminates a foreign listener',blocker.getsockname()[1]==8741,'The test-owned occupied port remains open.')
 record('Completed backup path survives recovery failure',not r['ok'] and 'Verified backup is available at ' in r.get('error',''),{'error':r.get('error')})
 blocker.close();config.write_text(saved);normalize_services()
 for php,web in [(False,False),(True,False),(False,True),(True,True)]:
  for i,wanted in [(1,php),(2,web)]:ok('start' if wanted else 'stop',index=i)
  published=ok('backup',value='sandbox_recovery')
  record(f'Backup preserves mixed state PHP={php} Caddy={web}',ok('status')==[True,php,web],{'published':Path(published).name})
 normalize_services()
 socket_path=ROOT/'run/php.sock';moved_socket=ROOT/'run/recovery-php.sock'
 php_before={pid for pid,_,cmd in processes() if 'php-fpm' in cmd and str(ROOT/'config/php-fpm.conf') in cmd}
 socket_path.rename(moved_socket)
 try:
  r=command('start',index=1)
  php_after={pid for pid,_,cmd in processes() if 'php-fpm' in cmd and str(ROOT/'config/php-fpm.conf') in cmd}
  record('Start never restarts a live unready service',not r['ok'] and php_before==php_after,{'error':r.get('error'),'same_owned_pids':php_before==php_after})
 finally:
  if not socket_path.exists():moved_socket.rename(socket_path)
  else:moved_socket.unlink()
 # Actual file writes fail with EFBIG/SIGXFSZ; no disk is filled.
 ok('sql',value='INSERT INTO sandbox_recovery.items VALUES(2,REPEAT("x",200000));')
 before={p.name for p in (ROOT/'backups').iterdir()}
 ok('file_limit',bytes=65536);r=command('backup',value='sandbox_recovery');ok('file_limit',bytes=2**63-1)
 after={p.name for p in (ROOT/'backups').iterdir()}
 record('Capacity failure restores selected services',not r['ok'] and ok('status')==[True,True,True],{'error':r.get('error')})
 record('Capacity failure leaves no ordinary partial backup',not any(not name.startswith('.dammp-incomplete-') for name in after-before),{'new_folders':sorted(after-before)})
 quit_manager();start()  # Do not carry the artificial limit into later child-service tests.
 # Block only this new backup's output FIFO; no disk filling or timing-sensitive large file.
 lock=db_session('LOCK TABLES sandbox_recovery.items WRITE')
 before={p.name for p in (ROOT/'backups').iterdir()}
 send('backup',value='sandbox_recovery');assert wait_until(lambda:port_closed(8741))
 stage=[p for p in (ROOT/'backups').iterdir() if p.name not in before];assert len(stage)==1
 os.mkfifo(stage[0]/'site.tar.gz',0o600);close_client(lock,'UNLOCK TABLES')
 if not wait_until(lambda:bool(tar_processes()),30):
  r=reply();raise RuntimeError('Archive helper was not observed: '+str(r))
 owned=tar_processes();rows=processes();descendants={manager.pid}
 for _ in rows:
  expanded=descendants | {pid for pid,parent,_ in rows if parent in descendants}
  if expanded==descendants:break
  descendants=expanded
 assert owned and all(pid in descendants for pid,_,_ in owned)
 owned_commands={pid:cmd for pid,_,cmd in owned}
 crash_tx=db_session('START TRANSACTION; INSERT INTO sandbox_recovery.items VALUES(6,"manager-crash-uncommitted")')
 manager.kill();manager.wait(timeout=5)
 assert wait_until(lambda:all(port_closed(p) for p in [3307,8741,8742]),20)
 close_client(crash_tx)
 time.sleep(.5);remaining=tar_processes()
 record('Manager crash stops its active archive helper',not remaining,{'orphaned_helpers':len(remaining)})
 for pid,_,cmd in remaining:
  assert owned_commands.get(pid)==cmd,'Refusing to signal an unverified helper'
  if any(p==pid and c==cmd for p,_,c in processes()):os.kill(pid,signal.SIGTERM)
 assert wait_until(lambda:not tar_processes(),10)
 start()
 record('Manager crash rolls back the open transaction',ok('sql',value='SELECT COUNT(*) FROM sandbox_recovery.items WHERE id=6;').strip()=='0','Committed sentinel is preserved after guardian shutdown.')
 partial=[p.name for p in (ROOT/'backups').iterdir() if p.is_dir() and not (p/'manifest.json').exists()]
 record('Interrupted backup is visibly marked incomplete',bool(partial) and all(p.startswith('.dammp-incomplete-') for p in partial),{'partial_folders':partial})
 for name in partial:
  result=command('restore',value=str(ROOT/'backups'/name))
  record('Incomplete backup restore rejected '+name,not result['ok'],{'error':result.get('error')})
 if not args.baseline:
  record('Interrupted backup notice is visible',bool(ok('notice')),'Startup notice reports reserved incomplete folders without deleting them.')
  staged=ROOT/'backups/.dammp-incomplete-manifest-ready';shutil.copytree(published,staged)
  databases=ok('sql',value='SHOW DATABASES;');r=command('restore',value=str(staged))
  record('Unpublished valid manifest cannot be restored',not r['ok'] and 'incomplete' in r.get('error','').lower() and ok('sql',value='SHOW DATABASES;')==databases,'Reserved staging folder is rejected before import.')
 # Snapshot consistency: an open transaction is excluded and remains uncommitted.
 tx=db_session('START TRANSACTION; INSERT INTO sandbox_recovery.items VALUES(3,"uncommitted")')
 backup=ok('backup',value='sandbox_recovery');restored=ok('restore',value=backup)
 record('Backup excludes open uncommitted transaction',ok('sql',value=f'SELECT COUNT(*) FROM `{restored}`.items WHERE id=3;').strip()=='0','Disposable snapshot excludes uncommitted row.')
 close_client(tx)
 # Graceful shutdown rolls back open writes; committed data survives restart.
 tx=db_session('START TRANSACTION; INSERT INTO sandbox_recovery.items VALUES(4,"shutdown-uncommitted")')
 sleeper=db_session('DO 0');sleeper.stdin.write('SELECT SLEEP(60);\n');sleeper.stdin.flush()
 assert wait_until(lambda:ok('sql',value="SELECT COUNT(*) FROM information_schema.PROCESSLIST WHERE INFO LIKE 'SELECT SLEEP(60)%';").strip()=='1')
 stopped_at=time.monotonic();ok('stop',index=0)
 record('Graceful shutdown interrupts a long-running query',time.monotonic()-stopped_at<35,{'shutdown_seconds':round(time.monotonic()-stopped_at,2),'query_seconds':60})
 close_client(tx);close_client(sleeper);ok('start',index=0)
 record('Database shutdown rolls back open transaction',ok('sql',value='SELECT COUNT(*) FROM sandbox_recovery.items WHERE id=4;').strip()=='0','No forced kill was requested; committed rows remain.')
 record('Committed data survives database restart',ok('sql',value='SELECT value FROM sandbox_recovery.items WHERE id=1;').strip()=='committed','Synthetic sentinel preserved.')
 tx=db_session('START TRANSACTION; INSERT INTO sandbox_recovery.items VALUES(5,"server-crash-uncommitted")')
 rows=processes();servers=[(pid,parent,cmd) for pid,parent,cmd in rows if cmd.startswith('/opt/homebrew/opt/mariadb@11.8/bin/mariadbd ') and str(ROOT/'config/mariadb.cnf') in cmd]
 assert len(servers)==1
 pid,parent,_=servers[0];assert any(p==parent and pp==manager.pid and '--service-guard' in c for p,pp,c in rows)
 os.kill(pid,signal.SIGKILL);assert wait_until(lambda:port_closed(3307));close_client(tx)
 r=command('start',index=0);readiness=command('sql',value='SELECT value FROM sandbox_recovery.items WHERE id=1;')
 record('Explicit restart waits for a ready database',r['ok'] and readiness['ok'] and readiness['value'].strip()=='committed','Start must not mistake a dying guardian for a ready server.')
 if not readiness['ok']:
  assert wait_until(lambda:not ok('status')[0]);ok('start',index=0)
 record('Owned database crash recovery preserves committed data',ok('sql',value='SELECT value FROM sandbox_recovery.items WHERE id=1;').strip()=='committed','SIGKILL targeted the verified disposable server child only.')
 record('Owned database crash rolls back uncommitted data',ok('sql',value='SELECT COUNT(*) FROM sandbox_recovery.items WHERE id=5;').strip()=='0','InnoDB restart recovered the disposable fixture.')
 quit_manager()
finally:
 for p in clients:close_client(p)
 try:quit_manager()
 except Exception:
  if manager and manager.poll() is None:manager.kill();manager.wait(timeout=5)
 record('Real databases and backups unchanged',all(fingerprint(Path(p))==h for p,h in protected.items()),'Before/after file-content fingerprints match.')
 (OUT/('baseline.json' if args.baseline else 'results.json')).write_text(json.dumps({'home':str(HOME),'tests':results},indent=2))
 print('Evidence:',OUT,flush=True)
 if not args.keep and manager and manager.poll() is not None and not tar_processes() and all(port_closed(p) for p in [3307,8741,8742]):
  assert (HOME/'.dammp-recovery-test').read_text()=='disposable-only';shutil.rmtree(HOME)
if not args.baseline and not all(r['passed'] for r in results):raise SystemExit(1)
