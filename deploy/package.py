"""Build the Linux x86_64 RustSite release from verified, prebuilt inputs."""
import argparse
import hashlib
from pathlib import Path
import shutil
import stat
import zipfile

ROOT = Path(__file__).resolve().parents[1]
ASR = {
    'whisper-cli': 'd88d69f26a5673144c12ef111da85a29072d1070c0d2fb5aeed421809ac10ef4',
    'ggml-base.bin': '60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe',
}


def checksum(path):
    digest = hashlib.sha256()
    with path.open('rb') as src:
        for chunk in iter(lambda: src.read(1024 * 1024), b''):
            digest.update(chunk)
    return digest.hexdigest()


def package(args):
    files = {name: ROOT / name for name in (
        'LICENSE', 'THIRD_PARTY_NOTICES.md', 'frontend/LICENSE',
        'docs/DEPENDENCY_LICENSES.txt',
        'frontend/src/assets/fonts/LICENSE-Inter.txt',
    )}
    files['rustpan'] = args.server
    files['rustsite.json'] = ROOT / 'deploy/rustsite.json'
    for license_name in ('WHISPER_CPP_LICENSE', 'WHISPER_MODEL_LICENSE'):
        files['asr/' + license_name] = ROOT / 'deploy/asr' / license_name
    for name, expected in ASR.items():
        path = args.audio / name
        if checksum(path) != expected:
            raise ValueError(f'语音组件校验失败 {name}')
        files['asr/' + name] = path

    for path in sorted(args.web.rglob('*')):
        relative = path.relative_to(args.web)
        if path.is_symlink() or any(p.startswith('.') for p in relative.parts):
            raise ValueError(f'网页目录含隐藏文件或链接 {path}')
        if path.is_dir():
            continue
        if path.suffix.lower() not in {
            '.html', '.css', '.js', '.png', '.svg', '.webp', '.ico', '.jpg',
            '.jpeg', '.gif', '.ttf', '.woff', '.woff2', '.gz', '.json', '.wasm'
        }:
            raise ValueError(f'未识别的网页资源 {path}')
        files['public/admin/' + relative.as_posix()] = path

    for name in ('public/admin/index.html', 'public/admin/portal/index.html'):
        if name not in files:
            raise ValueError(f'缺少入口 {name}')
    if len(files) > 5000 or sum(f.stat().st_size for f in files.values()) > 512 * 1024**2:
        raise ValueError('超过管理器解包限制')
    args.output.mkdir(parents=True, exist_ok=True)
    target = args.output / 'rustpan-linux-x86_64.zip'
    with zipfile.ZipFile(target, 'x', compression=zipfile.ZIP_DEFLATED) as archive:
        for name, path in sorted(files.items()):
            if path.is_symlink() or not path.is_file():
                raise ValueError(f'只能打包普通文件 {path}')
            entry = zipfile.ZipInfo(name)
            entry.create_system = 3
            mode = 0o755 if name in ('rustpan', 'asr/whisper-cli') else 0o644
            entry.external_attr = (stat.S_IFREG | mode) << 16
            entry.compress_type = zipfile.ZIP_DEFLATED
            with path.open('rb') as src, archive.open(entry, 'w') as dst:
                shutil.copyfileobj(src, dst, 1024 * 1024)
    if target.stat().st_size > 256 * 1024**2:
        raise ValueError('超过管理器上传限制')
    (args.output / 'SHA256SUMS').write_text(f'{checksum(target)}  {target.name}\n', encoding='ascii')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--server', type=Path, required=True, help='RustPan 可执行文件')
    parser.add_argument('--web', type=Path, required=True, help='已构建的前端目录，包含 portal 子目录')
    parser.add_argument('--audio', type=Path, required=True, help='包含 whisper-cli 与 ggml-base.bin 的目录')
    parser.add_argument('--output', type=Path, default=ROOT / 'dist')
    package(parser.parse_args())
