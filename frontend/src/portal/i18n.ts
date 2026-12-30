import { localePrefix, portalHtmlLanguage, portalLocale, type PortalLocale } from './languages'

export { localePrefix, portalLocale, type PortalLocale }

const en: Record<string, string> = {
  首页: 'Home',
  公开文件: 'Public files',
  上传文件: 'Upload',
  'API 文档': 'API docs',
  关于本站: 'About',
  登录: 'Sign in',
  注册: 'Sign up',
  控制台: 'Console',
  文件存储与分享: 'File storage and sharing',
  文件列表: 'Files',
  搜索: 'Search',
  重置: 'Reset',
  查看: 'View',
  复制: 'Copy',
  复制链接: 'Copy link',
  快捷上传: 'Quick upload',
  公益共享存储: 'Public shared storage',
  临时文件: 'Temporary',
  活跃: 'Active',
  '不活跃·待清理': 'Inactive · cleanup candidate',
  长期文件: 'Long-term',
  安全检测: 'Security check',
  返回公开文件列表: 'Back to public files',
  下载: 'Download',
  下载文件: 'Download file',
  预览: 'Preview',
  重新加载预览: 'Reload preview',
  服务条款: 'Terms',
  隐私说明: 'Privacy',
  联系站长: 'Contact',
  重新加载: 'Reload',
  全部类型: 'All types',
  图片: 'Images',
  视频: 'Videos',
  音频: 'Audio',
  文档: 'Documents',
  压缩包: 'Archives',
  其他: 'Other',
  最近上传: 'Newest',
  最早上传: 'Oldest',
  文件从大到小: 'Largest first',
  文件从小到大: 'Smallest first',
  需提取码: 'Access code required',
  付费下载: 'Paid download',
  '上传来源：': 'Uploaded from: ',
  '浏览、预览和下载本站公开分享的文件': 'Browse, preview and download publicly shared files',
  '搜索文件名称、编号或摘要': 'Search file name, ID or digest',
  文件名称: 'File name',
  文件类型: 'File type',
  文件大小: 'File size',
  大小: 'Size',
  检测状态: 'Security status',
  上传时间: 'Uploaded',
  操作: 'Actions',
  '在本站快速选择文件；需要更高带宽时请使用默认高速上传页。': 'Choose a file here, or use the high-speed upload page for more bandwidth.',
  '了解程序、技术栈与免责声明': 'Learn about the software, technology and disclaimer',
  已用: 'Used',
  不活跃: 'Inactive',
  '预计清理：': 'Estimated cleanup: ',
  '增长数据不足；写满时触发': 'Not enough growth data; triggered when full',
  前往: 'Go',
  跳至: 'Jump to',
  个文件: 'files',
  暂无公开文件: 'No public files',
  没有找到匹配的公开文件: 'No matching public files',
  文件暂时加载失败: 'Files could not be loaded',
  检测通过: 'Passed',
  安全: 'Safe',
  待检测: 'Pending scan',
  检测中: 'Scanning',
  可能有风险: 'Potential risk',
  已封禁: 'Blocked',
  待确认: 'Needs review',
  北京时间: 'Beijing time',
  主要导航: 'Main navigation',
  切换深色主题: 'Toggle dark theme',
  切换浅色主题: 'Toggle light theme',
  公开文件排序: 'Public file sorting',
  每页显示数量: 'Items per page',
  跳转页码: 'Page number',
  'RustPan 是由 Rust 驱动的文件存储与分享程序，提供分片上传、在线预览、安全检测和受控下载等能力。': 'RustPan is a Rust-powered file storage and sharing service with multipart uploads, online previews, security scanning, and controlled downloads.',
  文件分享: 'File sharing',
  链接仍会实时校验访问权限: 'Access is checked every time a link is used',
  文件外链: 'File links',
  代码调用: 'Embed code',
  文件详情: 'File details',
  在线链接: 'View link',
  放大查看图片: 'Enlarge image',
  下载链接: 'Download link',
  文件信息: 'File information',
  下载次数: 'Downloads',
  文件状态: 'File status',
  访问范围: 'Access level',
  公开展示: 'Public',
  仅链接访问: 'Link only',
  受限访问: 'Restricted',
  检测描述: 'Scan description',
  风险等级: 'Risk level',
  检测范围: 'Scan coverage',
  检测时间: 'Scanned at',
  语言: 'Language',
  安全检测通过: 'Security check passed',
  安全检测未通过: 'Security check failed',
  历史文件已保留: 'Historical file retained',
  自动分析尚未完成: 'Automated analysis is incomplete',
  '可能有风险，需进一步确认': 'Potential risk; further review required',
  检测结果: 'Scan result',
  检测方式: 'Scan method',
  '（历史记录）': ' (historical record)',
  未发现异常内容: 'No abnormal content found',
  旧站审核记录: 'Legacy-site review record',
  文件检测详情: 'File scan details',
  完整描述: 'Full description',
  查看完整检测描述: 'View full scan description',
  历史保留: 'Historical retention',
  分析未完成: 'Analysis incomplete',
  高风险: 'High risk',
  未记录: 'Not recorded',
  '旧站审核记录显示未发现明确风险；这是历史检测结论，下载或打开前仍请自行确认文件安全。': 'The legacy review found no clear risk. This is a historical result; verify the file before opening or downloading it.',
}

