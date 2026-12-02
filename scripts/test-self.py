#!/usr/bin/env python3
"""Run generated DAMMP tests in a marked, disposable HOME; never uses owner SQL."""
from pathlib import Path
import argparse, errno, hashlib, json, os, shutil, socket, subprocess, tempfile, time

os.umask(0o077)
REPO = Path(__file__).resolve().parent.parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--binary', type=Path, default=REPO / 'work/build-v064/release/dammp')
parser.add_argument('--release-suites', action='store_true')
args = parser.parse_args()
ports = (3307, 8741, 8742)

def stopped():
    for port in ports:
        with socket.socket() as sock:
            sock.settimeout(.2)
            code = sock.connect_ex(('127.0.0.1', port))
            if code == 0:
                return False
            if code != errno.ECONNREFUSED:
                raise RuntimeError('Cannot verify local ports; run with local socket permission. No normal services will be stopped.')
    return True

def digest(path):
    result = hashlib.sha256()
    for entry in sorted(path.rglob('*')) if path.is_dir() else [path]:
        if entry.is_file() and not entry.is_symlink():
            result.update(str(entry.relative_to(path) if path.is_dir() else entry.name).encode())
            with entry.open('rb') as stream:
                for block in iter(lambda: stream.read(1048576), b''):
                    result.update(block)
    return result.hexdigest()

if not stopped():
    raise SystemExit('Close normal DAMMP services first; no services were stopped by this runner.')
binary = args.binary.resolve(strict=True)
bundle = Path('/Applications/DAMMP.app/Contents/Resources/phpmyadmin-vendor.tar.gz')
assert hashlib.sha256(bundle.read_bytes()).hexdigest() == (REPO / 'components/phpmyadmin/vendor-bundle.sha256').read_text().strip()
normal = Path.home() / 'Library/Application Support/Dillon Local Stack'
protected = [normal / p for p in ('data', 'backups', 'config/credentials.json', 'phpmyadmin/config.inc.php')]
before = {str(p): digest(p) for p in protected}
out = REPO / 'work/testing-v064'
out.mkdir(parents=True, exist_ok=True)
home = Path(tempfile.mkdtemp(prefix='dammp64-', dir='/private/tmp'))
os.chmod(home, 0o700)
(home / '.dammp-self-test').write_text('disposable-only')
env = os.environ.copy()
env.update(HOME=str(home), DAMMP_VENDOR_BUNDLE=str(bundle))
results = []
child = None
try:
    suites = [('self-test', ['self-test'])]
    if args.release_suites:
        fixture = home / 'generated-supplied.sql'
        fixture.write_text(''.join(f'CREATE TABLE sample_{i}(id INT PRIMARY KEY); INSERT INTO sample_{i} VALUES({i});\n' for i in range(3)))
        suites += [('supplied-fixture-compatibility', ['self-test', str(fixture)])]
        suites += [(name, [name]) for name in ('health-test', 'control-test', 'security-test', 'crash-test')]
    for suite, command in suites:
        with (out / f'{suite}.log').open('w') as log:
            child = subprocess.Popen([str(binary), *command], env=env, stdout=log, stderr=subprocess.STDOUT)
            try:
                code = child.wait(timeout=300)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
                raise RuntimeError(f'{suite} timed out; inspect private test log')
        results.append({'suite': suite, 'passed': code == 0})
        assert code == 0, f'{suite} failed; inspect {out / (suite + ".log")}'
        print('PASS:', suite, flush=True)
    generated = json.loads((home / 'self-test-result.json').read_text())
    assert len(generated) == 8 and all(row['passed'] for row in generated)
    (out / 'generated-results.json').write_text(json.dumps(generated, indent=2))
finally:
    if child is not None and child.poll() is None:
        child.kill()
        child.wait()
    for _ in range(150):
        if stopped():
            break
        time.sleep(.1)
    after = {str(p): digest(p) for p in protected}
    (out / 'results.json').write_text(json.dumps({'suites': results, 'protected_contents_unchanged': before == after, 'services_stopped': stopped()}, indent=2))
    assert before == after, 'Protected contents changed; retained disposable runtime for inspection'
    assert stopped(), 'Owned test services did not exit; disposable runtime retained'
    assert home.parent == Path('/private/tmp') and home.name.startswith('dammp64-') and (home / '.dammp-self-test').read_text() == 'disposable-only'
    shutil.rmtree(home)
print('PASS: normal data, backups, credentials and configuration unchanged; disposable runtime removed')
