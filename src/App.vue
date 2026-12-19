<script setup>
import { ref, computed, watch, onMounted, nextTick } from 'vue'
import {
  Languages,
  PenLine,
  AlignLeft,
  Lightbulb,
  MessageSquareReply,
  MessagesSquare,
  ClipboardPaste,
  Settings2,
  X,
  Minus,
  Square,
  Pin,
  ArrowRightLeft,
  ChevronDown,
  ArrowUpRight,
  Keyboard,
  Scan,
  ClipboardList,
  Search,
  Plus,
  Sparkles,
  Command,
  Copy,
  Trash2,
  Star,
  RotateCw,
  Replace,
  CornerDownLeft,
  ShieldCheck,
  Check,
  FolderInput,
  ArrowRight,
  SquarePen,
  SlidersHorizontal,
  LoaderCircle,
  ArrowLeft,
  PanelsTopLeft,
  PanelLeftClose,
} from 'lucide-vue-next'
import { call, generate, native, win } from './bridge'
import {
  initialKeys,
  pages,
  quickModes,
  labels,
  defaults,
  engines,
  modes,
  langs,
  instruction,
  record,
  hotkey,
} from './core'
import Shot from './Shot.vue'

const read = (key, fallback) => {
  try {
    return JSON.parse(localStorage.getItem(key)) ?? fallback
  } catch {
    return fallback
  }
}
function saved(key, fallback) {
  const state = ref(read(key, fallback))
  watch(state, (v) => localStorage.setItem(key, JSON.stringify(v)), { deep: true })
  return state
}
const isPin = win?.label.startsWith('pin-'),
  pinSrc = ref(''),
  always = ref(false)
