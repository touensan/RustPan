# 构建 RustPan

只想安装网站，请直接看[宝塔教程](baota.md)。下面适合需要修改代码、复核依赖或制作自己安装包的开发者。

## 依赖和结构

- `src/` 包含 Rust 服务、访问控制、文件存储和审核。`database/` 是初始化结构与空白站点种子。`migrations/` 为 SQLx 迁移，编号允许不连续。
- `frontend/` 的管理页面在 `/admin/`，门户资源在 `/portal/`。两次构建共用一个输出目录，先构建后台再构建门户。
- `deploy/rustsite.json` 指定主程序和存活检查路径。`deploy/package.py` 从明确的输入生成标准 ZIP 和 SHA-256 清单。
- `tools/` 放置可选的声音分类、转录与实验工具。普通安装只用 ZIP 中的本机 Whisper，无需运行这些服务或另装模型。

本版使用 Linux x86_64、Rust 1.98.1、musl-gcc、Node.js 22、npm 和 Python 3。依赖版本由 `Cargo.lock` 与 `frontend/package-lock.json` 固定。准备包含 C 编译器和 musl 工具链的构建环境，进入仓库根目录执行。

```sh
rustup target add x86_64-unknown-linux-musl
CC_x86_64_unknown_linux_musl=musl-gcc cargo build --locked --release --target x86_64-unknown-linux-musl
(
  cd frontend
  npm ci
  node --test tests/*.test.cjs
  npm run build:prod
  npx --no-install vite build --config vite.portal.config.ts
)
```

保留 `frontend/.env.production` 中的 `/api` 路径和生产模式设置。不要把秘密写进 `VITE_` 变量，它们会进入网页。

## 本机开发

建立独立的空 MySQL 数据库和专用用户。在仓库根目录把 `.env.example` 复制为 `.env`，设定 `APP_URL=http://127.0.0.1:8000` 和另外四项安装值。`.env` 的特殊字符应按 dotenv 语法正确引用。不要提交实际配置。

```sh
mkdir -p public/admin
cp -R frontend/dist/. public/admin/
./target/x86_64-unknown-linux-musl/release/rustpan
```

从同一工作目录启动，先访问 `http://127.0.0.1:8000/api/health` 确认就绪，再访问 `http://127.0.0.1:8000/admin/login`。初装后移除 `ADMIN_INITIAL_PASSWORD` 并重启。独立启动默认保存在 `runtime/` 中，面板则注入 `DATA_DIR` 与 `BIND_ADDR`。设置了 `DATA_DIR` 时，服务读取进程环境，不加载工作目录的 `.env`。

## 配置语音组件

从 [v0.1.0 发布页](https://github.com/touensan/RustPan/releases/tag/v0.1.0) 获取网盘 ZIP 和 `SHA256SUMS`，在独立下载目录校验 `sha256sum -c SHA256SUMS` 后，把 ZIP 里的 `asr/` 解压到仓库根目录。不需要正式站点的任何文件。程序和打包脚本会复核以下 SHA-256。

| 文件 | 来源 | SHA-256 |
| --- | --- | --- |
| `asr/whisper-cli` | [whisper.cpp v1.9.1](https://github.com/ggml-org/whisper.cpp/tree/v1.9.1)，CPU 静态程序 | `d88d69f26a5673144c12ef111da85a29072d1070c0d2fb5aeed421809ac10ef4` |
| `asr/ggml-base.bin` | [Whisper base 多语言 GGML 模型](https://huggingface.co/ggerganov/whisper.cpp/blob/main/ggml-base.bin) | `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe` |

也可从上游自行构建 `whisper-cli`。独立构建通常会产生不同的文件摘要。评估和验证自己的二进制与模型后，同时更新 `src/install.rs` 和 `deploy/package.py` 的摘要，再重新构建网盘。请保留对应许可，勿关闭校验。没有 `asr/` 时可以开发网页和基本文件功能，但不会启用随包语音识别。

管理器将非入口文件解压为只读程序资源。RustPan 校验后将语音引擎放到 `DATA_DIR/bin` 并设置执行权限，模型仍在发布目录。使用禁止执行的数据挂载时请先调整运行环境。语音工具运行在本机，系统需要 `nice` 和 `prlimit`，扩展解码需 `ffprobe` 与 `ffmpeg`。

## 生成安装包

请使用干净的前端构建目录。输出目录不要放置已有同名 ZIP。

```sh
python3 deploy/package.py \
  --server target/x86_64-unknown-linux-musl/release/rustpan \
  --web frontend/dist \
  --audio asr \
  --output dist
(cd dist && sha256sum -c SHA256SUMS)
```

输出 `dist/rustpan-linux-x86_64.zip` 和 `dist/SHA256SUMS`。启动后 `/health/live` 在初次建表期间返回 202，正常运行返回 200。只有 `/api/health` 返回 200 且 `data.status` 为 `ok`，才可进行业务操作。首次验证请用隔离空库和全新的数据目录。

## 审核选项

基础提示在 [pan_moderation_policy.txt](../src/pan_moderation_policy.txt)。新站默认不向外部模型发送材料。由管理员选择是否配置外部服务。可选 `RUSTPAN_BLOCK_QR=true` 启用本地二维码拦截，`RUSTPAN_CLAMAV=true` 需要自行安装 `clamscan` 并维护病毒库。缺少工具或识别范围有限时，请结合检测记录人工复核。
