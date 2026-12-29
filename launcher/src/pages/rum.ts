import { setNotice } from '../feedback'
import { saveConfig } from '../persistence'
import { el, renderFieldByKey, replaceContent } from '../render'
import { state } from '../state'
import type { LaunchOptions } from '../types'
import { esc } from '../ui'
import type { Page } from '../views'

type RumLaunchSlice = Pick<
  LaunchOptions,
  | 'sunRays'
  | 'localShadowRays'
  | 'nrLights'
  | 'giStableProbes'
  | 'giFgClean'
  | 'fogTileBounds'
  | 'reflectionCache'
  | 'ownLightWalks'
  | 'hairTileShadows'
  | 'decalFiniteMath'
  | 'd16Bias'
  | 'recordPool'
  | 'materialPoolMib'
  | 'sharedTargetMemory'
  | 'freeEmptyMemory'
  | 'waterGlass'
  | 'nearDetail'
  | 'smallLights'
  | 'phoneBlend'
  | 'modelCheck'
  | 'sceneQueue'
>

const VISUAL_KEYS: (keyof RumLaunchSlice)[] = [
  'sunRays',
  'localShadowRays',
  'nrLights',
  'giStableProbes',
  'giFgClean',
  'fogTileBounds',
  'reflectionCache',
  'ownLightWalks',
  'hairTileShadows',
]

const STABILITY_KEYS: (keyof RumLaunchSlice)[] = [
  'decalFiniteMath',
  'd16Bias',
  'recordPool',
  'materialPoolMib',
  'sharedTargetMemory',
  'freeEmptyMemory',
  'waterGlass',
  'nearDetail',
  'smallLights',
  'phoneBlend',
  'modelCheck',
  'sceneQueue',
]

const ALL_RUM_KEYS: (keyof RumLaunchSlice)[] = [...VISUAL_KEYS, ...STABILITY_KEYS]

const TOGGLE_KEYS: (keyof RumLaunchSlice)[] = [
  'giStableProbes',
  'giFgClean',
  'fogTileBounds',
  'reflectionCache',
  'ownLightWalks',
  'hairTileShadows',
  'decalFiniteMath',
  'd16Bias',
  'recordPool',
  'waterGlass',
  'nearDetail',
  'smallLights',
  'phoneBlend',
  'modelCheck',
  'sceneQueue',
]

interface RumPreset {
  id: string
  name: string
  badge: string
  summary: string
  values: RumLaunchSlice
}

interface CustomRumPreset {
  id: string
  name: string
  createdAt: number
  values: RumLaunchSlice
}

type PresetEditorState =
  | null
  | { mode: 'save'; value: string }
  | { mode: 'rename'; id: string; value: string }
  | { mode: 'import'; value: string }

const CUSTOM_PRESETS_KEY = 'rum.customPresets.v1'

