export function onlineMediaKind(extension: string) {
  const ext = extension.toLowerCase()
  if (['jpg', 'jpeg', 'png', 'gif', 'webp', 'bmp', 'avif', 'svg'].includes(ext)) return 'image'
  if (['mp4', 'webm', 'mov', 'm4v', 'ogg', 'ogv'].includes(ext)) return 'video'
  if (['mp3', 'wav', 'm4a', 'flac', 'aac', 'oga', 'opus'].includes(ext)) return 'audio'
  return ''
}

export function uploadOnlineUrl(name: string, previewUrl?: string | null) {
  const dot = name.lastIndexOf('.')
  return dot >= 0 && onlineMediaKind(name.slice(dot + 1)) ? previewUrl : null
}
