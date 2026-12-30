<p align="center">
  <img src="frontend/public/whiteyun.svg" width="72" alt="白云Rust外链网盘">
</p>

<h1 align="center">白云Rust外链网盘</h1>

用 **RustPan** 搭建自己的文件分享站。给 WordPress 文章配图，上传图片后就能复制外链。给读者发文档或录音，可以分享在线预览页，也可以加上提取码。

<p align="center">
  <strong><a href="docs/baota.md">宝塔安装图文教程</a></strong> ·
  <strong><a href="https://github.com/touensan/RustPan/releases/latest/download/rustpan-linux-x86_64.zip">下载网盘安装包</a></strong><br>
  <a href="#界面预览">界面预览</a> ·
  <a href="#使用须知">使用须知</a> ·
  <a href="LICENSE">MIT 许可</a>
</p>

## 雨云服务器 · 新人首月五折

[![雨云新人优惠，邀请码 awa，点击进入专属注册页](docs/assets/rainyun-offer.png)](https://www.rainyun.com/awa_?s=rustpan)

**[通过 RustPan 专属入口注册雨云](https://www.rainyun.com/awa_?s=rustpan)**　邀请码 **`awa`**（推广链接，适用产品和折扣以雨云活动及结算页面为准）。

## 用宝塔安装 RustPan

准备一个空闲子域名，给网盘单独建一个空的 MySQL 数据库。**先别在宝塔里建同名网站**，插件会自动建站。

安装包适用于 **Linux x86_64**，包含网页、后台、服务端和离线语音模型。两个 ZIP 都不用解压，也无需安装 Rust、Node.js、PHP 或 Redis。

1. **导入管理插件**　进入宝塔「软件商店 → 第三方应用 → 导入插件」，上传 [白云 Rust 站点管理插件（rustsite.zip）](https://github.com/touensan/baiyun-bt-rustsite/releases/download/v2.6.0/rustsite.zip)。
2. **上传网盘安装包**　打开「Rust 站点管理」，点「添加站点」，填写域名。选择「上传发布包」，上传 [RustPan 安装包](https://github.com/touensan/RustPan/releases/latest/download/rustpan-linux-x86_64.zip)，点「识别程序」。识别出两个程序时，运行文件选 `rustpan`，网站内容选「由 Rust 提供页面与接口」。
3. **填写配置并启动**　展开「运行参数」，按[图示](docs/baota.md#4-填写五项环境变量)填好站点地址、数据库名、数据库用户名、数据库密码和初始管理员密码。点「创建并启动」，等待程序自动建表。
4. **开启 HTTPS 并登录**　给域名配好 SSL 证书，打开 `https://你的域名/admin/login`，用 `admin` 和刚设置的管理员密码登录。登录成功后，回到插件里移除 `ADMIN_INITIAL_PASSWORD` 这一行，点「保存并重启」。

![用白云 Rust 站点管理插件安装 RustPan 的操作动图](docs/screenshots/baota-install.gif)

动图使用插件 2.6.0 的实际界面和示例数据。想对照截图逐项填写，或排查启动、上传问题，请看[分步教程与常见问题](docs/baota.md)。

## 界面预览

**上传文件**　拖入文件或批量选择。需要提取码时先填好再上传。上传成功后，点「文件详情」检查预览，或点「复制交付信息」分享给朋友。

![白云Rust外链网盘后台上传成功](docs/screenshots/upload-done.png)

**外链与在线预览**　访客打开分享页就能预览图片。分享原图时，在「文件外链」里复制下载链接。要把图片放进博客，切到「代码调用」，复制「HTML 嵌入」里的代码。

![访客查看公开图片和外链](docs/screenshots/detail.png)

**管理文件**　按文件名或检测状态查找文件，批量修改访问权限，或从回收站恢复误删的文件。

![后台管理自己的文件](docs/screenshots/files.png)

<details>
<summary>展开查看公开文件列表、手机页面和提取码下载页</summary>

![公开文件列表](docs/screenshots/home.png)

<img src="docs/screenshots/mobile.png" width="320" alt="手机浏览公开文件">

![提取码保护的下载页](docs/screenshots/access-code.png)

</details>

## 使用须知

- **文件公开范围**　新站默认把文件存到本机，关闭公众注册和游客上传。普通文件默认公开。设了提取码，文件名仍可能出现在公开列表中。请勿上传数据库备份、密钥或私人资料。
- **离线语音识别**　安装包自带 whisper.cpp 和多语言 Whisper base 模型，可在本机抽样转写录音，按你设置的文本规则检查。没装 FFmpeg 时，只能尝试识别 8 MiB 以内的兼容录音，最多取开头 30 秒。抽样结果不能代替人工复核。[了解语音识别与审核](docs/baota.md#7-试用离线语音识别)
- **按需配置**　外部 AI 默认关闭，审核规则可在后台添加。邮件、支付、第三方登录和云存储都可以等需要时再配置。
- **升级与备份**　升级前先暂停写入，同时备份 MySQL 数据库和插件「运行概况」里显示的数据目录。请把目录中的 `site.key` 与同一时间的数据库备份配对保存。用了对象存储，还要单独备份对象。[查看备份与恢复步骤](docs/baota.md#8-日常管理与备份)

## 开发与许可

服务端基于 [RuoYi Rust BY](https://github.com/touensan/ruoyi-rust-by)，采用 Rust、Axum、SQLx 和 MySQL。前台与后台使用 Vue 3 和 TypeScript。

[开发与构建](docs/build.md) · [安全反馈](SECURITY.md) · [MIT License](LICENSE) · [第三方组件及模型许可](THIRD_PARTY_NOTICES.md)

本仓库的代码按 MIT 许可开源。第三方库、语音模型、字体和品牌素材保留各自的授权与署名。