const RUM_PRESETS: RumPreset[] = [
  {
    id: 'balanced',
    name: 'Rum Balanced',
    badge: 'Default',
    summary: '4x RT shadow rays, 85% NR light retention, 64 MiB material slice, and all Rum passes active.',
    values: {
      sunRays: '4',
      localShadowRays: '4',
      nrLights: 0.85,
      giStableProbes: true,
      giFgClean: true,
      fogTileBounds: true,
      reflectionCache: true,
      ownLightWalks: true,
      hairTileShadows: true,
      decalFiniteMath: true,
      d16Bias: true,
      recordPool: true,
      materialPoolMib: 64,
      sharedTargetMemory: 'auto',
      freeEmptyMemory: true,
      waterGlass: true,
      nearDetail: true,
      smallLights: true,
      phoneBlend: true,
      modelCheck: true,
      sceneQueue: true,
    },
  },
  {
    id: 'max',
    name: 'Max Visuals',
    badge: 'High VRAM',
    summary: 'Full 100% NR lighting energy, 128 MiB R3 material pool, 4x RT rays, and every detail pass enabled.',
    values: {
      sunRays: '4',
      localShadowRays: '4',
      nrLights: 1,
      giStableProbes: true,
      giFgClean: true,
      fogTileBounds: true,
      reflectionCache: true,
      ownLightWalks: true,
      hairTileShadows: true,
      decalFiniteMath: true,
      d16Bias: true,
      recordPool: true,
      materialPoolMib: 128,
      sharedTargetMemory: 'auto',
      freeEmptyMemory: true,
      waterGlass: true,
      nearDetail: true,
      smallLights: true,
      phoneBlend: true,
      modelCheck: true,
      sceneQueue: true,
    },
  },
  {
    id: 'perf',
    name: 'Performance',
    badge: 'Lighter RT',
    summary: '2x RT shadow rays with all stability fixes intact while trimming extra hair, near-field, and small-light load.',
    values: {
      sunRays: '2',
      localShadowRays: '2',
      nrLights: 0.85,
      giStableProbes: true,
      giFgClean: true,
      fogTileBounds: true,
      reflectionCache: true,
      ownLightWalks: true,
      hairTileShadows: false,
      decalFiniteMath: true,
      d16Bias: true,
      recordPool: true,
      materialPoolMib: 64,
      sharedTargetMemory: 'on',
      freeEmptyMemory: true,
      waterGlass: true,
      nearDetail: false,
      smallLights: false,
      phoneBlend: true,
      modelCheck: true,
      sceneQueue: true,
    },
  },
  {
    id: 'stock',
    name: 'Stock / Vanilla',
    badge: 'Baseline',
    summary: '1x RT rays, game-default material pool, and all custom Rum passes disabled for clean A/B comparisons.',
    values: {
      sunRays: '1',
      localShadowRays: '1',
      nrLights: 0,
      giStableProbes: false,
      giFgClean: false,
      fogTileBounds: false,
      reflectionCache: false,
      ownLightWalks: false,
      hairTileShadows: false,
      decalFiniteMath: false,
      d16Bias: false,
      recordPool: false,
      materialPoolMib: 0,
      sharedTargetMemory: 'off',
      freeEmptyMemory: false,
      waterGlass: false,
      nearDetail: false,
      smallLights: false,
      phoneBlend: false,
      modelCheck: false,
      sceneQueue: false,
    },
  },
]

let editorState: PresetEditorState = null
let savedCompareSnapshot: RumLaunchSlice | null = null
let lastReadinessHtml = ''

function extractSlice(launch: LaunchOptions): RumLaunchSlice {
  return {
    sunRays: String(launch.sunRays ?? '4'),
    localShadowRays: String(launch.localShadowRays ?? '4'),
    nrLights: Number(launch.nrLights ?? 0.85),
    giStableProbes: Boolean(launch.giStableProbes),
    giFgClean: Boolean(launch.giFgClean),
    fogTileBounds: Boolean(launch.fogTileBounds),
    reflectionCache: Boolean(launch.reflectionCache),
    ownLightWalks: Boolean(launch.ownLightWalks),
    hairTileShadows: Boolean(launch.hairTileShadows),
    decalFiniteMath: Boolean(launch.decalFiniteMath),
    d16Bias: Boolean(launch.d16Bias),
    recordPool: Boolean(launch.recordPool),
    materialPoolMib: Number(launch.materialPoolMib ?? 64),
    sharedTargetMemory: String(launch.sharedTargetMemory ?? 'auto'),
    freeEmptyMemory: launch.freeEmptyMemory !== false,
    waterGlass: Boolean(launch.waterGlass),
    nearDetail: Boolean(launch.nearDetail),
    smallLights: Boolean(launch.smallLights),
    phoneBlend: Boolean(launch.phoneBlend),
    modelCheck: Boolean(launch.modelCheck),
    sceneQueue: Boolean(launch.sceneQueue),
  }
}

