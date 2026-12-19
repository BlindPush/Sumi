export const defaults = { base: 'https://api.deepseek.com', model: 'deepseek-flash', stream: true }
export const labels = [
  '唤出助手',
  '划词助手',
  '划词翻译并发送',
  '划词搜索预览',
  '框选截图',
  '剪贴板历史',
]
export const initialKeys = ['Ctrl+Alt+Space', 'Alt+Q', 'Alt+T', 'Alt+G', 'Alt+A', 'Alt+V']
export const engines = {
  Google: 'https://www.google.com/search?q=',
  Bing: 'https://www.bing.com/search?q=',
  百度: 'https://www.baidu.com/s?wd=',
  'Google 学术': 'https://scholar.google.com/scholar?q=',
  GitHub: 'https://github.com/search?q=',
}
export const modes = [
  ['翻译', '仅输出译文，保留原文段落、格式与专有名词。'],
  ['润色', '润色用户提供的文字，保持原意和原语言，表达自然、清晰、得体。只返回修改后的正文。'],
  ['总结', '用中文提炼主要观点、结论和待办事项，简明分点，不虚构细节。'],
  ['解释', '用简体中文解释这段内容，先概括再举例。如果是错误信息，给出排查步骤。'],
  [
    '回复',
    '针对这条消息写一份自然、礼貌、简短的回复，以消息所用的语言回答。不要编造时间或承诺，只输出回复。',
  ],
  ['问答', '你是速墨，一位简练可靠的办公助手。使用用户的语言回答，不确定时明确说明。'],
]
export const langs = [
  '简体中文',
  '繁體中文',
  '英语',
  '日语',
  '韩语',
  '法语',
  '德语',
  '西班牙语',
  '俄语',
  '葡萄牙语',
]
export function instruction(mode, from, to, custom) {
  if (custom) return custom.prompt
  if (mode === 0)
    return (
      '将' +
      (from === '自动检测' ? '所给文本' : from + '文本') +
      '翻译成' +
      (to === '中英互译' ? '简体中文，若输入以中文为主则翻译成英语' : to) +
      '。' +
      modes[0][1]
    )
  return modes[mode][1]
}
export function record(items, text, time = Date.now()) {
  if (!text?.trim() || text.length > 16000) return items
  const old = items.find((i) => i.text === text)
  const list = [{ text, time, star: old?.star || false }, ...items.filter((i) => i.text !== text)]
  return [...list.filter((i) => i.star), ...list.filter((i) => !i.star)].slice(0, 80)
}
export function rectangle(a, b) {
  return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) }
}
export function hotkey(e) {
  if (e.key === 'Backspace' || e.key === 'Delete') return ''
  if (!e.ctrlKey && !e.altKey && !e.metaKey) return null
  if (!/^(Key[A-Z]|Digit[0-9]|F[1-9]|F1[0-2]|Space)$/.test(e.code)) return null
  return [
    e.ctrlKey && 'Ctrl',
    e.altKey && 'Alt',
    e.shiftKey && 'Shift',
    e.metaKey && 'Super',
    e.code.replace(/^(Key|Digit)/, ''),
  ]
    .filter(Boolean)
    .join('+')
}

export const pages = { home: 0, web: 1, history: 3, commands: 4, bindings: 5, settings: 6 }
export const quickModes = { translate: 0, polish: 1, summarize: 2, explain: 3 }

export function unpackShot(raw) {
  const bytes = new Uint8Array(raw)
  if (bytes.length < 8) throw Error('截图数据缺失')
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const w = view.getUint32(0, true),
    h = view.getUint32(4, true)
  if (!w || !h || w * h > 50000000 || bytes.length !== 8 + w * h * 4)
    throw Error('截图尺寸异常，请重新框选')
  return { w, h, data: new Uint8ClampedArray(bytes.buffer, bytes.byteOffset + 8, bytes.length - 8) }
}

// Work in original image pixels. A resized preview must never move a saved label.
export function labelLayout(anchor, text, size, width, height, measure) {
  const lineHeight = Math.ceil(size * 1.3)
  const lines = []
  let longest = size
  const append = line => {
    lines.push(line)
    longest = Math.max(longest, measure(line))
  }
  for (const line of text.split('\n')) {
    if (measure(line) <= width) {
      append(line)
      continue
    }
    // Break very long pasted lines only when even the entire image is too narrow.
    const chars = typeof Intl.Segmenter === 'function'
      ? Array.from(new Intl.Segmenter().segment(line), s => s.segment)
      : Array.from(line)
    let part = ''
    for (const ch of chars) {
      if (part && measure(part + ch) > width) {
        append(part)
        part = ''
      }
      part += ch
    }
    append(part)
  }
  const w = Math.min(width, Math.ceil(longest) + 3)
  const h = Math.min(height, lines.length * lineHeight)
  return {
    x: Math.max(0, Math.min(anchor.x, width - w)),
    y: Math.max(0, Math.min(anchor.y, height - h)),
    w, h, lines, lineHeight,
  }
}
