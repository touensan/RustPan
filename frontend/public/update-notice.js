// Keep the message independent of Vue, lazy chunks and stylesheets.
(() => {
  let shown = false
  function notify() {
    if (shown) return
    shown = true
    const box = document.createElement('div')
    box.setAttribute('role', 'alert')
    box.style.cssText = 'position:fixed;inset:0 0 auto;z-index:2147483647;padding:12px;background:#fff3cd;color:#382d06;text-align:center'
    box.textContent = '页面资源加载失败。请先保存未提交的内容，再刷新页面。 '
    const button = document.createElement('button')
    button.textContent = '刷新页面'
    button.onclick = () => location.reload()
    box.append(button)
    document.documentElement.append(box)
  }
  window.addEventListener('vite:preloadError', notify)
  window.addEventListener('error', event => {
    const node = event.target
    if (node instanceof HTMLScriptElement || (node instanceof HTMLLinkElement && node.rel === 'stylesheet')) {
      const url = new URL(node.src || node.href, location.href)
      if (url.origin === location.origin && /^\/(admin\/static|portal\/assets)\//.test(url.pathname)) notify()
    }
  }, true)
})()