function sanitizeSlice(raw: Record<string, unknown>, fallback: RumLaunchSlice): RumLaunchSlice {
  const validRays = new Set(['1', '2', '4'])
  const validNr = new Set([0, 0.5, 0.75, 0.85, 1])
  const validPool = new Set([0, 32, 64, 96, 128, 192, 256])
  const validShare = new Set(['auto', 'on', 'off'])

  const sun = String(raw.sunRays ?? fallback.sunRays)
  const local = String(raw.localShadowRays ?? fallback.localShadowRays)
  const nr = Number(raw.nrLights ?? fallback.nrLights)
  const pool = Number(raw.materialPoolMib ?? fallback.materialPoolMib)
  const share = String(raw.sharedTargetMemory ?? fallback.sharedTargetMemory)

  return {
    sunRays: validRays.has(sun) ? sun : fallback.sunRays,
    localShadowRays: validRays.has(local) ? local : fallback.localShadowRays,
    nrLights: validNr.has(nr) ? nr : fallback.nrLights,
    giStableProbes: typeof raw.giStableProbes === 'boolean' ? raw.giStableProbes : fallback.giStableProbes,
    giFgClean: typeof raw.giFgClean === 'boolean' ? raw.giFgClean : fallback.giFgClean,
    fogTileBounds: typeof raw.fogTileBounds === 'boolean' ? raw.fogTileBounds : fallback.fogTileBounds,
    reflectionCache: typeof raw.reflectionCache === 'boolean' ? raw.reflectionCache : fallback.reflectionCache,
    ownLightWalks: typeof raw.ownLightWalks === 'boolean' ? raw.ownLightWalks : fallback.ownLightWalks,
    hairTileShadows: typeof raw.hairTileShadows === 'boolean' ? raw.hairTileShadows : fallback.hairTileShadows,
    decalFiniteMath: typeof raw.decalFiniteMath === 'boolean' ? raw.decalFiniteMath : fallback.decalFiniteMath,
    d16Bias: typeof raw.d16Bias === 'boolean' ? raw.d16Bias : fallback.d16Bias,
    recordPool: typeof raw.recordPool === 'boolean' ? raw.recordPool : fallback.recordPool,
    materialPoolMib: validPool.has(pool) ? pool : fallback.materialPoolMib,
    sharedTargetMemory: validShare.has(share) ? share : fallback.sharedTargetMemory,
    freeEmptyMemory: typeof raw.freeEmptyMemory === 'boolean' ? raw.freeEmptyMemory : fallback.freeEmptyMemory,
    waterGlass: typeof raw.waterGlass === 'boolean' ? raw.waterGlass : fallback.waterGlass,
    nearDetail: typeof raw.nearDetail === 'boolean' ? raw.nearDetail : fallback.nearDetail,
    smallLights: typeof raw.smallLights === 'boolean' ? raw.smallLights : fallback.smallLights,
    phoneBlend: typeof raw.phoneBlend === 'boolean' ? raw.phoneBlend : fallback.phoneBlend,
    modelCheck: typeof raw.modelCheck === 'boolean' ? raw.modelCheck : fallback.modelCheck,
    sceneQueue: typeof raw.sceneQueue === 'boolean' ? raw.sceneQueue : fallback.sceneQueue,
  }
}

function loadCustomPresets(): CustomRumPreset[] {
  try {
    if (typeof localStorage === 'undefined') return []
    const raw = localStorage.getItem(CUSTOM_PRESETS_KEY)
    if (!raw) return []
    const parsed = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    const base = RUM_PRESETS[0].values
    return parsed
      .filter((item): item is Record<string, unknown> => Boolean(item && typeof item === 'object'))
      .map((item, idx) => ({
        id: typeof item.id === 'string' && item.id ? item.id : `custom-${idx}`,
        name: typeof item.name === 'string' && item.name.trim() ? item.name.trim().slice(0, 32) : `Custom ${idx + 1}`,
        createdAt: typeof item.createdAt === 'number' ? item.createdAt : Date.now(),
        values: sanitizeSlice((item.values as Record<string, unknown>) ?? {}, base),
      }))
  } catch {
    return []
  }
}

function saveCustomPresets(list: CustomRumPreset[]): void {
  try {
    if (typeof localStorage === 'undefined') return
    localStorage.setItem(CUSTOM_PRESETS_KEY, JSON.stringify(list))
  } catch {
    // Ignore storage quota / restricted environment errors.
  }
}

function slicesMatch(launch: LaunchOptions, values: RumLaunchSlice): boolean {
  for (const key of ALL_RUM_KEYS) {
    if (key === 'nrLights' || key === 'materialPoolMib') {
      if (Number(launch[key]) !== Number(values[key])) return false
    } else if (String(launch[key]) !== String(values[key])) {
      return false
    }
  }
  return true
}

function activeBuiltInId(launch: LaunchOptions): string | null {
  return RUM_PRESETS.find(p => slicesMatch(launch, p.values))?.id ?? null
}

function activeCustomId(launch: LaunchOptions, customList: CustomRumPreset[]): string | null {
  return customList.find(p => slicesMatch(launch, p.values))?.id ?? null
}

