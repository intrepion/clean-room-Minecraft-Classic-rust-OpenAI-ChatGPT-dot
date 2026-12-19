"""Inspect the actual native entries from an Android APK, not build inputs."""
import pathlib
import subprocess
import sys
import tempfile
import zipfile

PAGE = 16_384
ENTRIES = {f"lib/{abi}/libochre_android.so" for abi in ("arm64-v8a", "x86_64")}


def verify_headers(headers):
    loads, relros = [], []
    for row in headers.splitlines():
        fields = row.split()
        if not fields or fields[0] not in ("LOAD", "GNU_RELRO"):
            continue
        start = int(fields[2], 16)
        end = start + int(fields[5], 16)
        if fields[0] == "LOAD":
            if int(fields[-1], 16) < PAGE or int(fields[1], 16) % PAGE != start % PAGE:
                raise ValueError("ELF load segment is not 16 KiB aligned")
            loads.append((start, end))
        else:
            relros.append((start, end))
    if not loads:
        raise ValueError("ELF contains no load segments")
    for start, end in relros:
        if end % PAGE and not any(low <= start and end == high for low, high in loads):
            raise ValueError("ELF has an unaligned RELRO end followed by loadable data")


def verify(apk, readelf):
    with zipfile.ZipFile(apk) as archive, tempfile.TemporaryDirectory() as temp:
        libraries = [i for i in archive.infolist() if i.filename.endswith(".so")]
        if len(libraries) != len(ENTRIES) or {i.filename for i in libraries} != ENTRIES:
            raise ValueError("APK does not contain exactly the two expected JNI libraries")
        native = pathlib.Path(temp) / "lib.so"
        for library in libraries:
            if library.compress_type != zipfile.ZIP_STORED:
                raise ValueError(f"APK entry is compressed: {library.filename}")
            native.write_bytes(archive.read(library))
            headers = subprocess.check_output([readelf, "-Wl", native], text=True, timeout=15)
            verify_headers(headers)
            print(f"{library.filename}: 16 KiB ELF alignment verified")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("Usage: verify-android-apk.py APK LLVM_READELF")
    verify(*sys.argv[1:])
