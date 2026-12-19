<script setup>
import { computed, ref, onMounted, onUnmounted, nextTick } from 'vue'
import {
  Scan,
  ImagePlus,
  Crop,
  Square,
  Circle,
  MoveUpRight,
  PenLine,
  Type,
  Grid2x2,
  SquareDashed,
  Undo2,
  Redo2,
  Copy,
  Download,
  ScanText,
  Pin,
  Trash2,
  Maximize,
  ChevronDown,
  SlidersHorizontal,
} from 'lucide-vue-next'
import { brushSegment, mosaicLayer } from './mosaic'
import { call, native } from './bridge'
import { rectangle, unpackShot, labelLayout } from './core'
const emit = defineEmits(['notice', 'text', 'captured', 'failed'])
const canvas = ref(),
  file = ref(),
  box = ref(),
  anchor = ref(null),
  viewport = ref(null),
  loaded = ref(false),
  busy = ref(''),
  tool = ref('crop'),
  color = ref('#f34c41'),
  weight = ref(3),
  block = ref(18),
  brush = ref(false),
  size = ref(28),
  words = ref(''),
  wide = ref(false),
  dim = ref(''),
  options = ref(false),
  count = ref(0),
  ahead = ref(0)
const tools = [
  ['crop', Crop, '裁剪'],
  ['rect', Square, '矩形'],
  ['circle', Circle, '椭圆'],
  ['arrow', MoveUpRight, '箭头'],
  ['pen', PenLine, '画笔'],
  ['type', Type, '文字'],
  ['pixel', Grid2x2, '马赛克'],
  ['mask', SquareDashed, '纯黑遮盖'],
]
const colors = ['#f34c41', '#f2ac28', '#138779', '#2c74ed', '#1e262c', '#ffffff']
let activeMosaic = null,
  cache = null,
  original = null,
  ops = [],
  future = [],
  draft = null
