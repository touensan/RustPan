<p align="center">
  <img src="frontend/public/whiteyun.svg" width="72" alt="白云Rust外链网盘">
</p>

<h1 align="center">白云Rust外链网盘</h1>

**RustPan** 是一套支持商业化运营的开源外链网盘系统，可生成文件、图片、音乐和视频外链。站长可以开通**付费下载**，按月或按年销售**付费空间**套餐，并为上传者和推广者设置收益分成。

文件可以存到本机、**Cloudflare R2** 或其他兼容 S3 的对象存储，也可以通过 WebDAV 网关对接**夸克网盘**。支持 **AI 违规文件审核**，内置离线语音识别，管理员可以查看检测证据、复核文件和处理申诉。

<p align="center">
  <strong><a href="docs/baota.md">宝塔安装图文教程</a></strong> ·
  <strong><a href="https://github.com/touensan/RustPan/releases/latest/download/rustpan-linux-x86_64.zip">下载网盘安装包</a></strong><br>
  <a href="#收费与分成">收费与分成</a> ·
  <a href="#界面预览">界面预览</a> ·
  <a href="LICENSE">MIT 许可</a>
</p>

## 收费与分成

- **付费下载**　单个文件和整组分享可以分别定价。例如，素材站可以给每张原图标价，再给整套图集设一个打包价。买家从已购图集的分享页下载原图时，无需逐张付费。
- **会员与付费空间**　站长可以设置套餐容量、单文件大小上限、有效期和售价，发放套餐或余额兑换码。会员既能单独扩容，也能按现有容量续期。
- **在线收款**　支持站内余额支付。接入易支付 V1 或 V2 后，可按商户已开通的渠道使用支付宝、微信支付。系统确认收款后自动发放下载权限或会员权益，站长可在后台核对订单、补发授权。
- **上传与推广分成**　站长可设置平台费率和推广分成比例。每笔付费下载分别记录上传者、推广者和平台的收入，上传和推广收益计入对应用户的站内余额。

## 外链、存储与审核

- **外链与在线预览**　访客可在线查看图片、文本和 PDF，播放音乐和视频。图片和音视频可生成 HTML、iframe 和 UBB 代码，方便嵌入博客、论坛或其他网站。
- **上传与分享**　支持批量上传、分片续传、离线下载和 ZIP 打包下载。可以把多个文件合并为一个分享链接，设置提取码和有效期。
- **多存储池**　免费用户和付费会员可以使用不同的存储池，分别统计用量。夸克网盘可通过 OpenList 或 quarkdrive-webdav 提供的 WebDAV 服务接入。后台支持将文件从 Cloudflare R2 迁移到夸克网盘，并校验文件完整性。
- **AI 审核违规文件**　可配置多个模型接口，结合站点规则检查文本、图片、PDF、视频抽帧和音频转写内容。违规文件可自动拦截，管理员可查看判定依据、重新检测或人工解封。
- **统计与开放 API**　查看下载排行、流量和存储用量。其他网站或工具可通过 API 查询文件、分片上传、下载和创建打包任务。

## 用宝塔快捷安装 RustPan

**会用宝塔面板安装 WordPress，就能自己搭建 RustPan。** 从应用市场导入网盘安装包，填好域名和管理员密码，管理器会自动创建网站和数据库。整个过程分六步，不用敲命令。

### 第一步　准备服务器

