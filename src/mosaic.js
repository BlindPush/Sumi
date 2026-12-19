import { rectangle } from './core.js'

// Reduce an aligned tile to one opaque average per block. Drawing from an actual
// average keeps narrow strokes from disappearing between downsampling points.
export function blockAverages(data, width, height, block) {
  const cols = Math.ceil(width / block)
  const result = new Uint8ClampedArray(cols * Math.ceil(height / block) * 4)
  let n = 0
  for (let y = 0; y < height; y += block) {
    const bottom = Math.min(y + block, height)
    for (let x = 0; x < width; x += block) {
      const right = Math.min(x + block, width)
      let red = 0, green = 0, blue = 0
      for (let j = y; j < bottom; j++) {
        let p = (j * width + x) * 4
        for (let i = x; i < right; i++, p += 4) {
          const alpha = data[p + 3]
          const white = (255 - alpha) * 255
          red += data[p] * alpha + white
          green += data[p + 1] * alpha + white
          blue += data[p + 2] * alpha + white
        }
      }
      const divisor = (bottom - y) * (right - x) * 255
      result[n++] = red / divisor
      result[n++] = green / divisor
      result[n++] = blue / divisor
      result[n++] = 255
    }
  }
  return result
}

export function mosaicRect(a, b, block, width, height) {
  const r = rectangle(a, b)
  // A click or a nearly straight line still covers at least one block.
  const w = Math.min(width, Math.max(r.w, block))
  const h = Math.min(height, Math.max(r.h, block))
  return {
    x: Math.max(0, Math.min(Math.round(r.x + (r.w - w) / 2), width - w)),
    y: Math.max(0, Math.min(Math.round(r.y + (r.h - h) / 2), height - h)),
    w, h,
  }
}

// Interpolate missing mouse events so even a very fast swipe has no gaps.
export function brushSegment(cells, a, b, block, cols, rows) {
  const dx = b.x - a.x, dy = b.y - a.y
  const steps = Math.max(1, Math.ceil(2 * Math.hypot(dx, dy) / block))
  for (let i = 0; i <= steps; i++) {
    const x = Math.min(cols - 1, Math.floor((a.x + dx * i / steps) / block))
    const y = Math.min(rows - 1, Math.floor((a.y + dy * i / steps) / block))
    for (let j = Math.max(0, y - 1); j <= Math.min(rows - 1, y + 1); j++)
      for (let k = Math.max(0, x - 1); k <= Math.min(cols - 1, x + 1); k++)
        cells.add(j * cols + k)
  }
}

// Read each touched tile once per drag. Preview and final render use the same
// grid in source coordinates. Only the gesture is retained for undo and redo.
export function mosaicLayer(source, block) {
  const grid = document.createElement('canvas')
  grid.width = Math.ceil(source.width / block)
  grid.height = Math.ceil(source.height / block)
  const step = Math.max(1, Math.floor(384 / block))
  const seen = new Set()
  const input = source.getContext('2d')
  const output = grid.getContext('2d')
  function sample(col, row) {
    const left = col - col % step, top = row - row % step
    const key = top * grid.width + left
    if (seen.has(key)) return
    const x = left * block, y = top * block
    const width = Math.min(step * block, source.width - x)
    const height = Math.min(step * block, source.height - y)
    const tile = input.getImageData(x, y, width, height)
    const averages = blockAverages(tile.data, width, height, block)
    output.putImageData(new ImageData(averages, Math.ceil(width / block)), left, top)
    seen.add(key)
  }
  return (ctx, op, preview) => {
    const bounds = mosaicRect(op.a, op.b, block, source.width, source.height)
    ctx.save()
    ctx.beginPath()
    if (op.cells) {
      for (const cell of op.cells) {
        const col = cell % grid.width, row = Math.floor(cell / grid.width)
        sample(col, row)
        ctx.rect(col * block, row * block, block, block)
      }
    } else {
      const { x, y, w, h } = bounds
      const stride = step * block
      for (let j = Math.floor(y / stride); j * stride < y + h; j++)
        for (let i = Math.floor(x / stride); i * stride < x + w; i++)
          sample(i * step, j * step)
      ctx.rect(x, y, w, h)
    }
    ctx.clip()
    ctx.imageSmoothingEnabled = false
    ctx.drawImage(grid, 0, 0, grid.width * block, grid.height * block)
    ctx.restore()
    if (preview && !op.cells) {
      ctx.lineWidth = 1.25 / ctx.getTransform().a
      ctx.strokeStyle = '#078477'
      ctx.setLineDash([4 * ctx.lineWidth, 3 * ctx.lineWidth])
      ctx.strokeRect(bounds.x, bounds.y, bounds.w, bounds.h)
    }
  }
}