function countActivePasses(launch: LaunchOptions | RumLaunchSlice): number {
  let count = 0
  if (Number(launch.sunRays) > 1) count++
  if (Number(launch.localShadowRays) > 1) count++
  if (Number(launch.nrLights) > 0) count++
  if (Number(launch.materialPoolMib) > 0) count++
  if (String(launch.sharedTargetMemory ?? 'auto') !== 'off') count++
  if (launch.freeEmptyMemory !== false) count++
  for (const key of TOGGLE_KEYS) {
    if (launch[key]) count++
  }
  return count
}

function describeSlice(v: RumLaunchSlice): string {
  const active = countActivePasses(v)
  const pool = v.materialPoolMib > 0 ? `${v.materialPoolMib} MiB pool` : 'stock pool'
  return `${v.sunRays}x Sun RT, ${v.localShadowRays}x Local RT, ${Math.round(v.nrLights * 100)}% NR, ${pool} (${active}/${ALL_RUM_KEYS.length} active)`
}

function impactBadgeFor(key: keyof RumLaunchSlice, launch: LaunchOptions): { text: string; tone: 'high' | 'warn' | 'info' | 'ok' | 'neutral' } {
  switch (key) {
    case 'sunRays': {
      const rays = Number(launch.sunRays)
      if (rays >= 4) return { text: 'Med FPS', tone: 'warn' }
      if (rays >= 2) return { text: 'Low FPS', tone: 'info' }
      return { text: 'Stock', tone: 'neutral' }
    }
    case 'localShadowRays': {
      const rays = Number(launch.localShadowRays)
      if (rays >= 4) return { text: 'High FPS', tone: 'high' }
      if (rays >= 2) return { text: 'Low FPS', tone: 'info' }
      return { text: 'Stock', tone: 'neutral' }
    }
    case 'materialPoolMib': {
      const mib = Number(launch.materialPoolMib)
      if (mib >= 128) return { text: `+${mib} MiB VRAM`, tone: 'warn' }
      if (mib > 0) return { text: `${mib} MiB VRAM`, tone: 'info' }
      return { text: 'Stock VRAM', tone: 'neutral' }
    }
        case 'sharedTargetMemory': {
      const mode = String(launch.sharedTargetMemory ?? 'auto')
      if (mode === 'off') return { text: 'Higher VRAM', tone: 'warn' }
      if (mode === 'on') return { text: 'Saves VRAM', tone: 'ok' }
      return { text: 'Auto <=12 GB', tone: 'info' }
    }
    case 'freeEmptyMemory':
      return launch.freeEmptyMemory !== false
        ? { text: 'Saves RAM', tone: 'ok' }
        : { text: 'Stock RAM', tone: 'neutral' }
    case 'recordPool':
      return { text: 'Low VRAM', tone: 'info' }
    case 'hairTileShadows':
    case 'nearDetail':
    case 'smallLights':
      return { text: 'Low FPS', tone: 'info' }
    default:
      return { text: 'Low Cost', tone: 'ok' }
  }
}

function renderRumFieldRow(key: keyof RumLaunchSlice, launch: LaunchOptions): string {
  const html = renderFieldByKey(key)
  if (!html) return ''
  const badge = impactBadgeFor(key, launch)
  const pill = `<span class="rum-impact-badge is-${badge.tone}">${esc(badge.text)}</span>`
  if (html.includes('<div class="setting-label-row">')) {
    return html.replace('</div>', `${pill}</div>`)
  }
  return html
}

function formatVram(bytes: number | null | undefined): string {
  if (!bytes || bytes <= 0) return '--'
  const gb = bytes / (1024 ** 3)
  return Math.abs(gb - Math.round(gb)) < 0.08 ? `${Math.round(gb)} GB` : `${gb.toFixed(1)} GB`
}