const ja: Record<string, string> = {
  首页: 'ホーム',
  公开文件: '公開ファイル',
  上传文件: 'アップロード',
  'API 文档': 'API ドキュメント',
  关于本站: 'このサイトについて',
  登录: 'ログイン',
  注册: '登録',
  控制台: '管理画面',
  文件存储与分享: 'ファイル保存と共有',
  文件列表: 'ファイル一覧',
  搜索: '検索',
  重置: 'リセット',
  查看: '表示',
  复制: 'コピー',
  复制链接: 'リンクをコピー',
  快捷上传: 'クイックアップロード',
  公益共享存储: '公益共有ストレージ',
  临时文件: '一時ファイル',
  活跃: 'アクティブ',
  '不活跃·待清理': '非アクティブ・削除候補',
  长期文件: '長期ファイル',
  安全检测: 'セキュリティ検査',
  返回公开文件列表: '公開ファイル一覧へ戻る',
  下载: 'ダウンロード',
  下载文件: 'ファイルをダウンロード',
  预览: 'プレビュー',
  重新加载预览: 'プレビューを再読み込み',
  服务条款: '利用規約',
  隐私说明: 'プライバシー',
  联系站长: 'お問い合わせ',
  重新加载: '再読み込み',
  全部类型: 'すべて',
  图片: '画像',
  视频: '動画',
  音频: '音声',
  文档: '文書',
  压缩包: 'アーカイブ',
  其他: 'その他',
  最近上传: '新しい順',
  最早上传: '古い順',
  文件从大到小: 'サイズの大きい順',
  文件从小到大: 'サイズの小さい順',
  需提取码: 'アクセスコード必須',
  付费下载: '有料ダウンロード',
  '上传来源：': 'アップロード元：',
  '浏览、预览和下载本站公开分享的文件': '公開共有ファイルを閲覧、プレビュー、ダウンロード',
  '搜索文件名称、编号或摘要': 'ファイル名、ID、ダイジェストを検索',
  文件名称: 'ファイル名',
  文件类型: 'ファイル形式',
  文件大小: 'ファイルサイズ',
  大小: 'サイズ',
  检测状态: '検査状態',
  上传时间: 'アップロード日時',
  操作: '操作',
  '在本站快速选择文件；需要更高带宽时请使用默认高速上传页。': 'ここでファイルを選択できます。高速回線が必要な場合は高速アップロードページをご利用ください。',
  '了解程序、技术栈与免责声明': 'ソフトウェア、技術、免責事項を見る',
  已用: '使用済み',
  不活跃: '非アクティブ',
  '预计清理：': '削除予測：',
  '增长数据不足；写满时触发': '増加データ不足・満杯時に実行',
  前往: '移動',
  跳至: 'ページ',
  个文件: '件',
  暂无公开文件: '公開ファイルはありません',
  没有找到匹配的公开文件: '一致するファイルはありません',
  文件暂时加载失败: 'ファイルを読み込めませんでした',
  检测通过: '検査済み',
  安全: '安全',
  待检测: '検査待ち',
  检测中: '検査中',
  可能有风险: 'リスクの可能性',
  已封禁: 'ブロック済み',
  待确认: '要確認',
  北京时间: '北京時間',
  主要导航: 'メインナビゲーション',
  切换深色主题: 'ダークテーマに切り替え',
  切换浅色主题: 'ライトテーマに切り替え',
  公开文件排序: '公開ファイルの並び順',
  每页显示数量: '1ページの表示件数',
  跳转页码: 'ページ番号',
  'RustPan 是由 Rust 驱动的文件存储与分享程序，提供分片上传、在线预览、安全检测和受控下载等能力。': 'RustPanはRustで動作するファイル保存・共有サービスで、分割アップロード、オンラインプレビュー、セキュリティ検査、制御されたダウンロードを提供します。',
  文件分享: 'ファイル共有',
  链接仍会实时校验访问权限: 'リンクを開くたびにアクセス権を確認します',
  文件外链: 'ファイルリンク',
  代码调用: '埋め込みコード',
  文件详情: 'ファイル詳細',
  在线链接: '表示リンク',
  放大查看图片: '画像を拡大',
  下载链接: 'ダウンロードリンク',
  文件信息: 'ファイル情報',
  下载次数: 'ダウンロード数',
  文件状态: 'ファイル状態',
  访问范围: '公開範囲',
  公开展示: '一般公開',
  仅链接访问: 'リンク限定',
  受限访问: 'アクセス制限',
  检测描述: '検査内容',
  风险等级: 'リスクレベル',
  检测范围: '検査範囲',
  检测时间: '検査日時',
  语言: '言語',
  安全检测通过: '安全性チェックに合格',
  安全检测未通过: '安全性チェック不合格',
  历史文件已保留: '過去のファイルを保持しています',
  自动分析尚未完成: '自動解析はまだ完了していません',
  '可能有风险，需进一步确认': 'リスクの可能性があり、追加確認が必要です',
  检测结果: '検査結果',
  检测方式: '検査方法',
  '（历史记录）': '（履歴）',
  未发现异常内容: '異常な内容は検出されませんでした',
  旧站审核记录: '旧サイトの審査記録',
  文件检测详情: 'ファイル検査の詳細',
  完整描述: '説明全文',
  查看完整检测描述: '検査内容の全文を表示',
  历史保留: '履歴保持',
  分析未完成: '解析未完了',
  高风险: '高リスク',
  未记录: '記録なし',
  '旧站审核记录显示未发现明确风险；这是历史检测结论，下载或打开前仍请自行确认文件安全。': '旧サイトの審査記録では明確なリスクは確認されていません。過去の検査結果のため、開く前やダウンロード前に安全性をご確認ください。',
}

