<p align="center"><img src="frontend/public/whiteyun.svg" width="86" alt="白云 whiteyun"></p>

# 白云Rust外链网盘 · RustPan

给自己的博客、网站或社群搭一个文件分享站。上传图片、文档或录音，复制链接就能分享。访客可以在线预览，也可以输入提取码后下载。白云的英文名是 **whiteyun**。

**[宝塔安装图文教程](docs/baota.md) · [下载 Linux x86_64 安装包](https://github.com/touensan/RustPan/releases/latest/download/rustpan-linux-x86_64.zip) · [界面预览](#界面预览) · [MIT 许可](LICENSE)**

## 雨云服务器 · 新人首月五折

[![雨云新人优惠，邀请码 awa，点击进入专属注册页](docs/assets/rainyun-offer.png)](https://www.rainyun.com/awa_?s=rustpan)

**[通过 RustPan 专属入口注册雨云](https://www.rainyun.com/awa_?s=rustpan)**　邀请码 **`awa`**。这是推广链接，适用产品和折扣以雨云活动及结算页面为准。

## 用宝塔搭一个网盘

会用宝塔安装 WordPress，就可以从这里开始。准备一个还没建站的域名和一个独立的空 MySQL 数据库。安装包里有网页、后台、服务端和离线语音模型，无需安装 Rust、Node.js、PHP 或 Redis。

1. 进入宝塔 Linux 面板的「软件商店 → 第三方应用 → 导入插件」，上传 [白云 Rust 站点管理插件](https://github.com/touensan/baiyun-bt-rustsite/releases/download/v2.6.0/rustsite.zip)。
2. 打开插件，点「添加站点 → 上传发布包」。选 [RustPan 网盘 ZIP](https://github.com/touensan/RustPan/releases/latest/download/rustpan-linux-x86_64.zip)，识别后保留 `rustpan` 和「由 Rust 提供页面与接口」。
3. 按[安装教程](docs/baota.md#4-填写五项环境变量)填好站点地址、三项数据库信息和初始管理员密码，点「创建并启动」。程序自动建表。
4. 配好 HTTPS，访问 `https://你的域名/admin/login`。用 `admin` 和自己设置的密码登录，再从插件移除 `ADMIN_INITIAL_PASSWORD`。

![在白云 Rust 站点管理器中安装 RustPan 的八步动图](docs/screenshots/baota-install.gif)

上图用插件 2.6.0 的实际界面、示例站点和发行包识别结果演示。需要停下来看每项怎么填，请看[分步截图及常见问题](docs/baota.md)。

## 界面预览

**上传文件**　拖放或选择多个文件，按需设置提取码。上传完成后可直接打开文件详情或复制交付信息。

![白云Rust外链网盘后台上传成功](docs/screenshots/upload-done.png)

**分享外链**　详情页提供在线预览、下载地址和引用代码。想把图片放进 WordPress 文章时，可复制公开图片外链。请勿把私密文件当成公开图床素材。

![访客查看公开图片和外链](docs/screenshots/detail.png)

**管理文件**　检索与分类、批量修改访问设置、查看审核状态和回收站。管理人员可按权限维护用户、存储和规则。

![后台管理自己的文件](docs/screenshots/files.png)

<details>
<summary>查看公开文件列表、手机页面和提取码</summary>

![公开文件列表](docs/screenshots/home.png)

<img src="docs/screenshots/mobile.png" width="320" alt="手机浏览公开文件">

![提取码保护的下载页](docs/screenshots/access-code.png)

</details>

## 初次使用前请留意

- 新站启用本机存储，默认关闭公众注册和游客上传。普通文件可公开显示，提取码限制取用，文件名可能仍可见。先用不含隐私的小文件试传。
- 安装包带有 whisper.cpp 和多语言 Whisper base 模型，可在本机识别录音并按站长设置的文本规则检查。默认不开启外部 AI。有限检测不能保证文件安全，也不能覆盖整段录音的所有声音。详见[语音识别与审核](docs/baota.md#7-试用离线语音识别)。
- 只有基础通用审核提示，未预置运营站点的自定义名单。邮件、支付、第三方登录与云存储均需自行配置。首次使用可保留默认设置。
- 升级前同时备份 MySQL 和管理器显示的**数据目录**。目录中的 `site.key` 要和数据库配对保管。[备份、升级和恢复](docs/baota.md#8-日常管理与备份)

## 开发与许可

服务端基于 [RuoYi Rust BY](https://github.com/touensan/ruoyi-rust-by)，采用 Rust、Axum、SQLx 和 MySQL。网页与后台使用 Vue 3 和 TypeScript。

[开发与构建](docs/build.md) · [安全反馈](SECURITY.md) · [MIT License](LICENSE) · [第三方组件及模型许可](THIRD_PARTY_NOTICES.md)

本仓库的代码按 MIT 许可开放。第三方库、模型、字体和品牌素材保留各自的授权与署名。