function draw(ctx, o, source = ctx.canvas) {
  const { a, b, kind, color, weight } = o
  const { x, y, w, h } = rectangle(a, b)
  ctx.save()
  ctx.lineWidth = weight
  ctx.lineCap = 'round'
  ctx.lineJoin = 'round'
  ctx.strokeStyle = color
  ctx.fillStyle = color
  ctx.beginPath()
  switch (kind) {
    case 'rect':
      ctx.strokeRect(x, y, w, h)
      break
    case 'circle':
      ctx.ellipse(x + w / 2, y + h / 2, w / 2, h / 2, 0, 0, Math.PI * 2)
      ctx.stroke()
      break
    case 'arrow': {
      const angle = Math.atan2(b.y - a.y, b.x - a.x),
        len = Math.min(Math.hypot(w, h) * 0.55, weight * 5 + 10)
      ctx.moveTo(a.x, a.y)
      ctx.lineTo(b.x, b.y)
      for (const d of [-0.45, 0.45]) {
        ctx.moveTo(b.x, b.y)
        ctx.lineTo(b.x - len * Math.cos(angle + d), b.y - len * Math.sin(angle + d))
      }
      ctx.stroke()
      break
    }
    case 'pen':
      ctx.moveTo(a.x, a.y)
      for (const p of o.points) ctx.lineTo(p.x, p.y)
      ctx.stroke()
      break
    case 'type':
      ctx.font = labelFont(o.size)
      ctx.textBaseline = 'middle'
      o.lines.forEach((line, i) => {
        ctx.fillText(line, a.x, a.y + (i + 0.5) * o.lineHeight)
      })
      break
    case 'mask':
      ctx.fillStyle = '#000'
      ctx.fillRect(x, y, w, h)
      break
    case 'pixel': {
      const layer = o === draft && activeMosaic ? activeMosaic : mosaicLayer(source, o.block)
      layer(ctx, o, ctx.canvas !== source)
      break
    }
    case 'crop':
      ctx.fillStyle = 'rgba(10,21,34,.56)'
      ctx.rect(0, 0, source.width, source.height)
      ctx.rect(x, y, w, h)
      ctx.fill('evenodd')
      ctx.strokeStyle = '#fff'
      ctx.lineWidth = 2
      ctx.strokeRect(x, y, w, h)
      break
  }
  ctx.restore()
}
function render() {
  const c = canvas.value
  if (!original || !c) return
  c.width = original.width
  c.height = original.height
  const ctx = c.getContext('2d')
  ctx.drawImage(original, 0, 0)
  for (const op of ops) {
    if (op.kind === 'crop') {
      const { x, y, w, h } = rectangle(op.a, op.b)
      const region = ctx.getImageData(x, y, w, h)
      c.width = w
      c.height = h
      ctx.putImageData(region, 0, 0)
    } else draw(ctx, op)
  }
  count.value = ops.length
  ahead.value = future.length
  dim.value = c.width + ' × ' + c.height
}
function clear() {
  finishText(false)
  ops = []
  future = []
  discardPreview()
  original?.close?.()
  original = null
  options.value = false
  draft = null
  wide.value = false
  loaded.value = false
  if (canvas.value) canvas.value.width = 1
}
async function load(src) {
  let img
  if (typeof src === 'string') {
    img = new Image()
    img.src = src
    await img.decode()
  } else {
    const raw = unpackShot(src)
    img = await createImageBitmap(new ImageData(raw.data, raw.w, raw.h))
  }
  if (img.width * img.height > 50000000 || img.width > 16000 || img.height > 16000)
    throw Error('图片尺寸过大')
  clear()
  original = img
  loaded.value = true
  tool.value = 'crop'
  await nextTick()
  render()
}
async function work(msg, fn) {
  if (busy.value) return
  busy.value = msg
  try {
    await fn()
  } catch (e) {
    emit('notice', String(e.message || e))
  } finally {
    busy.value = ''
  }
}
function open(f) {
  if (!f) return
  if (!/^image\/(png|jpeg|webp|bmp)$/.test(f.type))
    return emit('notice', '请选择 PNG、JPG、WebP 或 BMP 图片')
  work('正在导入', async () => {
    const url = URL.createObjectURL(f)
    try {
      await load(url)
    } finally {
      URL.revokeObjectURL(url)
    }
  })
}
function capture(recognize = false) {
  return work('拖动鼠标框选，Esc 取消', async () => {
    if (native) {
      try {
        const area = await call('capture')
        if (!area || area.byteLength === 0 || area.length === 0) return
        await load(area)
        tool.value = 'rect'
        emit('captured')
        if (recognize === true) await readText(canvas.value.toDataURL())
      } catch (e) {
        emit('failed')
        throw e
      }
      return
    }
    const stream = await navigator.mediaDevices.getDisplayMedia({ video: true })
    try {
      const video = document.createElement('video')
      video.srcObject = stream
      await video.play()
      const c = document.createElement('canvas')
      c.width = video.videoWidth
      c.height = video.videoHeight
      c.getContext('2d').drawImage(video, 0, 0)
      await load(c.toDataURL())
    } finally {
      stream.getTracks().forEach((t) => t.stop())
    }
  })
}
function point(e) {
  const c = canvas.value,
    r = c.getBoundingClientRect()
  return {
    x: Math.round(Math.min(c.width, Math.max(0, ((e.clientX - r.left) * c.width) / r.width))),
    y: Math.round(Math.min(c.height, Math.max(0, ((e.clientY - r.top) * c.height) / r.height))),
  }
}
function choose(kind) {
  finishText()
  tool.value = kind
  options.value = kind === 'type' || kind === 'pixel'
}
const labelFont = px => '600 ' + px + 'px "Microsoft YaHei", sans-serif'
const metrics = document.createElement('canvas').getContext('2d')
const layout = computed(() => {
  if (!anchor.value || !canvas.value) return null
  const c = canvas.value
  metrics.font = labelFont(size.value)
  return labelLayout(anchor.value, words.value, size.value, c.width, c.height,
    text => metrics.measureText(text).width)
})
// The canvas is centered and may be scaled down inside the board. Keep the editor
// in image coordinates and transform its entire contents, including the caret.
let observer
function syncViewport() {
  const c = canvas.value
  if (!c || !anchor.value) return
  const board = c.parentElement
  const parent = board.getBoundingClientRect()
  const r = c.getBoundingClientRect()
  viewport.value = {
    x: r.left - parent.left - board.clientLeft,
    y: r.top - parent.top - board.clientTop,
    sx: r.width / c.width, sy: r.height / c.height,
  }
}
const boxStyle = computed(() => {
  const v = viewport.value, pos = layout.value
  if (!v || !pos) return {}
  return {
    left: (v.x + pos.x * v.sx) + 'px',
    top: (v.y + pos.y * v.sy) + 'px',
    transform: 'scale(' + v.sx + ',' + v.sy + ')',
    width: pos.w + 'px', height: pos.h + 'px',
    font: labelFont(size.value), lineHeight: pos.lineHeight + 'px',
    color: color.value,
    outlineWidth: Math.max(1, 1 / (v.sx || 1)) + 'px',
  }
})
function focusText() {
  box.value?.focus({ preventScroll: true })
}
async function startText(at) {
  anchor.value = at
  syncViewport()
  observer = new ResizeObserver(syncViewport)
  observer.observe(canvas.value)
  observer.observe(canvas.value.parentElement)
  await nextTick()
  focusText()
}
function finishText(commit = true) {
  if (!anchor.value) return
  observer?.disconnect()
  if (commit && words.value.trim()) {
    const { x, y, lines, lineHeight } = layout.value
    const a = { x, y }
    const op = { kind: 'type', a, b: a, lines, lineHeight, size: size.value, color: color.value, weight: 1 }
    ops.push(op)
    future = []
    draw(canvas.value.getContext('2d'), op)
    count.value = ops.length
    ahead.value = 0
  }
  anchor.value = null
  words.value = ''
}
function textBlur(e) {
  if (!e.relatedTarget?.closest('.palette, .palette-toggle')) finishText()
}
function discardPreview() {
  activeMosaic = null
  if (frame) cancelAnimationFrame(frame)
  frame = 0
  cache?.remove()
  cache = null
}
function down(e) {
  if (e.button !== 0 || draft || busy.value) return
  const a = point(e)
  if (tool.value === 'type') {
    e.preventDefault()
    finishText()
    return startText(a)
  }
  canvas.value.setPointerCapture(e.pointerId)
  const c = canvas.value
  // Drag into a display-sized layer. Only commit the finished shape at source resolution.
  const r = c.getBoundingClientRect(),
    ratio = Math.min(window.devicePixelRatio || 1, 2)
  cache = document.createElement('canvas')
  cache.className = 'preview-layer'
  cache.width = Math.max(1, Math.round(r.width * ratio))
  cache.height = Math.max(1, Math.round(r.height * ratio))
  cache.style.width = r.width + 'px'
  cache.style.height = r.height + 'px'
  c.parentElement.appendChild(cache)
  cache.getContext('2d').scale(cache.width / c.width, cache.height / c.height)
  draft = {
    kind: tool.value,
    a,
    b: a,
    color: color.value,
    weight: weight.value,
    points: [],
  }
  if (tool.value === 'pixel') {
    draft.block = block.value
    if (brush.value) draft.cells = new Set()
    activeMosaic = mosaicLayer(c, draft.block)
    move(e)
  }
}
let frame
function extend(e) {
  const next = point(e)
  if (draft.cells) {
    const c = canvas.value
    brushSegment(draft.cells, draft.b, next, draft.block,
      Math.ceil(c.width / draft.block), Math.ceil(c.height / draft.block))
  }
  draft.b = next
  if (draft.kind === 'pen') draft.points.push(next)
}
function move(e) {
  if (!draft) return
  extend(e)
  if (!frame)
    frame = requestAnimationFrame(() => {
      frame = 0
      if (draft && cache) {
        const ctx = cache.getContext('2d'),
          src = canvas.value
        ctx.clearRect(0, 0, src.width, src.height)
        draw(ctx, draft, src)
      }
    })
}
function cancelDraft() {
  draft = null
  discardPreview()
}
function up(e) {
  if (!draft) return
  extend(e)
  const { w, h } = rectangle(draft.a, draft.b)
  if (
    draft.kind === 'pixel' || draft.kind === 'pen' ||
    (draft.kind === 'arrow' ? w + h > 3 : w >= 2 && h >= 2)
  ) {
    ops.push(draft)
    future = []
    if (draft.kind === 'crop') {
      tool.value = 'rect'
      render()
    } else {
      draw(canvas.value.getContext('2d'), draft)
      count.value = ops.length
      ahead.value = 0
    }
  }
  draft = null
  discardPreview()
}
function undo(redo = false) {
  finishText()
  if (draft) return
  const src = redo ? future : ops,
    dest = redo ? ops : future
  if (src.length) {
    dest.push(src.pop())
    render()
  }
}
async function readText(data) {
  const text = await call('ocr', { data })
  if (!text.trim()) throw Error('没有识别到文字')
  emit('text', text)
}
function output(kind) {
  finishText()
  work(kind === 'ocr' ? '正在本机识别文字' : '正在处理', async () => {
    const c = canvas.value,
      data = c.toDataURL()
    if (kind === 'ocr') {
      await readText(data)
    } else if (kind === 'pin') await call('pin', { data, width: c.width, height: c.height })
    else if (await call('export_png', { data, copy: kind === 'copy' }))
      emit('notice', kind === 'copy' ? '图片已复制' : '图片已导出')
  })
}
function paste(e) {
  if (e.target === box.value) return
  if (!file.value?.closest('.shot')?.getClientRects().length) return
  if (e.clipboardData.files.length) {
    e.preventDefault()
    open(e.clipboardData.files[0])
  }
}
function key(e) {
  if (!loaded.value || !canvas.value?.getClientRects().length || e.isComposing || e.keyCode === 229) return
  if (anchor.value) {
    if (e.key === 'Escape' || (e.key === 'Enter' && !e.shiftKey)) {
      e.preventDefault()
      finishText(e.key !== 'Escape')
    }
    return
  }
  if (e.target.tagName === 'INPUT' && e.target.type !== 'range') return
  if (e.key === 'Escape' && (draft || options.value)) {
    cancelDraft()
    options.value = false
    e.preventDefault()
    return
  }
  if (e.key === 'Escape' && wide.value) {
    wide.value = false
    e.preventDefault()
  }
  if (!draft && e.ctrlKey && ['z', 'y'].includes(e.key)) {
    e.preventDefault()
    undo(e.key === 'y')
  }
}
onMounted(() => {
  window.addEventListener('paste', paste)
  window.addEventListener('keydown', key, true)
})
onUnmounted(() => {
  observer?.disconnect()
  discardPreview()
  window.removeEventListener('paste', paste)
  window.removeEventListener('keydown', key, true)
})
defineExpose({ capture })
</script>
<template>
  <section
    class="shot grow column"
    :class="{ wide }"
    @dragover.prevent
    @drop.prevent="open($event.dataTransfer.files[0])"
  >
    <input
      hidden
      type="file"
      accept="image/png,image/jpeg,image/webp,image/bmp"
      ref="file"
      @change="
        open($event.target.files[0]);
        $event.target.value = ''
      "
    />
    <div v-if="!loaded" class="empty-shot grow column">
      <div class="art"><Scan :size="44" /></div>
      <h2>框选截图或导入图片</h2>
      <p>支持拖入图片，或按 Ctrl + V 粘贴。标注和文字识别在本机完成。</p>
      <div class="row">
        <button class="primary" @click="capture"><Scan />框选截图</button
        ><button class="outline" @click="file.click()"><ImagePlus />导入图片</button>
      </div>
    </div>
    <template v-else>
      <div class="row toolbar" role="toolbar" aria-label="截图标注">
        <button
          v-for="[id, icon, name] in tools"
          :key="id"
          :title="name"
          :aria-label="name"
          :class="{ active: tool === id }"
          @click="choose(id)"
        >
          <component :is="icon" :size="14" />
        </button>
        <span class="split"></span>
        <button class="palette-toggle" v-if="!['mask','crop'].includes(tool)" :title="tool === 'type' ? '颜色与字号' : tool === 'pixel' ? '马赛克设置' : '颜色与粗细'" @mousedown.prevent @click="options=!options; focusText()">
          <i v-if="tool!=='pixel'" :style="{background:color}"></i><SlidersHorizontal v-else/>
          <ChevronDown :size="11"/>
        </button>
        <small v-else>{{tool==='crop'?'裁剪':'遮盖'}}</small>
        <div class="grow"></div>
        <button title="撤销" :disabled="!count && !words.trim()" @click="undo()"><Undo2 /></button
        ><button title="重做" :disabled="!ahead" @click="undo(true)"><Redo2 /></button>
        <button title="放大编辑区" @click="wide = !wide"><Maximize /></button>
        <button title="清除图片" @click="clear"><Trash2 /></button>
      </div>
      <div class="row palette" :class="{ 'type-palette': tool === 'type' }" v-show="options">
        <small>{{ tools.find((t) => t[0] === tool)[2] }}</small>
        <small v-if="tool === 'crop'">拖动框选，松开裁剪 · 可撤销</small>
        <small v-else-if="tool === 'mask'">拖动覆盖敏感区域，导出时合并为纯黑像素</small>
        <template v-else-if="tool === 'pixel'">
          <div class="pixel-tools">
            <button :aria-pressed="!brush" @click="brush = false">框选</button>
            <button :aria-pressed="brush" @click="brush = true">涂抹</button>
          </div>
          <input type="range" min="6" max="64" step="2" aria-label="马赛克块大小" v-model.number="block" />
          <span class="pixel-scale">{{ block }} px</span>
        </template>
        <template v-else>
          <button
              v-for="s in colors"
              :key="s"
              :style="{ background: s }"
              :class="{ picked: color === s }"
              :title="s"
              @mousedown.prevent
              @click="color = s; focusText()"
            ></button>
          <template v-if="tool === 'type'">
            <input type="range" aria-label="字号" min="12" max="120" v-model.number="size" @change="focusText" />
            <span>{{ size }} px</span>
            <small class="type-help" title="点击图片后输入文字，回车确认，Shift + 回车换行，Esc 取消">
              <template v-if="anchor">回车确认<span> · Shift + 回车换行</span> · Esc 取消</template>
              <template v-else>点图输入文字</template>
            </small>
          </template>
          <template v-else
            ><input type="range" min="1" max="16" v-model.number="weight" />{{ weight }} px</template
          >
        </template>
      </div>
      <div class="board grow">
        <canvas
          ref="canvas"
          :class="{ typeset: tool === 'type' }"
          @pointerdown="down"
          @pointermove="move"
          @pointerup="up"
          @pointercancel="cancelDraft"
          @lostpointercapture="cancelDraft"
        ></canvas>
        <textarea
          v-if="anchor"
          ref="box"
          v-model="words"
          class="label-editor"
          aria-label="输入截图文字"
          spellcheck="false"
          maxlength="4000"
          :style="boxStyle"
          @blur="textBlur"
        ></textarea>
      </div>
      <div class="row exports">
        <small class="pixels">{{ dim }} px</small>
        <div class="grow"></div>
        <button @click="capture" title="重新截图" aria-label="重新截图"><Scan /></button
        ><button @click="file.click()" title="导入图片"><ImagePlus /></button
        ><button title="提取文字" @click="output('ocr')"><ScanText />提取文字</button
        ><button title="贴图" @click="output('pin')"><Pin />贴图</button
        ><button class="outline" @click="output('save')"><Download />保存</button
        ><button class="primary" @click="output('copy')"><Copy />复制</button>
      </div>
    </template>
    <div v-if="busy" class="veil">{{ busy }}…</div>
  </section>
</template>