function shaderStatusInfo(): { statusText: string; tooltip: string; tone: 'ok' | 'warn' | 'bad' | 'pending' } {
  const checks = Array.isArray(state.setupChecks)
    ? (state.setupChecks as unknown as Array<{ id?: string; title?: string; status?: string; detail?: string }>)
    : []
  const shaderCheck = checks.find(c => {
    const id = String(c.id ?? '').toLowerCase()
    const title = String(c.title ?? '').toLowerCase()
    return id.includes('shader') || title.includes('shader replace')
  })

  if (shaderCheck) {
    const st = String(shaderCheck.status ?? '').toLowerCase()
    if (st === 'ok' || st === 'pass') return { statusText: 'Verified', tooltip: shaderCheck.detail ?? 'Bundled pack matches engine', tone: 'ok' }
    if (st === 'warn' || st === 'caution') return { statusText: 'Fix needed', tooltip: shaderCheck.detail ?? 'Open System > Health to fix', tone: 'warn' }
    if (st === 'error' || st === 'fail') return { statusText: 'Mismatch', tooltip: shaderCheck.detail ?? 'Restore matching shader-replace', tone: 'bad' }
  }

  const pathState = state.pathStates?.shaderReplace
  const pState = String(pathState?.state ?? '').toLowerCase()
  if (pState === 'ok' || pState === 'valid' || pState === 'ready') {
    return { statusText: 'Ready', tooltip: pathState?.detail || 'Shader folder ready', tone: 'ok' }
  }
  if (pState === 'optional') {
    return { statusText: 'Bundled', tooltip: pathState?.detail || 'Using bundled shader pack', tone: 'ok' }
  }
  if (pState === 'warn') {
    return { statusText: 'Check needed', tooltip: pathState?.detail || 'Review shader-replace folder', tone: 'warn' }
  }
  if (pState === 'missing' || pState === 'error' || pState === 'invalid') {
    const checking = (pathState?.detail ?? '').toLowerCase().includes('check')
    return {
      statusText: checking ? 'Checking...' : 'Missing',
      tooltip: pathState?.detail || 'Open System > Health',
      tone: checking ? 'pending' : 'warn',
    }
  }
  return { statusText: 'Checking...', tooltip: 'Checking shader pack', tone: 'pending' }
}

function renderReadinessHtml(): string {
  const hw = state.hardware
  const gpu = state.hardwarePending && !hw ? 'Detecting GPU...' : (hw?.gpu || 'Unknown GPU')
  const vram = state.hardwarePending && !hw ? '--' : formatVram(hw?.vramBytes)
  const driver = state.hardwarePending && !hw ? '--' : (hw?.driverVersion || 'Unknown')
  const shaders = shaderStatusInfo()

  return `
    <div class="rum-ready-item">
      <span class="rum-ready-label">GPU</span>
      <strong class="rum-ready-val" title="${esc(gpu)}">${esc(gpu)}</strong>
    </div>
    <div class="rum-ready-item">
      <span class="rum-ready-label">VRAM</span>
      <strong class="rum-ready-val">${esc(vram)}</strong>
    </div>
    <div class="rum-ready-item">
      <span class="rum-ready-label">Driver</span>
      <strong class="rum-ready-val" title="${esc(driver)}">${esc(driver)}</strong>
    </div>
    <button type="button" class="rum-ready-item rum-ready-btn is-${shaders.tone}" data-action="rum-open-health" title="${esc(shaders.tooltip)}">
      <span class="rum-ready-label">Shader Pack</span>
      <strong class="rum-ready-val"><span class="rum-status-dot is-${shaders.tone}" aria-hidden="true"></span>${esc(shaders.statusText)}</strong>
    </button>
  `
}

export function syncRumReadiness(): void {
  if (state.tab !== 'Rum') return
  const host = el('rum-readiness')
  if (!host) return
  const next = renderReadinessHtml()
  if (next !== lastReadinessHtml) {
    lastReadinessHtml = next
    host.innerHTML = next
  }
}

async function applySlice(values: RumLaunchSlice): Promise<void> {
  Object.assign(state.config.launch, values)
  try {
    await saveConfig()
  } catch (error) {
    setNotice(error, true)
  }
}

export async function applyRumPreset(id: string): Promise<void> {
  const preset = RUM_PRESETS.find(p => p.id === id)
  if (!preset) return
  await applySlice(preset.values)
}

