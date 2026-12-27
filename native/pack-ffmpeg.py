"""Package only FFmpeg's transitive native libraries. Run on the Linux build host."""
from io import BytesIO
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile, ZIP_DEFLATED

folder = Path(sys.argv[1])
abi = folder.name
prefix = f'jni/{abi}/'
out = folder.parents[1]
app = folder / 'libffmpeg.so'
with ZipFile(out/'ffmpeg.aar') as bundle, ZipFile(out/'library.aar') as companion:
    app.write_bytes(bundle.read(prefix+'libffmpeg.so'))
    media = ZipFile(BytesIO(bundle.read(prefix+'libffmpeg.zip.so')))
    support = ZipFile(BytesIO(companion.read(prefix+'libpython.zip.so')))

# These are supplied by Android or by the NDK runtime in the APK.
seen = {'libc.so', 'libm.so', 'libdl.so', 'liblog.so', 'libandroid.so',
        'libc++_shared.so', 'libz.so', 'libmediandk.so', 'libOpenSLES.so'}
def dependencies(path):
    elf = subprocess.check_output(['readelf','-d',str(path)], text=True)
    return re.findall(r'\(NEEDED\).*?\[([^]]+)\]', elf)

todo = dependencies(app)
with TemporaryDirectory() as scratch, ZipFile(folder/'libffmpeg.zip.so','w',compression=ZIP_DEFLATED, compresslevel=4) as target:
    while todo:
        name = todo.pop()
        if name in seen:
            continue
        seen.add(name)
        assert Path(name).name == name and name.startswith('lib') and 'python' not in name
        src = 'usr/lib/'+name
        archive = media if src in media.namelist() else support
        blob = archive.read(src)
        # Resolve SONAME symlinks on the host. Android only needs the loader's requested name.
        for _ in range(8):
            if blob.startswith(b'\x7fELF'):
                break
            blob = archive.read('usr/lib/'+Path(blob.decode()).name)
        assert blob.startswith(b'\x7fELF'), name
        path = Path(scratch)/name
        path.write_bytes(blob)
        todo.extend(dependencies(path))
        target.writestr(src,blob)
