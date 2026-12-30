import MarkdownIt from 'markdown-it'

const markdown = new MarkdownIt({ html: false, linkify: false, typographer: false, maxNesting: 20 })
const originalLink = markdown.renderer.rules.link_open || ((tokens, index, options, _env, renderer) => renderer.renderToken(tokens, index, options))
markdown.renderer.rules.link_open = (tokens, index, options, env, renderer) => {
  tokens[index].attrSet('target', '_blank')
  tokens[index].attrSet('rel', 'noopener noreferrer nofollow')
  return originalLink(tokens, index, options, env, renderer)
}
// Untrusted documents must not issue background requests using the reviewer's browser.
markdown.renderer.rules.image = (tokens, index) => {
  const token = tokens[index], src = token.attrGet('src') || ''
  const label = markdown.utils.escapeHtml(token.content || '查看图片')
  if (!/^https?:\/\//i.test(src) || !markdown.validateLink(src)) return `<span class="markdown-image-label">${label}</span>`
  return `<a class="markdown-image-link" href="${markdown.utils.escapeHtml(src)}" target="_blank" rel="noopener noreferrer nofollow">图片：${label}</a>`
}

export function renderMarkdown(text: string): string {
  return markdown.render(text.slice(0, 256 * 1024))
}
