// Only playable audio and video get a shareable online link. Other formats
// may still use the preview endpoint inside the file detail page.
export function streamKind(extension: string) {
  const ext = extension.toLowerCase()
  if (['mp4', 'webm', 'mov', 'm4v', 'ogg', 'ogv'].includes(ext)) return 'video'
  if (['mp3', 'wav', 'm4a', 'flac', 'aac', 'oga', 'opus'].includes(ext)) return 'audio'
  return ''
}

export function uploadStreamUrl(name: string, previewUrl?: string | null) {
  const dot = name.lastIndexOf('.')
  return dot >= 0 && streamKind(name.slice(dot + 1)) ? previewUrl : null
}
