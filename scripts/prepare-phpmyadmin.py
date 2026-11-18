#!/usr/bin/env python3
"""Build a deterministic private vendor overlay from the reviewed Composer lock."""
from pathlib import Path
import gzip, hashlib, io, os, re, shutil, subprocess, sys, tarfile

root = Path(__file__).resolve().parent.parent
component = root / 'components/phpmyadmin'
work = root / 'work'
composer = os.environ.get('COMPOSER_BIN') or shutil.which('composer')
if not composer:
    raise SystemExit('Composer is required to prepare the pinned phpMyAdmin libraries.')
environment = os.environ.copy()
environment.update(COMPOSER_HOME=str(work/'composer-home'), COMPOSER_CACHE_DIR=str(work/'composer-cache'))
subprocess.run(['/opt/homebrew/opt/php/bin/php', composer, 'install', '--working-dir='+str(component), '--no-dev', '--no-plugins', '--no-scripts', '--prefer-dist', '--no-interaction', '--no-progress'], env=environment, check=True)
work.mkdir(exist_ok=True)
archive = work/'phpmyadmin-vendor.tar.gz'
with archive.open('wb') as output:
    with gzip.GzipFile(filename='', fileobj=output, mode='wb', mtime=0) as compressed:
        with tarfile.open(fileobj=compressed, mode='w|', format=tarfile.PAX_FORMAT) as tar:
            for path in sorted((component/'vendor').rglob('*')):
                if path.is_symlink(): raise SystemExit('Unexpected link in vendor bundle: '+str(path))
                info=tarfile.TarInfo(str(path.relative_to(component)))
                info.uid=info.gid=0;info.uname=info.gname='';info.mtime=0
                if path.is_dir(): info.type=tarfile.DIRTYPE;info.mode=0o700;tar.addfile(info)
                elif path.is_file():
                    # Composer stamps the enclosing Git revision into its generated
                    # root-package inventory. Normalize only our root metadata so a
                    # subsequent DAMMP commit cannot change this pinned bundle.
                    if path.relative_to(component).as_posix() == 'vendor/composer/installed.php':
                        text=path.read_text()
                        def stable(match):
                            block=match.group(0)
                            for key,value in [('pretty_version',"'1.0.0'"),('version',"'1.0.0.0'"),('reference','null')]:
                                block=re.sub(r"('"+key+r"' => )(?:'[^']*'|NULL|null)",lambda m:m.group(1)+value,block)
                            return block
                        for key in ['root','dammp/phpmyadmin-runtime']:
                            text,n=re.subn(r"'"+re.escape(key)+r"' => array\(.*?\n    [ ]*\),",stable,text,count=1,flags=re.S)
                            if n!=1: raise SystemExit('Unexpected Composer root metadata format')
                        content=text.encode();info.size=len(content);info.mode=0o600
                        tar.addfile(info,io.BytesIO(content));continue
                    info.size=path.stat().st_size;info.mode=0o700 if path.stat().st_mode & 0o100 else 0o600
                    with path.open('rb') as content: tar.addfile(info,content)
                else: raise SystemExit('Unexpected vendor file type')
digest=hashlib.sha256(archive.read_bytes()).hexdigest()
expected=component/'vendor-bundle.sha256'
if '--record' in sys.argv: expected.write_text(digest+'\n')
if not expected.exists() or expected.read_text().strip()!=digest:
    raise SystemExit('Vendor bundle changed. Review dependencies and record its new digest before packaging.')
print('Verified private phpMyAdmin vendor bundle:', archive, archive.stat().st_size, 'bytes')