const lite = saved('lite', native)
const popup = saved('autoSelect', true)
const colors = [
  ['纯白', '#ffffff'], ['雾灰', '#f0f2f5'], ['薄荷', '#e3f5ed'],
  ['晴蓝', '#e8f1ff'], ['藤紫', '#f2ecfc'], ['暖杏', '#fff1de'],
]
const background = saved('background', '#ffffff')
if (!/^#[a-f0-9]{6}$/i.test(background.value)) background.value = '#ffffff'
const deep = computed(() => {
  const [r, g, b] = background.value.slice(1).match(/../g).map(s => parseInt(s, 16))
  return r * 0.299 + g * 0.587 + b * 0.114 < 180
})
const launcher = ref(false)
const offerOCR = ref(false)
const selectionError = ref('')
let layout = Promise.resolve()
function present(near = false, visible = true) {
  if (!native || isPin) return
  const args = { compact: lite.value, screen: page.value, near, visible }
  layout = layout
    .then(() => call('present', args))
    .catch(async (e) => {
      tell(e)
      if (visible) await win.show().catch(() => {})
    })
  return layout
}
async function registerSelection() {
  if (!native || isPin) return
  selectionError.value = ''
  try {
    await call('auto_select', { enabled: popup.value })
  } catch (e) {
    selectionError.value = String(e.message || e)
    tell(selectionError.value)
  }
}
function switchLayout() {
  lite.value = !lite.value
  launcher.value = false
  present(true, !lite.value)
}
watch(popup, registerSelection)
const nav = [
  ['AI 助手', Sparkles],
  ['网页搜索', Search],
  ['截图标注', Scan],
  ['剪贴板', ClipboardList],
  ['快捷指令', Command],
  ['快捷键', Keyboard],
  ['设置', Settings2],
]
const icons = [Languages, PenLine, AlignLeft, Lightbulb, MessageSquareReply, MessagesSquare]
const page = ref(0),
  last = ref(0),
  mode = ref(0),
  custom = ref(null),
  shot = ref(),
  editor = ref(),
  searchBox = ref()
const original = ref(''),
  text = ref(''),
  result = ref(''),
  busy = ref(false),
  testing = ref(false),
  problem = ref(''),
  notice = ref(''),
  testResult = ref('')
const from = saved('from', '自动检测'),
  to = saved('to', '中英互译'),
  api = saved('api', { ...defaults }),
  draft = ref({ ...api.value }),
  key = ref(''),
  keySaved = ref(false),
  hasKey = ref(false)
const commands = saved('commands', [
  {
    name: '学术润色',
    prompt:
      '请润色所给学术文本，使用严谨、简洁的学术表达，保留原语言、术语、数据与文献编号。只输出润色后的正文。',
  },
  {
    name: '修复 PDF 断行',
    prompt: '合并 PDF 文本错误换行，修复跨行断词，保留段落、标题、公式和列表。仅输出修复后的原文。',
  },
  {
    name: '提取待办事项',
    prompt: '按任务、负责人、截止日期逐条提取待办事项。未提到的字段写“未指定”，不要推测。',
  },
])
const editing = ref(null),
  form = ref({}),
  keys = saved('keys', [...initialKeys]),
  badKeys = ref([]),
  query = ref(''),
  engine = saved('engine', 'Bing'),
  filter = ref(''),
  starOnly = ref(false),
  clips = ref([]),
  tracking = saved('tracking', false)
const filtered = computed(() =>
  clips.value.filter(
    (c) => (!starOnly.value || c.star) && c.text.toLowerCase().includes(filter.value.toLowerCase()),
  ),
)
const verb = computed(() => custom.value?.name || modes[mode.value][0])
const isDS = computed(() => /^https:\/\/api\.deepseek\.com(\/|$)/i.test(api.value.base))
const needsKey = computed(() => isDS.value && !hasKey.value)
let timer,
  id = 0,
  poll,
  latest
function tell(v) {
  clearTimeout(timer)
  notice.value = String(v?.message || v)
  timer = setTimeout(() => (notice.value = ''), 3600)
}
async function guard(fn) {
  try {
    return await fn()
  } catch (e) {
    tell(e)
  }
}
function go(p, near = false) {
  launcher.value = false
  const before = page.value
  if (page.value < 5) last.value = page.value
  if (page.value === 6 && p !== 6) {
    key.value = ''
    draft.value = { ...api.value }
    testResult.value = ''
  }
  if (page.value !== p) notice.value = ''
  page.value = p
  if ((before !== p && lite.value) || near) present(near)
  nextTick(() => {
    if (p === 0) editor.value?.focus()
    if (p === 1) searchBox.value?.focus()
  })
}
function reset() {
  offerOCR.value = false
  result.value = ''
  problem.value = ''
}
function change(i, c = null, near = false) {
  if (busy.value) return
  mode.value = i
  custom.value = c
  reset()
  go(0, near)
}
function useText(t) {
  if (busy.value) return tell('请先停止当前生成')
  original.value = ''
  text.value = t
  change(0)
}
function swap() {
  if (busy.value) return
  if (to.value === '中英互译') {
    from.value = /[\u4e00-\u9fa5]/.test(text.value) ? '英语' : '简体中文'
    to.value = from.value === '英语' ? '简体中文' : '英语'
  } else
    [from.value, to.value] = [
      to.value,
      from.value === '自动检测' ? (to.value === '简体中文' ? '英语' : '简体中文') : from.value,
    ]
  if (result.value) {
    text.value = result.value
    original.value = ''
  }
  reset()
}
async function run(test = false) {
  if (busy.value || testing.value) return
  if (!test && !text.value.trim()) {
    editor.value?.focus()
    return tell('请先输入或粘贴文字')
  }
  if (needsKey.value) {
    go(6)
    return tell('请先填写 DeepSeek API Key')
  }
  const job = ++id
  let output = ''
  if (test) {
    testing.value = true
    testResult.value = '正在发送测试请求…'
  } else {
    busy.value = true
    reset()
  }
  try {
    const complete = await generate(
      {
        id: job,
        ...api.value,
        prompt: test ? '只回复 OK' : instruction(mode.value, from.value, to.value, custom.value),
        text: test ? 'ping' : text.value,
      },
      (delta) => {
        if (job !== id || (!busy.value && !testing.value)) return
        output += delta
        if (!test) result.value = output
      },
    )
    if (job !== id) return
    output = complete
    if (!test) result.value = output
    if (!output) throw Error('没有收到文本，请检查模型或关闭流式输出')
    if (test) testResult.value = '连接成功，已收到模型回复'
  } catch (e) {
    if (job === id) {
      if (test) testResult.value = String(e.message || e)
      else problem.value = String(e.message || e)
    }
  } finally {
    if (job === id) {
      busy.value = false
      testing.value = false
    }
  }
}
async function stop() {
  const n = id++
  busy.value = false
  testing.value = false
  await guard(() => call('stop', { id: n }))
}
async function copy(t) {
  await guard(async () => {
    await call('clipboard', { text: t })
    tell('已复制')
  })
}
async function paste(dest) {
  await guard(async () => {
    const s = await call('clipboard')
    if (dest === 'query') query.value = s
    else if (dest === 'clip') clips.value = record(clips.value, s)
    else {
      text.value = s
      original.value = ''
      reset()
    }
  })
}
async function replace() {
  await guard(() => call('replace', { source: original.value, text: result.value }))
  original.value = ''
}
function search() {
  if (!query.value.trim()) return tell('请输入关键词')
  guard(() => call('search', { engine: engine.value, query: query.value.trim() }))
}
function edit(i) {
  editing.value = i
  form.value = i < 0 ? { name: '', prompt: '' } : { ...commands.value[i] }
}
function store() {
  const item = { name: form.value.name.trim(), prompt: form.value.prompt.trim() }
  if (!item.name || !item.prompt) return tell('请填写名称和指令')
  if (editing.value < 0) commands.value.push(item)
  else commands.value[editing.value] = item
  editing.value = null
}
async function checkKey() {
  const base = draft.value.base
  keySaved.value = false
  try {
    const present = await call('has_key', { base })
    if (base === draft.value.base) keySaved.value = present
  } catch {}
}
watch(
  () => draft.value.base,
  () => {
    key.value = ''
    testResult.value = ''
    checkKey()
  },
)
async function save(test = false) {
  await guard(async () => {
    const cfg = {
      base: draft.value.base.trim(),
      model: draft.value.model.trim(),
      stream: draft.value.stream,
    }
    if (!cfg.model) throw Error('请输入模型名称')
    if (!native) {
      new URL(cfg.base)
      if (key.value) throw Error('请在桌面版中保存密钥')
    }
    const exists = await call('has_key', { base: cfg.base })
    if (key.value.trim()) await call('store_key', { base: cfg.base, key: key.value.trim() })
    hasKey.value = keySaved.value = !!key.value.trim() || exists
    key.value = ''
    api.value = cfg
    draft.value = { ...cfg }
    if (test) await run(true)
    else tell('设置已保存')
  })
}
async function removeKey() {
  await guard(async () => {
    await call('store_key', { base: draft.value.base, key: '' })
    key.value = ''
    keySaved.value = false
    hasKey.value = await call('has_key', { base: api.value.base })
    tell('已删除该接口的密钥')
  })
}
async function register() {
  if (!native) return
  await guard(async () => {
    badKeys.value = await call('shortcuts', { keys: keys.value })
    if (badKeys.value.length) tell('快捷键被占用，请在快捷键页修改：' + badKeys.value.join('、'))
  })
}
function bind(e, i) {
  if (e.key === 'Tab') return
  e.preventDefault()
  e.stopPropagation()
  const combo = hotkey(e)
  if (combo === null) return
  if (combo && keys.value.some((v, n) => i !== n && v === combo)) return tell('该组合已经使用')
  keys.value[i] = combo
  e.target.blur()
  register()
}
async function monitor() {
  clearInterval(poll)
  if (!native || !tracking.value) return
  latest = await call('sequence')
  poll = setInterval(async () => {
    try {
      const n = await call('sequence')
      if (n === latest) return
      latest = n
      const s = await call('clipboard')
      if (tracking.value) clips.value = record(clips.value, s)
    } catch {}
  }, 850)
}
watch(tracking, monitor)
async function onHot({ payload: p }) {
  editing.value = null
  launcher.value = false
  if (p.action === 'switch') return switchLayout()
  if (p.action === 'toggle') {
    popup.value = !popup.value
    go(6, true)
    return tell(popup.value ? '自动划词已开启' : '自动划词已关闭')
  }
  if (p.action === 'capture') return shot.value.capture()
  if (p.action in pages) return go(pages[p.action], true)
  if (p.error) {
    if (busy.value || testing.value) await stop()
    original.value = ''
    reset()
    go(0, true)
    problem.value = p.error
    offerOCR.value = true
    return
  }
  if (p.action === 'lookup') {
    if (!p.text.trim()) return
    try {
      await call('search', { engine: engine.value, query: p.text.trim() })
    } catch (e) {
      query.value = p.text
      go(1, true)
      tell(e)
    }
    return
  }
  if (p.action === 'search') {
    query.value = p.text
    return go(1, true)
  }
  if (busy.value || testing.value) await stop()
  text.value = p.text
  original.value = p.external ? p.text : ''
  change(quickModes[p.action] ?? 0, null, true)
  if (p.action in quickModes) run()
}
onMounted(async () => {
  if (isPin) {
    pinSrc.value = await call('pinned')
    return
  }
  editor.value?.focus()
  if (native) {
    await win.listen('hotkey', onHot)
    await checkKey()
    hasKey.value = keySaved.value
    await present(false, !lite.value)
    await register()
    await registerSelection()
    monitor()
  }
})
window.addEventListener('keydown', (e) => {
  if (e.defaultPrevented || e.isComposing) return
  if (e.key === 'Escape') {
    if (isPin) return win.close()
    if (launcher.value) launcher.value = false
    else if (editing.value != null) editing.value = null
    else if (busy.value || testing.value) stop()
    else win?.hide()
  }
  if (e.ctrlKey && e.key === 'Enter' && page.value === 0 && editing.value == null) {
    e.preventDefault()
    run()
  }
})
</script>
<template>
  <div v-if="isPin" class="pinned" @mousedown.left="win.startDragging()" @dblclick="win.close()">
    <img :src="pinSrc" draggable="false" /><button title="关闭贴图" @mousedown.stop @click="win.close()">
      <X />
    </button>
  </div>
  <div class="shell" :class="{lite, deep, editingShot:page===2}" :style="{ '--surface': background }" v-else>
    <aside v-if="!lite" class="column">
      <div class="brand row" data-tauri-drag-region>
        <img src="/sumi.svg" /><b>速墨</b><span>Sumi</span>
      </div>
      <div class="category">工作台</div>
      <button
        v-for="([name, icon], i) in nav.slice(0, 5)"
        :class="{ active: page === i }"
        @click="go(i)"
        :key="i"
      >
        <component :is="icon" />{{ name
        }}<small v-if="i < 4">{{ keys[[1, 3, 4, 5][i]]?.replaceAll('+', ' ') }}</small>
      </button>
      <div class="grow"></div>
      <button @click="switchLayout" title="切换后隐藏至系统托盘"><PanelLeftClose/>轻量模式</button>
      <button :class="{ active: page === 5 }" @click="go(5)">
        <Keyboard />快捷键<i v-if="badKeys.length" class="dot warn"></i>
      </button>
      <button :class="{ active: page === 6 }" @click="go(6)"><Settings2 />设置</button>
      <div class="status row">
        <i class="dot" :class="{ warn: !native || needsKey }"></i
        >{{ !native ? '浏览器预览' : needsKey ? '待配置 API' : '桌面版' }}<small>v0.3.3</small>
      </div>
    </aside>
    <main class="column">
      <header class="row" data-tauri-drag-region>
        <template v-if="lite">
          <button class="quickmenu" title="所有功能" @click="launcher=!launcher"><img src="/sumi.svg"/><b>{{nav[page][0]}}</b><ChevronDown :size="14"/></button>
          <button v-if="page===0" class="mini-model" @click="go(6)" title="模型与设置">{{isDS?'DeepSeek':api.model}}</button>
          <button v-if="page===4" @click="edit(-1)" title="新建指令"><Plus/></button>
          <button v-if="page===5" title="恢复默认快捷键" @click="keys=[...initialKeys];register()"><RotateCw/></button>
        </template>
        <div class="grow" data-tauri-drag-region></div>
        <button
          :class="{ active: always }"
          @click="
            always = !always;
            win?.setAlwaysOnTop(always)
          "
          title="窗口置顶"
        >
          <Pin />
        </button>
        <em></em><button title="最小化" @click="lite ? win?.hide() : win?.minimize()"><Minus /></button
        ><button title="最大化 / 还原" @click="win?.toggleMaximize()"><Square :size="13" /></button
        ><button title="隐藏到托盘" class="close" @click="win?.hide()"><X /></button>
      </header>
      <div class="content grow column">
        <div class="heading row" v-if="!lite">
          <button v-if="page >= 5" @click="go(last)" title="返回"><ArrowLeft /></button>
          <h1>{{ nav[page][0] }}</h1>
          <div class="grow"></div>
          <button v-if="page === 0" class="model outline" @click="go(6)" title="配置模型">
            <svg viewBox="0 0 24 24" width="20" height="20" v-if="isDS">
              <path
                fill="#4a78f2"
                d="M2 9c2 0 4 1 6 3 3-5 7-6 11-2 0-2 1-4 4-5-1 2 1 4-2 6 0 8-11 12-16 5-1-2-1-4-3-7"
              />
              <path d="M6 12q6 7 12 2-5 8-12-2" fill="#fff" />
              <circle cx="15" cy="11" r="1.15" fill="#fff" />
            </svg>
            <SlidersHorizontal v-else /><span>{{ isDS ? 'DeepSeek' : api.model }}</span
            ><ChevronDown :size="14" />
          </button>
          <button v-if="page === 4" class="primary" @click="edit(-1)"><Plus />新建指令</button>
          <button
            v-if="page === 5"
            class="outline"
            @click="
              keys = [...initialKeys];
              register()
            "
          >
            恢复默认
          </button>
        </div>
        <section v-show="page === 0" class="assistant grow column">
          <div class="row tabs">
            <button
              v-for="([name], i) in modes"
              :key="i"
              :disabled="busy"
              :class="{ selected: !custom && mode === i }"
              @click="change(i)"
            >
              <component :is="icons[i]" />{{ name }}
            </button>
            <div class="grow"></div>
            <button title="更多指令" @click="go(4)"><Plus /></button>
          </div>
          <div class="card input column">
            <div class="row">
              <template v-if="mode === 0 && !custom">
                <label class="lang"
                  >{{ from }}<ChevronDown :size="14" /><select
                    aria-label="源语言"
                    :disabled="busy"
                    v-model="from"
                    @change="reset"
                  >
                    <option v-for="v in ['自动检测', ...langs]" :key="v">{{ v }}</option>
                  </select></label
                >
                <button title="交换语言" class="swap" :disabled="busy" @click="swap">
                  <ArrowRightLeft :size="16" />
                </button>
                <label class="lang"
                  >{{ to }}<ChevronDown :size="14" /><select
                    aria-label="目标语言"
                    :disabled="busy"
                    v-model="to"
                    @change="reset"
                  >
                    <option v-for="v in ['中英互译', ...langs]" :key="v">{{ v }}</option>
                  </select></label
                >
              </template>
              <strong v-else>{{ custom ? custom.name : mode === 5 ? '我的问题' : '原文' }}</strong>
              <div class="grow"></div>
              <button :disabled="busy" class="muted" @click="paste()">
                <ClipboardPaste :size="15" />粘贴
              </button>
              <button
                v-if="text"
                title="清空"
                :disabled="busy"
                @click="
                  text = '';
                  original = '';
                  reset()
                "
              >
                <X :size="16" />
              </button>
            </div>
            <textarea
              ref="editor"
              aria-label="输入文本"
              v-model="text"
              @input="
                reset();
                original = ''
              "
              :disabled="busy"
              :placeholder="
                mode === 5 ? '输入想问的问题…' : '输入或粘贴需要' + (custom ? '处理' : verb) + '的文本…'
              "
              spellcheck="false"
            ></textarea>
            <div class="row bottom">
              <small>{{ text.length }} 字</small>
              <div class="grow"></div>
              <button v-if="busy" class="outline" @click="stop"><Square :size="13" />停止生成</button>
              <button v-else class="primary run" :disabled="testing" @click="run()">
                {{ custom ? '执行指令' : mode === 5 ? '发送' : verb
                }}<span>Ctrl <CornerDownLeft :size="13" /></span>
              </button>
            </div>
          </div>
          <div class="card output column">
            <div class="row">
              <strong>{{ custom ? '处理结果' : mode === 5 ? '回答' : verb + '结果' }}</strong>
              <div class="grow"></div>
              <button :disabled="!result || busy" title="重新生成" @click="run()">
                <RotateCw :size="16" />
              </button>
              <button :disabled="!result" title="复制结果" @click="copy(result)">
                <Copy :size="16" />
              </button>
            </div>
            <div class="answer grow" v-if="result">{{ result }}</div>
            <div v-else-if="busy" class="empty grow"><LoaderCircle class="spin" />正在生成…</div>
            <div v-else-if="!problem" class="empty grow">
              <img src="/plane.svg" alt="" />{{
                custom ? '处理' : mode === 5 ? '回答' : ' ' + verb + '结果'
              }}将显示在这里
            </div>
            <div v-if="problem" class="error">
              {{ problem }} <button v-if="offerOCR" class="outline" @click="shot.capture(true)"><Scan/>框选识字</button>
              <button v-else @click="go(6)">检查设置</button>
            </div>
            <div v-if="result && !busy" class="row end">
              <button v-if="original === text && !problem" @click="replace"><Replace />替换原文</button>
              <button
                @click="
                  query = result;
                  go(1)
                "
              >
                <Search />搜索结果
              </button>
              <button @click="useText(result)"><FolderInput />用作输入</button>
            </div>
          </div>
          <div class="hint row">
            <Keyboard :size="15" />在其他应用选中文字，按 <kbd>{{ keys[1] || '未绑定' }}</kbd> 唤出助手
            <div class="grow"></div>
            <button @click="go(5)">快捷键<ArrowUpRight :size="14" /></button>
          </div>
        </section>
        <section v-if="page === 1" class="scroll grow">
          <div class="card column searchcard">
            <strong>搜索内容</strong
            ><textarea
              ref="searchBox"
              placeholder="输入关键词，按 Enter 搜索…"
              aria-label="关键词"
              v-model="query"
              @keydown.enter.exact="!$event.isComposing && ($event.preventDefault(), search())"
            ></textarea>
            <div class="row">
              <button @click="paste('query')"><ClipboardPaste />粘贴</button
              ><button @click="query = ''">清空</button>
              <div class="grow"></div>
              <button class="primary" @click="search"><Search />搜索</button>
            </div>
          </div>
          <h3>搜索引擎</h3>
          <div class="row wrap">
            <button
              class="outline"
              v-for="(_, n) in engines"
              :class="{ active: n === engine }"
              @click="engine = n"
              :key="n"
            >
              <Check v-if="engine === n" />{{ n }}
            </button>
          </div>
          <p>使用系统默认浏览器打开搜索结果。按 {{ keys[3] || '未绑定' }} 获取选中文字，确认后搜索。</p>
        </section>
        <Shot ref="shot" v-show="page === 2" @notice="tell" @text="useText" @captured="go(2,true)" @failed="go(2,true)" />
        <section v-if="page === 3" class="grow column">
          <div class="row tools">
            <input placeholder="搜索剪贴板…" class="grow" v-model="filter" /><button
              @click="starOnly = !starOnly"
              :class="{ active: starOnly }"
            >
              <Star />收藏</button
            ><button class="outline" @click="paste('clip')"><Plus />读取当前</button
            ><button title="清空未收藏项" @click="clips = clips.filter((x) => x.star)">
              <Trash2 />
            </button>
          </div>
          <label class="row monitor"
            ><input
              type="checkbox"
              v-model="tracking"
              :disabled="!native"
            />自动记录复制的文本（可能包含密码，仅在本次运行中保留，最多 80 条）</label
          >
          <div class="scroll grow">
            <div class="empty grow" v-if="!filtered.length">
              <ClipboardList :size="34" />{{
                clips.length ? '没有匹配的记录' : '暂无记录，点击「读取当前」添加一条'
              }}
            </div>
            <div class="item" v-for="c in filtered" :key="c.time">
              <pre>{{ c.text }}</pre>
              <div class="row">
                <small>{{ new Date(c.time).toLocaleTimeString() }}</small>
                <div class="grow"></div>
                <button @click="c.star = !c.star" :class="{ active: c.star }" title="收藏">
                  <Star /></button
                ><button @click="useText(c.text)"><Sparkles />AI 助手</button
                ><button @click="copy(c.text)"><Copy />复制纯文本</button
                ><button title="删除" @click="clips = clips.filter((x) => x !== c)"><Trash2 /></button>
              </div>
            </div>
          </div>
        </section>
        <section v-if="page === 4" class="scroll grow">
          <p>选择指令后，在 AI 助手中输入文本或使用当前原文。</p>
          <div class="item" v-for="(c, i) in commands" :key="i">
            <div class="row">
              <strong>{{ c.name }}</strong>
              <div class="grow"></div>
              <button title="编辑" @click="edit(i)"><SquarePen /></button
              ><button title="删除指令" @click="commands.splice(i, 1)"><Trash2 /></button
              ><button class="outline" :disabled="busy" @click="change(-1, c)">
                使用<ArrowRight />
              </button>
            </div>
            <p>{{ c.prompt }}</p>
          </div>
          <button v-if="!commands.length" class="outline" @click="edit(-1)">添加第一条指令</button>
        </section>
        <section v-if="page === 5" class="scroll grow">
          <p>点击组合键后按下新的快捷键，按 Backspace 取消绑定。红色表示注册失败。</p>
          <div class="line row" v-for="(label, i) in labels" :key="i">
            {{ label }}
            <div class="grow"></div>
            <input
              class="combo"
              :class="{ bad: badKeys.includes(keys[i]) }"
              readonly
              :aria-label="label"
              :value="keys[i] || '未绑定'"
              @keydown="bind($event, i)"
            />
          </div>
          <p>
            手动划词快捷键会模拟 Ctrl+C 并更新剪贴板。自动浮钮通过系统辅助功能读取选区。仅「划词翻译并发送」会直接将选中文字提交给当前模型。Esc
            隐藏窗口，右击托盘图标可退出。
          </p>
        </section>
        <section v-if="page === 6" class="scroll grow settings">
          <div class="preferences">
            <button class="pref" role="switch" :aria-checked="lite" @click="switchLayout">
              <div><strong>轻量模式</strong><small>开启后隐藏到托盘，使用小窗处理任务</small></div>
              <i class="toggle"></i>
            </button>
            <button class="pref" role="switch" :aria-checked="popup" @click="popup=!popup">
              <div><strong>自动划词</strong><small>微信等应用在点击菜单后使用 Ctrl+C 取词</small></div>
              <i class="toggle"></i>
            </button>
            <div class="appearance">
              <div class="row">
                <strong>窗口背景</strong>
                <small>{{ background.toUpperCase() }}</small>
                <div class="grow"></div>
                <button class="restore" @click="background = '#ffffff'">恢复纯白</button>
              </div>
              <div class="row colors">
                <button v-for="[name, hex] in colors" :key="hex" :title="name" :aria-label="name"
                  :aria-pressed="background === hex" :style="{background: hex}" @click="background=hex">
                  <Check v-if="background === hex" :size="13" />
                </button>
                <label class="custom-color">
                  <i :style="{background}"></i>自定义
                  <input type="color" v-model="background" aria-label="自定义窗口颜色" />
                </label>
              </div>
            </div>
            <p v-if="selectionError" class="error">{{selectionError}}</p>
          </div>
          <div class="row">
            <strong>模型服务</strong>
            <div class="grow"></div>
            <button
              class="outline"
              @click="
                draft = { ...defaults };
                key = '';
                checkKey()
              "
            >
              恢复 DeepSeek 默认值
            </button>
          </div>
          <label
            >API 地址<input
              v-model="draft.base"
              placeholder="https://api.deepseek.com"
              spellcheck="false"
          /></label>
          <small>兼容 OpenAI Chat Completions，可填基础地址或完整接口地址。本地服务支持 HTTP。</small>
          <label
            >模型名称<input v-model="draft.model" placeholder="deepseek-flash" spellcheck="false"
          /></label>
          <label
            >API Key<input
              type="password"
              v-model="key"
              autocomplete="off"
              :placeholder="keySaved ? '已保存，留空沿用原密钥' : '请输入密钥，免鉴权服务可留空'"
          /></label>
          <div class="row">
            <small class="row"><ShieldCheck :size="15" />密钥按接口地址保存在 Windows 凭据管理器</small
            ><button v-if="keySaved" @click="removeKey">删除密钥</button>
          </div>
          <label class="row"><input type="checkbox" v-model="draft.stream" />流式输出</label>
          <p>测试会保存配置，并向所填接口发送一条简短请求，可能产生少量费用。</p>
          <div class="row wrap">
            <button class="primary" :disabled="testing || busy" @click="save()">保存设置</button
            ><button class="outline" :disabled="testing || busy" @click="save(true)">保存并测试</button
            ><small>{{ testResult }}</small>
          </div>
        </section>
      </div>
    </main>
    <div class="launch-shade" v-if="lite && launcher" @click.self="launcher=false">
      <div class="launch-list">
        <button v-for="([title,Icon],i) in nav" :key="title" @click="go(i)" :class="{active:page===i}"><component :is="Icon"/>{{title}}</button>
        <button @click="switchLayout"><PanelsTopLeft/>标准模式</button>
      </div>
    </div>
    <div class="veil" v-if="editing != null" @click.self="editing = null">
      <div class="dialog column">
        <h2>{{ editing < 0 ? '新建' : '编辑' }}指令</h2>
        <input placeholder="指令名称" maxlength="18" v-model="form.name" /><textarea
          placeholder="填写指令。原文会作为用户消息单独发送。"
          v-model="form.prompt"
        ></textarea>
        <div class="row end">
          <button @click="editing = null">取消</button
          ><button class="primary" @click="store">保存指令</button>
        </div>
      </div>
    </div>
    <div v-if="notice" class="toast" role="status">{{ notice }}</div>
  </div>
</template>