**没有服务器，或者手上的不合适，极力推荐[雨云](https://www.rainyun.com/awa_?s=rustpan)。**

[![雨云新人优惠，RustPan 专属邀请码 awa](docs/assets/rainyun-offer.png)](https://www.rainyun.com/awa_?s=rustpan)

[前往雨云注册](https://www.rainyun.com/awa_?s=rustpan)，邀请码 **`awa`**。注册未满 3 个月并绑定微信的用户可按[活动规则](https://www.rainyun.com/docs/platform/reward/agent)领取首月五折券。这是推广链接，项目方可能获得返佣，适用产品和实际优惠以结算页为准。

在「云服务器 RCS」里选好 Linux 系统，勾选预装宝塔面板。开机后从雨云控制台点「管理面板」，就能进入宝塔。

建议选 Linux x86_64 和独立公网 IPv4。文件存在本机，就给硬盘多留点空间。做软件下载站，还要留意带宽和每月可用流量。[查看选购和建站步骤](docs/baota.md#1-准备一台服务器)

### 第二步　检查宝塔环境，解析域名

在宝塔 Linux 面板 13.x 打开「软件商店 → 已安装」，确认 Nginx 和本机 MySQL 都在运行。

![在宝塔软件商店检查 Nginx 和 MySQL](docs/screenshots/guide-environment.png)

把一个空闲子域名解析到服务器，例如 `pan.example.com`，放行 80、443 端口。**先别在宝塔里建同名网站**，这一步由管理器完成。

### 第三步　安装 Rust 站点管理器

下载 [rustsite.zip](https://github.com/touensan/baiyun-bt-rustsite/releases/latest/download/rustsite.zip)，在「软件商店 → 第三方应用 → 导入插件」上传，不用解压。装好后点「Rust 站点管理」旁边的「设置」。

![在第三方应用导入 rustsite.zip，再点设置](docs/screenshots/guide-import.png)

RustPan 0.1.5 需要管理器 3.3.0 或更高版本。

### 第四步　导入 RustPan 安装包

在管理器上方点「应用市场」。

![在管理器上方打开应用市场](docs/screenshots/panel-start.png)

找到 **RustPan**，点「下载应用包」，在发布页下载 [rustpan-linux-x86_64.zip](https://github.com/touensan/RustPan/releases/latest/download/rustpan-linux-x86_64.zip)。

![在 RustPan 卡片点下载应用包](docs/screenshots/panel-market.png)

回到 RustPan 卡片点「导入安装」，选中刚下载的 ZIP，同样不用解压。

![选择 RustPan 安装包](docs/screenshots/panel-zip.png)

如果中国大陆的服务器从 GitHub 下载缓慢或连接不稳定，可在电脑上通过夸克网盘下载[管理器](https://pan.quark.cn/s/d9a378e2fe28)和[`rustpan-linux-x86_64.zip`](https://pan.quark.cn/s/32cc308ff15c)，再手动上传这两个 ZIP。

### 第五步　填写域名和管理员密码

1. 「网站域名」填刚才解析好的域名，不带 `https://`。
2. 「MySQL」保留「自动创建数据库和账号」。
3. 「admin 密码」新设一个，至少 12 个字符。
4. 核对安装包来源，勾选确认框，点安装按钮。

![填写域名和管理员密码，勾选确认](docs/screenshots/panel-form.png)

管理器 3.1.1 及以上版本默认点「安装并启动」使用 HTTP，也可以勾选申请证书并强制跳转到 HTTPS。HTTP 不加密，建议先启用 HTTPS 再登录。

### 第六步　登录后台

看到「安装完成」后点「打开运营后台」。

![安装完成，打开运营后台](docs/screenshots/panel-done.png)

账号填 **`admin`**，密码填上一步设置的管理员密码，再输入图形验证码。

![RustPan 登录页](docs/screenshots/login.png)

安装包自带前后台、服务端和离线语音模型，无需安装 Rust、Node.js、PHP 或 Redis。[发出第一条外链](docs/baota.md#6-发出第一条外链) · [常见问题](docs/baota.md#9-遇到问题)

### 更新到新版本

RustPan 0.1.5 支持从 0.1.3 及以上版本平滑更新。在管理器「检查更新」里升级，新版先启动并通过检查，再接手新请求，旧版把正在进行的上传和下载处理完再退出，最多等 10 分钟，超时的传输可能需要续传。更新前请先备份。[旧版站点与升级说明](docs/baota.md#8-日常管理与备份)

<details>
<summary>连起来看一遍安装操作</summary>

![从宝塔应用市场安装 RustPan 的操作演示，使用示例面板数据](docs/screenshots/baota-install.gif)

</details>

## 界面预览

**上传文件**　拖入文件或批量选择。需要提取码时先填好再上传。上传成功后，点「文件详情」检查预览，或点「复制交付信息」发送给下载者。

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

- **开通收费**　在「支付配置」中填写自己的易支付商户信息，在「套餐管理」中设置空间套餐，在「付费管理」中设置收费规则。上传者可在「付费收益 → 资源定价」中分别设置文件和分享价格。给分享定价不会自动修改单个文件的价格。
- **文件公开范围**　新站默认把文件存到本机，关闭公众注册和游客上传。普通文件默认公开。设了提取码，文件名仍可能出现在公开列表中。请勿上传数据库备份、密钥或私人资料。
- **启用 AI 审核**　外部模型默认关闭。超级管理员可在「安全审核 → 规则与配置」添加接口、测试模型并启用审核。接入前请确认哪些文件内容会发送给服务商。
- **离线语音识别**　安装包自带 whisper.cpp 和多语言 Whisper base 模型，可在本机抽样转写录音，按你设置的文本规则检查。没装 FFmpeg 时，只能尝试识别 8 MiB 以内的兼容录音，最多取开头 30 秒。抽样结果不能代替人工复核。[了解语音识别与审核](docs/baota.md#7-试用离线语音识别)
- **升级与备份**　升级前先暂停写入，同时备份 MySQL 数据库和插件「运行概况」里显示的数据目录。请把目录中的 `site.key` 与同一时间的数据库备份配对保存。用了对象存储，还要单独备份对象。[查看备份与恢复步骤](docs/baota.md#8-日常管理与备份)

## 开发与许可

服务端基于 [RuoYi Rust BY](https://github.com/touensan/ruoyi-rust-by)，采用 Rust、Axum、SQLx 和 MySQL。前台与后台使用 Vue 3 和 TypeScript。

[开发与构建](docs/build.md) · [安全反馈](SECURITY.md) · [MIT License](LICENSE) · [第三方组件及模型许可](THIRD_PARTY_NOTICES.md)

本仓库的代码按 MIT 许可开源。第三方库、语音模型、字体和品牌素材保留各自的授权与署名。

## 反馈

问题反馈：[wsygxb@qq.com](mailto:wsygxb@qq.com)

<details>
<summary>微信</summary>

<img src="docs/contact/wechat-feedback.jpg" width="240" alt="微信二维码">

</details>
