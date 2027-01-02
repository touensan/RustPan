# Third-party notices

- **RuoYi Rust BY** — https://github.com/touensan/ruoyi-rust-by, v0.2.0, MIT. Backend and frontend baseline.

- **RuoYi-Go BY** — https://github.com/touensan/ruoyi-go-by, commit `fbaf4bf964912ed972d51217ecd6f50acef692a6`. Main frontend/API/schema reference. Upstream README declares MIT. This repository's server is newly implemented in Rust.
- **RuoYi-PHP BY** — https://github.com/touensan/ruoyi-php-by, commit `caf414ab0080d5c5982d583f9736249fefbdbb3c`, MIT, copyright 2026 touensan. Reuses its sanitized schema/seed and RuoYi frontend adaptations; no PHP backend runtime or Laravel source is included.
- **RuoYi frontend** — MIT, copyright 2018 RuoYi. Original notice is retained in `frontend/LICENSE`. References: https://gitee.com/y_project/RuoYi-Vue and the Vue 3 TypeScript frontend distributed by RuoYi-Go BY.
- **Qiluo Admin** — https://github.com/chelunfu/qiluo_admin, commit `cf389ed47eba865f0917e9765c798c2bce41bfdf`, MIT, copyright 2024 Open. Architecture reference (Rust/Axum, backend authorization, revocable tokens), not a source-code copy. Its SaaS, WeChat, AI and payment modules are not included.
- **whisper.cpp** — https://github.com/ggml-org/whisper.cpp, release `v1.9.1`, commit `f049fff95a089aa9969deb009cdd4892b3e74916`, MIT. RustPan distributes a CPU-only static `whisper-cli` for local speech recognition. See deploy/asr/ for both MIT notices, also shipped in asr/ in the ZIP.
- **OpenAI Whisper base multilingual model (GGML conversion)** — https://huggingface.co/ggerganov/whisper.cpp, file `ggml-base.bin`, MIT model repository. The redistributed model is 147951465 bytes, SHA-1 `465707469ff3a37a2b9b8d8f89f2f99de7299dac`, SHA-256 `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe`.

- **texture2ddecoder 0.1.2** — https://github.com/neptuwunium/texture2ddecoder, MIT or Apache-2.0. Decodes ETC texture blocks for moderation. Upstream credits the MIT-licensed ETC decoder in Ishotihadus/mikunyan. The build-time paste macro depends on its own MIT or Apache-2.0 grant.
- **rqrr 0.10.1** — https://github.com/WanzenBug/rqrr, (MIT or Apache-2.0) and ISC. Detects and validates QR codes locally. RustPan discards the decoded payload.
- **Inter 4** — https://github.com/rsms/inter, SIL Open Font License 1.1. The Latin subset is bundled as `frontend/src/assets/fonts/inter-latin.woff2`; the license text is `frontend/src/assets/fonts/LICENSE-Inter.txt`.
- **Fluent UI System Icons** — https://github.com/microsoft/fluentui-system-icons, MIT, copyright Microsoft Corporation. Selected 20px outlines are embedded in `frontend/src/icons/line.ts` and `frontend/src/icons/nav.ts`.

Cargo and npm dependencies retain their respective licenses. The repository's MIT license does not replace dependency licenses. Dependency versions are recorded in Cargo.lock and frontend/package-lock.json. No production records, real credentials or private server configuration are included.

Redistributed license texts and package attribution metadata are bundled in `docs/DEPENDENCY_LICENSES.txt`, including target-specific Cargo packages that may not be linked on Linux. For packages whose published archives contain no standalone license file, their published metadata and available README license section are recorded.

Optional audio classification scripts require separate models and runtimes. The release does not bundle YAMNet, TensorFlow Lite, NumPy, FFmpeg or SILK.
