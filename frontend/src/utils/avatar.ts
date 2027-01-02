const colors = ['#3973C6', '#5D6ABD', '#2E7D71', '#9A655F', '#8465A7', '#52768B']

function hash(value: string) {
  let result = 0
  for (const character of value) result = (result * 31 + (character.codePointAt(0) || 0)) >>> 0
  return result
}

export function avatarColor(identity: string | number) {
  return colors[hash(String(identity || '0')) % colors.length]
}

export function avatarInitial(name: string) {
  return (name || '?').trim().slice(0, 1).toUpperCase() || '?'
}

export function generatedAvatar(name: string, identity: string | number) {
  const initial = avatarInitial(name)
  const size = initial.codePointAt(0)! > 0x7f ? 66 : 72
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 160"><rect width="160" height="160" rx="80" fill="${avatarColor(identity)}"/><text x="80" y="84" text-anchor="middle" dominant-baseline="middle" fill="#fff" font-family="system-ui,-apple-system,sans-serif" font-size="${size}" font-weight="650">${initial.replace(/[&<>"']/g, '')}</text></svg>`
  return `data:image/svg+xml;charset=UTF-8,${encodeURIComponent(svg)}`
}