export async function handleRumAction(
  name: string,
  triggerBtn?: HTMLButtonElement,
  navigate?: (destination: string, focus?: boolean) => void,
): Promise<void> {
  if (name.startsWith('rum-preset-')) {
    const id = name.slice('rum-preset-'.length)
    editorState = null
    await applyRumPreset(id)
    return
  }

  switch (name) {
    case 'rum-open-health':
      navigate?.('Setup', true)
      return

    case 'rum-benchmark-compare': {
      const current = extractSlice(state.config.launch)
      const isStock = activeBuiltInId(state.config.launch) === 'stock'
      if (!isStock) savedCompareSnapshot = current
      const label = isStock
        ? 'Stock / Vanilla baseline'
        : `${current.sunRays}x Sun RT, ${current.localShadowRays}x Local RT (${countActivePasses(current)}/${ALL_RUM_KEYS.length} Rum passes)`
      navigate?.('Benchmark', true)
      setNotice(`Benchmark ready with ${label}. Run once, then use Quick Swap on the Rum tab to compare against Stock / Vanilla.`)
      return
    }

    case 'rum-quick-swap': {
      const isStock = activeBuiltInId(state.config.launch) === 'stock'
      if (isStock) {
        const restore = savedCompareSnapshot ?? RUM_PRESETS[0].values
        await applySlice(restore)
        setNotice('Restored Rum pass settings for comparison.')
      } else {
        savedCompareSnapshot = extractSlice(state.config.launch)
        await applyRumPreset('stock')
        setNotice('Switched to Stock / Vanilla baseline. Click Restore Rum to return to your saved passes.')
      }
      return
    }

    case 'rum-save-open':
      editorState = { mode: 'save', value: '' }
      return

    case 'rum-import-open':
      editorState = { mode: 'import', value: '' }
      return

    case 'rum-editor-cancel':
      editorState = null
      return

    case 'rum-editor-submit': {
      const input = el<HTMLInputElement | HTMLTextAreaElement>('rum-editor-input')
      const rawText = input ? input.value.trim() : ''
      if (!editorState) return

      if (editorState.mode === 'save') {
        const custom = loadCustomPresets()
        const presetName = (rawText || `My Rum ${custom.length + 1}`).slice(0, 32)
        const item: CustomRumPreset = {
          id: `u-${Date.now().toString(36)}`,
          name: presetName,
          createdAt: Date.now(),
          values: extractSlice(state.config.launch),
        }
        saveCustomPresets([...custom, item])
        editorState = null
        setNotice(`Saved custom Rum preset "${presetName}".`)
        return
      }

      if (editorState.mode === 'rename') {
        if (!rawText) {
          setNotice('Enter a preset name first.', true)
          return
        }
        const targetId = editorState.id
        const custom = loadCustomPresets().map(item =>
          item.id === targetId ? { ...item, name: rawText.slice(0, 32) } : item
        )
        saveCustomPresets(custom)
        editorState = null
        setNotice(`Renamed preset to "${rawText.slice(0, 32)}".`)
        return
      }

      if (editorState.mode === 'import') {
        if (!rawText) {
          setNotice('Paste an exported Rum preset JSON string to import.', true)
          return
        }
        try {
          const parsed = JSON.parse(rawText) as Record<string, unknown>
          const rawValues = (parsed.values && typeof parsed.values === 'object'
            ? parsed.values
            : parsed) as Record<string, unknown>
          const values = sanitizeSlice(rawValues, RUM_PRESETS[0].values)
          const custom = loadCustomPresets()
          const presetName = (typeof parsed.name === 'string' && parsed.name.trim()
            ? parsed.name.trim()
            : `Imported ${custom.length + 1}`).slice(0, 32)
          const item: CustomRumPreset = {
            id: `u-${Date.now().toString(36)}`,
            name: presetName,
            createdAt: Date.now(),
            values,
          }
          saveCustomPresets([...custom, item])
          editorState = null
          await applySlice(values)
          setNotice(`Imported and applied "${presetName}".`)
        } catch {
          setNotice('Invalid preset JSON. Copy a preset using Export and try again.', true)
        }
        return
      }
      return
    }

    case 'rum-custom-apply': {
      const id = triggerBtn?.dataset.presetId
      const target = loadCustomPresets().find(item => item.id === id)
      if (!target) return
      editorState = null
      await applySlice(target.values)
      return
    }

    case 'rum-custom-rename': {
      const id = triggerBtn?.dataset.presetId
      const target = loadCustomPresets().find(item => item.id === id)
      if (!target) return
      editorState = { mode: 'rename', id: target.id, value: target.name }
      return
    }

    case 'rum-custom-export': {
      const id = triggerBtn?.dataset.presetId
      const target = loadCustomPresets().find(item => item.id === id)
      if (!target) return
      const payload = JSON.stringify({ name: target.name, values: target.values })
      try {
        await navigator.clipboard.writeText(payload)
        setNotice(`Copied "${target.name}" preset JSON to clipboard.`)
      } catch {
        editorState = { mode: 'import', value: payload }
        setNotice(`Clipboard unavailable. Copy the JSON for "${target.name}" from the box below.`)
      }
      return
    }

    case 'rum-custom-delete': {
      const id = triggerBtn?.dataset.presetId
      if (!id) return
      const existing = loadCustomPresets()
      const victim = existing.find(item => item.id === id)
      saveCustomPresets(existing.filter(item => item.id !== id))
      if (editorState?.mode === 'rename' && editorState.id === id) editorState = null
      if (victim) setNotice(`Deleted preset "${victim.name}".`)
      return
    }
  }
}