const messages = portalLocale === 'en' ? en : portalLocale === 'jp' ? ja : {}
const cache = new Map<string, string>()
for (const [source, translated] of Object.entries(messages)) {
  cache.set(source, translated)
  cache.set(translated, translated)
}
export const t = (source: string) => cache.get(source) || source
export function rememberTranslations(sources: string[], translations: string[]) {
  sources.forEach((source, index) => {
    const translated = translations[index]
    if (translated) {
      cache.set(source, translated)
      cache.set(translated, translated)
    }
  })
}
if (typeof window !== 'undefined')
  (
    window as Window & {
      __rustpanRememberTranslations?: typeof rememberTranslations
    }
  ).__rustpanRememberTranslations = rememberTranslations

type Target = {
  node?: Text
  element?: Element
  attribute?: string
  source: string
}
const pending = new Map<string, Target[]>()
let timer: number | undefined
function replaceTarget(target: Target, translated: string) {
  if (translated === target.source) return
  if (target.node && target.node.nodeValue?.trim() === target.source) {
    const next = target.node.nodeValue.replace(target.source, translated)
    if (next !== target.node.nodeValue) target.node.nodeValue = next
  }
  if (target.element && target.attribute && target.element.getAttribute(target.attribute) === target.source) target.element.setAttribute(target.attribute, translated)
}
function queue(target: Target) {
  const translated = cache.get(target.source)
  if (translated) {
    replaceTarget(target, translated)
    return
  }
  if (!/[\p{Script=Han}]/u.test(target.source)) return
  pending.set(target.source, [...(pending.get(target.source) || []), target])
  if (timer === undefined) timer = window.setTimeout(flush, 25)
}
async function flush() {
  timer = undefined
  const sources = [...pending.keys()].slice(0, 50)
  if (!sources.length) return
  const targets = sources.map((source) => pending.get(source) || [])
  sources.forEach((source) => pending.delete(source))
  try {
    const response = await fetch('/api/pan/public/translations', {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        language: portalLocale,
        context: 'portal_interface',
        texts: sources,
      }),
    })
    const body = await response.json()
    const translations: string[] = response.ok && body?.code === 200 && Array.isArray(body?.data?.translations) ? body.data.translations : []
    rememberTranslations(sources, translations)
    targets.forEach((items, index) => {
      const translated = translations[index]
      if (translated) items.forEach((target) => replaceTarget(target, translated))
    })
  } catch {
    /* A later DOM update retries untranslated copy. */
  }
  if (pending.size) timer = window.setTimeout(flush, 25)
}
function translateText(node: Text) {
  const source = node.nodeValue?.trim() || ''
  if (source) queue({ node, source })
}
function translateElement(root: ParentNode) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
  let node: Node | null
  while ((node = walker.nextNode())) translateText(node as Text)
  root.querySelectorAll?.('[placeholder],[aria-label],[title]').forEach((element) => {
    for (const attribute of ['placeholder', 'aria-label', 'title']) {
      const source = element.getAttribute(attribute)?.trim() || ''
      if (source) queue({ element, attribute, source })
    }
  })
}
export function installDocumentTranslations() {
  document.documentElement.lang = portalHtmlLanguage
  document.documentElement.dir = ['ar', 'he', 'fa', 'ur'].includes(portalLocale) ? 'rtl' : 'ltr'
  if (portalLocale === 'zh') return
  translateElement(document.body)
  const title = document.querySelector('title')
  if (title) translateElement(title)
  const observer = new MutationObserver((records) =>
    records.forEach((record) => {
      if (record.type === 'characterData') translateText(record.target as Text)
      else
        record.addedNodes.forEach((node) => {
          if (node.nodeType === Node.ELEMENT_NODE) translateElement(node as Element)
          else if (node.nodeType === Node.TEXT_NODE) translateText(node as Text)
        })
      if (record.type === 'attributes') {
        const element = record.target as Element
        const attribute = record.attributeName || ''
        const source = element.getAttribute(attribute)?.trim() || ''
        if (source) queue({ element, attribute, source })
      }
    }),
  )
  const options: MutationObserverInit = {
    childList: true,
    subtree: true,
    characterData: true,
    attributes: true,
    attributeFilter: ['placeholder', 'aria-label', 'title'],
  }
  observer.observe(document.body, options)
  if (title)
    observer.observe(title, {
      childList: true,
      subtree: true,
      characterData: true,
    })
}
