export type FileKind = 'image' | 'video' | 'audio' | 'document' | 'archive' | 'other'

const groups: Record<Exclude<FileKind, 'other'>, string> = {
  image: 'jpg jpeg png gif webp bmp svg avif heic heif ico tif tiff psd raw',
  video: 'mp4 mkv mov avi webm flv wmv m4v ts mpg mpeg 3gp rmvb',
  audio: 'mp3 flac wav aac ogg m4a opus ape wma mid',
  document: 'pdf doc docx xls xlsx ppt pptx txt md csv rtf odt ods odp epub json xml html log',
  archive: 'zip rar 7z gz tar xz bz2 tgz zst iso',
}
const byExtension = new Map(Object.entries(groups).flatMap(([kind, list]) => list.split(' ').map(extension => [extension, kind as FileKind] as const)))

/** 只按扩展名判断展示用的图标，不参与任何权限或预览判断。 */
export function fileKind(name = ''): FileKind {
  const index = name.lastIndexOf('.')
  return (index >= 0 && byExtension.get(name.slice(index + 1).toLowerCase())) || 'other'
}
