"""Build the private Linux CPython 3.8 observer from checksum-pinned TensorFlow and NumPy inputs."""
import hashlib
from pathlib import Path, PurePosixPath
import shutil
import sys
from zipfile import ZipFile

# Model and labels are from tensorflow/tflite-support at 5b56ec4d1479d3330d4f18f9a647d4c21d375d00.
# Wheels come from the PyPI CPython 3.8 manylinux2014 x86_64 releases.
CHECKSUMS = {
    "yamnet.tflite": "b8cc7ebd9edf3c16fcd79230e4c105316e8872c51ce447348176f75d6d35d570",
    "labels.txt": "8e1267a120c1932b7273c0d0e0c5529edbb9a35512b437b1c8982baa59047051",
    "LICENSE.tensorflow": "6c3f6ee3067cb3d74ad4e8f2e39da8ffcd4560391a4a228a9a8c3bf872e89a32",
    "runtime.whl": "9f965054467f7890e678943858c6ac76a5197b17f61b48dcbaaba0af41d541a7",
    "numpy.whl": "dd80e219fd4c71fc3699fc1dadac5dcf4fd882bfc6f7ec53d30fa197b8ee22dc",
}
source, target = map(Path, sys.argv[1:])
for name, checksum in CHECKSUMS.items():
    path = source / name
    if hashlib.sha256(path.read_bytes()).hexdigest() != checksum:
        raise ValueError("input checksum mismatch: " + name)
    if path.suffix != ".whl":
        shutil.copyfile(path, target / name)
        continue
    with ZipFile(path) as archive:
        for member in archive.infolist():
            name = PurePosixPath(member.filename)
            if name.is_absolute() or ".." in name.parts:
                raise ValueError("unsafe wheel path")
            if not (name.parts[0] in ("numpy", "numpy.libs", "tflite_runtime") or "LICENSE" in name.name):
                continue
            if member.is_dir() or "tests" in name.parts or name.suffix in (".a", ".pyi", ".h"):
                continue
            destination = target / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            with archive.open(member) as incoming, destination.open("wb") as out:
                shutil.copyfileobj(incoming, out)
