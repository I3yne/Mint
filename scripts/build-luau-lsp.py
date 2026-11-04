#!/usr/bin/env python3
"""Build luau-lsp 1.70.1 from its immutable release and Luau submodule commits."""
import os, pathlib, shutil, subprocess, sys, urllib.request
ROOT=pathlib.Path(__file__).resolve().parents[1]
TMP=pathlib.Path('/tmp/mint-tool-sources'); TMP.mkdir(exist_ok=True)
LSP='0382dc76ca9b73df3c8e7c9cd85a8dd493cbd0ae'
LUAU='c0e346edd89066b44dca174c9f54ce84c746a540'
source=TMP/f'luau-lsp-{LSP}'
if not source.exists():
    for repo,rev in [('JohnnyMorganz/luau-lsp',LSP),('Roblox/luau',LUAU)]:
        archive=TMP/f'{rev}.tar.gz'
        if not archive.exists(): urllib.request.urlretrieve(f'https://codeload.github.com/{repo}/tar.gz/{rev}',archive)
        subprocess.run(['tar','-xzf',str(archive),'-C',str(TMP)],check=True)
    submodule=source/'luau'
    if submodule.exists(): submodule.rmdir()
    (TMP/f'luau-{LUAU}').rename(submodule)
bootstrap=pathlib.Path('/tmp/mint-bootstrap/python')
cmake=shutil.which('cmake')
if not cmake:
    subprocess.run([sys.executable,'-m','pip','install','--target',str(bootstrap),'cmake'],check=True)
    cmake=str(bootstrap/'cmake/data/bin/cmake')
env={**os.environ,'PYTHONPATH':str(bootstrap)}
build=TMP/'lsp-build'
subprocess.run([cmake,'-S',str(source),'-B',str(build),'-DCMAKE_BUILD_TYPE=Release','-DLSP_WERROR=OFF'],env=env,check=True)
with open(TMP/'luau-lsp-build.log','w') as log:
    subprocess.run([cmake,'--build',str(build),'--target','Luau.LanguageServer.CLI','-j2'],env=env,stdout=log,stderr=subprocess.STDOUT,check=True)
shutil.copy2(build/'luau-lsp',ROOT/'tools/luau-lsp')
(ROOT/'tools/luau-lsp').chmod(0o755)
print(subprocess.check_output([str(ROOT/'tools/luau-lsp'),'--version'],text=True).strip())
