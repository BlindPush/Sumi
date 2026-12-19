import { invoke, isTauri, Channel } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { engines } from './core'
export const native = isTauri()
export const win = native ? getCurrentWindow() : null
export async function call(name, args = {}) {
  if (native) return invoke(name, args)
  if (name === 'clipboard')
    return args.text == null ? navigator.clipboard.readText() : navigator.clipboard.writeText(args.text)
  if (name === 'search')
    return window.open(
      engines[args.engine] + encodeURIComponent(args.query),
      '_blank',
      'noopener,noreferrer',
    )
  if (name === 'has_key') return false
  if (name === 'export_png') {
    if (args.copy) {
      const blob = await (await fetch(args.data)).blob()
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })])
    } else {
      const a = document.createElement('a')
      a.href = args.data
      a.download = 'Sumi.png'
      a.click()
    }
    return true
  }
  throw new Error('此功能需要运行 Windows 桌面版')
}
export async function generate(req, accept) {
  const events = new Channel()
  events.onmessage = accept
  return call('chat', { req, events })
}