export function refreshRumPage(): void {
  const pane = el('pane')
  if (!pane || state.tab !== 'Rum') return
  replaceContent(pane, rumPage.render())
  rumPage.mounted?.()
}

function renderEditorBar(): string {
  if (!editorState) return ''
  if (editorState.mode === 'save') {
    return `<div class="rum-editor-bar">
      <input type="text" id="rum-editor-input" class="rum-editor-input" maxlength="32" value="${esc(editorState.value)}" placeholder="Preset name (e.g. Night Cruise 4K)" />
      <button type="button" class="btn sm primary" data-action="rum-editor-submit">Save Preset</button>
      <button type="button" class="btn sm ghost" data-action="rum-editor-cancel">Cancel</button>
    </div>`
  }
  if (editorState.mode === 'rename') {
    return `<div class="rum-editor-bar">
      <input type="text" id="rum-editor-input" class="rum-editor-input" maxlength="32" value="${esc(editorState.value)}" placeholder="New preset name" />
      <button type="button" class="btn sm primary" data-action="rum-editor-submit">Rename</button>
      <button type="button" class="btn sm ghost" data-action="rum-editor-cancel">Cancel</button>
    </div>`
  }
  return `<div class="rum-editor-bar is-import">
    <textarea id="rum-editor-input" class="rum-editor-input" rows="2" placeholder="Paste Rum preset JSON here...">${esc(editorState.value)}</textarea>
    <div class="rum-editor-actions">
      <button type="button" class="btn sm primary" data-action="rum-editor-submit">Import &amp; Apply</button>
      <button type="button" class="btn sm ghost" data-action="rum-editor-cancel">Cancel</button>
    </div>
  </div>`
}

