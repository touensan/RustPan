export const portalLanguages = [
  ['zh', '简体中文', 'zh-CN'], ['zh-tw', '繁體中文', 'zh-TW'], ['en', 'English', 'en-US'],
  ['ko', '한국어', 'ko-KR'], ['jp', '日本語', 'ja-JP'], ['fr', 'Français', 'fr-FR'],
  ['it', 'Italiano', 'it-IT'], ['de', 'Deutsch', 'de-DE'], ['ru', 'Русский', 'ru-RU'],
  ['pt', 'Português', 'pt-PT'], ['es', 'Español', 'es-ES'], ['ar', 'العربية', 'ar'],
  ['sv', 'Svenska', 'sv-SE'], ['tr', 'Türkçe', 'tr-TR'], ['uk', 'Українська', 'uk-UA'],
  ['vi', 'Tiếng Việt', 'vi-VN'], ['af', 'Afrikaans', 'af-ZA'], ['sq', 'Shqip', 'sq-AL'],
  ['am', 'አማርኛ', 'am-ET'], ['az', 'Azərbaycanca', 'az-AZ'], ['bn', 'বাংলা', 'bn-BD'],
  ['bs', 'Bosanski', 'bs-BA'], ['bg', 'Български', 'bg-BG'], ['my', 'မြန်မာ', 'my-MM'],
  ['ca', 'Català', 'ca-ES'], ['hr', 'Hrvatski', 'hr-HR'], ['cs', 'Čeština', 'cs-CZ'],
  ['da', 'Dansk', 'da-DK'], ['nl', 'Nederlands', 'nl-NL'], ['et', 'Eesti', 'et-EE'],
  ['fil', 'Filipino', 'fil-PH'], ['fi', 'Suomi', 'fi-FI'], ['el', 'Ελληνικά', 'el-GR'],
  ['gu', 'ગુજરાતી', 'gu-IN'], ['ht', 'Kreyòl Ayisyen', 'ht-HT'], ['he', 'עברית', 'he-IL'],
  ['hi', 'हिन्दी', 'hi-IN'], ['hu', 'Magyar', 'hu-HU'], ['is', 'Íslenska', 'is-IS'],
  ['id', 'Bahasa Indonesia', 'id-ID'], ['ga', 'Gaeilge', 'ga-IE'], ['kn', 'ಕನ್ನಡ', 'kn-IN'],
  ['km', 'ខ្មែរ', 'km-KH'], ['lo', 'ລາວ', 'lo-LA'], ['lv', 'Latviešu', 'lv-LV'],
  ['lt', 'Lietuvių', 'lt-LT'], ['mg', 'Malagasy', 'mg-MG'], ['ms', 'Bahasa Melayu', 'ms-MY'],
  ['ml', 'മലയാളം', 'ml-IN'], ['mr', 'मराठी', 'mr-IN'], ['mt', 'Malti', 'mt-MT'],
  ['ne', 'नेपाली', 'ne-NP'], ['no', 'Norsk', 'nb-NO'], ['or', 'ଓଡ଼ିଆ', 'or-IN'],
  ['fa', 'فارسی', 'fa-IR'], ['pl', 'Polski', 'pl-PL'], ['pa', 'ਪੰਜਾਬੀ', 'pa-IN'],
  ['ro', 'Română', 'ro-RO'], ['sk', 'Slovenčina', 'sk-SK'], ['sl', 'Slovenščina', 'sl-SI'],
  ['sw', 'Kiswahili', 'sw-KE'], ['th', 'ไทย', 'th-TH'], ['ta', 'தமிழ்', 'ta-IN'],
  ['te', 'తెలుగు', 'te-IN'], ['ur', 'اردو', 'ur-PK'], ['cy', 'Cymraeg', 'cy-GB']
] as const

export type PortalLocale = typeof portalLanguages[number][0]
export const portalLanguageMap = new Map(portalLanguages.map(language => [language[0], language] as const))
const pathHead = typeof location === 'undefined' ? '' : location.pathname.split('/').filter(Boolean)[0] || ''
export const portalLocale: PortalLocale = portalLanguageMap.has(pathHead as PortalLocale) && pathHead !== 'zh' ? pathHead as PortalLocale : 'zh'
export const localePrefix = portalLocale === 'zh' ? '' : `/${portalLocale}`
export const portalHtmlLanguage = portalLanguageMap.get(portalLocale)?.[2] || 'zh-CN'

export function localizedPath(path: string, locale: PortalLocale): string {
  const [pathnameWithQuery, hash = ''] = path.split('#', 2)
  const queryIndex = pathnameWithQuery.indexOf('?')
  const pathname = queryIndex < 0 ? pathnameWithQuery : pathnameWithQuery.slice(0, queryIndex)
  const query = queryIndex < 0 ? '' : pathnameWithQuery.slice(queryIndex)
  const head = pathname.split('/').filter(Boolean)[0] || ''
  const bare = portalLanguageMap.has(head as PortalLocale) && head !== 'zh'
    ? pathname.replace(new RegExp(`^/${head}(?=/|$)`), '') || '/'
    : pathname || '/'
  const localized = locale === 'zh' ? bare : `/${locale}${bare === '/' ? '/' : bare}`
  return `${localized}${query}${hash ? `#${hash}` : ''}`
}