function renderRumPage(): string {
  const launch = state.config.launch
  const customPresets = loadCustomPresets()
  const builtInId = activeBuiltInId(launch)
  const customId = builtInId ? null : activeCustomId(launch, customPresets)
  const activeCount = countActivePasses(launch)
  const totalCount = ALL_RUM_KEYS.length
  const nrPct = Math.round(Number(launch.nrLights ?? 0) * 100)
  const poolText = Number(launch.materialPoolMib) > 0 ? `${launch.materialPoolMib} MiB` : 'Stock'
  const isStock = builtInId === 'stock'
  const canBenchmark = state.boot?.platform?.actions?.includes('benchmark') ?? true

  const presetName =
    RUM_PRESETS.find(p => p.id === builtInId)?.name ??
    customPresets.find(p => p.id === customId)?.name ??
    'Custom'

  const builtInCards = RUM_PRESETS.map(p => {
    const active = p.id === builtInId
    return `<button type="button" class="rum-preset-card${active ? ' is-active' : ''}" data-action="rum-preset-${esc(p.id)}" aria-pressed="${active}">
      <div class="rum-preset-head">
        <strong>${esc(p.name)}</strong>
        <span class="rum-preset-badge">${esc(p.badge)}</span>
      </div>
      <p class="rum-preset-summary">${esc(p.summary)}</p>
    </button>`
  }).join('')

  const customCards = customPresets.map(p => {
    const active = p.id === customId
    return `<div class="rum-preset-card rum-custom-card${active ? ' is-active' : ''}">
      <button type="button" class="rum-preset-main" data-action="rum-custom-apply" data-preset-id="${esc(p.id)}" aria-pressed="${active}">
        <div class="rum-preset-head">
          <strong>${esc(p.name)}</strong>
          <span class="rum-preset-badge">Saved</span>
        </div>
        <p class="rum-preset-summary">${esc(describeSlice(p.values))}</p>
      </button>
      <div class="rum-preset-tools">
        <button type="button" class="rum-tool-btn" data-action="rum-custom-rename" data-preset-id="${esc(p.id)}">Rename</button>
        <button type="button" class="rum-tool-btn" data-action="rum-custom-export" data-preset-id="${esc(p.id)}">Export</button>
        <button type="button" class="rum-tool-btn is-danger" data-action="rum-custom-delete" data-preset-id="${esc(p.id)}">Delete</button>
      </div>
    </div>`
  }).join('')

  lastReadinessHtml = renderReadinessHtml()

  return `<div class="rum-page" id="rum-page">
    <section class="rum-hero">
      <div class="rum-hero-top">
        <div>
          <span class="rum-kicker">RUM ENGINE SUITE</span>
          <h1 class="rum-title">Custom Passes &amp; Stability</h1>
          <p class="rum-subtitle">Dedicated Rum ray-tracing, lighting, memory pool, and rendering fixes applied directly on launch.</p>
        </div>
        <div class="rum-hero-right">
          <div class="rum-counter">
            <span class="rum-counter-val">${activeCount}/${totalCount}</span>
            <span class="rum-counter-cap">Active - ${esc(presetName)}</span>
          </div>
          <div class="rum-hero-actions">
            ${canBenchmark ? `<button type="button" class="btn sm primary" data-action="rum-benchmark-compare">Rum vs. Stock Benchmark</button>` : ''}
            <button type="button" class="btn sm" data-action="rum-quick-swap">${isStock ? 'Restore Rum' : 'Quick Swap: Stock'}</button>
          </div>
        </div>
      </div>

      <div class="rum-readiness" id="rum-readiness">${lastReadinessHtml}</div>

      <div class="rum-metrics">
        <div class="rum-metric"><span>Sun RT</span><strong>${esc(String(launch.sunRays))}x rays</strong></div>
        <div class="rum-metric"><span>Local RT</span><strong>${esc(String(launch.localShadowRays))}x rays</strong></div>
        <div class="rum-metric"><span>NR Lights</span><strong>${nrPct}%</strong></div>
        <div class="rum-metric"><span>Material Pool</span><strong>${esc(poolText)}</strong></div>
      </div>
    </section>

    <section class="rum-section">
      <div class="rum-section-head">
        <div>
          <h2>Quick Presets</h2>
          <span>1-click built-in profiles and your saved Rum pass combinations</span>
        </div>
        <div class="rum-section-actions">
          <button type="button" class="btn sm" data-action="rum-save-open">Save Current</button>
          <button type="button" class="btn sm ghost" data-action="rum-import-open">Import JSON</button>
        </div>
      </div>
      ${renderEditorBar()}
      <div class="rum-presets">${builtInCards}${customCards}</div>
    </section>

    <section class="rum-section">
      <div class="rum-section-head">
        <div>
          <h2>Visual &amp; Ray-Tracing Passes</h2>
          <span>Lighting energy, GI stability, shadows, and reflections</span>
        </div>
      </div>
      <div class="flat-rows">${VISUAL_KEYS.map(key => renderRumFieldRow(key, launch)).join('')}</div>
    </section>

    <section class="rum-section">
      <div class="rum-section-head">
        <div>
          <h2>Fixes, Stability &amp; Memory Pools</h2>
          <span>NaN guards, depth bias, record/material pools, and draw safety</span>
        </div>
      </div>
      <div class="flat-rows">${STABILITY_KEYS.map(key => renderRumFieldRow(key, launch)).join('')}</div>
    </section>
  </div>`
}

function mountRumPage(): void {
  const input = el<HTMLInputElement | HTMLTextAreaElement>('rum-editor-input')
  if (!input) return
  input.focus()
  if (input instanceof HTMLInputElement) input.select()
  input.onkeydown = event => {
    if (event.key === 'Escape') {
      event.preventDefault()
      editorState = null
      refreshRumPage()
    } else if (event.key === 'Enter' && !(input instanceof HTMLTextAreaElement)) {
      event.preventDefault()
      document.querySelector<HTMLButtonElement>('[data-action="rum-editor-submit"]')?.click()
    }
  }
}

export const rumPage: Page = {
  render: renderRumPage,
  mounted: mountRumPage,
  restoreFocus: true,
}